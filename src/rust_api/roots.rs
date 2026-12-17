//! Strong handles keep values in a private set of GC roots. The public
//! registry is deliberately not used: debug.getregistry can mutate it.
use super::{Context, Error, ErrorKind, Result, TValue};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

#[derive(Default)]
pub(crate) struct Roots(RefCell<Arena>);

#[derive(Default)]
struct Arena {
    slots: Vec<Slot>,
    free: Option<usize>,
}
struct Slot {
    generation: u64,
    value: Option<TValue>,
    next: Option<usize>,
}
struct Token {
    owner: Weak<Roots>,
    index: usize,
    generation: u64,
}

impl Drop for Token {
    fn drop(&mut self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let mut arena = owner.0.borrow_mut();
        let head = arena.free;
        let slot = &mut arena.slots[self.index];
        debug_assert_eq!(slot.generation, self.generation);
        slot.value = None;
        // A retired slot can never alias a later handle, even at wraparound.
        if slot.generation != u64::MAX {
            slot.next = head;
            arena.free = Some(self.index);
        }
    }
}

#[derive(Clone)]
pub(super) struct Handle(Rc<Token>);

impl Roots {
    pub(crate) fn trace(&self, mut mark: impl FnMut(TValue)) {
        // Marking only queues objects. No destructor or callback runs here.
        for slot in &self.0.borrow().slots {
            if let Some(v) = slot.value {
                mark(v)
            }
        }
    }

    pub(super) fn pin(self: &Rc<Self>, value: TValue) -> Handle {
        Handle(Rc::new(self.token(value)))
    }

    /// A temporary root lives on the Rust stack and uses an ordinary slot.
    /// Drop releases it on normal return and during panic unwinding.
    pub(super) fn scoped<R>(self: &Rc<Self>, value: TValue, read: impl FnOnce() -> R) -> R {
        let _token = self.token(value);
        read()
    }

    fn token(self: &Rc<Self>, value: TValue) -> Token {
        let mut arena = self.0.borrow_mut();
        let index = match arena.free {
            None => {
                let index = arena.slots.len();
                arena.slots.push(Slot {
                    generation: 0,
                    value: None,
                    next: None,
                });
                index
            }
            Some(i) => {
                arena.free = arena.slots[i].next.take();
                i
            }
        };
        let slot = &mut arena.slots[index];
        slot.generation += 1;
        slot.value = Some(value);
        Token {
            owner: Rc::downgrade(self),
            index,
            generation: slot.generation,
        }
    }
}

impl Handle {
    #[inline]
    pub(super) fn get(&self, cx: &Context<'_>) -> Result<TValue> {
        let token = &self.0;
        let expired = || Error::new(ErrorKind::Expired, "expired Lua handle");
        // An outstanding Weak keeps the allocation address reserved even
        // after its value has been dropped. A matching *live* owner therefore
        // proves the VM identity without acquiring an extra strong reference.
        let owner = cx.roots();
        if token.owner.as_ptr() != Rc::as_ptr(owner) {
            if token.owner.strong_count() == 0 {
                return Err(expired());
            }
            return Err(Error::new(
                ErrorKind::ForeignVm,
                "handle belongs to a different Lua VM",
            ));
        }
        let arena = owner.0.borrow();
        let slot = arena.slots.get(token.index).ok_or_else(expired)?;
        if slot.generation != token.generation {
            return Err(expired());
        }
        slot.value.ok_or_else(expired)
    }
}

impl std::fmt::Debug for Handle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("root")
            .field(&self.0.index)
            .field(&self.0.generation)
            .finish()
    }
}

/// A weak reference to a Rust handle. It never keeps a Lua object or VM alive.
/// Once the last clone of the original handle drops, upgrading returns None
/// even if Lua still has a separate reference to the same object.
pub struct WeakHandle<T> {
    token: Weak<Token>,
    wrap: fn(Handle) -> T,
}

impl<T> Clone for WeakHandle<T> {
    fn clone(&self) -> Self {
        Self {
            token: self.token.clone(),
            wrap: self.wrap,
        }
    }
}
impl<T> WeakHandle<T> {
    pub fn upgrade(&self) -> Option<T> {
        let token = self.token.upgrade()?;
        token.owner.upgrade()?;
        Some((self.wrap)(Handle(token)))
    }
}

macro_rules! handles {
    ($($kind:ident),*) => {$(
        #[derive(Debug, Clone)]
        pub struct $kind(pub(super) Handle);
        impl $kind {
            pub fn downgrade(&self) -> WeakHandle<Self> {
                WeakHandle {token:Rc::downgrade(&self.0.0), wrap:Self}
            }
            /// Compare Lua object identity after checking the owner of both handles.
            pub fn same(&self, vm: &mut impl super::AsContext, other: &Self) -> Result<bool> {
                let cx = vm.context();
                Ok(self.0.get(&cx)?.raw_equal(other.0.get(&cx)?))
            }
        }
    )*}
}
handles!(LuaTable, LuaFunction, LuaThread, LuaUserData, LightUserData);
