use super::{lgc::Heap, lmem::Allocator, lstate::lua_State};
use crate::core::string_view;
use crate::{
    defs::lobject::{GCObject, TValue, Value},
    ffi::lua::*,
};
use std::{cell::Cell, ffi::c_void, ptr::null_mut};

// Preserve the low seven tag bits when deleting a key. A traversal can
// resume after deleting its current entry without keeping the key alive.
const DEAD: u8 = 1 << 7;
// Like LUA_TDEADKEY, this tag retains an address for next, never for
// insertion. No live collectable value can have the base type nil.
const COLLECTED_KEY: u8 = DEAD | 64;
#[derive(Copy, Clone)]
#[repr(C)]
struct Node {
    value: Value,
    tt: u8,
    keytt: u8,
    link: u32,
    key: Value,
}
impl Node {
    fn key(self) -> TValue {
        TValue {
            value: self.key,
            tt: self.keytt,
        }
    }
    fn val(self) -> TValue {
        TValue {
            value: self.value,
            tt: self.tt,
        }
    }
    // A deleted key keeps its original tag until GC visits this table.
    // traverse clears every such tag before sweeping its referent. Old
    // tables with young keys are remembered on insertion. Weak removals
    // skip the pending state entirely and go straight to COLLECTED_KEY.
    fn pending_key(self) -> Option<TValue> {
        if self.keytt & DEAD == 0 || self.keytt == COLLECTED_KEY {
            return None;
        }
        Some(TValue {
            value: self.key,
            tt: self.keytt & !DEAD,
        })
    }

    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    fn deleted_matches(self, key: TValue) -> bool {
        if self.keytt == COLLECTED_KEY {
            // SAFETY: both fields held object pointers. No dereference
            // even if the allocator has since reused this address.
            return Self::collectable_key(key.tt) && unsafe { self.key.p == key.value.p };
        }
        // next requires the actual integer key, even for an exactly
        // representable float. Only string storage variants can differ.
        self.pending_key().is_some_and(|old| {
            (old.tt == key.tt || key.tt & 15 == LUA_TSTRING) && old.raw_equal(key)
        })
    }

    fn collectable_key(tag: u8) -> bool {
        tag & 64 != 0 || tag & !DEAD == LUA_TTHREAD
    }
    fn live(self) -> bool {
        self.keytt != LUA_TNIL && self.keytt & DEAD == 0
    }
}
const _: () = assert!(size_of::<Node>() == 24);

/// Dense integer keys use payloads, a length hint, then byte tags.
/// Sparse and noninteger keys share a power-of-two chained map.
#[repr(C)]
pub(crate) struct Table {
    gc: GCObject,
    pub gray: *mut GCObject,
    metatable: *mut Table,
    array: *mut Value,
    nodes: *mut Node,
}

impl TValue {
    #[inline]
    pub(super) fn table_or_nil(p: *mut Table) -> Self {
        if p.is_null() {
            Self::NIL
        } else {
            Self {
                tt: LUA_TTABLE | 64,
                value: Value { p: p.cast() },
            }
        }
    }

    pub fn table(self) -> Option<*mut Table> {
        if self.tt == (LUA_TTABLE | 64) {
            Some(unsafe { self.value.p.cast() })
        } else {
            None
        }
    }
    fn array_index(self) -> Option<usize> {
        let n = self.as_integer()?;
        if n > 0 { Some(n as usize - 1) } else { None }
    }
    #[inline]
    fn string_key_hash(self) -> u32 {
        let p = self.string().expect("string key");
        // SAFETY: live string keys remain rooted during a table lookup.
        unsafe { super::lstring::TString::key_hash(p) }
    }
    pub fn raw_equal(self, rhs: Self) -> bool {
        if self.tt == LUA_VNUMFLT || rhs.tt == LUA_VNUMFLT {
            return match (self.tt, rhs.tt) {
                (LUA_VNUMFLT, LUA_VNUMFLT) => self.number() == rhs.number(),
                (LUA_VNUMFLT, LUA_TNUMBER) | (LUA_TNUMBER, LUA_VNUMFLT) => {
                    self.to_integer() == rhs.to_integer()
                }
                _ => false,
            };
        }
        if let (Some(a), Some(b)) = (self.string(), rhs.string()) {
            // Only short strings intern by content. A short external buffer
            // is tagged long and must still compare by bytes.
            return a == b
                || ((self.tt != (LUA_VSHRSTR | 64) || rhs.tt != (LUA_VSHRSTR | 64))
                    && unsafe { string_view(a).as_bytes() == string_view(b).as_bytes() });
        }
        if self.tt != rhs.tt {
            return false;
        }
        unsafe {
            match self.tt {
                LUA_TNUMBER => self.value.i == rhs.value.i,
                LUA_VLCF => std::ptr::fn_addr_eq(self.value.f, rhs.value.f),
                _ if self.tt & 64 != 0 || matches!(self.tt, LUA_TLIGHTUSERDATA | LUA_TTHREAD) => {
                    self.value.p == rhs.value.p
                }
                _ => true,
            }
        }
    }
}

impl Table {
    #[inline]
    fn asize(&self) -> usize {
        self.gc.table_array_size() as usize
    }
    #[inline]
    fn capacity(&self) -> usize {
        self.gc.table_hash_size()
    }
    #[inline]
    pub(super) fn has_metatable(&self) -> bool {
        !self.metatable.is_null()
    }

    // A table metatable is always another table or nil. Only materialize
    // the redundant TValue tag when a caller actually consumes that value.
    #[inline]
    fn metatable(&self) -> TValue {
        TValue::table_or_nil(self.metatable)
    }

    pub(super) fn trace_slots(&self) -> usize {
        self.asize() + 2 * self.capacity().max(1)
    }
    fn empty() -> Self {
        Self {
            gc: GCObject::new(LUA_TTABLE),
            gray: null_mut(),
            metatable: null_mut(),
            array: null_mut(),
            nodes: null_mut(),
        }
    }
    #[inline]
    pub(super) fn gc_bytes(&self) -> usize {
        size_of::<Self>() + Self::array_bytes(self.asize()) + Self::hash_bytes(self.capacity())
    }
    fn array_bytes(n: usize) -> usize {
        if n == 0 {
            0
        } else {
            n * (size_of::<Value>() + 1) + size_of::<u32>()
        }
    }

    #[inline]
    fn array_hint(&self) -> &Cell<u32> {
        debug_assert_ne!(self.asize(), 0);
        // SAFETY: every nonempty array owns an initialized, aligned u32
        // between its payloads and tags. No resize during this borrow.
        unsafe { &*self.array.add(self.asize()).cast::<Cell<u32>>() }
    }
    #[inline]
    fn tags_ptr(&self) -> *mut u8 {
        debug_assert_ne!(self.asize(), 0);
        // SAFETY: resize_array reserves this tag suffix after the hint.
        unsafe { self.array.add(self.asize()).cast::<u32>().add(1).cast() }
    }

