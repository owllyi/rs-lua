// Lua 5.5.1 lgc.c, weak tables and ephemeron convergence. All operations
// run with exclusive collector access, without allocation or Lua callbacks.
use super::*;
use std::ptr::null_mut;

#[inline]
unsafe fn white(v: TValue) -> bool {
    v.tt & 64 != 0 && unsafe { (*v.value.gc).marked & WHITE != 0 }
}

unsafe fn cleared(l: *mut lua_State, v: TValue) -> bool {
    unsafe {
        if v.tt & 15 == LUA_TSTRING {
            mark_value(l, v);
            false
        } else {
            white(v)
        }
    }
}

unsafe fn link(t: *mut Table, list: *mut *mut GCObject) {
    unsafe {
        (*t).gray = *list;
        (*t.cast::<GCObject>()).marked &= !(BLACK | WHITE);
        *list = t.cast();
    }
}

unsafe fn mode(l: *mut lua_State, mt: *mut Table) -> u8 {
    unsafe {
        if mt.is_null() {
            return 0;
        }
        let key = (*(*l).global).tm_names[crate::core::ltm::TM_MODE]; // TM_MODE
        let Some(s) = (*mt).luaH_getshort(key).string_view() else {
            return 0;
        };
        // C Lua uses strchr, so an embedded zero ends the mode.
        let bytes = s.as_bytes().split(|&c| c == 0).next().unwrap_or_default();
        u8::from(bytes.contains(&b'v')) | (u8::from(bytes.contains(&b'k')) << 1)
    }
}

unsafe fn ephemeron(l: *mut lua_State, t: *mut Table, reverse: bool) -> bool {
    unsafe {
        let g = (*l).global;
        let (_, array, nodes) = (*t).gc_shape();
        let mut changed = false;
        let mut dead_key = false;
        let mut pending = false;
        for i in 0..array {
            let v = (*t).gc_array(i);
            if white(v) {
                mark_value(l, v);
                changed = true
            }
        }
        for i in 0..nodes {
            let idx = if reverse { nodes - 1 - i } else { i };
            let Some((key, v)) = (*t).gc_entry(idx) else {
                continue;
            };
            if cleared(l, key) {
                dead_key = true;
                pending |= white(v);
            } else if white(v) {
                mark_value(l, v);
                changed = true;
            }
        }
        if (*g).gcstate == 0 {
            revisit(l, t.cast())
        } else if pending {
            link(t, &raw mut (*g).ephemeron)
        } else if dead_key {
            link(t, &raw mut (*g).allweak)
        } else {
            genlink(l, t.cast())
        }
        changed
    }
}

pub(super) unsafe fn traverse_table(l: *mut lua_State, t: *mut Table) -> usize {
    unsafe {
        let g = (*l).global;
        let (mt, array, nodes) = (*t).gc_shape();
        count_vm!(TableScan);
        count_vm!(TableScanSlots, (array + nodes) as u64);
        mark(l, mt.cast());
        match mode(l, mt) {
            0 => {
                for i in 0..array {
                    mark_value(l, (*t).gc_array(i))
                }
                for i in 0..nodes {
                    if let Some((key, v)) = (*t).gc_entry(i) {
                        mark_value(l, key);
                        mark_value(l, v);
                    }
                }
                genlink(l, t.cast());
            }
            1 => {
                let mut clear = array != 0;
                for i in 0..nodes {
                    if let Some((key, v)) = (*t).gc_entry(i) {
                        mark_value(l, key);
                        if !clear {
                            clear = cleared(l, v)
                        }
                    }
                }
                if (*g).gcstate == 0 {
                    revisit(l, t.cast())
                } else if clear {
                    link(t, &raw mut (*g).weak)
                } else {
                    genlink(l, t.cast())
                }
            }
            2 => {
                ephemeron(l, t, false);
            }
            _ if (*g).gcstate == 0 => revisit(l, t.cast()),
            _ => link(t, &raw mut (*g).allweak),
        }
        1 + (*t).trace_slots()
    }
}

pub(super) unsafe fn converge(l: *mut lua_State) {
    unsafe {
        let g = (*l).global;
        let mut reverse = false;
        loop {
            let mut cursor = (*g).ephemeron;
            (*g).ephemeron = null_mut();
            let mut changed = false;
            while !cursor.is_null() {
                let t = cursor.cast::<Table>();
                cursor = (*t).gray;
                (*t.cast::<GCObject>()).marked |= BLACK;
                if ephemeron(l, t, reverse) {
                    propagate_all(l);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
            reverse = !reverse;
        }
    }
}

/// stop is a saved list head or null. After resurrection only the newly
/// linked prefix needs its weak values cleared.
pub(super) unsafe fn clear<const KEYS: bool>(
    l: *mut lua_State,
    mut cursor: *mut GCObject,
    stop: *mut GCObject,
) {
    unsafe {
        while cursor != stop {
            let t = cursor.cast::<Table>();
            let (_, array, nodes) = (*t).gc_shape();
            if !KEYS {
                for i in 0..array {
                    if cleared(l, (*t).gc_array(i)) {
                        (*t).gc_clear_array(i)
                    }
                }
            }
            for i in 0..nodes {
                if let Some((key, v)) = (*t).gc_entry(i)
                    && cleared(l, if KEYS { key } else { v })
                {
                    (*t).gc_clear_entry(i);
                }
            }
            cursor = (*t).gray;
        }
    }
}
