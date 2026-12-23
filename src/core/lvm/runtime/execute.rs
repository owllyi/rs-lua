// Control flow follows Lua 5.5.1 lvm.c (luaV_execute, luaV_finishOp)
// and ldo.c (precall, pretailcall, poscall). See the Lua MIT notice.
// Only stack offsets survive callbacks or a collection. The active frame's
// function slot roots its closure and immutable bytecode.
use super::*;
use crate::core::ldo::{luaD_precall_lua, luaD_pretailcall, tryfuncTM};
use crate::core::lobject::{
    bitwise, luaV_idiv, luaV_mod, luaV_modf, luai_numpow, shift, tointegerns,
};
use std::sync::atomic::Ordering::Relaxed;

pub(crate) unsafe fn luaV_execute(l: *mut lua_State) -> Result<usize, c_int> {
    // SAFETY: luaD_precall_lua installed this rooted activation. Only the
    // depth is carried into the interpreter. No frame pointer escapes.
    unsafe { run(l, (*l).calls.len(), true) }
}

#[inline]
fn branch(
    s: &mut lua_State,
    p: *const RuntimeProto,
    pc: usize,
    take: bool,
) -> Result<usize, c_int> {
    // SAFETY: the caller retains the active closure. Inspect only the
    // bounded companion word, without a hook or callback.
    let j = unsafe { (&*p).code.get(pc) }
        .filter(|w| w.op() == OP_JMP)
        .ok_or_else(|| invalid(s, pc))?;
    if take {
        (pc + 1)
            .checked_add_signed(j.sj())
            .ok_or_else(|| invalid(s, pc))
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
    let mut next = ci.pc();
    if s.co.hook_yield {
        // ldo.c resume: the interrupted instruction has not executed.
        // luaG_traceexec consumes the frame mark at the next eligible event.
        s.co.hook_yield = false;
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
                // SAFETY: the returned value replaces the last operand pair.
                // The prefix and result remain rooted up to the new top.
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
        run(l, stop, false)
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

unsafe fn run(l: *mut lua_State, stop: usize, mut startfunc: bool) -> Result<usize, c_int> {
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
            // SAFETY: the new frame owns its function. Hook dispatch
            // restores the saved offset before the first fetch.
            unsafe { lhooks::tracecall(l, p)? };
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
            if s.hooks.tracing() && i.op() != OP_VARARGPREP {
                // SAFETY: i is a copy. Hooks can relocate the stack, so the
                // next access below reborrows l and uses register offsets.
                unsafe { lhooks::trace(l, p, pc, i)? }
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
            // lvm.c uses ci->top for protection. A suspended hook may
            // have extended it without enlarging the legal operand window.
            macro_rules! savestate {
                () => {{
                    savepc!();
                    s.top = ci.reserved_top();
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
                ($r:expr) => {{
                    // SAFETY: the live prototype owns the constant vector.
                    *unsafe { (&*p).constants.get($r) }.ok_or_else(|| invalid(s, pc))?
                }};
            }
            macro_rules! up {
                ($r:expr) => {{
                    // SAFETY: cl is the active closure. Copy the checked
                    // cell value before any possible callback or relocation.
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
            // lvm.c op_arith*, op_bitwise*. Consume the companion MMBIN
            // only on success. The fallback is an ordinary, hookable fetch.
            macro_rules! arith_result {
                ($v:expr) => {{
                    let value = $v;
                    pc += 1;
                    s.put(a, value);
                }};
            }
            macro_rules! arith_float {
                ($x:expr, $y:expr, $op:expr) => {{
                    if let (Some(x), Some(y)) = ($x.number(), $y.number()) {
                        arith_result!(TValue::float(($op)(x, y)));
                    }
                }};
            }
            macro_rules! arith {
                ($rhs:expr, $int:expr, $float:expr) => {{
                    let (x, y) = (reg!(b), $rhs);
                    if let (Some(m), Some(n)) = (x.as_integer(), y.as_integer()) {
                        arith_result!(TValue::integer(($int)(m, n)));
                    } else {
                        arith_float!(x, y, $float);
                    }
                }};
            }
            macro_rules! divmod {
                ($rhs:expr, $int:expr, $float:expr) => {{
                    savestate!();
                    let (x, y) = (reg!(b), $rhs);
                    if let (Some(m), Some(n)) = (x.as_integer(), y.as_integer()) {
                        let v = ($int)(m, n).map_err(|msg| error(s, msg))?;
                        arith_result!(TValue::integer(v));
                    } else {
                        arith_float!(x, y, $float);
                    }
                }};
            }
            macro_rules! bits {
                ($rhs:expr, $kind:expr) => {{
                    if let (Some(x), Some(y)) = (tointegerns(reg!(b)), tointegerns($rhs)) {
                        arith_result!(TValue::integer(bitwise($kind, x, y)));
                    }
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
                    // SAFETY: the immutable code is rooted by cl. The extra
                    // word is an operand and cannot trigger a second hook.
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
                    // SAFETY: cl is rooted by the active frame. An existing
                    // cell write and its barrier do not allocate or call Lua.
                    let u = unsafe { LClosure::captures(cl).get(b) }.ok_or_else(|| badpc(s))?;
                    s.write_upval(u, s.slot(a)).ok_or_else(|| badpc(s))?;
                }
                OP_GETTABUP | OP_GETTABLE | OP_GETI | OP_GETFIELD | OP_SELF => {
                    let object = if op == OP_GETTABUP { up!(b) } else { reg!(b) };
                    let key = match op {
                        OP_GETI => TValue::integer(c as i64),
                        OP_GETTABLE => reg!(c),
                        _ => constant!(c),
                    };
                    if op == OP_SELF {
                        if a + 1 >= limit {
                            return Err(badpc(s));
                        }
                        // Preserve the original receiver before __index can yield.
                        s.put(a + 1, object);
                    }
                    if let Some(v) = luaV_fastget(object, key) {
                        count_vm!(GetHit);
                        s.put(a, v);
                    } else {
                        savestate!();
                        // SAFETY: registers, captures and constants remain
                        // rooted. write! reloads storage after a callback.
                        write!(unsafe { luaV_finishget(l, object, key)? });
                    }
                }
                OP_SETTABUP | OP_SETTABLE | OP_SETI | OP_SETFIELD => {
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
                    if luaV_fastset(s, object, key, value) {
                        count_vm!(SetHit);
                    } else {
                        savestate!();
                        // SAFETY: the published window roots all operands.
                        // No pointer into a table survives a retry or Lua call.
                        unsafe { luaV_finishset::<true>(l, object, key, value)? }
                    }
                }
                OP_NEWTABLE => {
                    let log = b & 63;
                    if log > 31 {
                        return Err(badpc(s));
                    }
                    let hash = if log == 0 { 0 } else { 1usize << (log - 1) };
                    // SAFETY: the active function roots the immutable code.
                    // NEWTABLE consumes EXTRAARG even for a zero high part.
                    let extra = unsafe { (&*p).code.get(pc) }
                        .filter(|e| e.op() == OP_EXTRAARG)
                        .ok_or_else(|| badpc(s))?;
                    let high = if k { u64::from(extra.0 >> 7) << 10 } else { 0 };
                    let array = high + u64::from(i.0 >> 22);
                    if array > i32::MAX as u64 {
                        return Err(badpc(s));
                    }
                    pc += 1;
                    savepc!();
                    s.top = a + 1;
                    let t = s.create_table::<true>(0, 0).ok_or_else(|| memory(s))?;
                    s.put(a, t);
                    s.resize_new_table(a, array as usize, hash)
                        .ok_or_else(|| memory(s))?;
                    s.luaC_checkGC()
                }
                OP_SETLIST => {
                    let n = b & 63;
                    let count = if n == 0 {
                        s.top.checked_sub(a + 1).ok_or_else(|| badpc(s))?
                    } else if a + n < limit {
                        s.top = ci.reserved_top();
                        n
                    } else {
                        return Err(badpc(s));
                    };
                    let mut offset = u64::from(i.0 >> 22);
                    if k {
                        // SAFETY: only a flagged SETLIST has a paired word.
                        // The rooted prototype remains live during the read.
                        let extra = unsafe { (&*p).code.get(pc) }
                            .filter(|e| e.op() == OP_EXTRAARG)
                            .ok_or_else(|| badpc(s))?;
                        offset += u64::from(extra.0 >> 7) << 10;
                        pc += 1;
                    }
                    if offset > i32::MAX as u64 {
                        return Err(invalid(s, pc));
                    }
                    savepc!();
                    s.set_list(a, offset as usize, count)?;
                }
                OP_ADDI => {
                    let x = reg!(b);
                    let imm = c as i64 - 127;
                    if let Some(m) = x.as_integer() {
                        arith_result!(TValue::integer(m.wrapping_add(imm)));
                    } else if let Some(m) = x.as_float() {
                        arith_result!(TValue::float(m + imm as f64));
                    }
                }
                OP_ADDK => arith!(constant!(c), i64::wrapping_add, |x, y| x + y),
                OP_SUBK => arith!(constant!(c), i64::wrapping_sub, |x, y| x - y),
                OP_MULK => arith!(constant!(c), i64::wrapping_mul, |x, y| x * y),
                OP_MODK => divmod!(constant!(c), luaV_mod, luaV_modf),
                OP_POWK => arith_float!(reg!(b), constant!(c), luai_numpow),
                OP_DIVK => arith_float!(reg!(b), constant!(c), |x, y| x / y),
                OP_IDIVK => divmod!(constant!(c), luaV_idiv, |x: f64, y: f64| (x / y).floor()),
                OP_BANDK => bits!(constant!(c), OP_BAND),
                OP_BORK => bits!(constant!(c), OP_BOR),
                OP_BXORK => bits!(constant!(c), OP_BXOR),
                OP_SHLI => {
                    if let Some(n) = tointegerns(reg!(b)) {
                        arith_result!(TValue::integer(shift(c as i64 - 127, n)));
                    }
                }
                OP_SHRI => {
                    if let Some(m) = tointegerns(reg!(b)) {
                        arith_result!(TValue::integer(shift(m, 127 - c as i64)));
                    }
                }
                OP_ADD => arith!(reg!(c), i64::wrapping_add, |x, y| x + y),
                OP_SUB => arith!(reg!(c), i64::wrapping_sub, |x, y| x - y),
                OP_MUL => arith!(reg!(c), i64::wrapping_mul, |x, y| x * y),
                OP_MOD => divmod!(reg!(c), luaV_mod, luaV_modf),
                OP_POW => arith_float!(reg!(b), reg!(c), luai_numpow),
                OP_DIV => arith_float!(reg!(b), reg!(c), |x, y| x / y),
                OP_IDIV => divmod!(reg!(c), luaV_idiv, |x: f64, y: f64| (x / y).floor()),
                OP_BAND => bits!(reg!(c), OP_BAND),
                OP_BOR => bits!(reg!(c), OP_BOR),
                OP_BXOR => bits!(reg!(c), OP_BXOR),
                OP_SHL => bits!(reg!(c), OP_SHL),
                OP_SHR => bits!(reg!(c), OP_SHR),
                OP_MMBIN | OP_MMBINI | OP_MMBINK => {
                    savestate!();
                    if pc < 2 || !(TM_ADD..TM_UNM).contains(&c) {
                        return Err(bad(s));
                    }
                    // SAFETY: the live prototype owns both instructions.
                    // pc >= 2 and the current instruction was in range.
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
                    // SAFETY: the frame roots the operands and constant pool.
                    // Keep only the checked destination offset across the call.
                    let v = unsafe { luaT_trybinTM(l, x, y, c)? };
                    unsafe { (*l).put(dest, v) }
                }
                OP_UNM => {
                    let x = reg!(b);
                    if let Some(n) = x.as_integer() {
                        s.put(a, TValue::integer(n.wrapping_neg()));
                    } else if let Some(n) = x.as_float() {
                        s.put(a, TValue::float(-n));
                    } else {
                        savestate!();
                        // SAFETY: x is rooted in B. write! reloads the stack.
                        write!(unsafe { luaT_trybinTM(l, x, x, TM_UNM)? });
                    }
                }
                OP_BNOT => {
                    let x = reg!(b);
                    if let Some(n) = tointegerns(x) {
                        s.put(a, TValue::integer(!n));
                    } else {
                        savestate!();
                        // SAFETY: x is rooted in B. write! reloads the stack.
                        write!(unsafe { luaT_trybinTM(l, x, x, TM_BNOT)? });
                    }
                }
                OP_NOT => write!(TValue::boolean(!reg!(b).truth())),
                OP_LEN => {
                    savestate!();
                    let x = reg!(b);
                    // SAFETY: the source register holds x across __len.
                    // write! reacquires the stack after the call.
                    write!(unsafe { luaV_objlen(l, x)? })
                }
                OP_CONCAT if b >= 2 && a + b <= limit => {
                    s.top = a + b;
                    savepc!();
                    // SAFETY: A..A+B is a live window. Only normal completion
                    // reaches checkGC, never a yield or luaV_finishOp.
                    unsafe {
                        luaV_concat(l, a, b)?;
                        (*l).luaC_checkGC();
                    }
                }
                OP_CLOSE => {
                    savestate!();
                    unsafe {
                        crate::core::lfunc::luaF_close(l, a, crate::core::lfunc::CloseMode::Scope)?
                    }
                }
                OP_TBC => {
                    savestate!();
                    s.luaF_newtbcupval(a, unsafe { (*p).local_name(pc - 1, i.a()) })?
                }
                OP_JMP => pc = pc.checked_add_signed(i.sj()).ok_or_else(|| badpc(s))?,
                OP_EQ..=OP_TESTSET => {
                    // lvm.c docondjump. Only EQ and the non-numeric
                    // fallbacks can invoke Lua or raise comparison errors.
                    let yes = match op {
                        OP_EQ => {
                            let (x, y) = (s.slot(a), reg!(b));
                            savestate!();
                            // SAFETY: both operands are rooted until completion.
                            unsafe { luaV_equalobj(l, x, y)? }
                        }
                        OP_LT | OP_LE => {
                            let (x, y) = (s.slot(a), reg!(b));
                            let le = op == OP_LE;
                            if let Some(result) = numeric_order(x, y, le) {
                                result
                            } else {
                                savestate!();
                                // SAFETY: the frame roots x and y across a call.
                                unsafe { luaV_finishorder(l, x, y, le)? }
                            }
                        }
                        OP_EQK => s.slot(a).raw_equal(constant!(b)),
                        OP_EQI => {
                            let x = s.slot(a);
                            let imm = b as i64 - 127;
                            x.as_integer() == Some(imm) || x.as_float() == Some(imm as f64)
                        }
                        OP_LTI | OP_LEI | OP_GTI | OP_GEI => {
                            let x = s.slot(a);
                            let imm = b as i64 - 127;
                            let flip = matches!(op, OP_GTI | OP_GEI);
                            let le = matches!(op, OP_LEI | OP_GEI);
                            if let Some(n) = x.as_integer() {
                                let (left, right) = if flip { (imm, n) } else { (n, imm) };
                                if le { left <= right } else { left < right }
                            } else if let Some(n) = x.as_float() {
                                let f = imm as f64;
                                let (left, right) = if flip { (f, n) } else { (n, f) };
                                if le { left <= right } else { left < right }
                            } else {
                                // Only a metamethod observes the source type of
                                // a small immediate (ltm.c luaT_callorderiTM).
                                let v = if c != 0 {
                                    TValue::float(imm as f64)
                                } else {
                                    TValue::integer(imm)
                                };
                                let (left, right) = if flip { (v, x) } else { (x, v) };
                                savestate!();
                                // SAFETY: x is rooted. The immediate has no GC edges.
                                unsafe { luaV_finishorder(l, left, right, le)? }
                            }
                        }
                        OP_TEST => s.slot(a).truth(),
                        OP_TESTSET => {
                            let v = reg!(b);
                            let result = v.truth();
                            if result == k {
                                s.put(a, v)
                            }
                            result
                        }
                        _ => return Err(badpc(s)),
                    };
                    // SAFETY: normal completion returned to this activation.
                    // A yielded comparison instead goes through luaV_resume.
                    pc = branch(unsafe { &mut *l }, p, pc, yes == k)?;
                }
                OP_FORLOOP if a + 2 < limit && pc >= i.bx() => {
                    // lvm.c selects the representation from the step slot.
                    if let Some(step) = s.slot(a + 1).as_integer() {
                        let count = s.slot(a).as_integer().ok_or_else(|| badpc(s))? as u64;
                        if count != 0 {
                            let idx = s.slot(a + 2).as_integer().ok_or_else(|| badpc(s))?;
                            s.put(a, TValue::integer((count - 1) as i64));
                            s.put(a + 2, TValue::integer(idx.wrapping_add(step)));
                            pc -= i.bx();
                        }
                    } else if floatforloop(s, a, pc)? {
                        pc -= i.bx();
                    }
                }
                OP_FORPREP if a + 2 < limit => {
                    savestate!();
                    if forprep(s, a)? {
                        pc += i.bx() + 1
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
                    // SAFETY: the current closure roots p and all children.
                    let sub = unsafe { (&*p).children.get(i.bx()) }
                        .ok_or_else(|| bad(s))?
                        .value();
                    s.pushclosure(sub, s.slot(base - 1), base, a)
                        .ok_or_else(|| memory(s))?;
                    if s.gc_due() {
                        s.top = a + 1;
                        s.luaC_checkGC();
                    }
                }
                OP_VARARGPREP if pc == 1 && unsafe { (*p).flags } & (PF_VATAB | PF_VAHID) != 0 => {
                    savepc!();
                    let func = s.calls.frame().func();
                    let (at, end) = luaT_adjustvarargs(s, func, FrameLayout::from(unsafe { &*p }))?;
                    let active = s.calls.ci();
                    active.slide_varargs(at);
                    debug_assert_eq!(active.limit(), end);
                    if s.hooks.enabled() {
                        unsafe { lhooks::tracecall(l, p)? }
                    }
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
                    if s.slot(a).tt != LUA_TNIL {
                        savestate!();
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
                        luaD_precall_lua(s, a, layout, c as u8, extra)?;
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
                        s.top = s.top.max(ci.reserved_top());
                        // SAFETY: results stay rooted through the close.
                        // Only offsets survive a callback or relocation.
                        unsafe {
                            crate::core::lfunc::luaF_close(
                                l,
                                base,
                                crate::core::lfunc::CloseMode::KeepTop,
                            )?
                        }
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
