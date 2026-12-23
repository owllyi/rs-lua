// Lua 5.5.1 lstate.h and lstate.c. See upstream MIT notice.
use super::lmem::Allocator;
use super::lvm::runtime::SavedPc;
use crate::defs::lobject::StackValue;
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
    pub savedpc: SavedPc,
    pub trap: c_int,
    pub nextraargs: c_int,
    pub program: super::lvm::validate::Program,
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
// ltests.h uses a smaller stack for the private API suite. Only its
// dedicated probe build opts in. Public ABI indices stay unchanged.
pub(crate) const LUAI_MAXSTACK: usize = if cfg!(feature = "api-probe")
    && option_env!("RS_LUA_LTESTS_STACK").is_some()
{
    68_000
} else {
    1_000_000
};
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
    // Upper bound on all captured and to-be-closed stack addresses.
    // Comparison only, never converted back to a pointer.
    pub(super) protected_through: usize,
    #[cfg(feature = "rust-api")]
    pub(crate) native: super::lresume::Native,
}

#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(std::mem::offset_of!(lua_State, ci) == 32);
    assert!(std::mem::offset_of!(lua_State, twups) == 80);
    assert!(std::mem::offset_of!(lua_State, base_ci) == 96);
    assert!(std::mem::offset_of!(lua_State, hookmask) == 196);
    assert!(size_of::<lua_State>() == if cfg!(feature = "rust-api") { 240 } else { 216 });
};

// lstate.h global_State. Threads share this allocation and never carry
// duplicate heap state. Lists are intrusive and are initialized empty.
use super::{
    lgcparams::GcParams,
    lstring::{StringTable, TString},
    ltable::Table,
};
use crate::defs::lobject::TValue;
use crate::ffi::lua::{lua_CFunction, lua_WarnFunction};
use std::cell::Cell;

pub(super) struct SharedState {
    pub(super) alloc: Allocator,
    pub(super) gcmarked: usize,
    pub(super) gcmajorminor: usize,
    pub(super) gc_threshold: usize,
    pub(super) complete: bool,
    pub(super) strings: StringTable,
    pub(super) registry: TValue,
    pub(super) seed: u32,
    pub(super) gcparams: GcParams,
    pub(super) currentwhite: u8,
    pub(super) gcstate: u8,
    pub(super) gckind: u8,
    pub(super) gcstopem: Cell<u8>,
    pub(super) gcstp: u8,
    pub(super) gcemergency: bool,
    pub(super) allgc: *mut GCObject,
    pub(super) sweepgc: *mut *mut GCObject,
    pub(super) finobj: *mut GCObject,
    pub(super) gray: *mut GCObject,
    pub(super) grayagain: *mut GCObject,
    pub(super) weak: *mut GCObject,
    pub(super) ephemeron: *mut GCObject,
    pub(super) allweak: *mut GCObject,
    pub(super) tobefnz: *mut GCObject,
    pub(super) fixedgc: *mut GCObject,
    pub(super) survival: *mut GCObject,
    pub(super) old1: *mut GCObject,
    pub(super) reallyold: *mut GCObject,
    pub(super) firstold1: *mut GCObject,
    pub(super) finobjsur: *mut GCObject,
    pub(super) finobjold1: *mut GCObject,
    pub(super) finobjrold: *mut GCObject,
    pub(super) twups: *mut lua_State,
    pub(super) panic: Option<lua_CFunction>,
    pub(super) memerrmsg: *mut TString,
    pub(super) tm_names: [TValue; 25],
    pub(super) mt: [*mut Table; 9],
    pub(super) warnf: Option<lua_WarnFunction>,
    pub(super) ud_warn: *mut c_void,
    pub(super) mainthread: *mut lua_State,
    #[cfg(feature = "c-api")]
    pub(super) libraries: crate::libs::loadlib::Libraries,
    pub(super) active: *const super::active::Entry,
    #[cfg(feature = "rust-api")]
    pub(super) roots: Option<std::rc::Rc<crate::rust_api::Roots>>,
}

