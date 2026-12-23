use super::{lmem::Allocator, lstate::lua_State};
use crate::{
    defs::lobject::{GCObject, TValue},
    ffi::lua::*,
};
use std::{
    ffi::c_void,
    ptr::{self, null_mut},
};

pub(crate) const MAXSHORTLEN: usize = 40;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Storage {
    Short,
    Long,
    Borrowed,
    Owned,
}

// lobject.h TString: extra is the long-string hash flag, shrlen is
// nonnegative for short strings or an external-storage discriminator.
#[repr(C)]
struct StringHeader {
    next: *mut GCObject,
    tt: u8,
    marked: u8,
    extra: std::cell::Cell<u8>,
    shrlen: i8,
    hash: std::cell::Cell<u32>,
}
impl StringHeader {
    fn new_string(kind: Storage, hash: u32, len: usize) -> Self {
        let shrlen = match kind {
            Storage::Short => i8::try_from(len).expect("short string length"),
            Storage::Long => -1,
            Storage::Borrowed => -2,
            Storage::Owned => -3,
        };
        Self {
            next: null_mut(),
            tt: if shrlen >= 0 {
                LUA_VSHRSTR
            } else {
                LUA_VLNGSTR
            },
            marked: 0,
            extra: 0.into(),
            shrlen,
            hash: hash.into(),
        }
    }
    fn storage(&self) -> Storage {
        match self.shrlen {
            -1 => Storage::Long,
            -2 => Storage::Borrowed,
            -3 => Storage::Owned,
            _ => Storage::Short,
        }
    }
    fn short_len(&self) -> usize {
        self.shrlen as usize
    }
    fn hashed(&self) -> bool {
        self.shrlen >= 0 || self.extra.get() != 0
    }
    fn string_hash(&self) -> u32 {
        self.hash.get()
    }
    fn cache_hash(&self, hash: u32) {
        self.hash.set(hash);
        self.extra.set(1)
    }
}

// Only the collector prefix is common to all string layouts. Short
// strings store bytes immediately after their intern link. No length or
// data pointer needs to be allocated for them.
#[repr(C)]
pub(crate) struct TString {
    gc: StringHeader,
}
#[repr(C)]
struct ShortString {
    base: TString,
    hnext: *mut ShortString,
}
#[repr(C)]
struct LongString {
    base: TString,
    len: usize,
    data: *const u8,
}
#[repr(C)]
struct OwnedString {
    base: LongString,
    release: lua_Alloc,
    ud: *mut c_void,
}

// lvm.c checks against MAX_SIZE minus the full C TString, including
// the two external ownership fields. A trailing NUL still has to fit.
pub(super) const CONCAT_LIMIT: usize = (i64::MAX as usize) - size_of::<OwnedString>();

const _: () = assert!(MAXSHORTLEN < 64);
#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(size_of::<ShortString>() == 24);
    assert!(size_of::<LongString>() == 32);
    assert!(size_of::<OwnedString>() == 48);
};

/// Borrowed bytes of a rooted string. Keep the original allocation pointer
/// for C callers that may read the terminator following the last byte.
#[derive(Copy, Clone)]
pub(crate) struct StringView<'a> {
    data: *const u8,
    len: usize,
    lifetime: std::marker::PhantomData<&'a [u8]>,
}
impl<'a> StringView<'a> {
    #[inline]
    pub(crate) fn len(self) -> usize {
        self.len
    }
    #[inline]
    pub(crate) fn as_ptr(self) -> *const u8 {
        self.data
    }
    #[inline]
    pub(crate) fn as_bytes(self) -> &'a [u8] {
        // SAFETY: view requires all len bytes to be valid for 'a.
        unsafe { std::slice::from_raw_parts(self.data, self.len) }
    }
}

/// # Safety
/// p must be the original pointer to a live initialized string allocation.
/// Its immutable trailing-NUL data must remain valid for the entire borrow.
/// In particular, retain a root or finish reading before a callback or GC.
#[inline]
pub(crate) unsafe fn view<'a>(p: *const TString) -> StringView<'a> {
    // SAFETY: p is a live string with an immutable tag.
    unsafe { tagged_view(p, (*p).gc.tt == LUA_VSHRSTR) }
}

