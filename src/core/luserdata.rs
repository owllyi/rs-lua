//! Host-owned, stable userdata storage. Each public data pointer follows
//! all user values in the same allocation and stays valid until collection.
use super::{lgc::Heap, lmem::Allocator, lstate::lua_State, ltable::Table};
use crate::{
    defs::lobject::{GCObject, TValue},
    ffi::lua::*,
};
use std::{
    ffi::{c_int, c_void},
    ptr::null_mut,
};

// Incremental sweep can interleave writes with visits to surviving
// userdata. Their gray link is free after atomic, until the next mark.
#[repr(u32)]
pub(super) enum Sweep {
    Done = 0,
    Pending = 1 << 16,
    Queued = 2 << 16,
}

#[repr(C)]
pub(crate) struct Udata {
    gc: GCObject,
    len: usize,
    pub(super) metatable: *mut Table,
}

// Only objects with user values need a gray link. User slots begin
// immediately after it. Round the following byte payload up separately.
// A Rust-owned object has a private trailer instead of public user
// values. The pointer returned by lua_touserdata is past that trailer.
// No C userdata, including a metatable transplant, can acquire this tag.
#[cfg(feature = "rust-api")]
type Owner = std::rc::Rc<crate::rust_api::Object>;

impl Udata {
    // The count is set once, before linking. Neither updates to the
    // collector state nor the RNG marker may change the payload offset.
    const COUNT: u32 = u16::MAX as u32;
    const SWEEP: u32 = 3 << 16;
    #[cfg(feature = "rust-api")]
    const NATIVE: u32 = 1 << 19;
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    const RNG: u32 = 1 << 30;

    #[inline]
    pub(super) fn user_slots(&self) -> usize {
        (self.gc.userdata_aux().get() & Self::COUNT) as usize
    }
    #[inline]
    pub(super) fn sweep_pending(&self) -> bool {
        debug_assert!(self.user_slots() != 0);
        self.gc.userdata_aux().get() & Self::SWEEP == Sweep::Pending as u32
    }
    #[inline]
    pub(super) fn set_sweep(&mut self, sweep: Sweep) {
        let bits = self.gc.userdata_aux();
        debug_assert!(self.user_slots() != 0);
        bits.set((bits.get() & !Self::SWEEP) | sweep as u32);
    }
    #[inline]
    pub(super) fn metatable(&self) -> TValue {
        TValue::table_or_nil(self.metatable)
    }
    // debug.setupvalue can replace any captured userdata. The bytes of a
    // host allocation need not be initialized as a Rust library state.
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    pub(crate) fn mark_rng(&mut self) {
        let bits = self.gc.userdata_aux();
        bits.set(bits.get() | Self::RNG);
    }
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    #[inline]
    pub(crate) fn is_rng(&self) -> bool {
        self.gc.userdata_aux().get() & Self::RNG != 0
    }

    pub(super) fn gc_bytes(&self) -> usize {
        Self::offset(self.gc.userdata_aux().get()) + self.len
    }

    // The supported x86-64 SDK's LUAI_MAXALIGN includes long double.
    fn offset(bits: u32) -> usize {
        #[cfg(feature = "rust-api")]
        if bits == Self::NATIVE {
            return (size_of::<Self>() + size_of::<Owner>()).next_multiple_of(16);
        }
        let count = (bits & Self::COUNT) as usize;
        let extra = if count == 0 {
            0
        } else {
            size_of::<*mut GCObject>() + count * size_of::<TValue>()
        };
        (size_of::<Self>() + extra).next_multiple_of(16)
    }
    #[inline]
    pub(crate) unsafe fn len(p: *mut Self) -> usize {
        // SAFETY: the length is fixed before linking for every format.
        unsafe { (*p).len }
    }
    #[inline]
    pub(super) unsafe fn gray_link(p: *mut Self) -> *mut *mut GCObject {
        // SAFETY: only full headers with user values can be queued.
        unsafe {
            assert!((*p).user_slots() != 0);
            p.add(1).cast::<*mut GCObject>()
        }
    }
    pub(crate) unsafe fn data(p: *mut Self) -> *mut c_void {
        unsafe {
            p.byte_add(Self::offset((*p).gc.userdata_aux().get()))
                .cast()
        }
    }
    pub(crate) unsafe fn slot(p: *mut Self, n: usize) -> *mut TValue {
        // SAFETY: callers checked n against user_slots, so the link exists.
        unsafe {
            debug_assert!(n < (*p).user_slots());
            Self::gray_link(p).add(1).cast::<TValue>().add(n)
        }
    }
    pub(super) unsafe fn traverse(p: *mut Self, h: &mut Heap) {
        unsafe {
            h.mark((*p).metatable());
            for i in 0..(*p).user_slots() {
                h.mark(Self::slot(p, i).read());
            }
        }
    }
    #[cfg(feature = "rust-api")]
    pub(crate) unsafe fn native(p: *mut Self) -> Option<Owner> {
        // SAFETY: only new_native_userdata installs the tag and along
        // with it a live Rc. The caller pins p until the clone completes.
        unsafe {
            ((*p).gc.userdata_aux().get() == Self::NATIVE)
                .then(|| (*p.add(1).cast::<Owner>()).clone())
        }
    }

