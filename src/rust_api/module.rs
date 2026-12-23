//! Collect exports off the public registry and publish one loader on success.
use super::*;

/// Functions of up to twelve ordinary positional arguments implement this
/// trait. Tuples produce multiple values and a Result can raise an error.
pub trait NativeFunction<Args>: 'static {
    type Output;
    fn invoke(&self, args: Args) -> Self::Output;
}
macro_rules! functions {
    ($($a:ident),*) => {
        impl<Func, Ret, $($a,)*> NativeFunction<($($a,)*)> for Func
        where
            Func: Fn($($a),*) -> Ret + 'static,
        {
            type Output = Ret;
            fn invoke(&self, args: ($($a,)*)) -> Ret {
                let ($($a,)*) = args;
                self($($a),*)
            }
        }
    };
}
macro_rules! arities {
    ($first:ident $(,$a:ident)*) => {
        functions!($first $(,$a)*);
        arities!($($a),*);
    };
    () => { functions!(); };
}
arities!(A, B, C, D, E, F, G, H, I, J, K, L);

pub(super) fn validate_name(name: &str) -> Result<()> {
    if name.is_empty() || name.as_bytes().contains(&0) {
        return Err(Error::conversion(
            "a name must be nonempty and contain no NUL",
        ));
    }
    Ok(())
}

pub(super) fn duplicate(name: &str) -> Error {
    Error::new(ErrorKind::Duplicate, format!("'{name}' already exists"))
}

/// A module under construction. Dropping it does not modify package.preload.
#[must_use = "call register() or build() to use a module"]
pub struct Module<'vm> {
    cx: Context<'vm>,
    name: String,
    fields: Vec<(String, Value)>,
}

impl Lua {
    /// Register a module factory. Both handwritten factories and the optional
    /// lua_module attribute use the same checked and atomic builder.
    #[cfg_attr(
        feature = "rust-macros",
        doc = r#"
```
use rs_lua::rust_api::{Lua, Result, lua_module};
#[lua_module]
mod mymath {
    #[lua_function]
    fn add(a:i64,b:i64)->i64 { a.wrapping_add(b) }
    #[lua_constant]
    const VERSION:&str="1.0";
}
fn main() -> Result<()> {
    let mut lua=Lua::new()?;
    lua.register_module(mymath::module)?;
    assert_eq!(lua.eval::<i64>("return require('mymath').add(20,22)")?,42);
    Ok(())
}
```

```compile_fail
use rs_lua::rust_api::lua_module;
#[lua_module]
mod invalid {
    #[lua_function]
    const VALUE: i64 = 1;
}
```

```compile_fail
use rs_lua::rust_api::lua_module;
#[lua_module]
mod duplicate_attribute {
    #[lua_function]
    #[lua_constant]
    fn duplicate() {}
}
```
"#
    )]
    pub fn register_module(
        &mut self,
        register: impl FnOnce(&mut Context<'_>) -> Result<()>,
    ) -> Result<()> {
        register(&mut self.context())
    }
    pub fn module(&mut self, name: &str) -> Result<Module<'_>> {
        Module::new(self.context(), name)
    }
}
impl Context<'_> {
    pub fn register_module(
        &mut self,
        register: impl FnOnce(&mut Context<'_>) -> Result<()>,
    ) -> Result<()> {
        register(&mut self.context())
    }
    pub fn module(&mut self, name: &str) -> Result<Module<'_>> {
        Module::new(self.context(), name)
    }

    fn module_tables(&mut self) -> Result<(LuaTable, LuaTable)> {
        let missing = || {
            Error::new(
                ErrorKind::MissingLibrary,
                "package library is not available",
            )
        };
        let registry = LuaTable(self.roots().pin(self.state().registry()));
        let Value::Table(loaded) = registry.raw_get(self, "_LOADED")? else {
            return Err(missing());
        };
        let Value::Table(preload) = registry.raw_get(self, "_PRELOAD")? else {
            return Err(missing());
        };
        let Value::Table(package) = loaded.raw_get(self, "package")? else {
            return Err(missing());
        };
        let (Value::Table(a), Value::Table(b)) = (
            package.raw_get(self, "loaded")?,
            package.raw_get(self, "preload")?,
        ) else {
            return Err(missing());
        };
        if !a.same(self, &loaded)? || !b.same(self, &preload)? {
            return Err(missing());
        }
        Ok((preload, loaded))
    }
}

fn instantiate(cx: &mut Context<'_>, fields: &[(String, Value)]) -> Result<LuaTable> {
    let table = cx.create_table_with_capacity(0, fields.len())?;
    for (key, value) in fields {
        table.raw_set(cx, key, value)?;
    }
    Ok(table)
}

