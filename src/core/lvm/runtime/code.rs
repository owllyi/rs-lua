// The ordinary loop carries only a PC. No pointer to the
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
    allocation: std::marker::PhantomData<&'a [Instruction]>,
}

impl<'a> Code<'a> {
    /// A newly installed program has no suspended instruction to locate.
    pub fn first(words: &'a [Instruction]) -> Option<Self> {
        words.first()?;
        Some(Self {
            pc: words.as_ptr(),
            allocation: std::marker::PhantomData,
        })
    }

    #[inline]
    pub fn restore(words: &'a [Instruction], saved: SavedPc) -> Option<Self> {
        Self::bind::<false>(words, saved)
    }

    /// Executable PCs exclude the end. The inclusive form above exists for
    /// finishOp, which can rewind a suspended return from the one-past PC.
    #[inline]
    pub fn enter(words: &'a [Instruction], saved: SavedPc) -> Option<Self> {
        Self::bind::<true>(words, saved)
    }

    /// Resume an active OP_CALL only. The caller has re-read the rooted
    /// function and checked its program identity. Until the child commits
    /// its return, no code may overwrite this caller's saved PC. Tail
    /// replacement preserves this relationship and the child's FRESH bit.
    ///
    /// In a verified terminal program CALL cannot occupy the last word.
    /// Other storage, including fixed buffers, needs an exact end test.
    #[inline]
    pub(super) unsafe fn after_call(
        words: &'a [Instruction],
        saved: SavedPc,
        publication: &super::super::validate::Publication,
    ) -> Option<Self> {
        if publication.events() != 0 {
            return Self::enter(words, saved);
        }
        let pc = words.as_ptr().with_addr(saved.0.addr());
        debug_assert!(words.as_ptr_range().contains(&pc));
        debug_assert_eq!(
            Self::enter(words, saved)
                .and_then(|c| c.previous(words, 1))
                .map(Instruction::op),
            Some(crate::defs::lopcodes::OP_CALL)
        );
        Some(Self {
            pc,
            allocation: std::marker::PhantomData,
        })
    }

