// Lua 5.5.1 ldebug.c. A lua_Debug from a host can outlive its frame.
// Compare its token to the live chain before dereferencing any CallInfo.
use super::*;
use crate::{
    core::{lapi, lfunc::CClosure},
    defs::lobject::TValue,
};
use std::{
    ffi::CStr,
    ptr::{null, null_mut},
};

fn live(s: &lua_State, token: *mut CallInfo) -> Option<*mut CallInfo> {
    let mut ci = s.ci;
    unsafe {
        while !ci.is_null() && !(*ci).previous.is_null() {
            if ci == token {
                return Some(ci);
            }
            ci = (*ci).previous;
        }
    }
    None
}
unsafe fn pc(ci: *mut CallInfo, p: *mut RuntimeProto) -> Option<usize> {
    unsafe { position(p, (*ci).state.lua.savedpc).ok()?.checked_sub(1) }
}
fn local_name(p: &RuntimeProto, n: usize, at: usize) -> Option<*const c_char> {
    let var = p
        .locals
        .iter()
        .filter(|x| x.start as usize <= at && at < (x.end as usize))
        .nth(n.checked_sub(1)?)?;
    Some(unsafe { var.name.value().string_view()?.as_ptr().cast() })
}
unsafe fn local(s: &lua_State, ar: *const lua_Debug, n: i32) -> Option<(usize, *const c_char)> {
    if ar.is_null() || n == 0 {
        return None;
    }
    unsafe {
        let ci = live(s, (*ar).i_ci)?;
        let func = (*ci).func.ptr.offset_from_unsigned(s.stack.ptr);
        let lua = (*ci).is_lua();
        if n < 0 {
            if !lua || (*proto(ci).ok()?).flags & 1 == 0 {
                return None;
            }
            let count = usize::try_from((*ci).state.lua.nextraargs).ok()?;
            let i = n.unsigned_abs() as usize;
            if i > count {
                return None;
            }
            let slot = func.checked_sub(count)? + i - 1;
            return (slot < s.top_index()).then_some((slot, c"(vararg)".as_ptr()));
        }
        let n = n as usize;
        let slot = func.checked_add(n)?;
        if slot >= s.top_index() {
            return None;
        }
        if lua {
            let p = proto(ci).ok()?;
            if let Some(name) = local_name(&*p, n, pc(ci, p).unwrap_or(0)) {
                return Some((slot, name));
            }
        }
        if ci != s.ci && slot >= (*(*ci).next).func.ptr.offset_from_unsigned(s.stack.ptr) {
            return None;
        }
        Some((
            slot,
            if lua {
                c"(temporary)"
            } else {
                c"(C temporary)"
            }
            .as_ptr(),
        ))
    }
}
pub(crate) unsafe fn get_local(s: &mut lua_State, ar: *const lua_Debug, n: i32) -> *const c_char {
    unsafe {
        if ar.is_null() {
            return s
                .stack_value(-1)
                .and_then(TValue::lua_closure)
                .and_then(|cl| local_name(&*(*cl).prototype, n.try_into().ok()?, 0))
                .unwrap_or(null());
        }
        let Some((slot, name)) = local(s, ar, n) else {
            return null();
        };
        s.push(s.slot(slot));
        name
    }
}
pub(crate) unsafe fn set_local(s: &mut lua_State, ar: *const lua_Debug, n: i32) -> *const c_char {
    unsafe {
        let Some((slot, name)) = local(s, ar, n) else {
            return null();
        };
        let Some(value) = s.stack_value(-1) else {
            return null();
        };
        s.put(slot, value);
        s.pop_slots(1);
        name
    }
}

impl lua_State {
    pub(crate) fn caller_location(&self, level: i32) -> Option<([u8; 60], i32)> {
        let ar = lua_Debug::at(self, level)?;
        unsafe {
            let p = proto(ar.i_ci).ok()?;
            let line = line_at(p, pc(ar.i_ci, p)?);
            let source = (*p)
                .source
                .value()
                .string_view()
                .map_or(&b"=?"[..], |s| s.as_bytes());
            (line > 0).then(|| (ldebug::chunk_id(source), line))
        }
    }
    pub(crate) fn active_name(&self) -> Option<(&CStr, &CStr)> {
        let (kind, name) = unsafe { call_name(self, self.ci)? };
        Some((kind, unsafe { CStr::from_ptr(name) }))
    }
    pub(crate) fn extra_args(&self) -> u8 {
        unsafe { (((*self.ci).status >> 8) & 15) as u8 }
    }
    pub(crate) fn frame_count(&self) -> usize {
        let mut ci = self.ci;
        let mut count = 0usize;
        unsafe {
            while !ci.is_null() {
                count += 1;
                ci = (*ci).previous;
            }
        }
        count.saturating_sub(1)
    }
}

