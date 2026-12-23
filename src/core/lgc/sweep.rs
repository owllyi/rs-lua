// Lua 5.5.1 lgc.c freeobj, sweeplist and entersweep.
use super::*;
use std::ptr::null_mut;
pub(super) const BATCH: usize = 20;

/// Object is unlinked and has no live owners. Its tag identifies the
/// allocation layout, including any trailing capture array or prefix.
pub(super) unsafe fn free(l: *mut lua_State, o: *mut GCObject) {
    unsafe {
        let g = (*l).global;
        let a = (*g).alloc;
        match (*o).tt {
            LUA_TPROTO => RuntimeProto::free(o.cast(), a),
            LUA_TUPVAL => {
                let uv = o.cast::<UpVal>();
                if UpVal::is_open(uv) {
                    UpVal::unlink(uv)
                }
                a.resize(uv, 1, 0);
            }
            LUA_VLCL => {
                a.resize(o.cast::<u8>(), object_size(o), 0);
            }
            LUA_VCCL => CClosure::free(o.cast(), a),
            LUA_TTABLE => Table::free(o.cast(), a),
            LUA_TTHREAD => lua_State::free_thread(o.cast()),
            LUA_TUSERDATA => Udata::free(o.cast(), a),
            LUA_VSHRSTR | LUA_VLNGSTR => {
                crate::core::lstring::free_string(a, &mut (*g).strings, o.cast())
            }
            _ => unreachable!("invalid sweep tag"),
        }
    }
}

unsafe fn list(
    l: *mut lua_State,
    mut cursor: *mut *mut GCObject,
    count: usize,
) -> *mut *mut GCObject {
    unsafe {
        let white = (*(*l).global).currentwhite;
        let dead = white ^ WHITE;
        for _ in 0..count {
            let obj = *cursor;
            if obj.is_null() {
                return null_mut();
            }
            if (*obj).marked & dead != 0 {
                *cursor = (*obj).next;
                free(l, obj);
            } else {
                (*obj).marked = ((*obj).marked & !(WHITE | BLACK | AGE)) | white;
                cursor = &raw mut (*obj).next;
            }
        }
        if (*cursor).is_null() {
            null_mut()
        } else {
            cursor
        }
    }
}

/// Advance past at least one live object before returning to the mutator.
/// This leaves the cursor independent of insertions at the list head.
pub(super) unsafe fn to_live(l: *mut lua_State, head: *mut *mut GCObject) -> *mut *mut GCObject {
    unsafe {
        loop {
            let next = list(l, head, 1);
            if next != head {
                return next;
            }
        }
    }
}
pub(super) unsafe fn enter(l: *mut lua_State) {
    unsafe {
        let g = (*l).global;
        (*g).gcstate = 3;
        (*g).sweepgc = to_live(l, &raw mut (*g).allgc);
    }
}

pub(super) unsafe fn step(l: *mut lua_State, fast: bool) {
    unsafe {
        let g = (*l).global;
        if (*g).gcstate == 6 {
            if !(*g).gcemergency {
                (*g).strings.trim((*g).alloc)
            }
            (*g).gcstate = 7;
        } else if !(*g).sweepgc.is_null() {
            (*g).sweepgc = list(l, (*g).sweepgc, if fast { usize::MAX } else { BATCH });
        } else {
            (*g).sweepgc = match (*g).gcstate {
                3 => &raw mut (*g).finobj,
                4 => &raw mut (*g).tobefnz,
                5 => null_mut(),
                _ => unreachable!("outside sweep phase"),
            };
            (*g).gcstate += 1;
        }
    }
}
