//! Debug API and dispatch for active Lua and C frames. All frame references
//! are stack *indices*. Neither stack retains its address across a C callback.
use super::{
    ldebug::luaG_getfuncline,
    ldo::{CallInfo, SavedCall},
    lfunc::{CClosure, RuntimeProto},
    lstate::lua_State,
    ltm::{PF_VAHID, PF_VATAB},
    lvm::runtime::memory,
};
use crate::core::string_view;
use crate::{
    defs::{lobject::TValue, lopcodes::*},
    ffi::{bridge::invoke_c, lua::*},
};
use std::{
    ffi::{CStr, c_char, c_int, c_void},
    ptr,
};

const CALL: c_int = 0;
const RET: c_int = 1;
const LINE: c_int = 2;
const COUNT: c_int = 3;
const TAILCALL: c_int = 4;
pub(crate) const MASKCALL: u8 = 1 << CALL;
pub(crate) const MASKRET: u8 = 1 << RET;
pub(crate) const MASKLINE: u8 = 1 << LINE;
pub(crate) const MASKCOUNT: u8 = 1 << COUNT;
const IDSIZE: usize = 60;

#[cfg(not(feature = "c-api"))]
pub(crate) type Hook = unsafe extern "C" fn(*mut lua_State, *const lua_Debug) -> c_int;
#[cfg(feature = "c-api")]
pub(crate) type Hook = unsafe extern "C" fn(*mut lua_State, *mut lua_Debug);
type Str = *const c_char;

// Mirrors lua.h. Only fields selected by the caller may be read/written.
// The private i_ci is an opaque, one-based frame index, never dereferenced.
#[repr(C)]
pub(crate) struct lua_Debug {
    pub event: c_int,
    pub name: Str,
    pub namewhat: Str,
    pub what: Str,
    pub source: Str,
    pub srclen: usize,
    pub currentline: c_int,
    pub linedefined: c_int,
    pub lastlinedefined: c_int,
    pub nups: u8,
    pub nparams: u8,
    pub isvararg: c_char,
    pub extraargs: u8,
    pub istailcall: c_char,
    pub ftransfer: c_int,
    pub ntransfer: c_int,
    pub short_src: [u8; IDSIZE],
    i_ci: *mut c_void,
}

impl lua_Debug {
    pub(crate) fn blank() -> Self {
        // Every field is an integer, byte array, or raw pointer.
        unsafe { std::mem::zeroed() }
    }

    pub(crate) fn at(s: &mut lua_State, level: c_int) -> Option<Self> {
        let mut ar = Self::blank();
        (unsafe { stack_level(s, level, &mut ar) } != 0).then_some(ar)
    }

    pub(crate) fn function(&self, s: &lua_State) -> Option<TValue> {
        let frame = frame_at(s, self.i_ci.addr().checked_sub(1)?)?;
        Some(s.slot(frame.base - 1))
    }

    /// Use the status-returning implementation directly. The C wrapper
    /// can raise a Lua error when allocating the table for option 'L'.
    pub(crate) fn info(&mut self, s: &mut lua_State, options: &CStr) -> Result<bool, c_int> {
        let mut ok = 0;
        let rc = unsafe { rs_getinfo_impl(s, options.as_ptr(), self, &mut ok) };
        if rc == LUA_OK { Ok(ok != 0) } else { Err(rc) }
    }
}

#[cfg(feature = "c-api")]
unsafe extern "C" {
    fn rs_invoke_hook(l: *mut c_void, f: Hook, ar: *mut lua_Debug) -> c_int;
}

#[derive(Clone, Copy)]
struct Transfer(std::num::NonZeroU64);

impl Transfer {
    // The stack limit in lstate includes error slots. Three 21-bit indices
    // fit below the presence bit. The all-ones frame denotes a failed hook.
    const MASK: u64 = (1 << 21) - 1;
    fn new(frame: usize, first: usize, count: usize) -> Self {
        debug_assert!(
            [frame, first, count]
                .iter()
                .all(|&n| n < Self::MASK as usize)
        );
        let packed = 1 << 63 | (frame as u64) << 42 | (first as u64) << 21 | count as u64;
        Self(std::num::NonZeroU64::new(packed).unwrap())
    }
    fn discard(&mut self) {
        self.0 |= Self::MASK << 42;
    }
    fn frame(self) -> usize {
        ((self.0.get() >> 42) & Self::MASK) as usize
    }
    fn first(self) -> c_int {
        ((self.0.get() >> 21) & Self::MASK) as c_int
    }
    fn count(self) -> c_int {
        (self.0.get() & Self::MASK) as c_int
    }
}