    fn array_tags(&self) -> &[u8] {
        if self.asize() == 0 {
            return &[];
        }
        // SAFETY: resize_array initializes one tag per value immediately
        // after the hint. A shared borrow prevents resizing this array.
        unsafe { std::slice::from_raw_parts(self.tags_ptr(), self.asize()) }
    }

    /// Guard a read-only numeric loop. The returned slice cannot outlive
    /// the shared table borrow. No callbacks or table mutations are allowed.
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    pub fn integer_span(&self, lo: i64, hi: i64) -> Option<&[i64]> {
        const _: () = assert!(
            size_of::<Value>() == size_of::<i64>() && align_of::<Value>() >= align_of::<i64>()
        );
        if lo < 1 || hi < lo || hi > self.asize() as i64 {
            return None;
        }
        let start = lo as usize - 1;
        let n = hi as usize - start;
        let (blocks, tail) = self.array_tags()[start..start + n].as_chunks::<8>();
        if blocks.iter().any(|tags| tags != &[LUA_TNUMBER; 8])
            || tail.iter().any(|&tag| tag != LUA_TNUMBER)
        {
            return None;
        }
        // SAFETY: the bounds and every integer tag have been checked.
        // The table is shared and cannot resize during this borrow.
        unsafe {
            Some(std::slice::from_raw_parts(
                self.array.add(start).cast::<i64>(),
                n,
            ))
        }
    }
    fn array_get(&self, i: usize) -> TValue {
        debug_assert!(i < self.asize());
        unsafe {
            let tt = *self.tags_ptr().add(i);
            TValue {
                tt,
                value: *self.array.add(i),
            }
        }
    }
    fn array_put(&mut self, i: usize, v: TValue) {
        debug_assert!(i < self.asize());
        unsafe {
            self.array.add(i).write(v.value);
            self.tags_ptr().add(i).write(v.tt);
        }
    }
    // An empty array and exactly one hash slot have already been
    // allocated. A retry while interning the name may have promoted the
    // table, so keep both barriers even during initialization.
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[inline(always)]
    pub(super) fn init_varargs(&mut self, s: &mut lua_State, first: usize, key: TValue) {
        assert_eq!(self.capacity(), 1);
        assert!(!self.node(0).live());
        let count = TValue::integer(self.asize() as i64);
        // For this new table the hash part has a single vacant home.
        assert!(self.insert_short_home(s.alloc, key, count));
        s.heap.barrier(key);
        for i in (0..self.asize()).rev() {
            let v = s.slot(first + i);
            if v.tt != LUA_TNIL {
                self.array_put(i, v);
                if v.gc_object().is_some() {
                    self.remember(s.alloc, TValue::NIL, v);
                    s.heap.barrier(v);
                }
            }
        }
    }

    #[inline]
    pub(super) fn resize_array(&mut self, alloc: Allocator, n: usize) -> Option<()> {
        if n <= self.asize() {
            return Some(());
        }
        if n > 1usize << 31
            || n > (isize::MAX as usize - size_of::<u32>()) / (size_of::<Value>() + 1)
        {
            return None;
        }
        // Lua requests a fresh block even for a grow. The old array must
        // remain visible, unchanged and charged to the host until success.
        // SAFETY: after the size checks above, all payloads, the hint and
        // the tag suffix fit. No GC point between copying and publication.
        unsafe {
            let p = alloc.resize::<u8>(null_mut(), 0, Self::array_bytes(n));
            if p.is_null() {
                return None;
            }
            let old = self.asize();
            let values = p.cast::<Value>();
            let hint = values.add(n).cast::<u32>();
            let tags = hint.add(1).cast::<u8>();
            if old == 0 {
                const _: () = assert!(LUA_TNIL == 0);
                p.write_bytes(0, Self::array_bytes(n));
            } else {
                std::ptr::copy_nonoverlapping(self.array, values, old);
                std::ptr::copy_nonoverlapping(self.tags_ptr(), tags, old);
                values.add(old).write_bytes(0, n - old);
                tags.add(old).write_bytes(LUA_TNIL, n - old);
                alloc.resize(self.array.cast::<u8>(), Self::array_bytes(old), 0);
            }
            self.array = values;
            hint.write((n / 2) as u32);
            self.gc.set_table_array_size(n as u32);
            for i in 0..self.capacity() {
                let slot = self.nodes.add(i);
                let node = *slot;
                if node.live()
                    && let Some(idx) = node.key().array_index()
                    && idx < n
                {
                    self.array_put(idx, node.val());
                    (*slot).keytt |= DEAD;
                }
            }
        }
        Some(())
    }
    // Absolute links store index + 1, reserving zero for end of chain.
    // A full hash needs no sentinel node. Deleted nodes retain the link.
    #[inline(always)]
    fn main(&self, k: TValue) -> usize {
        if k.tt == LUA_VSHRSTR | 64 {
            return k.string_key_hash() as usize & (self.capacity() - 1);
        }
        self.other_main(k)
    }

    fn other_main(&self, k: TValue) -> usize {
        if let Some(i) = k.as_integer() {
            return self.int_slot(i);
        }
        let mask = self.capacity() - 1;
        if k.string().is_some() {
            return k.string_key_hash() as usize & mask;
        }
        let hash = match k.tt {
            LUA_TBOOLEAN => return 0,
            LUA_VTRUE => return 1 & mask,
            LUA_VNUMFLT => float_hash(k.as_float().expect("float key")),
            // Lua's point2uint uses just the low 32 bits of the address.
            // SAFETY: only the light C function tag stores a bare function.
            LUA_VLCF => unsafe { k.value.f as usize as u32 },
            // SAFETY: these tags select the pointer field. Hash the address
            // only, without following the pointer or exposing provenance.
            _ if k.tt & 64 != 0 || matches!(k.tt, LUA_TLIGHTUSERDATA | LUA_TTHREAD) => unsafe {
                k.value.p.addr() as u32
            },
            _ => return 0,
        };
        (hash % ((mask | 1) as u32)) as usize
    }

    #[inline]
    fn int_slot(&self, i: i64) -> usize {
        let divisor = ((self.capacity() - 1) | 1) as u32;
        if (i as u64) < u64::from(divisor) {
            i as usize
        } else if let Ok(small) = u32::try_from(i) {
            (small % divisor) as usize
        } else {
            ((i as u64) % u64::from(divisor)) as usize
        }
    }

    #[inline]
    fn node(&self, index: usize) -> Node {
        debug_assert!(index < self.capacity());
        // SAFETY: indices come from a masked main position, an in-bounds
        // free index, or a link installed by insert. All nodes initialized.
        unsafe { *self.nodes.add(index) }
    }

