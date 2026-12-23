// Check instruction storage and operands before publishing a loaded graph.
// No per-prototype side table. Dynamic top, close lists, register tags and
// stack relocation are checked by the interpreter at the point of use.
use super::*;
use crate::core::lfunc::RuntimeProto;
use ChunkError::InvalidOperand;

/// Only this module can publish a program. A failed load never makes its
/// root executable. Storage is immutable from publication until GC.
#[derive(Default)]
pub(in crate::core) struct Publication(std::cell::Cell<Fetch>);

// Bit zero of the execution mask belongs to hooks. Only a published,
// immutable program ending in an unconditional return can omit the
// sequential end test. Other programs retain checked fetch throughout.
#[repr(u8)]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Fetch {
    Terminated = 0,
    Checked = 2,
    #[default]
    Unpublished = 3,
}

pub(super) const CHECKED: u8 = Fetch::Checked as u8;

/// The frame owns both the fetch policy and the mutable hook request.
/// Reinstalling a frame replaces both. Changing hooks or relocating the
/// stack must never turn a checked program into an unchecked one.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(in crate::core) struct Trap(std::ffi::c_int);

impl Trap {
    // VARARGPREP is executed without a count or line event. Its call
    // event becomes observable only after the register window moves.
    const DEFERRED: i32 = 4;

    #[inline]
    pub(in crate::core) fn set_hook(&mut self, on: bool) {
        self.0 = (self.0 & i32::from(CHECKED)) | i32::from(on);
    }

    #[inline]
    pub(in crate::core) fn defer_call(&mut self) {
        self.0 = (self.0 & i32::from(CHECKED)) | Self::DEFERRED;
    }

    #[inline]
    pub(super) fn after_varargs(&mut self) -> bool {
        // Stack growth can switch a deferred request to an active one.
        let active = self.0 & (Self::DEFERRED | 1) != 0;
        self.set_hook(active);
        active
    }

    #[inline]
    pub(super) fn hook(self) -> i32 {
        self.0 & 1
    }

    #[inline]
    pub(super) fn events(self) -> u8 {
        self.0 as u8
    }
}

impl Publication {
    #[inline]
    pub(in crate::core) fn trap(&self) -> Trap {
        debug_assert!(self.0.get() != Fetch::Unpublished);
        Trap(i32::from(self.events() & CHECKED))
    }

    pub(super) fn events(&self) -> u8 {
        self.0.get() as u8
    }

    fn publish(&self, flags: u8, code: &[Instruction]) {
        let terminal = code
            .last()
            .is_some_and(|i| matches!(i.op(), OP_RETURN | OP_RETURN0 | OP_RETURN1));
        self.0
            .set(if flags & crate::core::lfunc::PF_FIXED == 0 && terminal {
                Fetch::Terminated
            } else {
                Fetch::Checked
            });
    }
}

/// Proof of publication, stored in the unused third word of the Lua arm
/// of FrameState. Never dereference it: the live closure is the GC root.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(in crate::core) struct Program(*const ());

impl Program {
    #[inline]
    pub(in crate::core) fn published(proto: &RuntimeProto) -> Option<Self> {
        (proto.publication.0.get() != Fetch::Unpublished)
            .then_some(Self(std::ptr::from_ref(proto).cast()))
    }

