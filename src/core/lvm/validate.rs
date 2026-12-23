// Check instruction storage and operands before publishing a loaded graph.
// No per-prototype side table. Dynamic top, close lists, register tags and
// stack relocation are checked by the interpreter at the point of use.
use super::*;
use crate::core::lfunc::RuntimeProto;
use ChunkError::InvalidOperand;

/// Only this module can publish a program. A failed load never makes its
/// root executable. Storage is immutable from publication until GC.
#[derive(Default)]
pub(in crate::core) struct Publication(std::cell::Cell<Option<Storage>>);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Storage {
    Owned,
    External,
}

impl Publication {
    #[inline]
    pub(super) fn storage(&self) -> Option<Storage> {
        self.0.get()
    }
}

pub(in crate::core) fn executable(f: TValue) -> Result<(), ChunkError> {
    let cl = f.lua_closure().ok_or(InvalidOperand(0))?;
    // The fully materialized closure is live. No allocation or callback
    // occurs during this walk. All child pointers came from the loader.
    unsafe { validate(&*(*cl).prototype, None, 0) }
}

fn validate(
    p: &RuntimeProto,
    parent: Option<&RuntimeProto>,
    depth: usize,
) -> Result<(), ChunkError> {
    if depth > 200 {
        return Err(ChunkError::Unsupported("prototype depth"));
    }
    let code = &*p.code;
    let n = p.slots as usize;
    let variadic = p.flags & 3;
    if n < 2
        || p.params > p.slots
        || variadic == 3
        || code.is_empty()
        || (variadic != 0) != (code[0].op() == OP_VARARGPREP)
        || (variadic != 0 && p.params == p.slots)
    {
        return Err(InvalidOperand(0));
    }
    if let Some(parent) = parent {
        for up in p.up.iter() {
            let [local, index, _] = up.info;
            if !match local {
                0 => (index as usize) < parent.up.len(),
                1 => index < parent.slots,
                _ => false,
            } {
                return Err(InvalidOperand(0));
            }
        }
    }
    if (!p.lines.is_empty() && p.lines.len() != code.len())
        || p.locals
            .iter()
            .any(|v| v.start > v.end || v.end as usize > code.len())
    {
        return Err(InvalidOperand(0));
    }
    let mut abs = p.abs.iter();
    for (at, &line) in p.lines.iter().enumerate() {
        if line == 128 {
            let record = abs.next().ok_or(InvalidOperand(at))?;
            if u32::from_le_bytes(record[..4].try_into().unwrap()) as usize != at {
                return Err(InvalidOperand(at));
            }
        }
    }
    if abs.next().is_some() {
        return Err(InvalidOperand(0));
    }
    for (at, &i) in code.iter().enumerate() {
        if !word(p, at, i) {
            return Err(InvalidOperand(at));
        }
    }
    for child in p.children.iter() {
        let ptr = child.proto().ok_or(InvalidOperand(0))?;
        unsafe {
            validate(&*ptr, Some(p), depth + 1)?;
        }
    }
    p.publication
        .0
        .set(Some(if p.flags & crate::core::lfunc::PF_FIXED == 0 {
            Storage::Owned
        } else {
            Storage::External
        }));
    Ok(())
}

