use crate::ffi::lua::*;
use std::cell::Cell;

#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) union Value {
    pub i: lua_Integer,
    pub n: lua_Number,
    pub f: lua_CFunction,
    pub p: *mut std::ffi::c_void,
}

#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct TValue {
    pub value: Value,
    pub tt: u8,
}

impl TValue {
    pub fn as_c_function(self) -> Option<lua_CFunction> {
        if self.tt == LUA_VLCF {
            Some(unsafe { self.value.f })
        } else if self.tt == (LUA_VCCL | 64) {
            Some(unsafe { (*self.value.p.cast::<crate::core::lfunc::CClosure>()).f })
        } else {
            None
        }
    }
    pub const NIL: Self = Self {
        value: Value { i: 0 },
        tt: LUA_TNIL,
    };
    pub const fn integer(i: lua_Integer) -> Self {
        Self {
            value: Value { i },
            tt: LUA_TNUMBER,
        }
    }
    /// Read only the exact float variant. Integer conversion belongs to number().
    #[inline]
    pub fn as_float(self) -> Option<lua_Number> {
        if self.tt == LUA_VNUMFLT {
            // SAFETY: constructors and slot copies pair this exact tag with
            // the initialized n field. No conversion or NaN canonicalization.
            Some(unsafe { self.value.n })
        } else {
            None
        }
    }

    #[inline]
    pub fn as_integer(self) -> Option<lua_Integer> {
        if self.tt == LUA_TNUMBER {
            // SAFETY: the exact integer tag identifies an initialized i field.
            Some(unsafe { self.value.i })
        } else {
            None
        }
    }
}

/// The close list lives inside the padding of a value. Never assign the
/// whole slot when copying a Lua value between stack indices.
#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct StackValue {
    value: Value,
    tt: u8,
    pub(crate) delta: u16,
}

impl StackValue {
    pub const EMPTY: Self = Self {
        value: Value { i: 0 },
        tt: LUA_TNIL,
        delta: 0,
    };
    pub fn get(&self) -> TValue {
        TValue {
            value: self.value,
            tt: self.tt,
        }
    }
    // Like setnilvalue2s, invalidate the payload by tag. Every physical
    // slot was initialized at allocation. Nil has no payload or GC edge.
    pub fn set_nil(&mut self) {
        self.tt = LUA_TNIL;
    }
    pub fn set(&mut self, v: TValue) {
        self.value = v.value;
        self.tt = v.tt;
    }
}

// Set at allocation and immutable thereafter. Only the Owned layout
// contains the pair of fields needed to release an external buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum StringStorage {
    Short = 0,
    Long = 1,
    Borrowed = 2,
    Owned = 3,
}

#[repr(C)]
pub(crate) struct GCObject {
    pub next: *mut GCObject,
    pub tt: u8,
    // Bit 0 holds the mark epoch. Tables use bits 1 and 2 for Lua's
    // cached absence of __index and __newindex on this metatable.
    // Bits 3 and 4 distinguish a reached object and a scanned strong
    // table during an incremental cycle, including the unswept interval.
    mark_and_tm: Cell<u8>,
    pub age: u8,
    // Two low bits count remembered-set visits. Graph objects also
    // carry a finalizer bit. Strings cannot be finalized by Lua, so a
    // short string's length can occupy all six upper bits instead.
    // Tables use the top five bits to encode their hash capacity.
    flags: Cell<u8>,
    // A string caches its hash here. A table stores its array capacity.
    // A userdata stores the number of user values and its private state.
    // A closure stores its capture count, an upvalue its stack level and
    // value tag. The immutable object tag selects the interpretation.
    aux: Cell<u32>,
}
impl GCObject {
    pub fn new(tt: u8) -> Self {
        Self {
            next: std::ptr::null_mut(),
            tt,
            mark_and_tm: Cell::new(if tt == LUA_TTABLE {
                Self::INDEX_FLAGS
            } else {
                0
            }),
            age: 0,
            flags: Cell::new(0),
            aux: Cell::new(0),
        }
    }

    const MARK: u8 = 1;
    const INDEX_FLAGS: u8 = 0b110;
    const REACHED: u8 = 1 << 3;
    const BLACK_TABLE: u8 = 1 << 4;

