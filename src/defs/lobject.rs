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
