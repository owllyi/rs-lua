// Control flow follows Lua 5.5.1 lvm.c (luaV_execute, luaV_finishOp)
// and ldo.c (precall, pretailcall, poscall). See the Lua MIT notice.
// Only stack offsets survive callbacks or a collection. The active frame's
// function slot roots its closure and immutable bytecode.
use super::*;
use crate::core::ldo::{luaD_precall_lua, luaD_pretailcall, tryfuncTM};
use std::sync::atomic::Ordering::Relaxed;

pub(crate) unsafe fn luaV_execute(
    l: *mut lua_State,
    f: TValue,
    nargs: usize,
) -> Result<usize, c_int> {
    let s = unsafe { &mut *l };
    let stop = s.calls.len();
    let ci = s.calls.frame();
    debug_assert_eq!(s.top, ci.func() + 1 + nargs);
    let cl = f.lua_closure().ok_or_else(|| bad(s))?;
    // SAFETY: the function slot roots the prototype through this read.
    let layout = FrameLayout::from(unsafe { &*(*cl).prototype });
    luaD_precall_lua(s, ci.func(), layout, None, ci.extraargs)?;
    unsafe { run(l, stop, false, true) }
}

#[inline]
fn branch(
    s: &mut lua_State,
    p: *const RuntimeProto,
    pc: usize,
    take: bool,
) -> Result<usize, c_int> {
    let j = unsafe { (&*p).code.get(pc) }
        .filter(|w| w.op() == OP_JMP)
        .ok_or_else(|| bad(s))?;
    if take {
        (pc + 1).checked_add_signed(j.sj()).ok_or_else(|| bad(s))
    } else {
        Ok(pc + 1)
    }
}

// Resume after a host call, a suspended hook, a closing method or a
// metamethod. Completion consumes the pending result exactly once.
pub(crate) unsafe fn luaV_resume(l: *mut lua_State, stop: usize) -> Result<usize, c_int> {
    let s = unsafe { &mut *l };
    let ci = s.calls.frame();
    let cl = s.slot(ci.base() - 1).lua_closure().ok_or_else(|| bad(s))?;
    let p = unsafe { (*cl).prototype };
    let at = ci.pc().checked_sub(1).ok_or_else(|| bad(s))?;
    let w = *unsafe { (&*p).code.get(at) }.ok_or_else(|| bad(s))?;
    let a = ci.base() + w.a();
    let hook = s.co.hook_yield;
    let mut next = ci.pc();
    if hook {
        s.co.hook_yield = false;
        s.hooks.resume_hook();
        if !lhooks::uses_top(w) {
            s.top = s.top.min(ci.limit())
        }
        next = at;
    } else {
        match w.op() {
            OP_RETURN => {
                s.top = a + ci.nres as usize;
                next = at;
            }
            OP_CLOSE => next = at,
            OP_CALL | OP_TAILCALL | OP_TFORCALL | OP_SETTABLE | OP_SETTABUP | OP_SETFIELD
            | OP_SETI => {}
            OP_CONCAT => {
                if s.top < a + 3 {
                    return Err(bad(s));
                }
                let value = s.slot(s.top - 1);
                s.top -= 2;
                s.put(s.top - 1, value);
                let n = s.top - a;
                unsafe { luaV_concat(l, a, n)? }
            }
            OP_EQ | OP_LT | OP_LE | OP_LTI | OP_LEI | OP_GTI | OP_GEI => {
                // luaV_finishOp does not execute a taken JMP here. Its
                // ordinary fetch after resume must remain visible to hooks.
                // SAFETY: the suspended frame roots the immutable prototype.
                if s.top <= ci.base()
                    || !unsafe { (&*p).code.get(next) }.is_some_and(|j| j.op() == OP_JMP)
                {
                    return Err(bad(s));
                }
                s.top -= 1;
                if s.slot(s.top).truth() != (w.0 & 0x8000 != 0) {
                    next += 1;
                }
            }
            OP_GETTABUP | OP_GETTABLE | OP_GETI | OP_GETFIELD | OP_SELF | OP_UNM | OP_BNOT
            | OP_LEN | OP_MMBIN | OP_MMBINI | OP_MMBINK => {
                let dest = if matches!(w.op(), OP_MMBIN | OP_MMBINI | OP_MMBINK) {
                    let prev = at.checked_sub(1).ok_or_else(|| bad(s))?;
                    ci.base() + unsafe { (&*p).code.get(prev) }.ok_or_else(|| bad(s))?.a()
                } else {
                    a
                };
                if dest >= ci.limit() || s.top == 0 {
                    return Err(bad(s));
                }
                s.top -= 1;
                s.put(dest, s.slot(s.top))
            }
            _ => return Err(bad(s)),
        }
    }
    unsafe {
        (*l).calls.ci().set_pc(next);
        run(l, stop, hook && (*l).hooks.tracing(), false)
    }
}

