use super::{code::Code, numeric};
use crate::core::{
    ldebug,
    ldo::{self, Call, VmResult},
    lfunc,
    lfunc::{LClosure, UpVal},
    lgc, lhooks,
    lobject::luaO_rawarith,
    lstate::{CallInfo, lua_State},
    ltm,
};
use crate::defs::{
    lobject::{StackValue, TValue},
    lopcodes::*,
};
use crate::ffi::lua::*;
use std::sync::atomic::Ordering::Relaxed;

#[inline]
fn check(valid: bool) -> VmResult<()> {
    if valid { Ok(()) } else { Err(LUA_ERRRUN) }
}

// A trap runs before the instruction. Keep interruption and hook work
// outside the dispatch loop. No address from the old window is returned.
#[cold]
#[inline(never)]
unsafe fn poll(
    l: *mut lua_State,
    ci: *mut CallInfo,
    pc: *const Instruction,
    pending: bool,
    trap: i32,
    has_next: bool,
) -> VmResult<i32> {
    unsafe {
        if pending && crate::CLI_INTERRUPT.swap(false, Relaxed) {
            (*ci).state.lua.savedpc = pc;
            return Err(ldebug::run_error(l, b"interrupted!"));
        }
        if trap == 0 {
            return Ok(0);
        }
        check(has_next)?;
        lhooks::traceexec(l, ci, pc)
    }
}

