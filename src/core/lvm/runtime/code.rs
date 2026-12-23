// Single PC. Only the immutable instruction allocation is borrowed.
// None of the accessors borrows a frame, a prototype header or a stack.
use crate::defs::lopcodes::{Instruction, OP_EXTRAARG};
pub(super) struct Code<'a> {
    words: &'a [Instruction],
    remaining: std::slice::Iter<'a, Instruction>,
}

impl<'a> Code<'a> {
    pub fn resume(words: &'a [Instruction], pc: *const Instruction) -> Option<Self> {
        let range = words.as_ptr_range();
        if pc < range.start || pc > range.end || !pc.is_aligned() {
            return None;
        }
        Some(Self {
            words,
            remaining: words[(pc.addr() - range.start.addr()) / size_of::<Instruction>()..].iter(),
        })
    }
    #[inline]
    pub fn next_address(&self) -> *const Instruction {
        self.remaining.as_slice().as_ptr()
    }
    #[inline]
    pub fn at(&self) -> usize {
        self.words.len() - self.remaining.len()
    }
    #[inline]
    pub fn fetch(&mut self) -> Option<Instruction> {
        self.remaining.next().copied()
    }
    pub fn jump(&mut self, delta: isize) -> Option<()> {
        let dest = self.at().checked_add_signed(delta)?;
        self.remaining = self.words.get(dest..)?.iter();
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
