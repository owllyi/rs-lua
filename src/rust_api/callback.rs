//! Rust callbacks share Lua's ordinary C-call activation and debug hooks.
//! Dispatch and value transfer use Rust directly, without a C longjmp frame.
use super::*;
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};

pub(crate) type Callback = dyn Invoke;

pub(crate) trait Invoke {
    fn call(&self, cx: &mut Context<'_>, start: usize) -> Result<Reply>;
    fn name(&self) -> Option<&str>;
}

// Keep the diagnostic name on the callable, shared by every activation.
// In particular a repeating continuation never has to copy or rebox it.
struct Handler<F> {
    name: Option<String>,
    body: F,
}

impl<F: Fn(&mut Context<'_>, usize) -> Result<Reply>> Invoke for Handler<F> {
    fn call(&self, cx: &mut Context<'_>, start: usize) -> Result<Reply> {
        (self.body)(cx, start)
    }
    fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }
}

/// Never unwind through a GC sweep or a C callback. A panic payload may
/// itself panic when dropped, so contain that exceptional case as well.
pub(crate) fn drop_at_boundary<T>(value: T) {
    if let Err(panic) = catch_unwind(AssertUnwindSafe(|| drop(value)))
        && let Err(second) = catch_unwind(AssertUnwindSafe(|| drop(panic)))
    {
        std::mem::forget(second);
    }
}

/// # Safety
/// `l` has an active native callback frame. Its arguments and the callback
/// owner are rooted until the common return/error path in finish_call.
pub(crate) unsafe fn invoke(
    l: *mut lua_State,
    callback: Rc<Callback>,
) -> std::result::Result<usize, i32> {
    unsafe { run(l, move |cx, base| callback.call(cx, base)) }
}

/// # Safety
/// Called only while unrolling the live native activation. The VM has
/// restored its arguments and removed the one-shot continuation.
pub(crate) unsafe fn resume_callback(
    l: *mut lua_State,
    next: Continuation,
) -> std::result::Result<usize, i32> {
    unsafe { run(l, move |cx, start| next.resume(cx, start)) }
}

unsafe fn run(
    l: *mut lua_State,
    callback: impl FnOnce(&mut Context<'_>, usize) -> Result<Reply>,
) -> std::result::Result<usize, i32> {
    let mut cx = Context {
        ptr: NonNull::new(l).expect("active Lua state"),
        path: None,
        borrow: PhantomData,
    };
    let base = cx.state().base_index();
    let top = cx.state().top_index();
    cx.state_mut().native.depth += 1;
    let outcome = catch_unwind(AssertUnwindSafe(|| callback(&mut cx, base)));
    cx.state_mut().native.depth -= 1;
    let mut error = match outcome {
        Ok(Ok(Reply::Return(n))) => {
            debug_assert_eq!(cx.state().top_index(), top + n);
            return Ok(n);
        }
        Ok(Ok(Reply::Yield(n, next))) => {
            debug_assert_eq!(cx.state().top_index(), top + n);
            // The callback, conversions and all user borrows have returned.
            return Err(crate::core::lresume::suspend_native(
                cx.state_mut(),
                n,
                next,
            ));
        }
        Ok(Err(error)) => error,
        Err(payload) => {
            drop_at_boundary(payload);
            Error::new(ErrorKind::Panic, "panic in Rust callback")
        }
    };
    // Discard partially encoded results before raising the original Lua
    // value. No public writer can create a to-be-closed slot.
    cx.state_mut().set_top(top);
    if error.kind() != ErrorKind::Memory {
        if let Some(object) = error.object.take() {
            match cx.push_value(*object) {
                Ok(()) => return Err(LUA_ERRRUN),
                Err(reason) => error = reason,
            }
        }
        // The original closure stays in the function slot across yields.
        // Only decorate string diagnostics. Lua error objects keep identity.
        if let Some(owner) = cx.state().slot(base - 1).native_callback()
            && let Some(name) = owner.name()
        {
            error = error.context(name);
        }
        if error.kind() != ErrorKind::Memory
            && let Some(value) = cx.state_mut().api_string(error.message().as_bytes())
        {
            cx.state_mut().push(value);
            return Err(LUA_ERRRUN);
        }
    }
    let s = cx.state_mut();
    crate::core::lapi::oom(s);
    Err(LUA_ERRMEM)
}

impl Context<'_> {
    pub(super) fn callback(
        &mut self,
        name: Option<String>,
        body: impl Fn(&mut Context<'_>, usize) -> Result<Reply> + 'static,
    ) -> Result<LuaFunction> {
        let callback = Rc::new(Handler { name, body });
        let f = self
            .state_mut()
            .new_native_closure(callback)
            .ok_or_else(Error::memory)?;
        let handle = LuaFunction(self.roots().pin(f));
        self.state_mut().luaC_checkGC();
        Ok(handle)
    }

    /// Register a typed Rust closure. Arguments are decoded before entering
    /// user code and results are appended only after it returns.
    pub fn create_function<A: FromLuaMulti, R: IntoLuaMulti>(
        &mut self,
        f: impl Fn(&mut Context<'_>, A) -> Result<R> + 'static,
    ) -> Result<LuaFunction> {
        self.callback(None, move |cx, start| {
            let args = cx.read(start)?;
            let values = f(&mut cx.context(), args)?;
            cx.write(values).map(Reply::Return)
        })
    }

    /// A recursive call to the same mutable closure returns a Lua error
    /// instead of borrowing the closure a second time.
    pub fn create_function_mut<A: FromLuaMulti, R: IntoLuaMulti>(
        &mut self,
        f: impl FnMut(&mut Context<'_>, A) -> Result<R> + 'static,
    ) -> Result<LuaFunction> {
        let cell = RefCell::new(f);
        self.create_function(move |cx, args| {
            let mut f = cell
                .try_borrow_mut()
                .map_err(|_| Error::new(ErrorKind::Busy, "Rust callback is already running"))?;
            f(cx, args)
        })
    }

    /// A one-based argument reader and append-only writer for variable arity.
    pub fn create_raw_function(
        &mut self,
        f: impl Fn(&mut Arguments<'_>, &mut Results<'_>) -> Result<()> + 'static,
    ) -> Result<LuaFunction> {
        self.callback(None, move |cx, start| {
            cx.raw_callback(start, &f).map(Reply::Return)
        })
    }
}

impl Lua {
    pub fn create_function<A: FromLuaMulti, R: IntoLuaMulti>(
        &mut self,
        f: impl Fn(&mut Context<'_>, A) -> Result<R> + 'static,
    ) -> Result<LuaFunction> {
        self.context().create_function(f)
    }
    pub fn create_function_mut<A: FromLuaMulti, R: IntoLuaMulti>(
        &mut self,
        f: impl FnMut(&mut Context<'_>, A) -> Result<R> + 'static,
    ) -> Result<LuaFunction> {
        self.context().create_function_mut(f)
    }
    pub fn create_raw_function(
        &mut self,
        f: impl Fn(&mut Arguments<'_>, &mut Results<'_>) -> Result<()> + 'static,
    ) -> Result<LuaFunction> {
        self.context().create_raw_function(f)
    }
}