    fn position(&self, k: TValue) -> (usize, bool) {
        let mut index = self.main(k);
        loop {
            let n = self.node(index);
            if n.live() && n.key().raw_equal(k) {
                return (index, true);
            }
            if n.link == 0 {
                return (index, false);
            }
            index = n.link as usize - 1;
        }
    }

    // Lua 5.5 stores a last-free cursor immediately before node vectors
    // of at least eight entries. Smaller maps scan at most four slots.
    const fn hash_prefix(n: usize) -> usize {
        if n >= 8 {
            size_of::<usize>().next_multiple_of(align_of::<Node>())
        } else {
            0
        }
    }
    fn hash_bytes(n: usize) -> usize {
        n * size_of::<Node>() + Self::hash_prefix(n)
    }
    fn valid_hash_size(n: usize) -> bool {
        n <= i32::MAX as usize
            && n <= (isize::MAX as usize - Self::hash_prefix(n)) / size_of::<Node>()
    }
    fn hash_base(&self) -> *mut u8 {
        debug_assert!(!self.nodes.is_null());
        // SAFETY: initialize_hash offsets the allocation by precisely this
        // prefix. The node pointer and capacity always move together.
        unsafe {
            self.nodes
                .cast::<u8>()
                .sub(Self::hash_prefix(self.capacity()))
        }
    }
    unsafe fn initialize_hash(&mut self, base: *mut u8, n: usize) {
        debug_assert!(n.is_power_of_two() && Self::valid_hash_size(n));
        // SAFETY: base has malloc alignment and owns hash_bytes(n) bytes.
        // The optional cursor is disjoint from all n aligned nodes.
        unsafe {
            if n >= 8 {
                base.cast::<usize>().write(n);
            }
            self.nodes = base.add(Self::hash_prefix(n)).cast::<Node>();
            const _: () = assert!(LUA_TNIL == 0);
            self.nodes.write_bytes(0, n);
        }
        self.gc.set_table_hash_size(n);
    }

    #[inline]
    fn allocate_hash(&mut self, alloc: Allocator, n: usize) -> Option<()> {
        if n == 0 {
            return Some(());
        }
        if !Self::valid_hash_size(n) {
            return None;
        }
        debug_assert!(self.nodes.is_null() && n.is_power_of_two());
        // SAFETY: no old allocation. Publish only after a successful request.
        unsafe {
            let base = alloc.resize::<u8>(null_mut(), 0, Self::hash_bytes(n));
            if base.is_null() {
                return None;
            }
            self.initialize_hash(base, n);
        }
        Some(())
    }

    #[inline]
    fn free_cursor(&self) -> usize {
        if self.capacity() < 8 {
            return self.capacity();
        }
        // SAFETY: the large-map prefix was initialized with the nodes.
        unsafe { self.hash_base().cast::<usize>().read() }
    }

    // Only never-used nodes can be spliced into another chain. A tombstone
    // may still be needed by next or by another entry following its link.
    // Keep the chosen slot available when growth only probes for space.
    #[inline]
    fn free_slot(&mut self, take: bool) -> Option<usize> {
        let mut next = self.free_cursor();
        while next != 0 && self.node(next - 1).keytt != LUA_TNIL {
            next -= 1;
        }
        let index = next.checked_sub(1);
        if self.capacity() >= 8 {
            // SAFETY: unique access to this map and its initialized prefix.
            let cursor = if take { index.unwrap_or(0) } else { next };
            unsafe { self.hash_base().cast::<usize>().write(cursor) };
        }
        index
    }

    #[inline]
    fn insert(&mut self, k: TValue, v: TValue) {
        self.insert_at(self.main(k), k, v);
    }
    fn insert_at(&mut self, home: usize, k: TValue, v: TValue) {
        let current = self.node(home);
        let mut dest = home;
        let mut link = current.link;
        // SAFETY: a new entry always has a free slot or an empty home.
        // No allocation, collection or callback during chain manipulation.
        unsafe {
            if current.live() {
                let free = self.free_slot(true).expect("reserved node");
                let owner = self.main(current.key());
                if owner == home {
                    (*self.nodes.add(home)).link = free as u32 + 1;
                    dest = free;
                } else {
                    // Move a displaced occupant, preserving its entire suffix.
                    // The newly installed main position starts an independent chain.
                    let mut prev = owner;
                    while self.node(prev).link as usize != home + 1 {
                        prev = self.node(prev).link as usize - 1;
                    }
                    (*self.nodes.add(prev)).link = free as u32 + 1;
                    self.nodes.add(free).write(current);
                    link = 0;
                }
            }
            self.nodes.add(dest).write(Node {
                key: k.value,
                keytt: k.tt,
                link,
                value: v.value,
                tt: v.tt,
            });
        }
    }

    #[inline(always)]
    fn findshort(&self, key: TValue) -> Option<*mut Node> {
        count_vm!(ShortLookup);
        debug_assert_eq!(key.tt, LUA_VSHRSTR | 64);
        if self.capacity() == 0 {
            return None;
        }
        let p = unsafe { key.value.p };
        let hash = unsafe { (*p.cast::<super::lstring::TString>()).short_hash() };
        let mask = self.capacity() - 1;
        let mut i = hash as usize & mask;
        loop {
            count_vm!(ShortProbe);
            unsafe {
                let slot = self.nodes.add(i);
                let ty = (*slot).keytt;
                if ty == LUA_TNIL {
                    return None;
                }
                if (ty == (LUA_VSHRSTR | 64) && (*slot).key.p == p)
                    || (ty == (LUA_VLNGSTR | 64) && (*slot).key().raw_equal(key))
                {
                    count_vm!(ShortHit);
                    return Some(slot);
                }
            }
            let next = self.node(i).link;
            if next == 0 {
                return None;
            }
            count_vm!(ShortLink);
            i = next as usize - 1;
        }
    }
    #[inline(always)]
    pub fn luaH_getshort(&self, key: TValue) -> TValue {
        self.findshort(key)
            .map_or(TValue::NIL, |p| unsafe { (*p).val() })
    }
    // In-place array writes cannot allocate. Missing keys on a table
    // with a metatable still need the normal __newindex lookup.
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[inline(always)]
    pub fn update_array(&mut self, alloc: Allocator, k: i64, value: TValue) -> bool {
        let i = (k as usize).wrapping_sub(1);
        if i >= self.asize() || (self.has_metatable() && self.array_get(i).tt == LUA_TNIL) {
            return false;
        }
        unsafe { alloc.remember_write(std::ptr::from_mut(self).cast(), value) };
        self.array_put(i, value);
        true
    }
    // Only a never-used main node proves absence without walking links.
    // A metatable can intercept a missing key, even on nil assignment.
    #[inline(always)]
    pub(super) fn insert_short_home(
        &mut self,
        alloc: Allocator,
        key: TValue,
        value: TValue,
    ) -> bool {
        if self.has_metatable() || self.capacity() == 0 || value.tt == LUA_TNIL {
            return false;
        }
        let pos = key.string_key_hash() as usize & (self.capacity() - 1);
        if self.node(pos).keytt != LUA_TNIL {
            return false;
        }
        self.remember(alloc, key, value);
        // SAFETY: the masked index belongs to this allocation and an
        // unused node has no outgoing link. No resize or GC can intervene.
        unsafe {
            self.nodes.add(pos).write(Node {
                key: key.value,
                keytt: key.tt,
                value: value.value,
                tt: value.tt,
                link: 0,
            });
        }
        count_vm!(ShortInsert);
        true
    }

    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[inline(always)]
    pub fn update_short(&mut self, alloc: Allocator, key: TValue, value: TValue) -> bool {
        let Some(p) = self.findshort(key) else {
            return false;
        };
        unsafe {
            alloc.remember_write(std::ptr::from_mut(self).cast(), value);
            (*p).value = value.value;
            (*p).tt = value.tt;
            if value.tt == LUA_TNIL {
                (*p).keytt |= DEAD;
            }
        }
        count_vm!(ShortUpdate);
        true
    }

