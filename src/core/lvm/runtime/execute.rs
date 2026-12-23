use super::super::validate;
use super::{boundary, code::Code, numeric, window::Window};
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
pub(super) fn check(valid: bool) -> VmResult<()> {
    if valid { Ok(()) } else { Err(LUA_ERRRUN) }
}

// A trap runs before the instruction. Keep interruption and hook work
// outside the dispatch loop. No address from the old window is returned.
#[cold]
#[inline(never)]
unsafe fn poll(
    l: *mut lua_State,
    ci: *mut CallInfo,
    pc: super::SavedPc,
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
/// Only an immediate transfer from Target::install may supply installed.
/// Coroutine entry supplies None even if suspended on the first word.
pub(in crate::core) unsafe fn luaV_execute(
    l: *mut lua_State,
    installed: Option<ldo::Installed>,
) -> VmResult<()> {
    // SAFETY: accesses below are scoped to the current instruction.
    // All potentially relocating operations publish PC before entry and
    // refresh the register window before the next stack dereference.
    unsafe {
        let mut trap = (*l).hookmask;
        // Resolve the source at the transfer site. No pending installation
        // or source discriminator survives a dispatch iteration.
        macro_rules! begin {
            ($active:expr) => {{
                // The closure was checked after the last possible allocation.
                // Nothing between installation and this point may reenter.
                let (ci, cl) = $active.into_frame();
                let p = (*cl).prototype;
                let code = Code::first(&(*p).code).ok_or(LUA_ERRRUN)?;
                debug_assert_eq!((*ci).state.lua.savedpc, code.save());
                debug_assert_eq!((*(*ci).func.ptr).get().lua_closure(), Some(cl));
                (ci, cl, p, code)
            }};
        }
        macro_rules! resume {
            ($ci:expr) => {{
                // Return or suspension can cross arbitrary reentry. Bind
                // the saved PC only after verifying the live program.
                let ci = $ci;
                let cl = (*(*ci).func.ptr).get().lua_closure().ok_or(LUA_ERRRUN)?;
                let p = (*cl).prototype;
                check((*ci).state.lua.program.matches(p))?;
                let code = Code::enter(&(*p).code, (*ci).state.lua.savedpc).ok_or(LUA_ERRRUN)?;
                (ci, cl, p, code)
            }};
        }
        let (mut ci, mut cl, mut p, mut code) = match installed {
            Some(active) => begin!(active),
            None => {
                let suspended = (*l).ci;
                check(!suspended.is_null() && (*suspended).is_lua())?;
                resume!(suspended)
            }
        };
        'frame: loop {
            debug_assert_eq!((*l).ci, ci);
            debug_assert!(!ci.is_null() && (*ci).is_lua());
            let func = (*ci).func.ptr;
            let slots = usize::from((*p).slots);
            let mut window = if trap == 0 {
                Window::installed(l, func, slots)
            } else {
                trap = lhooks::tracecall(l, ci)?;
                Window::restore(l, ci, cl, slots)?
            };
            // tracecall and traceexec return a boolean trap (0 or 1).
            // The publication mask is sticky across all trap changes.
            let mut events = (trap as u8) | (*p).publication.events();
            loop {
                // The storage classification belongs to the program and
                // cannot be cleared by a hook resetting its trap bit.
                let pending = crate::CLI_INTERRUPT.load(Relaxed);
                let i = if events | (pending as u8) != 0 {
                    let checked = events & validate::CHECKED;
                    if pending || events & 1 != 0 {
                        window.retire();
                        let trace = poll(
                            l,
                            ci,
                            code.save(),
                            pending,
                            i32::from(events & 1),
                            code.has_next(&(*p).code),
                        )?;
                        events = checked | trace as u8;
                        window = Window::restore(l, ci, cl, slots)?;
                    }
                    let i = code.fetch(&(*p).code).ok_or(LUA_ERRRUN)?;
                    if checked != 0 {
                        let at = code.position(&(*p).code).ok_or(LUA_ERRRUN)? - 1;
                        check(validate::word(&*p, at, i))?;
                    }
                    // Checked storage or a hook can reach this path.
                    // Reject operand data explicitly, preserving the
                    // original failure PC even for an external buffer.
                    if i.op() >= OP_EXTRAARG {
                        (*ci).state.lua.savedpc = code.save();
                        return Err(LUA_ERRRUN);
                    }
                    i
                } else {
                    // SAFETY: entry and every taken jump require pc < end.
                    // With CHECKED clear, the immutable last word is RETURN,
                    // RETURN0 or RETURN1. All three leave this loop. A helper
                    // fetch uses companion() or tests for JMP/TFORLOOP.
                    // The validated MMBIN skip cannot cross a final return.
                    // Hook polling never advances this local cursor. Every
                    // resumed or replaced frame passes the entry check again.
                    code.fetch_present(&(*p).code)
                };
                let op = i.op();
                // SAFETY: use only fields/spans proved by validate::word for
                // this opcode. CLOSE admits the one-past index, MMBIN uses
                // another word and TFOR can consume a second stage. Each has
                // a separate guard below. No top-derived operand is admitted.
                // Reentry refreshes base before dereferencing the next slot.
                macro_rules! reg {
                    ($idx:expr) => {{ window.register($idx) }};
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
                        (*ci).state.lua.savedpc = code.save()
                    };
                }
                macro_rules! refresh {
                    () => {{
                        window = Window::restore(l, ci, cl, slots)?;
                        events = (events & validate::CHECKED) | (*ci).state.lua.trap as u8;
                    }};
                }
                macro_rules! protect {
                    ($expr:expr) => {{
                        save!();
                        (*l).top.ptr = (*ci).top.ptr;
                        window.retire();
                        let result = $expr?;
                        refresh!();
                        result
                    }};
                }
                macro_rules! jump {
                    ($n:expr) => {{
                        let delta = $n;
                        if events & validate::CHECKED != 0 {
                            let at = code.jump(&(*p).code, delta).ok_or(LUA_ERRRUN)?;
                            check(code.has_next(&(*p).code) && (at != 0 || (*p).flags & 3 == 0))?;
                        } else {
                            // SAFETY: word() proved each relative target at
                            // publication, including paired JMP and TFORLOOP.
                            // The program cannot change across a callback.
                            // Successful arithmetic skips exactly one MMBIN*
                            // word, which cannot be the terminal return.
                            code.transfer(&(*p).code, delta);
                        }
                    }};
                }
                macro_rules! leave {
                    ($completed:expr) => {{
                        let Some(caller) = $completed.resume() else {
                            return Ok(());
                        };
                        (ci, cl, p, code) = resume!(caller);
                        trap = (*caller).state.lua.trap;
                        continue 'frame;
                    }};
                }
                // Only the hook path exposes a result range to a callback.
                // Both paths retire the window before committing the return.
                macro_rules! fixed_return {
                    ($n:literal) => {{
                        let a = i.a();
                        let n: usize = $n;
                        debug_assert_eq!((*p).flags & 1, 0);
                        let completed = if (*l).hookmask != 0 {
                            check(a + n <= slots && ldo::can_replace(l, (*ci).func.ptr))?;
                            (*l).top.ptr = window.limit(a + n);
                            save!();
                            window.retire();
                            ldo::poscall(l, ci, n)?
                        } else {
                            let source = if n == 1 { Some(reg!(a)) } else { None };
                            window.retire();
                            ldo::return_fixed(l, ci, source)?
                        };
                        leave!(completed);
                    }};
                }
                // As in lvm.c, each opcode fixes both operand forms and the
                // operation. Keep the MMBIN companion for non-numeric inputs.
                macro_rules! arith {
                    ($kind:ident, $x:expr, $y:expr) => {{
                        match luaO_rawarith($kind, $x, $y) {
                            Ok(Some(v)) => {
                                // word() already checked the companion for this
                                // exact opcode. Raw arithmetic cannot reenter.
                                jump!(1);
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
                        let n = code.extra(&(*p).code).ok_or(LUA_ERRRUN)?;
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
                        debug_assert!(a + b < slots);
                        for r in a..=a + b {
                            (*reg!(r)).set_nil();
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
                        let extra = code.extra(&(*p).code).ok_or(LUA_ERRRUN)?;
                        window.retire();
                        boundary::table(l, i, slots, extra, code.save())?;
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
                    OP_MMBIN | OP_MMBINI | OP_MMBINK => {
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
                        debug_assert!(b >= 2 && a + b <= slots);
                        save!();
                        (*l).top.ptr = window.limit(a + b);
                        window.retire();
                        ltm::luaV_concat(l, b)?;
                        lua_State::check_gc(l);
                        refresh!();
                    }
                    OP_CLOSE => {
                        let a = i.a();
                        check(a < slots)?;
                        let slot = reg!(a);
                        protect!(lfunc::close(l, slot, false));
                    }
                    OP_TBC => {
                        let a = i.a();
                        let slot = reg!(a);
                        protect!(lfunc::mark_close(l, slot));
                    }
                    OP_JMP => {
                        jump!(i.sj());
                        events = (events & validate::CHECKED) | (*ci).state.lua.trap as u8;
                    }
                    OP_EQ | OP_LT | OP_LE | OP_EQK | OP_EQI | OP_LTI | OP_LEI | OP_GTI | OP_GEI
                    | OP_TEST | OP_TESTSET => {
                        let (a, b, c, k) = (i.a(), i.b(), i.c(), i.0 & 0x8000 != 0);
                        let cond = match op {
                            OP_EQ => {
                                let (x, y) = (read!(a), read!(b));
                                protect!(ltm::luaV_equalobj(l, x, y))
                            }
                            OP_LT | OP_LE => {
                                let (x, y) = (read!(a), read!(b));
                                protect!(ltm::luaV_order(l, x, y, op == OP_LE))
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
                        let j = code.fetch(&(*p).code).ok_or(LUA_ERRRUN)?;
                        check(j.op() == OP_JMP)?;
                        if cond == k {
                            jump!(j.sj());
                            events = (events & validate::CHECKED) | (*ci).state.lua.trap as u8;
                        }
                    }
                    OP_CALL => {
                        let (a, b, c) = (i.a(), i.b(), i.c());
                        // B includes the function, C includes one extra slot.
                        // Even open calls need A. All fields are bytes, so
                        // the combined span cannot overflow usize.
                        let span = b.max(1).max(c.saturating_sub(1));
                        debug_assert!(a + span <= slots);
                        let func = reg!(a);
                        if b != 0 {
                            (*l).top.ptr = func.add(b);
                        }
                        save!();
                        window.retire();
                        match ldo::prepare_call(l, func, c as i32 - 1)? {
                            Call::Lua(active) => {
                                (ci, cl, p, code) = begin!(active);
                                trap = (*l).hookmask;
                                continue 'frame;
                            }
                            Call::Host(_) => refresh!(),
                        }
                    }
                    OP_TAILCALL => {
                        window.retire();
                        match boundary::tail(l, i, slots, code.save())? {
                            boundary::Tail::Reused(active) => {
                                (ci, cl, p, code) = begin!(active);
                                trap = (*l).hookmask;
                                continue 'frame;
                            }
                            boundary::Tail::Returned(done) => leave!(done),
                        }
                    }
                    OP_RETURN => {
                        window.retire();
                        leave!(boundary::return_values(l, i, slots, code.save())?);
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
                        events = (events & validate::CHECKED) | (*ci).state.lua.trap as u8;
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
                        events = (events & validate::CHECKED) | (*ci).state.lua.trap as u8;
                    }
                    OP_TFORPREP | OP_TFORCALL | OP_TFORLOOP => {
                        let a = i.a();
                        let mut stage = i;
                        if op == OP_TFORPREP {
                            let control = read!(a + 2);
                            let closing = read!(a + 3);
                            store!(a + 3, control);
                            store!(a + 2, closing);
                            let slot = reg!(a + 2);
                            protect!(lfunc::mark_close(l, slot));
                            jump!(i.bx() as isize);
                            stage = code.companion(&(*p).code).ok_or(LUA_ERRRUN)?;
                            check(stage.op() == OP_TFORCALL && stage.a() == a)?;
                        }
                        if stage.op() == OP_TFORCALL {
                            check(a + 6 <= slots && a + 3 + stage.c() <= slots)?;
                            check(ldo::can_replace(l, reg!(a + 3)))?;
                            store!(a + 5, read!(a + 3));
                            store!(a + 4, read!(a + 1));
                            store!(a + 3, read!(a));
                            (*l).top.ptr = window.limit(a + 6);
                            save!();
                            window.retire();
                            ldo::call_yieldable(l, 2, stage.c() as i32)?;
                            refresh!();
                            stage = code.fetch(&(*p).code).ok_or(LUA_ERRRUN)?;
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
                        let start = window.limit(a + 1);
                        let count = if vb == 0 {
                            check((*l).top.ptr >= start)?;
                            (*l).top.ptr.offset_from_unsigned(start)
                        } else {
                            debug_assert!(a + vb < slots);
                            (*l).top.ptr = (*ci).top.ptr;
                            vb
                        };
                        let high = if k {
                            code.extra(&(*p).code).ok_or(LUA_ERRRUN)?
                        } else {
                            0
                        };
                        let offset = high
                            .checked_mul(1024)
                            .and_then(|v| v.checked_add((i.0 >> 22) as usize))
                            .ok_or(LUA_ERRRUN)?;
                        save!();
                        window.retire();
                        crate::core::ltable::runtime::set_list(l, table, a, offset, count)?;
                        refresh!();
                    }
                    OP_CLOSURE => {
                        window.retire();
                        boundary::closure(l, cl, i, code.save())?;
                        refresh!();
                    }
                    OP_VARARG => {
                        let (a, b, c, k) = (i.a(), i.b(), i.c(), i.0 & 0x8000 != 0);
                        debug_assert!(a <= slots && (c == 0 || a + c - 1 <= slots));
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
                        window.retire();
                        ltm::adjust_varargs(l, ci, p)?;
                        if (*ci).state.lua.trap != 0 {
                            lhooks::call_event(l, ci)?;
                            (*l).oldpc = 1;
                        }
                        refresh!();
                    }
                    // The open range keeps every primary opcode subject
                    // to Rust's exhaustive match check. Untrusted or traced
                    // words are rejected at checked fetch. In an immutable
                    // terminal program word() rejects reserved opcodes and
                    // every branch to an EXTRAARG. Only LOADKX, NEWTABLE and
                    // SETLIST-k may precede one. Each consumes it before
                    // publishing its next PC. Hook replay retries the
                    // primary instruction, not the operand.
                    OP_EXTRAARG.. => {
                        debug_assert!(false, "operand reached primary dispatch");
                        std::hint::unreachable_unchecked()
                    }
                }
            }
        }
    }
}