#[derive(Default)]
#[repr(C)]
pub(crate) struct Hooks {
    pub current: SavedCall,
    mask: u8,
    // Untrusted hints occupy the padding before oldline. A truncated or
    // stale index simply misses the live-key check on the next lookup.
    pub(crate) hook_slot: u8,
    pub(crate) registry_slot: u16,
    // Absolute line of oldpc in this activation. A negative value means
    // that the next changed line must be decoded from its prototype.
    oldline: c_int,
    hook: Option<Hook>,
    period: c_int,
    remaining: c_int,
    oldpc: u32,
    // Function slot of the running __gc callback. Zero is the stack sentinel.
    pub(super) finalizer: u32,
    // A hook can call the API, including lua_sethook and nested lua_pcall.
    // Remember the frame, not just a boolean, for lua_getinfo("r").
    active: Option<Transfer>,
}

impl Hooks {
    #[inline]
    pub(crate) fn frame(&self) -> CallInfo {
        self.current.load()
    }
    fn reset_line(&mut self, pc: usize) {
        self.oldpc = pc as u32;
        self.oldline = -1;
    }

    pub(super) fn in_lua_hook(&self, level: usize) -> bool {
        self.current.limit != 0 && self.active.is_some_and(|a| a.frame() == level)
    }
    /// An unprotected hook failure disables dispatch even after a thread
    /// reset. The abandoned frame must not match a new frame at this depth.
    pub(super) fn discard_frames(&mut self) {
        if let Some(active) = &mut self.active {
            active.discard();
        }
    }

    pub(super) fn extend_top(&mut self, top: usize) {
        if self.active.is_none() && self.current.limit != 0 {
            // The allocator enforces LUAI_MAXSTACK plus emergency space.
            let top = u32::try_from(top).expect("stack indices fit u32");
            self.current.grant_top = self.current.grant_top.max(top);
        }
    }

    pub(super) fn resume_hook(&mut self) {
        if self.mask & MASKCOUNT != 0 {
            self.remaining = self.remaining.wrapping_sub(1);
            if self.remaining == 0 {
                self.remaining = self.period;
            }
        }
    }
    pub(super) fn child(&self) -> Self {
        Self {
            hook: self.hook,
            mask: self.mask,
            period: self.period,
            remaining: self.period,
            ..Self::default()
        }
    }
    #[inline]
    pub fn enabled(&self) -> bool {
        self.mask != 0
    }
    #[inline]
    pub fn tracing(&self) -> bool {
        self.mask & (MASKCOUNT | MASKLINE) != 0
    }
    #[inline]
    pub fn calls(&self) -> bool {
        self.mask & MASKCALL != 0
    }
    #[inline]
    pub fn returns(&self) -> bool {
        self.mask & MASKRET != 0
    }
}

pub(crate) fn install_hook(hooks: &mut Hooks, f: Option<Hook>, mask: c_int, count: c_int) {
    hooks.hook = f.filter(|_| mask != 0);
    hooks.mask = if hooks.hook.is_some() { mask as u8 } else { 0 };
    hooks.period = count;
    hooks.remaining = count;
    hooks.oldline = -1;
}

pub(crate) fn current_hook(hooks: &Hooks) -> Option<Hook> {
    hooks.hook
}

pub(crate) fn hook_mask(hooks: &Hooks) -> c_int {
    hooks.mask.into()
}

pub(crate) fn hook_period(hooks: &Hooks) -> c_int {
    hooks.period
}

/// Save a parent when crossing a protected call boundary, even without a
/// hook: any C function may ask for its Lua caller via lua_getstack.
#[derive(Clone, Copy)]
pub(super) struct Checkpoint(u32);

impl Checkpoint {
    // Reserve the high bit for a saved parent. A caller requires at least
    // one value slot, so even the emergency stack cannot reach this bit.
    const NESTED: u32 = 1 << 31;
    fn depth(self) -> u32 {
        self.0 & !Self::NESTED
    }
    fn nested(self) -> bool {
        self.0 & Self::NESTED != 0
    }
    pub(super) fn stop(self) -> usize {
        self.depth() as usize + usize::from(self.nested())
    }
}
#[inline]
pub(super) fn enter(s: &mut lua_State, func: usize, extraargs: u8) -> Option<Checkpoint> {
    let nested = s.hooks.current.base != 0;
    let saved = Checkpoint(s.calls.len() as u32 | if nested { Checkpoint::NESTED } else { 0 });
    // A failed push has not installed the new frame. The current
    // function and all arguments are still on the traced value stack.
    if saved.nested() {
        s.save_caller(s.hooks.current)?;
    }
    s.hooks.current = CallInfo {
        func,
        base: func + 1,
        extraargs,
        ..CallInfo::default()
    }
    .save();
    Some(saved)
}

#[inline]
pub(super) fn leave(s: &mut lua_State, saved: Checkpoint) {
    // A failure can leave arbitrarily many pending Lua callers above us.
    let parent = if saved.nested() {
        s.calls.saved(saved.depth() as usize).unwrap()
    } else {
        SavedCall::default()
    };
    s.calls.truncate(saved.depth());
    restore_saved(s, parent);
}

#[inline]
pub(super) fn restore(s: &mut lua_State, parent: CallInfo) {
    restore_saved(s, parent.save());
}

