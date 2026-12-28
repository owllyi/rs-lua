// Lua 5.5.1 lgc.c incremental scheduling and lapi.c lua_gc.
// gc_threshold = live bytes + remaining debt. The allocator maintains
// live bytes directly, including reallocations done outside the VM.
use super::*;
use crate::core::lgcparams::{PAUSE, STEPMUL, STEPSIZE};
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
pub(super) unsafe fn debt(l: *mut lua_State, bytes: usize) {
    unsafe {
        let g = (*l).global;
        (*g).gc_threshold = (*g)
            .alloc
            .bytes()
            .saturating_add(bytes)
            .min(isize::MAX as usize);
    }
}
unsafe fn pause(l: *mut lua_State) {
    unsafe {
        let g = (*l).global;
        let threshold = (*g).gcparams.apply(PAUSE, (*g).gcmarked);
        debt(l, threshold.saturating_sub((*g).alloc.bytes()));
    }
}
enum StepResult {
    Work(usize),
    Paused,
    Atomic,
    Minor,
}

unsafe fn single(l: *mut lua_State, fast: bool) -> StepResult {
    unsafe {
        let g = (*l).global;
        (*g).gcstopem.set(1);
        let result = match (*g).gcstate {
            8 => {
                atomic::restart(l);
                (*g).gcstate = 0;
                StepResult::Work(1)
            }
            0 if fast || (*g).gray.is_null() => {
                (*g).gcstate = 1;
                StepResult::Work(1)
            }
            0 => StepResult::Work(propagate(l)),
            1 => {
                atomic::run(l);
                if generation::return_to_minor(l) {
                    StepResult::Minor
                } else {
                    sweep::enter(l);
                    StepResult::Atomic
                }
            }
            3..=6 => {
                sweep::step(l, fast);
                StepResult::Work(sweep::BATCH)
            }
            7 if !(*g).gcemergency && !(*g).tobefnz.is_null() && finalizer::ready(l) => {
                (*g).gcstopem.set(0);
                finalizer::call(l);
                StepResult::Work(10)
            }
            7 => {
                (*g).gcstate = 8;
                StepResult::Paused
            }
            _ => unreachable!("atomic phase cannot be reentered"),
        };
        (*g).gcstopem.set(0);
        result
    }
}

unsafe fn until(l: *mut lua_State, state: u8) {
    unsafe {
        while (*(*l).global).gcstate != state {
            single(l, true);
        }
    }
}

unsafe fn enter_gen(l: *mut lua_State) {
    unsafe {
        until(l, 8);
        until(l, 0);
        atomic::run(l);
        generation::after_atomic(l);
    }
}

unsafe fn full(l: *mut lua_State, emergency: bool) {
    unsafe {
        let g = (*l).global;
        (*g).gcemergency = emergency;
        let kind = (*g).gckind;
        if kind == GEN_MINOR {
            generation::incremental(l, 0);
            enter_gen(l);
        } else {
            (*g).gckind = 0;
            if (*g).gcstate <= ATOMIC {
                sweep::enter(l)
            }
            until(l, 8);
            until(l, 7);
            until(l, 8);
            pause(l);
            (*g).gckind = kind;
        }
        (*g).gcemergency = false;
    }
}

pub(super) unsafe fn emergency_impl(l: *mut lua_State) {
    unsafe {
        let g = (*l).global;
        if (*g).gcstopem.get() == 0 && !(*g).gcemergency && (*g).complete {
            full(l, true)
        }
    }
}

unsafe fn step(l: *mut lua_State) {
    unsafe {
        let g = (*l).global;
        if (*g).gcstp != 0 {
            if (*g).gcstp & 1 != 0 {
                debt(l, 20000)
            }
            return;
        }
        count_vm!(GcStep);
        if (*g).gckind == GEN_MINOR {
            generation::young(l);
            return;
        }
        let size = (*g).gcparams.apply(STEPSIZE, 100);
        let mut work = (*g).gcparams.apply(STEPMUL, size / size_of::<usize>());
        let fast = work == 0;
        loop {
            match single(l, fast) {
                StepResult::Minor => return,
                StepResult::Paused => break,
                StepResult::Atomic if !fast => break,
                StepResult::Atomic => {}
                StepResult::Work(n) => work = work.saturating_sub(n),
            }
            if !fast && work == 0 {
                break;
            }
        }
        if (*g).gcstate == 8 {
            pause(l)
        } else {
            debt(l, size)
        }
    }
}