// As for view, with the storage tag already known from the stack slot.
// Compute inline addresses from p, never from a narrower &TString.
#[inline]
unsafe fn tagged_view<'a>(p: *const TString, short: bool) -> StringView<'a> {
    let (data, len) = unsafe {
        if short {
            (
                p.cast::<u8>().add(size_of::<ShortString>()),
                (*p).gc.short_len(),
            )
        } else {
            let long = p.cast::<LongString>();
            ((*long).data, (*long).len)
        }
    };
    StringView {
        data,
        len,
        lifetime: std::marker::PhantomData,
    }
}

// luaX_init runs once after luaT_init. The environment name and lexer
// tokens are distinct from the already fixed strings and each other.
pub(super) unsafe fn init_reserved(l: *mut lua_State) -> Option<()> {
    unsafe {
        let env = (*l).luaS_newlstr(b"_ENV")?;
        super::lgc::fix(l, env.value.gc);
        for (index, word) in super::llex::RESERVED_WORDS.iter().enumerate() {
            let value = (*l).luaS_newlstr(word)?;
            super::lgc::fix(l, value.value.gc);
            let token = &*value.string()?;
            debug_assert!(matches!(token.gc.storage(), Storage::Short));
            token.gc.extra.set(u8::try_from(index + 1).ok()?);
        }
        Some(())
    }
}

impl TString {
    #[inline]
    pub(super) fn short_hash(&self) -> u32 {
        debug_assert!(matches!(self.gc.storage(), Storage::Short));
        self.gc.string_hash()
    }

    // Long strings, including external strings shorter than MAXSHORTLEN,
    // start with the seed. Every possible hash, including zero, is valid.
    #[inline]
    pub(super) unsafe fn key_hash(p: *const Self) -> u32 {
        // SAFETY: table operations pass a live, rooted key.
        unsafe {
            let gc = &(*p).gc;
            if !gc.hashed() {
                gc.cache_hash(luaS_hash(view(p).as_bytes(), gc.string_hash()));
            }
            gc.string_hash()
        }
    }
}

impl StringView<'_> {
    pub(super) fn collate(self, rhs: Self) -> std::cmp::Ordering {
        use std::{cmp::Ordering, ffi::CStr, ffi::c_char};
        unsafe extern "C" {
            fn strcoll(a: *const c_char, b: *const c_char) -> std::ffi::c_int;
        }
        if self.data == rhs.data && self.len == rhs.len {
            return Ordering::Equal;
        }
        let (mut i, mut j) = (0, 0);
        loop {
            // Owned and external strings both have a final NUL. Let libc
            // use the host's current collation, including changes outside
            // Lua. Only equal segments need to be scanned for embedded NULs.
            unsafe {
                let a = self.data.add(i).cast();
                let b = rhs.data.add(j).cast();
                let cmp = strcoll(a, b);
                if cmp != 0 {
                    return cmp.cmp(&0);
                }
                // Collation-equivalent segments can have different lengths.
                i += CStr::from_ptr(a).to_bytes().len();
                j += CStr::from_ptr(b).to_bytes().len();
            }
            if i == self.len || j == rhs.len {
                return (self.len - i).cmp(&(rhs.len - j));
            }
            i += 1;
            j += 1;
        }
    }
}

/// The interning chains are weak. Sweeping unlinks a short string before
/// returning its header to the host allocator.
pub(crate) struct StringTable {
    hash: *mut *mut ShortString,
    capacity: usize,
    used: usize,
    pub cache: [[*mut TString; 2]; 53],
}

pub(crate) fn luaS_hash(bytes: &[u8], seed: u32) -> u32 {
    let mut h = seed ^ bytes.len() as u32;
    for &b in bytes.iter().rev() {
        h ^= (h << 5).wrapping_add(h >> 2).wrapping_add(u32::from(b));
    }
    h
}