impl lua_Debug {
    pub(crate) fn function(&self, s: &lua_State) -> Option<TValue> {
        let ci = live(s, self.i_ci)?;
        Some(unsafe { (*(*ci).func.ptr).get() })
    }
    pub(crate) fn info(&mut self, s: &mut lua_State, what: &CStr) -> VmResult<bool> {
        let opts = what.to_bytes();
        let (ci, f, opts) = if let Some(rest) = opts.strip_prefix(b">") {
            let f = s.stack_value(-1).ok_or(LUA_ERRRUN)?;
            if f.tt & 15 != LUA_TFUNCTION {
                return Err(LUA_ERRRUN);
            }
            s.pop_slots(1);
            (null_mut(), f, rest)
        } else {
            let ci = live(s, self.i_ci).ok_or(LUA_ERRRUN)?;
            (ci, unsafe { (*(*ci).func.ptr).get() }, opts)
        };
        let status = if ci.is_null() {
            0
        } else {
            unsafe { (*ci).status }
        };
        let proto = f.lua_closure().map(|cl| unsafe { (*cl).prototype });
        let mut valid = true;
        for &opt in opts {
            unsafe {
                match opt {
                    b'S' => {
                        let src = if let Some(p) = proto {
                            self.linedefined = (*p).first as i32;
                            self.lastlinedefined = (*p).last as i32;
                            self.what = if self.linedefined == 0 {
                                c"main"
                            } else {
                                c"Lua"
                            }
                            .as_ptr();
                            if let Some(v) = (*p).source.value().string_view() {
                                self.source = v.as_ptr().cast();
                                v.as_bytes()
                            } else {
                                self.source = c"=?".as_ptr();
                                &b"=?"[..]
                            }
                        } else {
                            self.source = c"=[C]".as_ptr();
                            self.what = c"C".as_ptr();
                            self.linedefined = -1;
                            self.lastlinedefined = -1;
                            &b"=[C]"[..]
                        };
                        self.srclen = src.len();
                        self.short_src = ldebug::chunk_id(src);
                    }
                    b'l' => {
                        self.currentline = proto
                            .filter(|_| !ci.is_null())
                            .and_then(|p| pc(ci, p).map(|at| line_at(p, at)))
                            .unwrap_or(-1)
                    }
                    b'u' => {
                        if let Some(p) = proto {
                            self.nups = (&(*p).up).len() as u8;
                            self.isvararg = ((*p).flags & 3 != 0) as c_char;
                            self.nparams = (*p).params;
                        } else {
                            self.nups = if f.tt == (LUA_VCCL | 64) {
                                (*f.value.p.cast::<CClosure>()).count()
                            } else {
                                0
                            };
                            self.isvararg = 1;
                            self.nparams = 0;
                        }
                    }
                    b't' => {
                        self.istailcall = (status & CallInfo::TAIL != 0) as c_char;
                        self.extraargs = ((status >> 8) & 15) as u8;
                    }
                    b'n' => {
                        let (kind, name) = call_name(s, ci).unwrap_or((c"", null()));
                        self.namewhat = kind.as_ptr();
                        self.name = name;
                    }
                    b'r' => {
                        (self.ftransfer, self.ntransfer) = if status & CallInfo::HOOKED != 0 {
                            (s.ftransfer, s.ntransfer)
                        } else {
                            (0, 0)
                        };
                    }
                    b'f' | b'L' => (),
                    _ => valid = false,
                }
            }
        }
        if opts.contains(&b'f') {
            s.push(f);
        }
        if opts.contains(&b'L') {
            let l = s as *mut lua_State;
            unsafe {
                active::scope(l, &[f], || valid_lines(&mut *l, proto))?;
            }
        }
        Ok(valid)
    }
}
fn valid_lines(s: &mut lua_State, p: Option<*mut RuntimeProto>) -> VmResult<()> {
    let Some(p) = p else {
        s.push(TValue::NIL);
        return Ok(());
    };
    let Some(table) = s.try_alloc(|s| s.luaH_new(0, 0)) else {
        return Err(lapi::oom(s));
    };
    s.push(table);
    let t = table.table().ok_or(LUA_ERRRUN)?;
    let range = unsafe { usize::from((*p).flags & 3 != 0)..(&(*p).lines).len() };
    for at in range {
        let line = unsafe { line_at(p, at) };
        if line >= 0 {
            lapi::api_raw_put(s, t, TValue::integer(line.into()), TValue::boolean(true))?;
        }
    }
    Ok(())
}

