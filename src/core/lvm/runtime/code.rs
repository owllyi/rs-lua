// Single PC. Only the immutable instruction allocation is borrowed.
// None of the accessors borrows a frame, a prototype header or a stack.
use crate::defs::lopcodes::{Instruction, OP_EXTRAARG};
pub(super) struct Code<'a> {
    words: &'a [Instruction],
    pc: *const Instruction,
}

impl<'a> Code<'a> {
    #[cfg(test)]
    pub fn resume(words: &'a [Instruction], pc: *const Instruction) -> Option<Self> {
        if !pc.is_aligned() {
            return None;
        }
        // SAFETY: the input alignment has just been checked.
        unsafe { Self::resume_aligned(words, pc) }
    }

    /// Caller guarantees alignment only. Still validate the current prototype
    /// and derive provenance from its instruction allocation.
    pub unsafe fn resume_aligned(words: &'a [Instruction], pc: *const Instruction) -> Option<Self> {
        let range = words.as_ptr_range();
        debug_assert!(pc.is_aligned());
        if pc < range.start || pc > range.end {
            return None;
        }
        Some(Self {
            words,
            pc: range.start.with_addr(pc.addr()),
        })
    }
    #[inline]
    pub fn next_address(&self) -> *const Instruction {
        self.pc
    }
    #[inline]
    pub fn at(&self) -> usize {
        (self.pc.addr() - self.words.as_ptr().addr()) / size_of::<Instruction>()
    }
    #[inline]
    pub fn fetch(&mut self) -> Option<Instruction> {
        if self.pc == self.words.as_ptr_range().end {
            return None;
        }
        // SAFETY: resume and jump always produce an aligned in-range
        // pointer or the exclusive end. Only fetch increments it.
        unsafe {
            let i = self.pc.read();
            self.pc = self.pc.add(1);
            Some(i)
        }
    }
    pub fn jump(&mut self, delta: isize) -> Option<()> {
        // Apply the relative displacement directly to the current PC.
        // Reject address wrap before accepting the inclusive end sentinel.
        let bytes = delta.checked_mul(size_of::<Instruction>() as isize)?;
        let addr = self.pc.addr().checked_add_signed(bytes)?;
        let range = self.words.as_ptr_range();
        if addr < range.start.addr() || addr > range.end.addr() {
            return None;
        }
        self.pc = self.pc.with_addr(addr);
        Some(())
    }
    pub fn previous(&self, distance: usize) -> Option<Instruction> {
        self.words.get(self.at().checked_sub(distance)?).copied()
    }
    pub fn extra(&mut self) -> Option<usize> {
        let i = self.fetch()?;
        (i.op() == OP_EXTRAARG).then_some((i.0 >> 7) as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previous_matches_slice_lookup_and_does_not_move_pc() {
        let storage: [Instruction; 9] = std::array::from_fn(|i| Instruction(i as u32));
        for start in 0..=storage.len() {
            for end in start..=storage.len() {
                let words = &storage[start..end];
                for pos in 0..=words.len() {
                    let pc = words[pos..].as_ptr();
                    let mut code = Code::resume(words, pc).unwrap();
                    for distance in (0..=10).chain([usize::MAX]) {
                        let expected = pos.checked_sub(distance).and_then(|i| words.get(i));
                        assert_eq!(code.previous(distance).map(|i| i.0), expected.map(|i| i.0));
                        assert_eq!(code.next_address(), pc);
                    }
                    assert_eq!(code.fetch().map(|i| i.0), words.get(pos).map(|i| i.0));
                }
            }
        }
    }

    #[test]
    fn relative_jump_preserves_pc_on_failure_and_accepts_one_past_end() {
        let words = [Instruction(0); 8];
        for start in 0..=words.len() {
            let pc = words[start..].as_ptr();
            for delta in (-10..=10).chain([isize::MIN, isize::MAX]) {
                let mut code = Code::resume(&words, pc).unwrap();
                let dest = start
                    .checked_add_signed(delta)
                    .filter(|&i| i <= words.len());
                assert_eq!(code.jump(delta).is_some(), dest.is_some());
                assert_eq!(code.at(), dest.unwrap_or(start));
                assert_eq!(code.fetch().is_some(), dest.unwrap_or(start) < words.len());
            }
        }
    }

    #[test]
    fn resume_accepts_only_complete_word_boundaries_including_the_end() {
        let storage = [Instruction(0); 17];
        let width = size_of::<Instruction>();
        for start in 0..=storage.len() {
            for end in start..=storage.len() {
                let words = &storage[start..end];
                for byte in 0..=size_of_val(&storage) {
                    let pc = storage.as_ptr().wrapping_byte_add(byte);
                    let expected =
                        (start * width..=end * width).contains(&byte) && byte.is_multiple_of(width);
                    assert_eq!(Code::resume(words, pc).is_some(), expected);
                }
                for addr in [0, 1, usize::MAX - width + 1, usize::MAX] {
                    assert!(Code::resume(words, std::ptr::without_provenance(addr)).is_none());
                }
            }
        }
    }

    #[test]
    fn saved_pc_must_be_aligned_and_inside_the_active_prototype() {
        let storage = [
            Instruction(0),
            Instruction(11),
            Instruction(22),
            Instruction(0),
        ];
        let words = &storage[1..3];
        let range = words.as_ptr_range();
        assert!(Code::resume(words, storage.as_ptr()).is_none());
        assert!(Code::resume(words, storage.as_ptr_range().end).is_none());
        assert!(Code::resume(words, range.start.wrapping_byte_add(1)).is_none());
        let mut code = Code::resume(words, range.start).unwrap();
        assert_eq!(code.fetch().unwrap().0, 11);
        assert_eq!(code.fetch().unwrap().0, 22);
        assert_eq!(code.next_address(), range.end);
        assert!(Code::resume(words, range.end).unwrap().fetch().is_none());
    }
}