#[inline]
fn restore_saved(s: &mut lua_State, parent: SavedCall) {
    s.hooks.current = parent;
    if s.hooks.enabled() && parent.limit != 0 {
        s.hooks.reset_line(parent.pc.saturating_sub(1) as usize);
    }
}

#[cold]
unsafe fn dispatch(
    l: *mut lua_State,
    event: c_int,
    line: c_int,
    first: usize,
    count: usize,
) -> Result<(), c_int> {
    let s = unsafe { &mut *l };
    if s.heap.blocked {
        return Ok(());
    }
    let Some(hook) = s.hooks.hook.filter(|_| s.hooks.active.is_none()) else {
        return Ok(());
    };
    let top = s.top;
    // Protect the entire Lua register file, including at an open result
    // boundary. Newly exposed, dead slots must not become stale GC roots.
    if top < s.hooks.frame().visible_top() {
        s.set_top(s.hooks.frame().visible_top());
    }
    s.check_stack(LUA_MINSTACK)?;
    let frame = s.calls.len();
    s.hooks.active = Some(Transfer::new(frame, first, count));
    let mut ar = lua_Debug::blank();
    ar.event = event;
    ar.currentline = line;
    ar.i_ci = ptr::without_provenance_mut(frame + 1);
    #[cfg(not(feature = "c-api"))]
    let rc = unsafe { super::active::scope(l, &[], || hook(l, &ar)) };
    #[cfg(feature = "c-api")]
    let rc = unsafe { super::active::scope(l, &[], || rs_invoke_hook(l.cast(), hook, &mut ar)) };
    // The C guard has caught the jump. Run the message handler before
    // leaving the hook, while the transfer slots are still observable
    // and nested hook dispatch is suppressed.
    let rc = if rc == LUA_ERRRUN {
        unsafe { super::ldo::luaG_errormsg(l) }
    } else {
        rc
    };
    let s = unsafe { &mut *l };
    if rc != LUA_OK {
        // A failed resume keeps the entire inspectable stack, including
        // the interrupted hook. A protected call restores hook dispatch.
        if !s.co.unprotected() {
            s.hooks.active = None;
        }
        return Err(rc);
    }
    s.hooks.active = None;
    if s.top < top {
        s.set_top(top);
    } else {
        s.top = top;
    }
    Ok(())
}

pub(super) unsafe fn call_c(
    l: *mut lua_State,
    f: lua_CFunction,
    nargs: usize,
) -> Result<usize, c_int> {
    #[cfg(feature = "rust-api")]
    let callback = unsafe { (*l).slot((*l).base - 1).native_callback() };
    if unsafe { (*l).hooks.calls() } {
        unsafe { dispatch(l, CALL, -1, 1, nargs)? };
    }
    #[cfg(feature = "rust-api")]
    if let Some(callback) = callback {
        // SAFETY: the ordinary activation keeps the function and arguments
        // rooted. No borrow into the VM crosses this call.
        return unsafe { super::active::scope(l, &[], || crate::rust_api::invoke(l, callback)) };
    }
    // The built-in yield has no foreign callback. Return its status through
    // the existing activation instead of raising and catching a C jump.
    if std::ptr::fn_addr_eq(f, crate::libs::lcorolib::rs_co_yield as lua_CFunction) {
        let n = unsafe { (*l).top - (*l).base };
        let status = unsafe { super::lresume::rs_yieldk_impl(l, n as c_int, 0, None) };
        return if status == LUA_OK { Ok(0) } else { Err(status) };
    }
    #[cfg(all(feature = "rust-api", feature = "c-api"))]
    if let Some(body) = crate::libs::builtin::resolve(f) {
        // SAFETY: the normal activation roots all arguments. These bodies
        // report errors by status and protect any nested foreign calls.
        return unsafe { super::active::scope(l, &[], || body(l)) }.map(|count| count as usize);
    }
    let result = unsafe { invoke_c(l, f) };
    if result == Err(super::lresume::RECOVER) {
        unsafe { super::lresume::recover(l, result) }
    } else {
        result
    }
}

// Frame state is made visible before VARARGPREP can allocate or raise.
// Deliver the call hook only after the final argument layout is ready.
#[inline]
pub(super) fn publish_lua(
    s: &mut lua_State,
    func: usize,
    base: usize,
    limit: usize,
    tail: bool,
    extraargs: u8,
) {
    s.hooks.current = CallInfo {
        func,
        base,
        limit: u32::try_from(limit).expect("stack indices fit u32"),
        pc: 0,
        wanted: 0,
        grant_top: 0,
        tail,
        extraargs,
    }
    .save();
}

