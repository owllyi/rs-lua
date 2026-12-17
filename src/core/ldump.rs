use super::lfunc::{BinaryChunk, Constant};
use super::{lfunc::Proto, lundump::HEADER};
use crate::defs::lopcodes::Instruction;
use std::collections::HashMap;

#[cfg(any(feature = "c-api", feature = "rust-api"))]
mod live;
#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) use live::encode_live;

// Both the reentrant host writer and the non-reentrant, rooted VM encoder
// use the same wire layout. Only the source of their fields differs.
trait View<'a>: Copy {
    type Text: Copy;
    fn header(self) -> (usize, usize, u8, u8, u8);
    fn code(self) -> &'a [Instruction];
    fn constants(self) -> impl ExactSizeIterator<Item = Constant<Self::Text>>;
    fn upvalues(self) -> impl ExactSizeIterator<Item = [u8; 3]>;
    fn children(self) -> impl ExactSizeIterator<Item = Self>;
    fn source(self) -> Option<Self::Text>;
    fn lines(self) -> &'a [u8];
    fn has_lines(self) -> bool {
        !self.lines().is_empty()
    }
    fn absolute(self) -> &'a [[u8; 8]];
    fn locals(self) -> impl ExactSizeIterator<Item = (Option<Self::Text>, usize, usize)>;
    fn names(self) -> impl ExactSizeIterator<Item = Option<Self::Text>>;
}

impl<'a> View<'a> for &'a Proto {
    type Text = &'a [u8];
    fn header(self) -> (usize, usize, u8, u8, u8) {
        (self.first, self.last, self.params, self.flags, self.slots)
    }
    fn code(self) -> &'a [Instruction] {
        &self.code
    }
    fn constants(self) -> impl ExactSizeIterator<Item = Constant<Self::Text>> {
        self.constants.iter().map(|k| match k {
            Constant::Nil => Constant::Nil,
            Constant::Boolean(v) => Constant::Boolean(*v),
            Constant::Integer(v) => Constant::Integer(*v),
            Constant::Float(v) => Constant::Float(*v),
            Constant::String(t, b) => Constant::String(*t, b.as_ref()),
        })
    }
    fn upvalues(self) -> impl ExactSizeIterator<Item = [u8; 3]> {
        self.up.iter().copied()
    }
    fn children(self) -> impl ExactSizeIterator<Item = Self> {
        self.children.iter()
    }
    fn source(self) -> Option<Self::Text> {
        self.debug.source.as_deref()
    }
    fn lines(self) -> &'a [u8] {
        &self.debug.lines
    }
    fn has_lines(self) -> bool {
        self.stripped_lines || !self.debug.lines.is_empty()
    }
    fn absolute(self) -> &'a [[u8; 8]] {
        &self.debug.abs
    }
    fn locals(self) -> impl ExactSizeIterator<Item = (Option<Self::Text>, usize, usize)> {
        self.debug
            .locals
            .iter()
            .map(|(k, a, b)| (k.as_deref(), *a, *b))
    }
    fn names(self) -> impl ExactSizeIterator<Item = Option<Self::Text>> {
        self.debug.names.iter().map(|k| k.as_deref())
    }
}

trait Sink {
    type Text: Copy;
    fn block(&mut self, bytes: &[u8], flush: bool) -> Option<()>;
    fn string(&mut self, key: Self::Text, insert: bool) -> Option<usize>;
    fn terminated<'a>(key: &'a Self::Text, scratch: &'a mut Vec<u8>) -> Option<&'a [u8]>;
}

struct Snapshot<'a, D, W> {
    write: W,
    strings: D,
    marker: std::marker::PhantomData<&'a [u8]>,
}
impl<'a, D: FnMut(&'a [u8], bool) -> Option<usize>, W: FnMut(&[u8], bool) -> Option<()>> Sink
    for Snapshot<'a, D, W>
{
    type Text = &'a [u8];
    fn block(&mut self, b: &[u8], flush: bool) -> Option<()> {
        (self.write)(b, flush)
    }
    fn string(&mut self, key: Self::Text, insert: bool) -> Option<usize> {
        (self.strings)(key, insert)
    }
    fn terminated<'b>(key: &'b Self::Text, scratch: &'b mut Vec<u8>) -> Option<&'b [u8]> {
        scratch.clear();
        scratch.try_reserve(key.len() + 1).ok()?;
        scratch.extend_from_slice(key);
        scratch.push(0);
        Some(scratch)
    }
}

fn varint(mut n: u64, bytes: &mut [u8; 10]) -> &[u8] {
    let mut first = 9;
    bytes[first] = (n & 127) as u8;
    while n > 127 {
        n >>= 7;
        first -= 1;
        bytes[first] = 128 | (n & 127) as u8;
    }
    &bytes[first..]
}