    // The epoch alone cannot distinguish an unswept live object from a
    // new allocation during sweep. Only the epoch determines retention.
    pub fn mark_reached(&self) {
        self.mark_and_tm.set(self.mark_and_tm.get() | Self::REACHED);
    }

    pub fn finish_table_scan(&self) {
        debug_assert_eq!(self.tt, LUA_TTABLE);
        debug_assert!(self.mark_and_tm.get() & Self::REACHED != 0);
        self.mark_and_tm
            .set(self.mark_and_tm.get() | Self::BLACK_TABLE);
    }

    pub fn needs_back_barrier(&self, child: &Self) -> bool {
        self.mark_and_tm.get() & Self::BLACK_TABLE != 0
            && child.mark_and_tm.get() & Self::REACHED == 0
    }

    pub fn gray_table(&self) {
        debug_assert_eq!(self.tt, LUA_TTABLE);
        self.mark_and_tm
            .set(self.mark_and_tm.get() & !Self::BLACK_TABLE);
    }

    pub fn clear_color(&self) {
        self.mark_and_tm
            .set(self.mark_and_tm.get() & !(Self::BLACK_TABLE | Self::REACHED));
    }

    pub fn marked(&self) -> bool {
        self.mark_and_tm.get() & Self::MARK != 0
    }

    pub fn set_marked(&self, epoch: bool) {
        self.mark_and_tm
            .set((self.mark_and_tm.get() & !Self::MARK) | u8::from(epoch));
    }

    fn index_flag(&self, event: usize) -> u8 {
        debug_assert_eq!(self.tt, LUA_TTABLE);
        debug_assert!(event < 2);
        2 << event
    }

    pub fn index_absent(&self, event: usize) -> bool {
        self.mark_and_tm.get() & self.index_flag(event) != 0
    }

    pub fn remember_index_miss(&self, event: usize) {
        self.mark_and_tm
            .set(self.mark_and_tm.get() | self.index_flag(event));
    }

    pub fn invalidate_index_flags(&self) {
        debug_assert_eq!(self.tt, LUA_TTABLE);
        self.mark_and_tm
            .set(self.mark_and_tm.get() & !Self::INDEX_FLAGS);
    }

    const VISITS: u8 = 3;
    const REGISTERED: u8 = 4;
    const STORAGE_SHIFT: u8 = 3;
    const HASHED: u8 = 1 << 5;

    pub fn visits(&self) -> u8 {
        self.flags.get() & Self::VISITS
    }
    pub fn set_visits(&mut self, n: u8) {
        debug_assert!(n <= 2);
        self.flags
            .set((self.flags.get() & !Self::VISITS) | (n & Self::VISITS));
    }

    pub fn registered(&self) -> bool {
        self.tt != LUA_VSHRSTR && self.flags.get() & Self::REGISTERED != 0
    }
    pub fn set_registered(&mut self, b: bool) {
        debug_assert_ne!(self.tt, LUA_VSHRSTR);
        let bit = if b { Self::REGISTERED } else { 0 };
        self.flags.set((self.flags.get() & !Self::REGISTERED) | bit);
    }

    pub fn new_closure(tt: u8, n: u8) -> Self {
        debug_assert!(matches!(tt, LUA_VLCL | LUA_VCCL));
        let gc = Self::new(tt);
        gc.aux.set(u32::from(n));
        gc
    }

    #[inline]
    pub fn closure_count(&self) -> u8 {
        debug_assert!(matches!(self.tt, LUA_VLCL | LUA_VCCL));
        self.aux.get() as u8
    }

    #[cfg(feature = "rust-api")]
    pub fn native_closure() -> Self {
        // The private marker cannot be produced by any u8 count. Its
        // low byte is zero: the Rust owner is not a Lua upvalue.
        let gc = Self::new(LUA_VCCL);
        gc.aux.set(1 << 8);
        gc
    }
    #[cfg(feature = "rust-api")]
    #[inline]
    pub fn is_native_closure(&self) -> bool {
        debug_assert_eq!(self.tt, LUA_VCCL);
        self.aux.get() == 1 << 8
    }

    #[inline]
    pub fn upvalue_aux(&self) -> &Cell<u32> {
        debug_assert_eq!(self.tt, LUA_TUPVAL);
        &self.aux
    }

