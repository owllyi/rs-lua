use super::{
    lgc::{Heap, SharedHeap},
    lmem::{AllocControl, Allocator},
};
use crate::defs::lobject::{GCObject, Value};
use crate::defs::lobject::{StackValue, TValue};
use crate::ffi::lua::*;
use std::ffi::{c_int, c_uint, c_void};
use std::ptr::{addr_of_mut, null_mut};

const EXTRA_STACK: usize = 5;
const BASIC_STACK_SIZE: usize = 2 * LUA_MINSTACK;
// The official internal API test build overrides LUAI_MAXSTACK in ltests.h.
#[cfg(feature = "api-probe")]
pub(crate) const LUAI_MAXSTACK: usize = 68_000;
#[cfg(not(feature = "api-probe"))]
pub(crate) const LUAI_MAXSTACK: usize = 1_000_000;
// Separate from the five physical scratch slots. A first overflow must
// still leave room to construct a message and run its protected handler.
const ERROR_STACK_SIZE: usize = LUAI_MAXSTACK + 200;
const _: () = assert!(ERROR_STACK_SIZE + EXTRA_STACK < (1 << 21) - 1);

enum StackFailure {
    Memory,
    Overflow,
    InHandler,
}

/// Per-VM values shared by the main thread and all of its children.
/// These fields are immutable after initialization. Mutable allocator
/// accounting lives in its own control block, outside this borrow.
pub(crate) struct VmData {
    pub alloc: Allocator,
    pub registry: TValue,
    pub seed: c_uint,
    pub main: *mut lua_State,
}

pub(super) struct SharedState {
    data: VmData,
    pub(super) storage: Heap,
}

#[repr(C)]
struct MainBlock {
    control: AllocControl,
    storage: SharedState,
    extra: usize,
    thread: lua_State,
}
const _: () = assert!(
    std::mem::offset_of!(MainBlock, thread) - std::mem::offset_of!(MainBlock, extra)
        == size_of::<usize>()
);

// The GC header is outside the public state. Marking a live thread cannot
// invalidate a borrow of the state which triggered the collection.
#[repr(C)]
pub(crate) struct ThreadBlock {
    pub gc: GCObject,
    pub gray: *mut GCObject,
    pub revisit: *mut ThreadBlock,
    extra: usize,
    pub thread: lua_State,
}
const _: () = assert!(
    std::mem::offset_of!(ThreadBlock, thread) - std::mem::offset_of!(ThreadBlock, extra)
        == size_of::<usize>()
);
impl TValue {
    pub fn as_thread(self) -> Option<*mut lua_State> {
        unsafe {
            match self.tt {
                LUA_TTHREAD => Some(self.value.p.cast()),
                tt if tt == LUA_TTHREAD | 64 => {
                    Some(addr_of_mut!((*self.value.p.cast::<ThreadBlock>()).thread))
                }
                _ => None,
            }
        }
    }
}

/// Indices stay valid if lua_Alloc moves the stack. No references into it
/// may outlive a call to the host or a stack resize.
#[repr(C)]
pub(crate) struct lua_State {
    pub openupval: *mut super::lfunc::UpVal,
    stack: *mut StackValue,
    granted: u32,
    capacity: u32,
    // T.reallocstack can ask for fewer slots than the interpreter needs
    // to restore the caller's register file. Keep that mandatory storage
    // out of the next geometric growth calculation.
    #[cfg(feature = "stack-probe")]
    growth_base: usize,
    pub base: usize,
    pub top: usize,
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    pub(super) tbclist: u32,
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    pub errfunc: Option<std::num::NonZeroU32>,
    pub depth: u32,
    pub status: c_int,
    identity_ptr: *mut c_void,
    pub caller: *mut lua_State,
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    pub calls: super::ldo::CallStack,
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    pub hooks: super::lhooks::Hooks,
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    pub co: super::lresume::Coroutine,
    pub heap: SharedHeap,
}

impl std::ops::Deref for lua_State {
    type Target = VmData;
    #[inline]
    fn deref(&self) -> &VmData {
        // SAFETY: the main block outlives every state. SharedHeap borrows
        // only storage, disjoint from this immutable metadata.
        unsafe { &(*self.heap.0).data }
    }
}

