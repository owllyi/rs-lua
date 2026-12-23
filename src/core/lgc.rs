// Lua 5.5.1 lgc.h and lgc.c. Header fields are accessed separately:
// bytes after marked may be occupied by an object's type-specific data.
use super::{
    ldo::VmResult,
    lfunc::{CClosure, LClosure, RuntimeProto, UpVal},
    lstate::lua_State,
    ltable::Table,
    luserdata::Udata,
};
use crate::{
    defs::lobject::{GCObject, TValue},
    ffi::lua::*,
};
const WHITE: u8 = 3 << 3;
const BLACK: u8 = 1 << 5;
const AGE: u8 = 7;
const OLD0: u8 = 2;
const ATOMIC: u8 = 2;
const GEN_MINOR: u8 = 1;

/// Fresh block with a common header at offset zero. The caller initializes
/// all traceable fields before any following allocation or Lua operation.
pub(super) unsafe fn new_object(
    l: *mut lua_State,
    tag: u8,
    bytes: usize,
) -> VmResult<*mut GCObject> {
    unsafe {
        let g = (*l).global;
        let mut p = (*g).alloc.object::<GCObject>(tag, bytes);
        if p.is_null() && (*g).gcstopem.get() == 0 {
            emergency(l);
            p = (*g).alloc.object::<GCObject>(tag, bytes);
        }
        if p.is_null() {
            return Err(LUA_ERRMEM);
        }
        (*p).tt = tag;
        (*p).marked = (*g).currentwhite & WHITE;
        (*p).next = (*g).allgc;
        (*g).allgc = p;
        Ok(p)
    }
}

/// Only composite objects with an allocated gray link reach this function.
unsafe fn gray_link(o: *mut GCObject) -> *mut *mut GCObject {
    unsafe {
        match (*o).tt {
            LUA_VLCL => &raw mut (*o.cast::<LClosure>()).gray,
            LUA_VCCL => &raw mut (*o.cast::<CClosure>()).gray,
            LUA_TPROTO => &raw mut (*o.cast::<RuntimeProto>()).gray,
            LUA_TTHREAD => &raw mut (*o.cast::<lua_State>()).gclist,
            LUA_TTABLE => &raw mut (*o.cast::<Table>()).gray,
            LUA_TUSERDATA => Udata::gray_link(o.cast()),
            _ => unreachable!("object has no gray link"),
        }
    }
}

unsafe fn mark_value(l: *mut lua_State, v: TValue) {
    if v.tt & 64 != 0 {
        unsafe { mark(l, v.value.gc) }
    }
}

/// Nullable edge into this universe. Colors change before following
/// any child, including a userdata's metatable. This never allocates.
unsafe fn mark(l: *mut lua_State, o: *mut GCObject) {
    unsafe {
        if o.is_null() || (*o).marked & WHITE == 0 {
            return;
        }
        let g = (*l).global;
        (*g).gcmarked += object_size(o);
        (*o).marked &= !(WHITE | BLACK);
        match (*o).tt {
            LUA_VSHRSTR | LUA_VLNGSTR => (*o).marked |= BLACK,
            LUA_TUPVAL => {
                let uv = o.cast::<UpVal>();
                if !UpVal::is_open(uv) {
                    (*o).marked |= BLACK
                }
                mark_value(l, UpVal::read(uv))
            }
            LUA_TUSERDATA if (*o.cast::<Udata>()).user_slots() == 0 => {
                (*o).marked |= BLACK;
                mark(l, (*o.cast::<Udata>()).metatable.cast())
            }
            _ => {
                *gray_link(o) = (*g).gray;
                (*g).gray = o;
            }
        }
    }
}

/// Both objects are live. Called immediately after publishing an edge.
#[inline]
pub(super) unsafe fn object_barrier(l: *mut lua_State, owner: *mut GCObject, child: *mut GCObject) {
    unsafe {
        if (*owner).marked & BLACK == 0 || (*child).marked & WHITE == 0 {
            return;
        }
        let g = (*l).global;
        if (*g).gcstate <= ATOMIC {
            mark(l, child);
            if (*owner).marked & AGE > 1 {
                (*child).marked = ((*child).marked & !AGE) | OLD0
            }
        } else if (*g).gckind != GEN_MINOR {
            (*owner).marked = ((*owner).marked & !(WHITE | BLACK)) | ((*g).currentwhite & WHITE);
        }
    }
}

#[inline]
pub(super) unsafe fn upvalue_barrier(l: *mut lua_State, uv: *mut UpVal, v: TValue) {
    if v.tt & 64 != 0 {
        unsafe { object_barrier(l, uv.cast(), v.value.gc) }
    }
}

/// An open gray upvalue loses the implicit reference from the thread
/// when closed. Immediately replace it by a black object with a barrier.
pub(super) unsafe fn closed_upvalue(l: *mut lua_State, uv: *mut UpVal, v: TValue) {
    unsafe {
        let o = uv.cast::<GCObject>();
        if (*o).marked & WHITE == 0 {
            (*o).marked |= BLACK;
            upvalue_barrier(l, uv, v);
        }
    }
}