    pub fn new_string(kind: StringStorage, hash: u32, len: usize) -> Self {
        let short = kind == StringStorage::Short;
        let gc = Self::new(if short { LUA_VSHRSTR } else { LUA_VLNGSTR });
        gc.flags.set(if short {
            debug_assert!(len < 64);
            (len as u8) << 2
        } else {
            (kind as u8) << Self::STORAGE_SHIFT
        });
        gc.aux.set(hash);
        gc
    }

    #[inline]
    pub fn short_len(&self) -> usize {
        debug_assert_eq!(self.tt, LUA_VSHRSTR);
        usize::from(self.flags.get() >> 2)
    }

    pub fn storage(&self) -> StringStorage {
        if self.tt == LUA_VSHRSTR {
            return StringStorage::Short;
        }
        debug_assert_eq!(self.tt, LUA_VLNGSTR);
        match (self.flags.get() >> Self::STORAGE_SHIFT) & 3 {
            0 => StringStorage::Short,
            1 => StringStorage::Long,
            2 => StringStorage::Borrowed,
            _ => StringStorage::Owned,
        }
    }

    #[inline]
    pub fn userdata_aux(&self) -> &Cell<u32> {
        debug_assert_eq!(self.tt, LUA_TUSERDATA);
        &self.aux
    }
    #[inline]
    pub fn table_array_size(&self) -> u32 {
        debug_assert_eq!(self.tt, LUA_TTABLE);
        self.aux.get()
    }
    #[inline]
    pub fn set_table_array_size(&mut self, n: u32) {
        debug_assert_eq!(self.tt, LUA_TTABLE);
        self.aux.set(n);
    }