#[inline(always)]
pub(super) unsafe fn enter_lua(
    l: *mut lua_State,
    func: usize,
    base: usize,
    limit: usize,
    p: *const RuntimeProto,
    tail: bool,
    extraargs: u8,
) -> Result<(), c_int> {
    let s = unsafe { &mut *l };
    // VARARGPREP has already been performed by prepare(). Its first
    // observable PC is the instruction *following* the adjustment.
    publish_lua(s, func, base, limit, tail, extraargs);
    if s.hooks.enabled() {
        let start = usize::from(is_vararg(unsafe { &*p }));
        s.hooks.current.pc = (start + 1) as u32;
        s.hooks.reset_line(start);
        if s.hooks.calls() {
            let event = if tail { TAILCALL } else { CALL };
            unsafe { dispatch(l, event, -1, 1, usize::from((*p).params))? };
            // A non-variadic function can receive more arguments than slots.
            unsafe { (*l).top = limit };
        }
    }
    Ok(())
}

#[cold]
pub(super) unsafe fn on_return(l: *mut lua_State, first: usize, count: usize) -> Result<(), c_int> {
    let base = unsafe { (*l).hooks.current.base as usize };
    unsafe { dispatch(l, RET, -1, first + 1 - base, count) }
}

fn is_vararg(p: &RuntimeProto) -> bool {
    p.flags & (PF_VAHID | PF_VATAB) != 0
}

fn line_at(p: &RuntimeProto, pc: usize) -> c_int {
    luaG_getfuncline(p.first as usize, &p.lines, &p.abs, pc).map_or(-1, |line| line as c_int)
}

/// Lua stores signed line deltas and an absolute record at least every
/// 128 instructions. As in changedline, scan at most half an interval.
#[inline]
fn line_delta(lines: &[u8], old: usize, pc: usize) -> Option<c_int> {
    if pc - old >= 64 {
        return None;
    }
    let mut sum = 0;
    for &byte in lines.get(old + 1..=pc)? {
        if byte == 128 {
            return None;
        }
        sum += byte as i8 as c_int;
    }
    Some(sum)
}

#[inline]
fn event_line(p: &RuntimeProto, old: usize, oldline: c_int, pc: usize) -> Option<c_int> {
    // Backward jumps are observable even in a stripped prototype.
    if pc <= old {
        return Some(line_at(p, pc));
    }
    if p.lines.is_empty() {
        return None;
    }
    if let Some(delta) = line_delta(&p.lines, old, pc) {
        if delta == 0 {
            return None;
        }
        if oldline >= 0
            && let Some(line) = oldline.checked_add(delta)
            && line >= 0
        {
            return Some(line);
        }
    }
    let previous = if oldline >= 0 {
        oldline
    } else {
        line_at(p, old)
    };
    let line = line_at(p, pc);
    (line != previous).then_some(line)
}

// Like luaP_isIT, preserve the live result boundary of an open call.
pub(super) fn uses_top(i: Instruction) -> bool {
    match i.op() {
        OP_SETLIST => i.b() & 63 == 0,
        OP_VARARGPREP => true,
        OP_CALL | OP_TAILCALL | OP_RETURN => i.b() == 0,
        _ => false,
    }
}

/// Called for observable opcodes, before executing their bodies. Inline
/// operands (EXTRAARG, paired jumps) are never fetched by the VM loop.
#[cold]
#[inline(never)]
pub(super) unsafe fn trace(
    l: *mut lua_State,
    proto: *const RuntimeProto,
    pc: usize,
    instruction: Instruction,
) -> Result<(), c_int> {
    let p = unsafe { &*proto };
    let h = unsafe { &mut (*l).hooks };
    // The C interpreter fetches the first TFORCALL directly in TFORPREP
    // and all TFORLOOPs in TFORCALL. They don't consume count events.
    if matches!(instruction.op(), OP_VARARGPREP | OP_TFORLOOP)
        || (instruction.op() == OP_TFORCALL
            && p.code
                .get(h.current.pc.saturating_sub(1) as usize)
                .is_some_and(|i| i.op() == OP_TFORPREP))
    {
        return Ok(());
    }
    let mask = h.mask;
    let mut counted = false;
    if mask & MASKCOUNT != 0 {
        h.remaining = h.remaining.wrapping_sub(1);
        if h.remaining == 0 {
            counted = true;
            h.remaining = h.period;
        } else if mask & MASKLINE == 0 {
            // The VM publishes the next PC immediately after trace returns.
            return Ok(());
        }
    }
    // Instructions in a Lua hook consume counts, but hooks cannot nest.
    // Keep the line cursor current without decoding an unobservable line.
    if h.active.is_some() {
        if mask & MASKLINE != 0 {
            h.reset_line(pc);
        }
        return Ok(());
    }
    h.current.pc = (pc + 1) as u32;
    if counted {
        unsafe { dispatch(l, COUNT, -1, 0, 0)? };
    }
    if mask & MASKLINE != 0 {
        let p = unsafe { &*proto };
        let h = unsafe { &mut (*l).hooks };
        if h.oldpc as usize >= p.code.len() {
            h.reset_line(0);
        }
        if let Some(line) = event_line(p, h.oldpc as usize, h.oldline, pc) {
            unsafe { dispatch(l, LINE, line, 0, 0)? };
            unsafe { (*l).hooks.oldline = line };
        }
        unsafe { (*l).hooks.oldpc = pc as u32 };
    }
    let s = unsafe { &mut *l };
    if s.co.hook_yield {
        if !uses_top(instruction) && s.top < s.hooks.frame().visible_top() {
            s.set_top(s.hooks.frame().visible_top());
        }
        if counted {
            s.hooks.remaining = 1;
        }
        return Err(LUA_YIELD);
    }
    Ok(())
}

