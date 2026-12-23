// Lua 5.5.1 lgc.c restartcollection, remarkupvals and atomic.
// All graph operations run with the mutator stopped. In particular, no
// finalizer executes while the gray/weak lists are being reconstructed.
use super::*;
use std::ptr::null_mut;

unsafe fn roots(l: *mut lua_State) {
    unsafe {
        let g = (*l).global;
        mark(l, l.cast());
        mark_value(l, (*g).registry);
        for mt in (*g).mt {
            mark(l, mt.cast())
        }
        // A synchronous ancestor can have no remaining stack reference
        // from the running coroutine, even if lua_resume received NULL.
        crate::core::active::trace(g, |thread, values| {
            mark(l, thread.cast());
            for &v in values {
                mark_value(l, v)
            }
        });
        #[cfg(feature = "rust-api")]
        if let Some(handles) = &(*g).roots {
            handles.trace(|v| mark_value(l, v));
        }
    }
}

unsafe fn pending(l: *mut lua_State) {
    unsafe {
        let mut p = (*(*l).global).tobefnz;
        while !p.is_null() {
            mark(l, p);
            p = (*p).next;
        }
    }
}

pub(super) unsafe fn restart(l: *mut lua_State) {
    unsafe {
        let g = (*l).global;
        (*g).gray = null_mut();
        (*g).grayagain = null_mut();
        (*g).weak = null_mut();
        (*g).allweak = null_mut();
        (*g).ephemeron = null_mut();
        (*g).gcmarked = 0;
        mark(l, (*g).mainthread.cast());
        roots(l);
        pending(l);
    }
}

unsafe fn remark_upvalues(l: *mut lua_State) {
    unsafe {
        let mut link = &raw mut (*(*l).global).twups;
        while !(*link).is_null() {
            let thread = *link;
            let mut uv = (*thread).openupval;
            if (*thread).marked & WHITE == 0 && !uv.is_null() {
                link = &raw mut (*thread).twups;
                continue;
            }
            *link = (*thread).twups;
            (*thread).twups = thread;
            // The owner may be dead while a live closure still uses a
            // slot on its stack. Mark the contents before closing it.
            while !uv.is_null() {
                if (*uv.cast::<GCObject>()).marked & WHITE == 0 {
                    mark_value(l, UpVal::read(uv));
                }
                uv = UpVal::next_open(uv);
            }
        }
    }
}

/// Preserve order, including finalizers deferred by an emergency cycle.
/// On shutdown the generational boundaries must already have been reset.
pub(super) unsafe fn separate(l: *mut lua_State, all: bool) {
    unsafe {
        let g = (*l).global;
        let mut cursor = &raw mut (*g).finobj;
        let mut tail = &raw mut (*g).tobefnz;
        while !(*tail).is_null() {
            tail = &raw mut (**tail).next
        }
        while *cursor != (*g).finobjold1 {
            let obj = *cursor;
            if !all && (*obj).marked & WHITE == 0 {
                cursor = &raw mut (*obj).next;
                continue;
            }
            if obj == (*g).finobjsur {
                (*g).finobjsur = (*obj).next
            }
            *cursor = (*obj).next;
            (*obj).next = null_mut();
            *tail = obj;
            tail = &raw mut (*obj).next;
        }
    }
}

pub(super) unsafe fn run(l: *mut lua_State) {
    unsafe {
        let g = (*l).global;
        let again = (*g).grayagain;
        (*g).grayagain = null_mut();
        (*g).gcstate = ATOMIC;
        roots(l);
        propagate_all(l);
        remark_upvalues(l);
        propagate_all(l);
        (*g).gray = again;
        propagate_all(l);
        weak::converge(l);
        weak::clear::<false>(l, (*g).weak, null_mut());
        weak::clear::<false>(l, (*g).allweak, null_mut());
        let prior_weak = (*g).weak;
        let prior_all = (*g).allweak;
        separate(l, false);
        pending(l);
        propagate_all(l);
        weak::converge(l);
        weak::clear::<true>(l, (*g).ephemeron, null_mut());
        weak::clear::<true>(l, (*g).allweak, null_mut());
        weak::clear::<false>(l, (*g).weak, prior_weak);
        weak::clear::<false>(l, (*g).allweak, prior_all);
        for row in &mut (*g).strings.cache {
            for slot in row {
                if !slot.is_null() && (*slot.cast::<GCObject>()).marked & WHITE != 0 {
                    *slot = (*g).memerrmsg;
                }
            }
        }
        (*g).currentwhite ^= WHITE;
    }
}
