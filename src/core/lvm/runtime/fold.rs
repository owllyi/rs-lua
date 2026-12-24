// Integer reduction from main's numeric loop. The loop body must have no
// observable effect except adding the index to one live integer.
use super::{code::Code, window::Window};
use crate::core::lfunc::{LClosure, UpVal};
use crate::defs::{lobject::TValue, lopcodes::*};
use std::sync::atomic::Ordering::Relaxed;

const MODES: u8 = 7;

fn add(i: Instruction, dest: usize, x: usize, y: usize) -> bool {
    i.op() == OP_ADD
        && i.a() == dest
        && matches!((i.b(),i.c()), (b,c) if (b,c)==(x,y) || (b,c)==(y,x))
}

fn mov(i: Instruction, dest: usize, src: usize) -> bool {
    i.op() == OP_MOVE && i.a() == dest && i.b() == src
}

/// The window is live and the verified FORLOOP owns a..=a+2. No hook,
/// reentry, allocation or stack movement while inspecting rooted closures.
/// Only integers are written, so no collectable edge is created.
#[inline(never)]
pub(super) unsafe fn batch(
    w: &Window,
    words: &[Instruction],
    pc: &Code<'_>,
    i: Instruction,
    mut n: u64,
    mut x: i64,
    step: i64,
) -> Option<(u64, i64)> {
    let a = i.a();
    let end = pc.position(words)?.checked_sub(1)?;
    let start = (end + 1).checked_sub(i.bx())?;
    let prep = *words.get(start.checked_sub(1)?)?;
    if prep.op() != OP_FORPREP || prep.a() != a || prep.bx() != end.checked_sub(start)? {
        return None;
    }
    let body = words.get(start..end)?;
    let t = a + 3;
    // SAFETY: only read registers below a or previously validated controls.
    // Callee code is borrowed only while its closure is rooted in the frame.
    unsafe {
        let dest = match body {
            [op, mm]
                if MODES & 1 != 0
                    && mm.op() == OP_MMBIN
                    && op.a() < a
                    && add(*op, op.a(), op.a(), a + 2) =>
            {
                op.a()
            }
            [f, args @ .., call, out]
                if f.op() == OP_MOVE
                    && f.a() == t
                    && f.b() < a
                    && call.op() == OP_CALL
                    && call.a() == t
                    && call.c() == 2
                    && out.a() < a
                    && out.a() != f.b()
                    && mov(*out, out.a(), t) =>
            {
                let cl = (*w.register(f.b())).get().lua_closure()?;
                let p = &*(*cl).prototype;
                if p.flags != 0 || p.publication.events() != 0 {
                    return None;
                }
                match (args, &p.code[..]) {
                    ([arg, idx], [op, mm, ret, last])
                        if MODES & 2 != 0
                            && call.b() == 3
                            && p.params == 2
                            && mov(*arg, t + 1, out.a())
                            && mov(*idx, t + 2, a + 2)
                            && add(*op, 2, 0, 1)
                            && mm.op() == OP_MMBIN
                            && ret.op() == OP_RETURN1
                            && ret.a() == 2
                            && last.op() == OP_RETURN0 =>
                    {
                        out.a()
                    }
                    ([idx], [get, op, mm, set, again, ret, last])
                        if MODES & 4 != 0
                            && call.b() == 2
                            && p.params == 1
                            && mov(*idx, t + 1, a + 2)
                            && get.op() == OP_GETUPVAL
                            && get.a() == 1
                            && add(*op, 1, 1, 0)
                            && mm.op() == OP_MMBIN
                            && set.op() == OP_SETUPVAL
                            && set.a() == 1
                            && set.b() == get.b()
                            && again.0 == get.0
                            && ret.op() == OP_RETURN1
                            && ret.a() == 1
                            && last.op() == OP_RETURN0 =>
                    {
                        let cell = LClosure::capture(cl, get.b())?;
                        // Exclude aliases of the function, result, controls or scratch.
                        (0..a).find(|&r| {
                            r != f.b() && r != out.a() && UpVal::points_at(cell, w.register(r))
                        })?
                    }
                    _ => return None,
                }
            }
            _ => return None,
        };
        let slot = w.register(dest);
        let mut sum = (*slot).get().as_integer()?;
        while n > 1 && !crate::CLI_INTERRUPT.load(Relaxed) {
            let count = (n - 1).min(1024);
            for _ in 0..count {
                x = x.wrapping_add(step);
                sum = sum.wrapping_add(x);
            }
            n -= count;
        }
        (*slot).set(TValue::integer(sum));
        Some((n, x))
    }
}