    pub(super) unsafe fn free(p: *mut Self, alloc: Allocator) {
        unsafe {
            #[cfg(feature = "rust-api")]
            if (*p).gc.userdata_aux().get() == Self::NATIVE {
                // Exactly one owner leaves this allocation, even if the
                // metatable was changed or __gc skipped on VM close.
                crate::rust_api::drop_at_boundary(p.add(1).cast::<Owner>().read());
            }
            let size = Self::offset((*p).gc.userdata_aux().get()) + Self::len(p);
            alloc.resize(p.cast::<u8>(), size, 0);
        }
    }
}

impl TValue {
    pub fn userdata(self) -> Option<*mut Udata> {
        (self.tt == LUA_TUSERDATA | 64).then(|| unsafe { self.value.p.cast() })
    }
    pub fn user_pointer(self) -> Option<*mut c_void> {
        if self.tt == LUA_TLIGHTUSERDATA {
            Some(unsafe { self.value.p })
        } else {
            self.userdata().map(|p| unsafe { Udata::data(p) })
        }
    }
}

impl lua_State {
    pub fn luaS_newudata(&mut self, len: usize, count: usize) -> Option<TValue> {
        if count >= i16::MAX as usize {
            return None;
        }
        let bits = count as u32;
        self.alloc_userdata(bits, len, |p| {
            // SAFETY: the descriptor reserves a link and every user value
            // before the payload. Nothing can access p until after init.
            unsafe {
                if count != 0 {
                    Udata::gray_link(p).write(null_mut());
                }
                for i in 0..count {
                    Udata::slot(p, i).write(TValue::NIL);
                }
            }
        })
    }

    #[cfg(feature = "rust-api")]
    pub(crate) fn new_native_userdata(&mut self, owner: &Owner) -> Option<TValue> {
        self.alloc_userdata(Udata::NATIVE, 0, |p| {
            // SAFETY: this format has a private, pointer-aligned Rc slot.
            unsafe { p.add(1).cast::<Owner>().write(owner.clone()) };
        })
    }

    fn alloc_userdata(
        &mut self,
        bits: u32,
        len: usize,
        init: impl FnOnce(*mut Udata),
    ) -> Option<TValue> {
        let size = Udata::offset(bits).checked_add(len)?;
        // SAFETY: both private constructors compute their size using this
        // descriptor, then populate the complete object before linking it.
        unsafe {
            let p = self.alloc.object::<Udata>(LUA_TUSERDATA, size);
            if p.is_null() {
                return None;
            }
            let gc = GCObject::new(LUA_TUSERDATA);
            gc.userdata_aux().set(bits);
            p.write(Udata {
                gc,
                len,
                metatable: null_mut(),
            });
            init(p);
            Some(self.heap.link(p.cast()))
        }
    }
}

#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_newuserdatauv(
    l: *mut lua_State,
    len: usize,
    n: c_int,
    out: *mut *mut c_void,
) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    if len > isize::MAX as usize - Udata::offset(n.clamp(0, i16::MAX as c_int) as u32)
        && let Some(v) = s.luaS_newlstr(b"memory allocation error: block too big")
    {
        s.push(v);
        return LUA_ERRRUN;
    }
    let Some(v) = s.try_alloc(|s| s.luaS_newudata(len, n as usize)) else {
        s.push(s.heap.memerrmsg);
        return 4;
    };
    s.push(v);
    s.luaC_checkGC();
    unsafe { out.write(v.user_pointer().unwrap()) };
    0
}