    /// Read the current occupant of a hash slot. Callers must compare the
    /// key before using its value, as the table may have been resized or
    /// swept since the index was recorded.
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[inline]
    pub(crate) fn luaH_hint(&self, slot: usize) -> Option<(TValue, TValue)> {
        if slot >= self.capacity() {
            return None;
        }
        let node = unsafe { *self.nodes.add(slot) };
        node.live().then(|| (node.key(), node.val()))
    }

    /// Return a tentative index alongside the value of a non-array key.
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    pub(crate) fn luaH_record(&self, key: TValue) -> (usize, TValue) {
        debug_assert!(key.array_index().is_none());
        if self.capacity() == 0 {
            return (0, TValue::NIL);
        }
        let (index, found) = self.position(key);
        if found {
            (index, unsafe { (*self.nodes.add(index)).val() })
        } else {
            (index, TValue::NIL)
        }
    }

    pub fn luaH_get(&self, k: TValue) -> TValue {
        if k.tt == (LUA_VSHRSTR | 64) {
            return self.luaH_getshort(k);
        }
        let k = k.normalize_key();
        if let Some(i) = k.array_index()
            && i < self.asize()
        {
            return self.array_get(i);
        }
        if self.capacity() == 0 {
            return TValue::NIL;
        }
        let (i, found) = self.position(k);
        if found {
            unsafe { (*self.nodes.add(i)).val() }
        } else {
            TValue::NIL
        }
    }
    // Repartition only when insertion cannot proceed in the current hash.
    // Count integer keys in (2^(j-1), 2^j], including the incoming key.
    fn growth(&self, k: TValue) -> Growth {
        // A small full record without integer keys never exchanges
        // entries with the array. This also covers a binary loader's
        // closure anchor followed by its dense string dictionary.
        if self.capacity() <= 8
            && (0..self.capacity()).all(|i| {
                let node = self.node(i);
                node.live() && node.keytt != LUA_TNUMBER
            })
        {
            match k.array_index() {
                None => {
                    return Growth {
                        array: self.asize(),
                        hash: (2 * self.capacity()).max(1),
                    };
                }
                Some(i)
                    if i == self.asize()
                        && i < 1 << 30
                        && !self.array_tags().contains(&LUA_TNIL) =>
                {
                    return Growth {
                        array: (i + 1).next_power_of_two(),
                        hash: self.capacity(),
                    };
                }
                _ => (),
            }
        }
        self.partition(k)
    }

    #[inline(never)]
    fn partition(&self, k: TValue) -> Growth {
        let mut bins = [0usize; 32];
        let mut count = |key: TValue| {
            if let Some(i) = key.array_index()
                && i < 1 << 31
            {
                bins[(usize::BITS - i.leading_zeros()) as usize] += 1;
            }
        };
        count(k);
        let mut used = 0;
        for i in 0..self.capacity() {
            let n = self.node(i);
            if n.live() {
                used += 1;
                count(n.key());
            }
        }
        let mut array = self.asize();
        let mut hash = used + 1;
        if bins.iter().any(|&n| n != 0) {
            let tags = self.array_tags();
            let mut lo = 0;
            let mut prefix = 0;
            let mut promoted = 0;
            array = 0;
            for (j, n) in bins.iter_mut().enumerate() {
                let size = 1usize << j;
                let end = size.min(self.asize());
                let populated = tags[lo..end].iter().filter(|&&t| t != LUA_TNIL).count();
                hash += populated;
                *n += populated;
                prefix += *n;
                if *n > 0 && size <= prefix * 3 {
                    array = size;
                    promoted = prefix;
                }
                lo = end;
            }
            hash += tags[lo..].iter().filter(|&&t| t != LUA_TNIL).count();
            hash -= promoted;
        }
        if used < self.capacity() {
            hash += hash >> 2;
        }
        Growth {
            array,
            hash: if hash == 0 {
                0
            } else {
                hash.next_power_of_two()
            },
        }
    }

    // The staging hash is private and empty across an allocation failure.
    // On retry only the failed request is repeated. Copy live entries after
    // the final allocation, as a recovery collection may clear weak slots.
    fn grow(&mut self, alloc: Allocator, plan: Growth, staged: &mut Self) -> Option<()> {
        if plan.array == self.asize() && self.capacity() == 0 {
            return self.allocate_hash(alloc, plan.hash);
        }
        if staged.capacity() == 0 {
            staged.allocate_hash(alloc, plan.hash)?;
        }
        if plan.array < self.asize() {
            staged.resize_array(alloc, plan.array)?;
            for i in 0..plan.array {
                staged.array_put(i, self.array_get(i));
            }
            for i in plan.array..self.asize() {
                let v = self.array_get(i);
                if v.tt != LUA_TNIL {
                    staged.insert(TValue::integer(i as i64 + 1), v);
                }
            }
            unsafe {
                alloc.resize(self.array.cast::<u8>(), Self::array_bytes(self.asize()), 0);
            }
            self.array = staged.array;
            self.gc.set_table_array_size(plan.array as u32);
        } else {
            self.resize_array(alloc, plan.array)?;
        }
        for i in 0..self.capacity() {
            let node = self.node(i);
            if node.live() {
                staged.insert(node.key(), node.val());
            }
        }
        self.release_hash(alloc);
        self.nodes = staged.nodes;
        self.gc.set_table_hash_size(staged.capacity());
        Some(())
    }

    #[inline]
    fn release_hash_inner<const RESET: bool>(&mut self, alloc: Allocator) {
        if self.capacity() != 0 {
            unsafe {
                alloc.resize(self.hash_base(), Self::hash_bytes(self.capacity()), 0);
            }
            if RESET {
                self.nodes = null_mut();
                self.gc.set_table_hash_size(0);
            }
        }
    }

    pub(super) fn release_hash(&mut self, alloc: Allocator) {
        self.release_hash_inner::<true>(alloc);
    }

