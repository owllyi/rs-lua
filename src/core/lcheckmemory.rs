//! Non-mutating collector diagnostics for test builds only.
//! The linked ownership lists enumerate allocated objects. Check every
//! secondary link against that inventory before interpreting its payload.
use super::*;
use std::collections::HashSet;
type Objects = HashSet<*mut GCObject>;

#[cfg_attr(any(feature = "c-api", not(feature = "rust-api")), unsafe(no_mangle))]
unsafe extern "C" fn rs_test_checkmemory(l: *const lua_State) -> bool {
    // SAFETY: the test host calls synchronously on the active state.
    let Some(s) = (unsafe { l.as_ref() }) else {
        return false;
    };
    check(s)
}

use crate::core::lstate::EXTRA_STACK;

fn check(s: &lua_State) -> bool {
    // The host has stopped the mutator. Primary allocation lists are the
    // inventory. Never follow payload edges of a dead, unswept object.
    unsafe {
        let h = &*s.global;
        let mut all = Objects::new();
        let mut live = Objects::new();
        let mut cursor = h.sweepgc.is_null()
            || std::ptr::eq(h.sweepgc, &h.finobj)
            || std::ptr::eq(h.sweepgc, &h.tobefnz)
            || std::ptr::eq(h.sweepgc, &h.allgc);
        for (mut p, finalized) in [
            (h.allgc, false),
            (h.finobj, true),
            (h.tobefnz, true),
            (h.fixedgc, false),
        ] {
            while !p.is_null() {
                if !all.insert(p) {
                    return false;
                }
                let bits = (*p).marked;
                if bits & AGE == 7
                    || bits & WHITE == WHITE
                    || (bits & BLACK != 0 && bits & WHITE != 0)
                    || (bits & 64 != 0) != finalized
                {
                    return false;
                }
                cursor |= std::ptr::eq(h.sweepgc, &raw const (*p).next);
                if bits & (h.currentwhite ^ WHITE) == 0 {
                    live.insert(p);
                }
                p = (*p).next;
            }
        }
        if !cursor
            || !live.contains(&h.mainthread.cast())
            || !live.contains(&h.memerrmsg.cast())
            || (*h.memerrmsg.cast::<GCObject>()).tt != LUA_VSHRSTR
        {
            return false;
        }
        if h.gckind == GEN_MINOR {
            for p in [
                h.survival,
                h.old1,
                h.reallyold,
                h.firstold1,
                h.finobjsur,
                h.finobjold1,
                h.finobjrold,
            ] {
                if !p.is_null() && !all.contains(&p) {
                    return false;
                }
            }
        }
        let valid = |v: TValue| {
            v.gc_object()
                .is_none_or(|p| live.contains(&p) && ((*p).tt | 64) == v.tt)
        };
        if !valid(h.registry)
            || !h.tm_names.iter().copied().all(valid)
            || !h.mt.iter().all(|&t| valid(TValue::table_or_nil(t)))
        {
            return false;
        }
        #[cfg(feature = "rust-api")]
        if let Some(roots) = &h.roots {
            let mut ok = true;
            roots.trace(|v| ok &= valid(v));
            if !ok {
                return false;
            }
        }
        let mut opens = Objects::new();
        for &p in &live {
            if (*p).tt != LUA_TTHREAD {
                continue;
            }
            let t = &*p.cast::<lua_State>();
            let base = t.stack.ptr;
            if base.is_null() {
                if !t.ci.is_null() {
                    return false;
                }
                continue;
            }
            let end = t.stack_last.ptr.add(EXTRA_STACK);
            let top = t.top.ptr;
            if top <= base
                || top > end
                || t.tbclist.ptr < base
                || t.tbclist.ptr >= top
                || t.protected_through < t.tbclist.ptr.addr()
                || t.protected_through >= end.addr()
                || t.global != s.global
            {
                return false;
            }
            if !(0..t.top_index()).all(|i| valid(t.slot(i))) {
                return false;
            }
            let mut ci = t.ci;
            let mut frames = 0;
            while !ci.is_null() {
                frames += 1;
                if frames > t.nci + 1
                    || (*ci).func.ptr < base
                    || (*ci).func.ptr >= top
                    || (*ci).top.ptr > end
                {
                    return false;
                }
                let prev = (*ci).previous;
                if prev.is_null() {
                    if !std::ptr::eq(ci, &t.base_ci) {
                        return false;
                    }
                } else if (*prev).next != ci {
                    return false;
                }
                if (*ci).is_lua() {
                    let Some(cl) = (*(*ci).func.ptr).get().lua_closure() else {
                        return false;
                    };
                    let pr = (*cl).prototype;
                    if !live.contains(&pr.cast()) || (*pr.cast::<GCObject>()).tt != LUA_TPROTO {
                        return false;
                    }
                    let code = (*pr).code.as_ptr_range();
                    let saved = (*ci).state.lua.savedpc.address();
                    if saved < code.start || saved > code.end {
                        return false;
                    }
                }
                ci = prev;
            }
            if frames == 0 {
                return false;
            }
            let mut link = &raw const t.openupval;
            let mut upper = top;
            while !(*link).is_null() {
                let uv = *link;
                if !live.contains(&uv.cast())
                    || (*uv.cast::<GCObject>()).tt != LUA_TUPVAL
                    || !opens.insert(uv.cast())
                {
                    return false;
                }
                let Some(slot) = UpVal::inspect_open(uv, link) else {
                    return false;
                };
                if slot < base || slot >= upper || slot.addr() > t.protected_through {
                    return false;
                }
                upper = slot;
                link = UpVal::next_link(uv);
            }
        }
        for &p in &live {
            let edge = |v: TValue| {
                if !valid(v) {
                    return false;
                }
                let Some(child) = v.gc_object() else {
                    return true;
                };
                // Lua 5.5.1 ltests.c, testobjref1. During minor collections
                // touched2 and old1 may still reference survivors.
                let owner = (*p).marked;
                let target = (*child).marked;
                if (ATOMIC + 1..=6).contains(&h.gcstate) {
                    true
                } else if h.gckind != GEN_MINOR {
                    !needs_barrier(owner, target)
                } else {
                    match owner & AGE {
                        generation::OLD if owner & BLACK != 0 => target & AGE >= OLD0,
                        generation::OLD1 | generation::TOUCHED2 => target & AGE != 0,
                        _ => true,
                    }
                }
            };
            let ok = match (*p).tt {
                LUA_TTHREAD | LUA_VSHRSTR | LUA_VLNGSTR => true,
                LUA_VCCL => {
                    let c = p.cast::<CClosure>();
                    (0..usize::from((*c).count())).all(|i| edge(CClosure::slot(c, i).read()))
                }
                LUA_VLCL => {
                    let cl = p.cast::<LClosure>();
                    let proto = (*cl).prototype.cast::<GCObject>();
                    live.contains(&proto)
                        && (*proto).tt == LUA_TPROTO
                        && edge(TValue::object(proto))
                        && (0..LClosure::count(cl)).all(|i| {
                            LClosure::capture(cl, i).is_some_and(|uv| {
                                let u = uv.cast::<GCObject>();
                                live.contains(&u)
                                    && (*u).tt == LUA_TUPVAL
                                    && edge(TValue::object(u))
                            })
                        })
                }
                LUA_TPROTO => {
                    let f = &*p.cast::<RuntimeProto>();
                    edge(f.source.value())
                        && f.constants.iter().copied().all(edge)
                        && f.children.iter().all(|c| edge(c.value()))
                        && f.up.iter().all(|u| edge(u.name.value()))
                        && f.locals.iter().all(|v| edge(v.name.value()))
                }
                LUA_TUPVAL => {
                    let u = p.cast::<UpVal>();
                    if UpVal::is_open(u) {
                        opens.contains(&p)
                    } else {
                        edge(UpVal::read(u))
                    }
                }
                LUA_TTABLE => (*p.cast::<Table>()).check_entries(edge),
                LUA_TUSERDATA => Udata::check_entries(p.cast(), edge),
                _ => false,
            };
            if !ok {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
impl lua_State {
    pub(in crate::core) fn test_memory_diagnostics(&mut self) {
        assert!(check(self));
        // Mutate only recoverable metadata, restoring each field before
        // another probe. No VM operations while the graph is inconsistent.
        unsafe {
            let p = (*self.global).allgc;
            let next = (*p).next;
            (*p).next = p;
            assert!(!check(self));
            (*p).next = next;
            let bits = (*p).marked;
            (*p).marked |= AGE;
            assert!(!check(self));
            (*p).marked = bits;
            let msg = (*self.global).memerrmsg;
            (*self.global).memerrmsg = std::ptr::null_mut();
            assert!(!check(self));
            (*self.global).memerrmsg = msg;
            let slot = self.tbclist.ptr;
            self.tbclist.ptr = self.top.ptr;
            assert!(!check(self));
            self.tbclist.ptr = slot;
            let bound = self.protected_through;
            self.protected_through = 0;
            assert!(!check(self));
            self.protected_through = bound;
        }
        assert!(check(self));
    }
}