struct DumpState<S> {
    sink: S,
    offset: usize,
    strip: bool,
    scratch: Vec<u8>,
}
impl<S: Sink> DumpState<S> {
    fn block(&mut self, b: &[u8]) -> Option<()> {
        self.offset += b.len();
        self.sink.block(b, false)
    }
    #[cfg(target_endian = "big")]
    fn flush(&mut self) -> Option<()> {
        self.offset += self.scratch.len();
        self.sink.block(&self.scratch, true)?;
        self.scratch.clear();
        Some(())
    }
    fn byte(&mut self, b: u8) -> Option<()> {
        self.block(&[b])
    }
    fn count(&mut self, n: usize) -> Option<()> {
        self.block(varint(n as u64, &mut [0; 10]))
    }
    fn align(&mut self) -> Option<()> {
        let pad = self.offset.wrapping_neg() & 3;
        if pad > 0 {
            self.block(&[0; 3][..pad])?;
        }
        Some(())
    }
    fn dumpString(&mut self, bytes: Option<S::Text>) -> Option<()> {
        let Some(data) = bytes else {
            self.byte(0)?;
            return self.byte(0);
        };
        let id = self.sink.string(data, false)?;
        if id != 0 {
            self.byte(0)?;
            return self.count(id);
        }
        let terminated = S::terminated(&data, &mut self.scratch)?;
        let n = terminated.len();
        let mut buf = [0; 10];
        let size = varint(n as u64, &mut buf);
        self.sink.block(size, false)?;
        self.sink.block(terminated, true)?;
        self.offset += size.len() + n;
        self.sink.string(data, true)?;
        Some(())
    }
    fn dumpFunction<'a, V: View<'a, Text = S::Text>>(&mut self, p: V) -> Option<()> {
        let (first, last, params, flags, slots) = p.header();
        self.count(first)?;
        self.count(last)?;
        self.byte(params)?;
        self.byte(flags)?;
        self.byte(slots)?;
        let words = p.code();
        self.count(words.len())?;
        self.align()?;
        // The view retains the immutable instructions throughout the write.
        #[cfg(target_endian = "little")]
        {
            // SAFETY: Instruction is repr(transparent) over u32 (no padding).
            // The immutable byte view covers exactly the initialized slice.
            let bytes = unsafe {
                std::slice::from_raw_parts(words.as_ptr().cast::<u8>(), size_of_val(words))
            };
            self.block(bytes)?;
        }
        #[cfg(target_endian = "big")]
        {
            self.scratch.reserve(words.len() * 4);
            for i in words {
                self.scratch.extend(i.0.to_le_bytes());
            }
            self.flush()?;
        }
        let constants = p.constants();
        self.count(constants.len())?;
        for k in constants {
            match k {
                Constant::Nil => self.byte(0)?,
                Constant::Boolean(b) => self.byte(if b { 17 } else { 1 })?,
                Constant::Integer(n) => {
                    self.byte(3)?;
                    self.block(varint(((n as u64) << 1) ^ ((n >> 63) as u64), &mut [0; 10]))?;
                }
                Constant::Float(bits) => {
                    self.byte(19)?;
                    self.block(&bits.to_le_bytes())?
                }
                Constant::String(t, b) => {
                    self.byte(t)?;
                    self.dumpString(Some(b))?
                }
            }
        }
        let up = p.upvalues();
        self.count(up.len())?;
        for u in up {
            for v in u {
                self.byte(v)?;
            }
        }
        let children = p.children();
        self.count(children.len())?;
        for child in children {
            self.dumpFunction(child)?
        }
        if self.strip {
            for i in 0..6 {
                // dumpDebug emits a non-null, zero-length line vector after its count.
                if i == 3 && p.has_lines() {
                    self.block(&p.lines()[..0])?;
                }
                self.byte(0)?;
            }
            return Some(());
        }
        self.dumpString(p.source())?;
        let lines = p.lines();
        self.count(lines.len())?;
        if !lines.is_empty() {
            self.block(lines)?;
        }
        let abs = p.absolute();
        self.count(abs.len())?;
        if !abs.is_empty() {
            self.align()?;
            self.block(abs.as_flattened())?;
        }
        let locals = p.locals();
        self.count(locals.len())?;
        for (name, start, end) in locals {
            self.dumpString(name)?;
            self.count(start)?;
            self.count(end)?;
        }
        let names = p.names();
        self.count(names.len())?;
        for name in names {
            self.dumpString(name)?
        }
        Some(())
    }
}
fn encode(p: &Proto, strip: bool) -> Vec<u8> {
    let mut ids = HashMap::new();
    let mut out = Vec::new();
    encode_with(
        p,
        strip,
        |data, insert| {
            let next = ids.len() + 1;
            if insert {
                ids.insert(data, next);
                return Some(0);
            }
            Some(ids.get(data).copied().unwrap_or(0))
        },
        |b, _| {
            out.extend_from_slice(b);
            Some(())
        },
    )
    .expect("infallible string index");
    out
}
fn encode_with<'a>(
    p: &'a Proto,
    strip: bool,
    strings: impl FnMut(&'a [u8], bool) -> Option<usize>,
    write: impl FnMut(&[u8], bool) -> Option<()>,
) -> Option<()> {
    emit(
        p,
        strip,
        Snapshot {
            write,
            strings,
            marker: std::marker::PhantomData,
        },
    )
}
fn emit<'a, V: View<'a>, S: Sink<Text = V::Text>>(p: V, strip: bool, sink: S) -> Option<()> {
    let mut d = DumpState {
        sink,
        strip,
        offset: 0,
        scratch: Vec::new(),
    };
    // Lua 5.5.1 dumpHeader: signature, version, format, data and four size/value pairs.
    let mut header = &HEADER[..];
    for n in [4, 1, 1, 6, 1, 4, 1, 4, 1, 8, 1, 8] {
        d.block(&header[..n])?;
        header = &header[n..];
    }
    debug_assert!(header.is_empty());
    d.byte(p.upvalues().len() as u8)?;
    d.dumpFunction(p)
}
pub fn luaU_dump(p: &Proto) -> Vec<u8> {
    encode(p, false)
}
impl BinaryChunk {
    pub fn encode(&self, strip: bool) -> Vec<u8> {
        encode(&self.0, strip)
    }
}

