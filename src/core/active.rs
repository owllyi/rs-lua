//! Synchronous callback reborrows. A lua_resume "from" is optional and
//! describes the Lua relationship, not the provenance of a state pointer.
use super::lstate::lua_State;
use crate::defs::lobject::TValue;
use std::cell::Cell;
use std::ptr;

struct Scope {
    prev: *const Scope,
    vm: *mut lua_State,
    state: *mut lua_State,
    identity: TValue,
    roots: *const [TValue],
}

thread_local! {
    static HEAD: Cell<*const Scope> = const { Cell::new(ptr::null()) };
}

#[cfg(any(feature = "rust-api", feature = "c-api"))]
struct Restore(*const Scope);
#[cfg(any(feature = "rust-api", feature = "c-api"))]
impl Drop for Restore {
    fn drop(&mut self) {
        HEAD.set(self.0);
    }
}

/// SAFETY: state is the current engine reborrow. The caller suspends access
/// for the duration of body. Foreign transfers must be caught inside body.
/// No reference to the state's fields is held while executing body.
#[inline]
#[cfg(any(feature = "rust-api", feature = "c-api"))]
pub(crate) unsafe fn scope<R>(
    state: *mut lua_State,
    roots: &[TValue],
    body: impl FnOnce() -> R,
) -> R {
    let node = Scope {
        prev: HEAD.get(),
        vm: unsafe { (&*state).main },
        state,
        identity: unsafe { (&*state).identity() },
        roots,
    };
    let _restore = Restore(node.prev);
    HEAD.set(&raw const node);
    body()
}

/// Address is only a lookup key. The result may be dereferenced only
/// during this synchronous operation, never stored as a Lua identity.
#[inline]
pub(crate) fn resolve(key: *mut lua_State) -> *mut lua_State {
    let mut p = HEAD.get();
    // SAFETY: scope unlinks each immutable node before its stack frame
    // expires. No user code runs in this traversal.
    while let Some(entry) = unsafe { p.as_ref() } {
        if entry.state == key {
            return entry.state;
        }
        p = entry.prev;
    }
    key
}

pub(super) fn trace(vm: *mut lua_State, mut mark: impl FnMut(TValue)) {
    let mut p = HEAD.get();
    // SAFETY: as in resolve. The borrowed root slices live at least as
    // long as their nodes. Marking does not run callbacks.
    while let Some(entry) = unsafe { p.as_ref() } {
        if entry.vm == vm {
            mark(entry.identity);
            for &v in unsafe { &*entry.roots } {
                mark(v);
            }
        }
        p = entry.prev;
    }
}
