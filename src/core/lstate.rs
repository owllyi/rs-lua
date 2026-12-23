// Lua 5.5.1 lstate.h and lstate.c. See upstream MIT notice.
use super::lmem::Allocator;
use crate::defs::{lobject::StackValue, lopcodes::Instruction};
use crate::ffi::lua::lua_KFunction;
use std::{ffi::c_int, ptr::null_mut};

pub(crate) type StkId = *mut StackValue;

#[repr(C)]
pub(crate) union StkIdRel {
    pub ptr: StkId,
    pub offset: isize,
}

impl StkIdRel {
    /// The slot is live in the allocation rooted at origin (or one past).
    /// Until restore, the only active member is offset.
    pub(super) unsafe fn save(&mut self, origin: StkId) {
        self.offset = unsafe { self.ptr.byte_offset_from(origin) };
    }
    /// The saved byte displacement fits in the new allocation, including
    /// its one-past position. Derive even same-address moves from new_base.
    pub(super) unsafe fn restore(&mut self, new_base: StkId) {
        self.ptr = unsafe { new_base.byte_offset(self.offset) };
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct LuaFrame {
    pub savedpc: *const Instruction,
    pub trap: c_int,
    pub nextraargs: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct HostFrame {
    pub k: Option<lua_KFunction>,
    pub old_errfunc: isize,
    pub ctx: isize,
}

#[repr(C)]
pub(super) union FrameState {
    pub lua: LuaFrame,
    pub host: HostFrame,
}

#[repr(C)]
pub(super) union Transfer {
    pub funcidx: c_int,
    pub nyield: c_int,
    pub nres: c_int,
}

#[repr(C)]
pub(crate) struct CallInfo {
    pub(super) func: StkIdRel,
    pub(super) top: StkIdRel,
    pub(super) previous: *mut Self,
    pub(super) next: *mut Self,
    pub(super) state: FrameState,
    pub(super) transfer: Transfer,
    pub(super) status: u32,
}

impl CallInfo {
    pub(super) const C: u32 = 1 << 15;
    pub(super) const FRESH: u32 = 1 << 16;
    pub(super) const CLSRET: u32 = 1 << 17;
    pub(super) const TBC: u32 = 1 << 18;
    pub(super) const OAH: u32 = 1 << 19;
    pub(super) const HOOKED: u32 = 1 << 20;
    pub(super) const YPCALL: u32 = 1 << 21;
    pub(super) const TAIL: u32 = 1 << 22;
    pub(super) const HOOKYIELD: u32 = 1 << 23;
    pub(super) const FIN: u32 = 1 << 24;

    #[inline]
    pub(super) fn wanted(&self) -> c_int {
        (self.status & 255) as c_int - 1
    }
    #[inline]
    pub(super) fn is_lua(&self) -> bool {
        self.status & Self::C == 0
    }

    pub(super) fn sentinel(func: StkId, top: StkId) -> Self {
        Self {
            func: StkIdRel { ptr: func },
            top: StkIdRel { ptr: top },
            previous: null_mut(),
            next: null_mut(),
            state: FrameState {
                host: HostFrame {
                    k: None,
                    old_errfunc: 0,
                    ctx: 0,
                },
            },
            transfer: Transfer { nres: 0 },
            status: Self::C,
        }
    }

    /// Exclusively owned, fixed-address active list. No callbacks until the
    /// matching restore. Only initialized frames through base_ci participate.
    pub(super) unsafe fn save_chain(mut ci: *mut Self, origin: StkId) {
        while !ci.is_null() {
            unsafe {
                (*ci).func.save(origin);
                (*ci).top.save(origin);
                ci = (*ci).previous;
            }
        }
    }
    /// The list is unchanged since save_chain. All slots fit the replacement
    /// stack, or the original stack after a failed allocation.
    pub(super) unsafe fn restore_chain(mut ci: *mut Self, base: StkId) {
        while !ci.is_null() {
            unsafe {
                (*ci).func.restore(base);
                (*ci).top.restore(base);
                if (*ci).is_lua() {
                    (*ci).state.lua.trap = 1;
                }
                ci = (*ci).previous;
            }
        }
    }

    /// Exclusive chain access. The allocator cannot reenter. A null return
    /// leaves the old chain intact. The owner handles emergency retry and
    /// records nci only after insertion succeeds.
    pub(super) unsafe fn extend(ci: *mut Self, alloc: Allocator) -> *mut Self {
        let node = unsafe { alloc.resize::<Self>(null_mut(), 0, 1) };
        if !node.is_null() {
            // SAFETY: stable unique allocation. Publish last. This node
            // remains inactive until the caller initializes the frame.
            unsafe {
                let next = (*ci).next;
                let mut item = Self::sentinel(null_mut(), null_mut());
                item.previous = ci;
                item.next = next;
                node.write(item);
                if !next.is_null() {
                    (*next).previous = node;
                }
                (*ci).next = node;
            }
        }
        node
    }

    /// All nodes after ci are spare and have no outstanding references.
    /// Return the number released for the thread's nci counter.
    pub(super) unsafe fn release_spares(mut ci: *mut Self, alloc: Allocator, half: bool) -> usize {
        let mut n = 0;
        // SAFETY: each victim is detached before returning its allocation.
        unsafe {
            if half {
                ci = (*ci).next;
            }
            while !ci.is_null() {
                let victim = (*ci).next;
                if victim.is_null() {
                    break;
                }
                let next = (*victim).next;
                (*ci).next = next;
                if !next.is_null() {
                    (*next).previous = ci;
                }
                alloc.resize(victim, 1, 0);
                n += 1;
                if half {
                    ci = next;
                }
            }
        }
        n
    }
}

#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(size_of::<CallInfo>() == 64);
    assert!(std::mem::offset_of!(CallInfo, state) == 32);
    assert!(std::mem::offset_of!(CallInfo, transfer) == 56);
    assert!(std::mem::offset_of!(CallInfo, status) == 60);
};

use super::lfunc::UpVal;
use crate::defs::lobject::GCObject;
use std::ffi::c_void;
pub(super) const EXTRA_STACK: usize = 5;
pub(super) const LUAI_MAXSTACK: usize = 1_000_000;
pub(super) const ERRORSTACKSIZE: usize = LUAI_MAXSTACK + 200;

// Prefix follows lstate.h. All embedded links are constructed in place.
// The host extension follows this prefix; extra space immediately precedes it.
#[repr(C)]
pub(crate) struct lua_State {
    pub(super) next: *mut GCObject,
    pub(super) tt: u8,
    pub(super) marked: u8,
    pub(super) allowhook: u8,
    pub(super) status: u8,
    pub(super) top: StkIdRel,
    pub(super) global: *mut SharedState,
    pub(super) ci: *mut CallInfo,
    pub(super) stack_last: StkIdRel,
    pub(super) stack: StkIdRel,
    pub(super) openupval: *mut UpVal,
    pub(super) tbclist: StkIdRel,
    pub(super) gclist: *mut GCObject,
    pub(super) twups: *mut Self,
    pub(super) error_boundary: *mut c_void,
    pub(super) base_ci: CallInfo,
    pub(super) hook: Option<super::lhooks::Hook>,
    pub(super) errfunc: isize,
    pub(super) ncalls: u32,
    pub(super) oldpc: c_int,
    pub(super) nci: c_int,
    pub(super) basehookcount: c_int,
    pub(super) hookcount: c_int,
    pub(super) hookmask: c_int,
    pub(super) ftransfer: c_int,
    pub(super) ntransfer: c_int,
    #[cfg(feature = "rust-api")]
    pub(super) native: super::lresume::Native,
}

#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(std::mem::offset_of!(lua_State, ci) == 32);
    assert!(std::mem::offset_of!(lua_State, twups) == 80);
    assert!(std::mem::offset_of!(lua_State, base_ci) == 96);
    assert!(std::mem::offset_of!(lua_State, hookmask) == 196);
    assert!(size_of::<lua_State>() == if cfg!(feature = "rust-api") { 232 } else { 208 });
};
