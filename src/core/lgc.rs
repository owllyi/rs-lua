use super::lgcparams::*;
use super::{
    lfunc::{CClosure, LClosure, RuntimeProto, UpVal},
    lmem::Allocator,
    lstate::{ThreadBlock, lua_State},
    lstring::{StringTable, free_string},
    ltable::Table,
    luserdata::{Sweep, Udata},
};
use crate::{
    defs::lobject::{GCObject, TValue},
    ffi::lua::*,
};
use std::ptr::{addr_of_mut, null_mut};

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Pause,
    Mark,
    Sweep,
}

// A forwarded metatable remains on the young list until the next minor
// collection. OLD1 objects are already in the old list but still require a
// traversal, as do touched owners until their young children have aged.
pub(super) const NEW: u8 = 0;
pub(super) const SURVIVAL: u8 = 1;
pub(super) const OLD0: u8 = 2;
pub(super) const OLD1: u8 = 3;
pub(super) const OLD: u8 = 4;
pub(super) const TOUCHED1: u8 = 5;
pub(super) const TOUCHED2: u8 = 6;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Incremental,
    Minor,
    Major,
}

// Objects requiring propagation have a gray link. During minor collections old objects
// never enter the white set, so this link can also keep the remembered set.
// Strings have neither outgoing references nor a gray link.
unsafe fn gray_link(p: *mut GCObject) -> *mut *mut GCObject {
    unsafe {
        match (*p).tt {
            LUA_TUSERDATA => Udata::gray_link(p.cast()),
            LUA_TTHREAD => addr_of_mut!((*p.cast::<ThreadBlock>()).gray),
            LUA_TPROTO => addr_of_mut!((*p.cast::<RuntimeProto>()).gray),
            LUA_VLCL => addr_of_mut!((*p.cast::<LClosure>()).gray),
            LUA_TUPVAL => addr_of_mut!((*p.cast::<UpVal>()).gray),
            LUA_VCCL => addr_of_mut!((*p.cast::<CClosure>()).gray),
            LUA_TTABLE => addr_of_mut!((*p.cast::<Table>()).gray),
            _ => unreachable!("not a graph object"),
        }
    }
}

// A touched owner is already scheduled for both minor collections.
// Use the same decision before a short-key insert and at the write.
#[inline]
pub(super) fn needs_remember(owner_age: u8, child_age: u8) -> bool {
    owner_age >= OLD1 && owner_age != TOUCHED1 && child_age < OLD0
}

impl Allocator {
    #[inline]
    pub(super) unsafe fn remember_write(self, owner: *mut GCObject, v: TValue) {
        if let Some(child) = v.gc_object() {
            unsafe {
                // Mirror the visible black-to-gray transition of a table
                // write. The heap barrier still marks the child separately.
                if (*owner).needs_back_barrier(&*child) {
                    (*owner).gray_table();
                }
                // Repeated writes before the next minor collection cannot
                // extend the two visits already scheduled for this owner.
                if needs_remember((*owner).age, (*child).age) {
                    (*owner).age = TOUCHED1;
                    self.remember(owner, 2);
                }
            }
        }
    }
    // On a fresh write the new child needs at most two minor collections
    // to become old. A newly promoted parent requires just one more visit.
    unsafe fn remember(self, owner: *mut GCObject, visits: u8) {
        unsafe {
            if (*owner).visits() == 0 {
                *gray_link(owner) = self.remembered.get();
                self.remembered.set(owner);
            }
            (*owner).set_visits(visits);
        }
    }
    unsafe fn revisit_old(self, p: *mut GCObject) {
        unsafe {
            let visits = (*p).visits();
            debug_assert!(visits != 0);
            (*p).set_visits(0);
            if visits > 1 {
                (*p).age = TOUCHED2;
                self.remember(p, visits - 1);
            } else {
                (*p).age = OLD;
                if (*p).tt == LUA_TTHREAD {
                    self.remember(p, 1);
                }
            }
        }
    }
}

/// Stable storage in MainBlock, shared by cooperating coroutines. A host
/// may only execute one coroutine at a time. A heap borrow must end before
/// calling out or transferring control to a different coroutine.
pub(crate) struct SharedHeap(pub(super) *mut super::lstate::SharedState);
impl SharedHeap {
    #[inline]
    pub(super) fn raw(&self) -> *mut Heap {
        // SAFETY: the main block is stable for the lifetime of the VM.
        unsafe { &raw mut (*self.0).storage }
    }
}
impl std::ops::Deref for SharedHeap {
    type Target = Heap;
    #[inline]
    fn deref(&self) -> &Heap {
        unsafe { &*self.raw() }
    }
}
impl std::ops::DerefMut for SharedHeap {
    #[inline]
    fn deref_mut(&mut self) -> &mut Heap {
        unsafe { &mut *self.raw() }
    }
}

// The loader has no Lua stack slots for its recursive prototype graph.
// A stack-local link avoids allocating storage while handling allocation
// failure. Only partially built prototypes and Lua closures use this chain.
struct Building {
    heap: *mut Heap,
    previous: *const Building,
    value: TValue,
}
impl Drop for Building {
    fn drop(&mut self) {
        unsafe { (*self.heap).building = self.previous };
    }
}

pub(crate) struct Heap {
    #[cfg(feature = "rust-api")]
    pub(crate) roots: Option<std::rc::Rc<crate::rust_api::Roots>>,
    building: *const Building,
    revisit: *mut ThreadBlock,
    pub panicf: Option<lua_CFunction>,
    pub warnf: Option<lua_WarnFunction>,
    pub ud_warn: *mut std::ffi::c_void,
    phase: Phase,
    epoch: bool,
    marked_opaque: bool,
    gray: *mut GCObject,
    pending: *mut GCObject,
    // Last survivor in objects during sweep. New allocations prepend,
    // swept survivors append, preserving allgc order as in sweeplist.
    sweep_tail: *mut GCObject,
    weak: *mut Table,
    open: *mut UpVal,
    pub(super) blocked: bool,
    pub(super) closing: bool,
    finalizables: *mut GCObject,
    to_finalize: *mut GCObject,
    objects: *mut GCObject,
    fixed: *mut GCObject,
    pub(super) next_cycle: usize,
    pub(super) params: GcParams,
    mode: Mode,
    // A major cycle counts the objects first marked. In minor mode
    // count only objects promoted since that major cycle. Fixed strings,
    // the VM header and external string payloads do not enter either sum.
    marked_bytes: usize,
    major_base: usize,
    before_sweep: usize,
    old: *mut GCObject,
    // OLD1 zero-slot userdata need one visit but have no gray link.
    old_opaque: *mut GCObject,
    forwarded: *mut Table,
    pub strings: StringTable,
    #[cfg(feature = "c-api")]
    pub libraries: crate::libs::loadlib::Libraries,
    pub memerrmsg: TValue,
    pub literal_names: [TValue; 3],
    pub metatables: [TValue; 9],
    pub tm_names: [TValue; super::ltm::TM_NAMES.len()],
    pub running: bool,
}
impl Heap {
    pub fn new() -> Self {
        Self {
            #[cfg(feature = "rust-api")]
            roots: None,
            building: std::ptr::null(),
            phase: Phase::Pause,
            revisit: null_mut(),
            panicf: None,
            warnf: None,
            ud_warn: null_mut(),
            epoch: false,
            marked_opaque: false,
            gray: null_mut(),
            pending: null_mut(),
            sweep_tail: null_mut(),
            weak: null_mut(),
            open: null_mut(),
            blocked: false,
            closing: false,
            finalizables: null_mut(),
            to_finalize: null_mut(),
            objects: null_mut(),
            fixed: null_mut(),
            next_cycle: 8192,
            params: GcParams::default(),
            mode: Mode::Incremental,
            marked_bytes: 0,
            major_base: 0,
            before_sweep: 0,
            old: null_mut(),
            old_opaque: null_mut(),
            forwarded: null_mut(),
            strings: StringTable::new(),
            #[cfg(feature = "c-api")]
            libraries: Default::default(),
            memerrmsg: TValue::NIL,
            literal_names: [TValue::NIL; 3],
            metatables: [TValue::NIL; 9],
            tm_names: [TValue::NIL; super::ltm::TM_NAMES.len()],
            running: true,
        }
    }
    /// Link only fully initialized objects. During marking, the stack rescan
    /// or a write barrier will discover reachable new objects. During sweep,
    /// new objects belong to the surviving list and must not be freed.
    pub unsafe fn link(&mut self, obj: *mut GCObject) -> TValue {
        unsafe {
            if self.phase == Phase::Sweep && self.objects.is_null() {
                self.sweep_tail = obj;
            }
            (*obj).next = self.objects;
            (*obj).set_marked(self.epoch ^ (self.phase == Phase::Mark));
            self.objects = obj;
            TValue::object(obj)
        }
    }
    // Like luaC_fix, only called on newly interned, unique short strings
    // at state setup. They stay in the intern table until the state closes.
    pub(super) fn fix_string(&mut self, v: TValue) {
        let p = v.gc_object().unwrap();
        assert_eq!(self.objects, p);
        // SAFETY: p is the current list head. Transfer its single ownership
        // link without invoking the allocator or running a collection.
        unsafe {
            assert_eq!((*p).tt, LUA_VSHRSTR);
            self.objects = (*p).next;
            (*p).age = OLD;
            (*p).mark_reached();
            (*p).next = self.fixed;
            self.fixed = p;
        }
    }
    #[inline]
    pub fn barrier(&mut self, v: TValue) {
        if self.phase == Phase::Mark && v.tt & 64 != 0 {
            self.mark(v)
        }
    }
    // During sweep, the stored value may be in the new white set. Revisit
    // the black owner before reclaiming another object. Multiple writes to
    // the same owner share a single queue entry, including self references.
    pub(super) unsafe fn user_barrier(&mut self, p: *mut Udata, v: TValue) {
        if self.phase == Phase::Sweep && v.gc_object().is_some() {
            unsafe {
                if (*p).sweep_pending() {
                    (*p).set_sweep(Sweep::Queued);
                    *Udata::gray_link(p) = self.gray;
                    self.gray = p.cast();
                }
            }
        } else {
            self.barrier(v);
        }
    }

