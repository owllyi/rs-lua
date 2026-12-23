// Single PC. Only the immutable instruction allocation is borrowed.
// None of the accessors borrows a frame, a prototype header or a stack.
use crate::defs::lopcodes::{Instruction, OP_EXTRAARG};
pub(super) struct Code<'a> {
    words: &'a [Instruction],
    pc: *const Instruction,
}

impl<'a> Code<'a> {
    pub fn resume(words: &'a [Instruction], pc: *const Instruction) -> Option<Self> {
        let range = words.as_ptr_range();
        if pc < range.start || pc > range.end || !pc.is_aligned() {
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
