use super::*;
use crate::core::{
    lapi::api_raw_put,
    ldo::native_protected,
    ltm::{luaV_get, luaV_objlen, luaV_set},
};
use std::{
    collections::HashMap,
    hash::{BuildHasher, Hash},
};

impl Context<'_> {
    pub fn globals(&mut self) -> Result<LuaTable> {
        let registry = self
            .state()
            .registry()
            .table()
            .ok_or_else(|| Error::runtime("missing Lua registry"))?;
        // SAFETY: the registry is always a root. Read without invoking user code.
        let value = unsafe { (*registry).luaH_getint(2) };
        LuaTable::from_lua(self.capture(value), self)
    }

    pub fn create_table(&mut self) -> Result<LuaTable> {
        self.create_table_with_capacity(0, 0)
    }
    pub fn create_table_with_capacity(&mut self, array: usize, records: usize) -> Result<LuaTable> {
        if array > i32::MAX as usize || records > i32::MAX as usize {
            return Err(Error::conversion("table capacity exceeds supported range"));
        }
        let raw = self
            .state_mut()
            .create_table::<true>(array, records)
            .ok_or_else(Error::memory)?;
        let table = LuaTable(self.roots().pin(raw));
        self.state_mut().luaC_checkGC();
        Ok(table)
    }

    fn descend<T>(
        &mut self,
        table: &LuaTable,
        f: impl FnOnce(&mut Context<'_>) -> Result<T>,
    ) -> Result<T> {
        let id = table.0.get(self)?.table().expect("table handle").addr();
        let mut parent = self.path;
        let mut depth = 0;
        while let Some(item) = parent {
            if id == item.id {
                return Err(Error::conversion("cycle in Lua table"));
            }
            depth += 1;
            if depth >= 64 {
                return Err(Error::conversion("table nesting limit exceeded"));
            }
            parent = item.parent;
        }
        let path = Path {
            id,
            parent: self.path,
        };
        f(&mut Context {
            ptr: self.ptr,
            path: Some(&path),
            borrow: PhantomData,
        })
    }
}

impl Lua {
    pub fn create_table_with_capacity(&mut self, array: usize, records: usize) -> Result<LuaTable> {
        self.context().create_table_with_capacity(array, records)
    }
}

impl roots::Handle {
    // Replace the temporary key with its result before any other VM
    // operation. Even an unshared function returned by __index must stay
    // rooted while user-provided argument conversion runs.
    fn push_field(&self, cx: &mut Context<'_>, key: impl IntoLua) -> Result<TValue> {
        let object = self.get(cx)?;
        cx.push(key)?;
        let slot = cx.state().top_index() - 1;
        let k = cx.state().slot(slot);
        // SAFETY: this handle pins the receiver and the stack roots the key.
        let v = unsafe { native_protected(cx.ptr.as_ptr(), |l| luaV_get(l, object, k)) }
            .map_err(|rc| cx.failure(rc, cx.state().slot(cx.state().top_index() - 1)))?;
        cx.state_mut().put(slot, v);
        Ok(object)
    }

    fn call_field<R: FromLuaMulti>(
        &self,
        vm: &mut impl AsContext,
        key: impl IntoLua,
        args: impl IntoLuaMulti,
        method: bool,
    ) -> Result<R> {
        let mut cx = vm.context();
        let stack = cx.frame();
        let receiver = self.push_field(&mut cx, key)?;
        cx.reserve(LUA_MINSTACK)?;
        if method {
            cx.state_mut().push(receiver);
        }
        cx.call_frame(&stack, |out| args.write(out), R::read)
    }

    fn length<R: FromLua>(&self, vm: &mut impl AsContext) -> Result<R> {
        let mut cx = vm.context();
        let _stack = cx.frame();
        let object = self.get(&cx)?;
        // SAFETY: the receiver remains pinned while __len runs. Capture
        // the result before allowing conversion to re-enter Lua.
        let value = unsafe { native_protected(cx.ptr.as_ptr(), |l| luaV_objlen(l, object)) }
            .map_err(|rc| cx.failure(rc, cx.state().slot(cx.state().top_index() - 1)))?;
        R::from_lua(cx.capture(value), &mut cx.context())
    }
}

impl LuaUserData {
    /// Invoke a method with the userdata as the first argument, as in `u:key(...)`.
    pub fn call_method<R: FromLuaMulti>(
        &self,
        vm: &mut impl AsContext,
        key: impl IntoLua,
        args: impl IntoLuaMulti,
    ) -> Result<R> {
        self.0.call_field(vm, key, args, true)
    }

