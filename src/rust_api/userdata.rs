//! Checked Rust payloads behind Lua full userdata. The Rust allocation lives
//! outside bytes writable by C. A metatable alone never authenticates a value.
use super::module::{duplicate, validate_name};
use super::*;
use std::{any::Any, cell::RefCell, collections::HashMap};

type Brand = Rc<()>;
pub(crate) struct Object {
    brand: Brand,
    data: RefCell<Option<Box<dyn Any>>>,
}

fn closed() -> Error {
    Error::new(ErrorKind::Closed, "Rust object is closed")
}
fn busy() -> Error {
    Error::new(ErrorKind::Busy, "conflicting Rust object borrow")
}
fn wrong_type() -> Error {
    Error::conversion("wrong Rust object type")
}

impl Object {
    fn check(&self, brand: &Brand) -> Result<()> {
        if Rc::ptr_eq(brand, &self.brand) {
            Ok(())
        } else {
            Err(wrong_type())
        }
    }
    fn with<T: 'static, R>(&self, f: impl FnOnce(&T) -> R) -> Result<R> {
        let data = self.data.try_borrow().map_err(|_| busy())?;
        let value = data
            .as_deref()
            .ok_or_else(closed)?
            .downcast_ref()
            .ok_or_else(wrong_type)?;
        Ok(f(value))
    }
    fn with_mut<T: 'static, R>(&self, f: impl FnOnce(&mut T) -> R) -> Result<R> {
        let mut data = self.data.try_borrow_mut().map_err(|_| busy())?;
        let value = data
            .as_deref_mut()
            .ok_or_else(closed)?
            .downcast_mut()
            .ok_or_else(wrong_type)?;
        Ok(f(value))
    }
    fn close(&self) -> Result<bool> {
        let value = self.data.try_borrow_mut().map_err(|_| busy())?.take();
        let was_open = value.is_some();
        // The empty state must be visible even when a destructor panics.
        drop(value);
        Ok(was_open)
    }
}

impl LuaUserData {
    fn payload(&self, cx: &Context<'_>) -> Result<Option<Rc<Object>>> {
        let ptr = self.0.get(cx)?.userdata().ok_or_else(wrong_type)?;
        // SAFETY: the private handle pins the checked userdata. No payload
        // borrow or reference into the Lua heap survives this clone.
        Ok(unsafe { crate::core::luserdata::Udata::native(ptr) })
    }
    fn object(&self, cx: &Context<'_>) -> Result<Rc<Object>> {
        self.payload(cx)?.ok_or_else(wrong_type)
    }

    /// True only for a live Rust payload of this exact type.
    pub fn is<T: 'static>(&self, vm: &mut impl AsContext) -> Result<bool> {
        let Some(object) = self.payload(&vm.context())? else {
            return Ok(false);
        };
        let data = object.data.try_borrow().map_err(|_| busy())?;
        Ok(data.as_deref().is_some_and(|v| v.is::<T>()))
    }
    /// Access the Rust value for the duration of the closure.
    ///
    /// ```compile_fail
    /// let mut lua = rs_lua::Lua::new().unwrap();
    /// let value = lua.create_userdata(String::from("hello")).unwrap();
    /// let escaped = value.with::<String, _>(&mut lua, |s| s.as_str()).unwrap();
    /// ```
    pub fn with<T: 'static, R>(
        &self,
        vm: &mut impl AsContext,
        f: impl FnOnce(&T) -> R,
    ) -> Result<R> {
        self.object(&vm.context())?.with(f)
    }
    /// Exclusive access. Reentrant access to the same payload fails cleanly.
    pub fn with_mut<T: 'static, R>(
        &self,
        vm: &mut impl AsContext,
        f: impl FnOnce(&mut T) -> R,
    ) -> Result<R> {
        self.object(&vm.context())?.with_mut(f)
    }
    pub fn is_closed(&self, vm: &mut impl AsContext) -> Result<bool> {
        let object = self.object(&vm.context())?;
        Ok(object.data.try_borrow().map_err(|_| busy())?.is_none())
    }
    /// Close once. Later calls return false. Foreign C userdata is rejected.
    pub fn close(&self, vm: &mut impl AsContext) -> Result<bool> {
        self.object(&vm.context())?.close()
    }
    /// Transfer ownership to the host. The Lua object is subsequently closed.
    pub fn take<T: 'static>(&self, vm: &mut impl AsContext) -> Result<T> {
        let object = self.object(&vm.context())?;
        let mut data = object.data.try_borrow_mut().map_err(|_| busy())?;
        if !data.as_deref().ok_or_else(closed)?.is::<T>() {
            return Err(wrong_type());
        }
        let owned = data.take().ok_or_else(closed)?;
        Ok(*owned.downcast::<T>().map_err(|_| wrong_type())?)
    }
}

