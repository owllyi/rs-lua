//! Native embedding for trusted Lua code. Enable the `native` Cargo feature.
//!
//! ```
//! use rs_lua::rust_api::{Lua, Result};
//! fn main() -> Result<()> {
//!     let mut lua = Lua::new()?;
//!     let answer: i64 = lua.eval_with("local x = ...; return x * 2", 21)?;
//!     assert_eq!(answer, 42);
//!     Ok(())
//! }
//! ```
//!
//! Values that outlive a call own copies or VM-checked GC roots. There are no
//! borrowed Lua stack slices in the public interface. A VM is local to its
//! thread. As in the CLI, loading native libraries or running arbitrary system
//! commands requires trusted code. Selecting fewer libraries is not a sandbox.

mod bytecode;
mod callback;
mod error;
mod module;
mod roots;
mod suspend;
mod table;
mod thread;
mod userdata;
mod value;

use crate::{
    core::{
        ldo::luaD_pcall,
        lstate::{close_state, lua_State, new_state},
    },
    defs::lobject::TValue,
    ffi::lua::*,
    libs::{lauxlib, lregister},
};
pub use bytecode::Bytecode;
pub(crate) use callback::{Callback, drop_at_boundary, invoke, resume_callback};
pub use error::{Error, ErrorKind, Result};
pub use module::{Module, NativeFunction};
pub(crate) use roots::Roots;
pub use roots::{LightUserData, LuaFunction, LuaTable, LuaThread, LuaUserData, WeakHandle};
#[cfg(feature = "rust-macros")]
pub use rs_lua_rust_macros::lua_module;
use std::{
    cell::Cell,
    ffi::{CString, c_void},
    marker::PhantomData,
    ptr::{NonNull, null_mut},
    rc::Rc,
};
pub use suspend::Step;
pub(crate) use suspend::{Continuation, Reply};
pub use thread::{Resume, ThreadStatus};
pub(crate) use userdata::Object;
pub use userdata::{Class, Method, MethodMut};
pub use value::{
    Arguments, FromLua, FromLuaMulti, IntoLua, IntoLuaMulti, LuaBytes, MultiValue, Results, Value,
};

/// Libraries to open at creation. Combine flags with `|`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Libraries(i32);
impl Libraries {
    pub const NONE: Self = Self(0);
    pub const BASE: Self = Self(1);
    pub const PACKAGE: Self = Self(1 << 1);
    pub const COROUTINE: Self = Self(1 << 2);
    pub const DEBUG: Self = Self(1 << 3);
    pub const IO: Self = Self(1 << 4);
    pub const MATH: Self = Self(1 << 5);
    pub const OS: Self = Self(1 << 6);
    pub const STRING: Self = Self(1 << 7);
    pub const TABLE: Self = Self(1 << 8);
    pub const UTF8: Self = Self(1 << 9);
    pub const ALL: Self = Self((1 << 10) - 1);
}
impl std::ops::BitOr for Libraries {
    type Output = Self;
    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

// The block is shared only between the owner and its synchronous allocator.
// A fresh allocation passes an object tag in old, not a byte count.
#[derive(Default)]
struct Budget {
    limit: Cell<Option<usize>>,
    bytes: Cell<usize>,
}
unsafe extern "C" fn allocate(
    ud: *mut c_void,
    p: *mut c_void,
    old: usize,
    size: usize,
) -> *mut c_void {
    // SAFETY: the owning Rc lives through the last deallocation in close_state.
    let budget = unsafe { &*ud.cast::<Budget>() };
    let old = if p.is_null() { 0 } else { old };
    let Some(total) = (budget.bytes.get() - old).checked_add(size) else {
        return null_mut();
    };
    if size > old && budget.limit.get().is_some_and(|limit| total > limit) {
        return null_mut();
    }
    // SAFETY: only unmodified system allocator pointers are passed back.
    let out = unsafe { lauxlib::system_alloc(p, size) };
    if size == 0 || !out.is_null() {
        budget.bytes.set(total);
    }
    out
}

/// Exclusive owner of a VM. Dropping the owner closes the VM even when handles
/// remain. Use one independent VM per thread.
///
/// ```compile_fail
/// let lua = rs_lua::Lua::new().unwrap();
/// std::thread::spawn(move || drop(lua));
/// ```
pub struct Lua {
    state: NonNull<lua_State>,
    budget: Rc<Budget>,
}

/// A short-lived capability for the currently executing Lua thread.
pub struct Context<'vm> {
    ptr: NonNull<lua_State>,
    borrow: PhantomData<&'vm mut lua_State>,
    path: Option<&'vm Path<'vm>>,
}
struct Path<'a> {
    id: usize,
    parent: Option<&'a Path<'a>>,
}