    #[inline]
    fn remember(&mut self, alloc: Allocator, k: TValue, v: TValue) {
        unsafe {
            let owner = std::ptr::from_mut(self).cast();
            alloc.remember_write(owner, k);
            alloc.remember_write(owner, v);
        }
    }

    // A completed write returns None. Otherwise no value changed and the
    // caller must reserve the two blocks before committing the new entry.
    fn assign(&mut self, alloc: Allocator, k: TValue, v: TValue) -> Option<Growth> {
        let index = k.array_index();
        if let Some(i) = index
            && i < self.asize()
        {
            unsafe { alloc.remember_write(std::ptr::from_mut(self).cast(), v) };
            self.array_put(i, v);
        } else {
            if self.capacity() != 0 {
                // Keep the home index through the lookup. There is no
                // callback or rehash before the in-place insertion.
                let home = self.main(k);
                let mut pos = home;
                let mut deleted = None;
                loop {
                    let node = self.node(pos);
                    if node.live() {
                        let same = if node.keytt == (LUA_VSHRSTR | 64) && k.tt == node.keytt {
                            unsafe { node.key.p == k.value.p }
                        } else {
                            node.key().raw_equal(k)
                        };
                        if same {
                            unsafe { alloc.remember_write(std::ptr::from_mut(self).cast(), v) };
                            let slot = unsafe { &mut *self.nodes.add(pos) };
                            slot.value = v.value;
                            slot.tt = v.tt;
                            if v.tt == LUA_TNIL {
                                slot.keytt |= DEAD;
                            }
                            return None;
                        }
                    } else if let Some(old) = node.pending_key()
                        && old.raw_equal(k)
                    {
                        deleted = Some((pos, old));
                    }
                    if node.link == 0 {
                        break;
                    }
                    pos = node.link as usize - 1;
                }
                // Reuse this key's exact tombstone. A second deletion must
                // leave next with only one possible continuation position.
                if let Some((i, old)) = deleted {
                    if v.tt == LUA_TNIL {
                        return None;
                    }
                    // A write before collection preserves the original
                    // key, including the storage of equal long strings.
                    self.remember(alloc, old, v);
                    let slot = unsafe { &mut *self.nodes.add(i) };
                    slot.keytt = old.tt;
                    slot.value = v.value;
                    slot.tt = v.tt;
                    return None;
                }
                if v.tt == LUA_TNIL {
                    return None;
                }
                if !self.node(home).live() || self.free_slot(false).is_some() {
                    self.remember(alloc, k, v);
                    self.insert_at(home, k, v);
                    return None;
                }
            }
            if v.tt != LUA_TNIL {
                return Some(self.growth(k));
            }
        }
        None
    }

    fn commit_new(&mut self, alloc: Allocator, k: TValue, v: TValue) {
        // A completed rehash resets the hint even when the array size
        // stays the same. A failed allocation leaves the old hint intact.
        if self.asize() != 0 {
            self.array_hint().set((self.asize() / 2) as u32);
        }
        self.remember(alloc, k, v);
        if let Some(i) = k.array_index()
            && i < self.asize()
        {
            self.array_put(i, v);
        } else {
            self.insert(k, v);
        }
    }

    pub fn luaH_set(&mut self, alloc: Allocator, k: TValue, v: TValue) -> Option<()> {
        let k = k.normalize_key();
        if let Some(plan) = self.assign(alloc, k, v) {
            let mut staged = Self::empty();
            if self.grow(alloc, plan, &mut staged).is_none() {
                staged.release_hash(alloc);
                return None;
            }
            self.commit_new(alloc, k, v);
        }
        Some(())
    }

