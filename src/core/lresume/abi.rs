// Called synchronously by protect.c, while all referenced guards are live.
// No non-local transfer takes place until these functions have returned.
use super::*;

#[unsafe(no_mangle)]
unsafe extern "C" fn rs_main_thread(l: *mut lua_State) -> *mut lua_State {
    unsafe { (*(*l).global).mainthread }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_has_protection(l: *mut lua_State) -> i32 {
    unsafe { i32::from(!(*l).error_boundary.is_null()) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_resumed_by(l: *mut lua_State, parent: *mut lua_State) -> i32 {
    unsafe {
        let mut b = (*l).error_boundary.cast::<Boundary>();
        while !b.is_null() {
            if !(*b).from.is_null() {
                return i32::from((*b).from == parent);
            }
            b = (*b).prior;
        }
        0
    }
}
#[cfg(feature = "rust-api")]
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_native_receiver(l: *mut lua_State, main: *mut lua_State) -> i32 {
    unsafe { i32::from((*l).native.receiver && rs_main_thread(l) == main) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rs_copy_failure(
    l: *mut lua_State,
    receiver: *mut lua_State,
    relay: *mut i32,
    reader: i32,
) -> i32 {
    unsafe {
        *relay = FORWARD;
        if (*l).global != (*receiver).global || (*l).top_index() <= 1 {
            return LUA_ERRRUN;
        }
        // reset pins the final error above the base frame. The receiver
        // has EXTRA_STACK space for the error even during stack overflow.
        let value = (*(*l).top.ptr.sub(1)).get();
        (*receiver).push(value);
        let status = i32::from((*l).status).max(LUA_ERRRUN);
        // luaD_throw transfers the final object, not a new luaG_errormsg.
        // Only touch the receiver's live synchronous boundary.
        let b = (*receiver).error_boundary.cast::<Boundary>();
        // A reader returns status to lua_load locally. Do not suppress a
        // later error from its caller in the enclosing protected call.
        if reader == 0 && status == LUA_ERRRUN && !b.is_null() {
            (*b).received_error = true;
        }
        status
    }
}

// lapi.c lua_error compares the interned string by identity, even when
// the error is raised by a reader or before any protected call.
#[unsafe(no_mangle)]
unsafe extern "C" fn rs_error_status(l: *const lua_State) -> i32 {
    unsafe { (*l).error_status() }
}