    #[inline]
    fn bind<const EXEC: bool>(words: &'a [Instruction], saved: SavedPc) -> Option<Self> {
        let start = words.as_ptr();
        let offset = saved.0.addr().wrapping_sub(start.addr());
        // Wrapping subtraction rejects addresses below start as well.
        // A live slice spans at most isize::MAX bytes, with no wrap.
        let bytes = size_of_val(words);
        if offset > bytes || (EXEC && offset == bytes) {
            return None;
        }
        debug_assert!(saved.0.is_aligned());
        Some(Self {
            pc: start.with_addr(saved.0.addr()),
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
    pub fn has_next(&self, words: &[Instruction]) -> bool {
        self.pc.addr().wrapping_sub(words.as_ptr().addr()) < size_of_val(words)
    }

    #[inline]
    pub fn fetch(&mut self, words: &'a [Instruction]) -> Option<Instruction> {
        let index = self.position(words)?;
        let word = *words.get(index)?;
        self.pc = words.as_ptr().wrapping_add(index + 1);
        Some(word)
    }

    /// A companion word must leave a valid next PC. The final instruction
    /// of a terminated program can never be a companion.
    #[inline]
    pub fn companion(&mut self, words: &'a [Instruction]) -> Option<Instruction> {
        let index = self.position(words)?;
        let pair = words.get(index..)?.first_chunk::<2>()?;
        self.pc = words.as_ptr().wrapping_add(index + 1);
        Some(pair[0])
    }

    /// Precondition: the PC is derived from this rooted allocation and
    /// strictly before end under the dispatch loop's terminal invariant.
    #[inline]
    pub(super) unsafe fn fetch_present(&mut self, words: &[Instruction]) -> Instruction {
        debug_assert!(self.has_next(words));
        unsafe {
            let i = self.pc.read();
            self.pc = self.pc.add(1);
            i
        }
    }

    /// For an immutable, terminal program only. The validated opcode at
    /// its original offset must prove the displacement targets a live word.
    /// Rebind from the whole program, not a suffix borrowed for an operand.
    #[inline]
    pub(super) unsafe fn transfer(&mut self, words: &'a [Instruction], delta: isize) {
        let target = self.pc.wrapping_offset(delta);
        debug_assert!(words.as_ptr_range().contains(&target));
        self.pc = words.as_ptr().with_addr(target.addr());
    }

    #[inline]
    pub fn position(&self, words: &[Instruction]) -> Option<usize> {
        let offset = self.pc.addr().wrapping_sub(words.as_ptr().addr());
        (offset <= size_of_val(words)).then_some(offset / size_of::<Instruction>())
    }

    #[inline]
    pub fn jump(&mut self, words: &'a [Instruction], delta: isize) -> Option<usize> {
        let target = self.position(words)?.checked_add_signed(delta)?;
        let rest = words.get(target..)?;
        self.pc = rest.as_ptr();
        Some(target)
    }

    pub fn previous(&self, words: &[Instruction], distance: usize) -> Option<Instruction> {
        words
            .get(self.position(words)?.checked_sub(distance)?)
            .copied()
    }

    pub fn extra(&mut self, words: &'a [Instruction]) -> Option<usize> {
        let i = self.companion(words)?;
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
                    assert_eq!(code.fetch(words).map(|i| i.0), words.get(pos).map(|i| i.0));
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
                assert_eq!(
                    code.fetch(&words).is_some(),
                    dest.unwrap_or(start) < words.len()
                );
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
        assert_eq!(code.fetch(words).unwrap().0, 11);
        assert_eq!(code.fetch(words).unwrap().0, 22);
        assert_eq!(code.next_address(), range.end);
        assert!(
            Code::resume(words, range.end)
                .unwrap()
                .fetch(words)
                .is_none()
        );
    }

    #[test]
    fn verified_transfers_match_checked_offsets_across_the_whole_program() {
        let words = [Instruction(0); 13];
        for start in 0..=words.len() {
            for dest in 0..words.len() {
                let delta = dest as isize - start as isize;
                let saved = SavedPc::start(&words[start..]);
                let mut checked = Code::restore(&words, saved).unwrap();
                let mut direct = Code::restore(&words, saved).unwrap();
                assert_eq!(checked.jump(&words, delta), Some(dest));
                // SAFETY: the transfer above proves the destination in bounds.
                unsafe { direct.transfer(&words, delta) };
                assert_eq!(direct.save(), checked.save());
                assert!(direct.fetch(&words).is_some());
            }
        }
    }

    #[test]
    fn first_word_is_not_a_resumed_or_one_past_pc() {
        let words = [Instruction(17), Instruction(31)];
        assert!(Code::first(&[]).is_none());
        let mut fresh = Code::first(&words).unwrap();
        assert_eq!(fresh.save(), SavedPc::start(&words));
        assert_eq!(fresh.fetch(&words).unwrap().0, 17);
        let mut resumed = Code::enter(&words, fresh.save()).unwrap();
        assert_eq!(resumed.fetch(&words).unwrap().0, 31);
        assert!(Code::enter(&words, resumed.save()).is_none());
    }

    #[test]
    fn executable_and_companion_cursors_cannot_overrun_the_program() {
        assert_eq!(size_of::<Code<'_>>(), size_of::<usize>());
        let storage = [Instruction(OP_EXTRAARG as u32); 8];
        for len in 0..=storage.len() {
            let words = &storage[..len];
            for pos in 0..=len {
                let pc = SavedPc::start(&words[pos..]);
                assert_eq!(Code::enter(words, pc).is_some(), pos < len);
                let mut cursor = Code::restore(words, pc).unwrap();
                assert_eq!(cursor.companion(words).is_some(), pos + 1 < len);
                let next = if pos + 1 < len { pos + 1 } else { pos };
                assert_eq!(cursor.position(words), Some(next));
            }
        }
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
            assert_eq!(cursor.fetch(stream).unwrap().0, expected.0);
            assert_eq!(at.after_hook(), cursor.save());
            let replay = cursor.save().replay_hook();
            assert_eq!(
                Code::restore(stream, replay)
                    .unwrap()
                    .fetch(stream)
                    .unwrap()
                    .0,
                expected.0
            );
        }
        assert!(
            Code::restore(stream, cursor.save())
                .unwrap()
                .fetch(stream)
                .is_none()
        );
        assert!(Code::restore(stream, cursor.save().after_hook()).is_none());
        assert!(Code::restore(&stream[..1], cursor.save()).is_none());
    }
}
