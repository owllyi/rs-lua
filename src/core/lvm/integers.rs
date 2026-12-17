//! Bounded integer traces for calls with no observable intermediate frames.
//! The original instruction stream remains authoritative on any guard miss.
use super::*;
use crate::core::{
    lfunc::{LClosure, RuntimeProto},
    lstate::lua_State,
    ltm::TM_ADD,
};

#[derive(Clone, Copy)]
enum Expr {
    Constant(i64),
    Copy(usize),
    AddI(usize, i64),
    Add(usize, usize),
    Sub(usize, usize),
    Mul(usize, usize),
}

impl Expr {
    // A single pure operation on known integer inputs. In particular,
    // division is not integer-only and may raise even for integer operands.
    fn decode(p: &RuntimeProto, pc: &mut usize, dst: usize, inputs: usize) -> Option<Self> {
        let i = *p.code.get(*pc)?;
        if i.a() != dst || dst >= usize::from(p.slots) {
            return None;
        }
        *pc += 1;
        let (b, c) = (i.b(), i.c());
        Some(match i.op() {
            OP_LOADI => Self::Constant(i.sbx()),
            OP_LOADK => Self::Constant(p.constants.get(i.bx())?.as_integer()?),
            OP_MOVE if b < inputs => Self::Copy(b),
            OP_ADDI if b < inputs => {
                let m = *p.code.get(*pc)?;
                if m.op() != OP_MMBINI
                    || m.a() != b
                    || !(m.c() == TM_ADD && m.b() == c || m.c() == TM_ADD + 1 && m.b() + c == 254)
                {
                    return None;
                }
                *pc += 1;
                Self::AddI(b, c as i64 - 127)
            }
            OP_ADD | OP_SUB | OP_MUL if b < inputs && c < inputs => {
                let m = *p.code.get(*pc)?;
                if m.op() != OP_MMBIN
                    || m.a() != b
                    || m.b() != c
                    || m.c() != TM_ADD + usize::from(i.op() - OP_ADD)
                {
                    return None;
                }
                *pc += 1;
                match i.op() {
                    OP_ADD => Self::Add(b, c),
                    OP_SUB => Self::Sub(b, c),
                    _ => Self::Mul(b, c),
                }
            }
            _ => return None,
        })
    }

    #[inline(always)]
    fn eval(self, v: &[i64]) -> i64 {
        match self {
            Self::Constant(k) => k,
            Self::Copy(x) => v[x],
            Self::AddI(x, k) => v[x].wrapping_add(k),
            Self::Add(x, y) => v[x].wrapping_add(v[y]),
            Self::Sub(x, y) => v[x].wrapping_sub(v[y]),
            Self::Mul(x, y) => v[x].wrapping_mul(v[y]),
        }
    }
}

struct Test {
    op: u8,
    left: usize,
    right: usize,
    take: bool,
    target: usize,
}

impl Test {
    fn decode(code: &[Instruction], at: usize, inputs: usize) -> Option<Self> {
        let i = *code.get(at)?;
        let jump = *code.get(at + 1)?;
        if i.a() >= inputs || jump.op() != OP_JMP {
            return None;
        }
        match i.op() {
            OP_EQ | OP_LT | OP_LE if i.b() < inputs => (),
            OP_EQI..=OP_GEI => (),
            _ => return None,
        }
        let target = (at + 2).checked_add_signed(jump.sj())?;
        if target <= at + 2 || target >= code.len() {
            return None;
        }
        Some(Self {
            op: i.op(),
            left: i.a(),
            right: i.b(),
            take: i.0 & (1 << 15) != 0,
            target,
        })
    }

    #[inline(always)]
    fn jumps(&self, v: &[i64]) -> bool {
        let x = v[self.left];
        let k = self.right as i64 - 127;
        let ok = match self.op {
            OP_EQ => x == v[self.right],
            OP_LT => x < v[self.right],
            OP_LE => x <= v[self.right],
            OP_EQI => x == k,
            OP_LTI => x < k,
            OP_LEI => x <= k,
            OP_GTI => x > k,
            _ => x >= k,
        };
        ok == self.take
    }
}

// The caller has already taken a real tail call and closed any open cells
// in its old frame. In the same closure, a pure arm that just replaces the
// parameters can iterate without moving the function or clearing slots.
// Exit at pc 0 with the last argument tuple. The other arm (including any
// errors, hooks, calls or closes) is executed by the ordinary interpreter.
#[inline(never)]
pub(super) unsafe fn tail(
    s: &mut lua_State,
    base: usize,
    p: &RuntimeProto,
    closure: *mut LClosure,
    at: usize,
) -> Option<()> {
    let n = usize::from(p.params);
    if p.flags != 0
        || !(1..=4).contains(&n)
        || s.tbclist() >= base
        || !s.has_space(usize::from(p.slots))
    {
        return None;
    }
    let call = *p.code.get(at)?;
    let dst = call.a();
    if call.op() != OP_TAILCALL || call.b() != n + 1 || dst < n || dst + n >= usize::from(p.slots) {
        return None;
    }
    let test = Test::decode(&p.code, 0, n)?;
    let taken = test.target <= at;
    let mut pc = if taken { test.target } else { 2 };
    let get = *p.code.get(pc)?;
    if get.op() != OP_GETUPVAL
        || get.a() != dst
        || !std::ptr::eq(
            s.read_upval(unsafe { LClosure::captures(closure) }.get(get.b())?)?
                .lua_closure()?,
            closure,
        )
    {
        return None;
    }
    pc += 1;
    let mut args = [0; 4];
    let mut ops = [Expr::Constant(0); 4];
    for j in 0..n {
        args[j] = s.slot(base + j).as_integer()?;
        ops[j] = Expr::decode(p, &mut pc, dst + 1 + j, n)?;
    }
    if pc != at {
        return None;
    }
    while test.jumps(&args) == taken
        && !crate::CLI_INTERRUPT.load(std::sync::atomic::Ordering::Relaxed)
    {
        let old = args;
        for j in 0..n {
            args[j] = ops[j].eval(&old);
        }
    }
    for (j, x) in args[..n].iter().enumerate() {
        s.put(base + j, TValue::integer(*x));
    }
    Some(())
}