// A published owned program cannot change. For fixed buffers the interpreter
// repeats the same check against the exact word fetched, before using operands.
pub(super) fn word(p: &RuntimeProto, at: usize, i: Instruction) -> bool {
    let code = &*p.code;
    let n = p.slots as usize;
    let klen = p.constants.len();
    let target = |at: usize| {
        code.get(at)
            .is_some_and(|i| !matches!(i.op(), OP_EXTRAARG | OP_VARARGPREP | OP_MMBIN..=OP_MMBINK))
    };
    let (op, a, b, c, k) = (i.op(), i.a(), i.b(), i.c(), i.0 & 0x8000 != 0);
    let next = code.get(at + 1).copied();
    let prev = at.checked_sub(1).map(|j| code[j]);
    let rk = if k { c < klen } else { c < n };
    let extra = next
        .filter(|x| x.op() == OP_EXTRAARG)
        .map(|x| (x.0 >> 7) as usize);
    match op {
        OP_MOVE | OP_UNM..=OP_LEN => a < n && b < n,
        OP_LOADI | OP_LOADF | OP_LOADFALSE | OP_LOADTRUE | OP_TBC | OP_RETURN1 => a < n,
        OP_LFALSESKIP => a < n && target(at + 2),
        OP_LOADK => a < n && i.bx() < klen,
        OP_LOADKX => a < n && extra.is_some_and(|x| x < klen),
        OP_LOADNIL => a + b < n,
        OP_GETUPVAL | OP_SETUPVAL => a < n && b < p.up.len(),
        OP_GETTABUP => a < n && b < p.up.len() && c < klen,
        OP_GETTABLE | OP_GETVARG => a < n && b < n && c < n,
        OP_GETI => a < n && b < n,
        OP_GETFIELD => a < n && b < n && c < klen,
        OP_SETTABUP => a < p.up.len() && b < klen && rk,
        OP_SETTABLE => a < n && b < n && rk,
        OP_SETI => a < n && rk,
        OP_SETFIELD => a < n && b < klen && rk,
        OP_NEWTABLE => a < n && (b & 63) <= 32 && extra.is_some_and(|x| k == (x != 0)),
        OP_SELF => a + 1 < n && b < n && c < klen,
        OP_ADDI..=OP_SHR => {
            let pair = match op {
                OP_ADDI | OP_SHRI | OP_SHLI => OP_MMBINI,
                OP_ADDK..=OP_BXORK => OP_MMBINK,
                _ => OP_MMBIN,
            };
            a < n
                && b < n
                && next.is_some_and(|x| x.op() == pair)
                && match pair {
                    OP_MMBIN => c < n,
                    OP_MMBINK => c < klen,
                    _ => true,
                }
        }
        OP_MMBIN..=OP_MMBINK => {
            a < n
                && (6..18).contains(&c)
                && prev.is_some_and(|x| matches!(x.op(), OP_ADDI..=OP_SHR))
                && match op {
                    OP_MMBIN => b < n,
                    OP_MMBINK => b < klen,
                    _ => true,
                }
        }
        OP_CONCAT => b >= 2 && a + b <= n,
        OP_CLOSE => a <= n,
        OP_JMP => (at + 1).checked_add_signed(i.sj()).is_some_and(target),
        OP_EQ..=OP_TESTSET => {
            a < n
                && next.is_some_and(|x| x.op() == OP_JMP)
                && match op {
                    OP_EQ..=OP_LE | OP_TESTSET => b < n,
                    OP_EQK => b < klen,
                    _ => true,
                }
        }
        OP_CALL | OP_TAILCALL => {
            a < n && (b == 0 || a + b <= n) && (op == OP_TAILCALL || c == 0 || a + c - 1 <= n)
        }
        OP_RETURN => a <= n && (b == 0 || a + b - 1 <= n),
        OP_RETURN0 => true,
        OP_FORLOOP => a + 2 < n && (at + 1).checked_sub(i.bx()).is_some_and(target),
        OP_FORPREP => a + 2 < n && target(at + 2 + i.bx()),
        OP_TFORPREP => {
            a + 3 < n
                && code
                    .get(at + 1 + i.bx())
                    .is_some_and(|x| x.op() == OP_TFORCALL && x.a() == a)
        }
        OP_TFORCALL => {
            a + 6 <= n
                && a + 3 + c <= n
                && next.is_some_and(|x| x.op() == OP_TFORLOOP && x.a() == a)
        }
        OP_TFORLOOP => a + 3 < n && (at + 1).checked_sub(i.bx()).is_some_and(target),
        OP_SETLIST => a + (b & 63) < n && (!k || extra.is_some()),
        OP_CLOSURE => a < n && i.bx() < p.children.len(),
        OP_VARARG => a <= n && (c == 0 || a + c - 1 <= n) && (!k || b < n),
        OP_ERRNNIL => a < n && i.bx() <= klen,
        OP_VARARGPREP => at == 0,
        OP_EXTRAARG => prev.is_some_and(|x| {
            matches!(x.op(), OP_NEWTABLE | OP_LOADKX) || x.op() == OP_SETLIST && x.0 & 0x8000 != 0
        }),
        _ => false,
    }
}
