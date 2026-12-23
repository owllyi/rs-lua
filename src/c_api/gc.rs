use crate::core::{GcRequest::*, lstate::lua_State};
use std::ffi::c_int;

#[unsafe(no_mangle)]
unsafe extern "C" fn lua_gc(l: *mut lua_State, what: c_int, mut args: ...) -> c_int {
    // A blocked collector rejects the request before any variadic read.
    if unsafe { lua_State::gc_blocked(l) } {
        return -1;
    }
    let request = match what {
        0 => Stop,
        1 => Restart,
        2 => Collect,
        3 => Kilobytes,
        4 => Remainder,
        // SAFETY: LUA_GCSTEP takes size_t and LUA_GCPARAM takes two C ints.
        5 => Step(unsafe { args.next_arg::<usize>() }),
        6 => IsRunning,
        7 => Generational,
        8 => Incremental,
        9 => unsafe { Param(args.next_arg::<c_int>(), args.next_arg::<c_int>()) },
        _ => return -1,
    };
    unsafe { lua_State::gc_control(l, request) }
}
