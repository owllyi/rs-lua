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
pub(super) const OLD0: u8 = 2;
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
        really_mark(l, o)
    }
}

// Also revisits black OLD1 objects at the start of a minor collection.
unsafe fn really_mark(l: *mut lua_State, o: *mut GCObject) {
    unsafe {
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

/// lgc.c objsize and lstate.c luaE_threadsize. A partially initialized
/// thread has a null stack and no spare frames. Host extraspace immediately
/// precedes the thread and is part of the allocation.
unsafe fn object_size(o: *mut GCObject) -> usize {
    unsafe {
        match (*o).tt {
            LUA_VSHRSTR | LUA_VLNGSTR => super::lstring::string_bytes(o.cast()),
            LUA_TUPVAL => size_of::<UpVal>(),
            LUA_VLCL => LClosure::bytes(LClosure::count(o.cast()) as u8),
            LUA_VCCL => (*o.cast::<CClosure>()).gc_bytes(),
            LUA_TPROTO => (*o.cast::<RuntimeProto>()).gc_bytes(),
            LUA_TTABLE => (*o.cast::<Table>()).gc_bytes(),
            LUA_TUSERDATA => (*o.cast::<Udata>()).gc_bytes(),
            LUA_TTHREAD => {
                let t = o.cast::<lua_State>();
                let mut n = size_of::<usize>()
                    + size_of::<lua_State>()
                    + (*t).nci as usize * size_of::<super::lstate::CallInfo>();
                let base = (*t).stack.ptr;
                if !base.is_null() {
                    let slots =
                        (*t).stack_last.ptr.offset_from_unsigned(base) + super::lstate::EXTRA_STACK;
                    n += slots * size_of::<crate::defs::lobject::StackValue>();
                }
                n
            }
            _ => unreachable!("invalid GC object tag"),
        }
    }
}

/// Called after unlinking and blackening a closure. A null capture is
/// allowed until its binding has been published by pushclosure.
unsafe fn traverse_closure(l: *mut lua_State, o: *mut GCObject) -> usize {
    unsafe {
        match (*o).tt {
            LUA_VLCL => {
                let cl = o.cast::<LClosure>();
                mark(l, (*cl).prototype.cast());
                let count = LClosure::count(cl);
                for i in 0..count {
                    if let Some(uv) = LClosure::capture(cl, i) {
                        mark(l, uv.cast())
                    }
                }
                1 + count
            }
            LUA_VCCL => {
                let cl = o.cast::<CClosure>();
                let count = usize::from((*cl).count());
                for i in 0..count {
                    mark_value(l, *CClosure::slot(cl, i))
                }
                1 + count
            }
            _ => unreachable!("closure expected"),
        }
    }
}

unsafe fn revisit(l: *mut lua_State, o: *mut GCObject) {
    unsafe {
        let g = (*l).global;
        *gray_link(o) = (*g).grayagain;
        (*g).grayagain = o;
        (*o).marked &= !(WHITE | BLACK);
    }
}
unsafe fn genlink(l: *mut lua_State, o: *mut GCObject) {
    unsafe {
        match (*o).marked & AGE {
            5 => revisit(l, o),
            6 => (*o).marked = ((*o).marked & !AGE) | 4,
            _ => {}
        }
    }
}

unsafe fn traverse_thread(l: *mut lua_State, t: *mut lua_State) -> usize {
    unsafe {
        let g = (*l).global;
        if (*t).marked & AGE > 1 || (*g).gcstate == 0 {
            revisit(l, t.cast())
        }
        let mut slot = (*t).stack.ptr;
        if slot.is_null() {
            return 0;
        }
        while slot < (*t).top.ptr {
            mark_value(l, (*slot).get());
            slot = slot.add(1);
        }
        let mut uv = (*t).openupval;
        while !uv.is_null() {
            mark(l, uv.cast());
            uv = UpVal::next_open(uv);
        }
        if (*g).gcstate == ATOMIC {
            if !(*g).gcemergency {
                super::ldo::shrink_stack(t)
            }
            // Shrinking may have invalidated every previous slot address.
            slot = (*t).top.ptr;
            let end = (*t).stack_last.ptr.add(super::lstate::EXTRA_STACK);
            while slot < end {
                (*slot).set_nil();
                slot = slot.add(1);
            }
            if (*t).twups == t && !(*t).openupval.is_null() {
                (*t).twups = (*g).twups;
                (*g).twups = t;
            }
        }
        1 + (*t).top.ptr.offset_from_unsigned((*t).stack.ptr)
    }
}

/// Pop exactly one gray object. Marking its edges can prepend more work.
unsafe fn propagate(l: *mut lua_State) -> usize {
    unsafe {
        let g = (*l).global;
        let o = (*g).gray;
        (*o).marked |= BLACK;
        (*g).gray = *gray_link(o);
        match (*o).tt {
            LUA_VLCL | LUA_VCCL => traverse_closure(l, o),
            LUA_TTHREAD => traverse_thread(l, o.cast()),
            LUA_TUSERDATA => {
                let u = o.cast::<Udata>();
                mark(l, (*u).metatable.cast());
                let n = (*u).user_slots();
                for i in 0..n {
                    mark_value(l, *Udata::slot(u, i))
                }
                genlink(l, o);
                1 + n
            }
            LUA_TPROTO => {
                let p = &*o.cast::<RuntimeProto>();
                mark_value(l, p.source.value());
                for &v in p.constants.iter() {
                    mark_value(l, v)
                }
                for u in p.up.iter() {
                    mark_value(l, u.name.value())
                }
                for child in p.children.iter() {
                    mark_value(l, child.value())
                }
                for local in p.locals.iter() {
                    mark_value(l, local.name.value())
                }
                1 + p.constants.len() + p.up.len() + p.children.len() + p.locals.len()
            }
            LUA_TTABLE => traverse_table(l, o.cast()),
            _ => unreachable!("invalid gray list entry"),
        }
    }
}

mod weak;
use weak::traverse_table;

unsafe fn propagate_all(l: *mut lua_State) {
    unsafe {
        while !(*(*l).global).gray.is_null() {
            propagate(l);
        }
    }
}

mod atomic;
mod control;
mod finalizer;
mod generation;
mod sweep;
pub(crate) use control::GcRequest;
use control::{debt, emergency_impl};
pub(super) unsafe fn emergency(l: *mut lua_State) {
    unsafe { emergency_impl(l) }
}

pub(super) unsafe fn barrier_back(l: *mut lua_State, o: *mut GCObject, v: TValue) {
    unsafe {
        if (*o).marked & BLACK == 0 || v.tt & 64 == 0 || (*v.value.gc).marked & WHITE == 0 {
            return;
        }
        count_vm!(BackBarrier);
        let old = (*o).marked & AGE;
        if old == 6 {
            (*o).marked &= !BLACK
        } else {
            revisit(l, o)
        }
        if old > 1 {
            (*o).marked = ((*o).marked & !AGE) | 5
        }
    }
}
pub(super) use finalizer::register as check_finalizer;

#[inline]
pub(super) fn needs_barrier(owner: u8, child: u8) -> bool {
    owner & BLACK != 0 && child & WHITE != 0
}

impl super::lmem::Allocator {
    /// Table slots may be assigned by a raw writer without an active Lua
    /// frame. The allocation domain always belongs to the same universe.
    #[inline]
    pub(super) unsafe fn remember_write(self, owner: *mut GCObject, v: TValue) {
        count_vm!(RememberWrite);
        unsafe {
            if (*owner).marked & BLACK == 0 || v.tt & 64 == 0 || v.value.gc == owner {
                return;
            }
            let g = self.universe.get();
            barrier_back((*g).mainthread, owner, v);
        }
    }
}

/// luaC_fix is restricted to the freshly interned initialization strings.
pub(super) unsafe fn fix(l: *mut lua_State, p: *mut GCObject) {
    unsafe {
        let g = (*l).global;
        assert_eq!((*g).allgc, p);
        (*p).marked = ((*p).marked & !(WHITE | BLACK | AGE)) | 4;
        (*g).allgc = (*p).next;
        (*p).next = (*g).fixedgc;
        (*g).fixedgc = p;
    }
}

pub(super) unsafe fn shutdown(l: *mut lua_State) {
    unsafe {
        let g = (*l).global;
        (*g).gcstp = 4;
        if (*g).gckind == GEN_MINOR {
            generation::incremental(l, 0)
        }
        (*g).gckind = 0;
        atomic::separate(l, true);
        while !(*g).tobefnz.is_null() {
            finalizer::call(l)
        }
        (*g).complete = false;
        while (*g).allgc != l.cast() {
            let p = (*g).allgc;
            (*g).allgc = (*p).next;
            sweep::free(l, p);
        }
        while !(*g).fixedgc.is_null() {
            let p = (*g).fixedgc;
            (*g).fixedgc = (*p).next;
            sweep::free(l, p);
        }
    }
}

#[cfg(feature = "stack-probe")]
#[path = "lcheckmemory.rs"]
mod diagnostics;

#[cfg(test)]
pub(super) use generation::{OLD, OLD1, TOUCHED1, TOUCHED2};
#[cfg(test)]
pub(super) const NEW: u8 = 0;
#[cfg(test)]
pub(super) const SURVIVAL: u8 = 1;