#[cfg(feature = "c-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_getinfo(
    l: *mut lua_State,
    what: *const c_char,
    out: *mut lua_Debug,
    ok: *mut i32,
) -> i32 {
    unsafe {
        // Only i_ci is initialized by lua_getstack. A '>' query requires
        // no initialized fields. Preserve unrelated fields in either case.
        let mut ar = lua_Debug::blank();
        let options = CStr::from_ptr(what);
        let opts = options.to_bytes();
        if !opts.starts_with(b">") {
            ar.i_ci = (*out).i_ci;
        }
        match ar.info(&mut *l, options) {
            Err(rc) => rc,
            Ok(valid) => {
                macro_rules! copy { ($key:expr,$($field:ident),+) => {if opts.contains(&$key){$((*out).$field=ar.$field;)+}} }
                copy!(
                    b'S',
                    source,
                    srclen,
                    linedefined,
                    lastlinedefined,
                    what,
                    short_src
                );
                copy!(b'l', currentline);
                copy!(b'n', name, namewhat);
                copy!(b't', istailcall, extraargs);
                copy!(b'r', ftransfer, ntransfer);
                copy!(b'u', nups, nparams, isvararg);
                *ok = i32::from(valid);
                LUA_OK
            }
        }
    }
}

type Name = (&'static CStr, *const c_char);
fn find_set(p: &RuntimeProto, mut last: usize, reg: usize) -> Option<usize> {
    if matches!(p.code.get(last)?.op(), OP_MMBIN..=OP_MMBINK) {
        last = last.checked_sub(1)?;
    }
    let mut target = 0;
    let mut set = None;
    for (at, &i) in p.code[..last].iter().enumerate() {
        let a = i.a();
        let writes = match i.op() {
            OP_LOADNIL => (a..=a + i.b()).contains(&reg),
            OP_TFORCALL => reg >= a + 2,
            OP_CALL | OP_TAILCALL => reg >= a,
            OP_JMP => {
                if let Some(dest) = (at + 1).checked_add_signed(i.sj())
                    && dest <= last
                {
                    target = target.max(dest);
                }
                false
            }
            OP_MOVE..=OP_GETUPVAL
            | OP_GETTABUP..=OP_GETFIELD
            | OP_NEWTABLE..=OP_SHR
            | OP_UNM..=OP_CONCAT
            | OP_TESTSET
            | OP_FORLOOP
            | OP_FORPREP
            | OP_TFORLOOP
            | OP_CLOSURE..=OP_GETVARG => reg == a,
            _ => false,
        };
        if writes {
            set = (at >= target).then_some(at);
        }
    }
    set
}
fn constant(p: &RuntimeProto, k: usize) -> Option<*const c_char> {
    unsafe { Some(p.constants.get(k)?.string_view()?.as_ptr().cast()) }
}
fn up_name(p: &RuntimeProto, i: usize) -> *const c_char {
    unsafe {
        p.up.get(i)
            .and_then(|d| d.name.value().string_view())
            .map_or(c"?".as_ptr(), |v| v.as_ptr().cast())
    }
}
// MOVE chains strictly decrease the source register. Resolving a table
// operand or key uses only basic names and cannot recurse into more tables.
fn object_name(p: &RuntimeProto, mut at: usize, mut reg: usize, extended: bool) -> Option<Name> {
    loop {
        if let Some(name) = local_name(p, reg + 1, at) {
            return Some((c"local", name));
        }
        at = find_set(p, at, reg)?;
        let i = p.code[at];
        let key = || constant(p, i.c()).unwrap_or(c"?".as_ptr());
        return Some(match i.op() {
            OP_MOVE if i.b() < i.a() => {
                reg = i.b();
                continue;
            }
            OP_GETUPVAL => (c"upvalue", up_name(p, i.b())),
            OP_LOADK => (c"constant", constant(p, i.bx())?),
            OP_LOADKX => (
                c"constant",
                constant(p, (p.code.get(at + 1)?.0 >> 7) as usize)?,
            ),
            _ if !extended => return None,
            OP_SELF => (c"method", key()),
            OP_GETI => (c"field", c"integer index".as_ptr()),
            OP_GETTABUP | OP_GETFIELD | OP_GETTABLE | OP_GETVARG => {
                let table = if i.op() == OP_GETTABUP {
                    Some(up_name(p, i.b()))
                } else {
                    object_name(p, at, i.b(), false)
                        .filter(|v| v.0 == c"local" || v.0 == c"upvalue")
                        .map(|v| v.1)
                };
                let env = table.is_some_and(|name| unsafe { CStr::from_ptr(name) == c"_ENV" });
                let name = if matches!(i.op(), OP_GETTABLE | OP_GETVARG) {
                    object_name(p, at, i.c(), false)
                        .filter(|v| v.0 == c"constant")
                        .map_or(c"?".as_ptr(), |v| v.1)
                } else {
                    key()
                };
                (if env { c"global" } else { c"field" }, name)
            }
            _ => return None,
        });
    }
}

unsafe fn call_name(s: &lua_State, ci: *mut CallInfo) -> Option<Name> {
    unsafe {
        if ci.is_null() || (*ci).status & CallInfo::TAIL != 0 {
            return None;
        }
        caller_name(s, (*ci).previous)
    }
}
unsafe fn caller_name(s: &lua_State, caller: *mut CallInfo) -> Option<Name> {
    use crate::core::ltm::*;
    unsafe {
        if caller.is_null() {
            return None;
        }
        if (*caller).status & CallInfo::HOOKED != 0 {
            return Some((c"hook", c"?".as_ptr()));
        }
        if (*caller).status & CallInfo::FIN != 0 {
            return Some((c"metamethod", c"__gc".as_ptr()));
        }
        if !(*caller).is_lua() {
            return None;
        }
        let p = proto(caller).ok()?;
        let at = pc(caller, p)?;
        let p = &*p;
        let i = *p.code.get(at)?;
        let event = match i.op() {
            OP_CALL | OP_TAILCALL => return object_name(p, at, i.a(), true),
            OP_TFORCALL => return Some((c"for iterator", c"for iterator".as_ptr())),
            OP_SELF | OP_GETTABUP..=OP_GETFIELD => TM_INDEX,
            OP_SETTABUP..=OP_SETFIELD => TM_NEWINDEX,
            OP_MMBIN..=OP_MMBINK => i.c(),
            OP_UNM => TM_UNM,
            OP_BNOT => TM_UNM + 1,
            OP_LEN => TM_LEN,
            OP_CONCAT => TM_CONCAT,
            OP_EQ => TM_EQ,
            OP_LT | OP_LTI | OP_GTI => TM_LT,
            OP_LE | OP_LEI | OP_GEI => TM_LE,
            OP_CLOSE | OP_RETURN => TM_CLOSE,
            _ => return None,
        };
        let name = (&(*s.global).tm_names).get(event)?.string_view()?;
        Some((c"metamethod", name.as_ptr().add(2).cast()))
    }
}

impl lua_State {
    pub(in crate::core) fn operand_name(
        &self,
        operation: &[u8],
        bad: TValue,
    ) -> Option<(&CStr, &CStr)> {
        unsafe {
            let ci = self.ci;
            if !(*ci).is_lua() {
                return None;
            }
            let p = proto(ci).ok()?;
            let at = pc(ci, p)?;
            let p = &*p;
            let i = *p.code.get(at)?;
            let (kind, name) = if operation == b"call" {
                caller_name(self, ci)?
            } else {
                let reg = match i.op() {
                    OP_GETTABUP | OP_SETTABUP => {
                        let index = if i.op() == OP_GETTABUP { i.b() } else { i.a() };
                        return Some((c"upvalue", CStr::from_ptr(up_name(p, index))));
                    }
                    OP_GETTABLE | OP_GETI | OP_GETFIELD | OP_SELF | OP_UNM | OP_BNOT | OP_LEN => {
                        i.b()
                    }
                    OP_SETTABLE | OP_SETI | OP_SETFIELD | OP_MMBINI | OP_MMBINK => i.a(),
                    OP_MMBIN => {
                        let left = self.base_index() + i.a();
                        if left >= self.top_index() {
                            return None;
                        }
                        if self.slot(left).number().is_none()
                            || (operation == b"integer conversion"
                                && crate::core::lobject::tointegerns(self.slot(left)).is_none())
                        {
                            i.a()
                        } else {
                            i.b()
                        }
                    }
                    OP_CONCAT => {
                        let top = self.top_index().checked_sub(self.base_index())?;
                        let lhs = top.checked_sub(2)?;
                        let x = self.slot(self.base_index() + lhs);
                        if x.string().is_some() || x.number().is_some() {
                            lhs + 1
                        } else {
                            lhs
                        }
                    }
                    _ => return None,
                };
                let slot = self.base_index() + reg;
                if slot >= self.top_index() || self.slot(slot).tt != bad.tt {
                    return None;
                }
                object_name(p, at, reg, true)?
            };
            Some((kind, CStr::from_ptr(name)))
        }
    }
    pub(in crate::core) fn close_name(&self, index: usize) -> &CStr {
        unsafe {
            let mut ar = lua_Debug::blank();
            ar.i_ci = self.ci;
            local(self, &ar, index as i32).map_or(c"?", |(_, name)| CStr::from_ptr(name))
        }
    }
}