// The host controls the transient string index, including failed growth
// and emergency collection. Values borrow only the owned prototype snapshot.
#[cfg(any(feature = "c-api", feature = "rust-api"))]
#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
pub(super) unsafe fn encode_host(
    l: *mut super::lstate::lua_State,
    write: impl FnMut(&[u8], bool) -> Option<()>,
    p: &Proto,
    strip: bool,
) -> Option<()> {
    use std::hash::{BuildHasher, RandomState};
    type Entry<'a> = Option<(&'a [u8], usize)>;
    fn slot(entries: &[Entry<'_>], hash: &RandomState, key: &[u8]) -> usize {
        let mask = entries.len() - 1;
        let mut i = hash.hash_one(key) as usize & mask;
        while entries[i].is_some_and(|(data, _)| data != key) {
            i = (i + 1) & mask;
        }
        i
    }
    // The first eight slots are dense. Hash only after the first resize,
    // retaining the original host allocation and emergency retry schedule.
    let mut hash = None;
    let mut entries = super::lmem::Vector::<Entry<'_>>::default();
    let mut used = 0;
    let bytes = encode_with(
        p,
        strip,
        |key, insert| {
            if !insert {
                if let Some(hash) = &hash {
                    let i = slot(&entries, hash, key);
                    if let Some((_, id)) = entries[i] {
                        return Some(id);
                    }
                } else {
                    for &(data, id) in entries[..used].iter().flatten() {
                        if data == key {
                            return Some(id);
                        }
                    }
                }
                return Some(0);
            }
            // Borrow only between writer calls. The snapshot owns every key.
            let s = unsafe { &mut *l };
            // Power-of-two capacity and at least one empty slot terminate probing.
            if used >= entries.len() / 2 {
                let mut larger = s.vector(entries.len().checked_mul(2)?.max(8), None)?;
                if used > 0 {
                    let hash = hash.get_or_insert_with(RandomState::new);
                    for &(data, id) in entries.iter().flatten() {
                        let i = slot(&larger, hash, data);
                        larger[i] = Some((data, id));
                    }
                }
                entries.release(s.alloc);
                entries = larger;
            }
            let i = hash.as_ref().map_or(used, |h| slot(&entries, h, key));
            used += 1;
            entries[i] = Some((key, used));
            Some(0)
        },
        write,
    );
    entries.release(unsafe { (&*l).alloc });
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::lzio::Zio;
    #[test]
    fn all_varint_widths() {
        for x in [0, 1, 127, 128, 16383, 16384, i64::MAX as u64, u64::MAX] {
            let mut bytes = vec![];
            bytes.extend_from_slice(varint(x, &mut [0; 10]));
            let mut s = Zio::new(&bytes);
            assert_eq!(s.varint().unwrap(), x);
            assert!(s.done());
        }
    }
}
