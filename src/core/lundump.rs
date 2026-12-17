use super::{
    lfunc::{
        ChunkError::{self, *},
        Proto,
    },
    lzio::Zio,
};
use crate::defs::lopcodes::*;

// Official little-endian default configuration. Includes checks for the
// representation of int, Instruction, lua_Integer and lua_Number.
pub(crate) const HEADER: &[u8; 40] = b"\x1bLua\x55\x00\x19\x93\r\n\x1a\n\
    \x04\x88\xa9\xff\xff\x04\x78\x56\x34\x12\
    \x08\x88\xa9\xff\xff\xff\xff\xff\xff\
    \x08\x00\x00\x00\x00\x00\x28\x77\xc0";

use super::lfunc::{BinaryChunk, Bytes, Constant, DebugData};
use std::sync::Arc;

use super::{
    lfunc::{ChildProto, Local, PF_FIXED, UpDesc},
    lmem::ProtoSlice,
    lstate::lua_State,
    lstring::MAXSHORTLEN,
};
use crate::defs::lobject::TValue;

// The wire format has one 1-based string dictionary per chunk, shared by
// all nested functions. The structural reader only has to validate indices.
trait StringList {
    type Item;
    type Context;
    fn get_string(&self, id: usize) -> Option<Self::Item>;
    fn insert(&mut self, ctx: &mut Self::Context, raw: &[u8], fixed: bool) -> Option<Self::Item>;
}

impl StringList for Vec<Bytes> {
    type Item = Bytes;
    type Context = ();
    fn get_string(&self, id: usize) -> Option<Bytes> {
        self.get(id - 1).cloned()
    }
    fn insert(&mut self, _: &mut (), raw: &[u8], _: bool) -> Option<Bytes> {
        self.try_reserve(1).ok()?;
        let value = Arc::from(&raw[..raw.len() - 1]);
        self.push(Arc::clone(&value));
        Some(value)
    }
}

#[derive(Default)]
struct StringCount(usize);
impl StringList for StringCount {
    type Item = ();
    type Context = ();
    fn get_string(&self, id: usize) -> Option<()> {
        (id <= self.0).then_some(())
    }
    fn insert(&mut self, _: &mut (), _: &[u8], _: bool) -> Option<()> {
        self.0 = self.0.checked_add(1)?;
        Some(())
    }
}