impl lua_State {
    #[inline]
    pub(super) fn gc_bytes(&self) -> usize {
        // The main thread lives in MainBlock. Its logical GC charge follows
        // Lua 5.5.1's sizeof(LX) on the default 64-bit ABI. Child threads
        // are separately allocated and charged at their actual block size.
        const LUA55_MAIN_LX_BYTES: usize = 216;
        let header = if cfg!(target_pointer_width = "64") && std::ptr::eq(self, self.main) {
            LUA55_MAIN_LX_BYTES
        } else {
            size_of::<ThreadBlock>()
        };
        let bytes = header + (self.capacity() + EXTRA_STACK) * size_of::<StackValue>();
        #[cfg(any(feature = "c-api", feature = "rust-api"))]
        let bytes = bytes + self.calls.storage_bytes();
        bytes
    }

    #[inline]
    fn capacity(&self) -> usize {
        self.capacity as usize
    }

    #[inline]
    pub(crate) fn identity(&self) -> TValue {
        let p = self.identity_ptr;
        TValue {
            tt: if p == self.main.cast() {
                LUA_TTHREAD
            } else {
                LUA_TTHREAD | 64
            },
            value: Value { p },
        }
    }

    pub(super) fn initialize_registry(&mut self, r: TValue) {
        // SAFETY: only the unexposed main thread exists during state
        // initialization. No metadata borrow crosses this one assignment.
        assert!(std::ptr::eq(self.main, self) && self.registry.tt == LUA_TNIL);
        unsafe {
            (*self.heap.0).data.registry = r;
        }
    }

    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    pub(super) fn error_slot(&self, index: c_int) -> Option<std::num::NonZeroU32> {
        if index == 0 {
            return None;
        }
        let slot = self.index(index)?;
        std::num::NonZeroU32::new(u32::try_from(slot).ok()?.checked_add(1)?)
    }

    fn empty(heap: *mut SharedState, identity_ptr: *mut c_void) -> Self {
        Self {
            openupval: null_mut(),
            heap: SharedHeap(heap),
            granted: 0,
            stack: null_mut(),
            capacity: 0,
            #[cfg(feature = "stack-probe")]
            growth_base: 0,
            base: 1,
            top: 0,
            #[cfg(any(feature = "c-api", feature = "rust-api"))]
            tbclist: 0,
            #[cfg(any(feature = "c-api", feature = "rust-api"))]
            errfunc: None,
            identity_ptr,
            status: 0,
            caller: null_mut(),
            depth: 0,
            #[cfg(any(feature = "c-api", feature = "rust-api"))]
            calls: Default::default(),
            #[cfg(any(feature = "c-api", feature = "rust-api"))]
            hooks: Default::default(),
            #[cfg(any(feature = "c-api", feature = "rust-api"))]
            co: Default::default(),
        }
    }
    #[inline]
    pub(super) fn has_space(&self, extra: usize) -> bool {
        self.top.saturating_add(extra) < self.capacity()
    }

    /// Non-throwing checks (including lua_checkstack) report only success.
    #[inline]
    pub fn reserve(&mut self, extra: usize) -> bool {
        let needed = self.top.saturating_add(extra);
        self.has_space(extra) || self.grow_stack(needed).is_ok()
    }

    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    pub(crate) fn reserve_results(&mut self, extra: usize) -> bool {
        // A rejected transfer is reported by coroutine.resume as a pair of
        // ordinary values. It does not need the VM's emergency error stack.
        self.top.saturating_add(extra) <= LUAI_MAXSTACK && self.reserve(extra)
    }

    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    pub(super) fn finalizer_space(&mut self) -> bool {
        let alloc = self.alloc;
        self.co.ncalls < super::ldo::MAX_C_CALLS - 2
            && self.calls.reserve_finalizer(&alloc)
            && (self.capacity().saturating_sub(self.top) >= BASIC_STACK_SIZE
                || (self.top + BASIC_STACK_SIZE <= LUAI_MAXSTACK && self.reserve(BASIC_STACK_SIZE)))
    }

    pub(crate) fn api_reserve(&mut self, extra: usize) -> bool {
        if !self.reserve(extra) {
            return false;
        }
        self.note_reservation(extra);
        true
    }

