use super::{GCObject, RuntimeProto, TValue, UpVal};
use crate::ffi::lua::LUA_VLCL;
use std::cell::Cell;
#[repr(C)]
pub(crate) struct LClosure {
    next: *mut GCObject,
    tt: u8,
    marked: u8,
    count: u8,
    pub(super) gray: *mut GCObject,
    pub(in crate::core) prototype: *mut RuntimeProto,
    // A fixed-length array of cells follows the header in the allocation.
    captures: [Cell<*mut UpVal>; 0],
}

impl LClosure {
    pub(in crate::core) fn bytes(count: u8) -> usize {
        size_of::<Self>() + usize::from(count) * size_of::<*mut UpVal>()
    }

    /// Live, rooted closure with the tail initialized to null or live
    /// pointers. The token does not survive a GC or upvaluejoin.
    pub(in crate::core) unsafe fn capture(cl: *mut Self, i: usize) -> Option<*mut UpVal> {
        unsafe {
            if i >= usize::from((*cl).count) {
                return None;
            }
            let slots = (&raw mut (*cl).captures).cast::<Cell<*mut UpVal>>();
            let p = (*slots.add(i)).get();
            (!p.is_null()).then_some(p)
        }
    }
    /// Both objects are rooted. The caller applies the closure barrier
    /// before making any call that can trigger collection.
    pub(in crate::core) unsafe fn bind(cl: *mut Self, i: usize, uv: *mut UpVal) -> Option<()> {
        unsafe {
            if uv.is_null() || i >= usize::from((*cl).count) {
                return None;
            }
            let slots = (&raw mut (*cl).captures).cast::<Cell<*mut UpVal>>();
            (*slots.add(i)).set(uv);
            Some(())
        }
    }
}
impl TValue {
    #[inline]
    pub(crate) fn lua_closure(self) -> Option<*mut LClosure> {
        // SAFETY: collectable Lua closures store a pointer in the value union.
        (self.tt == (LUA_VLCL | 64)).then(|| unsafe { self.value.p.cast() })
    }
}
#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(size_of::<LClosure>() == 32);
    assert!(std::mem::offset_of!(LClosure, captures) == 32);
};

impl TValue {
    pub(crate) fn as_c_function(self) -> Option<crate::ffi::lua::lua_CFunction> {
        use crate::ffi::lua::{LUA_VCCL, LUA_VLCF};
        // SAFETY: the tag selects the function union member or rooted closure.
        match self.tt {
            LUA_VLCF => Some(unsafe { self.value.f }),
            t if t == LUA_VCCL | 64 => Some(unsafe { (*self.value.p.cast::<super::CClosure>()).f }),
            _ => None,
        }
    }
}