struct LoadState<'a, S> {
    z: Zio<'a>,
    strings: S,
}
struct Prefix<'a> {
    first: usize,
    last: usize,
    params: u8,
    flags: u8,
    slots: u8,
    words: &'a [[u8; 4]],
}
impl<'a, S: StringList> LoadState<'a, S> {
    fn start(mut z: Zio<'a>, strings: S) -> Result<(Self, usize), ChunkError> {
        for (offset, &want) in HEADER.iter().enumerate() {
            if z.byte()? != want {
                return Err(Invalid(offset, "header"));
            }
        }
        let n = z.byte()?;
        Ok((Self { z, strings }, usize::from(n)))
    }
    fn end(&self, n: usize, actual: usize) -> Result<(), ChunkError> {
        if n != actual {
            return Err(Invalid(40, "main upvalue count"));
        }
        // A runtime load consumes one self-delimiting prototype. Bytes
        // after it can belong to the next chunk in the same buffer.
        Ok(())
    }
    fn count(&mut self, width: usize) -> Result<usize, ChunkError> {
        let n = self.z.count()?;
        if n > self.z.remaining() / width {
            return Err(Truncated(self.z.pos));
        }
        Ok(n)
    }
    fn prefix(&mut self, depth: usize) -> Result<Prefix<'a>, ChunkError> {
        if depth > 200 {
            return Err(Unsupported("prototype depth"));
        }
        let first = self.z.count()?;
        let last = self.z.count()?;
        let params = self.z.byte()?;
        // Storage ownership is determined by this load, never the wire flags.
        let flags = self.z.byte()? & !PF_FIXED;
        let slots = self.z.byte()?;
        if slots < 2 || params > slots {
            return Err(Invalid(self.z.pos - 1, "stack size"));
        }
        let n = self.z.count()?;
        self.z.align4()?;
        let len = n.checked_mul(4).ok_or(Truncated(self.z.pos))?;
        let words = self.z.payload(len)?.as_chunks::<4>().0;
        if self.z.is_fixed() && !words.as_ptr().cast::<Instruction>().is_aligned() {
            return Err(Invalid(self.z.pos - len, "unaligned fixed buffer"));
        }
        Ok(Prefix {
            first,
            last,
            params,
            flags,
            slots,
            words,
        })
    }
    // The fixed reader's structural pass skips the instruction payload.
    // Check opcodes once, while decoding the prototype for actual use.
    fn checked_prefix(&mut self, depth: usize) -> Result<Prefix<'a>, ChunkError> {
        let prefix = self.prefix(depth)?;
        // A reduction over independent opcodes lets the compiler vectorize
        // the valid case. Only malformed chunks need the exact first PC.
        if prefix.words.iter().fold(0, |max, w| max.max(w[0] & 127)) >= 85 {
            let pc = prefix.words.iter().position(|w| w[0] & 127 >= 85).unwrap();
            return Err(Opcode {
                pc,
                op: prefix.words[pc][0] & 127,
            });
        }
        Ok(prefix)
    }
    #[inline]
    fn string(&mut self, ctx: &mut S::Context) -> Result<Option<S::Item>, ChunkError> {
        let n = self.z.count()?;
        if n == 0 {
            let id = self.z.count()?;
            if id == 0 {
                return Ok(None);
            }
            return self
                .strings
                .get_string(id)
                .map(Some)
                .ok_or(Invalid(self.z.pos, "string reference"));
        }
        self.new_string(n, ctx).map(Some)
    }
    // Keep payload handling and allocation off the path for references.
    #[inline(never)]
    fn new_string(&mut self, n: usize, ctx: &mut S::Context) -> Result<S::Item, ChunkError> {
        let fixed = self.z.is_fixed();
        let mut short = [0; MAXSHORTLEN + 1];
        let raw = if self.z.probing() {
            // The structural pass only checks the trailing NUL.
            self.z.payload(n - 1)?;
            short[0] = self.z.byte()?;
            &short[..1]
        } else if self.z.is_fixed() && n <= short.len() {
            self.z.read(&mut short[..n])?;
            &short[..n]
        } else {
            self.z.block(n)?
        };
        if raw.last() != Some(&0) {
            return Err(Invalid(self.z.pos - 1, "string terminator"));
        }
        // Preserve the whole host region, including the terminator, when
        // constructing an external long string.
        self.strings.insert(ctx, raw, fixed).ok_or(OutOfMemory)
    }
    fn constant(&mut self, ctx: &mut S::Context) -> Result<Constant<S::Item>, ChunkError> {
        Ok(match self.z.byte()? {
            0 => Constant::Nil,
            1 => Constant::Boolean(false),
            17 => Constant::Boolean(true),
            3 => {
                let x = self.z.varint()?;
                Constant::Integer(((x >> 1) as i64) ^ -((x & 1) as i64))
            }
            19 => Constant::Float(u64::from_le_bytes(self.z.array()?)),
            tag @ (4 | 20) => Constant::String(
                tag,
                self.string(ctx)?
                    .ok_or(Invalid(self.z.pos, "null string constant"))?,
            ),
            _ => return Err(Invalid(self.z.pos - 1, "constant tag")),
        })
    }
    fn lines(&mut self) -> Result<&'a [u8], ChunkError> {
        let n = self.z.count()?;
        self.z.payload(n)
    }
    fn absolute(&mut self) -> Result<&'a [[u8; 8]], ChunkError> {
        let n = self.z.count()?;
        if n == 0 {
            return Ok(&[]);
        }
        self.z.align4()?;
        let len = n.checked_mul(8).ok_or(Truncated(self.z.pos))?;
        let pairs = self.z.payload(len)?;
        if self.z.is_fixed() && !pairs.as_ptr().cast::<i32>().is_aligned() {
            return Err(Invalid(self.z.pos - len, "unaligned fixed buffer"));
        }
        Ok(pairs.as_chunks::<8>().0)
    }
    fn up_count(&mut self) -> Result<usize, ChunkError> {
        let n = self.count(3)?;
        if n > 255 {
            return Err(Invalid(self.z.pos, "upvalue count"));
        }
        Ok(n)
    }
    fn name_count(&mut self, nup: usize) -> Result<usize, ChunkError> {
        let n = self.count(2)?;
        if n != 0 && n != nup {
            return Err(Invalid(self.z.pos, "upvalue names"));
        }
        Ok(n)
    }
}
impl LoadState<'_, Vec<Bytes>> {
    fn vector<T>(
        &mut self,
        n: usize,
        mut read: impl FnMut(&mut Self) -> Result<T, ChunkError>,
    ) -> Result<Vec<T>, ChunkError> {
        let mut values = Vec::new();
        values.try_reserve_exact(n).map_err(|_| OutOfMemory)?;
        for _ in 0..n {
            values.push(read(self)?);
        }
        Ok(values)
    }
    fn loadString(&mut self) -> Result<Option<Bytes>, ChunkError> {
        self.string(&mut ())
    }
    fn loadFunction(&mut self, depth: usize) -> Result<Proto, ChunkError> {
        let Prefix {
            first,
            last,
            params,
            flags,
            slots,
            words,
        } = self.checked_prefix(depth)?;
        let mut code = Vec::new();
        code.try_reserve_exact(words.len())
            .map_err(|_| OutOfMemory)?;
        code.extend(words.iter().map(|w| Instruction(u32::from_le_bytes(*w))));
        let n = self.count(1)?;
        let constants = self.vector(n, |s| s.constant(&mut ()))?;
        let nup = self.up_count()?;
        let up = self.vector(nup, |s| s.z.array())?;
        let n = self.count(14)?;
        let children = self.vector(n, |s| s.loadFunction(depth + 1))?;
        let source = self.loadString()?;
        let lines = self.lines()?.to_vec();
        let abs = self.absolute()?.to_vec();
        let n = self.count(4)?;
        let locals = self.vector(n, |s| Ok((s.loadString()?, s.z.count()?, s.z.count()?)))?;
        let n = self.name_count(nup)?;
        let names = self.vector(n, Self::loadString)?;
        Ok(Proto {
            stripped_lines: false,
            first,
            last,
            params,
            flags,
            slots,
            code,
            constants,
            up,
            children,
            debug: DebugData {
                source,
                lines,
                abs,
                locals,
                names,
            },
        })
    }
}