impl Context<'_> {
    fn new_object<T: 'static>(
        &mut self,
        value: T,
        brand: Brand,
        mt: Option<&LuaTable>,
    ) -> Result<LuaUserData> {
        let mt = mt.map(|m| m.0.get(self)).transpose()?;
        let payload = Rc::new(Object {
            brand,
            data: RefCell::new(Some(Box::new(value))),
        });
        let raw = self
            .state_mut()
            .try_alloc(|s| s.new_native_userdata(&payload))
            .ok_or_else(Error::memory)?;
        let object = LuaUserData(self.roots().pin(raw));
        if let Some(mt) = mt {
            self.state_mut().set_metatable(raw, mt);
        }
        self.state_mut().luaC_checkGC();
        Ok(object)
    }
    /// Store an opaque Rust object. Use class() to give Lua fields and methods.
    pub fn create_userdata<T: 'static>(&mut self, value: T) -> Result<LuaUserData> {
        self.new_object(value, Rc::new(()), None)
    }
    pub fn class<T: 'static>(&mut self, name: &str) -> Result<Class<'_, T>> {
        Class::new(self.context(), name)
    }
}
impl Lua {
    pub fn create_userdata<T: 'static>(&mut self, value: T) -> Result<LuaUserData> {
        self.context().create_userdata(value)
    }
    pub fn class<T: 'static>(&mut self, name: &str) -> Result<Class<'_, T>> {
        Class::new(self.context(), name)
    }
}

/// Shared Rust methods of up to twelve positional arguments.
pub trait Method<T, A>: 'static {
    type Output: IntoLuaMulti;
    fn invoke(&self, this: &T, args: A) -> Self::Output;
}
/// Rust methods requiring exclusive access to one instance.
pub trait MethodMut<T, A>: 'static {
    type Output: IntoLuaMulti;
    fn invoke(&self, this: &mut T, args: A) -> Self::Output;
}
macro_rules! methods {
    ($($a:ident),*) => {
        impl<T, Func, Ret, $($a,)*> Method<T,($($a,)*)> for Func
        where Func: Fn(&T,$($a),*) -> Ret + 'static, Ret: IntoLuaMulti {
            type Output = Ret;
            fn invoke(&self, this:&T, args:($($a,)*)) -> Ret {
                let ($($a,)*)=args;
                self(this, $($a),*)
            }
        }
        impl<T, Func, Ret, $($a,)*> MethodMut<T,($($a,)*)> for Func
        where Func: Fn(&mut T,$($a),*) -> Ret + 'static, Ret: IntoLuaMulti {
            type Output = Ret;
            fn invoke(&self, this:&mut T, args:($($a,)*)) -> Ret {
                let ($($a,)*)=args;
                self(this, $($a),*)
            }
        }
    };
}
macro_rules! arities {
    ($first:ident $(,$a:ident)*) => {
        methods!($first $(,$a)*);
        arities!($($a),*);
    };
    () => {methods!();};
}
arities!(A, B, C, D, E, F, G, H, I, J, K, L);

type Getter<T> = Box<dyn Fn(&T, &mut Context<'_>) -> Result<Value>>;

/// Builder for one class. A fresh brand distinguishes independent bindings
/// even when they expose the same underlying Rust type.
#[must_use = "call register() or build() to use a class"]
pub struct Class<'vm, T> {
    cx: Context<'vm>,
    name: String,
    brand: Brand,
    metatable: LuaTable,
    constructor: Option<LuaFunction>,
    fields: HashMap<String, Getter<T>>,
    methods: HashMap<String, LuaFunction>,
}

