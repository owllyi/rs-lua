// ltable.c and lvm.c. Do not retain a table borrow or stack pointer
// across allocation retries. An emergency cycle can remove weak entries.
use super::*;
use crate::core::{active, ldo::VmResult, lgc};
unsafe fn resize(l: *mut lua_State, t: *mut Table, plan: Growth) -> Option<()> {
    unsafe {
        let alloc = (*(*l).global).alloc;
        let mut staged = Table::empty();
        if (*t).grow(alloc, plan, &mut staged).is_none() {
            lgc::emergency(l);
            if (*t).grow(alloc, plan, &mut staged).is_none() {
                staged.release_hash(alloc);
                return None;
            }
        }
        Some(())
    }
}

impl lua_State {
    pub(in crate::core) unsafe fn api_set(
        &mut self,
        t: *mut Table,
        key: TValue,
        value: TValue,
    ) -> Option<()> {
        unsafe { assign(self, t, key, value) }
    }

    pub fn metatable(&self, v: TValue) -> TValue {
        unsafe {
            if let Some(t) = v.table() {
                return (*t).metatable();
            }
            if let Some(u) = v.userdata() {
                return (*u).metatable();
            }
            TValue::table_or_nil((*self.global).mt[(v.tt & 15) as usize])
        }
    }
    pub fn set_metatable(&mut self, v: TValue, mt: TValue) {
        unsafe {
            let p = mt.table().unwrap_or(null_mut());
            let owner = if let Some(t) = v.table() {
                (*t).metatable = p;
                t.cast::<GCObject>()
            } else if let Some(u) = v.userdata() {
                (*u).metatable = p;
                u.cast::<GCObject>()
            } else {
                (*self.global).mt[(v.tt & 15) as usize] = p;
                return;
            };
            if !p.is_null() {
                lgc::object_barrier(self, owner, p.cast());
                lgc::check_finalizer(self, owner, p);
            }
        }
    }
    pub fn luaH_new(&mut self, array: usize, records: usize) -> Option<TValue> {
        self.create_table::<false>(array, records)
    }
    pub(crate) fn create_table<const RECOVER: bool>(
        &mut self,
        array: usize,
        records: usize,
    ) -> Option<TValue> {
        unsafe {
            let hash = if records == 0 {
                0
            } else {
                records.checked_next_power_of_two()?
            };
            let g = self.global;
            let alloc = (*g).alloc;
            let mut p = alloc.new_block::<Table>(LUA_TTABLE);
            if p.is_null() && RECOVER {
                lgc::emergency(self);
                p = alloc.new_block::<Table>(LUA_TTABLE);
            }
            if p.is_null() {
                return None;
            }
            p.write(Table::empty());
            (*p).marked = (*g).currentwhite;
            (*p).next = (*g).allgc;
            (*g).allgc = p.cast();
            let value = TValue::table_or_nil(p);
            if array != 0 || hash != 0 {
                if RECOVER {
                    let l = self as *mut Self;
                    active::scope(l, &[value], || resize(l, p, Growth { array, hash }))?;
                } else {
                    (*p).allocate_hash(alloc, hash)?;
                    (*p).resize_array(alloc, array)?;
                }
            }
            count_vm!(TableCreate);
            Some(value)
        }
    }
    pub(crate) fn push_table(&mut self, array: usize, records: usize) -> Option<()> {
        let value = self.create_table::<true>(array, records)?;
        self.push(value);
        Some(())
    }
    pub(in crate::core) fn init_registry(&mut self, main: *mut Self) -> Option<()> {
        unsafe {
            let registry = self.luaH_new(3, 0)?;
            (*self.global).registry = registry;
            let t = registry.table()?;
            (*t).array_put(0, TValue::boolean(false));
            (*t).array_put(2, TValue::object(main.cast()));
            let globals = self.luaH_new(0, 0)?;
            (*t).array_put(1, globals);
            Some(())
        }
    }
}

pub(in crate::core) unsafe fn assign(
    l: *mut lua_State,
    t: *mut Table,
    k: TValue,
    v: TValue,
) -> Option<()> {
    unsafe {
        let k = k.normalize_key();
        let alloc = (*(*l).global).alloc;
        if let Some(plan) = (*t).assign(alloc, k, v) {
            active::scope(l, &[TValue::table_or_nil(t), k, v], || resize(l, t, plan))?;
            (*t).commit_new(alloc, k, v);
        }
        Some(())
    }
}

pub(in crate::core) unsafe fn new_table(
    l: *mut lua_State,
    a: usize,
    array: usize,
    records: usize,
) -> VmResult<()> {
    unsafe {
        let v = (*l)
            .create_table::<true>(array, records)
            .ok_or(LUA_ERRMEM)?;
        (*(*(*l).ci).func.ptr.add(a + 1)).set(v);
        lua_State::check_gc(l);
        Ok(())
    }
}

pub(in crate::core) unsafe fn set_list(
    l: *mut lua_State,
    t: *mut Table,
    a: usize,
    offset: usize,
    count: usize,
) -> VmResult<()> {
    unsafe {
        let last = offset
            .checked_add(count)
            .filter(|&n| n <= u32::MAX as usize)
            .ok_or(LUA_ERRRUN)?;
        if last > (*t).asize() {
            let hash = (*t).capacity();
            resize(l, t, Growth { array: last, hash }).ok_or(LUA_ERRMEM)?;
        }
        let ra = (*(*l).ci).func.ptr.add(a + 1);
        for i in (1..=count).rev() {
            let v = (*ra.add(i)).get();
            (*t).array_put(offset + i - 1, v);
            lgc::barrier_back(l, t.cast(), v);
        }
        Ok(())
    }
}