/// Only the host's lua_load and luaL_loadbufferx may promise stable input.
/// A normal fixed load needs no extra pieces or payload copies.
#[cfg(any(test, feature = "c-api", not(feature = "rust-api")))]
pub(crate) struct FixedChunk<'a> {
    first: &'a [u8],
    more: Vec<&'a [u8]>,
    pub(super) size: usize,
    error: Option<ChunkError>,
}

#[cfg(any(test, feature = "c-api", not(feature = "rust-api")))]
impl<'a> FixedChunk<'a> {
    pub(crate) fn new(first: &'a [u8]) -> Self {
        Self::read(first, || &[])
    }

    /// Reader callbacks may move the Lua stack, run a collection, or throw.
    /// Walk the wire format before creating any objects, keeping only slice
    /// descriptors. Stop at the end of the binary without probing for EOF.
    pub(crate) fn read(first: &'a [u8], mut reader: impl FnMut() -> &'a [u8]) -> Self {
        let mut chunk = Self {
            first,
            more: Vec::new(),
            size: first.len(),
            error: None,
        };
        let mut next = || {
            let piece = reader();
            if !piece.is_empty() {
                chunk.size = chunk.size.checked_add(piece.len()).ok_or(OutOfMemory)?;
                chunk.more.try_reserve(1).map_err(|_| OutOfMemory)?;
                chunk.more.push(piece);
            }
            Ok(piece)
        };
        let z = Zio::fixed(first, usize::MAX, &mut next);
        chunk.error = LoadState::start(z, StringCount::default())
            .and_then(|(mut s, n)| {
                let actual = s.scan_function(0)?;
                s.end(n, actual)
            })
            .err();
        chunk
    }