impl StringTable {
    pub fn new() -> Self {
        Self {
            hash: null_mut(),
            capacity: 0,
            used: 0,
            cache: [[null_mut(); 2]; 53],
        }
    }
    fn grow(&mut self, alloc: Allocator) -> Option<()> {
        let old = self.capacity;
        let n = old.checked_mul(2)?.max(128);
        // SAFETY: the allocator preserves the old bucket prefix even
        // when the address changes. Failure leaves the original intact.
        unsafe {
            let dest = alloc.resize(self.hash, old, n);
            if dest.is_null() {
                return None;
            }
            self.hash = dest;
            self.capacity = n;
            self.split(old);
        }
        Some(())
    }

    // Doubling a power-of-two hash only splits bucket i between i and
    // i+old. Neither destination can be an unvisited old bucket. This also
    // restores the original partition if the host declines a shrink.
    unsafe fn split(&mut self, old: usize) {
        debug_assert!(old == 0 || self.capacity == 2 * old);
        // SAFETY: only the first old entries are initially populated.
        // Read each chain before relinking it into initialized buckets.
        unsafe {
            self.hash.add(old).write_bytes(0, self.capacity - old);
            for i in 0..old {
                let low = self.hash.add(i);
                let mut p = low.replace(null_mut());
                while !p.is_null() {
                    let next = (*p).hnext;
                    let slot = self
                        .hash
                        .add((*p).base.short_hash() as usize & (self.capacity - 1));
                    (*p).hnext = *slot;
                    *slot = p;
                    p = next;
                }
            }
        }
    }

    pub(super) fn trim(&mut self, alloc: Allocator) {
        if self.capacity <= 128 || self.used >= self.capacity / 4 {
            return;
        }
        let n = self.capacity / 2;
        // SAFETY: evacuate the upper half before giving the host a chance
        // to discard it. Each former high bucket maps to its low partner.
        unsafe {
            for i in 0..n {
                let low = self.hash.add(i);
                let mut p = *low.add(n);
                while !p.is_null() {
                    let next = (*p).hnext;
                    (*p).hnext = *low;
                    *low = p;
                    p = next;
                }
            }
            let dest = alloc.resize(self.hash, self.capacity, n);
            if dest.is_null() {
                self.split(n);
            } else {
                self.hash = dest;
                self.capacity = n;
            }
        }
    }
    pub fn close(&mut self, alloc: Allocator) {
        if self.capacity != 0 {
            unsafe { alloc.resize(self.hash, self.capacity, 0) };
        }
        self.hash = null_mut();
        self.capacity = 0;
    }
    fn find(&self, hash: u32, bytes: &[u8]) -> Option<TValue> {
        if self.capacity == 0 {
            return None;
        }
        unsafe {
            let mut p = *self.hash.add(hash as usize & (self.capacity - 1));
            while !p.is_null() {
                if (*p).base.short_hash() == hash
                    && (*p).base.gc.short_len() == bytes.len()
                    && tagged_view(p.cast(), true).as_bytes() == bytes
                {
                    return Some(TValue::object(p.cast()));
                }
                p = (*p).hnext;
            }
        }
        None
    }
    unsafe fn insert(&mut self, p: *mut ShortString) {
        unsafe {
            let slot = self
                .hash
                .add((*p).base.short_hash() as usize & (self.capacity - 1));
            (*p).hnext = *slot;
            *slot = p;
        }
        self.used += 1;
    }
    unsafe fn remove(&mut self, p: *mut ShortString) {
        unsafe {
            let mut slot = self
                .hash
                .add((*p).base.short_hash() as usize & (self.capacity - 1));
            while *slot != p {
                slot = &raw mut (**slot).hnext
            }
            *slot = (*p).hnext;
        }
        self.used -= 1;
    }
}