    /// The caller has obtained physical storage for at least this many
    /// extra slots. Private scratch space is not part of the public grant.
    #[inline]
    pub(crate) fn note_reservation(&mut self, extra: usize) {
        debug_assert!(self.top + extra <= self.capacity());
        let top = self.top + extra;
        #[cfg(any(feature = "c-api", feature = "rust-api"))]
        {
            if self.co.hook_yield {
                // A host inspecting a suspended hook extends this Lua
                // activation's visible register range until it returns.
                self.hooks.extend_top(top, self.calls.ci());
            }
            let frame = self.calls.ci();
            if frame.base() != 0 && frame.limit() == 0 {
                // An active C caller owns this grant, including reservations
                // in the emergency stack. Save it with the caller across
                // nested calls and discard it when the caller unwinds.
                frame.grant_top = frame.grant_top.max(top as u32);
                return;
            }
        }
        // A host can explicitly collect before using its reserved slots.
        self.granted = self.granted.max(top as u32);
    }

    /// VM callers need the exact error status and a rooted error object.
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[inline]
    pub(crate) fn check_stack(&mut self, extra: usize) -> Result<(), c_int> {
        let needed = self.top.saturating_add(extra);
        if self.has_space(extra) {
            return Ok(());
        }
        self.grow_stack(needed).map_err(|why| self.stack_error(why))
    }

    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[cold]
    fn stack_error(&mut self, why: StackFailure) -> c_int {
        use super::lvm::runtime::{error, memory};
        match why {
            StackFailure::Memory => memory(self),
            StackFailure::Overflow => {
                // luaG_runerror runs a pending step before allocating the
                // diagnostic. At this point the emergency stack is live and
                // every failing frame is still rooted. Unwinding first would
                // compute the next pause from a much smaller stack.
                self.luaC_checkGC();
                error(self, b"stack overflow")
            }
            StackFailure::InHandler => {
                let Some(msg) = self.luaS_newlstr(b"error in error handling") else {
                    return memory(self);
                };
                self.push(msg);
                LUA_ERRERR
            }
        }
    }

    #[cold]
    fn grow_stack(&mut self, needed: usize) -> Result<(), StackFailure> {
        if self.capacity() > LUAI_MAXSTACK {
            return Err(StackFailure::InHandler);
        }
        let overflow = needed > LUAI_MAXSTACK;
        let cap = if overflow {
            ERROR_STACK_SIZE
        } else {
            #[cfg(feature = "stack-probe")]
            let base = self.growth_base;
            #[cfg(not(feature = "stack-probe"))]
            let base = self.capacity();
            needed.max(base + (base >> 1)).min(LUAI_MAXSTACK)
        };
        if !self.resize_stack(cap) {
            return Err(StackFailure::Memory);
        }
        if overflow {
            Err(StackFailure::Overflow)
        } else {
            Ok(())
        }
    }

    /// Leave emergency mode only after the protected call has unwound.
    /// Preserve room previously granted to native callers by lua_checkstack.
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    pub(crate) fn restore_stack_limit(&mut self) {
        // A protected error can abandon both a million-slot stack and a
        // long chain of calls. Size the remaining stack from live frames,
        // including those still running in an outer error handler.
        self.calls.shrink_spare(self.alloc);
        self.shrink_stack();
    }

    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    pub(super) fn trim_after_collection(&mut self) {
        // Do not leave emergency mode mid-handler during a collection.
        if self.capacity() <= LUAI_MAXSTACK {
            self.shrink_stack();
        }
    }

    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    fn shrink_stack(&mut self) {
        if self.capacity() <= 3 * LUA_MINSTACK {
            return;
        }
        let mut keep = (self.granted as usize).max(self.top).max(LUA_MINSTACK);
        // SAFETY: open captures are ordered by descending stack level.
        // A hook can expose fewer slots than a suspended capture needs.
        if !self.openupval.is_null() {
            keep = keep.max(unsafe { (*self.openupval).level() } + 1);
        }
        for frame in (0..self.calls.len())
            .filter_map(|i| self.calls.get(i))
            .chain(std::iter::once(self.calls.frame()))
        {
            keep = keep
                .max(frame.reserved_top())
                .max(frame.base() + LUA_MINSTACK);
        }
        // Keep a spare slot when possible. A grant at the exact ceiling
        // must survive even when the physical emergency reserve is released.
        if keep > LUAI_MAXSTACK {
            return;
        }
        let in_use = (keep + 1).min(LUAI_MAXSTACK);
        if self.capacity() > (3 * in_use).min(LUAI_MAXSTACK) {
            self.resize_stack((2 * in_use).min(LUAI_MAXSTACK));
        }
    }

