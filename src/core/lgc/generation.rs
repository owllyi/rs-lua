// Lua 5.5.1 lgc.c generational collector. Segment boundaries point at
// objects, while sweeping uses links so removal cannot skip successors.
use super::*;
use crate::core::lgcparams::{MAJORMINOR, MINORMAJOR, MINORMUL, STEPSIZE};
use std::ptr::null_mut;
pub(in crate::core) const OLD1: u8 = 3;
pub(in crate::core) const OLD: u8 = 4;
pub(in crate::core) const TOUCHED1: u8 = 5;
pub(in crate::core) const TOUCHED2: u8 = 6;

unsafe fn make_old(l: *mut lua_State, mut link: *mut *mut GCObject) {
    unsafe {
        while !(*link).is_null() {
            let p = *link;
            if (*p).marked & WHITE != 0 {
                *link = (*p).next;
                sweep::free(l, p);
                continue;
            }
            (*p).marked = ((*p).marked & !AGE) | OLD;
            match (*p).tt {
                LUA_TTHREAD => revisit(l, p),
                LUA_TUPVAL if UpVal::is_open(p.cast()) => (*p).marked &= !BLACK,
                _ => (*p).marked |= BLACK,
            }
            link = &raw mut (*p).next;
        }
    }
}

unsafe fn sweep_segment(
    l: *mut lua_State,
    mut link: *mut *mut GCObject,
    end: *mut GCObject,
    first: *mut *mut GCObject,
    promoted: &mut usize,
) -> *mut *mut GCObject {
    const NEXT: [u8; 7] = [1, OLD1, OLD1, OLD, OLD, TOUCHED1, TOUCHED2];
    unsafe {
        let white = (*(*l).global).currentwhite;
        while *link != end {
            let p = *link;
            let bits = (*p).marked;
            if bits & WHITE != 0 {
                *link = (*p).next;
                sweep::free(l, p);
                continue;
            }
            let age = bits & AGE;
            if age == 0 {
                (*p).marked = (bits & !(BLACK | WHITE | AGE)) | white | 1;
            } else {
                let next = NEXT[age as usize];
                (*p).marked = (bits & !AGE) | next;
                if next == OLD1 {
                    *promoted += object_size(p);
                    if (*first).is_null() {
                        *first = p
                    }
                }
            }
            link = &raw mut (*p).next;
        }
        link
    }
}

unsafe fn correct(mut link: *mut *mut GCObject) -> *mut *mut GCObject {
    unsafe {
        while !(*link).is_null() {
            let p = *link;
            let next = gray_link(p);
            let age = (*p).marked & AGE;
            if (*p).marked & WHITE != 0 {
                *link = *next;
            } else if age == TOUCHED1 {
                (*p).marked = ((*p).marked & !AGE) | BLACK | TOUCHED2;
                link = next;
            } else if (*p).tt == LUA_TTHREAD {
                link = next;
            } else {
                if age == TOUCHED2 {
                    (*p).marked = ((*p).marked & !AGE) | OLD
                }
                (*p).marked |= BLACK;
                *link = *next;
            }
        }
        link
    }
}

unsafe fn mark_old(l: *mut lua_State, mut p: *mut GCObject, end: *mut GCObject) {
    unsafe {
        while p != end {
            if (*p).marked & AGE == OLD1 {
                (*p).marked = ((*p).marked & !AGE) | OLD;
                if (*p).marked & BLACK != 0 {
                    really_mark(l, p)
                }
            }
            p = (*p).next;
        }
    }
}

unsafe fn finish(l: *mut lua_State) {
    unsafe {
        let g = (*l).global;
        let mut tail = correct(&raw mut (*g).grayagain);
        for list in [
            &raw mut (*g).weak,
            &raw mut (*g).allweak,
            &raw mut (*g).ephemeron,
        ] {
            *tail = *list;
            *list = null_mut();
            tail = correct(tail);
        }
        if !(*g).gcemergency {
            (*g).strings.trim((*g).alloc)
        }
        (*g).gcstate = 0;
        if !(*g).gcemergency && !(*g).tobefnz.is_null() && finalizer::ready(l) {
            while !(*g).tobefnz.is_null() {
                finalizer::call(l)
            }
        }
    }
}