    // As in the forward barrier in lua_setmetatable, an old owner does
    // not need to be revisited for a new metatable. Keep that table alive
    // even if immediately removed and mark its whole graph in the next
    // minor cycle. The list contains only young tables, whose gray links
    // cannot be in the remembered set at the same time.
    pub(super) unsafe fn forward_metatable(&mut self, owner: *mut GCObject, mt: TValue) {
        if self.mode == Mode::Minor
            && let Some(t) = mt.table()
        {
            unsafe {
                let p = t.cast::<GCObject>();
                if (*owner).age >= OLD0 && (*p).age < OLD0 {
                    (*p).age = OLD0;
                    (*t).gray = self.forwarded.cast();
                    self.forwarded = t;
                }
            }
        }
    }

    pub fn revive_string(&mut self, v: TValue) {
        // A weak intern-table hit can make a not-yet-swept string live again.
        if self.phase == Phase::Sweep
            && let Some(p) = v.gc_object()
        {
            unsafe { (*p).set_marked(self.epoch) }
        }
    }
    // Keep the common table and string marking paths independent of
    // opaque userdata checks. The sole child of an opaque block is a
    // table or nil, hence recursion cannot continue beyond that child.
    #[inline(never)]
    unsafe fn mark_userdata(&mut self, p: *mut Udata) {
        // SAFETY: mark has checked the live tag and set this epoch.
        unsafe {
            if (*p).user_slots() != 0 {
                *Udata::gray_link(p) = self.gray;
                self.gray = p.cast();
                return;
            }
            self.marked_opaque = true;
            self.mark((*p).metatable());
        }
    }

    // SAFETY: the pointer is a live object whose header selects its
    // concrete allocation. Threads are charged when they are traversed
    // so the running state can be accessed through its existing borrow.
    unsafe fn object_bytes(p: *mut GCObject) -> usize {
        unsafe {
            match (*p).tt {
                LUA_TUSERDATA => (*p.cast::<Udata>()).gc_bytes(),
                LUA_TTHREAD => 0,
                LUA_TPROTO => (*p.cast::<RuntimeProto>()).gc_bytes(),
                LUA_VLCL => (*p.cast::<LClosure>()).gc_bytes(),
                LUA_TUPVAL => size_of::<UpVal>(),
                LUA_VCCL => (*p.cast::<CClosure>()).gc_bytes(),
                LUA_TTABLE => (*p.cast::<Table>()).gc_bytes(),
                LUA_VSHRSTR | LUA_VLNGSTR => super::lstring::string_bytes(p.cast()),
                _ => unreachable!("unregistered object type"),
            }
        }
    }

    pub fn mark(&mut self, v: TValue) {
        if let Some(ptr) = v.gc_object() {
            unsafe {
                if (*ptr).age >= OLD1 || (*ptr).marked() == self.epoch {
                    return;
                }
                (*ptr).set_marked(self.epoch);
                if self.phase == Phase::Mark {
                    (*ptr).mark_reached();
                    self.marked_bytes = self.marked_bytes.saturating_add(Self::object_bytes(ptr));
                }
                match (*ptr).tt {
                    LUA_TUSERDATA => return self.mark_userdata(ptr.cast()),
                    LUA_TTHREAD => (*ptr.cast::<ThreadBlock>()).gray = self.gray,
                    LUA_TPROTO => (*ptr.cast::<RuntimeProto>()).gray = self.gray,
                    LUA_VLCL => (*ptr.cast::<LClosure>()).gray = self.gray,
                    LUA_TUPVAL => (*ptr.cast::<UpVal>()).gray = self.gray,
                    LUA_VCCL => (*ptr.cast::<CClosure>()).gray = self.gray,
                    LUA_TTABLE => (*ptr.cast::<Table>()).gray = self.gray,
                    LUA_VSHRSTR | LUA_VLNGSTR => return,
                    _ => unreachable!("unregistered object type"),
                }
                self.gray = ptr;
            }
        }
    }
    #[inline]
    pub(super) fn alive(&self, v: TValue) -> bool {
        v.gc_object()
            .is_none_or(|ptr| unsafe { (*ptr).age >= OLD1 || (*ptr).marked() == self.epoch })
    }

    // A weak-key table is an ephemeron. One newly reachable value can make
    // a key in an earlier table reachable. Only graph objects can extend
    // that chain, since strings always stay live as weak keys.
    fn converge(&mut self, s: &lua_State) {
        loop {
            while !self.gray.is_null() {
                self.propagate(s);
            }
            // An opaque userdata discovered only through an ephemeron
            // may itself be a key in an earlier table, without adding any
            // gray work. Keep iterating until both sources are exhausted.
            self.marked_opaque = false;
            let mut weak = self.weak;
            while !weak.is_null() {
                unsafe {
                    (*weak).traverse(self);
                    weak = (*weak).gray.cast();
                }
            }
            if self.gray.is_null() && !self.marked_opaque {
                return;
            }
        }
    }

    fn clear_weak(&mut self, keys: bool, alloc: Allocator) {
        let mut t = self.weak;
        while !t.is_null() {
            unsafe {
                let next = (*t).gray.cast();
                (*t).clear_weak(self, keys);
                let p = t.cast::<GCObject>();
                if keys && (*p).age >= OLD1 {
                    alloc.revisit_old(p);
                }
                t = next;
            }
        }
    }