    /// Find the continuation point for next, including a deleted hash key.
    /// Dead collectable keys may point into freed memory. Compare their
    /// identities only, even for strings. Prefer a current entry if a key
    /// has been deleted and reinserted before this traversal.
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    fn traversal_index(&self, key: TValue) -> Option<usize> {
        if key.tt == LUA_TNIL {
            return Some(0);
        }
        if let Some(i) = key.array_index()
            && i < self.asize()
        {
            return Some(i + 1);
        }
        if self.capacity() == 0 {
            return None;
        }
        let mut pos = self.main(key);
        let mut deleted = None;
        loop {
            let node = unsafe { *self.nodes.add(pos) };
            if node.keytt == LUA_TNIL {
                return deleted;
            }
            let next = self.asize() + pos + 1;
            if node.live() {
                if (node.keytt == key.tt || key.tt & 15 == LUA_TSTRING) && node.key().raw_equal(key)
                {
                    return Some(next);
                }
            } else if node.deleted_matches(key) {
                // A later tombstone can contain an older incarnation at
                // an address the allocator reused. The newest displaced
                // key is linked directly after its home position.
                deleted.get_or_insert(next);
            }
            if node.link == 0 {
                return deleted;
            }
            pos = node.link as usize - 1;
        }
    }

    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    pub fn luaH_next(&self, key: TValue) -> Result<Option<(TValue, TValue)>, &'static [u8]> {
        let mut hint = usize::MAX;
        self.next_with_hint(key, &mut hint)
    }

    // Only the index survives between calls. Revalidate against the current
    // table after resize, deletion, GC, or an intervening nested loop.
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[inline]
    pub(super) fn next_with_hint(
        &self,
        key: TValue,
        hint: &mut usize,
    ) -> Result<Option<(TValue, TValue)>, &'static [u8]> {
        if key.tt == (LUA_VSHRSTR | 64)
            && *hint < self.capacity()
            && let node = self.node(*hint)
            && node.live()
            && node.keytt == key.tt
            && node.key().string() == key.string()
        {
            return Ok(self.next_hash_slot(*hint + 1, hint));
        }
        let i = self
            .traversal_index(key)
            .ok_or(&b"invalid key to 'next'"[..])?;
        Ok(self.next_from_slot(i, hint))
    }

    // Index in the combined array/hash traversal order. Scan just the
    // packed tags until a live array value needs to be copied.
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[inline]
    pub(super) fn next_from_slot(&self, i: usize, hint: &mut usize) -> Option<(TValue, TValue)> {
        if i < self.asize()
            && let Some(skip) = self.array_tags()[i..]
                .iter()
                .position(|&tag| tag != LUA_TNIL)
        {
            let pos = i + skip;
            return Some((TValue::integer(pos as i64 + 1), self.array_get(pos)));
        }
        self.next_hash_slot(i.saturating_sub(self.asize()), hint)
    }

    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[inline]
    fn next_hash_slot(&self, start: usize, hint: &mut usize) -> Option<(TValue, TValue)> {
        for pos in start..self.capacity() {
            let node = self.node(pos);
            if node.live() {
                *hint = pos;
                return Some((node.key(), node.val()));
            }
        }
        None
    }

    /// Lua 5.5 searches near the last length it observed. The hint is
    /// bounded by the array size. Writes, including weak-value removals,
    /// can make that position empty without moving the hint.
    pub fn luaH_getn(&self, seed: u32) -> usize {
        let n = self.asize();
        if n != 0 {
            let tags = self.array_tags();
            let present = |i: usize| tags[i - 1] != LUA_TNIL;
            let hint = self.array_hint();
            let mut at = (hint.get() as usize).max(1);
            let remember = |i: usize| {
                debug_assert!(i <= n);
                hint.set(i as u32);
                i
            };
            if !present(at) {
                for _ in 0..4 {
                    if at == 1 {
                        return remember(0);
                    }
                    at -= 1;
                    if present(at) {
                        return remember(at);
                    }
                }
                return remember(Self::border_between(0, at, present));
            }
            for _ in 0..4 {
                if at == n {
                    break;
                }
                at += 1;
                if !present(at) {
                    return remember(at - 1);
                }
            }
            if !present(n) {
                return remember(Self::border_between(at, n, present));
            }
            remember(n);
        }
        if self.capacity() == 0 || self.findint(n as i64 + 1).is_none() {
            return n;
        }
        self.hash_border(seed)
    }

    // lo is present (or zero), hi is absent. Other holes are allowed.
    fn border_between(mut lo: usize, mut hi: usize, present: impl Fn(usize) -> bool) -> usize {
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if present(mid) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo
    }

    fn hash_border(&self, seed: u32) -> usize {
        // The first key beyond the array is present. Consume the same
        // seed bits as Lua's hash_search without advancing the VM seed.
        const MAX: usize = i64::MAX as usize;
        let width = usize::BITS - self.asize().saturating_sub(1).leading_zeros();
        let mut bits = seed as usize;
        let mut lo = self.asize() + 1;
        let mut hi = lo + 1 + (bits & ((1 << width) - 1));
        bits >>= width;
        let present = |i: usize| self.findint(i as i64).is_some();
        while present(hi) {
            lo = hi;
            if hi < MAX / 2 {
                hi = 2 * hi + (bits & 1);
                bits >>= 1;
            } else if hi == MAX {
                return MAX;
            } else {
                hi = MAX;
            }
        }
        Self::border_between(lo, hi, present)
    }

    // A weak table temporarily reuses its gray link after propagation.
    // During the atomic phase no mutator can change the mode or the list.
    fn weak_mode(&self, _heap: &Heap) -> (bool, bool) {
        #[cfg(any(feature = "c-api", feature = "rust-api"))]
        if let Some(mt) = self.metatable().table()
            && let Some(mode) = unsafe { (*mt).luaH_getshort(_heap.tm_names[3]) }.string()
        {
            let mode =
                unsafe { std::ffi::CStr::from_ptr(string_view(mode).as_ptr().cast()) }.to_bytes();
            return (mode.contains(&b'k'), mode.contains(&b'v'));
        }
        (false, false)
    }

    pub fn traverse(&self, heap: &mut Heap) -> bool {
        let (wk, wv) = if self.has_metatable() {
            heap.mark(self.metatable());
            self.weak_mode(heap)
        } else {
            (false, false)
        };
        // Skip 32 scalar slots at once, using the same collectable
        // bit as TValue::gc_object. Mixed blocks retain the weak-value rule.
        let mut start = 0;
        const COLLECTABLE: u64 = 0x4040_4040_4040_4040;
        if self.asize() >= 8 {
            let mut visit = |start: usize, word: &[u8; 8]| {
                let mask = u64::from_ne_bytes(*word) & COLLECTABLE;
                if mask == COLLECTABLE && !wv {
                    for offset in 0..8 {
                        heap.mark(self.array_get(start + offset));
                    }
                } else if mask != 0 {
                    for (offset, &tag) in word.iter().enumerate() {
                        if tag & 64 != 0 && (!wv || tag & 15 == LUA_TSTRING) {
                            heap.mark(self.array_get(start + offset));
                        }
                    }
                }
            };
            let (groups, tail) = self.array_tags().as_chunks::<32>();
            for group in groups {
                let words = group.as_chunks::<8>().0;
                let union = words
                    .iter()
                    .fold(0, |bits, word| bits | u64::from_ne_bytes(*word));
                if union & COLLECTABLE != 0 {
                    for (i, word) in words.iter().enumerate() {
                        visit(start + i * 8, word);
                    }
                }
                start += 32;
            }
            for word in tail.as_chunks::<8>().0 {
                visit(start, word);
                start += 8;
            }
        }
        // Small arrays often contain only numbers. Inspect the tag before
        // touching the separately stored value, just as in the block scan.
        if start < self.asize() {
            for (i, &tag) in self.array_tags().iter().enumerate().skip(start) {
                if tag & 64 != 0 && (!wv || tag & 15 == LUA_TSTRING) {
                    heap.mark(self.array_get(i));
                }
            }
        }
        for i in 0..self.capacity() {
            // SAFETY: GC scans the initialized, separately allocated nodes
            // without reentry or resizing. End the slot borrow before marking.
            let node = unsafe { &mut *self.nodes.add(i) };
            if !node.live() {
                if Node::collectable_key(node.keytt) {
                    node.keytt = COLLECTED_KEY;
                }
                continue;
            }
            let key = node.key();
            let v = node.val();
            if key.tt & 64 != 0 && (!wk || key.tt & 15 == LUA_TSTRING) {
                heap.mark(key);
            }
            if v.tt & 64 != 0
                && ((!wv && (!wk || heap.alive(key))) || (wv && v.tt & 15 == LUA_TSTRING))
            {
                heap.mark(v);
            }
        }
        wk || wv
    }

    pub(super) fn clear_weak(&mut self, heap: &Heap, keys: bool) {
        let (wk, wv) = self.weak_mode(heap);
        if wv {
            for i in 0..self.asize() {
                if !heap.alive(self.array_get(i)) {
                    self.array_put(i, TValue::NIL);
                }
            }
        }
        if !(wv || wk && keys) {
            return;
        }
        for i in 0..self.capacity() {
            let n = unsafe { &mut *self.nodes.add(i) };
            if n.live() && ((keys && wk && !heap.alive(n.key())) || (wv && !heap.alive(n.val()))) {
                n.keytt = if Node::collectable_key(n.keytt) {
                    COLLECTED_KEY
                } else {
                    n.keytt | DEAD
                };
                n.tt = LUA_TNIL;
                n.value = TValue::NIL.value;
            }
        }
    }
    pub unsafe fn free(p: *mut Self, alloc: Allocator) {
        unsafe {
            if (*p).asize() > 0 {
                alloc.resize((*p).array.cast::<u8>(), Self::array_bytes((*p).asize()), 0);
            }
            // The header is about to be freed. Only a live table replacing
            // its hash storage needs to reset the pointer and capacity.
            (*p).release_hash_inner::<false>(alloc);
            alloc.resize(p, 1, 0);
        }
    }
}