fn frame_at(s: &lua_State, index: usize) -> Option<CallInfo> {
    if index == s.calls.len() {
        (s.hooks.current.base != 0).then_some(s.hooks.frame())
    } else {
        s.calls.get(index)
    }
}

pub(crate) unsafe fn stack_level(s: &lua_State, level: c_int, ar: *mut lua_Debug) -> c_int {
    let Some(index) = s.calls.len().checked_sub(level as usize) else {
        return 0;
    };
    if frame_at(s, index).is_none() {
        return 0;
    }
    unsafe { (*ar).i_ci = ptr::without_provenance_mut(index + 1) };
    1
}

fn prototype(f: TValue) -> Option<*mut RuntimeProto> {
    let closure = f.lua_closure()?;
    unsafe { Some((*closure).prototype) }
}

fn string_ptr(v: TValue) -> Option<Str> {
    v.string()
        .map(|p| unsafe { string_view(p).as_ptr().cast() })
}

fn local_name(p: &RuntimeProto, pc: usize, n: usize) -> Option<Str> {
    let local = p
        .locals
        .iter()
        .take_while(|v| v.start as usize <= pc)
        .filter(|v| pc < v.end as usize)
        .nth(n.checked_sub(1)?)?;
    string_ptr(local.name.value())
}

fn local_slot(s: &lua_State, index: usize, n: c_int) -> Option<(Str, usize)> {
    let ci = frame_at(s, index)?;
    let p = prototype(s.slot(ci.base - 1)).map(|p| unsafe { &*p });
    if n < 0 {
        let p = p.filter(|p| p.flags & PF_VAHID != 0)?;
        let first = ci.func + 1 + usize::from(p.params);
        let pos = first + n.unsigned_abs() as usize - 1;
        return (pos < ci.base - 1).then_some((c"(vararg)".as_ptr(), pos));
    }
    let offset = (n as usize).checked_sub(1)?;
    let limit = frame_at(s, index + 1).map_or(s.top, |next| next.base - 1);
    let pos = ci.base + offset;
    if pos >= limit {
        return None;
    }
    let name = if let Some(p) = p {
        local_name(p, ci.pc.saturating_sub(1), n as usize).unwrap_or(c"(temporary)".as_ptr())
    } else {
        c"(C temporary)".as_ptr()
    };
    Some((name, pos))
}

pub(crate) unsafe fn get_local(s: &mut lua_State, ar: *const lua_Debug, n: c_int) -> Str {
    if ar.is_null() {
        return s
            .stack_value(-1)
            .and_then(prototype)
            .and_then(|p| local_name(unsafe { &*p }, 0, n as usize))
            .unwrap_or(ptr::null());
    }
    let index = unsafe { (*ar).i_ci.addr().wrapping_sub(1) };
    let Some((name, pos)) = local_slot(s, index, n) else {
        return ptr::null();
    };
    s.push(s.slot(pos));
    name
}

pub(crate) unsafe fn set_local(s: &mut lua_State, ar: *const lua_Debug, n: c_int) -> Str {
    let index = unsafe { (*ar).i_ci.addr().wrapping_sub(1) };
    let Some((name, pos)) = local_slot(s, index, n) else {
        return ptr::null();
    };
    s.top -= 1;
    s.put(pos, s.slot(s.top));
    name
}

/// The most recent definite writer of a register. A forward jump can
/// bypass assignments, so a write between it and its target is ambiguous.
fn last_writer(p: &RuntimeProto, mut end: usize, reg: usize) -> Option<usize> {
    if matches!(p.code.get(end)?.op(), OP_MMBIN..=OP_MMBINK) {
        end = end.checked_sub(1)?;
    }
    let mut definite_from = 0;
    let mut writer = None;
    for (pc, &op) in p.code[..end].iter().enumerate() {
        let a = op.a();
        let writes = match op.op() {
            OP_JMP => {
                if let Some(dest) = (pc + 1).checked_add_signed(op.sj()).filter(|&v| v <= end) {
                    definite_from = definite_from.max(dest);
                }
                false
            }
            OP_LOADNIL => (a..=a + op.b()).contains(&reg),
            OP_TFORCALL => reg >= a + 2,
            OP_CALL | OP_TAILCALL => reg >= a,
            OP_MOVE..=OP_GETUPVAL
            | OP_GETTABUP..=OP_GETFIELD
            | OP_NEWTABLE..=OP_SHR
            | OP_UNM..=OP_CONCAT
            | OP_TESTSET
            | OP_FORLOOP
            | OP_FORPREP
            | OP_TFORLOOP
            | OP_CLOSURE..=OP_GETVARG => a == reg,
            _ => false,
        };
        if writes {
            writer = (pc >= definite_from).then_some(pc);
        }
    }
    writer
}