    pub(super) fn open_location(&self, level: usize) -> *mut StackValue {
        assert!(level < self.capacity() + EXTRA_STACK);
        // SAFETY: stack capacity includes initialized scratch slots.
        unsafe { self.stack.add(level) }
    }

    fn resize_stack(&mut self, cap: usize) -> bool {
        // The open list is ordered by descending stack offset. Never
        // shrink away its highest cell, even during emergency recovery.
        if !self.openupval.is_null() && unsafe { (*self.openupval).level() } >= cap + EXTRA_STACK {
            return false;
        }
        // The allocator cannot re-enter this state. Commit both fields only
        // after a successful allocation and initialize all new slots.
        let old = if self.capacity() == 0 {
            0
        } else {
            self.capacity() + EXTRA_STACK
        };
        let ptr = unsafe { self.alloc.resize(self.stack, old, cap + EXTRA_STACK) };
        if ptr.is_null() {
            return false;
        }
        for i in old..cap + EXTRA_STACK {
            unsafe { ptr.add(i).write(StackValue::EMPTY) }
        }
        self.stack = ptr;
        self.granted = self.granted.min(cap as u32);
        self.capacity = cap as u32;
        // luaD_reallocstack/correctstack. Rebuild even on same-address
        // realloc: pointers derived from the old allocation are invalid.
        // Failure returned before commit and leaves every pointer valid.
        let mut uv = self.openupval;
        while !uv.is_null() {
            // SAFETY: live cells are separate nonmoving allocations and
            // their absolute indices fit the newly committed stack.
            unsafe {
                (*uv).location = self.open_location((*uv).level());
                uv = (*uv).next;
            }
        }
        #[cfg(feature = "stack-probe")]
        {
            self.growth_base = cap;
        }
        true
    }

    pub fn index(&self, idx: c_int) -> Option<usize> {
        if idx > 0 {
            let i = self.base + (idx - 1) as usize;
            (i < self.top).then_some(i)
        } else {
            // The stack fits in isize. A negative offset is below top,
            // and the signed comparison rejects positions below base.
            let i = self.top as isize + idx as isize;
            (idx != 0 && i >= self.base as isize).then_some(i as usize)
        }
    }
    pub fn stack_value(&self, idx: c_int) -> Option<TValue> {
        // SAFETY: index() proves base <= i < top, including error scratch
        // slots. resize_stack initializes every physical slot. Copy the
        // value immediately so no reference survives stack relocation.
        self.index(idx)
            .map(|i| unsafe { (*self.stack.add(i)).get() })
    }
    /// A rooted window of the stack. The borrow prevents reallocation
    /// or a collection through this state while the slice is in use.
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[inline]
    pub(crate) fn live_slots(&self, start: usize, end: usize) -> &[StackValue] {
        assert!(start < end && end <= self.top && end <= self.capacity() + EXTRA_STACK);
        // SAFETY: an active state has initialized all slots through top.
        unsafe { std::slice::from_raw_parts(self.stack.add(start), end - start) }
    }

    /// Called exclusively by atomic GC after all live roots were traced.
    /// The stack allocation is separate from the thread header and no
    /// borrowed slots can survive a collection. Preserve close links.
    pub(super) unsafe fn clear_dead_stack(&self) {
        if !self.stack.is_null() {
            for n in self.top..self.capacity() + EXTRA_STACK {
                unsafe { (*self.stack.add(n)).set_nil() }
            }
        }
    }

    #[cfg(any(feature = "rust-api", feature = "c-api"))]
    #[inline]
    pub(super) fn registers(&mut self, limit: usize) -> *mut StackValue {
        assert!(limit <= self.capacity());
        self.stack
    }