impl lua_State {
    /// Borrow a string only through a live API index. Do not retain the
    /// reference across a callback, stack change or shared-heap collection.
    #[inline]
    pub(crate) fn string_at(&self, idx: i32) -> Option<StringView<'_>> {
        self.value_with_string(idx)?.1
    }

    /// Only a stack index can take this short path. Pseudo-indices such
    /// as the registry and closure upvalues still use value_with_string.
    #[inline]
    pub(crate) fn stack_string(&self, idx: i32) -> Option<StringView<'_>> {
        let value = self.stack_value(idx)?;
        // SAFETY: a live stack slot roots the tagged string for this
        // borrow. No callback or mutation may occur while reading it.
        unsafe { value.string_view() }
    }

    #[inline]
    pub(crate) fn value_with_string(&self, idx: i32) -> Option<(TValue, Option<StringView<'_>>)> {
        let value = self.value(idx)?;
        // SAFETY: value() resolves a live stack slot, registry or upvalue.
        // The tag identifies a rooted TString. Tie the borrow to the state,
        // never to a copied TValue (which is not a GC root).
        Some((value, unsafe { value.string_view() }))
    }

    // Inline data begins after the complete header for its storage kind.
    // The caller must fill the bytes and link the object before a GC point.
    fn inline_string(&self, len: usize, hash: u32) -> Option<(*mut TString, *mut u8)> {
        let (storage, kind, header) = if len <= MAXSHORTLEN {
            (Storage::Short, LUA_VSHRSTR, size_of::<ShortString>())
        } else {
            (Storage::Long, LUA_VLNGSTR, size_of::<LongString>())
        };
        let size = header.checked_add(len)?.checked_add(1)?;
        unsafe {
            let p = self.allocator().object::<TString>(kind, size);
            if p.is_null() {
                return None;
            }
            let data = p.cast::<u8>().add(header);
            data.add(len).write(0);
            let base = TString {
                gc: StringHeader::new_string(storage, hash, len),
            };
            if storage == Storage::Short {
                p.cast::<ShortString>().write(ShortString {
                    base,
                    hnext: null_mut(),
                });
            } else {
                p.cast::<LongString>().write(LongString { base, len, data });
            }
            Some((p, data))
        }
    }

    pub fn luaS_newlstr(&mut self, bytes: &[u8]) -> Option<TValue> {
        self.new_string::<false>(bytes)
    }

    /// For an operation at a GC-safe point. The source bytes and all
    /// live values must remain valid during either emergency collection.
    pub(crate) fn api_string(&mut self, bytes: &[u8]) -> Option<TValue> {
        self.new_string::<true>(bytes)
    }

    pub(super) fn existing_short_key(&self, bytes: &[u8]) -> Option<TValue> {
        // Lookup only. The caller uses the identity as a key without allocating.
        unsafe { (*self.global).strings.find(luaS_hash(bytes, self.seed()), bytes) }
    }
    fn strings(&mut self) -> &mut StringTable {
        unsafe { &mut (*self.global).strings }
    }
    fn lookup_short(&mut self, hash: u32, bytes: &[u8]) -> Option<TValue> {
        let found = self.strings().find(hash, bytes);
        #[cfg(feature = "vm-profile")]
        if found.is_none() {
            count_vm!(InternMiss);
        }
        let v = found?;
        count_vm!(InternHit);
        unsafe {
            let o = v.value.gc;
            let white = (*self.global).currentwhite;
            if (*o).marked & (white ^ (3 << 3)) != 0 {
                (*o).marked ^= 3 << 3;
            }
        }
        Some(v)
    }

    fn new_string<const RECOVER: bool>(&mut self, bytes: &[u8]) -> Option<TValue> {
        let short = bytes.len() <= MAXSHORTLEN;
        let hash = if short {
            let hash = luaS_hash(bytes, self.seed());
            if let Some(v) = self.lookup_short(hash, bytes) {
                return Some(v);
            }
            if self.strings().used >= self.strings().capacity {
                if RECOVER && self.strings().capacity != 0 {
                    // Retry this resize even if sweep prunes the chains.
                    // luaS_resize tolerates a second refusal: the existing
                    // buckets still accept a new string, even beyond 100%.
                    let _ = self.try_alloc(|s| {
                        let alloc = s.allocator();
                        s.strings().grow(alloc)
                    });
                } else {
                    let alloc = self.allocator();
                    self.strings().grow(alloc)?;
                }
            }
            hash
        } else {
            self.seed()
        };
        let (p, dst) = if RECOVER {
            self.try_alloc(|s| s.inline_string(bytes.len(), hash))
        } else {
            self.inline_string(bytes.len(), hash)
        }?;
        unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
            if short {
                self.strings().insert(p.cast())
            }
            Some(self.link(p.cast()))
        }
    }

    /// All source strings are rooted stack values. A long result is
    /// assembled directly into its final host allocation. Reload the
    /// rooted strings after a possible emergency collection on retry.
    pub(super) fn luaS_join(&mut self, start: usize, end: usize, len: usize) -> Option<TValue> {
        let mut short = [0u8; MAXSHORTLEN];
        let (p, dst) = if len <= MAXSHORTLEN {
            (null_mut(), short.as_mut_ptr())
        } else {
            self.try_alloc(|s| s.inline_string(len, s.seed()))?
        };
        unsafe {
            let mut offset = 0;
            for slot in self.live_slots(start, end) {
                let st = slot.get().string_view().unwrap();
                let n = st.len;
                assert!(n <= len - offset);
                ptr::copy_nonoverlapping(st.data, dst.add(offset), n);
                offset += n;
            }
            assert_eq!(offset, len);
            if p.is_null() {
                return self.api_string(&short[..len]);
            }
            Some(self.link(p.cast()))
        }
    }

    /// A failed header request leaves ownership with the caller, so an
    /// emergency collection may retry without losing the input buffer.
    pub(super) unsafe fn luaS_extheader(
        &mut self,
        data: *const u8,
        len: usize,
        owner: Option<lua_Alloc>,
        ud: *mut c_void,
    ) -> Option<TValue> {
        unsafe {
            let (storage, size) = if owner.is_some() {
                (Storage::Owned, size_of::<OwnedString>())
            } else {
                (Storage::Borrowed, size_of::<LongString>())
            };
            let p = self.allocator().object::<TString>(LUA_VLNGSTR, size);
            if p.is_null() {
                return None;
            }
            let base = TString {
                gc: StringHeader::new_string(storage, self.seed(), len),
            };
            p.cast::<LongString>().write(LongString { base, len, data });
            if let Some(release) = owner {
                let owned = p.cast::<OwnedString>();
                (*owned).release = release;
                (*owned).ud = ud;
            }
            Some(self.link(p.cast()))
        }
    }

    /// The host promises a stable, NUL-terminated buffer of len+1 bytes.
    /// Ownership transfers even when allocating the header fails.
    pub unsafe fn luaS_newextlstr(
        &mut self,
        data: *const u8,
        len: usize,
        owner: Option<lua_Alloc>,
        ud: *mut c_void,
    ) -> Option<TValue> {
        let value = unsafe { self.luaS_extheader(data, len, owner, ud) };
        if value.is_none()
            && let Some(release) = owner
        {
            unsafe { release(ud, data.cast_mut().cast(), len + 1, 0) };
        }
        value
    }
}