    /// Every supplied piece remains immutable until all resulting closures
    /// and independently retained long strings have been collected.
    pub(super) unsafe fn load(self, l: &mut lua_State) -> Result<TValue, ChunkError> {
        if let Some(error) = self.error {
            return Err(error);
        }
        if !cfg!(target_endian = "little") {
            return Err(Unsupported("instruction format mismatch"));
        }
        let mut pieces = self.more.into_iter();
        let mut next = || Ok(pieces.next().unwrap_or_default());
        let z = Zio::fixed(self.first, self.size, &mut next);
        decode_runtime(l, z)
    }
}

#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) fn scan_reader(fetch: &mut dyn FnMut(usize) -> Option<u8>) {
    // Stop on the first structural error. The normal loader below owns
    // diagnostics and validates the collected bytes before execution.
    if let Ok((mut state, _)) = LoadState::start(Zio::probe(fetch), StringCount::default()) {
        let _ = state.scan_function(0);
    }
}

impl LoadState<'_, StringCount> {
    /// Scalar counts in this pass drive bounded reads, never allocations.
    fn scan_function(&mut self, depth: usize) -> Result<usize, ChunkError> {
        self.prefix(depth)?;
        for _ in 0..self.count(1)? {
            self.constant(&mut ())?;
        }
        let nup = self.up_count()?;
        for _ in 0..nup {
            self.z.array::<3>()?;
        }
        for _ in 0..self.count(14)? {
            self.scan_function(depth + 1)?;
        }
        self.string(&mut ())?;
        self.lines()?;
        self.absolute()?;
        for _ in 0..self.count(4)? {
            self.string(&mut ())?;
            self.z.count()?;
            self.z.count()?;
        }
        for _ in 0..self.name_count(nup)? {
            self.string(&mut ())?;
        }
        Ok(nup)
    }
}

// Host loading shares the wire decoder with the offline reader. Active
// prototypes are roots throughout decoding, including on allocation retry.
// Every linked vector has a valid length and initialized elements on failure.
struct RuntimeStrings {
    anchor: TValue,
    count: i64,
}

impl StringList for RuntimeStrings {
    type Context = lua_State;
    type Item = TValue;
    fn get_string(&self, id: usize) -> Option<TValue> {
        let i = i64::try_from(id).ok()?;
        if i > self.count {
            return None;
        }
        // SAFETY: decode_runtime roots this private table and the index
        // refers to a previously inserted string, never to a new field.
        let v = unsafe { (*self.anchor.table()?).luaH_getint(i) };
        v.string().map(|_| v)
    }
    fn insert(&mut self, l: &mut lua_State, raw: &[u8], fixed: bool) -> Option<TValue> {
        let len = raw.len() - 1;
        let value = if fixed && len > MAXSHORTLEN {
            // SAFETY: string() checked the NUL and FixedChunk::load requires
            // the whole immutable region to remain valid for this lifetime.
            l.try_alloc(|s| unsafe {
                s.luaS_newextlstr(raw.as_ptr(), len, None, std::ptr::null_mut())
            })?
        } else {
            l.api_string(&raw[..len])?
        };
        let i = self.count.checked_add(1)?;
        self.anchor_value(l, TValue::integer(i), value)?;
        self.count = i;
        Some(value)
    }
}

impl RuntimeStrings {
    fn anchor_value(&self, l: &mut lua_State, key: TValue, value: TValue) -> Option<()> {
        // SAFETY: the anchor is rooted on the stack. api_set publishes
        // all operands before a possible emergency collection.
        unsafe { l.api_set(self.anchor.table()?, key, value) }?;
        l.heap.barrier(key);
        l.heap.barrier(value);
        Some(())
    }
}

