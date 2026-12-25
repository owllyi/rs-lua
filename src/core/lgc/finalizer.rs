// Lua 5.5.1 lgc.c luaC_checkfinalizer, udata2finalize and GCTM.
use super::*;
use crate::core::{
    ldo,
    lstate::{CallInfo, LUAI_MAXSTACK},
    ltm,
};
const FINALIZED: u8 = 1 << 6;

/// Only a live table or userdata on allgc may be registered.
pub(in crate::core) unsafe fn register(l: *mut lua_State, o: *mut GCObject, mt: *mut Table) {
    unsafe {
        let g = (*l).global;
        if (*o).marked & FINALIZED != 0
            || mt.is_null()
            || (*g).gcstp & 4 != 0
            || (*mt).luaH_getshort((*g).tm_names[ltm::TM_GC]).tt == LUA_TNIL
        {
            return;
        }
        if (3..=6).contains(&(*g).gcstate) {
            (*o).marked = ((*o).marked & !(WHITE | BLACK)) | (*g).currentwhite;
            if (*g).sweepgc == (&raw mut (*o).next) {
                (*g).sweepgc = sweep::to_live(l, (*g).sweepgc);
            }
        } else {
            for link in [
                &raw mut (*g).survival,
                &raw mut (*g).old1,
                &raw mut (*g).reallyold,
                &raw mut (*g).firstold1,
            ] {
                if *link == o {
                    *link = (*o).next
                }
            }
        }
        let mut link = &raw mut (*g).allgc;
        while *link != o {
            link = &raw mut (**link).next
        }
        *link = (*o).next;
        (*o).next = (*g).finobj;
        (*g).finobj = o;
        (*o).marked |= FINALIZED;
    }
}

/// Reserve two spare frames and BASIC_STACK_SIZE slots without raising
/// or collecting recursively. A failed reserve defers pending finalizers.
pub(super) unsafe fn ready(l: *mut lua_State) -> bool {
    unsafe {
        if (*l).ncalls & 0xffff >= 198 {
            return false;
        }
        let g = (*l).global;
        let mut ci = (*l).ci;
        for _ in 0..2 {
            if (*ci).next.is_null() {
                if CallInfo::extend(ci, (*g).alloc).is_null() {
                    return false;
                }
                (*l).nci += 1;
            }
            ci = (*ci).next;
        }
        let base = (*l).stack.ptr;
        let capacity = (*l).stack_last.ptr.offset_from_unsigned(base);
        let need = (*l).top.ptr.offset_from_unsigned(base) + 2 * LUA_MINSTACK;
        if need <= capacity {
            return true;
        }
        need <= LUAI_MAXSTACK
            && ldo::luaD_reallocstack(
                l,
                (*g).alloc,
                &(*g).gcstopem,
                ldo::stack_growth(capacity, need),
            )
    }
}

#[cfg(feature = "c-api")]
unsafe fn warn(l: *mut lua_State) {
    unsafe extern "C" {
        #[expect(improper_ctypes, reason = "C sees lua_State only through opaque pointers, never by value")]
        fn rs_gc_warn(l: *mut lua_State) -> i32;
    }
    unsafe {
        let error = (*(*l).top.ptr.sub(1)).get();
        crate::core::active::scope(l, &[error], || {
            let _ = crate::ffi::bridge::invoke_c(l, rs_gc_warn);
        });
    }
}
#[cfg(not(feature = "c-api"))]
unsafe fn warn(l: *mut lua_State) {
    unsafe {
        let g = (*l).global;
        let error = (*(*l).top.ptr.sub(1)).get();
        let msg = error
            .string_view()
            .map_or(c"error object is not a string".as_ptr(), |s| {
                s.as_ptr().cast()
            });
        crate::core::active::scope(l, &[error], || {
            for part in [c"error in ".as_ptr(), c"__gc".as_ptr(), c" (".as_ptr(), msg] {
                if let Some(f) = (*g).warnf {
                    f((*g).ud_warn, part, 1)
                }
            }
            if let Some(f) = (*g).warnf {
                f((*g).ud_warn, c")".as_ptr(), 0)
            }
        });
    }
}

/// The protected call consumes the function and argument. On failure
/// it leaves exactly one error object on the restored caller's stack.
pub(super) unsafe fn call(l: *mut lua_State) {
    unsafe {
        let g = (*l).global;
        let o = (*g).tobefnz;
        (*g).tobefnz = (*o).next;
        (*o).next = (*g).allgc;
        (*g).allgc = o;
        (*o).marked &= !FINALIZED;
        if (3..=6).contains(&(*g).gcstate) {
            (*o).marked = ((*o).marked & !(WHITE | BLACK)) | (*g).currentwhite;
        } else if (*o).marked & AGE == 3 {
            (*g).firstold1 = o
        }
        let value = TValue {
            tt: (*o).tt | 64,
            value: crate::defs::lobject::Value { gc: o },
        };
        let method = ltm::by_object(l, value, ltm::TM_GC);
        if method.tt == LUA_TNIL {
            return;
        }
        let allow = (*l).allowhook;
        let stopped = (*g).gcstp;
        (*g).gcstp |= 2;
        (*l).allowhook = 0;
        let top = (*l).top.ptr;
        (*top).set(method);
        (*top.add(1)).set(value);
        (*l).top.ptr = top.add(2);
        let ci = (*l).ci;
        (*ci).status |= CallInfo::FIN;
        let status = ldo::protected_noyield(l, 1, 0);
        (*ci).status &= !CallInfo::FIN;
        (*l).allowhook = allow;
        (*g).gcstp = stopped;
        if status.is_err() {
            warn(l);
            (*l).top.ptr = (*l).top.ptr.sub(1);
        }
    }
}
