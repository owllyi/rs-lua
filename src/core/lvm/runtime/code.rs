// Single PC. Only the immutable instruction allocation is borrowed.
// None of the accessors borrows a frame, a prototype header or a stack.
use crate::defs::lopcodes::{Instruction, OP_EXTRAARG};
pub(super) struct Code<'a> {
    words: &'a [Instruction],
    pc: *const Instruction,
}

impl<'a> Code<'a> {
    pub fn resume(words: &'a [Instruction], pc: *const Instruction) -> Option<Self> {
        let start = words.as_ptr();
        // A PC below start wraps beyond the size of any valid slice.
        // The exclusive end is valid for a saved PC but not for fetch.
        let offset = pc.addr().wrapping_sub(start.addr());
        if offset > size_of_val(words) || !pc.is_aligned() {
            return None;
        }
        Some(Self {
            words,
            pc: start.with_addr(pc.addr()),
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
        let dest = self.at().checked_add_signed(delta)?;
        self.pc = self.words.get(dest..)?.as_ptr();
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