    fn atomic(&mut self, s: &lua_State) {
        // An open cell can be changed by a different thread during a mark.
        // A dead stack is not covered by the ordinary live-stack rescan.
        let mut open = self.open;
        while !open.is_null() {
            unsafe {
                self.mark(s.read_upval(TValue::object(open.cast())).unwrap());
                open = (*open).gray.cast();
            }
        }
        self.converge(s);
        if !self.finalizables.is_null() {
            // Weak values disappear before resurrection. A finalizable
            // key, in contrast, survives until at least the next cycle.
            self.clear_weak(false, s.alloc);
            self.select_finalizers(false);
            let mut p = self.to_finalize;
            while !p.is_null() {
                unsafe {
                    self.mark(TValue::object(p));
                    p = (*p).next;
                }
            }
            self.converge(s);
        }
        // Pending finalizers may have made the owner live again. Wait for
        // that fixed point, then detach before any thread stack is freed.
        while !self.open.is_null() {
            unsafe {
                let p = self.open;
                self.open = (*p).gray.cast();
                if let Some(owner) = (*p).owner()
                    && !self.alive(owner)
                {
                    let value = s.read_upval(TValue::object(p.cast())).unwrap();
                    (*p).detach(value);
                }
            }
        }
        // luaS_clearcache runs after resurrection, before either sweep.
        // SAFETY: all entries are live allocations at this point. Only
        // strings that cannot survive this collection lose their slot.
        let fallback = self.memerrmsg.string().unwrap_or(null_mut());
        for row in &mut self.strings.cache {
            for slot in row {
                if !slot.is_null() {
                    let gc = unsafe { &*slot.cast::<GCObject>() };
                    if gc.age < OLD1 && gc.marked() != self.epoch {
                        *slot = fallback;
                    }
                }
            }
        }
        // Lua 5.5 traversethread: invalidate unused stack tags only
        // after the last resurrection pass, before unmarked objects die.
        // SAFETY: atomic is non-reentrant and the revisit list contains
        // live threads, including those discovered through finalizers.
        unsafe {
            Self::thread_state(s, s.main).clear_dead_stack();
            let mut t = self.revisit;
            while !t.is_null() {
                Self::thread_state(s, addr_of_mut!((*t).thread)).clear_dead_stack();
                t = (*t).revisit;
            }
        }
        self.clear_weak(true, s.alloc);
        self.weak = null_mut();
    }

    // Objects belong to exactly one allocation list. Keeping finalizable
    // objects in their own lists, as in Lua, costs no per-object side link
    // and does not require allocation when setting a metatable.
    pub(super) fn register_finalizer(&mut self, obj: TValue) {
        let p = obj.gc_object().unwrap();
        // SAFETY: set_metatable supplies a rooted table or userdata. No
        // allocation, collection or user code intervenes during the move.
        unsafe {
            if self.closing || (*p).registered() {
                return;
            }
            let head = if (*p).age >= OLD1 {
                if Self::needs_opaque_visit(p) {
                    &mut self.old_opaque
                } else {
                    &mut self.old
                }
            } else {
                &mut self.objects
            };
            if let Some(previous) = Self::unlink(head, p) {
                if p == self.sweep_tail {
                    self.sweep_tail = previous;
                }
            } else {
                // During incremental sweep a live owner may not yet have
                // moved from the unswept list into the survivor list.
                assert!(self.phase == Phase::Sweep && Self::unlink(&mut self.pending, p).is_some());
                (*p).set_marked(self.epoch);
            }
            if (*p).tt == LUA_TUSERDATA && (*p.cast::<Udata>()).user_slots() != 0 {
                (*p.cast::<Udata>()).set_sweep(Sweep::Done);
            }
            (*p).set_registered(true);
            (*p).next = self.finalizables;
            self.finalizables = p;
        }
    }

    unsafe fn unlink(head: &mut *mut GCObject, p: *mut GCObject) -> Option<*mut GCObject> {
        let mut previous = null_mut();
        let mut link = std::ptr::from_mut(head);
        // SAFETY: exclusive access to this ownership list. No node is
        // freed while finding and updating the incoming link.
        unsafe {
            while !(*link).is_null() {
                let node = *link;
                if node == p {
                    *link = (*node).next;
                    return Some(previous);
                }
                previous = node;
                link = &raw mut (*node).next;
            }
        }
        None
    }

    unsafe fn needs_opaque_visit(p: *mut GCObject) -> bool {
        // SAFETY: p is a live graph object. Inspect slots only after tag.
        unsafe {
            (*p).age == OLD1 && (*p).tt == LUA_TUSERDATA && (*p.cast::<Udata>()).user_slots() == 0
        }
    }

    fn pop_finalizer(&mut self) -> TValue {
        let p = self.to_finalize;
        // SAFETY: restore ordinary ownership before __gc can re-register
        // this object, even if the method was changed or removed.
        unsafe {
            self.to_finalize = (*p).next;
            (*p).set_registered(false);
            let head = if (*p).age < OLD1 {
                &mut self.objects
            } else if Self::needs_opaque_visit(p) {
                &mut self.old_opaque
            } else {
                &mut self.old
            };
            (*p).next = *head;
            *head = p;
            TValue::object(p)
        }
    }

    #[inline]
    fn final_lists(&self) -> [*mut GCObject; 2] {
        [self.finalizables, self.to_finalize]
    }

