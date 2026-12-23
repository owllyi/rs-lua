//! Stackless Lua suspension. Resume arguments and results are transferred
//! between two rooted VM stacks, never kept in a suspended Rust frame.
use super::*;
use crate::core::{
    lresume::{close_thread, resume_native},
    lstate::move_values,
    lstate::new_thread,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ThreadStatus {
    New,
    Suspended,
    Running,
    Normal,
    Dead,
    Error,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Resume<Y, R = Y> {
    Yielded(Y),
    Returned(R),
}

impl Context<'_> {
    pub fn current_thread(&self) -> LuaThread {
        LuaThread(self.roots().pin(self.state().identity()))
    }
    pub fn create_thread(&mut self, function: &LuaFunction) -> Result<LuaThread> {
        let _frame = self.frame();
        let f = function.0.get(self)?;
        self.reserve(1)?;
        // SAFETY: new_thread appends the new child on success or an error
        // on failure. The new child's initialized stack has room for f.
        let child = unsafe { new_thread(self.ptr.as_ptr()) };
        if child.is_null() {
            return Err(Error::memory());
        }
        unsafe { (*child).push(f) };
        let raw = self.state().slot(self.state().top - 1);
        Ok(LuaThread(self.roots().pin(raw)))
    }
}
impl Lua {
    pub fn current_thread(&mut self) -> LuaThread {
        self.context().current_thread()
    }
    pub fn create_thread(&mut self, function: &LuaFunction) -> Result<LuaThread> {
        self.context().create_thread(function)
    }
}

impl LuaFunction {
    pub fn thread(&self, vm: &mut impl AsContext) -> Result<LuaThread> {
        vm.context().create_thread(self)
    }
}

impl LuaThread {
    fn checked(&self, cx: &Context<'_>) -> Result<*mut lua_State> {
        self.0
            .get(cx)?
            .as_thread()
            .map(|t| {
                if t == cx.ptr.as_ptr() {
                    cx.ptr.as_ptr()
                } else {
                    crate::core::active::resolve(t)
                }
            })
            .ok_or_else(|| Error::conversion("thread required"))
    }
    fn inspect(&self, cx: &Context<'_>) -> Result<(*mut lua_State, ThreadStatus)> {
        let child = self.checked(cx)?;
        // SAFETY: ownership was checked and the handle pins the entire
        // coroutine. This borrow ends before stack growth or reentry.
        let t = unsafe { &*child };
        Ok((child, Self::classify(t, cx)))
    }
    #[inline]
    fn classify(t: &lua_State, cx: &Context<'_>) -> ThreadStatus {
        if std::ptr::eq(t, cx.ptr.as_ptr()) {
            ThreadStatus::Running
        } else if t.status == LUA_YIELD {
            ThreadStatus::Suspended
        } else if t.status != LUA_OK {
            ThreadStatus::Error
        } else if t.depth != 0 || std::ptr::eq(t.main, t) || !t.caller.is_null() {
            ThreadStatus::Normal
        } else if t.top > t.base {
            ThreadStatus::New
        } else {
            ThreadStatus::Dead
        }
    }
    pub fn status(&self, vm: &mut impl AsContext) -> Result<ThreadStatus> {
        self.inspect(&vm.context()).map(|(_, status)| status)
    }
    #[inline]
    fn resumable(status: ThreadStatus) -> Result<()> {
        match status {
            ThreadStatus::New | ThreadStatus::Suspended => Ok(()),
            ThreadStatus::Dead | ThreadStatus::Error => Err(Error::new(
                ErrorKind::Closed,
                "cannot resume dead coroutine",
            )),
            _ => Err(Error::new(
                ErrorKind::Busy,
                "cannot resume running coroutine",
            )),
        }
    }
    /// Transfer values to the coroutine and run until it returns or yields.
    /// A result conversion failure consumes the result, not the next resume.
    pub fn resume<R: FromLuaMulti>(
        &self,
        vm: &mut impl AsContext,
        args: impl IntoLuaMulti,
    ) -> Result<Resume<R>> {
        let mut cx = vm.context();
        let (child, status) = self.inspect(&cx)?;
        Self::resumable(status)?;
        let frame = cx.frame();
        let count = cx.write(args)?;
        let parent = cx.ptr.as_ptr();
        let saved;
        // SAFETY: self keeps the nonmoving child rooted on this VM. Argument
        // conversions can run arbitrary Lua, including closing or completing
        // the child. Re-read the state without retaining a borrow across them.
        // The source segment contains count arguments above the saved top.
        unsafe {
            let t = &mut *child;
            Self::resumable(Self::classify(t, &cx))?;
            saved = t.top;
            if !t.reserve_results(count + 1) {
                return Err(if t.top + count + 1 > crate::core::lstate::LUAI_MAXSTACK {
                    Error::new(ErrorKind::Stack, "too many coroutine arguments")
                } else {
                    Error::memory()
                });
            }
            move_values(parent, child, count as i32);
        }
        let mut results = 0;
        // SAFETY: no borrowed slots survive the resume. The caller chain
        // retains the parent until control returns.
        let status = unsafe { resume_native(child, parent, count as i32, &mut results) };
        if !matches!(status, LUA_OK | LUA_YIELD) {
            // An actual resume error must remain available to __close.
            // A preflight failure only added a diagnostic to a suspended VM.
            let t = unsafe { &mut *child };
            let error = cx.failure(status, t.stack_value(-1).unwrap_or(TValue::NIL));
            if t.status != status {
                t.top = saved;
            }
            return Err(error);
        }
        let n = results as usize;
        if let Err(e) = cx.reserve(n) {
            // SAFETY: resume produced exactly n values in this segment.
            unsafe {
                (*child).top -= n;
            }
            return Err(e);
        }
        // SAFETY: the parent has just reserved n slots. Move before decoding,
        // because custom conversions may reenter or close the child.
        unsafe {
            move_values(child, parent, results);
        }
        let values = cx.read(frame.top)?;
        Ok(if status == LUA_YIELD {
            Resume::Yielded(values)
        } else {
            Resume::Returned(values)
        })
    }
    /// Close a suspended or failed coroutine, running its pending __close
    /// methods. On failure the Lua error object is retained in the error.
    pub fn close(&self, vm: &mut impl AsContext) -> Result<()> {
        let cx = vm.context();
        let (child, status) = self.inspect(&cx)?;
        match status {
            ThreadStatus::Running | ThreadStatus::Normal => {
                return Err(Error::new(
                    ErrorKind::Busy,
                    "cannot close running coroutine",
                ));
            }
            ThreadStatus::Dead => return Ok(()),
            _ => {}
        }
        // SAFETY: checked, nonrunning thread. No borrow of either Lua
        // state crosses a potentially reentrant __close handler.
        let rc = unsafe { close_thread(child, cx.ptr.as_ptr()) };
        if rc == LUA_OK {
            return Ok(());
        }
        let t = unsafe { &mut *child };
        let err = cx.failure(rc, t.stack_value(-1).unwrap_or(TValue::NIL));
        t.top = t.base;
        Err(err)
    }
    pub fn cancel(&self, vm: &mut impl AsContext) -> Result<()> {
        self.close(vm)
    }
}