impl lua_State {
    pub(crate) unsafe fn gc_blocked(l: *mut Self) -> bool {
        unsafe { (*(*l).global).gcstp & 6 != 0 }
    }
    pub(crate) unsafe fn check_gc(l: *mut Self) -> bool {
        unsafe {
            let g = (*l).global;
            if (*g).alloc.bytes() < (*g).gc_threshold {
                return false;
            }
            step(l);
            true
        }
    }
    pub(crate) unsafe fn gc_control(l: *mut Self, request: GcRequest) -> i32 {
        use GcRequest::*;
        unsafe {
            if Self::gc_blocked(l) {
                return -1;
            }
            let g = (*l).global;
            match request {
                Stop => (*g).gcstp = 1,
                Restart => {
                    debt(l, 0);
                    (*g).gcstp = 0
                }
                Collect => full(l, false),
                Kilobytes => return ((*g).alloc.bytes() >> 10) as i32,
                Remainder => return ((*g).alloc.bytes() & 1023) as i32,
                IsRunning => return i32::from((*g).gcstp == 0),
                Step(n) => {
                    let prior = (*g).gcstp;
                    (*g).gcstp = 0;
                    if n as isize <= 0 {
                        debt(l, 0)
                    } else {
                        (*g).gc_threshold = (*g).gc_threshold.saturating_sub(n)
                    }
                    let done = Self::check_gc(l) && (*g).gcstate == 8;
                    (*g).gcstp = prior;
                    return i32::from(done);
                }
                Generational | Incremental => {
                    let prior = if (*g).gckind == 0 { 8 } else { 7 };
                    if (*g).gckind == 2 {
                        (*g).gckind = 0
                    }
                    if matches!(request, Generational) {
                        if (*g).gckind == 0 {
                            enter_gen(l)
                        }
                    } else if (*g).gckind != 0 {
                        generation::incremental(l, 0)
                    }
                    return prior;
                }
                Param(index, value) => return (*g).gcparams.param(index, value),
            }
            0
        }
    }
}

impl lua_State {
    pub(crate) fn gc_due(&self) -> bool {
        unsafe { (*self.global).alloc.bytes() >= (*self.global).gc_threshold }
    }
    pub(crate) fn luaC_checkGC(&mut self) {
        unsafe {
            Self::check_gc(self);
        }
    }
}

#[cfg(feature = "stack-probe")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_test_gcphase(l: *mut lua_State, request: i32) -> i32 {
    let phases = [8, 0, 1, 3];
    unsafe {
        let g = (*l).global;
        if request >= 0 {
            let Some(&target) = phases.get(request as usize) else {
                return -1;
            };
            if (*g).gckind != 0 || (*g).gcstopem.get() != 0 {
                return -1;
            }
            if target < (*g).gcstate {
                until(l, 8);
            }
            while (*g).gcstate != target {
                single(l, false);
                if (*g).gckind != 0 {
                    return -1;
                }
            }
        }
        phases
            .iter()
            .position(|&st| st == (*g).gcstate)
            .map_or(-1, |i| i as i32)
    }
}
#[cfg(feature = "stack-probe")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_test_gcstate(l: *mut lua_State, enter: bool) -> bool {
    let phase = if enter { 2 } else { 0 };
    unsafe { rs_test_gcphase(l, phase) == phase }
}
#[cfg(feature = "stack-probe")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_test_gccolor(l: *const lua_State) -> i32 {
    unsafe {
        let Some(p) = (*l).stack_value(-1).and_then(TValue::gc_object) else {
            return -1;
        };
        let bits = (*p).marked;
        if bits & ((*(*l).global).currentwhite ^ WHITE) != 0 {
            3
        } else if bits & WHITE != 0 {
            0
        } else if bits & BLACK != 0 {
            2
        } else {
            1
        }
    }
}
#[cfg(feature = "stack-probe")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_test_black_userdata(l: *const lua_State) -> bool {
    unsafe { (*l).stack_value(-1).and_then(TValue::userdata).is_some() && rs_test_gccolor(l) == 2 }
}
#[cfg(any(feature = "stack-probe", feature = "gc-param-probe"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_test_gcage(l: *const lua_State) -> i32 {
    unsafe {
        (*l).stack_value(1)
            .and_then(TValue::gc_object)
            .map_or(-1, |p| i32::from((*p).marked & AGE))
    }
}

#[cfg(test)]
mod regressions {
    use super::*;
    use crate::core::{ltm, luserdata::set_user_value};
    use std::ptr::null_mut;