    // Registration order is independent of both creation and sweep order.
    // Detach the complete batch before marking even one of its objects:
    // finalizers can hold references to one another.
    fn select_finalizers(&mut self, all: bool) {
        let mut link = addr_of_mut!(self.finalizables);
        let mut tail = addr_of_mut!(self.to_finalize);
        unsafe {
            while !(*tail).is_null() {
                tail = &raw mut (**tail).next;
            }
            while !(*link).is_null() {
                let p = *link;
                let next = &raw mut (*p).next;
                if all || ((*p).age < OLD1 && (*p).marked() != self.epoch) {
                    *link = *next;
                    *tail = p;
                    tail = next;
                } else {
                    link = next;
                }
            }
            *tail = null_mut();
        }
    }
    fn propagate(&mut self, running: &lua_State) -> usize {
        unsafe {
            let head = self.gray;
            // luaC_step budgets traversed slots, not a flat cost per object.
            let slots = match (*head).tt {
                LUA_TUSERDATA => {
                    let p = head.cast::<Udata>();
                    self.gray = *Udata::gray_link(p);
                    // Registered objects are not part of the incremental
                    // sweep list. Their writes cannot need a sweep revisit.
                    let pending = !(*head).registered();
                    if pending {
                        (*p).set_sweep(Sweep::Pending);
                    }
                    Udata::traverse(p, self);
                    (*p).user_slots()
                }
                LUA_TTHREAD => {
                    let t = head.cast::<ThreadBlock>();
                    self.gray = (*t).gray;
                    (*t).revisit = self.revisit;
                    self.revisit = t;
                    let thread = Self::thread_state(running, addr_of_mut!((*t).thread));
                    if self.phase == Phase::Mark {
                        self.marked_bytes = self.marked_bytes.saturating_add(thread.gc_bytes());
                    }
                    self.mark_thread(thread);
                    thread.top
                }
                LUA_TTABLE => {
                    let t = head.cast::<Table>();
                    let slots = (*t).trace_slots();
                    self.gray = (*t).gray;
                    if (*t).traverse(self) {
                        (*t).gray = self.weak.cast();
                        self.weak = t;
                        return 1 + slots;
                    }
                    if self.phase == Phase::Mark {
                        (*head).finish_table_scan();
                    }
                    slots
                }
                LUA_TPROTO => {
                    let p = head.cast::<RuntimeProto>();
                    self.gray = (*p).gray;
                    let proto = &*p;
                    proto.traverse(self);
                    proto.constants.len()
                        + proto.up.len()
                        + proto.children.len()
                        + proto.locals.len()
                }
                LUA_TUPVAL => {
                    let p = head.cast::<UpVal>();
                    self.gray = (*p).gray;
                    // The cell is strong, but the open stack owner is not.
                    // Old cells always have old owners, revisited via the
                    // thread remembered set during minor collections.
                    self.mark(running.read_upval(TValue::object(head)).unwrap());
                    if (*head).age < OLD1 && (*p).owner().is_some() {
                        (*p).gray = self.open.cast();
                        self.open = p;
                    }
                    0
                }
                LUA_VLCL => {
                    let f = &*head.cast::<LClosure>();
                    self.gray = f.gray;
                    self.mark(f.proto_value());
                    let slots = LClosure::captures(head.cast());
                    for v in slots.iter() {
                        self.mark(v)
                    }
                    slots.len()
                }
                LUA_VCCL => {
                    let p = head.cast::<CClosure>();
                    self.gray = (*p).gray;
                    for i in 0..usize::from((*p).count()) {
                        self.mark(CClosure::slot(p, i).read())
                    }
                    usize::from((*p).count())
                }
                _ => unreachable!("not a graph object"),
            };
            if (*head).age >= OLD1 {
                running.alloc.revisit_old(head);
            }
            1 + slots
        }
    }
    unsafe fn free(&mut self, alloc: Allocator, p: *mut GCObject) {
        unsafe {
            match (*p).tt {
                LUA_TUSERDATA => Udata::free(p.cast(), alloc),
                LUA_TTHREAD => ThreadBlock::free(p.cast(), alloc),
                LUA_TPROTO => RuntimeProto::free(p.cast(), alloc),
                LUA_VLCL => LClosure::free(p.cast(), alloc),
                LUA_TUPVAL => {
                    alloc.resize(p.cast::<UpVal>(), 1, 0);
                }
                LUA_TTABLE => Table::free(p.cast(), alloc),
                LUA_VCCL => CClosure::free(p.cast(), alloc),
                LUA_VSHRSTR | LUA_VLNGSTR => free_string(alloc, &mut self.strings, p.cast()),
                _ => unreachable!("unregistered object type"),
            }
        }
    }
    fn sweep_one(&mut self, alloc: Allocator) {
        unsafe {
            let p = self.pending;
            self.pending = (*p).next;
            if (*p).marked() == self.epoch {
                (*p).clear_color();
                if (*p).tt == LUA_TUSERDATA && (*p.cast::<Udata>()).user_slots() != 0 {
                    (*p.cast::<Udata>()).set_sweep(Sweep::Done);
                }
                (*p).next = null_mut();
                if self.sweep_tail.is_null() {
                    debug_assert!(self.objects.is_null());
                    self.objects = p;
                } else {
                    // SAFETY: the tail belongs to the disjoint live list.
                    // Registration repairs it before detaching its owner.
                    (*self.sweep_tail).next = p;
                }
                self.sweep_tail = p;
            } else {
                self.free(alloc, p)
            }
        }
    }
    pub fn close(&mut self, alloc: Allocator) {
        // MainBlock is freed by lua_Alloc, so explicitly release Rust ownership.
        #[cfg(feature = "rust-api")]
        drop(self.roots.take());
        for mut p in [
            self.objects,
            self.pending,
            self.old,
            self.old_opaque,
            self.fixed,
        ]
        .into_iter()
        .chain(self.final_lists())
        {
            while !p.is_null() {
                unsafe {
                    let next = (*p).next;
                    self.free(alloc, p);
                    p = next;
                }
            }
        }
        self.strings.close(alloc);
        // An external string's deallocator may reside in a loaded module.
        #[cfg(feature = "c-api")]
        self.libraries.close(alloc);
    }
}

impl Heap {
    // SAFETY: thread is the stable main state or a live, linked child of
    // this VM. Use the existing reference for the current state.
    unsafe fn thread_state(running: &lua_State, thread: *mut lua_State) -> &lua_State {
        if std::ptr::eq(thread, running) {
            running
        } else {
            unsafe { &*super::active::resolve(thread) }
        }
    }
    fn mark_thread(&mut self, state: &lua_State) {
        let mut uv = state.openupval;
        while !uv.is_null() {
            unsafe {
                self.mark(TValue::object(uv.cast()));
                uv = (*uv).next;
            }
        }
        for i in 0..state.top {
            self.mark(state.slot(i))
        }
    }
    fn mark_roots(&mut self, s: &lua_State) {
        #[cfg(feature = "rust-api")]
        if let Some(roots) = self.roots.clone() {
            roots.trace(|value| self.mark(value));
        }
        let mut root = self.building;
        while !root.is_null() {
            unsafe {
                self.mark((*root).value);
                root = (*root).previous;
            }
        }
        // An emergency sweep may leave objects waiting for a later, normal
        // finalizer run. Keep them and their descendants even when there are
        // no newly registered finalizers in this cycle.
        {
            let mut p = self.to_finalize;
            while !p.is_null() {
                unsafe {
                    self.mark(TValue::object(p));
                    p = (*p).next;
                }
            }
        }
        super::active::trace(s.main, |v| self.mark(v));
        self.mark(s.registry);
        for root in self.metatables {
            self.mark(root);
        }
        self.mark_thread(unsafe { Self::thread_state(s, s.main) });
        self.mark(s.identity());
        let mut parent = super::active::resolve(s.caller);
        while !parent.is_null() {
            unsafe {
                self.mark((*parent).identity());
                parent = super::active::resolve((*parent).caller);
            }
        }
        // Stacks have no write barrier. Re-scan every reachable coroutine
        // after propagation, including stacks mutated through lua_xmove.
        let mut t = self.revisit;
        while !t.is_null() {
            unsafe {
                self.mark_thread(Self::thread_state(s, addr_of_mut!((*t).thread)));
                t = (*t).revisit;
            }
        }
    }
}

#[cfg(feature = "c-api")]
#[allow(
    improper_ctypes,
    reason = "The C warning adapter only receives an opaque state"
)]
unsafe extern "C" {
    fn rs_gc_warn(l: *mut lua_State) -> std::ffi::c_int;
}

impl lua_State {
    pub(super) fn luaC_closefinalizers(&mut self) {
        self.heap.closing = true;
        self.heap.select_finalizers(true);
        // os.exit(code, true) can re-enter shutdown from __gc. The
        // active object has already left the queue. Finish the remaining
        // callbacks without re-enabling collection or new registrations.
        self.drain_finalizers();
    }

    fn run_finalizers(&mut self) {
        if !self.heap.blocked {
            self.drain_finalizers();
        }
    }

    fn drain_finalizers(&mut self) {
        if self.heap.to_finalize.is_null() {
            return;
        }
        let blocked = std::mem::replace(&mut self.heap.blocked, true);
        while !self.heap.to_finalize.is_null() {
            // As in luaD_checkminstack, failure must leave the entire queue
            // linked and rooted for the next collection. At state shutdown
            // there is no later cycle, so attempt every pending callback.
            if !self.heap.closing && !self.finalizer_space() {
                break;
            }
            let obj = self.heap.pop_finalizer();
            // Re-read the current metatable. Removing __gc cancels the
            // method, and assigning the metatable again can rearm it.
            let Some(tm) = self.luaT_gettmbyobj(obj, 2) else {
                continue;
            };
            let top = self.top;
            let status = if self.reserve(2) {
                self.push(tm);
                self.push(obj);
                // No borrow of stack, table or shared heap crosses a callback.
                let previous = std::mem::replace(&mut self.hooks.finalizer, top as u32);
                let rc = unsafe { super::ldo::luaD_pcall(self, 1, 0, 0) };
                self.hooks.finalizer = previous;
                rc
            } else {
                self.push(self.heap.memerrmsg);
                LUA_ERRMEM
            };
            if status != LUA_OK && self.heap.warnf.is_some() {
                #[cfg(feature = "c-api")]
                let _ = unsafe { crate::ffi::bridge::invoke_c(self, rs_gc_warn) };
                #[cfg(not(feature = "c-api"))]
                {
                    let msg = self
                        .string_at(-1)
                        .map_or(c"error object is not a string".as_ptr(), |s| {
                            s.as_ptr().cast()
                        });
                    for piece in [c"error in ".as_ptr(), c"__gc".as_ptr(), c" (".as_ptr(), msg] {
                        unsafe { crate::libs::lauxlib::emit_warning(self, piece, 1) };
                    }
                    unsafe { crate::libs::lauxlib::emit_warning(self, c")".as_ptr(), 0) };
                }
            }
            self.top = top;
        }
        self.heap.blocked = blocked;
    }
}

