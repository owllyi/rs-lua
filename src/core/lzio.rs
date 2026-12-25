use super::lfunc::ChunkError::{self, *};

type Refill<'a> = dyn FnMut() -> Result<&'a [u8], ChunkError> + 'a;

pub(crate) struct Zio<'a> {
    bytes: &'a [u8],
    next: Option<&'a mut Refill<'a>>,
    probe: Option<&'a mut dyn FnMut(usize) -> Option<u8>>,
    size: usize,
    pub pos: usize,
}

impl<'a> Zio<'a> {
    #[inline]
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            next: None,
            probe: None,
            size: bytes.len(),
            pos: 0,
        }
    }
    // A structural pass over a growing reader buffer. Only offsets and
    // copied bytes survive a callback, which may relocate the buffer.
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    pub fn probe(fetch: &'a mut dyn FnMut(usize) -> Option<u8>) -> Self {
        Self {
            bytes: &[],
            next: None,
            probe: Some(fetch),
            size: usize::MAX,
            pos: 0,
        }
    }
    pub fn probing(&self) -> bool {
        self.probe.is_some()
    }

    // scan_function only needs the extent of these arrays. The real
    // decoding pass always gets the complete, contiguous payload.
    pub fn payload(&mut self, len: usize) -> Result<&'a [u8], ChunkError> {
        if let Some(fetch) = &mut self.probe {
            let end = self.pos.checked_add(len).ok_or(Truncated(self.pos))?;
            if len != 0 {
                fetch(end - 1).ok_or(Truncated(self.pos))?;
            }
            self.pos = end;
            Ok(&[])
        } else {
            self.block(len)
        }
    }
    #[cfg(any(test, feature = "c-api", not(feature = "rust-api")))]
    pub fn fixed(first: &'a [u8], size: usize, next: &'a mut Refill<'a>) -> Self {
        Self {
            bytes: first,
            next: Some(next),
            probe: None,
            size,
            pos: 0,
        }
    }
    #[inline]
    pub fn is_fixed(&self) -> bool {
        self.next.is_some()
    }
    #[cold]
    fn refill(&mut self) -> Result<(), ChunkError> {
        if let Some(next) = &mut self.next {
            self.bytes = next()?;
        }
        Ok(())
    }
    /// luaZ_getaddr can start a new piece, but must not join pieces.
    /// Even a zero-length fixed array needs a nonempty reader buffer.
    pub fn block(&mut self, len: usize) -> Result<&'a [u8], ChunkError> {
        if self.is_fixed() {
            if self.bytes.is_empty() {
                self.refill()?;
            }
            if self.bytes.is_empty() || self.bytes.len() < len {
                return Err(Invalid(self.pos, "truncated fixed buffer"));
            }
        }
        let (block, rest) = self
            .bytes
            .split_at_checked(len)
            .ok_or(Truncated(self.pos))?;
        self.bytes = rest;
        self.pos += len;
        Ok(block)
    }
    /// Small scalar fields, including short strings, can cross a boundary.
    pub fn read(&mut self, dst: &mut [u8]) -> Result<(), ChunkError> {
        if let Some((block, rest)) = self.bytes.split_at_checked(dst.len()) {
            dst.copy_from_slice(block);
            self.bytes = rest;
            self.pos += dst.len();
        } else if !self.is_fixed() && !self.probing() {
            return Err(Truncated(self.pos));
        } else {
            for b in dst {
                *b = self.byte()?;
            }
        }
        Ok(())
    }
    pub fn array<const N: usize>(&mut self) -> Result<[u8; N], ChunkError> {
        let mut data = [0; N];
        self.read(&mut data)?;
        Ok(data)
    }
    #[inline]
    pub fn byte(&mut self) -> Result<u8, ChunkError> {
        if let Some(fetch) = &mut self.probe {
            let b = fetch(self.pos).ok_or(Truncated(self.pos))?;
            self.pos += 1;
            return Ok(b);
        }
        if self.bytes.is_empty() {
            self.refill()?;
        }
        let (&b, rest) = self.bytes.split_first().ok_or(Truncated(self.pos))?;
        self.bytes = rest;
        self.pos += 1;
        Ok(b)
    }
    #[inline]
    pub fn varint(&mut self) -> Result<u64, ChunkError> {
        let mut n = 0_u64;
        for _ in 0..10 {
            let byte = self.byte()?;
            if n > u64::MAX >> 7 {
                break;
            }
            n = (n << 7) | u64::from(byte & 127);
            if byte < 128 {
                return Ok(n);
            }
        }
        Err(Invalid(self.pos, "varint overflow"))
    }
    #[inline]
    pub fn count(&mut self) -> Result<usize, ChunkError> {
        // Most sizes and string references fit in one or two bytes.
        // Inspect only the current region. Leave the cursor untouched on
        // longer or split encodings so the reader handles errors as usual.
        if let [first, rest @ ..] = self.bytes {
            if *first < 128 {
                self.bytes = rest;
                self.pos += 1;
                return Ok(usize::from(*first));
            }
            if let [last, tail @ ..] = rest
                && *last < 128
            {
                self.bytes = tail;
                self.pos += 2;
                return Ok((usize::from(*first & 127) << 7) | usize::from(*last));
            }
        }
        self.slow_count()
    }
    #[inline(never)]
    fn slow_count(&mut self) -> Result<usize, ChunkError> {
        let n = self.varint()?;
        if n > i32::MAX as u64 {
            return Err(Invalid(self.pos, "count overflow"));
        }
        Ok(n as usize)
    }
    #[inline]
    pub fn align4(&mut self) -> Result<(), ChunkError> {
        let start = self.pos;
        while !self.pos.is_multiple_of(4) {
            if self.byte()? != 0 {
                return Err(Invalid(start, "padding"));
            }
        }
        Ok(())
    }
    #[inline]
    pub fn remaining(&self) -> usize {
        self.size - self.pos
    }
    #[inline]
    pub fn done(&self) -> bool {
        self.pos == self.size
    }
}