/// A VM owner or a context passed to a registered function.
pub trait AsContext {
    fn context(&mut self) -> Context<'_>;
}
impl AsContext for Lua {
    #[inline]
    fn context(&mut self) -> Context<'_> {
        Context {
            ptr: self.state,
            borrow: PhantomData,
            path: None,
        }
    }
}
impl AsContext for Context<'_> {
    #[inline]
    fn context(&mut self) -> Context<'_> {
        Context {
            ptr: self.ptr,
            borrow: PhantomData,
            path: self.path,
        }
    }
}

impl Lua {
    pub fn new() -> Result<Self> {
        Self::with_libraries(Libraries::ALL)
    }
    pub fn with_libraries(libs: Libraries) -> Result<Self> {
        Self::with_options(libs, None)
    }
    /// The optional hard cap covers allocations through the VM allocator,
    /// not Rust collections, compiler temporaries, or memory owned by modules.
    pub fn with_options(libs: Libraries, limit: Option<usize>) -> Result<Self> {
        let budget = Rc::new(Budget::default());
        budget.limit.set(limit);
        // SAFETY: the allocator context has a stable address until after close.
        let l = unsafe {
            new_state(
                Some(allocate),
                Rc::as_ptr(&budget).cast_mut().cast(),
                lauxlib::luaL_makeseed(null_mut()),
            )
        };
        let state = NonNull::new(l).ok_or_else(Error::memory)?;
        let mut lua = Self { state, budget };
        // SAFETY: this is the unique, initialized main state, not yet published.
        unsafe {
            lauxlib::install_handlers(l);
            lua.state.as_mut().init_roots();
        }
        if libs != Libraries::NONE {
            let mut cx = lua.context();
            let _stack = cx.frame();
            // SAFETY: module initialization returns a status. Any Lua error
            // raised in a C module is caught within its protected C wrapper.
            let status = unsafe { lregister::open_libraries(l, libs.0, 0) };
            cx.check(status)?;
        }
        Ok(lua)
    }
    pub fn used_memory(&self) -> usize {
        self.budget.bytes.get()
    }
    pub fn set_memory_limit(&mut self, limit: Option<usize>) -> Option<usize> {
        self.budget.limit.replace(limit)
    }
    pub fn collect_garbage(&mut self) {
        self.context().collect_garbage()
    }
    pub fn globals(&mut self) -> Result<LuaTable> {
        self.context().globals()
    }
    pub fn create_table(&mut self) -> Result<LuaTable> {
        self.context().create_table()
    }
    pub fn load(&mut self, source: impl AsRef<[u8]>) -> Result<LuaFunction> {
        self.context().load(source)
    }
    pub fn load_named(&mut self, name: &str, source: impl AsRef<[u8]>) -> Result<LuaFunction> {
        self.context().load_named(name, source)
    }
    pub fn exec(&mut self, source: impl AsRef<[u8]>) -> Result<()> {
        self.context().exec(source)
    }
    pub fn eval<R: FromLuaMulti>(&mut self, source: impl AsRef<[u8]>) -> Result<R> {
        self.context().eval(source)
    }
    pub fn eval_with<R: FromLuaMulti>(
        &mut self,
        source: impl AsRef<[u8]>,
        args: impl IntoLuaMulti,
    ) -> Result<R> {
        self.context().eval_with(source, args)
    }
    /// Call the current global `require`. Use `MultiValue` to see loader
    /// data on the first load and the single value on a cache hit.
    ///
    /// ```
    /// use rs_lua::rust_api::{Lua, LuaTable, Result};
    ///
    /// fn main() -> Result<()> {
    ///     let mut lua = Lua::new()?;
    ///     let math = lua.require::<LuaTable>("math")?;
    ///     assert_eq!(math.call_function::<f64>(&mut lua, "sqrt", 81)?, 9.0);
    ///     let t = lua.eval::<LuaTable>(
    ///         "return {20,22, sum=function(self) return self[1]+self[2] end}",
    ///     )?;
    ///     assert_eq!(t.call_method::<i64>(&mut lua, "sum", ())?, 42);
    ///     assert_eq!(t.length::<usize>(&mut lua)?, 2);
    ///     Ok(())
    /// }
    /// ```
    pub fn require<R: FromLuaMulti>(&mut self, name: impl IntoLua) -> Result<R> {
        self.context().require(name)
    }
    pub fn set_global(&mut self, name: &str, value: impl IntoLua) -> Result<()> {
        self.context().set_global(name, value)
    }
    pub fn get_global<T: FromLua>(&mut self, name: &str) -> Result<T> {
        self.context().get_global(name)
    }
}
impl Drop for Lua {
    fn drop(&mut self) {
        // SAFETY: only Lua owns this main block. Roots keep values, not the
        // owner, alive. Destructors run before dropping the allocator context.
        unsafe { close_state(self.state.as_ptr()) };
        debug_assert_eq!(self.budget.bytes.get(), 0);
    }
}

