// Lua 5.5.1 lapi.c. Indices are transient API offsets. Only the stack
// and active CallInfo pointers own the position of top and function.
use super::*;
use crate::ffi::lua::LUA_REGISTRYINDEX;

impl lua_State {
    #[inline]
    pub(crate) fn top_index(&self) -> usize {
        unsafe { self.top.ptr.offset_from_unsigned(self.stack.ptr) }
    }
    #[inline]
    pub(crate) fn base_index(&self) -> usize {
        unsafe { (*self.ci).func.ptr.offset_from_unsigned(self.stack.ptr) + 1 }
    }
    pub(crate) fn index(&self, idx: i32) -> Option<usize> {
        if idx == 0 || idx <= LUA_REGISTRYINDEX {
            return None;
        }
        let base = self.base_index();
        let top = self.top_index();
        let i = if idx > 0 {
            base.checked_add(idx as usize - 1)?
        } else {
            top.checked_sub(idx.unsigned_abs() as usize)?
        };
        (base <= i && i < top).then_some(i)
    }
    pub(crate) fn stack_value(&self, idx: i32) -> Option<TValue> {
        Some(self.slot(self.index(idx)?))
    }
    pub(crate) fn slot(&self, i: usize) -> TValue {
        assert!(i < self.top_index());
        unsafe { (*self.stack.ptr.add(i)).get() }
    }
    pub(crate) fn live_slots(&self, start: usize, end: usize) -> &[StackValue] {
        assert!(start <= end && end <= self.top_index());
        unsafe { std::slice::from_raw_parts(self.stack.ptr.add(start), end - start) }
    }
    pub(crate) fn put(&mut self, i: usize, v: TValue) {
        assert!(i < self.top_index());
        unsafe { (*self.stack.ptr.add(i)).set(v) }
    }
    pub(crate) fn push(&mut self, v: TValue) {
        unsafe {
            let p = self.top.ptr;
            assert!(p < self.stack_last.ptr.add(EXTRA_STACK));
            (*p).set(v);
            self.top.ptr = p.add(1);
        }
    }
    /// Internal stack adjustment only. API operations crossing a close
    /// slot must run luaF_close first, while the values are still live.
    pub(crate) fn set_top(&mut self, end: usize) {
        unsafe {
            let base = self.stack.ptr;
            assert!(end <= self.stack_last.ptr.offset_from_unsigned(base));
            let target = base.add(end);
            assert!(target > self.tbclist.ptr && UpVal::fits(self.openupval, target));
            let mut p = self.top.ptr;
            while p < target {
                (*p).set_nil();
                p = p.add(1)
            }
            self.top.ptr = target;
        }
    }
    pub(crate) fn pop_slots(&mut self, n: usize) {
        let target = self.top_index().checked_sub(n).expect("stack underflow");
        assert!(target >= self.base_index());
        self.set_top(target);
    }
    pub(crate) fn reserve_call(&mut self) -> Option<()> {
        unsafe { crate::core::ldo::successor(self).ok().map(|_| ()) }
    }
    pub(crate) fn api_reserve(&mut self, n: usize) -> bool {
        unsafe {
            let used = self.top_index();
            let Some(need) = used.checked_add(n) else {
                return false;
            };
            let cap = self.stack_last.ptr.offset_from_unsigned(self.stack.ptr);
            if cap <= need {
                // luaD_growstack with raiseerror == 0 still attempts to
                // allocate emergency space on the first overflow. Reject
                // the request without extending the caller's frame grant.
                if cap > LUAI_MAXSTACK {
                    return false;
                }
                let g = self.global;
                let overflow = need > LUAI_MAXSTACK;
                let size = if overflow {
                    ERRORSTACKSIZE
                } else {
                    crate::core::ldo::stack_growth(cap, need)
                };
                if !crate::core::ldo::luaD_reallocstack(self, (*g).alloc, &(*g).gcstopem, size)
                    || overflow
                {
                    return false;
                }
            }
            let end = self.stack.ptr.add(need);
            if (*self.ci).top.ptr < end {
                (*self.ci).top.ptr = end
            }
            true
        }
    }
}

pub(crate) unsafe fn move_values(from: *mut lua_State, to: *mut lua_State, n: i32) {
    if from == to || n <= 0 {
        return;
    }
    unsafe {
        let n = n as usize;
        if (*from).global != (*to).global || n > (*from).top_index() - (*from).base_index() {
            return;
        }
        let src = (*from).top.ptr.sub(n);
        let dst = (*to).top.ptr;
        let limit = (*(*to).ci).top.ptr;
        if dst > limit
            || n > limit.offset_from_unsigned(dst)
            || src <= (*from).tbclist.ptr
            || !UpVal::fits((*from).openupval, src)
        {
            return;
        }
        for i in 0..n {
            StackValue::move_value(dst.add(i), src.add(i))
        }
        (*from).top.ptr = src;
        (*to).top.ptr = dst.add(n);
    }
}

#[cfg(feature = "stack-probe")]
mod probe {
    use super::*;
    #[unsafe(no_mangle)]
    unsafe extern "C" fn rs_test_stacklevel(l: *const lua_State, capacity: bool) -> usize {
        unsafe {
            if capacity {
                (*l).stack_last.ptr.offset_from_unsigned((*l).stack.ptr)
            } else {
                (*l).top_index()
            }
        }
    }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn rs_test_ncalls(l: *const lua_State) -> i32 {
        unsafe { (*l).ncalls as i32 }
    }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn rs_test_resetci(l: *mut lua_State) -> bool {
        unsafe {
            let n = CallInfo::release_spares((*l).ci, (*l).allocator(), false);
            (*l).nci -= n as i32;
            true
        }
    }
    #[unsafe(no_mangle)]
    unsafe extern "C" fn rs_test_reallocstack(l: *mut lua_State, n: usize) -> bool {
        unsafe {
            let g = (*l).global;
            let Some(mut size) = (*l).top_index().checked_add(n) else {
                return false;
            };
            // V5 keeps every live frame limit inside the allocation. The
            // private probe may discard spare capacity but not these slots.
            let mut ci = (*l).ci;
            while !ci.is_null() {
                // reserve requires strictly more than the requested span.
                let limit = (*ci).top.ptr.offset_from_unsigned((*l).stack.ptr);
                size = size.max(limit + 1);
                ci = (*ci).previous;
            }
            crate::core::ldo::luaD_reallocstack(l, (*g).alloc, &(*g).gcstopem, size)
        }
    }
}