impl LoadState<'_, RuntimeStrings> {
    fn name(&mut self, l: &mut lua_State) -> Result<TValue, ChunkError> {
        Ok(self.string(l)?.unwrap_or(TValue::NIL))
    }
    fn runtime_function(
        &mut self,
        l: &mut lua_State,
        depth: usize,
        main: Option<usize>,
    ) -> Result<TValue, ChunkError> {
        let Prefix {
            first,
            last,
            params,
            flags,
            slots,
            words,
        } = self.checked_prefix(depth)?;
        let fixed = self.z.is_fixed();
        let flags = if fixed { flags | PF_FIXED } else { flags };
        let obj = l
            .empty_proto(first, last, params, flags, slots)
            .ok_or(OutOfMemory)?;
        // A retry while anchoring can promote both objects before either
        // has its final edges. Keep *both* on the construction chain so
        // can_retry schedules them for the next two minor collections.
        l.fill_proto(obj, |l, p| {
            if let Some(n) = main {
                let f = l.allocate_lclosure(obj, n as u8).ok_or(OutOfMemory)?;
                l.building(f, |l| {
                    self.strings.anchor_value(l, f, f).ok_or(OutOfMemory)?;
                    self.runtime_body(l, p, depth, words, fixed)?;
                    self.end(n, p.data().up.len())?;
                    Ok(f)
                })
            } else {
                self.runtime_body(l, p, depth, words, fixed)?;
                Ok(obj)
            }
        })
    }
    fn runtime_body(
        &mut self,
        l: &mut lua_State,
        p: &mut super::lfunc::FillingProto,
        depth: usize,
        words: &[[u8; 4]],
        fixed: bool,
    ) -> Result<(), ChunkError> {
        p.data().code = if fixed {
            // Instruction is transparent over u32. prefix checked alignment
            // and FixedChunk::load checked native little-endian layout.
            unsafe {
                let code =
                    std::slice::from_raw_parts(words.as_ptr().cast::<Instruction>(), words.len());
                ProtoSlice::fixed(code).ok_or(OutOfMemory)?
            }
        } else {
            let mut code = l
                .proto_vector(words.len(), Instruction(0))
                .ok_or(OutOfMemory)?;
            for (dst, w) in code.iter_mut().zip(words) {
                *dst = Instruction(u32::from_le_bytes(*w))
            }
            code.into()
        };
        #[cfg(any(feature = "c-api", feature = "rust-api"))]
        {
            p.data().cache_leaf();
        }
        p.data().constants = l
            .proto_vector(self.count(1)?, TValue::NIL)
            .ok_or(OutOfMemory)?;
        for i in 0..p.data().constants.len() {
            p.data().constants[i] = match self.constant(l)? {
                Constant::Nil => TValue::NIL,
                Constant::Boolean(b) => TValue::boolean(b),
                Constant::Integer(i) => TValue::integer(i),
                Constant::Float(n) => TValue::float(f64::from_bits(n)),
                Constant::String(_, s) => s,
            }
        }
        p.data().up = l
            .proto_vector(
                self.up_count()?,
                UpDesc {
                    info: [0; 3],
                    name: Default::default(),
                },
            )
            .ok_or(OutOfMemory)?;
        for u in p.data().up.iter_mut() {
            u.info = self.z.array()?;
        }
        p.data().children = l
            .proto_vector(self.count(14)?, ChildProto::default())
            .ok_or(OutOfMemory)?;
        for i in 0..p.data().children.len() {
            p.data().children[i] =
                ChildProto::new(self.runtime_function(l, depth + 1, None)?).ok_or(OutOfMemory)?;
        }
        p.data().source = self.name(l)?.into();
        if fixed {
            p.data().lines = unsafe { ProtoSlice::fixed(self.lines()?).ok_or(OutOfMemory)? };
            p.data().abs = unsafe { ProtoSlice::fixed(self.absolute()?).ok_or(OutOfMemory)? };
        } else {
            p.data().lines = l.copy_items(self.lines()?).ok_or(OutOfMemory)?.into();
            p.data().abs = l.copy_items(self.absolute()?).ok_or(OutOfMemory)?.into();
        }
        p.data().locals = l
            .proto_vector(
                self.count(4)?,
                Local {
                    name: Default::default(),
                    start: 0,
                    end: 0,
                },
            )
            .ok_or(OutOfMemory)?;
        for i in 0..p.data().locals.len() {
            let name = self.name(l)?.into();
            let local = &mut p.data().locals[i];
            local.name = name;
            local.start = self.z.count()? as u32;
            local.end = self.z.count()? as u32;
        }
        if self.name_count(p.data().up.len())? != 0 {
            for i in 0..p.data().up.len() {
                p.data().up[i].name = self.name(l)?.into();
            }
        }
        Ok(())
    }
}

