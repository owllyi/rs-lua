// Only certify static register bounds. Uncertified chunks continue through
// the original checked interpreter. Never infer a live top or a safe PC
// from this bit (hooks, open calls and coroutine resume can change both).
use super::RuntimeProto;
use crate::defs::lopcodes::*;

impl RuntimeProto {
    pub(in crate::core) fn verify_registers(&mut self) {
        // Do not rely on contents of externally owned instruction storage.
        self.registers_checked = self.flags & super::PF_FIXED == 0
            && self.params <= self.slots
            && bounds(
                &self.code,
                self.slots.into(),
                self.up.len(),
                self.constants.len(),
                self.children.len(),
            );
    }
}

fn bounds(
    code: &[Instruction],
    slots: usize,
    up: usize,
    constants: usize,
    children: usize,
) -> bool {
    let target = |pc: usize| code.get(pc).is_some_and(|i| i.op() != OP_EXTRAARG);
    let mut extra = false;
    for (pc, &i) in code.iter().enumerate() {
        let (op, a, b, c) = (i.op(), i.a(), i.b(), i.c());
        if extra {
            if op != OP_EXTRAARG {
                return false;
            }
            extra = false;
            continue;
        }
        if op >= OP_EXTRAARG
            || (a >= slots
                && !matches!(op, OP_SETTABUP | OP_JMP | OP_RETURN0)
                && !(op == OP_RETURN && b == 1))
        {
            return false;
        }
        let next = pc + 1;
        let k = i.0 & 0x8000 != 0;
        extra = matches!(op, OP_LOADKX | OP_NEWTABLE) || (op == OP_SETLIST && k);
        let ok = match op {
            OP_MOVE | OP_UNM | OP_BNOT | OP_NOT | OP_LEN | OP_TESTSET => b < slots,
            OP_GETUPVAL | OP_SETUPVAL => b < up,
            OP_GETTABUP => b < up && c < constants,
            OP_SETTABUP => a < up && b < constants && if k { c < constants } else { c < slots },
            OP_LOADK => i.bx() < constants,
            OP_LOADKX => code
                .get(next)
                .is_some_and(|w| ((w.0 >> 7) as usize) < constants),
            OP_LOADNIL => a + b < slots,
            OP_CLOSURE => i.bx() < children,
            OP_CALL => a + b <= slots && (c == 0 || a + c - 1 <= slots),
            OP_TAILCALL => a + b <= slots,
            OP_RETURN => b == 0 || a + b - 1 <= slots,
            OP_JMP => next.checked_add_signed(i.sj()).is_some_and(target),
            OP_FORPREP => a + 2 < slots && target(next + i.bx() + 1),
            OP_TFORPREP => a + 3 < slots && target(next + i.bx()),
            OP_FORLOOP | OP_TFORLOOP => {
                a + 2 + usize::from(op == OP_TFORLOOP) < slots
                    && next.checked_sub(i.bx()).is_some_and(target)
            }
            OP_TFORCALL => a + 5 < slots && c != 0 && a + 3 + c <= slots,
            OP_LFALSESKIP => target(next + 1),
            OP_VARARGPREP => pc == 0,
            OP_VARARG => c == 0 || a + c - 1 <= slots,
            OP_ADDI..=OP_SHR => {
                b < slots
                    && code
                        .get(next)
                        .is_some_and(|m| matches!(m.op(), OP_MMBIN | OP_MMBINI | OP_MMBINK))
                    && target(next + 1)
            }
            _ => true,
        };
        if !ok
            || ((OP_EQ..=OP_TESTSET).contains(&op)
                && !code.get(next).is_some_and(|w| w.op() == OP_JMP))
        {
            return false;
        }
    }
    !extra
        && code.last().is_some_and(|i| {
            matches!(
                i.op(),
                OP_RETURN | OP_RETURN0 | OP_RETURN1 | OP_TAILCALL | OP_JMP
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn check_static_bounds_before_eliding_register_checks() {
        let end = Instruction(OP_RETURN1 as u32);
        let valid = |x: &[Instruction]| bounds(x, 2, 1, 1, 0);
        assert!(valid(&[Instruction(1 << 16), end]));
        for w in [
            2 << 16,
            2 << 7,
            OP_GETUPVAL as u32 | (1 << 16),
            OP_CALL as u32 | (3 << 16),
            OP_LOADKX as u32,
            OP_EXTRAARG as u32,
            127,
        ] {
            assert!(!valid(&[Instruction(w), end]));
        }
        assert!(!valid(&[Instruction(OP_MOVE as u32)]));
        let load = Instruction(OP_LOADKX as u32);
        let extra = Instruction(OP_EXTRAARG as u32);
        assert!(valid(&[load, extra, end]));
        assert!(!valid(&[
            Instruction(OP_LFALSESKIP as u32),
            load,
            extra,
            end
        ]));
    }
}