impl Heap {
    fn schedule_minor(&mut self, live: usize) {
        self.next_cycle = live.saturating_add(self.params.apply(MINORMUL, self.major_base));
    }

    // All survivors of the preceding full collection are old. New allocations
    // are always linked into objects (the young list in this mode).
    fn enter_minor(&mut self, alloc: Allocator) {
        debug_assert!(self.phase == Phase::Pause && self.old.is_null());
        self.mode = Mode::Minor;
        self.old = std::mem::replace(&mut self.objects, null_mut());
        for mut p in [self.old].into_iter().chain(self.final_lists()) {
            unsafe {
                while !p.is_null() {
                    (*p).age = OLD;
                    if (*p).tt == LUA_TTHREAD {
                        alloc.remember(p, 1);
                    }
                    p = (*p).next;
                }
            }
        }
        self.major_base = self.marked_bytes;
        self.marked_bytes = 0;
        self.schedule_minor(alloc.bytes());
    }

    fn leave_minor(&mut self, alloc: Allocator, to: Mode) {
        debug_assert!(self.phase == Phase::Pause && self.mode == Mode::Minor);
        alloc.remembered.set(null_mut());
        while !self.forwarded.is_null() {
            let t = self.forwarded;
            unsafe {
                self.forwarded = (*t).gray.cast();
                (*t.cast::<GCObject>()).age = NEW;
            }
        }
        // Restore a single generation. Registered objects keep their own
        // order and must lose stale visits along with ordinary survivors.
        for mut p in [
            std::mem::replace(&mut self.old, null_mut()),
            std::mem::replace(&mut self.old_opaque, null_mut()),
        ]
        .into_iter()
        .chain(self.final_lists())
        {
            while !p.is_null() {
                unsafe {
                    let next = (*p).next;
                    let ordinary = !(*p).registered();
                    if ordinary {
                        (*p).next = self.objects;
                        self.objects = p;
                    }
                    (*p).set_marked(self.epoch);
                    (*p).age = NEW;
                    (*p).set_visits(0);
                    p = next;
                }
            }
        }
        self.mode = to;
        self.next_cycle = alloc
            .bytes()
            .saturating_add(self.params.apply(STEPSIZE, 100));
    }

    // A minor cycle is atomic, including weak-key convergence. Do not
    // traverse or sweep the old list. A remembered thread is scanned every
    // time because writes to its stack are not individually barriered.
    fn young_collection(&mut self, s: &lua_State) {
        debug_assert!(self.phase == Phase::Pause && self.gray.is_null());
        let alloc = s.alloc;
        self.revisit = null_mut();
        self.epoch = !self.epoch;
        self.gray = alloc.remembered.replace(null_mut());
        while !self.forwarded.is_null() {
            let t = self.forwarded;
            // SAFETY: forward_metatable enqueues a table once, and its
            // link must be consumed before mark reuses it for propagation.
            unsafe {
                self.forwarded = (*t).gray.cast();
                self.mark(TValue::object(t.cast()));
            }
        }
        // Consume forwarded links first: marking a metatable reuses them.
        // Ordinary opaque owners leave their one-cycle list now. Registered
        // owners must remain in registration or pending callback order.
        unsafe {
            while !self.old_opaque.is_null() {
                let p = self.old_opaque;
                self.old_opaque = (*p).next;
                (*p).next = self.old;
                self.old = p;
                (*p).age = OLD;
                self.mark((*p.cast::<Udata>()).metatable());
            }
            for mut p in self.final_lists() {
                while !p.is_null() {
                    if Self::needs_opaque_visit(p) {
                        (*p).age = OLD;
                        self.mark((*p.cast::<Udata>()).metatable());
                    }
                    p = (*p).next;
                }
            }
        }
        self.mark_roots(s);
        self.atomic(s);
        let mut p = std::mem::replace(&mut self.objects, null_mut());
        unsafe {
            while !p.is_null() {
                let next = (*p).next;
                if (*p).marked() == self.epoch && (*p).age != NEW {
                    let bytes = if (*p).tt == LUA_TTHREAD {
                        Self::thread_state(s, addr_of_mut!((*p.cast::<ThreadBlock>()).thread))
                            .gc_bytes()
                    } else {
                        Self::object_bytes(p)
                    };
                    self.marked_bytes = self.marked_bytes.saturating_add(bytes);
                }
                if (*p).marked() != self.epoch {
                    self.free(alloc, p);
                } else if (*p).age == NEW {
                    (*p).age = SURVIVAL;
                    (*p).next = self.objects;
                    self.objects = p;
                } else if (*p).tt == LUA_TUSERDATA && (*p.cast::<Udata>()).user_slots() == 0 {
                    // The metatable may have been assigned just before
                    // promotion and still be young. Revisit it next time.
                    (*p).age = OLD1;
                    (*p).next = self.old_opaque;
                    self.old_opaque = p;
                } else {
                    (*p).next = self.old;
                    self.old = p;
                    if matches!((*p).tt, LUA_VSHRSTR | LUA_VLNGSTR) {
                        (*p).age = OLD;
                    } else {
                        (*p).age = OLD1;
                        alloc.remember(p, 1);
                    }
                }
                p = next;
            }
            // All registered young objects survived: atomic queued and
            // marked the unreachable ones before clearing the weak keys.
            for mut p in self.final_lists() {
                while !p.is_null() {
                    if (*p).age < OLD1 {
                        debug_assert!((*p).marked() == self.epoch);
                        if (*p).age == NEW {
                            (*p).age = SURVIVAL;
                        } else {
                            (*p).age = OLD1;
                            self.marked_bytes =
                                self.marked_bytes.saturating_add(Self::object_bytes(p));
                            if (*p).tt != LUA_TUSERDATA || (*p.cast::<Udata>()).user_slots() != 0 {
                                alloc.remember(p, 1);
                            }
                        }
                    }
                    p = (*p).next;
                }
            }
        }
        let live = alloc.bytes();
        let limit = self.params.apply(MINORMAJOR, self.major_base);
        if limit != 0 && self.marked_bytes >= limit {
            self.leave_minor(alloc, Mode::Major);
            self.major_base = self.marked_bytes;
            self.marked_bytes = 0;
        } else {
            self.schedule_minor(live);
        }
    }

    fn end_incremental(&mut self, alloc: Allocator) {
        // Finalizable objects do not go through sweep_one. Clear their
        // colour before resuming Lua or entering minor mode.
        for mut p in self.final_lists() {
            while !p.is_null() {
                // SAFETY: no callbacks or list mutation during this pass.
                unsafe {
                    (*p).clear_color();
                    p = (*p).next;
                }
            }
        }
        let live = alloc.bytes();
        let before = self.before_sweep;
        let growth = (before as isize).saturating_sub(self.major_base as isize);
        if self.mode == Mode::Major
            && (before as isize).saturating_sub(self.marked_bytes as isize)
                > self.params.apply_signed(MAJORMINOR, growth)
        {
            self.enter_minor(alloc);
        } else {
            self.major_base = self.marked_bytes;
            self.next_cycle = self.params.apply(PAUSE, self.marked_bytes).max(live);
        }
    }
}

/// Shared control operations. Only the C adapter reads a variadic argument list.
pub(crate) enum GcRequest {
    Stop,
    Restart,
    Collect,
    Kilobytes,
    Remainder,
    Step(usize),
    IsRunning,
    Generational,
    Incremental,
    Param(i32, i32),
}
impl lua_State {
    #[cfg(any(feature = "c-api", not(feature = "rust-api")))]
    pub(crate) fn gc_blocked(&self) -> bool {
        self.heap.blocked
    }