    /// Evaluate `#u`, preserving any result or error from `__len`.
    pub fn length<R: FromLua>(&self, vm: &mut impl AsContext) -> Result<R> {
        self.0.length(vm)
    }
}

impl LuaTable {
    /// Lookup using ordinary Lua semantics, including __index.
    pub fn get<R: FromLua>(&self, vm: &mut impl AsContext, key: impl IntoLua) -> Result<R> {
        let mut cx = vm.context();
        let stack = cx.frame();
        self.0.push_field(&mut cx, key)?;
        let v = cx.state().slot(stack.top);
        R::from_lua(cx.capture(v), &mut cx.context())
    }

    /// Look up a raw entry without invoking __index.
    pub fn raw_get<R: FromLua>(&self, vm: &mut impl AsContext, key: impl IntoLua) -> Result<R> {
        let mut cx = vm.context();
        let _stack = cx.frame();
        let object = self.0.get(&cx)?;
        cx.push(key)?;
        let k = cx.state().slot(cx.state().top_index() - 1);
        // SAFETY: the handle pins the live table on this VM.
        let v = unsafe { (*object.table().unwrap()).luaH_get(k) };
        R::from_lua(cx.capture(v), &mut cx.context())
    }

    /// Evaluate `t[key](...)`, honoring both `__index` and `__call`.
    pub fn call_function<R: FromLuaMulti>(
        &self,
        vm: &mut impl AsContext,
        key: impl IntoLua,
        args: impl IntoLuaMulti,
    ) -> Result<R> {
        self.0.call_field(vm, key, args, false)
    }

    /// Evaluate a colon call. Look up the member once and pass this
    /// table as the first argument, followed by the supplied arguments.
    pub fn call_method<R: FromLuaMulti>(
        &self,
        vm: &mut impl AsContext,
        key: impl IntoLua,
        args: impl IntoLuaMulti,
    ) -> Result<R> {
        self.0.call_field(vm, key, args, true)
    }

    /// Evaluate `#t`. A `__len` metamethod may return a non-integer.
    /// Use `raw_len` for an array border without invoking Lua.
    pub fn length<R: FromLua>(&self, vm: &mut impl AsContext) -> Result<R> {
        self.0.length(vm)
    }

    /// Assignment using ordinary Lua semantics, including __newindex.
    pub fn set(
        &self,
        vm: &mut impl AsContext,
        key: impl IntoLua,
        value: impl IntoLua,
    ) -> Result<()> {
        self.store(&mut vm.context(), key, value, false)
    }
    /// Assignment without invoking __newindex. Nil deletes the key.
    pub fn raw_set(
        &self,
        vm: &mut impl AsContext,
        key: impl IntoLua,
        value: impl IntoLua,
    ) -> Result<()> {
        self.store(&mut vm.context(), key, value, true)
    }
    fn store(
        &self,
        cx: &mut Context<'_>,
        key: impl IntoLua,
        value: impl IntoLua,
        raw: bool,
    ) -> Result<()> {
        let stack = cx.frame();
        let object = self.0.get(cx)?;
        cx.push(key)?;
        cx.push(value)?;
        cx.reserve(4)?;
        let k = cx.state().slot(stack.top);
        let v = cx.state().slot(stack.top + 1);
        let result = if raw {
            api_raw_put(cx.state_mut(), object.table().unwrap(), k, v)
        } else {
            // SAFETY: both operands occupy live stack slots and the table
            // is pinned by this handle, including across metamethod calls.
            unsafe { native_protected(cx.ptr.as_ptr(), |l| luaV_set(l, object, k, v)) }
        };
        result.map_err(|rc| cx.failure(rc, cx.state().slot(cx.state().top_index() - 1)))
    }

    /// Lua raw length (an array border), not the number of map entries.
    pub fn raw_len(&self, vm: &mut impl AsContext) -> Result<usize> {
        let cx = vm.context();
        let raw = self.0.get(&cx)?.table().unwrap();
        // SAFETY: this handle pins the checked table, no call intervenes.
        Ok(unsafe { (*raw).luaH_getn(cx.state().seed()) })
    }

    pub fn is_empty(&self, vm: &mut impl AsContext) -> Result<bool> {
        let raw = self.0.get(&vm.context())?.table().unwrap();
        // SAFETY: nil starts iteration, without invoking __pairs.
        Ok(unsafe { (*raw).luaH_next(TValue::NIL) }
            .expect("nil starts iteration")
            .is_none())
    }

