// Synchronous host entries belong to one Lua universe, independently of
// the optional 'from' argument of lua_resume. No TLS or state forwarding.
use super::lstate::{SharedState, lua_State};
use crate::defs::lobject::TValue;

pub(super) struct Entry {
    previous: *const Entry,
    thread: *mut lua_State,
    roots: *const [TValue],
}

struct Unlink {
    global: *mut SharedState,
    previous: *const Entry,
}
impl Drop for Unlink {
    fn drop(&mut self) {
        // SAFETY: scope owns the top link until all nested scopes return.
        unsafe { (*self.global).active = self.previous }
    }
}

/// The VM must outlive f. A callback must catch C jumps inside its C
/// boundary. Suspension transfers all persistent values to VM storage
/// before returning, and never stores an Entry pointer in a continuation.
pub(crate) unsafe fn scope<T>(
    thread: *mut lua_State,
    roots: &[TValue],
    f: impl FnOnce() -> T,
) -> T {
    unsafe {
        let global = (*thread).global;
        let previous = (*global).active;
        let entry = Entry {
            previous,
            thread,
            roots,
        };
        (*global).active = &raw const entry;
        let guard = Unlink { global, previous };
        let result = f();
        drop(guard);
        result
    }
}

/// GC only. visit may enqueue objects but must not run user code.
pub(super) unsafe fn trace(g: *mut SharedState, mut visit: impl FnMut(*mut lua_State, &[TValue])) {
    unsafe {
        let mut cursor = (*g).active;
        while !cursor.is_null() {
            visit((*cursor).thread, &*(*cursor).roots);
            cursor = (*cursor).previous;
        }
    }
}
