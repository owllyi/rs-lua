use super::{GCObject, RuntimeProto, TValue, UpVal};
use crate::ffi::lua::LUA_VLCL;
use std::cell::Cell;
#[repr(C)]
pub(crate) struct LClosure {
    next: *mut GCObject,
    tt: u8,
    marked: u8,
    count: u8,
    pub(in crate::core) gray: *mut GCObject,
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

use super::{Value, lua_State};
use crate::core::{ldo::VmResult, lgc};
use crate::ffi::lua::{LUA_ERRRUN, LUA_TUPVAL};
use std::ptr::null_mut;

impl LClosure {
    pub(in crate::core) unsafe fn count(cl: *const Self) -> usize {
        unsafe { usize::from((*cl).count) }
    }
    /// The prototype remains rooted by the parent or loader. The caller
    /// publishes the returned value before the next allocation.
    pub(in crate::core) unsafe fn allocate(
        l: *mut lua_State,
        p: *mut RuntimeProto,
    ) -> VmResult<TValue> {
        unsafe {
            let count = u8::try_from((&(*p).up).len()).map_err(|_| LUA_ERRRUN)?;
            Self::allocate_count(l, p, count)
        }
    }
    unsafe fn allocate_count(
        l: *mut lua_State,
        p: *mut RuntimeProto,
        count: u8,
    ) -> VmResult<TValue> {
        unsafe {
            let cl = lgc::new_object(l, LUA_VLCL, Self::bytes(count))?.cast::<Self>();
            (*cl).count = count;
            (*cl).gray = null_mut();
            (*cl).prototype = p;
            let tail = (&raw mut (*cl).captures).cast::<Cell<*mut UpVal>>();
            for i in 0..usize::from(count) {
                tail.add(i).write(Cell::new(null_mut()));
            }
            Ok(TValue {
                tt: LUA_VLCL | 64,
                value: Value { p: cl.cast() },
            })
        }
    }
}

/// luaF_findupval. Only retain a register index across emergency collection.
/// The allocator cannot reenter Lua. A collector may unlink dead cells.
unsafe fn find_open(l: *mut lua_State, index: usize) -> VmResult<*mut UpVal> {
    unsafe {
        let head = &raw mut (*l).openupval;
        let slot = (*(*l).ci).func.ptr.add(index + 1);
        if let Ok(cell) = UpVal::find(head, slot) {
            return Ok(cell);
        }
        let p = lgc::new_object(l, LUA_TUPVAL, size_of::<UpVal>())?.cast::<UpVal>();
        let slot = (*(*l).ci).func.ptr.add(index + 1);
        match UpVal::find(head, slot) {
            Ok(cell) => {
                // Keep even an unused allocation traversable until sweep.
                UpVal::init_closed(p, TValue::NIL);
                return Ok(cell);
            }
            Err(link) => {
                UpVal::insert(p, link, slot);
                (*l).protected_through = (*l).protected_through.max(slot.addr());
            }
        }
        if (*l).twups == l {
            let g = (*l).global;
            (*l).twups = (*g).twups;
            (*g).twups = l;
        }
        Ok(p)
    }
}

/// lvm.c pushclosure. The caller exposes the full frame to the collector.
/// NULL captures are valid while a partially filled closure is rooted.
pub(crate) unsafe fn push_closure(
    l: *mut lua_State,
    p: *mut RuntimeProto,
    parent: *mut LClosure,
    a: usize,
) -> VmResult<()> {
    unsafe {
        let slots = usize::from((*(*parent).prototype).slots);
        if a >= slots {
            return Err(LUA_ERRRUN);
        }
        let value = LClosure::allocate(l, p)?;
        let cl = value.lua_closure().ok_or(LUA_ERRRUN)?;
        (*(*(*l).ci).func.ptr.add(a + 1)).set(value);
        for i in 0..LClosure::count(cl) {
            let [local, idx, _] = (&(*p).up)[i].info;
            let idx = usize::from(idx);
            let uv = match local {
                0 => LClosure::capture(parent, idx).ok_or(LUA_ERRRUN)?,
                1 if idx < slots => find_open(l, idx)?,
                _ => return Err(LUA_ERRRUN),
            };
            LClosure::bind(cl, i, uv).ok_or(LUA_ERRRUN)?;
            lgc::object_barrier(l, cl.cast(), uv.cast());
        }
        Ok(())
    }
}

// The loader knows the main closure arity before reading its descriptors.
// Leave its cells null while decoding, then initialize after the arity check.
impl lua_State {
    pub(in crate::core) fn allocate_lclosure(&mut self, proto: TValue, n: u8) -> Option<TValue> {
        unsafe { LClosure::allocate_count(self, proto.proto()?, n).ok() }
    }
    pub(in crate::core) fn init_lclosure(&mut self, f: TValue) -> Option<TValue> {
        let cl = f.lua_closure()?;
        self.building(f, |s| unsafe {
            let n = LClosure::count(cl);
            if n != (&(*(*cl).prototype).up).len() {
                return None;
            }
            for i in 0..n {
                let uv = lgc::new_object(s, LUA_TUPVAL, size_of::<UpVal>())
                    .ok()?
                    .cast::<UpVal>();
                UpVal::init_closed(uv, TValue::NIL);
                LClosure::bind(cl, i, uv)?;
                lgc::object_barrier(s, cl.cast(), uv.cast());
            }
            // lapi.c lua_load assigns the registry global table to the first
            // upvalue, even for a stripped binary with no upvalue names.
            if n != 0 {
                let env = (*s.registry().table()?).luaH_getint(2);
                let uv = LClosure::capture(cl, 0)?;
                UpVal::set(uv, env);
                lgc::upvalue_barrier(s, uv, env);
            }
            Some(f)
        })
    }
}