    /// Copy all live raw entries in next order. The snapshot remains valid
    /// across later mutation, callback reentry and weak-table collection.
    pub fn pairs(&self, vm: &mut impl AsContext) -> Result<Vec<(Value, Value)>> {
        let cx = vm.context();
        let raw = self.0.get(&cx)?.table().unwrap();
        let mut out = Vec::new();
        let mut key = TValue::NIL;
        // SAFETY: capture copies bytes or creates a Rust root. Neither
        // operation invokes Lua or advances its collector.
        while let Some((k, v)) =
            unsafe { (*raw).luaH_next(key) }.map_err(|_| Error::runtime("invalid table cursor"))?
        {
            out.push((cx.capture(k), cx.capture(v)));
            key = k;
        }
        Ok(out)
    }
}

fn non_nil(v: Value) -> Result<Value> {
    if matches!(v, Value::Nil) {
        Err(Error::conversion("nil would delete a collection entry"))
    } else {
        Ok(v)
    }
}
impl<T: IntoLua> IntoLua for Vec<T> {
    fn into_lua(self, cx: &mut Context<'_>) -> Result<Value> {
        let table = cx.create_table_with_capacity(self.len(), 0)?;
        cx.descend(&table, |cx| {
            for (i, v) in self.into_iter().enumerate() {
                let item = v
                    .into_lua(&mut cx.context())
                    .and_then(non_nil)
                    .map_err(|e| e.context(format_args!("entry {}", i + 1)))?;
                table.raw_set(cx, i + 1, item)?;
            }
            Ok(())
        })?;
        Ok(Value::Table(table))
    }
}
impl<T: FromLua> FromLua for Vec<T> {
    fn from_lua(value: Value, cx: &mut Context<'_>) -> Result<Self> {
        let table = LuaTable::from_lua(value, cx)?;
        cx.descend(&table, |cx| {
            // Count actual entries first. A single enormous sparse index
            // must not determine the size of the Rust allocation.
            let entries = table.pairs(cx)?;
            let mut array: Vec<Option<Value>> = (0..entries.len()).map(|_| None).collect();
            for (key, v) in entries {
                let i = usize::from_lua(key, cx)?
                    .checked_sub(1)
                    .and_then(|i| array.get_mut(i))
                    .ok_or_else(|| Error::conversion("expected a dense one-based array"))?;
                *i = Some(v);
            }
            array
                .into_iter()
                .enumerate()
                .map(|(i, v)| {
                    T::from_lua(
                        v.ok_or_else(|| Error::conversion("array contains a hole"))?,
                        &mut cx.context(),
                    )
                    .map_err(|e| e.context(format_args!("entry {}", i + 1)))
                })
                .collect()
        })
    }
}
impl<K: IntoLua, V: IntoLua, S: BuildHasher> IntoLua for HashMap<K, V, S> {
    fn into_lua(self, cx: &mut Context<'_>) -> Result<Value> {
        let table = cx.create_table_with_capacity(0, self.len())?;
        cx.descend(&table, |cx| {
            for (key, v) in self {
                let k = non_nil(key.into_lua(&mut cx.context())?)?;
                let v = non_nil(v.into_lua(&mut cx.context())?)?;
                if !matches!(table.raw_get::<Value>(cx, &k)?, Value::Nil) {
                    return Err(Error::new(
                        ErrorKind::Duplicate,
                        "duplicate key after conversion to Lua",
                    ));
                }
                table.raw_set(cx, k, v)?;
            }
            Ok(())
        })?;
        Ok(Value::Table(table))
    }
}
impl<K: FromLua + Eq + Hash, V: FromLua, S: BuildHasher + Default> FromLua for HashMap<K, V, S> {
    fn from_lua(value: Value, cx: &mut Context<'_>) -> Result<Self> {
        let table = LuaTable::from_lua(value, cx)?;
        cx.descend(&table, |cx| {
            let pairs = table.pairs(cx)?;
            let mut result = Self::with_capacity_and_hasher(pairs.len(), S::default());
            for (k, v) in pairs {
                let key = K::from_lua(k, &mut cx.context())?;
                let val = V::from_lua(v, &mut cx.context())?;
                if result.insert(key, val).is_some() {
                    return Err(Error::new(
                        ErrorKind::Duplicate,
                        "duplicate key after conversion from Lua",
                    ));
                }
            }
            Ok(result)
        })
    }
}