// Pure two-argument iterators can update their control variable, test it
// against a bound and return one or two integer expressions. No prototype
// or closure pointer is cached across a call, a collection or a hook.
struct IteratorBody {
    step: Expr,
    test: Test,
    done_on_jump: bool,
    output: [Expr; 2],
}
impl IteratorBody {
    fn decode(p: &RuntimeProto, count: usize) -> Option<Self> {
        if p.params != 2 || p.flags != 0 || p.slots < 2 || !(1..=2).contains(&count) {
            return None;
        }
        let mut pc = 0;
        let step = Expr::decode(p, &mut pc, 1, 2)?;
        let test = Test::decode(&p.code, pc, 2)?;
        pc += 2;
        let done_on_jump = p.code[test.target].op() == OP_RETURN0;
        if !done_on_jump {
            if p.code.get(pc)?.op() != OP_RETURN0 {
                return None;
            }
            pc = test.target;
        }
        let mut output = [Expr::Copy(1); 2];
        let first = *p.code.get(pc)?;
        if count == 1 && first.op() == OP_RETURN1 && first.a() < 2 {
            output[0] = Expr::Copy(first.a());
        } else {
            let dst = first.a();
            if dst < 2 {
                return None;
            }
            for (j, expr) in output[..count].iter_mut().enumerate() {
                *expr = Expr::decode(p, &mut pc, dst + j, 2)?;
            }
            let ret = *p.code.get(pc)?;
            if ret.a() != dst
                || !(ret.op() == OP_RETURN1 && count == 1
                    || ret.op() == OP_RETURN && ret.b() == count + 1 && ret.0 & (1 << 15) == 0)
            {
                return None;
            }
        }
        Some(Self {
            step,
            test,
            done_on_jump,
            output,
        })
    }
}

// Execute only a validated loop made of integer operations on locals.
// TFORPREP has already installed the closing value; the final TFORLOOP and
// CLOSE remain in the interpreter. Fall back before touching any register.
#[inline(never)]
pub(super) fn iterator(
    s: &mut lua_State,
    base: usize,
    caller: &RuntimeProto,
    at: usize,
    callee: &RuntimeProto,
) -> Option<()> {
    let call = *caller.code.get(at)?;
    let back = *caller.code.get(at + 1)?;
    let a = call.a();
    let count = call.c();
    if back.op() != OP_TFORLOOP
        || back.a() != a
        || back.bx() < 2
        || s.tbclist() >= base + a + 3
        || !s.has_space(usize::from(callee.slots))
    {
        return None;
    }
    let generator = IteratorBody::decode(callee, count)?;
    let mut pc = (at + 2).checked_sub(back.bx())?;
    let state = s.slot(base + a + 1).as_integer()?;
    let mut control = s.slot(base + a + 3).as_integer()?;
    let mut values = [0i64; 256];
    let mut valid = [false; 256];
    let mut dirty = [false; 256];
    for i in 0..a {
        if let Some(n) = s.slot(base + i).as_integer() {
            valid[i] = true;
            values[i] = n;
        }
    }
    valid[a + 3..a + 3 + count].fill(true);
    let mut body = [(0, Expr::Constant(0)); 8];
    let mut len = 0;
    while pc < at {
        let dst = caller.code[pc].a();
        if dst >= a {
            return None;
        }
        let expr = Expr::decode(caller, &mut pc, dst, a + 3 + count)?;
        let ok = match expr {
            Expr::Constant(_) => true,
            Expr::Copy(x) | Expr::AddI(x, _) => valid[x],
            Expr::Add(x, y) | Expr::Sub(x, y) | Expr::Mul(x, y) => valid[x] && valid[y],
        };
        if !ok {
            return None;
        }
        *body.get_mut(len)? = (dst, expr);
        len += 1;
        valid[dst] = true;
        dirty[dst] = true;
    }
    if pc != at {
        return None;
    }
    let mut ran = false;
    let interrupted = loop {
        if crate::CLI_INTERRUPT.load(std::sync::atomic::Ordering::Relaxed) {
            break true;
        }
        let args = [state, generator.step.eval(&[state, control])];
        if generator.test.jumps(&args) == generator.done_on_jump {
            break false;
        }
        control = generator.output[0].eval(&args);
        values[a + 3] = control;
        if count == 2 {
            values[a + 4] = generator.output[1].eval(&args);
        }
        for &(dst, expr) in &body[..len] {
            values[dst] = expr.eval(&values);
        }
        ran = true;
    };
    if ran {
        for i in 0..a {
            if dirty[i] {
                s.put(base + i, TValue::integer(values[i]));
            }
        }
        if interrupted {
            for j in 0..count {
                s.put(base + a + 3 + j, TValue::integer(values[a + 3 + j]));
            }
        }
    }
    if !interrupted {
        s.top = base + a + 3;
        s.set_top(base + usize::from(caller.slots));
    }
    Some(())
}
