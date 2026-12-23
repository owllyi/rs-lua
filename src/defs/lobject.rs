// Lua 5.5.1 lobject.h. See the upstream MIT notice.
// VM cells are private. Tag transitions initialize the new payload before
// publishing its tag. No Rust reference to a cell may survive reentry.
use crate::ffi::lua::*;
use std::ffi::c_void;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) union Value {
    pub gc: *mut GCObject,
    pub p: *mut c_void,
    pub f: lua_CFunction,
    pub i: lua_Integer,
    pub n: lua_Number,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct TValue {
    pub value: Value,
    pub tt: u8,
}

impl TValue {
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

    #[inline]
    pub fn as_integer(self) -> Option<lua_Integer> {
        // SAFETY: only integer-tagged cells activate the integer field.
        (self.tt == LUA_TNUMBER).then(|| unsafe { self.value.i })
    }

    #[inline]
    pub fn as_float(self) -> Option<lua_Number> {
        // SAFETY: only float-tagged cells activate the float field.
        (self.tt == LUA_VNUMFLT).then(|| unsafe { self.value.n })
    }
}

// The TBC distance belongs to the slot. Never form an &mut TValue covering
// the delta in its tail padding. All value writes go through set().
#[repr(C)]
pub(crate) struct StackValue {
    payload: Value,
    tag: u8,
    pub(crate) delta: u16,
}

impl StackValue {
    pub const EMPTY: Self = Self {
        payload: Value { i: 0 },
        tag: LUA_TNIL,
        delta: 0,
    };
    #[inline]
    pub fn get(&self) -> TValue {
        TValue {
            value: self.payload,
            tt: self.tag,
        }
    }
    #[inline]
    pub fn set(&mut self, v: TValue) {
        self.payload = v.value;
        self.tag = v.tt;
    }
    #[inline]
    pub fn set_nil(&mut self) {
        self.tag = LUA_TNIL;
    }
    /// Both slots are initialized in the current stack allocation. No
    /// intervening callback or mutation, and no outstanding slot borrows.
    #[inline]
    pub(crate) unsafe fn move_value(dst: *mut Self, src: *const Self) {
        // SAFETY: read ends before the write, including for MOVE A A.
        let v = unsafe { (*src).get() };
        unsafe { (*dst).set(v) }
    }
}

// Header view only. Concrete objects spell out the prefix so that the
// following object-specific fields may occupy offset 10 onwards.
#[repr(C)]
pub(crate) struct GCObject {
    pub next: *mut GCObject,
    pub tt: u8,
    pub marked: u8,
}

#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(size_of::<Value>() == 8);
    assert!(size_of::<TValue>() == 16);
    assert!(size_of::<StackValue>() == 16);
    assert!(std::mem::offset_of!(StackValue, tag) == 8);
    assert!(std::mem::offset_of!(StackValue, delta) == 10);
};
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

impl GCObject {
    pub(crate) fn new(tt: u8) -> Self {
        Self {
            next: std::ptr::null_mut(),
            tt,
            marked: 0,
        }
    }
}

impl TValue {
    /// p is a live object. Its first fields are the Lua common header.
    pub(crate) unsafe fn object(p: *mut GCObject) -> Self {
        Self {
            tt: unsafe { (*p).tt } | 64,
            value: Value { gc: p },
        }
    }
    #[inline]
    pub(crate) fn gc_object(self) -> Option<*mut GCObject> {
        (self.tt & 64 != 0).then(|| unsafe { self.value.gc })
    }
}