impl SharedState {
    pub(super) fn new(alloc: Allocator, seed: u32) -> Self {
        Self {
            alloc,
            seed,
            gcmarked: 0,
            gcmajorminor: 0,
            gc_threshold: 0,
            complete: false,
            strings: StringTable::new(),
            registry: TValue::NIL,
            gcparams: GcParams::default(),
            currentwhite: 1 << 3,
            gcstate: 8,
            gckind: 0,
            gcstopem: Cell::new(0),
            gcstp: 2,
            gcemergency: false,
            allgc: null_mut(),
            sweepgc: null_mut(),
            finobj: null_mut(),
            gray: null_mut(),
            grayagain: null_mut(),
            weak: null_mut(),
            ephemeron: null_mut(),
            allweak: null_mut(),
            tobefnz: null_mut(),
            fixedgc: null_mut(),
            survival: null_mut(),
            old1: null_mut(),
            reallyold: null_mut(),
            firstold1: null_mut(),
            finobjsur: null_mut(),
            finobjold1: null_mut(),
            finobjrold: null_mut(),
            twups: null_mut(),
            panic: None,
            memerrmsg: null_mut(),
            tm_names: [TValue::NIL; 25],
            mt: [null_mut(); 9],
            warnf: None,
            ud_warn: null_mut(),
            mainthread: null_mut(),
            #[cfg(feature = "c-api")]
            libraries: Default::default(),
            active: std::ptr::null(),
            #[cfg(feature = "rust-api")]
            roots: None,
        }
    }
}

// C API extraspace is always the word immediately before the lua_State.
// Both main and secondary threads must remain stationary after preinit.
#[repr(C)]
pub(super) struct ThreadBlock {
    extra: std::mem::MaybeUninit<usize>,
    pub(super) thread: lua_State,
}
const _: () = assert!(std::mem::offset_of!(ThreadBlock, thread) == size_of::<usize>());

impl lua_State {
    /// A fresh allocation, not yet linked into the collector. Explicit
    /// initialization also makes the optional Rust continuation droppable.
    pub(super) unsafe fn preinit(t: *mut Self, g: *mut SharedState) {
        unsafe {
            (&(*g).alloc).universe.set(g);
            t.write(Self {
                next: null_mut(),
                tt: crate::ffi::lua::LUA_TTHREAD,
                marked: (*g).currentwhite,
                allowhook: 1,
                status: 0,
                top: StkIdRel { ptr: null_mut() },
                global: g,
                ci: null_mut(),
                stack_last: StkIdRel { ptr: null_mut() },
                stack: StkIdRel { ptr: null_mut() },
                openupval: null_mut(),
                tbclist: StkIdRel { ptr: null_mut() },
                protected_through: 0,
                gclist: null_mut(),
                twups: t,
                error_boundary: null_mut(),
                base_ci: CallInfo::sentinel(null_mut(), null_mut()),
                hook: None,
                errfunc: 0,
                ncalls: 0,
                oldpc: 0,
                nci: 0,
                basehookcount: 0,
                hookcount: 0,
                hookmask: 0,
                ftransfer: 0,
                ntransfer: 0,
                #[cfg(feature = "rust-api")]
                native: Default::default(),
            });
        }
    }

    /// The thread is rooted and preinitialized. Failure leaves no stack
    /// allocation or linked frames for the collector to inspect.
    pub(super) unsafe fn init_stack(t: *mut Self) -> super::ldo::VmResult<()> {
        use crate::ffi::lua::{LUA_ERRMEM, LUA_MINSTACK};
        const SIZE: usize = 2 * LUA_MINSTACK;
        unsafe {
            let alloc = (*(*t).global).alloc;
            let p = alloc.resize::<StackValue>(null_mut(), 0, SIZE + EXTRA_STACK);
            if p.is_null() {
                return Err(LUA_ERRMEM);
            }
            for i in 0..SIZE + EXTRA_STACK {
                p.add(i).write(StackValue::EMPTY)
            }
            (*t).stack.ptr = p;
            (*t).tbclist.ptr = p;
            (*t).protected_through = p.addr();
            (*t).stack_last.ptr = p.add(SIZE);
            (*t).base_ci = CallInfo::sentinel(p, p.add(1 + LUA_MINSTACK));
            (*t).ci = &raw mut (*t).base_ci;
            (*t).top.ptr = p.add(1);
            Ok(())
        }
    }