#[derive(Clone, Copy)]
struct Growth {
    array: usize,
    hash: usize,
}

impl lua_State {
    /// Only for a host write at its final destination. The table must be
    /// live, with no outstanding borrows, and the caller must be at a GC-safe
    /// point. Internal writers can hold unrooted values and use luaH_set.
    pub(super) unsafe fn api_set(
        &mut self,
        table: *mut Table,
        key: TValue,
        value: TValue,
    ) -> Option<()> {
        let key = key.normalize_key();
        // Clearing weak entries can change both density and the required
        // hash size. Freeze the failed request, never a slot or table borrow.
        if let Some(plan) = unsafe { (*table).assign(self.alloc, key, value) } {
            // A weak __newindex chain can be the only path to this table.
            // A field/global name also need not have a slot of its own.
            let top = self.top;
            self.push(unsafe { TValue::object(table.cast()) });
            self.push(key);
            self.push(value);
            let mut staged = Table::empty();
            let grown = self.try_alloc(|s| unsafe { (*table).grow(s.alloc, plan, &mut staged) });
            self.top = top;
            if grown.is_none() {
                staged.release_hash(self.alloc);
                return None;
            }
            // Weak cleanup can only remove entries. The reserved hash or
            // array has space, and the write barriers must run after recovery.
            unsafe {
                (*table).commit_new(self.alloc, key, value);
            }
        }
        Some(())
    }

    #[inline]
    pub fn metatable(&self, v: TValue) -> TValue {
        if let Some(t) = v.table() {
            unsafe { (*t).metatable() }
        } else if let Some(p) = v.userdata() {
            unsafe { (*p).metatable() }
        } else {
            self.heap.metatables[(v.tt & 15) as usize]
        }
    }
    pub fn set_metatable(&mut self, v: TValue, mt: TValue) {
        if let Some(t) = v.table() {
            debug_assert!(mt.tt == LUA_TNIL || mt.table().is_some());
            unsafe { (*t).metatable = mt.table().unwrap_or(null_mut()) }
        } else if let Some(p) = v.userdata() {
            debug_assert!(mt.tt == LUA_TNIL || mt.table().is_some());
            unsafe { (*p).metatable = mt.table().unwrap_or(null_mut()) }
        } else {
            self.heap.metatables[(v.tt & 15) as usize] = mt
        }
        if let Some(owner) = v
            .gc_object()
            .filter(|_| v.table().is_some() || v.userdata().is_some())
        {
            unsafe {
                self.heap.forward_metatable(owner, mt);
            }
        }
        self.heap.barrier(mt);
        #[cfg(any(feature = "c-api", feature = "rust-api"))]
        if (v.table().is_some() || v.userdata().is_some()) && self.luaT_gettmbyobj(v, 2).is_some() {
            self.heap.register_finalizer(v);
        }
    }
    pub fn luaH_new(&mut self, narr: usize, nrec: usize) -> Option<TValue> {
        self.create_table::<false>(narr, nrec)
    }
    // Before the final link, this table is detached and contains no live
    // Lua references. Retry only the failed block, not the whole operation.
    #[inline]
    pub(crate) fn create_table<const RECOVER: bool>(
        &mut self,
        narr: usize,
        nrec: usize,
    ) -> Option<TValue> {
        unsafe {
            let new = |s: &mut Self| {
                let p = s.alloc.new_block::<Table>(LUA_TTABLE);
                (!p.is_null()).then_some(p)
            };
            let p = if RECOVER {
                self.try_alloc(new)
            } else {
                new(self)
            }?;
            p.write(Table::empty());
            let array = |s: &mut Self| (*p).resize_array(s.alloc, narr);
            let hash =
                |s: &mut Self| (*p).allocate_hash(s.alloc, nrec.checked_next_power_of_two()?);
            // luaH_resize reserves the hash part before committing its array.
            // Both still belong to the unpublished table until heap.link.
            if (nrec > 0
                && (if RECOVER {
                    self.try_alloc(hash)
                } else {
                    hash(self)
                })
                .is_none())
                || (narr > 0
                    && (if RECOVER {
                        self.try_alloc(array)
                    } else {
                        array(self)
                    })
                    .is_none())
            {
                Table::free(p, self.alloc);
                return None;
            }
            Some(self.heap.link(p.cast()))
        }
    }
    pub fn init_registry(&mut self, main: *mut Self) -> Option<()> {
        let r = self.luaH_new(3, 0)?;
        self.initialize_registry(r);
        let globals = self.luaH_new(0, 0)?;
        let table = unsafe { &mut *r.table()? };
        table.luaH_set(self.alloc, TValue::integer(2), globals)?;
        table.luaH_set(
            self.alloc,
            TValue::integer(3),
            TValue {
                tt: LUA_TTHREAD,
                value: Value {
                    p: main.cast::<c_void>(),
                },
            },
        )
    }
}

// Equivalent to Lua 5.5's l_hashfloat: truncate the signed mantissa from
// frexp(x) * 2^31, then add the exponent with unsigned wrapping. Extract
// the binary64 fields directly so even subnormals need no libc call.
fn float_hash(x: f64) -> u32 {
    let bits = x.to_bits();
    let biased = ((bits >> 52) & 0x7ff) as i32;
    if biased == 0x7ff || x == 0.0 {
        return 0;
    }
    let fraction = bits & ((1 << 52) - 1);
    let (significand, exponent) = if biased == 0 {
        let top = fraction.ilog2();
        (fraction << (52 - top), top as i32 - 1073)
    } else {
        (fraction | (1 << 52), biased - 1022)
    };
    let magnitude = (significand >> 22) as u32;
    let signed = if x.is_sign_negative() {
        magnitude.wrapping_neg()
    } else {
        magnitude
    };
    let hash = signed.wrapping_add(exponent as u32);
    if hash <= i32::MAX as u32 { hash } else { !hash }
}

impl Table {
    #[inline(always)]
    fn findint(&self, k: i64) -> Option<*mut Node> {
        if self.capacity() == 0 {
            return None;
        }
        let mut i = self.int_slot(k);
        loop {
            unsafe {
                let node = self.nodes.add(i);
                if (*node).keytt == LUA_TNIL {
                    return None;
                }
                if (*node).keytt == LUA_TNUMBER && (*node).key.i == k {
                    return Some(node);
                }
            }
            let next = self.node(i).link;
            if next == 0 {
                return None;
            }
            i = next as usize - 1;
        }
    }
    #[inline(always)]
    pub(crate) fn array_value(&self, k: i64) -> Option<TValue> {
        let i = (k as usize).wrapping_sub(1);
        (i < self.asize()).then(|| self.array_get(i))
    }
    #[inline(always)]
    pub fn luaH_getint(&self, k: i64) -> TValue {
        if let Some(value) = self.array_value(k) {
            return value;
        }
        self.hash_integer(k)
    }
    #[inline(always)]
    pub(crate) fn hash_integer(&self, k: i64) -> TValue {
        self.findint(k)
            .map_or(TValue::NIL, |p| unsafe { (*p).val() })
    }
    // SETLIST has raw assignment semantics. A scalar prefix needs neither
    // a remembered edge nor an incremental mark. Leave all remaining writes
    // to the regular path if the array is too short or a GC object appears.
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[inline(never)]
    pub(super) fn set_scalar_prefix(
        &mut self,
        start: usize,
        slots: &[crate::defs::lobject::StackValue],
    ) -> usize {
        if slots.len() > self.asize().saturating_sub(start) {
            return 0;
        }
        for (i, slot) in slots.iter().enumerate() {
            let value = slot.get();
            if value.gc_object().is_some() {
                return i;
            }
            self.array_put(start + i, value);
        }
        slots.len()
    }