#[cold]
fn invalid(s: &mut lua_State, pc: usize) -> c_int {
    s.calls.ci().set_pc(pc);
    bad(s)
}

fn set_call_top(s: &mut lua_State, at: usize, span: usize) -> Result<(), c_int> {
    if span != 0 {
        s.top = at + span;
    } else if s.top <= at {
        return Err(bad(s));
    }
    Ok(())
}

fn call_target(s: &mut lua_State, at: usize) -> Result<(TValue, u8), c_int> {
    let callee = s.slot(at);
    if callee.tt & 15 == LUA_TFUNCTION {
        return Ok((callee, 0));
    }
    let before = s.top;
    tryfuncTM(s, at)?;
    Ok((s.slot(at), (s.top - before) as u8))
}

// Untrusted binary chunks can omit the close bit set by luaK_finish.
// Never discard a frame whose stack slots are still owned by a live cell.
fn pending_close(s: &lua_State, base: usize) -> bool {
    // SAFETY: the open list is rooted by this thread, ordered by decreasing
    // slot, and cannot be modified during this read.
    s.tbclist() >= base || (!s.openupval.is_null() && unsafe { (*s.openupval).level() } >= base)
}

// Keep the one-shot resume marker out of the normal fetch path.
#[cold]
#[inline(never)]
unsafe fn trace_instruction(
    l: *mut lua_State,
    p: *const RuntimeProto,
    pc: usize,
    i: Instruction,
    skip: &mut bool,
) -> Result<(), c_int> {
    if std::mem::take(skip) {
        return Ok(());
    }
    unsafe { lhooks::trace(l, p, pc, i) }
}