// Every call pushes strictly above top. VM-owned close slots are handled by
// luaD_pcall before it returns. Conversions cannot add to-be-closed slots.
struct StackGuard {
    ptr: NonNull<lua_State>,
    top: usize,
}
impl Drop for StackGuard {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: guards stay private and nested inside the current Context.
        let s = unsafe { self.ptr.as_mut() };
        debug_assert!(s.tbclist() < self.top);
        s.set_top(self.top);
    }
}

impl Context<'_> {
    #[inline]
    fn state(&self) -> &lua_State {
        // SAFETY: Context is obtained only from an exclusive owner or callback.
        unsafe { self.ptr.as_ref() }
    }
    #[inline]
    fn state_mut(&mut self) -> &mut lua_State {
        // SAFETY: the borrow ends before reentry or dispatch through a raw ptr.
        unsafe { self.ptr.as_mut() }
    }
    #[inline]
    fn roots(&self) -> &Rc<Roots> {
        self.state().roots()
    }
    #[inline]
    fn frame(&self) -> StackGuard {
        StackGuard {
            ptr: self.ptr,
            top: self.state().top_index(),
        }
    }
    #[inline]
    fn reserve(&mut self, n: usize) -> Result<()> {
        let s = self.state_mut();
        if s.top_index().saturating_add(n) > crate::core::lstate::LUAI_MAXSTACK {
            return Err(Error::new(ErrorKind::Stack, "Lua stack overflow"));
        }
        if s.api_reserve(n) {
            Ok(())
        } else {
            Err(Error::memory())
        }
    }
    #[inline]
    fn check(&mut self, status: i32) -> Result<()> {
        if status == LUA_OK {
            return Ok(());
        }
        let value = self.state().stack_value(-1).unwrap_or(TValue::NIL);
        Err(self.failure(status, value))
    }
    fn failure(&self, status: i32, value: TValue) -> Error {
        let object = self.capture(value);
        let message = match &object {
            Value::String(bytes) => String::from_utf8_lossy(&bytes.0).into_owned(),
            _ => format!("Lua error ({})", object.type_name()),
        };
        let kind = match status {
            LUA_ERRMEM => ErrorKind::Memory,
            3 => ErrorKind::Syntax,
            _ => ErrorKind::Runtime,
        };
        Error::new(kind, message).with_object(object)
    }
    pub fn collect_garbage(&mut self) {
        unsafe {
            lua_State::gc_control(self.ptr.as_ptr(), crate::core::GcRequest::Collect);
        }
    }
    pub fn load(&mut self, source: impl AsRef<[u8]>) -> Result<LuaFunction> {
        self.load_named("=rust", source)
    }
    pub fn load_named(&mut self, name: &str, source: impl AsRef<[u8]>) -> Result<LuaFunction> {
        self.load_mode(name, source.as_ref(), c"t")
    }
    fn load_mode(
        &mut self,
        name: &str,
        source: &[u8],
        mode: &std::ffi::CStr,
    ) -> Result<LuaFunction> {
        let _stack = self.frame();
        self.reserve(LUA_MINSTACK)?;
        let name = CString::new(name).map_err(|_| Error::conversion("NUL in chunk name"))?;
        // SAFETY: both strings are terminated. Only the copying modes
        // "t" and "b" are used, with trusted provenance for binary code.
        let status = unsafe {
            self.state_mut()
                .load_buffer(source, name.as_ptr(), mode.as_ptr())
        };
        self.check(status)?;
        Ok(LuaFunction(
            self.roots()
                .pin(self.state().slot(self.state().top_index() - 1)),
        ))
    }
    pub fn exec(&mut self, source: impl AsRef<[u8]>) -> Result<()> {
        self.eval(source)
    }
    pub fn eval<R: FromLuaMulti>(&mut self, source: impl AsRef<[u8]>) -> Result<R> {
        self.eval_with(source, ())
    }
    pub fn eval_with<R: FromLuaMulti>(
        &mut self,
        source: impl AsRef<[u8]>,
        args: impl IntoLuaMulti,
    ) -> Result<R> {
        self.load(source)?.call(self, args)
    }
    /// Invoke the live global loader with ordinary Lua lookup and call semantics.
    pub fn require<R: FromLuaMulti>(&mut self, name: impl IntoLua) -> Result<R> {
        self.globals()?.call_function(self, "require", name)
    }

    // The caller owns the guard and has pushed the callee, optionally
    // followed by a receiver. Conversion may re-enter this VM. Keep only
    // the saved index, never a stack address, across either closure.
    fn call_frame<R>(
        &mut self,
        stack: &StackGuard,
        write: impl FnOnce(&mut Results<'_>) -> Result<()>,
        read: impl FnOnce(&mut Arguments<'_>) -> Result<R>,
    ) -> Result<R> {
        write(&mut Results::new(self.context()))?;
        let count = self.state().top_index() - stack.top - 1;
        // SAFETY: the callee and arguments are live in this stack segment.
        // No state borrow survives this protected, potentially reentrant call.
        let status = unsafe { luaD_pcall(self.ptr.as_ptr(), count as i32, LUA_MULTRET, 0) };
        self.check(status)?;
        self.read_with(stack.top, read)
    }

    pub fn set_global(&mut self, name: &str, value: impl IntoLua) -> Result<()> {
        self.globals()?.raw_set(self, name, value)
    }
    pub fn get_global<T: FromLua>(&mut self, name: &str) -> Result<T> {
        self.globals()?.raw_get(self, name)
    }
}

impl LuaFunction {
    /// Call a rooted function synchronously. Lua errors return their original
    /// object. A coroutine is required if the called code must suspend.
    pub fn call<R: FromLuaMulti>(
        &self,
        vm: &mut impl AsContext,
        args: impl IntoLuaMulti,
    ) -> Result<R> {
        self.call_scoped(vm, |out| args.write(out), R::read)
    }

    /// Write arguments and inspect results directly in a protected stack
    /// segment. Returning an error from either closure restores the old top.
    pub fn call_scoped<R>(
        &self,
        vm: &mut impl AsContext,
        write: impl FnOnce(&mut Results<'_>) -> Result<()>,
        read: impl FnOnce(&mut Arguments<'_>) -> Result<R>,
    ) -> Result<R> {
        let mut cx = vm.context();
        let stack = cx.frame();
        let function = self.0.get(&cx)?;
        cx.reserve(LUA_MINSTACK)?;
        cx.state_mut().push(function);
        cx.call_frame(&stack, write, read)
    }
}