    pub(crate) fn gc_control(&mut self, request: GcRequest) -> i32 {
        use GcRequest::*;
        if self.heap.blocked {
            return -1;
        }
        match request {
            Stop => self.heap.running = false,
            Restart => {
                self.heap.running = true;
                self.heap.next_cycle = self.alloc.bytes();
            }
            Collect => self.luaC_fullgc(),
            Kilobytes => return (self.alloc.bytes() >> 10) as i32,
            Remainder => return (self.alloc.bytes() & 1023) as i32,
            Step(bytes) => return self.luaC_step(bytes) as i32,
            IsRunning => return self.heap.running as i32,
            Generational => return self.luaC_changemode(true),
            Incremental => return self.luaC_changemode(false),
            Param(index, value) => return self.heap.params.param(index, value),
        }
        0
    }

    #[inline]
    pub(crate) fn gc_due(&self) -> bool {
        !self.heap.blocked && self.alloc.bytes() >= self.heap.next_cycle
    }

    pub fn luaC_checkGC(&mut self) {
        if self.gc_due() {
            if self.heap.running {
                self.basic_step();
            } else {
                // luaC_step postpones a check made while the user has
                // stopped collection. An explicit GCSTEP still spends
                // this credit, and a restart clears it.
                self.heap.next_cycle = self.alloc.bytes().saturating_add(20_000);
            }
        }
    }

    #[cold]
    fn basic_step(&mut self) -> bool {
        count_vm!(GcStep);
        if self.heap.mode == Mode::Minor {
            unsafe { (*self.heap.raw()).young_collection(self) };
            if self.heap.mode == Mode::Minor {
                self.run_finalizers();
            }
            return false;
        }
        let size = self.heap.params.apply(STEPSIZE, 100);
        let work = self.heap.params.apply(STEPMUL, size / size_of::<usize>());
        let done = self.advance(if work == 0 { usize::MAX } else { work });
        if !done {
            self.heap.next_cycle = self.alloc.bytes().saturating_add(size);
        }
        done && self.heap.mode != Mode::Minor
    }

    pub(super) fn luaC_step(&mut self, bytes: usize) -> bool {
        if bytes as isize > 0 {
            self.heap.next_cycle = self.heap.next_cycle.saturating_sub(bytes);
            if self.alloc.bytes() < self.heap.next_cycle {
                return false;
            }
        }
        let running = self.heap.running;
        self.heap.running = true;
        let done = self.basic_step();
        self.heap.running = running;
        done
    }

    pub(super) fn luaC_changemode(&mut self, to_gen: bool) -> std::ffi::c_int {
        let old = if self.heap.mode == Mode::Incremental {
            8
        } else {
            7
        };
        if self.heap.mode == Mode::Major {
            self.heap.mode = Mode::Incremental;
        }
        if to_gen && self.heap.mode == Mode::Incremental {
            self.luaC_fullgc();
            let alloc = self.alloc;
            self.heap.enter_minor(alloc);
        } else if !to_gen && self.heap.mode == Mode::Minor {
            let alloc = self.alloc;
            self.heap.leave_minor(alloc, Mode::Incremental);
        }
        old
    }

    fn advance(&mut self, mut work: usize) -> bool {
        let heap = unsafe { &mut *self.heap.raw() };
        while work > 0 {
            work -= 1;
            match heap.phase {
                Phase::Pause => {
                    heap.revisit = null_mut();
                    heap.epoch = !heap.epoch;
                    heap.phase = Phase::Mark;
                    // The main state has no collectable header in this VM.
                    // Charge its thread, stack and call frames exactly once.
                    heap.marked_bytes = unsafe { Heap::thread_state(self, self.main) }.gc_bytes();
                    heap.mark_roots(self);
                }
                Phase::Mark => {
                    if heap.gray.is_null() {
                        heap.mark_roots(self);
                        if heap.gray.is_null() {
                            heap.atomic(self);
                            heap.before_sweep = self.alloc.bytes();
                            heap.pending = std::mem::replace(&mut heap.objects, null_mut());
                            heap.phase = Phase::Sweep;
                            if work < usize::MAX / 2 {
                                return false;
                            }
                            continue;
                        }
                    }
                    let slots = heap.propagate(self);
                    work = work.saturating_sub(slots - 1);
                }
                Phase::Sweep => {
                    if !heap.gray.is_null() {
                        let slots = heap.propagate(self);
                        work = work.saturating_sub(slots - 1);
                        continue;
                    }
                    if !heap.pending.is_null() {
                        heap.sweep_one(self.alloc)
                    }
                    if heap.pending.is_null() {
                        heap.sweep_tail = null_mut();
                        heap.phase = Phase::Pause;
                        heap.end_incremental(self.alloc);
                        self.run_finalizers();
                        return true;
                    }
                }
            }
        }
        false
    }
    pub fn luaC_fullgc(&mut self) {
        if !self.heap.blocked {
            self.full_collection(false);
            let alloc = self.alloc;
            self.heap.strings.trim(alloc);
            {
                self.calls.trim(self.alloc);
                self.trim_after_collection();
            }
        }
    }

    // No callback or non-local transfer is permitted inside this scope.
    #[inline]
    pub(super) fn building<T>(&mut self, value: TValue, fill: impl FnOnce(&mut Self) -> T) -> T {
        debug_assert!(value.proto().is_some() || value.lua_closure().is_some());
        let root = Building {
            heap: self.heap.raw(),
            previous: self.heap.building,
            value,
        };
        self.heap.building = &raw const root;
        fill(self)
    }

    /// For a single, restartable host allocation at a GC-safe point only.
    /// All live values must already be rooted. Neither heap borrows nor
    /// non-idempotent operations can span the call to the collector.
    #[inline]
    pub(crate) fn try_alloc<T>(
        &mut self,
        mut request: impl FnMut(&mut Self) -> Option<T>,
    ) -> Option<T> {
        match request(self) {
            Some(v) => Some(v),
            None if self.can_retry() => request(self),
            None => None,
        }
    }

    #[cold]
    fn can_retry(&mut self) -> bool {
        if self.heap.blocked || self.registry.table().is_none() {
            return false;
        }
        self.full_collection(true);
        // A full collection in generational mode just promoted the graph
        // under construction. Its remaining fields may still acquire young
        // children. Revisit the unfinished owners until these too are old.
        if self.heap.mode == Mode::Minor {
            let mut root = self.heap.building;
            while !root.is_null() {
                unsafe {
                    self.alloc.remember((*root).value.gc_object().unwrap(), 2);
                    root = (*root).previous;
                }
            }
        }
        true
    }

    fn full_collection(&mut self, emergency: bool) {
        // A user pause does not suppress emergency collection. Do not
        // change the user's running flag or invoke Lua __gc on this path.
        self.heap.blocked = emergency;
        let mode = self.heap.mode;
        if self.heap.mode == Mode::Minor {
            let alloc = self.alloc;
            self.heap.leave_minor(alloc, Mode::Incremental);
        }
        self.heap.mode = Mode::Incremental;
        match self.heap.phase {
            Phase::Pause => {}
            Phase::Mark => {
                // Discard an unfinished mark without making an atomic
                // decision. Completing it first could invoke a rearmed
                // finalizer twice during a single full collection.
                let h = &mut *self.heap;
                debug_assert!(h.pending.is_null() && h.old.is_null());
                for mut p in [h.objects].into_iter().chain(h.final_lists()) {
                    while !p.is_null() {
                        unsafe {
                            (*p).clear_color();
                            (*p).set_marked(h.epoch);
                            p = (*p).next;
                        }
                    }
                }
                h.gray = null_mut();
                h.open = null_mut();
                h.weak = null_mut();
                h.revisit = null_mut();
                h.phase = Phase::Pause;
            }
            Phase::Sweep => {
                self.advance(usize::MAX);
            }
        }
        self.advance(usize::MAX);
        self.heap.blocked = false;
        if mode == Mode::Minor {
            let alloc = self.alloc;
            self.heap.enter_minor(alloc);
        } else {
            self.heap.mode = mode;
        }
    }
}