    #[inline]
    pub fn slot(&self, i: usize) -> TValue {
        assert!(i < self.capacity() + EXTRA_STACK);
        // SAFETY: the release assertion covers the initialized scratch area.
        unsafe { (*self.stack.add(i)).get() }
    }
    #[inline]
    fn slot_mut(&mut self, i: usize) -> &mut StackValue {
        assert!(i < self.capacity() + EXTRA_STACK);
        // SAFETY: the index is checked above. set preserves the close-list
        // delta. The borrow prevents stack changes until the write ends.
        unsafe { &mut *self.stack.add(i) }
    }
    #[inline]
    pub fn put(&mut self, i: usize, v: TValue) {
        self.slot_mut(i).set(v)
    }
    #[inline]
    pub(super) fn clear_slots(&mut self, start: usize, end: usize) {
        for i in start..end {
            self.slot_mut(i).set_nil()
        }
    }
    pub fn push(&mut self, v: TValue) {
        // Normal callers reserve space first. Error propagation may use the
        // physical scratch slots even when growth itself has just failed.
        self.put(self.top, v);
        self.top += 1;
    }
    #[inline]
    pub fn set_top(&mut self, new: usize) {
        #[cfg(feature = "vm-profile")]
        if new > self.top {
            count_vm!(StackGrow);
            count_vm!(NilSlots, (new - self.top) as u64);
        } else if new < self.top {
            count_vm!(StackShrink);
        }
        if new < self.top && !self.openupval.is_null() {
            self.luaF_closeupval(new)
        }
        assert!(new >= self.base && new <= self.capacity());
        // The largest allocation includes emergency slots. Establish the
        // upper bound once so capacity + EXTRA_STACK cannot wrap in put.
        assert!(self.capacity() <= ERROR_STACK_SIZE);
        self.clear_slots(self.top, new);
        self.top = new;
    }
}

pub(crate) unsafe fn new_state(
    f: Option<lua_Alloc>,
    ud: *mut c_void,
    seed: c_uint,
) -> *mut lua_State {
    let Some(f) = f else { return null_mut() };
    let size = size_of::<MainBlock>();
    let main = unsafe { f(ud, null_mut(), LUA_TTHREAD as usize, size) }.cast::<MainBlock>();
    if main.is_null() {
        return null_mut();
    }
    let control = unsafe { addr_of_mut!((*main).control) };
    let alloc = Allocator(control);
    unsafe {
        control.write(AllocControl {
            f,
            ud,
            live: size,
            remembered: Default::default(),
        });
        addr_of_mut!((*main).extra).write(0);
    }
    let heap = unsafe { addr_of_mut!((*main).storage) };
    let l = unsafe { addr_of_mut!((*main).thread) };
    unsafe {
        heap.write(SharedState {
            storage: Heap::new(),
            data: VmData {
                alloc,
                seed,
                registry: TValue::NIL,
                main: l,
            },
        });
    }
    let mut thread = lua_State::empty(heap, l.cast());
    if !thread.reserve(BASIC_STACK_SIZE) {
        unsafe { alloc.resize(main, 1, 0) };
        return null_mut();
    }
    thread.top = 1; // slot 0 holds the initial call frame's function
    let Some(msg) = thread.luaS_newlstr(b"not enough memory") else {
        thread.heap.close(alloc);
        unsafe {
            alloc.resize(thread.stack, thread.capacity() + EXTRA_STACK, 0);
            alloc.resize(main, 1, 0);
        }
        return null_mut();
    };
    thread.heap.memerrmsg = msg;
    thread.heap.fix_string(msg);
    unsafe {
        l.write(thread);
        #[cfg(any(feature = "c-api", feature = "rust-api"))]
        if (*l).luaT_init().is_none() {
            close_state(l);
            return null_mut();
        }
        if (*l).init_registry(l).is_none() {
            close_state(l);
            return null_mut();
        }
        l
    }
}

