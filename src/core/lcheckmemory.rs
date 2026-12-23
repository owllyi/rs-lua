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

fn check(s: &lua_State) -> bool {
    let h = &*s.heap;
    if (h.phase != Phase::Sweep && !h.pending.is_null())
        || (h.mode != Mode::Minor && (!h.old.is_null() || !h.old_opaque.is_null()))
        || (h.phase != Phase::Mark && (!h.open.is_null() || !h.weak.is_null()))
        || (h.phase == Phase::Pause && !h.gray.is_null())
        || (h.mode == Mode::Minor && h.phase != Phase::Pause)
    {
        return false;
    }
    let mut all = Objects::new();
    let mut live = Objects::new();
    // SAFETY: the VM owns these disjoint allocation lists. Only finalizer
    // lists may contain objects from more than one generation.
    for (mut p, expected_old, sweep, opaque) in [
        (h.objects, Some(false), false, false),
        (h.pending, Some(false), true, false),
        (h.old, Some(true), false, false),
        (h.old_opaque, Some(true), false, true),
        (h.finalizables, None, false, false),
        (h.to_finalize, None, false, false),
    ] {
        while !p.is_null() {
            if !all.insert(p) {
                return false;
            }
            let o = unsafe { &*p };
            let old = o.age >= OLD1;
            let registered = expected_old.is_none();
            if o.age > TOUCHED2
                || (old && h.mode != Mode::Minor)
                || expected_old.is_some_and(|expected| expected != old)
                || o.registered() != registered
                || (registered && !matches!(o.tt, LUA_TUSERDATA | LUA_TTABLE))
                || (!registered && opaque != unsafe { Heap::needs_opaque_visit(p) })
                || o.visits() > 2
                || (!old && o.visits() != 0)
                || !matches!(
                    o.tt,
                    LUA_TTABLE
                        | LUA_TUSERDATA
                        | LUA_TTHREAD
                        | LUA_TPROTO
                        | LUA_TUPVAL
                        | LUA_VCCL
                        | LUA_VLCL
                        | LUA_VSHRSTR
                        | LUA_VLNGSTR
                )
            {
                return false;
            }
            if !sweep || o.marked() == h.epoch {
                live.insert(p);
            }
            p = o.next;
        }
    }
    // Validate membership before following the sweep cursor.
    if h.phase == Phase::Sweep {
        let mut last = null_mut();
        let mut node = h.objects;
        while !node.is_null() {
            last = node;
            // SAFETY: the disjoint lists above were checked for cycles.
            node = unsafe { (*node).next };
        }
        if h.sweep_tail != last {
            return false;
        }
    } else if !h.sweep_tail.is_null() {
        return false;
    }
    let mut fixed = Objects::new();
    let mut p = h.fixed;
    while !p.is_null() {
        if !all.insert(p) {
            return false;
        }
        // SAFETY: permanent strings have their own allocation list.
        let o = unsafe { &*p };
        if o.tt != LUA_VSHRSTR || o.age != OLD || o.visits() != 0 {
            return false;
        }
        live.insert(p);
        fixed.insert(p);
        p = o.next;
    }
    let mut gray = Objects::new();
    for (mut p, old, tag) in [
        (h.gray, false, None),
        (h.weak.cast(), false, Some(LUA_TTABLE)),
        (h.open.cast(), false, Some(LUA_TUPVAL)),
        (s.alloc.remembered.get(), true, None),
    ] {
        while !p.is_null() {
            if !live.contains(&p) || !gray.insert(p) {
                return false;
            }
            let o = unsafe { &*p };
            if matches!(o.tt, LUA_VSHRSTR | LUA_VLNGSTR)
                || (o.tt == LUA_TUSERDATA && unsafe { (*p.cast::<Udata>()).user_slots() == 0 })
                || tag.is_some_and(|t| t != o.tt)
                || old != (o.visits() != 0)
                || (!old && o.marked() != h.epoch)
            {
                return false;
            }
            // SAFETY: p is a member and has a graph tag.
            p = unsafe { *gray_link(p) };
        }
    }
    let mut promoted = Objects::new();
    let mut t = h.forwarded;
    while !t.is_null() {
        let p = t.cast::<GCObject>();
        if !live.contains(&p)
            || !promoted.insert(p)
            || unsafe { (*p).tt != LUA_TTABLE || (*p).age != OLD0 }
        {
            return false;
        }
        t = unsafe { (*t).gray.cast() };
    }
    for &p in &all {
        let o = unsafe { &*p };
        if (o.age == OLD0) != promoted.contains(&p) || (o.visits() != 0 && !gray.contains(&p)) {
            return false;
        }
    }
    let valid = |v: TValue| {
        v.gc_object()
            .is_none_or(|p| live.contains(&p) && unsafe { (*p).tt | 64 == v.tt })
    };
    if !h
        .metatables
        .iter()
        .chain(&h.tm_names)
        .chain(&h.literal_names)
        .copied()
        .chain([h.memerrmsg, s.identity(), s.registry])
        .all(valid)
    {
        return false;
    }
    let thread = |t: &lua_State| {
        let mut uv = t.openupval;
        let mut upper = t.top;
        while !uv.is_null() {
            if !live.contains(&uv.cast()) || unsafe { (*uv.cast::<GCObject>()).tt } != LUA_TUPVAL {
                return false;
            }
            // SAFETY: a live upvalue, owned by this thread. Its stack
            // levels must be strictly decreasing, which also detects cycles.
            let cell = unsafe { &*uv };
            let Some(level) = cell.local_slot(t) else {
                return false;
            };
            if level >= upper {
                return false;
            }
            upper = level;
            uv = cell.next;
        }
        for frame in (0..t.calls.len())
            .filter_map(|i| t.calls.get(i))
            .chain(std::iter::once(t.calls.frame()))
        {
            if frame.limit() != 0 {
                if frame.base() == 0 || frame.base() > t.top {
                    return false;
                }
                let function = t.slot(frame.base() - 1);
                if !valid(function) {
                    return false;
                }
                let Some(f) = function.lua_closure() else {
                    return false;
                };
                let proto = unsafe { (*f).proto_value() };
                if !valid(proto)
                    || !proto
                        .proto()
                        .is_some_and(|p| frame.pc() <= unsafe { &*p }.code.len())
                {
                    return false;
                }
            }
        }
        t.main == s.main
            && t.heap.0 == s.heap.0
            && t.valid_stack_layout()
            && (0..t.top).all(|i| valid(t.slot(i)))
    };
    // SAFETY: main is owned by the same universe for the full callback.
    if !thread(unsafe { &*s.main }) {
        return false;
    }
    for &p in &live {
        let owner = unsafe { &*p };
        let edge = |v: TValue| {
            if !valid(v) {
                return false;
            }
            let Some(child) = v.gc_object() else {
                return true;
            };
            // Weak tables and open cells are revisited before sweeping.
            // A black object not in that set cannot point at a white one.
            let other = unsafe { &*child };
            if owner.age >= OLD1
                && other.age < OLD0
                && owner.visits() == 0
                && !(unsafe { Heap::needs_opaque_visit(p) }
                    && other.tt == LUA_TTABLE
                    && other.age == SURVIVAL)
            {
                return false;
            }
            h.phase != Phase::Mark
                || owner.marked() != h.epoch
                || gray.contains(&p)
                || fixed.contains(&child)
                || other.marked() == h.epoch
        };
        // SAFETY: checked membership and concrete header tag. A white object
        // still awaiting sweep can refer to already freed children, so only
        // visit surviving payloads.
        unsafe {
            match (*p).tt {
                LUA_TTHREAD => {
                    if !thread(&(*p.cast::<ThreadBlock>()).thread) {
                        return false;
                    }
                }
                LUA_VCCL => {
                    let c = p.cast::<CClosure>();
                    if !(0..usize::from((*c).count())).all(|i| edge(CClosure::slot(c, i).read())) {
                        return false;
                    }
                }
                LUA_VLCL => {
                    let f = &*p.cast::<LClosure>();
                    if !edge(f.proto_value()) || !LClosure::captures(p.cast()).iter().all(edge) {
                        return false;
                    }
                }
                LUA_TPROTO => {
                    let f = &*p.cast::<RuntimeProto>();
                    if !edge(f.source.value())
                        || !f.constants.iter().copied().all(edge)
                        || !f.children.iter().all(|child| edge(child.value()))
                        || !f.up.iter().all(|u| edge(u.name.value()))
                        || !f.locals.iter().all(|v| edge(v.name.value()))
                    {
                        return false;
                    }
                }
                LUA_TUPVAL => {
                    if !valid((*p.cast::<UpVal>()).stored())
                        || ((*p.cast::<UpVal>()).owner().is_none()
                            && !edge((*p.cast::<UpVal>()).stored()))
                    {
                        return false;
                    }
                }
                LUA_TTABLE => {
                    if !(*p.cast::<Table>()).check_entries(edge) {
                        return false;
                    }
                }
                LUA_TUSERDATA if !Udata::check_entries(p.cast(), edge) => return false,
                _ => {}
            }
        }
    }
    true
}

#[cfg(test)]
impl lua_State {
    pub(in crate::core) fn test_memory_diagnostics(&mut self) {
        assert!(check(self));
        // Only introduce recoverable inconsistencies. No VM work or
        // allocation takes place until the original links are restored.
        let p = self.heap.objects;
        assert!(!p.is_null());
        unsafe {
            let next = (*p).next;
            (*p).next = p;
            assert!(!check(self));
            (*p).next = next;
            let age = (*p).age;
            (*p).age = TOUCHED2 + 1;
            assert!(!check(self));
            (*p).age = age;
        }
        let saved = self.heap.memerrmsg;
        self.heap.memerrmsg.tt = LUA_TPROTO | 64;
        assert!(!check(self));
        self.heap.memerrmsg = saved;
        self.tbclist = self.top as u32;
        assert!(!check(self));
        self.tbclist = 0;
        assert!(check(self));
    }
}