// SAFETY: p must identify a live string, including its selected tail.
pub(super) unsafe fn string_bytes(p: *mut TString) -> usize {
    unsafe {
        match (*p).gc.storage() {
            Storage::Short => size_of::<ShortString>() + (*p).gc.short_len() + 1,
            Storage::Long => size_of::<LongString>() + (*p.cast::<LongString>()).len + 1,
            Storage::Borrowed => size_of::<LongString>(),
            Storage::Owned => size_of::<OwnedString>(),
        }
    }
}

pub(crate) unsafe fn free_string(alloc: Allocator, table: &mut StringTable, p: *mut TString) {
    unsafe {
        let size = string_bytes(p);
        match (*p).gc.storage() {
            Storage::Short => table.remove(p.cast()),
            Storage::Long | Storage::Borrowed => (),
            Storage::Owned => {
                let owned = p.cast::<OwnedString>();
                ((*owned).release)(
                    (*owned).ud,
                    (*owned).base.data.cast_mut().cast(),
                    (*owned).base.len + 1,
                    0,
                );
            }
        }
        alloc.resize(p.cast::<u8>(), size, 0);
    }
}

impl TValue {
    /// # Safety
    /// A string value must stay rooted for the whole borrow. The copied
    /// TValue is not itself a root. See view for the lifetime requirements.
    #[inline]
    pub(super) unsafe fn string_view<'a>(self) -> Option<StringView<'a>> {
        let short = self.tt == (LUA_VSHRSTR | 64);
        if !short && self.tt != (LUA_VLNGSTR | 64) {
            return None;
        }
        // SAFETY: either exact tag implies a live TString pointer.
        Some(unsafe { tagged_view(self.value.p.cast(), short) })
    }