#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) use reader::ReaderBuffer;

#[cfg(any(feature = "c-api", feature = "rust-api"))]
mod reader {
    use crate::core::{lmem::Allocator, lstate::lua_State};
    // A reader may supply a very large chunk in small pieces. Grow its buffer
    // through the host allocator and release it on every return, including an
    // error object thrown by the reader. The parser takes a contiguous slice.
    pub(crate) struct ReaderBuffer {
        alloc: Allocator,
        ptr: *mut u8,
        len: usize,
        capacity: usize,
    }

    impl ReaderBuffer {
        pub(crate) fn new(s: &lua_State) -> Self {
            Self {
                alloc: s.allocator(),
                ptr: std::ptr::null_mut(),
                len: 0,
                capacity: 0,
            }
        }

        pub(crate) fn append(&mut self, s: &mut lua_State, piece: &[u8]) -> Option<()> {
            let len = self.len.checked_add(piece.len())?;
            if len > self.capacity {
                // A text reader can deliver only a token or a prefix at
                // first. Start at Lua's lexer minimum and let a large next
                // piece set the actual size. Binary headers are self-delimiting
                // and keep the larger initial window for tiny reader slices.
                let minimum = if self.len == 0 && piece.first() == Some(&0x1b) {
                    256
                } else {
                    32
                };
                let capacity = len.max(self.capacity.saturating_mul(2)).max(minimum);
                // A failed resize preserves both the old block and its contents.
                // Retry only that request. The reader may have side effects.
                self.ptr = s.try_alloc(|_| {
                    let next = unsafe { self.alloc.resize(self.ptr, self.capacity, capacity) };
                    (!next.is_null()).then_some(next)
                })?;
                self.capacity = capacity;
            }
            unsafe {
                self.ptr
                    .add(self.len)
                    .copy_from_nonoverlapping(piece.as_ptr(), piece.len())
            };
            self.len = len;
            Some(())
        }

        // Text requires EOF. A binary chunk is self-delimiting: asking
        // for another piece could execute arbitrary reader side effects.
        pub(crate) fn finish<E>(
            &mut self,
            mut more: impl FnMut(&mut Self) -> Result<bool, E>,
        ) -> Result<(), E> {
            if self.bytes().first() != Some(&0x1b) {
                while more(self)? {}
                return Ok(());
            }
            let mut error = None;
            crate::core::lundump::scan_reader(&mut |offset| {
                while self.len <= offset {
                    match more(self) {
                        Ok(true) => (),
                        Ok(false) => return None,
                        Err(e) => {
                            error = Some(e);
                            return None;
                        }
                    }
                }
                Some(self.bytes()[offset])
            });
            error.map_or(Ok(()), Err)
        }

        pub(crate) fn bytes(&self) -> &[u8] {
            if self.len == 0 {
                &[]
            } else {
                unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
            }
        }
    }

    impl Drop for ReaderBuffer {
        fn drop(&mut self) {
            if self.capacity != 0 {
                unsafe { self.alloc.resize(self.ptr, self.capacity, 0) };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_matches_varint_at_every_reader_boundary() {
        for bytes in [
            &[0, 42][..],
            &[127, 42],
            &[128, 0, 42],
            &[129, 0, 42],
            &[255, 127, 42],
            &[129, 128, 0, 42],
            &[135, 255, 255, 255, 127],
            &[136, 128, 128, 128, 0],
            &[128],
            &[128, 128],
            &[255; 10],
        ] {
            let mut reference = Zio::new(bytes);
            let expected = reference.slow_count();
            for split in 0..=bytes.len() {
                let (first, mut rest) = bytes.split_at(split);
                let mut next = || Ok(std::mem::take(&mut rest));
                let mut stream = Zio::fixed(first, bytes.len(), &mut next);
                assert_eq!(stream.count(), expected);
                assert_eq!(stream.pos, reference.pos);
            }
        }
    }
}