#[cfg(all(test, any(feature = "c-api", feature = "rust-api")))]
impl Heap {
    pub(super) fn check_generation(&self, value: TValue, age: u8, visits: u8) {
        assert!(self.mode == Mode::Minor);
        assert_eq!(self.live_metadata(value, age >= OLD1), (age, visits));
    }

    fn live_metadata(&self, value: TValue, old: bool) -> (u8, u8) {
        self.lookup_metadata(value.gc_object().unwrap(), old)
            .expect("object absent from expected generation")
    }

    fn lookup_metadata(&self, expected: *mut GCObject, old: bool) -> Option<(u8, u8)> {
        // SAFETY: traverse owning lists without dereferencing the
        // candidate pointer itself. Finalizer lists span both generations.
        for mut node in [self.objects, self.old, self.old_opaque]
            .into_iter()
            .chain(self.final_lists())
        {
            unsafe {
                while !node.is_null() {
                    if node == expected && ((*node).age >= OLD1) == old {
                        return Some(((*node).age, (*node).visits()));
                    }
                    node = (*node).next;
                }
            }
        }
        None
    }
}

#[cfg(all(test, any(feature = "c-api", feature = "rust-api")))]
impl lua_State {
    pub(super) fn check_sweep_weak_values(&mut self) {
        self.heap.running = false;
        let weak = self.luaH_new(2, 0).unwrap();
        self.push(weak);
        let mt = self.luaH_new(0, 1).unwrap();
        self.push(mt);
        let key = self.luaS_newlstr(b"__mode").unwrap();
        let mode = self.luaS_newlstr(b"v").unwrap();
        // SAFETY: both tables are rooted and the mode key is interned.
        unsafe { self.api_set(mt.table().unwrap(), key, mode) }.unwrap();
        self.set_metatable(weak, mt);
        self.top -= 1;
        self.luaC_fullgc();
        let table = weak.table().unwrap();
        // SAFETY: the weak table stays rooted throughout. Read only the
        // slot value, never dereference an object after its root is gone.
        let slot = |i| unsafe { (*table).luaH_getint(i) };
        for _ in 0..128 {
            assert!(self.heap.phase == Phase::Pause);
            while self.heap.phase != Phase::Sweep {
                self.advance(1);
            }
            let first = self.luaH_new(0, 0).unwrap();
            let second = self.luaH_new(0, 0).unwrap();
            self.push(second);
            // SAFETY: both array slots are preallocated and the table is
            // rooted. These writes cannot allocate or trigger a collection.
            unsafe {
                self.api_set(table, TValue::integer(1), first).unwrap();
                self.api_set(table, TValue::integer(2), second).unwrap();
            }
            assert!(self.heap.phase == Phase::Sweep);
            let a = first.gc_object().unwrap();
            let b = second.gc_object().unwrap();
            self.heap.live_metadata(first, false);
            self.heap.live_metadata(second, false);
            assert!(self.advance(usize::MAX));
            assert_eq!(slot(1).gc_object(), Some(a));
            self.advance(1);
            while !self.heap.gray.is_null() {
                self.advance(1);
            }
            assert!(self.heap.phase == Phase::Mark);
            assert_eq!(slot(1).gc_object(), Some(a));
            self.advance(1);
            assert!(self.heap.phase == Phase::Sweep);
            assert_eq!(slot(1).tt, LUA_TNIL);
            assert_eq!(slot(2).gc_object(), Some(b));
            self.top -= 1;
            assert!(self.advance(usize::MAX));
            assert!(self.heap.lookup_metadata(a, false).is_none());
            self.heap.live_metadata(second, false);
            assert_eq!(slot(2).gc_object(), Some(b));
            self.luaC_fullgc();
            assert_eq!(slot(2).tt, LUA_TNIL);
            assert!(self.heap.lookup_metadata(b, false).is_none());
        }
    }

    pub(super) fn check_userdata_phases(&mut self) {
        use super::luserdata::{get_user_value, set_user_value};
        let owner = self.luaS_newudata(0, 1).unwrap();
        self.push(owner);
        self.luaC_fullgc();
        self.heap.running = false;
        for _ in 0..128 {
            assert!(self.heap.phase == Phase::Pause);
            self.advance(1);
            while !self.heap.gray.is_null() {
                self.advance(1);
            }
            assert!(self.heap.phase == Phase::Mark && self.heap.alive(owner));
            let child = self.luaH_new(0, 0).unwrap();
            let ptr = child.gc_object().unwrap();
            assert!(!self.heap.alive(child));
            self.push(child);
            // SAFETY: the rooted userdata at -2 owns slot 1, and the
            // child at -1 remains on the stack until the API consumes it.
            assert_eq!(set_user_value(self, -2, 1), 1);
            assert_eq!(self.heap.gray, ptr);
            assert!(self.heap.alive(child));
            self.advance(1);
            assert!(self.heap.gray.is_null() && self.heap.alive(child));
            self.advance(1);
            assert!(self.heap.phase == Phase::Sweep);
            assert!(self.advance(usize::MAX));
            self.heap.live_metadata(child, false);
            // SAFETY: the owner remains at -1 with one user value.
            assert_eq!(get_user_value(self, -1, 1), LUA_TTABLE as i32);
            assert_eq!(self.slot(self.top - 1).gc_object(), Some(ptr));
            self.top -= 1;
            self.push(TValue::NIL);
            // SAFETY: same rooted owner and slot, clearing its only edge.
            assert_eq!(set_user_value(self, -2, 1), 1);
            self.luaC_fullgc();
            assert!(self.heap.lookup_metadata(ptr, false).is_none());
        }
    }

    pub(super) fn check_sweep_order(&mut self) {
        self.heap.running = false;
        let older = self.luaH_new(0, 0).unwrap();
        self.push(older);
        let newer = self.luaH_new(0, 0).unwrap();
        self.push(newer);
        self.advance(1);
        while self.heap.phase == Phase::Mark {
            self.advance(1);
        }
        assert!(self.heap.phase == Phase::Sweep);
        assert_eq!(self.heap.pending, newer.gc_object().unwrap());
        let first = self.luaH_new(0, 0).unwrap();
        self.push(first);
        assert_eq!(self.heap.sweep_tail, first.gc_object().unwrap());
        self.heap.register_finalizer(first);
        assert!(self.heap.sweep_tail.is_null() && self.heap.objects.is_null());
        self.advance(1);
        assert_eq!(self.heap.sweep_tail, newer.gc_object().unwrap());
        let head = self.luaH_new(0, 0).unwrap();
        self.push(head);
        self.heap.register_finalizer(newer);
        assert_eq!(self.heap.sweep_tail, head.gc_object().unwrap());
        self.advance(1);
        assert_eq!(self.heap.sweep_tail, older.gc_object().unwrap());
        assert!(self.advance(usize::MAX));
        assert!(self.heap.sweep_tail.is_null());
        for _ in 0..2 {
            self.luaC_fullgc();
            assert_eq!(self.heap.objects, head.gc_object().unwrap());
            // SAFETY: both tables remain rooted. Newer survivors precede older ones.
            assert_eq!(
                unsafe { (*self.heap.objects).next },
                older.gc_object().unwrap()
            );
        }
        self.top -= 4;
    }