unsafe fn run(
    l: *mut lua_State,
    stop: usize,
    mut skip_hook: bool,
    mut startfunc: bool,
) -> Result<usize, c_int> {
    // The callee remains rooted at its function slot. Never carry a
    // stack address across a hook or a call that might grow the stack.
    'frame: loop {
        let s = unsafe { &mut *l };
        let ci = s.calls.frame();
        s.base = ci.base();
        let (base, limit, mut pc) = (ci.base(), ci.limit(), ci.pc());
        let cl = s.slot(base - 1).lua_closure().ok_or_else(|| bad(s))?;
        // SAFETY: the frame roots the closure. Only offsets survive hooks.
        let p = unsafe { (*cl).prototype };
        if startfunc && s.hooks.enabled() && unsafe { (*p).flags } & (PF_VAHID | PF_VATAB) == 0 {
            unsafe { lhooks::tracecall(l, p)? };
            unsafe { (*l).calls.ci().set_pc(0) };
        }
        startfunc = false;
        loop {
            let s = unsafe { &mut *l };
            if crate::CLI_INTERRUPT.load(Relaxed) && crate::CLI_INTERRUPT.swap(false, Relaxed) {
                s.calls.ci().set_pc(pc);
                return Err(error(s, b"interrupted!"));
            }
            let Some(&i) = (unsafe { (&*p).code.get(pc) }) else {
                return Err(invalid(s, pc));
            };
            if s.hooks.tracing() {
                unsafe { trace_instruction(l, p, pc, i, &mut skip_hook)? }
            }
            let s = unsafe { &mut *l };
            pc += 1;
            let op = i.op();
            #[cfg(feature = "vm-profile")]
            crate::profile::add(op as usize, 1);
            let (a, b, c, k) = (base + i.a(), i.b(), i.c(), i.0 & 0x8000 != 0);
            let badpc = |s: &mut lua_State| invalid(s, pc);
            if a >= limit
                && !matches!(op, OP_SETTABUP | OP_JMP | OP_RETURN0)
                && !(op == OP_RETURN && b == 1)
            {
                return Err(badpc(s));
            }
            // Like savepc/savestate in lvm.c. Open operands consume the
            // previous instruction's live top. Calls set their own top.
            macro_rules! savepc {
                () => {
                    s.calls.ci().set_pc(pc)
                };
            }
            macro_rules! savestate {
                () => {{
                    savepc!();
                    s.top = limit;
                }};
            }
            macro_rules! reg {
                ($r:expr) => {{
                    let n = base + $r;
                    if n >= limit {
                        return Err(invalid(s, pc));
                    }
                    s.slot(n)
                }};
            }
            macro_rules! constant {
                ($r:expr) => {{ *unsafe { (&*p).constants.get($r) }.ok_or_else(|| invalid(s, pc))? }};
            }
            macro_rules! up {
                ($r:expr) => {{
                    unsafe { LClosure::captures(cl).get($r) }
                        .and_then(|u| s.read_upval(u))
                        .ok_or_else(|| invalid(s, pc))?
                }};
            }
            macro_rules! write {
                ($v:expr) => {{
                    let v = $v;
                    // SAFETY: A is in the frame. Reacquire the backing array
                    // after evaluating the RHS, which can move the Lua stack.
                    let slots = unsafe { (*l).registers(limit) };
                    unsafe { (*slots.add(a)).set(v) }
                }};
            }
            match op {
                OP_MOVE => {
                    if base + b >= limit {
                        return Err(badpc(s));
                    }
                    let slots = s.registers(limit);
                    // SAFETY: both offsets are in range. Read before writing
                    // so even a self move keeps the close-chain delta.
                    unsafe {
                        let v = (*slots.add(base + b)).get();
                        (*slots.add(a)).set(v)
                    }
                }
                OP_LOADI => write!(TValue::integer(i.sbx())),
                OP_LOADF => write!(TValue::float(i.sbx() as f64)),
                OP_LOADK => write!(constant!(i.bx())),
                OP_LOADKX => {
                    let extra = unsafe { (&*p).code.get(pc) }
                        .filter(|x| x.op() == OP_EXTRAARG)
                        .ok_or_else(|| badpc(s))?;
                    write!(constant!((extra.0 >> 7) as usize));
                    pc += 1;
                }
                OP_LOADFALSE | OP_LOADTRUE | OP_LFALSESKIP => {
                    write!(TValue::boolean(op == OP_LOADTRUE));
                    pc += usize::from(op == OP_LFALSESKIP)
                }
                OP_LOADNIL if a + b < limit => s.clear_slots(a, a + b + 1),
                OP_GETUPVAL => write!(up!(b)),
                OP_SETUPVAL => {
                    savestate!();
                    let u = unsafe { LClosure::captures(cl).get(b) }.ok_or_else(|| bad(s))?;
                    s.write_upval(u, s.slot(a)).ok_or_else(|| bad(s))?;
                }
                OP_GETTABUP | OP_GETTABLE | OP_GETI | OP_GETFIELD | OP_SELF => {
                    savestate!();
                    let object = if op == OP_GETTABUP { up!(b) } else { reg!(b) };
                    let key = match op {
                        OP_GETI => TValue::integer(c as i64),
                        OP_GETTABLE => reg!(c),
                        _ => constant!(c),
                    };
                    if op == OP_SELF {
                        if a + 1 >= limit {
                            return Err(bad(s));
                        }
                        s.put(a + 1, object);
                    }
                    write!(unsafe { luaV_get(l, object, key)? });
                }
                OP_SETTABUP | OP_SETTABLE | OP_SETI | OP_SETFIELD => {
                    savestate!();
                    let object = if op == OP_SETTABUP {
                        up!(i.a())
                    } else {
                        s.slot(a)
                    };
                    let key = match op {
                        OP_SETI => TValue::integer(b as i64),
                        OP_SETTABLE => reg!(b),
                        _ => constant!(b),
                    };
                    let value = if k { constant!(c) } else { reg!(c) };
                    unsafe { luaV_set_mode::<true>(l, object, key, value)? }
                }
                OP_NEWTABLE | OP_SETLIST => {
                    savepc!();
                    if !lhooks::uses_top(i) {
                        s.top = limit;
                    }
                    let n = b & 63;
                    let mut size = (i.0 >> 22) as usize;
                    if k || op == OP_NEWTABLE {
                        let extra = unsafe { (&*p).code.get(pc) }
                            .filter(|e| e.op() == OP_EXTRAARG)
                            .ok_or_else(|| bad(s))?;
                        if k {
                            size += ((extra.0 >> 7) as usize) << 10
                        }
                        pc += 1;
                    }
                    if size > i32::MAX as usize {
                        return Err(bad(s));
                    }
                    if op == OP_NEWTABLE {
                        if n > 31 {
                            return Err(bad(s));
                        }
                        s.top = a + 1;
                        let hash = if n == 0 { 0 } else { 1usize << (n - 1) };
                        let t = s
                            .create_table::<true>(size, hash)
                            .ok_or_else(|| memory(s))?;
                        s.put(a, t);
                        s.luaC_checkGC()
                    } else {
                        let count = if n == 0 {
                            s.top.checked_sub(a + 1).ok_or_else(|| bad(s))?
                        } else if a + n < limit {
                            n
                        } else {
                            return Err(bad(s));
                        };
                        let t = s.slot(a).table().ok_or_else(|| bad(s))?;
                        if n == 0
                            && s.try_alloc(|s| unsafe { (*t).resize_array(s.alloc, size + count) })
                                .is_none()
                        {
                            return Err(memory(s));
                        }
                        for j in (1..=count).rev() {
                            let v = s.slot(a + j);
                            let key = (size + j) as i64;
                            if !unsafe { (*t).try_setint(s.alloc, key, v) } {
                                unsafe { s.api_set(t, TValue::integer(key), v) }
                                    .ok_or_else(|| memory(s))?;
                            }
                            s.heap.barrier(v)
                        }
                    }
                }
                OP_ADDI..=OP_SHR => {
                    savestate!();
                    let x = reg!(b);
                    let lit = TValue::integer(c as i64 - 127);
                    let (kind, left, right) = match op {
                        OP_ADDI => (OP_ADD, x, lit),
                        OP_SHLI => (OP_SHL, lit, x),
                        OP_SHRI => (OP_SHR, x, lit),
                        OP_ADDK..=OP_BXORK => (op - OP_ADDK + OP_ADD, x, constant!(c)),
                        _ => (op, x, reg!(c)),
                    };
                    if let Some(v) = primitive(kind, left, right).map_err(|m| error(s, m))? {
                        s.put(a, v);
                        pc += 1;
                    }
                }
                OP_MMBIN | OP_MMBINI | OP_MMBINK => {
                    savestate!();
                    if pc < 2 || !(TM_ADD..TM_UNM).contains(&c) {
                        return Err(bad(s));
                    }
                    let prev = unsafe { (&*p).code[pc - 2] };
                    let dest = base + prev.a();
                    if dest >= limit || !(OP_ADDI..=OP_SHR).contains(&prev.op()) {
                        return Err(bad(s));
                    }
                    let left = s.slot(a);
                    let right = match op {
                        OP_MMBIN => reg!(b),
                        OP_MMBINI => TValue::integer(b as i64 - 127),
                        _ => constant!(b),
                    };
                    let (x, y) = if k && op != OP_MMBIN {
                        (right, left)
                    } else {
                        (left, right)
                    };
                    let v = unsafe { luaT_trybinTM(l, x, y, c)? };
                    unsafe { (*l).put(dest, v) }
                }
                OP_UNM | OP_BNOT => {
                    savestate!();
                    let x = reg!(b);
                    let value = match primitive(op, x, x).map_err(|m| error(s, m))? {
                        Some(v) => v,
                        None => unsafe {
                            luaT_trybinTM(l, x, x, if op == OP_UNM { TM_UNM } else { TM_BNOT })?
                        },
                    };
                    write!(value)
                }
                OP_NOT => {
                    savestate!();
                    write!(TValue::boolean(!reg!(b).truth()))
                }
                OP_LEN => {
                    savestate!();
                    let x = reg!(b);
                    write!(unsafe { luaV_objlen(l, x)? })
                }
                OP_CONCAT if b >= 2 && a + b <= limit => {
                    savestate!();
                    s.top = a + b;
                    unsafe { luaV_concat(l, a, b)? }
                }
                OP_CLOSE => {
                    savestate!();
                    unsafe { crate::core::lfunc::luaF_close(l, a, LUA_OK)? }
                }
                OP_TBC => {
                    savestate!();
                    s.luaF_newtbcupval(a, unsafe { (*p).local_name(pc - 1, i.a()) })?
                }
                OP_JMP => pc = pc.checked_add_signed(i.sj()).ok_or_else(|| badpc(s))?,
                OP_EQ..=OP_TESTSET => {
                    savestate!();
                    let x = s.slot(a);
                    let signed = b as i64 - 127;
                    let imm = if c != 0 {
                        TValue::float(signed as f64)
                    } else {
                        TValue::integer(signed)
                    };
                    let yes = match op {
                        OP_TEST => x.truth(),
                        OP_TESTSET => {
                            let v = reg!(b);
                            if v.truth() == k {
                                s.put(a, v)
                            }
                            v.truth()
                        }
                        OP_EQK => x.raw_equal(constant!(b)),
                        OP_EQI => match x.tt {
                            LUA_TNUMBER => x.as_integer() == Some(signed),
                            LUA_VNUMFLT => x.number() == Some(signed as f64),
                            _ => false,
                        },
                        OP_EQ => {
                            let y = reg!(b);
                            unsafe { luaV_equalobj(l, x, y)? }
                        }
                        OP_LT | OP_LE => {
                            let y = reg!(b);
                            unsafe { luaV_order(l, x, y, op == OP_LE)? }
                        }
                        OP_LTI | OP_LEI => unsafe { luaV_order(l, x, imm, op == OP_LEI)? },
                        OP_GTI | OP_GEI => unsafe { luaV_order(l, imm, x, op == OP_GEI)? },
                        _ => return Err(bad(s)),
                    };
                    pc = branch(unsafe { &mut *l }, p, pc, yes == k)?;
                }
                OP_FORPREP if a + 2 < limit => {
                    savestate!();
                    if !forprep(s, a)? {
                        pc += i.bx() + 1
                    }
                }
                OP_FORLOOP if a + 2 < limit && pc >= i.bx() => {
                    savestate!();
                    let control = s.slot(a);
                    let step = s.slot(a + 1);
                    let index = s.slot(a + 2);
                    if let Some(rem) = control.as_integer() {
                        if rem != 0 {
                            let add = step.as_integer().ok_or_else(|| bad(s))?;
                            let n = index.as_integer().ok_or_else(|| bad(s))?;
                            s.put(a, TValue::integer(rem.wrapping_sub(1)));
                            s.put(a + 2, TValue::integer(n.wrapping_add(add)));
                            pc -= i.bx();
                        }
                    } else {
                        let end = control.number().ok_or_else(|| bad(s))?;
                        let add = step.number().ok_or_else(|| bad(s))?;
                        let n = index.number().ok_or_else(|| bad(s))? + add;
                        if if add > 0.0 { n <= end } else { end <= n } {
                            s.put(a + 2, TValue::float(n));
                            pc -= i.bx();
                        }
                    }
                }
                OP_TFORPREP | OP_TFORCALL | OP_TFORLOOP if a + 3 < limit => {
                    // lvm.c fetches the first call and the immediate loop
                    // directly. If the iterator yields, resume fetches the
                    // saved TFORLOOP through vmfetch instead, including hooks.
                    let mut step = i;
                    if op == OP_TFORPREP {
                        savestate!();
                        let close = s.slot(a + 3);
                        s.put(a + 3, s.slot(a + 2));
                        s.put(a + 2, close);
                        if close.truth() {
                            s.luaF_newtbcupval(a + 2, unsafe {
                                (*p).local_name(pc - 1, i.a() + 2)
                            })?;
                        }
                        pc += i.bx();
                        step = *unsafe { (&*p).code.get(pc) }
                            .filter(|w| w.op() == OP_TFORCALL && w.a() == i.a())
                            .ok_or_else(|| invalid(s, pc))?;
                        pc += 1;
                    }
                    if step.op() == OP_TFORCALL {
                        let count = step.c();
                        if a + 5 >= limit || count == 0 || a + 3 + count > limit {
                            return Err(invalid(s, pc));
                        }
                        s.put(a + 5, s.slot(a + 3));
                        s.put(a + 4, s.slot(a + 1));
                        s.put(a + 3, s.slot(a));
                        s.top = a + 6;
                        savepc!();
                        let code = unsafe { crate::core::ldo::luaD_call(l, 2, count as c_int) };
                        if code != LUA_OK {
                            return Err(code);
                        }
                        // SAFETY: the caller roots p, and no stack reference
                        // from before luaD_call is used for the result.
                        step = *unsafe { (&*p).code.get(pc) }
                            .filter(|w| w.op() == OP_TFORLOOP && w.a() == i.a())
                            .ok_or_else(|| invalid(unsafe { &mut *l }, pc))?;
                        pc += 1;
                    }
                    let s = unsafe { &mut *l };
                    if s.slot(a + 3).tt != LUA_TNIL {
                        pc = pc.checked_sub(step.bx()).ok_or_else(|| invalid(s, pc))?;
                    }
                }
                OP_CLOSURE => {
                    savestate!();
                    let sub = unsafe { (&*p).children.get(i.bx()) }
                        .ok_or_else(|| bad(s))?
                        .value();
                    s.top = a + 1;
                    let v = s
                        .luaF_newLclosure(sub, Some((s.slot(base - 1), base)))
                        .ok_or_else(|| memory(s))?;
                    s.put(a, v);
                    s.luaC_checkGC()
                }
                OP_VARARGPREP if pc == 1 && unsafe { (*p).flags } & (PF_VATAB | PF_VAHID) != 0 => {
                    savepc!();
                    let func = s.calls.frame().func();
                    let (at, end) = luaT_adjustvarargs(s, func, FrameLayout::from(unsafe { &*p }))?;
                    let active = s.calls.ci();
                    active.set_base(at);
                    debug_assert_eq!(active.limit(), end);
                    if s.hooks.enabled() {
                        unsafe { lhooks::tracecall(l, p)? }
                    }
                    unsafe { (*l).calls.ci().set_pc(pc) };
                    continue 'frame;
                }
                OP_VARARG => {
                    savestate!();
                    if c > 0 && a + c - 1 > limit {
                        return Err(bad(s));
                    }
                    // SAFETY: the active closure roots the immutable prototype.
                    let (flags, params) = unsafe { ((*p).flags, (*p).params as usize) };
                    let first = ci.func() + 1 + params;
                    let (n, table) = if k && flags & PF_VATAB != 0 {
                        (0, Some(reg!(b)))
                    } else if !k && flags & PF_VAHID != 0 {
                        (base.checked_sub(first + 1).ok_or_else(|| bad(s))?, None)
                    } else {
                        return Err(bad(s));
                    };
                    luaT_getvarargs(s, first, n, a, c, table)?
                }
                OP_GETVARG => {
                    // SAFETY: read immutable metadata from the rooted closure.
                    // Hidden arguments use only stack offsets, without a call.
                    let (flags, params) = unsafe { ((*p).flags, (*p).params as usize) };
                    if flags & PF_VAHID == 0 {
                        return Err(badpc(s));
                    }
                    let first = ci.func() + 1 + params;
                    let n = base.checked_sub(first + 1).ok_or_else(|| badpc(s))?;
                    let key = reg!(c);
                    write!(luaT_getvararg(s, first, n, key))
                }
                OP_ERRNNIL => {
                    savestate!();
                    if s.slot(a).tt != LUA_TNIL {
                        let name = if i.bx() == 0 {
                            &b"?"[..]
                        } else {
                            let st = constant!(i.bx() - 1).string().ok_or_else(|| bad(s))?;
                            unsafe { string_view(st).as_bytes() }
                        };
                        return Err(error(
                            s,
                            &[b"global '".as_slice(), name, b"' already defined"].concat(),
                        ));
                    }
                }
                OP_CALL => {
                    let results = c as c_int - 1;
                    if a + b > limit || (results > 0 && a + results as usize > limit) {
                        return Err(bad(s));
                    }
                    set_call_top(s, a, b)?;
                    savepc!();
                    let (callee, extra) = call_target(s, a)?;
                    if let Some(next) = callee.lua_closure() {
                        // SAFETY: the callee is rooted at a. Copy before reserve.
                        let layout = FrameLayout::from(unsafe { &*(*next).prototype });
                        luaD_precall_lua(s, a, layout, Some(c as u8), extra)?;
                        startfunc = true;
                        continue 'frame;
                    }
                    let callback = callee.as_c_function().ok_or_else(|| bad(s))?;
                    let status = unsafe { luaD_call_c(l, a, results, extra, callback) };
                    if status != LUA_OK {
                        return Err(status);
                    }
                }
                OP_TAILCALL => {
                    if a + b > limit {
                        return Err(bad(s));
                    }
                    set_call_top(s, a, b)?;
                    savepc!();
                    if k {
                        s.luaF_closeupval(base);
                    }
                    // Reject malformed chunks that would strand a live capture.
                    if pending_close(s, base) {
                        return Err(bad(s));
                    }
                    let (callee, extra) = call_target(s, a)?;
                    if let Some(next) = callee.lua_closure() {
                        // SAFETY: the callee is rooted at a. Copy before reserve.
                        let layout = FrameLayout::from(unsafe { &*(*next).prototype });
                        luaD_pretailcall(s, a, layout)?;
                        startfunc = true;
                        continue 'frame;
                    }
                    let callback = callee.as_c_function().ok_or_else(|| bad(s))?;
                    let status = unsafe { luaD_call_c(l, a, LUA_MULTRET, extra, callback) };
                    if status != LUA_OK {
                        return Err(status);
                    }
                    // SAFETY: the C activation finished. The Lua frame is
                    // still rooted, and the top now spans the C results.
                    let n = unsafe { (*l).top } - a;
                    if let Some(done) = unsafe { poscall(l, stop, n)? } {
                        return Ok(done);
                    }
                    continue 'frame;
                }
                OP_RETURN => {
                    let n = if b == 0 {
                        s.top.checked_sub(a).ok_or_else(|| badpc(s))?
                    } else if a + b - 1 <= limit {
                        b - 1
                    } else {
                        return Err(badpc(s));
                    };
                    savepc!();
                    if k {
                        // lvm.c OP_RETURN. A suspended close reexecutes
                        // this opcode with top restored from ci.nres.
                        s.calls.ci().nres = n as u32;
                        s.top = s.top.max(limit);
                        // SAFETY: results stay rooted through the close.
                        // Only offsets survive a callback or relocation.
                        unsafe { crate::core::lfunc::luaF_close(l, base, LUA_OK)? }
                    } else if pending_close(s, base) {
                        return Err(bad(s));
                    }
                    // ci.func retains the real destination even after a
                    // VARARGPREP slide. ci.base indexes the virtual frame.
                    // SAFETY: close returned to the same activation. Reload
                    // the state and publish the result range before hooks.
                    unsafe { (*l).top = a + n };
                    if let Some(done) = unsafe { poscall(l, stop, n)? } {
                        return Ok(done);
                    }
                    continue 'frame;
                }
                // luaK_finish promotes returns needing a close to RETURN.
                // Keep separate handlers as in lvm.c lines 1791 and 1808.
                OP_RETURN0 => {
                    // An empty result range may begin at the frame limit.
                    if a > limit || base != ci.func() + 1 || pending_close(s, base) {
                        return Err(badpc(s));
                    }
                    if s.hooks.enabled() {
                        s.top = a;
                        savepc!();
                        // SAFETY: the active frame is rooted. Only offsets
                        // survive a return hook or stack relocation.
                        if let Some(done) = unsafe { poscall(l, stop, 0)? } {
                            return Ok(done);
                        }
                    } else if s.calls.len() == stop {
                        // The host activation owns the final result move.
                        s.top = a;
                        return Ok(0);
                    } else {
                        let wanted = s.calls.frame().wanted();
                        s.calls.pop_frame();
                        s.top = base - 1;
                        for _ in 0..wanted {
                            s.push(TValue::NIL)
                        }
                    }
                    continue 'frame;
                }
                OP_RETURN1 => {
                    if base != ci.func() + 1 || pending_close(s, base) {
                        return Err(badpc(s));
                    }
                    if s.hooks.enabled() {
                        s.top = a + 1;
                        savepc!();
                        // SAFETY: the frame and result remain rooted until
                        // the hook returns. No stack borrow crosses it.
                        if let Some(done) = unsafe { poscall(l, stop, 1)? } {
                            return Ok(done);
                        }
                    } else if s.calls.len() == stop {
                        s.top = a + 1;
                        return Ok(1);
                    } else {
                        let wanted = s.calls.frame().wanted();
                        s.calls.pop_frame();
                        if wanted == 0 {
                            s.top = base - 1;
                        } else {
                            // MULTRET takes the single result without padding.
                            s.put(base - 1, s.slot(a));
                            s.top = base;
                            for _ in 1..wanted {
                                s.push(TValue::NIL)
                            }
                        }
                    }
                    continue 'frame;
                }
                _ => return Err(badpc(s)),
            }
        }
    }
}

// Lua-side luaD_poscall. The caller has closed its variables and
// published top. The continuation owns the outermost result transfer.
unsafe fn poscall(l: *mut lua_State, stop: usize, n: usize) -> Result<Option<usize>, c_int> {
    // SAFETY: l identifies the active frame. Only an offset is retained
    // during the hook, which may relocate the stack or invoke another VM.
    let s = unsafe { &mut *l };
    if s.hooks.returns() {
        let first = s.top - n;
        unsafe { lhooks::on_return(l, first, n)? }
    }
    // SAFETY: dispatch restores top on success, including after relocation.
    let s = unsafe { &mut *l };
    if s.calls.len() == stop {
        return Ok(Some(n));
    }
    let ci = s.calls.frame();
    moveresults(s, ci.func(), n, ci.wanted());
    s.calls.pop_frame();
    lhooks::returning(s);
    Ok(None)
}
