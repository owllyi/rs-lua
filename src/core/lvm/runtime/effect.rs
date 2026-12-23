// Operations with a protected call, stack relocation or allocation.
// Dispatch supplies an already decoded instruction. This module cannot
// advance the main loop or enter a different Lua frame on success.
use super::{boundary, code::Code, execute::check, window::Window};
use crate::core::{
    ldo::{self, VmResult},
    lfunc::{self, LClosure, UpVal},
    lhooks,
    lstate::lua_State,
    ltm,
};
use crate::defs::{lobject::TValue, lopcodes::*};
use crate::ffi::lua::{LUA_ERRRUN, LUA_TNIL};

/// The active Lua frame owns cl. The caller validated the exact word
/// and its static register spans, and supplies the cursor just past it.
/// A successful transition returns an updated cursor and a fresh window.
/// There is no stack pointer in the error or suspension result.
#[inline(never)]
pub(super) unsafe fn apply<'a>(
    l: *mut lua_State,
    cl: *mut LClosure,
    i: Instruction,
    mut code: Code<'a>,
    mut window: Window,
) -> VmResult<(Code<'a>, Window)> {
    // SAFETY: read and write only fields validated for this opcode.
    // After each reentry restore verifies the frame and closure before
    // any access. Recheck companions fetched after callbacks separately.
    unsafe {
        let ci = (*l).ci;
        let p = (*cl).prototype;
        let slots = usize::from((*p).slots);
        let op = i.op();
        macro_rules! read {
            ($index:expr) => {
                (*window.register($index)).get()
            };
        }
        macro_rules! store {
            ($index:expr, $value:expr) => {{
                let value = $value;
                (*window.register($index)).set(value);
            }};
        }
        macro_rules! protect {
            ($call:expr) => {{
                (*ci).state.lua.savedpc = code.save();
                (*l).top.ptr = (*ci).top.ptr;
                window.retire();
                let result = $call?;
                window = Window::restore(l, ci, cl, slots)?;
                result
            }};
        }
        match op {
            OP_SETTABUP | OP_SETTABLE | OP_SETI | OP_SETFIELD => {
                let (a, b, c, k) = (i.a(), i.b(), i.c(), i.0 & 0x8000 != 0);
                let object = if op == OP_SETTABUP {
                    UpVal::read(LClosure::capture(cl, a).ok_or(LUA_ERRRUN)?)
                } else {
                    read!(a)
                };
                let key = match op {
                    OP_SETTABLE => read!(b),
                    OP_SETI => TValue::integer(b as i64),
                    _ => *(&(*p).constants).get(b).ok_or(LUA_ERRRUN)?,
                };
                let value = if k {
                    *(&(*p).constants).get(c).ok_or(LUA_ERRRUN)?
                } else {
                    read!(c)
                };
                protect!(ltm::luaV_set(l, object, key, value));
            }
            OP_NEWTABLE => {
                let extra = code.extra(&(*p).code).ok_or(LUA_ERRRUN)?;
                window.retire();
                boundary::table(l, i, slots, extra, code.save())?;
                window = Window::restore(l, ci, cl, slots)?;
            }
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
                    _ => *(&(*p).constants).get(b).ok_or(LUA_ERRRUN)?,
                };
                if op != OP_MMBIN && k {
                    std::mem::swap(&mut x, &mut y)
                }
                let result = protect!(ltm::luaT_trybinTM(l, x, y, c));
                store!(prev.a(), result);
            }
            OP_LEN => {
                let (a, b) = (i.a(), i.b());
                let obj = read!(b);
                let v = protect!(ltm::luaV_objlen(l, obj));
                store!(a, v);
            }
            OP_CONCAT => {
                let (a, b) = (i.a(), i.b());
                debug_assert!(b >= 2 && a + b <= slots);
                (*ci).state.lua.savedpc = code.save();
                (*l).top.ptr = window.limit(a + b);
                window.retire();
                ltm::luaV_concat(l, b)?;
                lua_State::check_gc(l);
                window = Window::restore(l, ci, cl, slots)?;
            }
            OP_CLOSE => {
                let a = i.a();
                check(a < slots)?;
                let slot = window.register(a);
                protect!(lfunc::close(l, slot, false));
            }
            OP_TBC => {
                let a = i.a();
                let slot = window.register(a);
                protect!(lfunc::mark_close(l, slot));
            }
            OP_TFORPREP | OP_TFORCALL => {
                let a = i.a();
                let mut stage = i;
                if op == OP_TFORPREP {
                    let control = read!(a + 2);
                    let closing = read!(a + 3);
                    store!(a + 3, control);
                    store!(a + 2, closing);
                    let slot = window.register(a + 2);
                    protect!(lfunc::mark_close(l, slot));
                    code.jump(&(*p).code, i.bx() as isize).ok_or(LUA_ERRRUN)?;
                    stage = code.companion(&(*p).code).ok_or(LUA_ERRRUN)?;
                    check(stage.op() == OP_TFORCALL && stage.a() == a)?;
                }
                {
                    check(a + 6 <= slots && a + 3 + stage.c() <= slots)?;
                    check(ldo::can_replace(l, window.register(a + 3)))?;
                    store!(a + 5, read!(a + 3));
                    store!(a + 4, read!(a + 1));
                    store!(a + 3, read!(a));
                    (*l).top.ptr = window.limit(a + 6);
                    (*ci).state.lua.savedpc = code.save();
                    window.retire();
                    ldo::call_yieldable(l, 2, stage.c() as i32)?;
                    window = Window::restore(l, ci, cl, slots)?;
                    stage = code.fetch(&(*p).code).ok_or(LUA_ERRRUN)?;
                    check(stage.op() == OP_TFORLOOP && stage.a() == a)?;
                }
                if read!(a + 3).tt != LUA_TNIL {
                    let at = code
                        .jump(&(*p).code, -(stage.bx() as isize))
                        .ok_or(LUA_ERRRUN)?;
                    check(code.has_next(&(*p).code) && (at != 0 || (*p).flags & 3 == 0))?;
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
                (*ci).state.lua.savedpc = code.save();
                window.retire();
                crate::core::ltable::runtime::set_list(l, table, a, offset, count)?;
                window = Window::restore(l, ci, cl, slots)?;
            }
            OP_CLOSURE => {
                window.retire();
                boundary::closure(l, cl, i, code.save())?;
                window = Window::restore(l, ci, cl, slots)?;
            }
            OP_VARARG => {
                let (a, b, c, k) = (i.a(), i.b(), i.c(), i.0 & 0x8000 != 0);
                debug_assert!(a <= slots && (c == 0 || a + c - 1 <= slots));
                protect!(ltm::get_varargs(l, ci, a, c as i32 - 1, k.then_some(b)));
            }
            OP_VARARGPREP => {
                check(code.position(&(*p).code) == Some(1))?;
                (*ci).state.lua.savedpc = code.save();
                window.retire();
                ltm::adjust_varargs(l, ci, p)?;
                if (*ci).state.lua.trap != 0 {
                    lhooks::call_event(l, ci)?;
                    (*l).oldpc = 1;
                }
                window = Window::restore(l, ci, cl, slots)?;
            }
            _ => {
                (*ci).state.lua.savedpc = code.save();
                return Err(LUA_ERRRUN);
            }
        }
        Ok((code, window))
    }
}