/// Preconditions: l is the active thread. Its current Lua frame owns a
/// rooted, published prototype, function slot and complete register window.
/// Only code storage stays borrowed across calls. No CI is freed while
/// active. The caller has marked the outermost frame FRESH.
pub(crate) unsafe fn luaV_execute(l: *mut lua_State) -> VmResult<()> {
    // SAFETY: accesses below are scoped to the current instruction.
    // All potentially relocating operations publish PC before entry and
    // refresh the register window before the next stack dereference.
    unsafe {
        let mut trap = (*l).hookmask;
        'frame: loop {
            // A call or return has already installed its frame. Neither a
            // previous stack base nor a second CI is carried around this edge.
            let ci = (*l).ci;
            check(!ci.is_null() && (*ci).is_lua())?;
            let func = (*ci).func.ptr;
            let cl = (*func).get().lua_closure().ok_or(LUA_ERRRUN)?;
            let p = (*cl).prototype;
            let mut code = Code::resume(&(*p).code, (*ci).state.lua.savedpc).ok_or(LUA_ERRRUN)?;
            let mut base = if trap == 0 {
                func.add(1)
            } else {
                trap = lhooks::tracecall(l, ci)?;
                // A hook can relocate the stack. Reload only after reentry.
                (*ci).func.ptr.add(1)
            };
            let slots = usize::from((*p).slots);
            // The active function slot and stack_last belong to the same
            // stack allocation, refreshed after tracecall. A negative gap
            // rejects a base in the emergency reserve. Slots is a byte.
            check((*l).stack_last.ptr.offset_from(base) >= slots as isize)?;
            loop {
                // Poll once per instruction. Claim an observed interrupt
                // before tracing, even if both events arrived together.
                let pending = crate::CLI_INTERRUPT.load(Relaxed);
                if (trap | i32::from(pending)) != 0 {
                    trap = poll(l, ci, code.next_address(), pending, trap, code.has_next())?;
                    debug_assert_eq!((*l).ci, ci);
                    base = (*ci).func.ptr.add(1);
                }
                let i = code.fetch().ok_or(LUA_ERRRUN)?;
                let op = i.op();
                macro_rules! reg {
                    ($idx:expr) => {{
                        let index = $idx;
                        check(index < slots)?;
                        base.add(index)
                    }};
                }
                macro_rules! read {
                    ($idx:expr) => {
                        (*reg!($idx)).get()
                    };
                }
                macro_rules! store {
                    ($idx:expr,$v:expr) => {{
                        let value = $v;
                        (*reg!($idx)).set(value);
                    }};
                }
                macro_rules! constant {
                    ($idx:expr) => {
                        *(&(*p).constants).get($idx).ok_or(LUA_ERRRUN)?
                    };
                }
                macro_rules! capture {
                    ($idx:expr) => {
                        LClosure::capture(cl, $idx).ok_or(LUA_ERRRUN)?
                    };
                }
                // Publication never implicitly sets top. Dynamic calls and
                // result windows own their top, protected operations use ci.top.
                macro_rules! save {
                    () => {
                        (*ci).state.lua.savedpc = code.next_address()
                    };
                }
                macro_rules! refresh {
                    () => {{
                        debug_assert_eq!((*l).ci, ci);
                        trap = (*ci).state.lua.trap;
                        base = (*ci).func.ptr.add(1);
                    }};
                }
                macro_rules! protect {
                    ($expr:expr) => {{
                        save!();
                        (*l).top.ptr = (*ci).top.ptr;
                        let result = $expr?;
                        refresh!();
                        result
                    }};
                }
                macro_rules! jump {
                    ($n:expr) => {{
                        let at = code.jump(&(*p).code, $n).ok_or(LUA_ERRRUN)?;
                        check(at != 0 || (*p).flags & 3 == 0)?;
                    }};
                }
                macro_rules! leave {
                    () => {{
                        if (*ci).status & CallInfo::FRESH != 0 {
                            return Ok(());
                        }
                        // Both poscall and the fixed return commit the caller
                        // before we resume. Never keep its stack base across hooks.
                        debug_assert_eq!((*ci).previous, (*l).ci);
                        trap = (*(*l).ci).state.lua.trap;
                        continue 'frame;
                    }};
                }
                // lvm.c RETURN0 and RETURN1 share the hook contract. Keep
                // the arity constant in each handler, including MULTRET.
                macro_rules! fixed_return {
                    ($n:literal) => {{
                        let a = i.a();
                        check((*p).flags & 1 == 0)?;
                        let n: usize = $n;
                        check(ldo::can_replace(l, (*ci).func.ptr))?;
                        if (*l).hookmask != 0 {
                            check(a + n <= slots)?;
                            (*l).top.ptr = base.add(a + n);
                            save!();
                            ldo::poscall(l, ci, n)?;
                        } else {
                            let dest = (*ci).func.ptr;
                            let count = match (*ci).wanted() {
                                LUA_MULTRET => n,
                                wanted => wanted as usize,
                            };
                            check(count <= (*l).stack_last.ptr.offset_from_unsigned(dest))?;
                            if n == 1 {
                                check(a < slots)?;
                            }
                            (*l).ci = (*ci).previous;
                            if n == 1 && count != 0 {
                                StackValue::move_value(dest, base.add(a));
                            }
                            for idx in n..count {
                                (*dest.add(idx)).set_nil();
                            }
                            (*l).top.ptr = dest.add(count);
                        }
                        leave!();
                    }};
                }
                // As in lvm.c, each opcode fixes both operand forms and the
                // operation. Keep the MMBIN companion for non-numeric inputs.
                macro_rules! arith {
                    ($kind:ident, $x:expr, $y:expr) => {{
                        match luaO_rawarith($kind, $x, $y) {
                            Ok(Some(v)) => {
                                let mm = code.fetch().ok_or(LUA_ERRRUN)?;
                                check(matches!(mm.op(), OP_MMBIN..=OP_MMBINK))?;
                                store!(i.a(), v);
                            }
                            Ok(None) => {}
                            Err(msg) => {
                                save!();
                                (*l).top.ptr = (*ci).top.ptr;
                                return Err(ldebug::run_error(l, msg));
                            }
                        }
                    }};
                }
                match op {
                    OP_MOVE => StackValue::move_value(reg!(i.a()), reg!(i.b())),
                    OP_LOADI => store!(i.a(), TValue::integer(i.sbx())),
                    OP_LOADF => store!(i.a(), TValue::float(i.sbx() as f64)),
                    OP_LOADK => store!(i.a(), constant!(i.bx())),
                    OP_LOADKX => {
                        let a = i.a();
                        let n = code.extra().ok_or(LUA_ERRRUN)?;
                        store!(a, constant!(n));
                    }
                    OP_LOADTRUE | OP_LOADFALSE | OP_LFALSESKIP => {
                        let a = i.a();
                        store!(a, TValue::boolean(op == OP_LOADTRUE));
                        if op == OP_LFALSESKIP {
                            jump!(1);
                        }
                    }
                    OP_LOADNIL => {
                        let (a, b) = (i.a(), i.b());
                        check(a + b < slots)?;
                        for r in a..=a + b {
                            (*base.add(r)).set_nil();
                        }
                    }
                    OP_GETUPVAL => store!(i.a(), UpVal::read(capture!(i.b()))),
                    OP_SETUPVAL => {
                        let (a, b) = (i.a(), i.b());
                        let cell = capture!(b);
                        let v = read!(a);
                        UpVal::set(cell, v);
                        lgc::upvalue_barrier(l, cell, v);
                    }
                    OP_GETTABUP | OP_GETTABLE | OP_GETI | OP_GETFIELD | OP_SELF => {
                        let (a, b, c) = (i.a(), i.b(), i.c());
                        let object = if op == OP_GETTABUP {
                            UpVal::read(capture!(b))
                        } else {
                            read!(b)
                        };
                        let key = match op {
                            OP_GETTABLE => read!(c),
                            OP_GETI => TValue::integer(c as i64),
                            _ => constant!(c),
                        };
                        if op == OP_SELF {
                            store!(a + 1, object);
                        }
                        // Consume the probe before reentry. A suspended
                        // lookup commits via finishOp, never by replaying it.
                        let result = match op {
                            OP_GETI => ltm::integer(object, c as i64),
                            OP_GETTABLE => ltm::luaV_fastget(object, key),
                            _ => ltm::field(object, key),
                        };
                        let value = match result {
                            Ok(value) => value,
                            Err(miss) => protect!(ltm::luaV_finishget(l, object, key, miss)),
                        };
                        store!(a, value);
                    }
                    OP_SETTABUP | OP_SETTABLE | OP_SETI | OP_SETFIELD => {
                        let (a, b, c, k) = (i.a(), i.b(), i.c(), i.0 & 0x8000 != 0);
                        let object = if op == OP_SETTABUP {
                            UpVal::read(capture!(a))
                        } else {
                            read!(a)
                        };
                        let key = match op {
                            OP_SETTABLE => read!(b),
                            OP_SETI => TValue::integer(b as i64),
                            _ => constant!(b),
                        };
                        let value = if k { constant!(c) } else { read!(c) };
                        protect!(ltm::luaV_set(l, object, key, value));
                    }
                    OP_NEWTABLE => {
                        let (a, b, k) = (i.a(), i.b(), i.0 & 0x8000 != 0);
                        let log = b & 63;
                        let extra = code.extra().ok_or(LUA_ERRRUN)?;
                        check(k == (extra != 0))?;
                        let records = if log == 0 {
                            0
                        } else {
                            1u32.checked_shl((log - 1) as u32).ok_or(LUA_ERRRUN)? as usize
                        };
                        let array = extra
                            .checked_mul(1024)
                            .and_then(|n| n.checked_add((i.0 >> 22) as usize))
                            .ok_or(LUA_ERRRUN)?;
                        save!();
                        (*l).top.ptr = reg!(a).add(1);
                        crate::core::ltable::runtime::new_table(l, a, array, records)?;
                        refresh!();
                    }
                    OP_ADDI => arith!(OP_ADD, read!(i.b()), TValue::integer(i.c() as i64 - 127)),
                    OP_ADDK => arith!(OP_ADD, read!(i.b()), constant!(i.c())),
                    OP_SUBK => arith!(OP_SUB, read!(i.b()), constant!(i.c())),
                    OP_MULK => arith!(OP_MUL, read!(i.b()), constant!(i.c())),
                    OP_MODK => arith!(OP_MOD, read!(i.b()), constant!(i.c())),
                    OP_POWK => arith!(OP_POW, read!(i.b()), constant!(i.c())),
                    OP_DIVK => arith!(OP_DIV, read!(i.b()), constant!(i.c())),
                    OP_IDIVK => arith!(OP_IDIV, read!(i.b()), constant!(i.c())),
                    OP_BANDK => arith!(OP_BAND, read!(i.b()), constant!(i.c())),
                    OP_BORK => arith!(OP_BOR, read!(i.b()), constant!(i.c())),
                    OP_BXORK => arith!(OP_BXOR, read!(i.b()), constant!(i.c())),
                    OP_SHLI => arith!(OP_SHL, TValue::integer(i.c() as i64 - 127), read!(i.b())),
                    OP_SHRI => arith!(OP_SHR, read!(i.b()), TValue::integer(i.c() as i64 - 127)),
                    OP_ADD => arith!(OP_ADD, read!(i.b()), read!(i.c())),
                    OP_SUB => arith!(OP_SUB, read!(i.b()), read!(i.c())),
                    OP_MUL => arith!(OP_MUL, read!(i.b()), read!(i.c())),
                    OP_MOD => arith!(OP_MOD, read!(i.b()), read!(i.c())),
                    OP_POW => arith!(OP_POW, read!(i.b()), read!(i.c())),
                    OP_DIV => arith!(OP_DIV, read!(i.b()), read!(i.c())),
                    OP_IDIV => arith!(OP_IDIV, read!(i.b()), read!(i.c())),
                    OP_BAND => arith!(OP_BAND, read!(i.b()), read!(i.c())),
                    OP_BOR => arith!(OP_BOR, read!(i.b()), read!(i.c())),
                    OP_BXOR => arith!(OP_BXOR, read!(i.b()), read!(i.c())),
                    OP_SHL => arith!(OP_SHL, read!(i.b()), read!(i.c())),
                    OP_SHR => arith!(OP_SHR, read!(i.b()), read!(i.c())),
                    OP_MMBIN..=OP_MMBINK => {
                        let (a, b, c, k) = (i.a(), i.b(), i.c(), i.0 & 0x8000 != 0);
                        let prev = code.previous(&(*p).code, 2).ok_or(LUA_ERRRUN)?;
                        check(
                            matches!(prev.op(), OP_ADDI..=OP_SHR)
                                && prev.a() < slots
                                && (ltm::TM_ADD..ltm::TM_UNM).contains(&c),
                        )?;
                        let mut x = read!(a);
                        let mut y = match op {
                            OP_MMBIN => read!(b),
                            OP_MMBINI => TValue::integer(b as i64 - 127),
                            _ => constant!(b),
                        };
                        if op != OP_MMBIN && k {
                            std::mem::swap(&mut x, &mut y)
                        }
                        let result = protect!(ltm::luaT_trybinTM(l, x, y, c));
                        store!(prev.a(), result);
                    }
                    OP_UNM | OP_BNOT => {
                        let (a, b) = (i.a(), i.b());
                        let x = read!(b);
                        let result = match luaO_rawarith(op, x, x)
                            .map_err(|msg| ldebug::run_error(l, msg))?
                        {
                            Some(v) => v,
                            None => protect!(ltm::luaT_trybinTM(
                                l,
                                x,
                                x,
                                ltm::TM_UNM + usize::from(op == OP_BNOT)
                            )),
                        };
                        store!(a, result);
                    }
                    OP_NOT => store!(i.a(), TValue::boolean(!read!(i.b()).truth())),
                    OP_LEN => {
                        let (a, b) = (i.a(), i.b());
                        let obj = read!(b);
                        let v = protect!(ltm::luaV_objlen(l, obj));
                        store!(a, v);
                    }
                    OP_CONCAT => {
                        let (a, b) = (i.a(), i.b());
                        check(b >= 2 && a + b <= slots)?;
                        save!();
                        (*l).top.ptr = base.add(a + b);
                        ltm::luaV_concat(l, b)?;
                        lua_State::check_gc(l);
                        refresh!();
                    }
                    OP_CLOSE => {
                        let a = i.a();
                        protect!(lfunc::close(l, reg!(a), false));
                    }
                    OP_TBC => {
                        let a = i.a();
                        protect!(lfunc::mark_close(l, reg!(a)));
                    }
                    OP_JMP => {
                        jump!(i.sj());
                        trap = (*ci).state.lua.trap;
                    }
                    OP_EQ..=OP_TESTSET => {
                        let (a, b, c, k) = (i.a(), i.b(), i.c(), i.0 & 0x8000 != 0);
                        let cond = match op {
                            OP_EQ => protect!(ltm::luaV_equalobj(l, read!(a), read!(b))),
                            OP_LT | OP_LE => {
                                protect!(ltm::luaV_order(l, read!(a), read!(b), op == OP_LE))
                            }
                            OP_EQK => read!(a).raw_equal(constant!(b)),
                            OP_EQI => read!(a).raw_equal(TValue::integer(b as i64 - 127)),
                            OP_TEST => read!(a).truth(),
                            OP_TESTSET => {
                                let v = read!(b);
                                if v.truth() == k {
                                    store!(a, v);
                                }
                                v.truth()
                            }
                            _ => {
                                let x = read!(a);
                                let y = if c != 0 {
                                    TValue::float((b as i64 - 127) as f64)
                                } else {
                                    TValue::integer(b as i64 - 127)
                                };
                                let (left, right) = if matches!(op, OP_GTI | OP_GEI) {
                                    (y, x)
                                } else {
                                    (x, y)
                                };
                                protect!(ltm::luaV_order(
                                    l,
                                    left,
                                    right,
                                    matches!(op, OP_LEI | OP_GEI)
                                ))
                            }
                        };
                        let j = code.fetch().ok_or(LUA_ERRRUN)?;
                        check(j.op() == OP_JMP)?;
                        if cond == k {
                            jump!(j.sj());
                            trap = (*ci).state.lua.trap;
                        }
                    }
                    OP_CALL => {
                        let (a, b, c) = (i.a(), i.b(), i.c());
                        // B includes the function, C includes one extra slot.
                        // Even open calls need A. All fields are bytes, so
                        // the combined span cannot overflow usize.
                        let span = b.max(1).max(c.saturating_sub(1));
                        check(a + span <= slots)?;
                        let func = base.add(a);
                        if b != 0 {
                            (*l).top.ptr = func.add(b);
                        }
                        save!();
                        match ldo::prepare_call(l, func, c as i32 - 1)? {
                            Call::Lua => {
                                trap = (*l).hookmask;
                                continue 'frame;
                            }
                            Call::Host(_) => refresh!(),
                        }
                    }
                    OP_TAILCALL => {
                        let (a, b) = (i.a(), i.b());
                        let func = reg!(a);
                        if b != 0 {
                            check(a + b <= slots)?;
                            (*l).top.ptr = func.add(b);
                        }
                        check((*l).top.ptr > func)?;
                        save!();
                        if i.0 & 0x8000 != 0 {
                            lfunc::close_upvalues(l, base);
                        }
                        check(ldo::can_replace(l, base))?;
                        let delta = displacement(l, ci, i.c())?;
                        match ldo::prepare_tailcall(l, func, delta)? {
                            Call::Lua => {
                                debug_assert_eq!(ci, (*l).ci);
                                trap = (*l).hookmask;
                                continue 'frame;
                            }
                            Call::Host(n) => {
                                (*ci).func.ptr = (*ci).func.ptr.sub(delta);
                                ldo::poscall(l, ci, n)?;
                                leave!();
                            }
                        }
                    }
                    OP_RETURN => {
                        let (a, b, c, k) = (i.a(), i.b(), i.c(), i.0 & 0x8000 != 0);
                        check(a <= slots)?;
                        let first = base.add(a);
                        let n = if b == 0 {
                            check((*l).top.ptr >= first)?;
                            (*l).top.ptr.offset_from_unsigned(first)
                        } else {
                            check(a + b - 1 <= slots)?;
                            b - 1
                        };
                        save!();
                        if k {
                            (*ci).transfer.nres = n as i32;
                            if (*l).top.ptr < (*ci).top.ptr {
                                (*l).top.ptr = (*ci).top.ptr;
                            }
                            lfunc::close(l, base, true)?;
                            base = (*ci).func.ptr.add(1);
                        }
                        check(ldo::can_replace(l, base))?;
                        let delta = displacement(l, ci, c)?;
                        (*ci).func.ptr = (*ci).func.ptr.sub(delta);
                        let available = (*l).stack_last.ptr.offset_from_unsigned(base);
                        check(a + n <= available)?;
                        (*l).top.ptr = base.add(a + n);
                        ldo::poscall(l, ci, n)?;
                        leave!();
                    }
                    OP_RETURN0 => fixed_return!(0),
                    OP_RETURN1 => fixed_return!(1),
                    OP_FORLOOP => {
                        let a = i.a();
                        // A hook may have edited the control slots. Check the
                        // live tags before updating only the fields that change.
                        let counter = read!(a);
                        let step = read!(a + 1);
                        let index = read!(a + 2);
                        macro_rules! control {
                            ($value:expr) => {
                                $value.map_err(|reason| {
                                    save!();
                                    (*l).top.ptr = (*ci).top.ptr;
                                    ldebug::for_error(l, reason)
                                })?
                            };
                        }
                        if let Some(d) = step.as_integer() {
                            let remaining = control!(
                                counter
                                    .as_integer()
                                    .ok_or(numeric::ForError::InvalidControl)
                            ) as u64;
                            if remaining != 0 {
                                let x = control!(
                                    index.as_integer().ok_or(numeric::ForError::InvalidControl)
                                );
                                store!(a, TValue::integer((remaining - 1) as i64));
                                store!(a + 2, TValue::integer(x.wrapping_add(d)));
                                jump!(-(i.bx() as isize));
                            }
                        } else if let Some(next) =
                            control!(numeric::float_loop(counter, step, index))
                        {
                            store!(a + 2, next);
                            jump!(-(i.bx() as isize));
                        }
                        trap = (*ci).state.lua.trap;
                    }
                    OP_FORPREP => {
                        let a = i.a();
                        match numeric::prepare([read!(a), read!(a + 1), read!(a + 2)]) {
                            Ok(Some(values)) => {
                                for (r, v) in values.into_iter().enumerate() {
                                    store!(a + r, v);
                                }
                            }
                            Ok(None) => jump!(i.bx() as isize + 1),
                            Err(reason) => {
                                save!();
                                (*l).top.ptr = (*ci).top.ptr;
                                return Err(ldebug::for_error(l, reason));
                            }
                        }
                        trap = (*ci).state.lua.trap;
                    }
                    OP_TFORPREP | OP_TFORCALL | OP_TFORLOOP => {
                        let a = i.a();
                        let mut stage = i;
                        if op == OP_TFORPREP {
                            let control = read!(a + 2);
                            let closing = read!(a + 3);
                            store!(a + 3, control);
                            store!(a + 2, closing);
                            protect!(lfunc::mark_close(l, reg!(a + 2)));
                            jump!(i.bx() as isize);
                            stage = code.fetch().ok_or(LUA_ERRRUN)?;
                            check(stage.op() == OP_TFORCALL && stage.a() == a)?;
                        }
                        if stage.op() == OP_TFORCALL {
                            check(a + 6 <= slots && a + 3 + stage.c() <= slots)?;
                            check(ldo::can_replace(l, reg!(a + 3)))?;
                            store!(a + 5, read!(a + 3));
                            store!(a + 4, read!(a + 1));
                            store!(a + 3, read!(a));
                            (*l).top.ptr = base.add(a + 6);
                            save!();
                            ldo::call_yieldable(l, 2, stage.c() as i32)?;
                            refresh!();
                            stage = code.fetch().ok_or(LUA_ERRRUN)?;
                            check(stage.op() == OP_TFORLOOP && stage.a() == a)?;
                        }
                        if read!(a + 3).tt != LUA_TNIL {
                            jump!(-(stage.bx() as isize));
                        }
                    }
                    OP_SETLIST => {
                        let (a, b, k) = (i.a(), i.b(), i.0 & 0x8000 != 0);
                        let table = read!(a).table().ok_or(LUA_ERRRUN)?;
                        let vb = b & 63;
                        let start = base.add(a + 1);
                        let count = if vb == 0 {
                            check((*l).top.ptr >= start)?;
                            (*l).top.ptr.offset_from_unsigned(start)
                        } else {
                            check(a + vb < slots)?;
                            (*l).top.ptr = (*ci).top.ptr;
                            vb
                        };
                        let high = if k {
                            code.extra().ok_or(LUA_ERRRUN)?
                        } else {
                            0
                        };
                        let offset = high
                            .checked_mul(1024)
                            .and_then(|v| v.checked_add((i.0 >> 22) as usize))
                            .ok_or(LUA_ERRRUN)?;
                        save!();
                        crate::core::ltable::runtime::set_list(l, table, a, offset, count)?;
                        refresh!();
                    }
                    OP_CLOSURE => {
                        let a = i.a();
                        check(a < slots)?;
                        let child = (&(*p).children)
                            .get(i.bx())
                            .ok_or(LUA_ERRRUN)?
                            .value()
                            .proto()
                            .ok_or(LUA_ERRRUN)?;
                        save!();
                        (*l).top.ptr = (*ci).top.ptr;
                        lfunc::push_closure(l, child, cl, a)?;
                        base = (*ci).func.ptr.add(1);
                        (*l).top.ptr = base.add(a + 1);
                        lua_State::check_gc(l);
                        refresh!();
                    }
                    OP_VARARG => {
                        let (a, b, c, k) = (i.a(), i.b(), i.c(), i.0 & 0x8000 != 0);
                        check(a <= slots && (c == 0 || a + c - 1 <= slots))?;
                        protect!(ltm::get_varargs(l, ci, a, c as i32 - 1, k.then_some(b)));
                    }
                    OP_GETVARG => {
                        let (a, c) = (i.a(), i.c());
                        let value = ltm::get_vararg(l, ci, read!(c))?;
                        store!(a, value);
                    }
                    OP_ERRNNIL => {
                        let a = i.a();
                        if read!(a).tt != LUA_TNIL {
                            save!();
                            (*l).top.ptr = (*ci).top.ptr;
                            return Err(ldebug::global_error(l, cl, i.bx()));
                        }
                    }
                    OP_VARARGPREP => {
                        check(code.position(&(*p).code) == Some(1))?;
                        save!();
                        ltm::adjust_varargs(l, ci, p)?;
                        if (*ci).state.lua.trap != 0 {
                            lhooks::call_event(l, ci)?;
                            (*l).oldpc = 1;
                        }
                        refresh!();
                    }
                    _ => {
                        save!();
                        return Err(LUA_ERRRUN);
                    }
                }
            }
        }
    }
}

/// A vararg frame's restored function must lie strictly above the caller's
/// function slot. The loader also checks C against the prototype signature.
unsafe fn displacement(l: *mut lua_State, ci: *mut CallInfo, c: usize) -> VmResult<usize> {
    unsafe {
        let cl = (*(*ci).func.ptr).get().lua_closure().ok_or(LUA_ERRRUN)?;
        let p = (*cl).prototype;
        if (*p).flags & 1 == 0 {
            check(c == 0)?;
            return Ok(0);
        }
        check(c == usize::from((*p).params) + 1)?;
        let n = usize::try_from((*ci).state.lua.nextraargs).map_err(|_| LUA_ERRRUN)?;
        let delta = n.checked_add(c).ok_or(LUA_ERRRUN)?;
        let prev = (*ci).previous;
        check(!prev.is_null() && (*ci).func.ptr > (*prev).func.ptr)?;
        check(delta < (*ci).func.ptr.offset_from_unsigned((*prev).func.ptr))?;
        check((*prev).func.ptr >= (*l).stack.ptr)?;
        Ok(delta)
    }
}
