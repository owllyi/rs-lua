//! Cooperative Rust continuations. The suspended value owns a 'static
//! closure. No future, borrowed VM stack or native stack frame is retained.
use super::*;

pub(crate) type Continuation = Box<dyn NextStep>;

// Taking ownership enforces one active invocation at a time. Repeated
// steps move the same box back into the suspended thread after each yield.
pub(crate) trait NextStep {
    fn resume(self: Box<Self>, cx: &mut Context<'_>, start: usize) -> Result<Reply>;
}

struct Once<F>(F);

impl<F: FnOnce(&mut Context<'_>, usize) -> Result<Reply>> NextStep for Once<F> {
    fn resume(self: Box<Self>, cx: &mut Context<'_>, start: usize) -> Result<Reply> {
        (self.0)(cx, start)
    }
}

struct Repeated<F>(F);

impl<F: FnMut(&mut Context<'_>, usize) -> Result<Resume<usize>> + 'static> NextStep
    for Repeated<F>
{
    fn resume(mut self: Box<Self>, cx: &mut Context<'_>, start: usize) -> Result<Reply> {
        Ok(match (self.0)(cx, start)? {
            Resume::Yielded(n) => Reply::Yield(n, self),
            Resume::Returned(n) => Reply::Return(n),
        })
    }
}

/// Internal result of writing values to the current activation.
pub(crate) enum Reply {
    Return(usize),
    Yield(usize, Continuation),
}

enum Action<Y, R> {
    Yield(Y, Continuation),
    Done(R),
}

/// One step of a resumable callback. Y and R are the values produced on
/// suspension and on completion. The next step chooses its own input type.
#[must_use]
pub struct Step<Y, R = Y>(Action<Y, R>);

impl<Y: IntoLuaMulti, R: IntoLuaMulti> Step<Y, R> {
    /// Return to the Lua caller and finish this invocation.
    pub fn done(values: R) -> Self {
        Self(Action::Done(values))
    }

    /// Return values to the resumer, saving only an owned, single-use
    /// continuation. The next resume decodes just the new arguments.
    ///
    /// A saved closure cannot borrow the current callback's stack.
    /// ```compile_fail
    /// use rs_lua::rust_api::Step;
    /// let x = String::from("temporary");
    /// let step: Step<i64> = Step::yield_with(1, |_, (): ()| {
    ///     Ok(Step::done(x.len() as i64))
    /// });
    /// ```
    pub fn yield_with<A: FromLuaMulti>(
        values: Y,
        next: impl FnOnce(&mut Context<'_>, A) -> Result<Self> + 'static,
    ) -> Self {
        let resume = Once(move |cx: &mut Context<'_>, start| {
            let args = cx.read(start)?;
            let step = next(&mut cx.context(), args)?;
            step.write(cx)
        });
        Self(Action::Yield(values, Box::new(resume)))
    }

    /// Keep the same state for many suspensions with one boxed closure.
    /// Only the initial call creates the box. Each resume decodes a new A.
    /// Return `Resume::Returned` to finish or `Resume::Yielded` to wait again.
    pub fn yield_with_mut<A: FromLuaMulti>(
        values: Y,
        mut next: impl FnMut(&mut Context<'_>, A) -> Result<Resume<Y, R>> + 'static,
    ) -> Self {
        let resume = Repeated(move |cx: &mut Context<'_>, start| {
            let args = cx.read(start)?;
            match next(&mut cx.context(), args)? {
                Resume::Yielded(values) => cx.write(values).map(Resume::Yielded),
                Resume::Returned(values) => cx.write(values).map(Resume::Returned),
            }
        });
        Self(Action::Yield(values, Box::new(resume)))
    }

    pub(super) fn write(self, cx: &mut Context<'_>) -> Result<Reply> {
        match self.0 {
            Action::Done(values) => cx.write(values).map(Reply::Return),
            Action::Yield(values, next) => {
                // Check before converting results. A rejected suspension
                // should not run a user-defined output conversion.
                if !crate::core::lresume::yieldable(cx.state()) {
                    let message = if cx.state().main_thread() == cx.ptr.as_ptr() {
                        "attempt to yield from outside a coroutine"
                    } else {
                        "attempt to yield across a C-call boundary"
                    };
                    return Err(Error::runtime(message));
                }
                Ok(Reply::Yield(cx.write(values)?, next))
            }
        }
    }
}

impl Context<'_> {
    /// Create a callback that can suspend and resume through owned steps.
    /// Each invocation has an independent continuation.
    pub fn create_resumable<A: FromLuaMulti, Y: IntoLuaMulti, R: IntoLuaMulti>(
        &mut self,
        f: impl Fn(&mut Context<'_>, A) -> Result<Step<Y, R>> + 'static,
    ) -> Result<LuaFunction> {
        self.callback(None, move |cx, start| {
            let args = cx.read(start)?;
            let step = f(&mut cx.context(), args)?;
            step.write(cx)
        })
    }
}

impl Lua {
    /// The yielding counterpart of [Lua::create_function]. Use a coroutine
    /// to invoke it. A synchronous call may finish but cannot suspend.
    ///
    /// ```
    /// use rs_lua::rust_api::{Lua, Resume, Result, Step};
    /// # fn main() -> Result<()> {
    /// let mut lua = Lua::new()?;
    /// let ask = lua.create_resumable(|_, x: i64| {
    ///     Ok(Step::yield_with(x, move |_, y: i64| Ok(Step::done(x + y))))
    /// })?;
    /// let task = ask.thread(&mut lua)?;
    /// assert_eq!(task.resume::<i64>(&mut lua, 40)?, Resume::Yielded(40));
    /// assert_eq!(task.resume::<i64>(&mut lua, 2)?, Resume::Returned(42));
    /// # Ok(())
    /// # }
    /// ```
    pub fn create_resumable<A: FromLuaMulti, Y: IntoLuaMulti, R: IntoLuaMulti>(
        &mut self,
        f: impl Fn(&mut Context<'_>, A) -> Result<Step<Y, R>> + 'static,
    ) -> Result<LuaFunction> {
        self.context().create_resumable(f)
    }
}