    // A zero field denotes an empty hash. Nonzero fields encode log2(n)+1
    // for powers of two up to 2^30. Decode without branching on empty maps.
    #[inline]
    pub fn table_hash_size(&self) -> usize {
        debug_assert_eq!(self.tt, LUA_TTABLE);
        (1usize << (self.flags.get() >> 3)) >> 1
    }
    #[inline]
    pub fn set_table_hash_size(&mut self, n: usize) {
        debug_assert_eq!(self.tt, LUA_TTABLE);
        debug_assert!(n == 0 || (n.is_power_of_two() && n <= i32::MAX as usize));
        let bits = (usize::BITS - n.leading_zeros()) as u8;
        self.flags.set((self.flags.get() & 7) | (bits << 3));
    }
    #[inline]
    pub fn string_hash(&self) -> u32 {
        debug_assert!(matches!(self.tt, LUA_VSHRSTR | LUA_VLNGSTR));
        self.aux.get()
    }
    #[inline]
    pub fn hashed(&self) -> bool {
        self.tt == LUA_VSHRSTR || self.flags.get() & Self::HASHED != 0
    }
    #[inline]
    pub fn cache_hash(&self, hash: u32) {
        debug_assert_eq!(self.tt, LUA_VLNGSTR);
        self.aux.set(hash);
        self.flags.set(self.flags.get() | Self::HASHED);
    }
}
impl TValue {
    pub unsafe fn object(p: *mut GCObject) -> Self {
        Self {
            value: Value { p: p.cast() },
            tt: unsafe { (*p).tt } | 64,
        }
    }
    pub fn gc_object(self) -> Option<*mut GCObject> {
        if self.tt & 64 != 0 {
            Some(unsafe { self.value.p.cast() })
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn short_lengths_use_only_the_non_graph_bits() {
        for n in 0..=40 {
            let mut gc = GCObject::new_string(StringStorage::Short, 17, n);
            gc.set_visits(0);
            assert_eq!(gc.visits(), 0);
            assert_eq!(gc.short_len(), n);
            assert_eq!(gc.storage(), StringStorage::Short);
            assert!(gc.hashed());
            assert!(!gc.registered());
        }
    }

    #[test]
    fn string_ownership_and_hash_survive_gc_reset() {
        use StringStorage::*;
        assert_eq!(size_of::<GCObject>(), 16);
        for kind in [Short, Long, Borrowed, Owned] {
            let mut gc = GCObject::new_string(kind, u32::MAX, 39);
            assert_eq!(gc.storage(), kind);
            assert_eq!(gc.hashed(), kind == Short);
            assert_eq!(gc.string_hash(), u32::MAX);
            if kind != Short {
                gc.cache_hash(0);
            }
            // leave_minor resets visits even on non-graph objects.
            gc.set_visits(0);
            assert_eq!(gc.visits(), 0);
            assert_eq!(gc.storage(), kind);
            assert!(gc.hashed());
            assert_eq!(gc.string_hash(), if kind == Short { u32::MAX } else { 0 });
        }
    }

    #[test]
    fn incremental_colors_do_not_change_the_epoch_or_table_flags() {
        let owner = GCObject::new(LUA_TTABLE);
        let key = GCObject::new(LUA_VSHRSTR);
        owner.invalidate_index_flags();
        owner.remember_index_miss(1);
        owner.set_marked(true);
        owner.mark_reached();
        assert!(!owner.needs_back_barrier(&key));
        owner.finish_table_scan();
        assert!(owner.needs_back_barrier(&key));
        key.mark_reached();
        assert!(!owner.needs_back_barrier(&key));
        key.clear_color();
        assert!(owner.needs_back_barrier(&key));
        owner.gray_table();
        assert!(!owner.needs_back_barrier(&key));
        owner.finish_table_scan();
        owner.clear_color();
        assert!(owner.marked() && !key.marked());
        assert!(!owner.needs_back_barrier(&key));
        assert!(!owner.index_absent(0) && owner.index_absent(1));
    }

    #[test]
    fn table_metamethod_misses_are_independent_of_gc_and_capacity() {
        let mut gc = GCObject::new(LUA_TTABLE);
        assert!(gc.index_absent(0) && gc.index_absent(1));
        for event in 0..=1 {
            gc.invalidate_index_flags();
            gc.remember_index_miss(event);
            for epoch in [true, false, true] {
                gc.set_marked(epoch);
                gc.set_registered(true);
                gc.set_visits(2);
                gc.set_table_hash_size(256);
                gc.set_table_array_size(513);
                assert!(gc.index_absent(event));
                assert!(!gc.index_absent(1 - event));
                assert_eq!(gc.marked(), epoch);
            }
            gc.invalidate_index_flags();
            assert!(gc.marked() && gc.registered());
            assert_eq!(
                (gc.visits(), gc.table_hash_size(), gc.table_array_size()),
                (2, 256, 513)
            );
        }
    }

    #[test]
    fn remembered_set_and_finalization_are_independent() {
        let mut gc = GCObject::new(LUA_TTABLE);
        for bits in 0..=31 {
            let capacity = (1usize << bits) >> 1;
            for n in [0, 1, 2] {
                gc.set_visits(n);
                gc.set_registered(true);
                gc.set_table_array_size(1 << 31);
                gc.set_table_hash_size(capacity);
                assert_eq!(gc.visits(), n);
                gc.set_visits(2 - n);
                assert!(gc.registered());
                gc.set_registered(false);
                assert_eq!(gc.visits(), 2 - n);
                assert!(!gc.registered());
                assert_eq!(gc.table_hash_size(), capacity);
                assert_eq!(gc.table_array_size(), 1 << 31);
            }
        }
    }

    #[test]
    fn numeric_accessors_require_exact_tags_and_preserve_bits() {
        for bits in [
            0,
            (-0.0_f64).to_bits(),
            0x7ff8_0000_0000_0042,
            f64::INFINITY.to_bits(),
        ] {
            let n = TValue::float(f64::from_bits(bits));
            assert_eq!(n.as_float().unwrap().to_bits(), bits);
            assert_eq!(n.as_integer(), None);
        }
        for i in [i64::MIN, 0, i64::MAX] {
            let n = TValue::integer(i);
            assert_eq!(n.as_integer(), Some(i));
            assert_eq!(n.as_float(), None);
        }
        for other in [TValue::NIL, TValue::boolean(false), TValue::boolean(true)] {
            assert_eq!(other.as_integer(), None);
            assert_eq!(other.as_float(), None);
        }
    }

    #[test]
    fn stack_layout_and_close_link() {
        assert_eq!(size_of::<TValue>(), 16);
        assert_eq!(size_of::<StackValue>(), 16);
        assert_eq!(std::mem::offset_of!(StackValue, delta), 10);
        let mut slot = StackValue {
            delta: 37,
            ..StackValue::EMPTY
        };
        slot.set(TValue::integer(-24));
        assert_eq!(slot.get().as_integer(), Some(-24));
        assert_eq!(slot.delta, 37);
    }
}