pub(crate) unsafe fn close_state(l: *mut lua_State) {
    unsafe {
        let l = (&*l).main;
        let main = l
            .byte_sub(std::mem::offset_of!(MainBlock, thread))
            .cast::<MainBlock>();
        #[cfg(any(feature = "c-api", feature = "rust-api"))]
        {
            (*(*l).heap.raw()).closing = true;
            if (*l).tbclist() != 0 {
                let _ = super::lfunc::luaF_close(l, 1, LUA_OK);
            }
            (*l).luaC_closefinalizers();
        }
        let alloc = (&*l).alloc;
        #[cfg(any(feature = "c-api", feature = "rust-api"))]
        {
            (*l).calls.release(alloc);
            (*l).co.release();
        }
        (*l).heap.close(alloc);
        alloc.resize((*l).stack, (*l).capacity() + EXTRA_STACK, 0);
        alloc.resize(main, 1, 0);
    }
}
#[cfg(any(feature = "c-api", feature = "rust-api"))]
impl lua_State {
    #[inline]
    pub(crate) fn tbclist(&self) -> usize {
        self.tbclist as usize
    }
    // Zero deltas bridge gaps larger than the 16-bit link field. Only
    // absolute indices survive a stack relocation.
    pub fn mark_close(&mut self, level: usize) {
        const MAX: usize = u16::MAX as usize;
        assert!(self.tbclist() < level && level < self.top);
        unsafe {
            while level - self.tbclist() > MAX {
                self.tbclist += MAX as u32;
                (*self.stack.add(self.tbclist())).delta = 0;
            }
            (*self.stack.add(level)).delta = (level - self.tbclist()) as u16;
        }
        self.tbclist = level as u32;
    }
    pub fn pop_close(&mut self) -> usize {
        let at = self.tbclist();
        unsafe {
            let delta = (*self.stack.add(at)).delta as usize;
            assert!(delta > 0 && delta <= at);
            let mut next = at - delta;
            while next > 0 && (*self.stack.add(next)).delta == 0 {
                next -= u16::MAX as usize;
            }
            self.tbclist = next as u32;
        }
        at
    }
}
impl ThreadBlock {
    pub(super) unsafe fn free(block: *mut Self, alloc: Allocator) {
        unsafe {
            let state = &mut (*block).thread;
            #[cfg(any(feature = "c-api", feature = "rust-api"))]
            {
                state.calls.release(alloc);
                state.co.release();
            }
            alloc.resize(state.stack, state.capacity() + EXTRA_STACK, 0);
            alloc.resize(block, 1, 0);
        }
    }
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn rs_newthread(l: *mut lua_State) -> *mut lua_State {
    let l = crate::core::active::resolve(l);
    unsafe { rs_newthread_impl(l) }
}

#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) unsafe fn rs_newthread_impl(l: *mut lua_State) -> *mut lua_State {
    unsafe { new_thread(l) }
}

#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) unsafe fn new_thread(l: *mut lua_State) -> *mut lua_State {
    let s = unsafe { &mut *l };
    s.luaC_checkGC();
    unsafe {
        let Some(p) = s.try_alloc(|s| {
            let p = s.alloc.new_block::<ThreadBlock>(LUA_TTHREAD);
            (!p.is_null()).then_some(p)
        }) else {
            s.push(s.heap.memerrmsg);
            return null_mut();
        };
        let mut child = lua_State::empty(s.heap.0, p.cast());
        // The initial stack belongs to a detached child. In contrast,
        // existing stack relocation must not run emergency GC.
        if s.try_alloc(|_| child.reserve(BASIC_STACK_SIZE).then_some(()))
            .is_none()
        {
            s.alloc.resize(p, 1, 0);
            s.push(s.heap.memerrmsg);
            return null_mut();
        }
        child.hooks = s.hooks.child();
        child.top = 1;
        // Copy the main thread's extraspace, not the creator's. Treat its
        // bits as possibly uninitialised storage, just as memcpy does.
        addr_of_mut!((*p).gc).write(GCObject::new(LUA_TTHREAD));
        addr_of_mut!((*p).gray).write(null_mut());
        addr_of_mut!((*p).revisit).write(null_mut());
        let extra = s.main.cast::<usize>().sub(1);
        std::ptr::copy_nonoverlapping(extra, addr_of_mut!((*p).extra), 1);
        let value = s.heap.link(p.cast());
        s.push(value);
        let t = addr_of_mut!((*p).thread);
        t.write(child);
        t
    }
}