impl<'vm, T: 'static> Class<'vm, T> {
    fn new(mut cx: Context<'vm>, name: &str) -> Result<Self> {
        validate_name(name)?;
        let metatable = cx.create_table_with_capacity(0, 5)?;
        Ok(Self {
            cx,
            name: name.to_owned(),
            brand: Rc::new(()),
            metatable,
            constructor: None,
            fields: HashMap::new(),
            methods: HashMap::new(),
        })
    }

    pub fn constructor<A: FromLuaMulti>(
        self,
        f: impl NativeFunction<A, Output = T>,
    ) -> Result<Self> {
        self.constructor_with(move |_, args| Ok(f.invoke(args)))
    }
    pub fn try_constructor<A: FromLuaMulti>(
        self,
        f: impl NativeFunction<A, Output = Result<T>>,
    ) -> Result<Self> {
        self.constructor_with(move |_, args| f.invoke(args))
    }
    pub fn constructor_with<A: FromLuaMulti>(
        mut self,
        f: impl Fn(&mut Context<'_>, A) -> Result<T> + 'static,
    ) -> Result<Self> {
        let name = format!("{}.new", self.name);
        if self.constructor.is_some() {
            return Err(duplicate(&name));
        }
        let brand = self.brand.clone();
        let mt = self.metatable.clone();
        self.constructor = Some(self.cx.callback(Some(name), move |cx, start| {
            let args = cx.read(start)?;
            let value = f(&mut cx.context(), args)?;
            let data = cx.new_object(value, brand.clone(), Some(&mt))?;
            cx.write(data).map(Reply::Return)
        })?);
        Ok(self)
    }

    fn check_name(&self, key: &str) -> Result<()> {
        validate_name(key)?;
        if self.fields.contains_key(key) || self.methods.contains_key(key) {
            return Err(duplicate(key));
        }
        Ok(())
    }
    /// Read-only, computed field.
    pub fn field<R: IntoLua>(
        mut self,
        key: &str,
        getter: impl Fn(&T) -> R + 'static,
    ) -> Result<Self> {
        self.check_name(key)?;
        self.fields.insert(
            key.to_owned(),
            Box::new(move |v, cx| getter(v).into_lua(cx)),
        );
        Ok(self)
    }

    pub fn method<A: FromLuaMulti>(self, key: &str, method: impl Method<T, A>) -> Result<Self> {
        self.method_with(key, move |_, this, args| Ok(method.invoke(this, args)))
    }
    pub fn method_mut<A: FromLuaMulti>(
        self,
        key: &str,
        method: impl MethodMut<T, A>,
    ) -> Result<Self> {
        self.method_mut_with(key, move |_, this, args| Ok(method.invoke(this, args)))
    }
    pub fn method_with<A: FromLuaMulti, R: IntoLuaMulti>(
        self,
        key: &str,
        f: impl Fn(&mut Context<'_>, &T, A) -> Result<R> + 'static,
    ) -> Result<Self> {
        self.bind(key, move |cx, object, args: A| {
            object.with(|this| f(cx, this, args))?
        })
    }
    pub fn method_mut_with<A: FromLuaMulti, R: IntoLuaMulti>(
        self,
        key: &str,
        f: impl Fn(&mut Context<'_>, &mut T, A) -> Result<R> + 'static,
    ) -> Result<Self> {
        self.bind(key, move |cx, object, args: A| {
            object.with_mut(|this| f(cx, this, args))?
        })
    }
    fn bind<A: FromLuaMulti, R: IntoLuaMulti>(
        mut self,
        key: &str,
        f: impl Fn(&mut Context<'_>, &Object, A) -> Result<R> + 'static,
    ) -> Result<Self> {
        self.check_name(key)?;
        let name = format!("{}.{}", self.name, key);
        let brand = self.brand.clone();
        let method = self.cx.callback(Some(name), move |cx, start| {
            let this: LuaUserData = cx.read(start)?;
            let object = this.object(cx)?;
            object.check(&brand)?;
            let args = cx.read(start + 1)?;
            let result = f(&mut cx.context(), &object, args)?;
            cx.write(result).map(Reply::Return)
        })?;
        self.methods.insert(key.to_owned(), method);
        Ok(self)
    }

    fn finish(&mut self) -> Result<LuaTable> {
        let new = self
            .constructor
            .take()
            .ok_or_else(|| Error::conversion("class has no constructor"))?;
        let entries = std::mem::take(&mut self.methods);
        let fields = std::mem::take(&mut self.fields);
        let brand = self.brand.clone();
        let index = self
            .cx
            .create_function(move |cx, (this, key): (LuaUserData, Value)| {
                let object = this.object(cx)?;
                object.check(&brand)?;
                object.with::<T, _>(|value| {
                    let Value::String(key) = key else {
                        return Ok(Value::Nil);
                    };
                    let Ok(key) = std::str::from_utf8(&key.0) else {
                        return Ok(Value::Nil);
                    };
                    if let Some(getter) = fields.get(key) {
                        return getter(value, &mut cx.context());
                    }
                    Ok(entries
                        .get(key)
                        .cloned()
                        .map_or(Value::Nil, Value::Function))
                })?
            })?;
        let brand = self.brand.clone();
        let close = self.cx.create_function(move |cx, this: LuaUserData| {
            let object = this.object(cx)?;
            object.check(&brand)?;
            object.close()?;
            Ok(())
        })?;
        let mt = &self.metatable;
        mt.raw_set(&mut self.cx, "__name", &self.name)?;
        mt.raw_set(&mut self.cx, "__metatable", &self.name)?;
        mt.raw_set(&mut self.cx, "__index", index)?;
        mt.raw_set(&mut self.cx, "__close", &close)?;
        mt.raw_set(&mut self.cx, "__gc", close)?;
        let class = self.cx.create_table_with_capacity(0, 1)?;
        class.raw_set(&mut self.cx, "new", new)?;
        Ok(class)
    }

    /// Build a private constructor table without modifying globals.
    pub fn build(mut self) -> Result<LuaTable> {
        self.finish()
    }

    /// Publish the class only after every field and method is ready.
    pub fn register(mut self) -> Result<()> {
        let class = self.finish()?;
        let globals = self.cx.globals()?;
        if !matches!(
            globals.raw_get::<Value>(&mut self.cx, &self.name)?,
            Value::Nil
        ) {
            return Err(duplicate(&self.name));
        }
        globals.raw_set(&mut self.cx, &self.name, class)
    }
}