pub(super) unsafe fn incremental(l: *mut lua_State, kind: u8) {
    unsafe {
        let g = (*l).global;
        (*g).gcmajorminor = (*g).gcmarked;
        (*g).gckind = kind;
        (*g).reallyold = null_mut();
        (*g).old1 = null_mut();
        (*g).survival = null_mut();
        (*g).firstold1 = null_mut();
        (*g).finobjrold = null_mut();
        (*g).finobjold1 = null_mut();
        (*g).finobjsur = null_mut();
        sweep::enter(l);
        debt(l, (*g).gcparams.apply(STEPSIZE, 100));
    }
}

pub(super) unsafe fn young(l: *mut lua_State) {
    unsafe {
        let g = (*l).global;
        let mut promoted = (*g).gcmarked;
        if !(*g).firstold1.is_null() {
            mark_old(l, (*g).firstold1, (*g).reallyold);
            (*g).firstold1 = null_mut();
        }
        mark_old(l, (*g).finobj, (*g).finobjrold);
        mark_old(l, (*g).tobefnz, null_mut());
        atomic::run(l);
        (*g).gcstate = 3;
        let first = &raw mut (*g).firstold1;
        let boundary = sweep_segment(l, &raw mut (*g).allgc, (*g).survival, first, &mut promoted);
        sweep_segment(l, boundary, (*g).old1, first, &mut promoted);
        (*g).reallyold = (*g).old1;
        (*g).old1 = *boundary;
        (*g).survival = (*g).allgc;
        let mut ignored = null_mut();
        let boundary = sweep_segment(
            l,
            &raw mut (*g).finobj,
            (*g).finobjsur,
            &raw mut ignored,
            &mut promoted,
        );
        sweep_segment(
            l,
            boundary,
            (*g).finobjold1,
            &raw mut ignored,
            &mut promoted,
        );
        (*g).finobjrold = (*g).finobjold1;
        (*g).finobjold1 = *boundary;
        (*g).finobjsur = (*g).finobj;
        sweep_segment(
            l,
            &raw mut (*g).tobefnz,
            null_mut(),
            &raw mut ignored,
            &mut promoted,
        );
        (*g).gcmarked = promoted;
        let limit = (*g).gcparams.apply(MINORMAJOR, (*g).gcmajorminor);
        if limit != 0 && promoted >= limit {
            incremental(l, 2);
            (*g).gcmarked = 0;
        } else {
            finish(l)
        }
        minor_debt(l);
    }
}

unsafe fn minor_debt(l: *mut lua_State) {
    unsafe {
        let g = (*l).global;
        debt(l, (*g).gcparams.apply(MINORMUL, (*g).gcmajorminor));
    }
}

pub(super) unsafe fn after_atomic(l: *mut lua_State) {
    unsafe {
        let g = (*l).global;
        (*g).gray = null_mut();
        (*g).grayagain = null_mut();
        (*g).weak = null_mut();
        (*g).allweak = null_mut();
        (*g).ephemeron = null_mut();
        (*g).gcstate = 3;
        make_old(l, &raw mut (*g).allgc);
        (*g).reallyold = (*g).allgc;
        (*g).old1 = (*g).allgc;
        (*g).survival = (*g).allgc;
        (*g).firstold1 = null_mut();
        make_old(l, &raw mut (*g).finobj);
        (*g).finobjrold = (*g).finobj;
        (*g).finobjold1 = (*g).finobj;
        (*g).finobjsur = (*g).finobj;
        make_old(l, &raw mut (*g).tobefnz);
        (*g).gckind = GEN_MINOR;
        (*g).gcmajorminor = (*g).gcmarked;
        (*g).gcmarked = 0;
        finish(l);
        minor_debt(l);
    }
}

pub(super) unsafe fn return_to_minor(l: *mut lua_State) -> bool {
    unsafe {
        let g = (*l).global;
        if (*g).gckind == 2 {
            let total = (*g).alloc.bytes() as isize;
            let limit = (*g)
                .gcparams
                .apply_signed(MAJORMINOR, total - (*g).gcmajorminor as isize);
            if total - (*g).gcmarked as isize > limit {
                after_atomic(l);
                return true;
            }
        }
        (*g).gcmajorminor = (*g).gcmarked;
        false
    }
}