    #[inline(always)]
    pub(crate) fn try_setint(&mut self, alloc: Allocator, k: i64, v: TValue) -> bool {
        let i = (k as usize).wrapping_sub(1);
        if i < self.asize() {
            unsafe { alloc.remember_write(std::ptr::from_mut(self).cast(), v) };
            self.array_put(i, v);
            return true;
        }
        if v.tt != LUA_TNIL {
            unsafe {
                alloc.remember_write(std::ptr::from_mut(self).cast(), v);
            }
            if let Some(p) = self.findint(k) {
                unsafe {
                    (*p).tt = v.tt;
                    (*p).value = v.value
                }
                return true;
            }
        }
        false
    }
    #[inline(always)]
    #[cfg(any(test, feature = "c-api", feature = "rust-api"))]
    pub fn luaH_setint(&mut self, alloc: Allocator, k: i64, v: TValue) -> Option<()> {
        if self.try_setint(alloc, k, v) {
            return Some(());
        }
        self.luaH_set(alloc, TValue::integer(k), v)
    }
}

#[cfg(feature = "stack-probe")]
#[cfg_attr(any(feature = "c-api", not(feature = "rust-api")), unsafe(no_mangle))]
unsafe extern "C" fn rs_test_querytab(l: *const lua_State, array: bool) -> usize {
    // SAFETY: the test host keeps the table rooted at slot 1 during the probe.
    let Some(t) = unsafe { &*l }.stack_value(1).and_then(TValue::table) else {
        return 0;
    };
    let t = unsafe { &*t };
    if array { t.asize() } else { t.capacity() }
}

#[cfg(feature = "stack-probe")]
#[cfg_attr(any(feature = "c-api", not(feature = "rust-api")), unsafe(no_mangle))]
unsafe extern "C" fn rs_test_strhash(l: *const lua_State) -> u32 {
    // SAFETY: the probe runs on the caller's live, rooted string.
    unsafe { &*l }
        .stack_value(1)
        .filter(|v| v.string().is_some())
        .map_or(0, TValue::string_key_hash)
}

#[cfg(feature = "stack-probe")]
impl Table {
    pub(super) fn check_entries(&self, check: impl Fn(TValue) -> bool) -> bool {
        if (self.capacity() == 0) != self.nodes.is_null()
            || (self.asize() == 0) != self.array.is_null()
            || (self.asize() != 0 && self.array_hint().get() as usize > self.asize())
            || (self.capacity() > 0 && !self.capacity().is_power_of_two())
            || !check(self.metatable())
            || !(0..self.asize()).all(|i| check(self.array_get(i)))
        {
            return false;
        }
        let free = self.free_cursor();
        for i in 0..self.capacity() {
            // SAFETY: inspect initialized nodes only, ignoring deleted payloads.
            let n = unsafe { *self.nodes.add(i) };
            if n.link as usize > self.capacity()
                || (n.keytt == LUA_TNIL && (n.link != 0 || i >= free))
                || (n.link != 0 && self.node(n.link as usize - 1).keytt == LUA_TNIL)
            {
                return false;
            }
            if n.live() {
                if n.tt == LUA_TNIL || !check(n.key()) || !check(n.val()) {
                    return false;
                }
            } else if let Some(old) = n.pending_key()
                && !check(old)
            {
                return false;
            }
        }
        free <= self.capacity()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    unsafe extern "C" fn host(_: *mut c_void, p: *mut c_void, _: usize, n: usize) -> *mut c_void {
        unsafe extern "C" {
            fn free(p: *mut c_void);
            fn realloc(p: *mut c_void, n: usize) -> *mut c_void;
        }
        if n == 0 {
            unsafe { free(p) };
            return null_mut();
        }
        unsafe { realloc(p, n) }
    }
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[test]
    fn delete_reinsert_then_delete_while_iterating() {
        let mut control = super::super::lmem::AllocControl {
            f: host,
            ud: null_mut(),
            live: 0,
            remembered: Default::default(),
        };
        let alloc = Allocator(&mut control);
        unsafe {
            let p = alloc.new_block::<Table>(LUA_TTABLE);
            p.write(Table::empty());
            let t = &mut *p;
            t.allocate_hash(alloc, 8).unwrap();
            // Four entries share a home. Reinsert a displaced key, then
            // remove the entire map in iteration order using each dead key.
            for k in [7, 14, 21, 28] {
                t.luaH_setint(alloc, k, TValue::integer(k)).unwrap();
            }
            t.luaH_setint(alloc, 14, TValue::NIL).unwrap();
            t.luaH_setint(alloc, 14, TValue::integer(14)).unwrap();
            let mut key = TValue::NIL;
            let mut seen = Vec::new();
            while let Some((k, v)) = t.luaH_next(key).unwrap() {
                assert!(v.raw_equal(k));
                seen.push(k.as_integer().unwrap());
                t.luaH_set(alloc, k, TValue::NIL).unwrap();
                key = k;
            }
            seen.sort_unstable();
            assert_eq!(seen, [7, 14, 21, 28]);
            assert!((0..t.capacity()).all(|i| !t.node(i).live()));
            Table::free(p, alloc);
        }
        assert_eq!(control.live, 0);
    }

    #[test]
    fn promote_permuted_positive_keys() {
        let mut control = super::super::lmem::AllocControl {
            f: host,
            ud: null_mut(),
            live: 0,
            remembered: Default::default(),
        };
        let a = Allocator(&mut control);
        unsafe {
            let t = a.new_block::<Table>(LUA_TTABLE);
            t.write(Table::empty());
            for i in 0..4096 {
                (*t).luaH_setint(a, ((i * 17) & 4095) + 1, TValue::integer(i))
                    .unwrap();
            }
            let used = (0..(*t).capacity())
                .filter(|&i| (*t).node(i).live())
                .count();
            let sizes = ((*t).asize(), used, (*t).luaH_getn(0));
            Table::free(t, a);
            assert_eq!(sizes, (4096, 0, 4096));
        }
    }
}