    pub fn string(self) -> Option<*mut TString> {
        if self.tt & 15 != LUA_TSTRING {
            return None;
        }
        self.gc_object().map(|p| p.cast())
    }
}

impl lua_State {
    /// Cache only NUL-terminated API strings. The incoming C pointer selects
    /// a row but is never retained; equal addresses may hold different data.
    /// The caller must be at a GC-safe point on a cache miss.
    #[cfg(any(feature = "c-api", not(feature = "rust-api")))]
    pub unsafe fn luaS_new(&mut self, p: *const std::ffi::c_char) -> Option<TValue> {
        unsafe extern "C" {
            fn strcmp(a: *const std::ffi::c_char, b: *const std::ffi::c_char) -> i32;
        }
        let row = (p.addr() as u32 as usize) % self.strings().cache.len();
        unsafe {
            for cached in self.strings().cache[row] {
                if !cached.is_null() && strcmp(p, view(cached).data.cast()) == 0 {
                    return Some(TValue::object(cached.cast()));
                }
            }
            self.fill_string_cache(row, p)
        }
    }

    #[inline(never)]
    #[cfg(any(feature = "c-api", not(feature = "rust-api")))]
    unsafe fn fill_string_cache(
        &mut self,
        row: usize,
        p: *const std::ffi::c_char,
    ) -> Option<TValue> {
        unsafe {
            // luaS_new shifts before the allocation, including on failure.
            let prior = self.strings().cache[row][0];
            self.strings().cache[row][1] = prior;
            let v = self.api_string(std::ffi::CStr::from_ptr(p).to_bytes())?;
            self.strings().cache[row][0] = v.string()?;
            Some(v)
        }
    }
}

// Test-only analogue of T.querystr with no bucket access or allocation.
#[cfg(feature = "stack-probe")]
#[cfg_attr(any(feature = "c-api", not(feature = "rust-api")), unsafe(no_mangle))]
unsafe extern "C" fn rs_test_querystr(l: *const lua_State, capacity: bool) -> usize {
    // SAFETY: the probe runs synchronously inside the owning state's callback.
    let strings = unsafe { &(*(*l).global).strings };
    if capacity {
        strings.capacity
    } else {
        strings.used
    }
}

#[cfg(test)]
mod header_tests {
    use super::*;
    #[test]
    fn short_lengths_use_only_the_non_graph_bits() {
        for n in 0..=MAXSHORTLEN {
            let mut h = StringHeader::new_string(Storage::Short, 17, n);
            for mark in 0..=255 {
                h.marked = mark;
                assert_eq!(h.short_len(), n);
                assert!(h.storage() == Storage::Short && h.hashed());
                assert_eq!(h.string_hash(), 17);
            }
        }
    }
    #[test]
    fn string_ownership_and_hash_survive_gc_reset() {
        use Storage::*;
        assert_eq!(size_of::<StringHeader>(), 16);
        for kind in [Short, Long, Borrowed, Owned] {
            let mut h = StringHeader::new_string(kind, u32::MAX, 39);
            assert_eq!(h.hashed(), kind == Short);
            if kind != Short {
                h.cache_hash(0);
            }
            for mark in [0x24, 0x08, 0x10, 0] {
                h.marked = mark;
                assert!(h.storage() == kind && h.hashed());
                assert_eq!(h.string_hash(), if kind == Short { u32::MAX } else { 0 });
            }
        }
    }
}