    pub(super) fn check_finalizer_ownership(&mut self) {
        use super::luserdata::{get_user_value, set_user_value};
        self.heap.running = false;
        // Registration during sweep must preserve a queued write and
        // transfer only the ownership link out of the pending list.
        let owner = self.luaS_newudata(13, 1).unwrap();
        self.push(owner);
        self.luaC_fullgc();
        self.advance(1);
        while self.heap.phase == Phase::Mark {
            self.advance(1);
        }
        assert!(self.heap.phase == Phase::Sweep);
        let child = self.luaH_new(1, 0).unwrap();
        self.push(child);
        // SAFETY: owner at -2 has one slot and child is at the top.
        assert_eq!(set_user_value(self, -2, 1), 1);
        assert_eq!(self.heap.gray, owner.gc_object().unwrap());
        self.heap.register_finalizer(owner);
        self.heap.register_finalizer(owner);
        assert!(self.advance(usize::MAX));
        self.heap.live_metadata(owner, false);
        self.luaC_fullgc();
        // SAFETY: the rooted owner remains at -1.
        assert_eq!(get_user_value(self, -1, 1), LUA_TTABLE as i32);
        assert_eq!(self.slot(self.top - 1).gc_object(), child.gc_object());
        self.top -= 1;

        // A full collection can interrupt an unfinished mark. Registered
        // owners must be recolored before the fresh traversal starts.
        let other = self.luaH_new(0, 0).unwrap();
        self.push(other);
        self.advance(1);
        assert!(self.heap.phase == Phase::Mark);
        self.heap.register_finalizer(other);
        self.luaC_fullgc();
        assert_eq!(self.heap.finalizables, other.gc_object().unwrap());
        self.top -= 2;
        self.full_collection(true);
        assert_eq!(self.heap.to_finalize, other.gc_object().unwrap());
        assert!(self.heap.finalizables.is_null());
        self.full_collection(true);
        self.heap.live_metadata(child, false);
        self.luaC_fullgc();
        assert!(self.heap.to_finalize.is_null());
        // No method installed: the objects return to ordinary ownership,
        // then the next cycle frees the whole graph exactly once.
        self.luaC_fullgc();
        for v in [other, owner, child] {
            assert!(
                self.heap
                    .lookup_metadata(v.gc_object().unwrap(), false)
                    .is_none()
            );
        }
    }

    pub(super) fn check_incremental_edges(&mut self) {
        self.luaC_fullgc();
        self.heap.running = false;
        let table = self.luaH_new(0, 0).unwrap();
        self.push(table);
        let data = self.luaS_newudata(0, 1).unwrap();
        self.push(data);
        // Drain gray objects one at a time, stopping before atomic.
        self.advance(1);
        while !self.heap.gray.is_null() {
            self.advance(1);
        }
        assert!(self.heap.phase == Phase::Mark);
        for owner in [table, data] {
            let child = self.luaH_new(0, 0).unwrap();
            assert!(self.heap.gray.is_null());
            self.set_metatable(owner, child);
            assert_eq!(Some(self.heap.gray), child.gc_object());
            // Repeated writes must not link the same gray object twice.
            self.set_metatable(owner, child);
            self.advance(1);
            assert!(self.heap.gray.is_null());
            self.set_metatable(owner, child);
            assert!(self.heap.gray.is_null());
        }
        self.advance(usize::MAX);
        for owner in [table, data] {
            self.heap.live_metadata(owner, false);
            self.heap.live_metadata(self.metatable(owner), false);
        }
    }
}

// Test-only counterparts for the two states used by the official userdata
// barrier excerpt. Propagation complete is not a distinct phase in this VM.
#[cfg(feature = "stack-probe")]
#[cfg_attr(any(feature = "c-api", not(feature = "rust-api")), unsafe(no_mangle))]
unsafe extern "C" fn rs_test_gcstate(l: *mut lua_State, enter: bool) -> bool {
    let l = crate::core::active::resolve(l);
    // SAFETY: called by the current test callback with exclusive state access.
    let s = unsafe { &mut *l };
    if s.heap.blocked || s.heap.mode != Mode::Incremental {
        return false;
    }
    if !enter || s.heap.phase == Phase::Sweep {
        if s.heap.phase != Phase::Pause {
            s.advance(usize::MAX);
        }
        if !enter {
            return s.heap.phase == Phase::Pause;
        }
    }
    if s.heap.phase == Phase::Pause {
        s.advance(1);
    }
    while !s.heap.gray.is_null() {
        s.advance(1);
    }
    s.heap.phase == Phase::Mark
}

#[cfg(feature = "stack-probe")]
#[cfg_attr(any(feature = "c-api", not(feature = "rust-api")), unsafe(no_mangle))]
unsafe extern "C" fn rs_test_black_userdata(l: *const lua_State) -> bool {
    // SAFETY: slot 1 remains rooted for the duration of this read-only probe.
    let s = unsafe { &*l };
    s.heap.phase == Phase::Mark
        && s.heap.gray.is_null()
        && s.stack_value(1)
            .is_some_and(|v| v.userdata().is_some() && s.heap.alive(v))
}

#[cfg(feature = "stack-probe")]
#[path = "lcheckmemory.rs"]
mod checkmemory;

#[cfg(feature = "stack-probe")]
#[cfg_attr(any(feature = "c-api", not(feature = "rust-api")), unsafe(no_mangle))]
unsafe extern "C" fn rs_test_gcphase(l: *mut lua_State, request: i32) -> i32 {
    let l = crate::core::active::resolve(l);
    // SAFETY: an exclusive, synchronous test callback, with no active step.
    let s = unsafe { &mut *l };
    if s.heap.blocked || s.heap.mode != Mode::Incremental || !(-1..=3).contains(&request) {
        return -1;
    }
    let phase = |h: &Heap| match h.phase {
        Phase::Pause => 0,
        Phase::Mark if !h.gray.is_null() => 1,
        Phase::Mark => 2,
        Phase::Sweep => 3,
    };
    if request < 0 {
        return phase(&s.heap);
    }
    if request < phase(&s.heap) {
        s.advance(usize::MAX);
    }
    if request > 0 && s.heap.phase == Phase::Pause {
        s.advance(1);
    }
    if request >= 2 {
        while s.heap.phase == Phase::Mark && !s.heap.gray.is_null() {
            s.advance(1);
        }
    }
    if request == 3 {
        while s.heap.phase == Phase::Mark {
            s.advance(1);
        }
    }
    phase(&s.heap)
}

#[cfg(feature = "stack-probe")]
#[cfg_attr(any(feature = "c-api", not(feature = "rust-api")), unsafe(no_mangle))]
unsafe extern "C" fn rs_test_gccolor(l: *const lua_State) -> i32 {
    // SAFETY: synchronous, read-only probe. The argument and all GC lists
    // are stable while this callback traverses the links.
    let s = unsafe { &*l };
    let Some(p) = s.stack_value(1).and_then(TValue::gc_object) else {
        return -1;
    };
    let h = &*s.heap;
    unsafe {
        if (*p).age >= OLD0 {
            return if matches!((*p).age, OLD0 | TOUCHED1) {
                1
            } else {
                2
            };
        }
        if h.phase == Phase::Pause {
            return 0;
        }
        if h.phase == Phase::Sweep {
            let mut q = h.pending;
            while !q.is_null() && q != p {
                q = (*q).next;
            }
            if q.is_null() {
                return 0;
            }
            if (*p).marked() != h.epoch {
                return 3;
            }
        } else if (*p).marked() != h.epoch {
            return 0;
        }
        for mut q in [h.gray, h.weak.cast(), h.open.cast()] {
            while !q.is_null() {
                if q == p {
                    return 1;
                }
                q = *gray_link(q);
            }
        }
    }
    2
}

#[cfg(feature = "stack-probe")]
#[cfg_attr(any(feature = "c-api", not(feature = "rust-api")), unsafe(no_mangle))]
unsafe extern "C" fn rs_test_gcage(l: *const lua_State) -> i32 {
    // SAFETY: slot 1 keeps the object live during this read-only callback.
    unsafe { &*l }
        .stack_value(1)
        .and_then(TValue::gc_object)
        .map_or(-1, |p| i32::from(unsafe { (*p).age }))
}