    /// No remaining active users. The main thread is embedded in the
    /// universe and only releases its stack through this function.
    pub(super) unsafe fn free_stack(t: *mut Self) {
        unsafe {
            let base = (*t).stack.ptr;
            if base.is_null() {
                return;
            }
            super::lfunc::close_upvalues(t, base);
            let alloc = (*(*t).global).alloc;
            (*t).ci = &raw mut (*t).base_ci;
            CallInfo::release_spares((*t).ci, alloc, false);
            (*t).nci = 0;
            let count = (*t).stack_last.ptr.offset_from_unsigned(base) + EXTRA_STACK;
            alloc.resize(base, count, 0);
            (*t).stack.ptr = null_mut();
            (*t).ci = null_mut();
        }
    }

    pub(super) unsafe fn free_thread(t: *mut Self) {
        unsafe {
            let alloc = (*(*t).global).alloc;
            Self::free_stack(t);
            let block = t.byte_sub(size_of::<usize>()).cast::<ThreadBlock>();
            std::ptr::drop_in_place(t);
            alloc.resize(block, 1, 0);
        }
    }
}

mod stack;
pub(crate) use stack::move_values;

impl lua_State {
    pub(crate) fn allocator(&self) -> Allocator {
        unsafe { (*self.global).alloc }
    }
    pub(crate) fn seed(&self) -> u32 {
        unsafe { (*self.global).seed }
    }
    pub(crate) fn registry(&self) -> TValue {
        unsafe { (*self.global).registry }
    }
    pub(crate) fn try_alloc<T>(
        &mut self,
        mut request: impl FnMut(&mut Self) -> Option<T>,
    ) -> Option<T> {
        if let Some(v) = request(self) {
            return Some(v);
        }
        unsafe {
            let g = self.global;
            if !(*g).complete || (*g).gcstopem.get() != 0 || (*g).gcemergency {
                return None;
            }
            super::lgc::emergency(self);
        }
        request(self)
    }
    pub(crate) fn building<T>(&mut self, v: TValue, f: impl FnOnce(&mut Self) -> T) -> T {
        let l = self as *mut Self;
        unsafe { super::active::scope(l, &[v], || f(&mut *l)) }
    }
    /// Install an initialized, previously unpublished object. No
    /// allocation or API entry may interrupt the link operation.
    pub(super) unsafe fn link(&mut self, p: *mut GCObject) -> TValue {
        unsafe {
            let g = self.global;
            (*p).marked = (*g).currentwhite;
            (*p).next = (*g).allgc;
            (*g).allgc = p;
            TValue::object(p)
        }
    }
}

mod lifecycle;
pub(crate) use lifecycle::new_thread as rs_newthread_impl;
pub(crate) use lifecycle::{close_state, new_state, new_thread};

impl lua_State {
    #[cfg(feature = "c-api")]
    pub(crate) fn libraries(&mut self) -> &mut crate::libs::loadlib::Libraries {
        unsafe { &mut (*self.global).libraries }
    }
    // lua_error distinguishes the reserved memory message by identity.
    pub(crate) fn error_status(&self) -> i32 {
        use crate::ffi::lua::{LUA_ERRMEM, LUA_ERRRUN};
        match self.stack_value(-1).and_then(TValue::string) {
            Some(p) if Some(p) == self.memory_error().string() => LUA_ERRMEM,
            _ => LUA_ERRRUN,
        }
    }
    pub(crate) fn memory_error(&self) -> TValue {
        unsafe {
            let msg = (*self.global).memerrmsg;
            if msg.is_null() {
                TValue::NIL
            } else {
                TValue::object(msg.cast())
            }
        }
    }
}
