// The ordinary loop owns only the unconsumed suffix. No pointer to the
// prototype header or to the stack is borrowed. Relative transfers and
// resumption recover the bounds from the currently rooted prototype.
use crate::defs::lopcodes::{Instruction, OP_EXTRAARG};

/// A saved instruction boundary, never an arbitrary byte address. This
/// token alone cannot authorize a dereference. Restore checks membership
/// and re-derives provenance from the currently rooted code allocation.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::core) struct SavedPc(*const Instruction);

impl SavedPc {
    pub(in crate::core) fn start(words: &[Instruction]) -> Self {
        Self(words.as_ptr())
    }

    pub(in crate::core) fn address(self) -> *const Instruction {
        self.0
    }

    // Hook transitions preserve alignment, even for the one-past position.
    // Range is checked by the caller and by restore before any read.
    pub(in crate::core) fn after_hook(self) -> Self {
        Self(self.0.wrapping_add(1))
    }

    pub(in crate::core) fn replay_hook(self) -> Self {
        Self(self.0.wrapping_sub(1))
    }
}

pub(super) struct Code<'a> {
    pc: *const Instruction,
    end: *const Instruction,
    allocation: std::marker::PhantomData<&'a [Instruction]>,
}

impl<'a> Code<'a> {
    #[inline]
    pub fn restore(words: &'a [Instruction], saved: SavedPc) -> Option<Self> {
        let start = words.as_ptr();
        let offset = saved.0.addr().wrapping_sub(start.addr());
        // Wrapping subtraction rejects addresses below start as well.
        // A live slice spans at most isize::MAX bytes, with no wrap.
        if offset > size_of_val(words) {
            return None;
        }
        debug_assert!(saved.0.is_aligned());
        Some(Self {
            pc: start.with_addr(saved.0.addr()),
            end: words.as_ptr_range().end,
            allocation: std::marker::PhantomData,
        })
    }

    pub fn save(&self) -> SavedPc {
        SavedPc(self.pc)
    }

    #[cfg(test)]
    pub fn resume(words: &'a [Instruction], pc: *const Instruction) -> Option<Self> {
        if !pc.is_aligned() {
            return None;
        }
        Self::restore(words, SavedPc(pc))
    }

    #[cfg(test)]
    #[inline]
    pub fn next_address(&self) -> *const Instruction {
        self.pc
    }

    #[inline]
    pub fn has_next(&self) -> bool {
        self.pc != self.end
    }

    #[inline]
    pub fn fetch(&mut self) -> Option<Instruction> {
        if !self.has_next() {
            return None;
        }
        // SAFETY: has_next excluded the end of the active allocation.
        Some(unsafe { self.fetch_present() })
    }

    /// Precondition: the cursor is strictly before end. This must follow
    /// from has_next or the dispatch loop's terminal-word invariant.
    #[inline]
    pub(super) unsafe fn fetch_present(&mut self) -> Instruction {
        debug_assert!(self.has_next());
        unsafe {
            let i = self.pc.read();
            self.pc = self.pc.add(1);
            i
        }
    }

    #[inline]
    pub fn position(&self, words: &[Instruction]) -> Option<usize> {
        let range = words.as_ptr_range();
        if self.end != range.end || self.pc < range.start {
            return None;
        }
        Some((self.pc.addr() - range.start.addr()) / size_of::<Instruction>())
    }

    #[inline]
    pub fn jump(&mut self, words: &'a [Instruction], delta: isize) -> Option<usize> {
        let target = self.position(words)?.checked_add_signed(delta)?;
        let rest = words.get(target..)?;
        self.pc = rest.as_ptr();
        self.end = words.as_ptr_range().end;
        Some(target)
    }

    pub fn previous(&self, words: &[Instruction], distance: usize) -> Option<Instruction> {
        words
            .get(self.position(words)?.checked_sub(distance)?)
            .copied()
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
                        assert_eq!(
                            code.previous(words, distance).map(|i| i.0),
                            expected.map(|i| i.0)
                        );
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
                assert_eq!(code.jump(&words, delta), dest);
                assert_eq!(code.position(&words), Some(dest.unwrap_or(start)));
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

    #[test]
    fn saved_hook_pc_preserves_boundaries_but_cannot_authorize_a_read() {
        let words = [Instruction(12), Instruction(37), Instruction(44)];
        let stream = &words[1..];
        let start = SavedPc::start(stream);
        assert!(Code::restore(stream, start.replay_hook()).is_none());
        let mut cursor = Code::restore(stream, start).unwrap();
        for expected in stream {
            let at = cursor.save();
            assert_eq!(cursor.fetch().unwrap().0, expected.0);
            assert_eq!(at.after_hook(), cursor.save());
            let replay = cursor.save().replay_hook();
            assert_eq!(
                Code::restore(stream, replay).unwrap().fetch().unwrap().0,
                expected.0
            );
        }
        assert!(
            Code::restore(stream, cursor.save())
                .unwrap()
                .fetch()
                .is_none()
        );
        assert!(Code::restore(stream, cursor.save().after_hook()).is_none());
        assert!(Code::restore(&stream[..1], cursor.save()).is_none());
    }
}
