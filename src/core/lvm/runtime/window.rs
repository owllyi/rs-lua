// An execution window owns no allocation. It is deliberately not Copy.
// A boundary consumes it before any operation that can relocate the stack.
use crate::core::{
    ldo::VmResult,
    lfunc::LClosure,
    lstate::{CallInfo, StkId, lua_State},
};
use crate::ffi::lua::LUA_ERRRUN;

pub(super) struct Window {
    base: StkId,
    #[cfg(debug_assertions)]
    slots: usize,
}

impl Window {
    /// Only for a committed Lua frame whose live prototype matches the
    /// installed program. Target::install reserves [base, base+slots).
    /// adjust_varargs reserves a new window before moving func. A shrink
    /// cannot truncate ci.top (luaD_reallocstack). After a callback the
    /// caller must use restore, including when the slot moved in place.
    #[inline]
    pub(super) unsafe fn installed(l: *mut lua_State, func: StkId, slots: usize) -> Self {
        unsafe {
            let base = func.add(1);
            debug_assert!((*l).stack_last.ptr.offset_from(base) >= slots as isize);
            Self {
                base,
                #[cfg(debug_assertions)]
                slots,
            }
        }
    }

    /// The caller owns the current live Lua CI and the function belongs
    /// to this stack. A negative gap rejects the emergency reserve.
    #[inline]
    pub(super) unsafe fn enter(l: *mut lua_State, func: StkId, slots: usize) -> VmResult<Self> {
        unsafe {
            let base = func.add(1);
            if (*l).stack_last.ptr.offset_from(base) < slots as isize {
                return Err(LUA_ERRRUN);
            }
            Ok(Self {
                base,
                #[cfg(debug_assertions)]
                slots,
            })
        }
    }

    /// After reentry all three conditions must hold again. No previous
    /// stack address or reference is used, including for hidden varargs.
    #[inline]
    pub(super) unsafe fn restore(
        l: *mut lua_State,
        ci: *mut CallInfo,
        cl: *mut LClosure,
    ) -> VmResult<Self> {
        unsafe {
            if (*l).ci != ci || !(*ci).is_lua() {
                return Err(LUA_ERRRUN);
            }
            let func = (*ci).func.ptr;
            // Resolve through the live root before reading prototype data.
            // Do not dereference a cached closure or prototype on mismatch.
            let live = (*func).get().lua_closure().ok_or(LUA_ERRRUN)?;
            if live != cl {
                return Err(LUA_ERRRUN);
            }
            let proto = (*live).prototype;
            if !(*ci).state.lua.program.matches(proto) {
                return Err(LUA_ERRRUN);
            }
            Self::enter(l, func, usize::from((*proto).slots))
        }
    }

    /// Caller has obtained the index from the validated register field
    /// of this opcode or checked an auxiliary word's range explicitly.
    #[inline]
    pub(super) unsafe fn register(&self, index: usize) -> StkId {
        #[cfg(debug_assertions)]
        debug_assert!(index < self.slots);
        unsafe { self.base.add(index) }
    }

    /// A top may be exactly at the end. Never dereference this result.
    #[inline]
    pub(super) unsafe fn limit(&self, end: usize) -> StkId {
        #[cfg(debug_assertions)]
        debug_assert!(end <= self.slots);
        unsafe { self.base.add(end) }
    }

    #[inline]
    pub(super) fn retire(self) {}
}