pub(crate) fn get_user_value(s: &mut lua_State, idx: c_int, n: c_int) -> c_int {
    if let Some(p) = s.value(idx).and_then(TValue::userdata)
        && n > 0
        && n as usize <= unsafe { (*p).user_slots() }
    {
        let v = unsafe { Udata::slot(p, n as usize - 1).read() };
        s.push(v);
        c_int::from(v.tt & 15)
    } else {
        s.push(TValue::NIL);
        LUA_TNONE
    }
}
pub(crate) fn set_user_value(s: &mut lua_State, idx: c_int, n: c_int) -> c_int {
    let obj = s.value(idx).and_then(TValue::userdata);
    s.top -= 1;
    if let Some(p) = obj
        && n > 0
        && n as usize <= unsafe { (*p).user_slots() }
    {
        let v = s.slot(s.top);
        unsafe {
            s.alloc.remember_write(p.cast(), v);
            Udata::slot(p, n as usize - 1).write(v);
        }
        // SAFETY: p is the userdata validated above. It remains rooted.
        unsafe { s.heap.user_barrier(p, v) };
        1
    } else {
        0
    }
}
pub(crate) fn object_pointer(s: &lua_State, idx: c_int) -> *const c_void {
    let Some(v) = s.value(idx) else {
        return std::ptr::null();
    };
    if let Some(t) = v.as_thread() {
        return t.cast();
    }
    if let Some(p) = v.user_pointer() {
        return p;
    }
    if v.tt == LUA_VLCF {
        return unsafe { v.value.f } as *const c_void;
    }
    v.gc_object().map_or(std::ptr::null(), |p| p.cast())
}

#[cfg(any(feature = "c-api", feature = "rust-api"))]
#[cfg(any(feature = "c-api", not(feature = "rust-api")))]
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn rs_aux_udata(
    l: *mut lua_State,
    idx: c_int,
    name: *const std::ffi::c_char,
    check: c_int,
    out: *mut *mut c_void,
) -> c_int {
    let l = crate::core::active::resolve(l);
    unsafe { rs_aux_udata_impl(l, idx, name, check, out) }
}

#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) unsafe fn rs_aux_udata_impl(
    l: *mut lua_State,
    idx: c_int,
    name: *const std::ffi::c_char,
    check: c_int,
    out: *mut *mut c_void,
) -> c_int {
    let name = unsafe { std::ffi::CStr::from_ptr(name) }.to_bytes();
    let s = unsafe { &mut *l };
    unsafe { out.write(null_mut()) }
    if let Some(v) = s.value(idx)
        && let Some(p) = v.user_pointer()
        && !p.is_null()
    {
        let mt = s.metatable(v);
        if mt.tt != LUA_TNIL {
            let reg = s.registry;
            let Some(key) = s.luaS_newlstr(name) else {
                return super::lvm::runtime::memory(s);
            };
            s.push(mt);
            let expected = match unsafe { super::ltm::luaV_get(l, reg, key) } {
                Ok(v) => v,
                Err(code) => return code,
            };
            unsafe {
                (*l).top -= 1;
            }
            if mt.raw_equal(expected) {
                unsafe { out.write(p) };
                return 0;
            }
        }
    }
    if check != 0 {
        unsafe { crate::libs::lcheck::type_error(l, idx, name) }
    } else {
        0
    }
}

#[cfg(feature = "stack-probe")]
impl Udata {
    pub(super) unsafe fn check_entries(p: *mut Self, check: impl Fn(TValue) -> bool) -> bool {
        // SAFETY: the walk has verified a live userdata allocation. Slots
        // precede its opaque byte buffer and are all initialized at creation.
        unsafe {
            check((*p).metatable())
                && (0..(*p).user_slots()).all(|i| check(Self::slot(p, i).read()))
        }
    }
}

#[cfg(all(
    test,
    any(feature = "c-api", feature = "rust-api"),
    target_pointer_width = "64"
))]
mod tests {
    use super::*;

    #[test]
    fn p0_userdata_allocation_formats_are_disjoint() {
        assert_eq!(size_of::<Udata>(), 32);
        assert_eq!(Udata::offset(0), 32);
        assert_eq!(Udata::offset(Udata::RNG), 32);
        #[cfg(feature = "rust-api")]
        assert_eq!(Udata::offset(Udata::NATIVE), 48);
        for n in [1, 2, 8, 255, i16::MAX as usize - 1] {
            let bits = n as u32;
            for state in [Sweep::Done, Sweep::Pending, Sweep::Queued] {
                let stored = bits | state as u32;
                assert_eq!(Udata::offset(stored), 48 + 16 * n);
                #[cfg(feature = "rust-api")]
                assert_ne!(stored, Udata::NATIVE);
            }
        }
    }
}