pub(super) fn load_runtime(l: &mut lua_State, bytes: &[u8]) -> Result<TValue, ChunkError> {
    decode_runtime(l, Zio::new(bytes))
}

fn decode_runtime(l: &mut lua_State, z: Zio<'_>) -> Result<TValue, ChunkError> {
    if !l.reserve(4) {
        return Err(OutOfMemory);
    }
    let anchor = l.create_table::<true>(0, 0).ok_or(OutOfMemory)?;
    let top = l.top;
    l.push(anchor);
    let result = (|| {
        let strings = RuntimeStrings { anchor, count: 0 };
        let (mut s, n) = LoadState::start(z, strings)?;
        s.runtime_function(l, 0, Some(n))
    })();
    l.top = top;
    l.init_lclosure(result?, None).ok_or(OutOfMemory)
}

impl BinaryChunk {
    /// Structural decoding of trusted Lua 5.5.1 compiler output. Successful
    /// decoding is not validation of control flow or permission to execute.
    pub fn decode(bytes: &[u8]) -> Result<Self, ChunkError> {
        let (mut s, n) = LoadState::start(Zio::new(bytes), Vec::new())?;
        let p = s.loadFunction(0)?;
        s.end(n, p.up.len())?;
        // Offline round trips require an exact, single-chunk input.
        if !s.z.done() {
            return Err(Invalid(s.z.pos, "trailing bytes"));
        }
        Ok(Self(p))
    }
    pub fn opcode_counts(&self) -> [u64; 85] {
        fn count(p: &Proto, c: &mut [u64; 85]) {
            for i in &p.code {
                c[usize::from(i.op())] += 1
            }
            for child in &p.children {
                count(child, c)
            }
        }
        let mut counts = [0; 85];
        count(&self.0, &mut counts);
        counts
    }
}

pub fn luaU_undump(bytes: &[u8]) -> Result<Proto, ChunkError> {
    let p = BinaryChunk::decode(bytes)?.0;
    if p.first != 0
        || p.last != 0
        || p.params != 0
        || p.flags != 1
        || !p.children.is_empty()
        || p.up != [[1, 0, 0]]
    {
        return Err(Unsupported("expected a single vararg main"));
    }
    validate(&p)?;
    Ok(p)
}

fn validate(p: &Proto) -> Result<(), ChunkError> {
    if p.code.first().is_none_or(|i| i.op() != OP_VARARGPREP) {
        return Err(InvalidOperand(0));
    }
    let slots = usize::from(p.slots);
    for (pc, &i) in p.code.iter().enumerate() {
        if i.a() >= slots && !(i.op() == OP_RETURN && i.b() == 1) {
            return Err(InvalidOperand(pc));
        }
        match i.op() {
            OP_VARARGPREP if pc == 0 && i.a() == 0 => {}
            OP_LOADI => {}
            OP_LOADK if i.bx() < p.constants.len() => {}
            OP_ADD if i.b() < slots && i.c() < slots => {
                if !p.code.get(pc + 1).is_some_and(|m| {
                    m.op() == OP_MMBIN && m.a() == i.b() && m.b() == i.c() && m.c() == 6
                }) {
                    return Err(InvalidOperand(pc));
                }
            }
            OP_MMBIN if pc > 0 && p.code[pc - 1].op() == OP_ADD => {}
            OP_FORPREP if i.a() + 2 < slots => {
                let end = pc + 1 + i.bx();
                if !p
                    .code
                    .get(end)
                    .is_some_and(|m| m.op() == OP_FORLOOP && m.a() == i.a() && m.bx() == i.bx() + 1)
                {
                    return Err(InvalidOperand(pc));
                }
            }
            OP_FORLOOP if i.a() + 2 < slots && i.bx() > 0 && pc >= i.bx() => {
                let prep = p.code[pc - i.bx()];
                if prep.op() != OP_FORPREP || prep.a() != i.a() || prep.bx() + 1 != i.bx() {
                    return Err(InvalidOperand(pc));
                }
            }
            OP_RETURN if matches!(i.b(), 1 | 2) && i.0 & (1 << 15) == 0 => {}
            op => return Err(Opcode { pc, op }),
        }
    }
    Ok(())
}