    #[inline]
    pub(super) fn matches(self, live: *const RuntimeProto) -> bool {
        self.0 == live.cast()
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
    p.publication.publish(p.flags, code);
    Ok(())
}

// A published owned program cannot change. For fixed buffers the interpreter
// repeats the same check against the exact word fetched, before using operands.
pub(super) fn word(p: &RuntimeProto, at: usize, i: Instruction) -> bool {
    let code = &*p.code;
    let n = p.slots as usize;
    let klen = p.constants.len();
    let target = |at: usize| {
        // A fixed buffer can change its first opcode after publication.
        // Never allow a jump back into vararg setup, even after such edits.
        (at != 0 || p.flags & 3 == 0)
            && code.get(at).is_some_and(|i| {
                !matches!(i.op(), OP_EXTRAARG | OP_VARARGPREP | OP_MMBIN..=OP_MMBINK)
            })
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
        OP_LOADI | OP_LOADF | OP_LOADFALSE | OP_LOADTRUE | OP_TBC => a < n,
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
        // Hidden varargs must return through OP_RETURN with displacement.
        // This also applies to each exact fetch from external storage.
        OP_RETURN0 => p.flags & 1 == 0,
        OP_RETURN1 => p.flags & 1 == 0 && a < n,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_hook_changes_preserve_the_fetch_policy() {
        let publication = Publication::default();
        let ret = abc(OP_RETURN0, 0, 0, 0);
        let mov = abc(OP_MOVE, 0, 0, 0);
        for (flags, last, policy) in [
            (0, ret, 0),
            (0, mov, CHECKED),
            (crate::core::lfunc::PF_FIXED, ret, CHECKED),
        ] {
            publication.publish(flags, &[last]);
            let mut trap = publication.trap();
            assert_eq!(trap.events(), policy);
            assert!(!trap.after_varargs());
            for moved in [false, true] {
                trap.defer_call();
                assert_eq!(trap.hook(), 0);
                assert_eq!(trap.events() & CHECKED, policy);
                if moved {
                    trap.set_hook(true);
                }
                assert!(trap.after_varargs());
                assert_eq!(trap.events(), policy | 1);
            }
            for on in [true, true, false, false, true, false] {
                trap.set_hook(on);
                assert_eq!(trap.hook(), i32::from(on));
                assert_eq!(trap.events(), policy | u8::from(on));
            }
        }
    }

    fn abc(op: u8, a: u8, b: u8, c: u8) -> Instruction {
        Instruction(op as u32 | (a as u32) << 7 | (b as u32) << 16 | (c as u32) << 24)
    }

    #[test]
    fn publication_checks_all_static_spans_even_after_a_return() {
        let ret = abc(OP_RETURN0, 0, 0, 0);
        for bad in [
            abc(OP_MOVE, 4, 0, 0),
            abc(OP_MOVE, 1, 4, 0),
            abc(OP_RETURN1, 4, 0, 0),
            abc(OP_LOADNIL, 1, 3, 0),
            abc(OP_CALL, 3, 2, 0),
            abc(OP_CALL, 3, 0, 3),
            abc(OP_CALL, 4, 0, 0),
            abc(OP_CONCAT, 3, 2, 0),
            abc(OP_SETLIST, 2, 2, 0),
            abc(OP_VARARG, 3, 0, 3),
            abc(OP_FORPREP, 2, 0, 0),
            abc(OP_TFORLOOP, 1, 0, 0),
        ] {
            let p = Proto {
                slots: 4,
                code: vec![ret, bad, ret],
                ..Default::default()
            };
            assert_eq!(
                p.execute_integer(),
                Err(InvalidOperand(1)),
                "word {:08x}",
                bad.0
            );
        }
    }

    #[test]
    fn only_owned_terminal_programs_admit_sequential_fetch() {
        let publication = Publication::default();
        assert_ne!(publication.events() & CHECKED, 0);
        for op in 0..=127 {
            let words = [abc(op, 0, 0, 0)];
            publication.publish(0, &words);
            assert_eq!(
                publication.events() == 0,
                matches!(op, OP_RETURN | OP_RETURN0 | OP_RETURN1)
            );
            publication.publish(crate::core::lfunc::PF_FIXED, &words);
            assert_eq!(publication.events(), CHECKED);
        }
        publication.publish(0, &[]);
        assert_eq!(publication.events(), CHECKED);
    }

    #[test]
    fn publication_proves_direct_and_companion_control_edges() {
        let ret = abc(OP_RETURN0, 0, 0, 0);
        let before_start = abc(OP_JMP, 0, 0, 0);
        let past_end = Instruction(u32::from(OP_JMP) | (16_777_216 << 7));
        // The first return ensures a rejected edge was found by publication,
        // never by attempting to run a malformed instruction.
        for (bad, at) in [
            (vec![before_start], 1),
            (vec![past_end], 1),
            (vec![abc(OP_LFALSESKIP, 0, 0, 0)], 1),
            (vec![abc(OP_FORPREP, 0, 0, 0)], 1),
            (vec![abc(OP_FORLOOP, 0, 2, 0)], 1),
            (vec![abc(OP_TFORPREP, 0, 0, 0)], 1),
            (vec![abc(OP_EQ, 0, 0, 0), past_end], 2),
            (
                vec![abc(OP_TFORCALL, 0, 0, 1), abc(OP_TFORLOOP, 0, 2, 0)],
                2,
            ),
            (vec![abc(OP_ADD, 0, 0, 0)], 1),
            (vec![abc(OP_ADD, 0, 0, 0), abc(OP_MMBINI, 0, 0, 6)], 1),
        ] {
            let mut code = vec![ret];
            code.extend(bad);
            code.push(ret);
            let proto = Proto {
                slots: 8,
                code,
                ..Default::default()
            };
            assert_eq!(proto.execute_integer(), Err(InvalidOperand(at)));
        }
    }

    #[test]
    fn nonterminal_programs_remain_checked_after_hook_replay() {
        let first = abc(OP_LOADI, 0, 0, 0);
        let mut proto = Proto {
            slots: 2,
            code: vec![first],
            ..Default::default()
        };
        assert_eq!(proto.execute_integer(), Err(ChunkError::MissingReturn));
        assert_eq!(
            proto.trace_integer(|_, _, _| {}),
            Err(ChunkError::MissingReturn)
        );
        // An unreachable suffix is permitted even without a terminal word.
        proto.code.push(abc(OP_RETURN1, 0, 2, 0));
        proto.code.push(first);
        assert_eq!(proto.execute_integer(), Ok(first.sbx()));
        assert_eq!(proto.trace_integer(|_, _, _| {}), Ok(first.sbx()));
    }

    #[test]
    fn hidden_variadic_frames_cannot_skip_displacement_on_return() {
        for op in [OP_RETURN0, OP_RETURN1] {
            let proto = Proto {
                slots: 2,
                flags: 1,
                code: vec![abc(OP_VARARGPREP, 0, 0, 0), abc(op, 0, 1, 0)],
                ..Default::default()
            };
            assert_eq!(proto.execute_integer(), Err(InvalidOperand(1)));
        }
    }

    #[test]
    fn extra_words_are_operands_even_across_hook_replay() {
        let extra = abc(OP_EXTRAARG, 0, 0, 0);
        let load = abc(OP_LOADKX, 0, 0, 0);
        let table = abc(OP_NEWTABLE, 0, 0, 0);
        let item = abc(OP_LOADI, 1, 0, 128);
        let set = Instruction(abc(OP_SETLIST, 0, 1, 0).0 | 0x8000);
        let ret = abc(OP_RETURN1, 0, 2, 0);
        let mut proto = Proto {
            slots: 4,
            code: vec![table, extra, item, set, extra, load, extra, ret],
            constants: vec![crate::core::lfunc::Constant::Integer(41)],
            ..Default::default()
        };
        assert_eq!(proto.execute_integer(), Ok(41));
        let mut seen = Vec::new();
        assert_eq!(proto.trace_integer(|pc, _, _| seen.push(pc)), Ok(41));
        assert_eq!(seen, [0, 2, 3, 5, 7]);

        // Check every source of a direct target. The invalid transfers
        // follow a return, so rejection must happen before execution.
        let jmp = Instruction(u32::from(OP_JMP) | (16_777_216 << 7));
        for owner in [load, table, set] {
            for edge in [jmp, abc(OP_LFALSESKIP, 0, 0, 0), abc(OP_FORPREP, 0, 0, 0)] {
                proto.code = vec![ret, edge, owner, extra, ret];
                assert_eq!(proto.execute_integer(), Err(InvalidOperand(1)));
            }
            for op in [OP_FORLOOP, OP_TFORLOOP] {
                let edge = Instruction(u32::from(op) | (2 << 15));
                proto.code = vec![ret, owner, extra, edge, ret];
                assert_eq!(proto.execute_integer(), Err(InvalidOperand(3)));
            }
        }
    }

    #[test]
    fn reject_every_reserved_opcode_even_in_unreachable_code() {
        let ret = abc(OP_RETURN0, 0, 0, 0);
        for op in OP_EXTRAARG + 1..=127 {
            let proto = Proto {
                slots: 2,
                code: vec![ret, abc(op, 0, 0, 0), ret],
                ..Default::default()
            };
            assert_eq!(proto.execute_integer(), Err(InvalidOperand(1)), "op {op}");
        }
    }

    #[test]
    fn only_a_live_call_successor_can_resume_the_caller() {
        let load = abc(OP_LOADI, 0, 0, 128);
        let ret = abc(OP_RETURN1, 0, 2, 0);
        let child = Proto {
            slots: 2,
            code: vec![load, ret],
            ..Default::default()
        };
        let mut proto = Proto {
            slots: 2,
            code: vec![abc(OP_CLOSURE, 0, 0, 0), abc(OP_CALL, 0, 1, 2)],
            children: vec![child],
            ..Default::default()
        };
        // CALL as the very last word has a one-past saved PC.
        assert_eq!(proto.execute_integer(), Err(ChunkError::MissingReturn));
        proto.code.push(ret);
        assert_eq!(proto.execute_integer(), Ok(load.sbx()));
        // An unreachable trailing load keeps the entire caller checked.
        proto.code.push(load);
        assert_eq!(proto.execute_integer(), Ok(load.sbx()));
    }

    #[test]
    fn child_must_be_valid_before_parent_is_executable() {
        let ret = abc(OP_RETURN0, 0, 0, 0);
        let nested = Proto {
            slots: 2,
            code: vec![abc(OP_MOVE, 2, 0, 0), ret],
            ..Default::default()
        };
        let root = Proto {
            slots: 2,
            code: vec![ret],
            children: vec![nested],
            ..Default::default()
        };
        assert_eq!(root.execute_integer(), Err(InvalidOperand(0)));
    }
}