    fn phase(s: &mut lua_State, target: u8) {
        for _ in 0..10000 {
            unsafe {
                if (*s.global).gcstate == target {
                    return;
                }
                single(s, false);
            }
        }
        panic!("collector did not reach phase {target}");
    }
    fn table(s: &mut lua_State) -> TValue {
        let t = s.luaH_new(0, 1).unwrap();
        s.push(t);
        t
    }
    fn finalizer(s: &mut lua_State) -> TValue {
        unsafe extern "C" fn done(_: *mut lua_State) -> i32 {
            0
        }
        let mt = table(s);
        let gc = s.luaF_newCclosure(done, 0).unwrap();
        unsafe {
            s.api_set(mt.table().unwrap(), (*s.global).tm_names[ltm::TM_GC], gc)
                .unwrap();
        }
        mt
    }
    fn chain(mut p: *mut GCObject) -> Vec<*mut GCObject> {
        let mut seen = Vec::new();
        unsafe {
            while !p.is_null() {
                assert!(!seen.contains(&p));
                seen.push(p);
                p = (*p).next;
            }
        }
        seen
    }
    impl lua_State {
        pub(in crate::core) fn check_sweep_weak_values(&mut self) {
            let weak = table(self);
            let mt = table(self);
            let mode = self.luaS_newlstr(b"v").unwrap();
            unsafe {
                self.api_set(
                    mt.table().unwrap(),
                    (*self.global).tm_names[ltm::TM_MODE],
                    mode,
                )
                .unwrap();
                self.set_metatable(weak, mt);
                let t = weak.table().unwrap();
                for stage in [8, 0, 1, 3] {
                    phase(self, stage);
                    let child = table(self);
                    self.api_set(t, TValue::integer(1), child).unwrap();
                    self.pop_slots(1);
                    Self::gc_control(self, GcRequest::Collect);
                    assert_eq!((*t).luaH_getint(1).tt, LUA_TNIL);
                }
            }
        }
        pub(in crate::core) fn check_userdata_phases(&mut self) {
            let value = self.luaS_newudata(0, 1).unwrap();
            self.push(value);
            for stage in [8, 0, 1, 3, 4, 5, 6, 7] {
                phase(self, stage);
                let child = table(self);
                assert_eq!(set_user_value(self, 1, 1), 1);
                unsafe {
                    Self::gc_control(self, GcRequest::Collect);
                    let slot = Udata::slot(value.userdata().unwrap(), 0);
                    assert_eq!((*slot).table(), child.table());
                    assert!(chain((*self.global).allgc).contains(&child.gc_object().unwrap()));
                }
            }
        }
        pub(in crate::core) fn check_sweep_order(&mut self) {
            let mt = finalizer(self);
            for _ in 0..4 {
                table(self);
            }
            phase(self, 3);
            unsafe {
                let g = self.global;
                let before = chain((*g).allgc);
                let target = before
                    .iter()
                    .copied()
                    .find(|&o| (&raw mut (*o).next) == (*g).sweepgc)
                    .unwrap();
                assert_eq!((*target).tt, LUA_TTABLE);
                self.set_metatable(TValue::object(target), mt);
                let mut expected = before;
                expected.retain(|&o| o != target);
                assert_eq!(chain((*g).allgc), expected);
                assert_eq!((*g).finobj, target);
                phase(self, 8);
            }
        }
        pub(in crate::core) fn check_finalizer_ownership(&mut self) {
            let mt = finalizer(self);
            for stage in [8, 0, 1, 3, 4, 5, 6, 7] {
                phase(self, stage);
                let obj = table(self);
                let p = obj.gc_object().unwrap();
                self.set_metatable(obj, mt);
                self.set_metatable(obj, mt);
                unsafe {
                    let g = self.global;
                    assert!(chain((*g).finobj).contains(&p));
                    assert!(!chain((*g).allgc).contains(&p));
                    self.pop_slots(1);
                    Self::gc_control(self, GcRequest::Collect);
                    assert!(!chain((*g).finobj).contains(&p));
                    assert_eq!((*g).tobefnz, null_mut());
                    assert!(chain((*g).allgc).contains(&p));
                }
            }
        }
        pub(in crate::core) fn check_incremental_edges(&mut self) {
            let parent = table(self);
            let t = parent.table().unwrap();
            for stage in [0, 1, 3, 4, 5, 6, 7, 8] {
                phase(self, stage);
                let child = table(self);
                unsafe {
                    self.api_set(t, TValue::integer(1), child).unwrap();
                    self.pop_slots(1);
                    phase(self, 8);
                    Self::gc_control(self, GcRequest::Collect);
                    assert_eq!((*t).luaH_getint(1).table(), child.table());
                    assert!(chain((*self.global).allgc).contains(&child.gc_object().unwrap()));
                }
            }
        }
    }
}