fn upvalue_name(p: &RuntimeProto, i: usize) -> Str {
    p.up.get(i)
        .and_then(|v| string_ptr(v.name.value()))
        .unwrap_or(c"?".as_ptr())
}
fn constant_name(p: &RuntimeProto, k: usize) -> Option<Str> {
    p.constants.get(k).copied().and_then(string_ptr)
}

type Name = (&'static CStr, Str);

/// Follow copies to a lower-numbered register until a local, upvalue,
/// constant or the instruction that produced the object is found.
fn basic_name(p: &RuntimeProto, mut pc: usize, mut reg: usize) -> Option<Result<Name, usize>> {
    loop {
        if let Some(name) = local_name(p, pc, reg + 1) {
            return Some(Ok((c"local", name)));
        }
        pc = last_writer(p, pc, reg)?;
        let i = p.code[pc];
        match i.op() {
            OP_MOVE if i.b() < i.a() => reg = i.b(),
            OP_GETUPVAL => return Some(Ok((c"upvalue", upvalue_name(p, i.b())))),
            OP_LOADK | OP_LOADKX => {
                let k = if i.op() == OP_LOADK {
                    i.bx()
                } else {
                    (p.code.get(pc + 1)?.0 >> 7) as usize
                };
                return Some(Ok((c"constant", constant_name(p, k)?)));
            }
            _ => return Some(Err(pc)),
        }
    }
}

fn object_name(p: &RuntimeProto, pc: usize, reg: usize) -> Option<Name> {
    let at = match basic_name(p, pc, reg)? {
        Ok(name) => return Some(name),
        Err(at) => at,
    };
    let i = p.code[at];
    let key = match i.op() {
        OP_GETI => return Some((c"field", c"integer index".as_ptr())),
        OP_SELF => return Some((c"method", constant_name(p, i.c()).unwrap_or(c"?".as_ptr()))),
        OP_GETFIELD | OP_GETTABUP => constant_name(p, i.c()),
        OP_GETTABLE | OP_GETVARG => basic_name(p, at, i.c())
            .and_then(Result::ok)
            .filter(|(kind, _)| *kind == c"constant")
            .map(|(_, name)| name),
        _ => return None,
    };
    let table = if i.op() == OP_GETTABUP {
        Some(upvalue_name(p, i.b()))
    } else {
        basic_name(p, at, i.b())
            .and_then(Result::ok)
            .filter(|(kind, _)| *kind == c"upvalue" || *kind == c"local")
            .map(|(_, name)| name)
    };
    let env = table.is_some_and(|name| unsafe { CStr::from_ptr(name) } == c"_ENV");
    Some((
        if env { c"global" } else { c"field" },
        key.unwrap_or(c"?".as_ptr()),
    ))
}

fn call_name(s: &lua_State, index: usize, ci: CallInfo) -> Option<Name> {
    if ci.tail {
        return None;
    }
    if ci.func == s.hooks.finalizer as usize && ci.func != 0 {
        return Some((c"metamethod", c"__gc".as_ptr()));
    }
    invoked_name(s, index.checked_sub(1)?)
}

fn invoked_name(s: &lua_State, caller: usize) -> Option<Name> {
    if s.hooks.active.is_some_and(|t| t.frame() == caller) {
        return Some((c"hook", c"?".as_ptr()));
    }
    let parent = frame_at(s, caller)?;
    let p = unsafe { &*prototype(s.slot(parent.base - 1))? };
    let pc = parent.pc.checked_sub(1)?;
    let i = *p.code.get(pc)?;
    let tm = match i.op() {
        OP_CALL | OP_TAILCALL => return object_name(p, pc, i.a()),
        OP_TFORCALL => return Some((c"for iterator", c"for iterator".as_ptr())),
        OP_GETTABUP..=OP_GETFIELD | OP_SELF => 0,
        OP_SETTABUP..=OP_SETFIELD => 1,
        OP_LEN => 4,
        OP_EQ => 5,
        OP_MMBIN..=OP_MMBINK => i.c(),
        OP_UNM => 18,
        OP_BNOT => 19,
        OP_LT | OP_LTI | OP_GTI => 20,
        OP_LE | OP_LEI | OP_GEI => 21,
        OP_CONCAT => 22,
        OP_CLOSE | OP_RETURN => 24,
        _ => return None,
    };
    let name = string_ptr(*s.heap.tm_names.get(tm)?)?;
    Some((c"metamethod", unsafe { name.add(2) }))
}

/// Identify the operand by its role in the failing instruction. Values are
/// copied out of registers before a possible metamethod call, so searching
/// the stack for an equal value would misidentify aliases, nils and NaNs.
#[derive(Clone, Copy)]
pub(super) enum Operand {
    Call,
    Index,
    Length,
    Left,
    Right,
}

impl lua_State {
    fn operand_name(&self, which: Operand) -> Option<Name> {
        use Operand::*;
        let ci = self.hooks.frame();
        if ci.limit == 0 {
            return None;
        }
        if matches!(which, Call) {
            return invoked_name(self, self.calls.len());
        }
        let p = unsafe { &*prototype(self.slot(ci.base - 1))? };
        let pc = ci.pc.checked_sub(1)?;
        let i = *p.code.get(pc)?;
        let reg = match (which, i.op()) {
            (Index, OP_GETTABUP) => return Some((c"upvalue", upvalue_name(p, i.b()))),
            (Index, OP_SETTABUP) => return Some((c"upvalue", upvalue_name(p, i.a()))),
            (Index, OP_GETTABLE | OP_GETI | OP_GETFIELD | OP_SELF) => i.b(),
            (Index, OP_SETTABLE | OP_SETI | OP_SETFIELD) => i.a(),
            (Length, OP_LEN) | (Left | Right, OP_UNM | OP_BNOT) => i.b(),
            (Left, OP_MMBIN) => i.a(),
            (Right, OP_MMBIN) => i.b(),
            (Left | Right, OP_MMBINI | OP_MMBINK) => {
                // k flips the register and the immediate or constant.
                let flipped = i.0 & (1 << 15) != 0;
                if matches!(which, Right) != flipped {
                    return None;
                }
                i.a()
            }
            (Left | Right, OP_CONCAT) => {
                let offset = if matches!(which, Left) { 2 } else { 1 };
                self.top.checked_sub(ci.base + offset)?
            }
            _ => return None,
        };
        object_name(p, pc, reg)
    }

    pub(super) fn append_varinfo(&self, out: &mut Vec<u8>, which: Operand) {
        if let Some((kind, name)) = self.operand_name(which) {
            out.extend_from_slice(b" (");
            out.extend_from_slice(kind.to_bytes());
            out.extend_from_slice(b" '");
            out.extend_from_slice(unsafe { CStr::from_ptr(name) }.to_bytes());
            out.extend_from_slice(b"')");
        }
    }
}

/// Format the public short_src byte array (including its trailing NUL).
/// Chunk names may contain non-UTF-8 bytes; keep truncation byte-based.
pub(super) fn chunk_id(source: &[u8]) -> [u8; IDSIZE] {
    let mut out = [0; IDSIZE];
    match source {
        [b'=', rest @ ..] => {
            let n = rest.len().min(IDSIZE - 1);
            out[..n].copy_from_slice(&rest[..n]);
        }
        [b'@', rest @ ..] if rest.len() < IDSIZE => out[..rest.len()].copy_from_slice(rest),
        [b'@', rest @ ..] => {
            out[..3].copy_from_slice(b"...");
            out[3..IDSIZE - 1].copy_from_slice(&rest[rest.len() - (IDSIZE - 4)..]);
        }
        _ => {
            const PREFIX: &[u8] = b"[string \"";
            const MAX: usize = IDSIZE - PREFIX.len() - 3 - 2 - 1;
            let first = source
                .iter()
                .position(|&b| b == b'\n')
                .unwrap_or(source.len());
            let n = first.min(MAX);
            out[..PREFIX.len()].copy_from_slice(PREFIX);
            let mut end = PREFIX.len() + n;
            out[PREFIX.len()..end].copy_from_slice(&source[..n]);
            if source.len() >= MAX || first < source.len() {
                out[end..end + 3].copy_from_slice(b"...");
                end += 3;
            }
            out[end..end + 2].copy_from_slice(b"\"]");
        }
    }
    out
}

unsafe fn source_info(ar: *mut lua_Debug, p: Option<&RuntimeProto>) {
    let (kind, source, len, first, last) = if let Some(p) = p {
        let (source, len) = p
            .source
            .value()
            .string()
            .map(|st| unsafe { (string_view(st).as_ptr().cast(), string_view(st).len()) })
            .unwrap_or((c"=?".as_ptr(), 2));
        let kind = if p.first == 0 { c"main" } else { c"Lua" };
        (kind, source, len, p.first as c_int, p.last as c_int)
    } else {
        (c"C", c"=[C]".as_ptr(), 4, -1, -1)
    };
    unsafe {
        (*ar).what = kind.as_ptr();
        (*ar).source = source;
        (*ar).srclen = len;
        (*ar).linedefined = first;
        (*ar).lastlinedefined = last;
        (*ar).short_src = chunk_id(std::slice::from_raw_parts(source.cast(), len));
    }
}

fn valid_lines(s: &mut lua_State, f: TValue) -> Option<TValue> {
    let Some(proto) = prototype(f) else {
        return Some(TValue::NIL);
    };
    let t = s.create_table::<true>(0, 0)?;
    let table = t.table()?;
    // The source function is rooted on the inspected stack. Only copy
    // scalar line information across a possible emergency collection.
    let (mut line, count, start) = unsafe {
        let p = &*proto;
        (p.first as c_int, p.lines.len(), usize::from(is_vararg(p)))
    };
    for pc in 0..count {
        line = unsafe {
            let p = &*proto;
            let delta = p.lines[pc];
            if delta == 128 {
                line_at(p, pc)
            } else {
                line.wrapping_add(delta as i8 as c_int)
            }
        };
        if pc >= start {
            // SAFETY: api_set roots the private table before retrying
            // a failed growth. No table borrow survives that retry.
            unsafe { s.api_set(table, TValue::integer(line.into()), TValue::boolean(true))? };
        }
    }
    Some(t)
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_getinfo(
    l: *mut lua_State,
    what: Str,
    ar: *mut lua_Debug,
    ok: *mut c_int,
) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { rs_getinfo_impl(l, what, ar, ok) }
}

unsafe fn rs_getinfo_impl(
    l: *mut lua_State,
    what: Str,
    ar: *mut lua_Debug,
    ok: *mut c_int,
) -> c_int {
    let s = unsafe { &mut *l };
    let mut options = unsafe { CStr::from_ptr(what) }.to_bytes();
    unsafe { *ok = 0 };
    let (active, f) = if let Some(rest) = options.strip_prefix(b">") {
        options = rest;
        let Some(f) = s.stack_value(-1).filter(|v| v.tt & 15 == LUA_TFUNCTION) else {
            return LUA_OK;
        };
        s.top -= 1;
        (None, f)
    } else {
        let index = unsafe { (*ar).i_ci.addr().wrapping_sub(1) };
        let Some(ci) = frame_at(s, index) else {
            return LUA_OK;
        };
        (Some((index, ci)), s.slot(ci.base - 1))
    };
    let p = prototype(f).map(|p| unsafe { &*p });
    let mut valid = true;
    let (mut push_function, mut push_lines) = (false, false);
    // ar may come from C with every field except i_ci uninitialized.
    // Never materialize a reference to the entire record.
    for &option in options {
        unsafe {
            match option {
                b'S' => source_info(ar, p),
                b'l' => {
                    (*ar).currentline = active
                        .zip(p)
                        .map_or(-1, |((_, ci), p)| line_at(p, ci.pc.saturating_sub(1)))
                }
                b'n' => {
                    let (kind, name) = active
                        .and_then(|(index, ci)| call_name(s, index, ci))
                        .unwrap_or((c"", ptr::null()));
                    (*ar).name = name;
                    (*ar).namewhat = kind.as_ptr();
                }
                b'u' => {
                    (*ar).nups = if let Some(p) = p {
                        p.up.len() as u8
                    } else if f.tt == LUA_VCCL | 64 {
                        (*f.value.p.cast::<CClosure>()).count()
                    } else {
                        0
                    };
                    (*ar).nparams = p.map_or(0, |p| p.params);
                    (*ar).isvararg = p.is_none_or(is_vararg) as c_char;
                }
                b't' => {
                    (*ar).istailcall = active.is_some_and(|(_, ci)| ci.tail) as c_char;
                    (*ar).extraargs = active.map_or(0, |(_, ci)| ci.extraargs);
                }
                b'r' => {
                    let transfer = s
                        .hooks
                        .active
                        .filter(|t| active.is_some_and(|(i, _)| t.frame() == i));
                    (*ar).ftransfer = transfer.map_or(0, Transfer::first);
                    (*ar).ntransfer = transfer.map_or(0, Transfer::count);
                }
                b'f' => push_function = true,
                b'L' => push_lines = true,
                _ => valid = false,
            }
        }
    }
    if push_function {
        s.push(f);
    }
    if push_lines {
        // The '>' form popped its function. Reuse the result slot as
        // a root while allocating the unpublished line table.
        if !push_function {
            s.push(f);
        }
        let lines = valid_lines(s, f);
        if !push_function {
            s.top -= 1;
        }
        let Some(t) = lines else {
            return memory(s);
        };
        s.push(t);
    }
    unsafe { *ok = c_int::from(valid) };
    LUA_OK
}

impl lua_State {
    /// Byte-oriented source prefix for luaL_where and error(level).
    pub(crate) fn caller_location(&self, level: c_int) -> Option<([u8; IDSIZE], c_int)> {
        let index = self.calls.len().checked_sub(usize::try_from(level).ok()?)?;
        let ci = frame_at(self, index)?;
        let p = unsafe { &*prototype(self.slot(ci.base - 1))? };
        let line = line_at(p, ci.pc.saturating_sub(1));
        if line <= 0 {
            return None;
        }
        let source = p
            .source
            .value()
            .string()
            .map_or(&b"=?"[..], |st| unsafe { string_view(st).as_bytes() });
        Some((chunk_id(source), line))
    }

    pub(crate) fn active_name(&self) -> Option<(&'static CStr, &CStr)> {
        let (kind, name) = call_name(self, self.calls.len(), self.hooks.frame())?;
        Some((kind, unsafe { CStr::from_ptr(name) }))
    }
}