impl<'vm> Module<'vm> {
    fn new(cx: Context<'vm>, name: &str) -> Result<Self> {
        validate_name(name)?;
        Ok(Self {
            cx,
            name: name.to_owned(),
            fields: Vec::new(),
        })
    }
    fn field(&self, key: &str) -> Result<String> {
        validate_name(key)?;
        let full = format!("{}.{}", self.name, key);
        if self.fields.iter().any(|(name, _)| key == name) {
            return Err(duplicate(&full));
        }
        Ok(full)
    }

    /// Write an initial field. Lua code can subsequently change it.
    pub fn constant(mut self, key: &str, value: impl IntoLua) -> Result<Self> {
        let name = self.field(key)?;
        let _frame = self.cx.frame();
        // Round-trip through a protected slot to check the owning VM now,
        // before a pending registration can change the public registry.
        self.cx.push(value).map_err(|e| e.context(&name))?;
        let v = self
            .cx
            .capture(self.cx.state().slot(self.cx.state().top_index() - 1));
        if matches!(v, Value::Nil) {
            return Err(Error::conversion(format!(
                "{name}: nil would remove this field"
            )));
        }
        self.fields.push((key.to_owned(), v));
        Ok(self)
    }

    pub fn function<A: FromLuaMulti, F: NativeFunction<A>>(self, key: &str, f: F) -> Result<Self>
    where
        F::Output: IntoLuaMulti,
    {
        self.function_with(key, move |_, args| Ok(f.invoke(args)))
    }

    /// Register a closure with access to the calling Lua thread.
    pub fn function_with<A: FromLuaMulti, R: IntoLuaMulti>(
        mut self,
        key: &str,
        f: impl Fn(&mut Context<'_>, A) -> Result<R> + 'static,
    ) -> Result<Self> {
        let name = self.field(key)?;
        let function = self.cx.callback(Some(name), move |cx, start| {
            let args = cx.read(start)?;
            let result = f(&mut cx.context(), args)?;
            cx.write(result).map(Reply::Return)
        })?;
        self.fields
            .push((key.to_owned(), Value::Function(function)));
        Ok(self)
    }

    /// Export a function whose invocations can independently suspend.
    pub fn resumable_function<A: FromLuaMulti, Y: IntoLuaMulti, R: IntoLuaMulti>(
        mut self,
        key: &str,
        f: impl Fn(&mut Context<'_>, A) -> Result<Step<Y, R>> + 'static,
    ) -> Result<Self> {
        let name = self.field(key)?;
        let function = self.cx.callback(Some(name), move |cx, start| {
            let args = cx.read(start)?;
            f(&mut cx.context(), args)?.write(cx)
        })?;
        self.fields
            .push((key.to_owned(), Value::Function(function)));
        Ok(self)
    }

    pub fn function_mut<A: FromLuaMulti, R: IntoLuaMulti>(
        self,
        key: &str,
        f: impl FnMut(&mut Context<'_>, A) -> Result<R> + 'static,
    ) -> Result<Self> {
        let cell = std::cell::RefCell::new(f);
        self.function_with(key, move |cx, args| {
            let mut f = cell
                .try_borrow_mut()
                .map_err(|_| Error::new(ErrorKind::Busy, "Rust callback is already running"))?;
            f(cx, args)
        })
    }

    pub fn raw_function(
        mut self,
        key: &str,
        f: impl Fn(&mut Arguments<'_>, &mut Results<'_>) -> Result<()> + 'static,
    ) -> Result<Self> {
        let name = self.field(key)?;
        let function = self.cx.callback(Some(name), move |cx, start| {
            cx.raw_callback(start, &f).map(Reply::Return)
        })?;
        self.fields
            .push((key.to_owned(), Value::Function(function)));
        Ok(self)
    }

    /// Construct a private table, including in a VM without package.
    pub fn build(mut self) -> Result<LuaTable> {
        instantiate(&mut self.cx, &self.fields)
    }

    /// Publish a loader, leaving package.loaded to the standard require.
    /// Clearing the cache and requiring again creates a fresh export table.
    pub fn register(self) -> Result<()> {
        let Self {
            mut cx,
            name,
            fields,
        } = self;
        let loader = cx.create_function(move |cx, ()| instantiate(cx, &fields))?;
        let (preload, loaded) = cx.module_tables()?;
        if !matches!(preload.raw_get::<Value>(&mut cx, &name)?, Value::Nil)
            || !matches!(loaded.raw_get::<Value>(&mut cx, &name)?, Value::Nil)
        {
            return Err(duplicate(&name));
        }
        preload.raw_set(&mut cx, name, loader)
    }
}