#[cfg(feature = "stack-probe")]
#[cfg_attr(any(feature = "c-api", not(feature = "rust-api")), unsafe(no_mangle))]
unsafe extern "C" fn rs_test_ncalls(l: *const lua_State) -> i32 {
    // SAFETY: the test host reads the currently executing callback's thread.
    i32::from(unsafe { (*l).co.ncalls })
}

// Test host only. The first two T.stacklevel results are absolute slot
// counts, unlike lua_gettop, which is relative to the active call.
#[cfg(feature = "stack-probe")]
#[cfg_attr(any(feature = "c-api", not(feature = "rust-api")), unsafe(no_mangle))]
unsafe extern "C" fn rs_test_stacklevel(l: *const lua_State, capacity: bool) -> usize {
    // SAFETY: called only on the live state inside its own C callback.
    let s = unsafe { &*l };
    if capacity { s.capacity() } else { s.top }
}

#[cfg(feature = "stack-probe")]
#[cfg_attr(any(feature = "c-api", not(feature = "rust-api")), unsafe(no_mangle))]
unsafe extern "C" fn rs_test_reallocstack(l: *mut lua_State, n: usize) -> bool {
    let l = crate::core::active::resolve(l);
    // SAFETY: private test callback only. Keep live registers of every
    // suspended caller, including those above a variable-result top.
    let s = unsafe { &mut *l };
    let Some(cap) = s.top.checked_add(n).filter(|&n| n <= LUAI_MAXSTACK) else {
        return false;
    };
    // Lua C permits the test helper to cut across temporarily unused
    // registers. This VM restores the entire caller frame after a CALL.
    // Preserve that floor while physically removing all spare stack slots.
    let required = (0..s.calls.len())
        .filter_map(|i| s.calls.get(i))
        .chain(std::iter::once(s.calls.frame()))
        .fold(cap, |size, f| size.max(f.reserved_top()));
    if !s.resize_stack(required) {
        return false;
    }
    s.growth_base = cap;
    true
}

#[cfg(feature = "stack-probe")]
impl lua_State {
    pub(super) fn valid_stack_layout(&self) -> bool {
        if self.stack.is_null()
            || self.base == 0
            || self.base > self.top
            || self.top > self.capacity() + EXTRA_STACK
            || self.tbclist() >= self.top
            || self.capacity() > ERROR_STACK_SIZE
            || self.granted as usize > self.capacity()
        {
            return false;
        }
        let mut cursor = self.tbclist();
        while cursor != 0 {
            // SAFETY: strictly decreasing indices, initially below top.
            let delta = unsafe { (*self.stack.add(cursor)).delta } as usize;
            if delta == 0 && cursor == self.tbclist() {
                return false;
            }
            let Some(next) = cursor.checked_sub(if delta == 0 { u16::MAX as usize } else { delta })
            else {
                return false;
            };
            cursor = next;
        }
        (0..self.calls.len())
            .filter_map(|i| self.calls.get(i))
            .chain(std::iter::once(self.calls.frame()))
            .all(|frame| {
                frame.base() <= self.capacity() + EXTRA_STACK
                    && frame.reserved_top() <= self.capacity() + EXTRA_STACK
                    && (frame.base() == 0 || frame.func() < frame.base())
            })
    }
}

/// Transfer live stack values without allocation or callbacks.
/// Both states must be live and share a VM. The caller reserves destination space.
pub(crate) unsafe fn move_values(from: *mut lua_State, to: *mut lua_State, n: c_int) {
    if from == to || n <= 0 {
        return;
    }
    let (src, dst) = unsafe { (&mut *from, &mut *to) };
    let n = n as usize;
    assert!(src.main == dst.main && n <= src.top - src.base);
    src.top -= n;
    for k in 0..n {
        dst.push(src.slot(src.top + k));
    }
}

impl lua_State {
    /// Update the callback and its context together, even during a warning.
    pub(crate) fn set_warning(&mut self, f: Option<lua_WarnFunction>, ud: *mut c_void) {
        self.heap.ud_warn = ud;
        self.heap.warnf = f;
    }
}
