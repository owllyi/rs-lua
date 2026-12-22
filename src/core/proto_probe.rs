//! Test-only access to the prototype rooted by argument 1.
use super::{lfunc::RuntimeProto, lstate::lua_State};

fn prototype(s: &lua_State) -> Option<&RuntimeProto> {
    let f = s.value(1)?.lua_closure()?;
    // SAFETY: the closure and its immutable prototype are rooted for the
    // duration of this borrow. No callback or allocation occurs here.
    unsafe { Some(&*(*f).prototype) }
}

#[cfg_attr(any(feature = "c-api", not(feature = "rust-api")), unsafe(no_mangle))]
unsafe extern "C" fn rs_test_constant(l: *mut lua_State, index: i32) -> i32 {
    let l = crate::core::active::resolve(l);
    // SAFETY: the test host calls this on its live state with a spare slot.
    let s = unsafe { &mut *l };
    let Some(p) = prototype(s) else { return -1 };
    if index < 0 {
        return p.constants.len() as i32;
    }
    let Some(value) = p.constants.get(index as usize).copied() else {
        return -1;
    };
    s.push(value);
    1
}

#[cfg_attr(any(feature = "c-api", not(feature = "rust-api")), unsafe(no_mangle))]
unsafe extern "C" fn rs_test_absline(l: *const lua_State, index: i32) -> i64 {
    // SAFETY: the test host retains the inspected function at index 1.
    let Some(p) = prototype(unsafe { &*l }) else {
        return -1;
    };
    if p.abs.is_empty() {
        return -1;
    }
    if index < 0 {
        return p.abs.len() as i64 * 2;
    }
    let i = index as usize;
    let Some(pair) = p.abs.get(i / 2) else {
        return -1;
    };
    let offset = (i % 2) * 4;
    i64::from(u32::from_le_bytes(
        pair[offset..offset + 4].try_into().unwrap(),
    ))
}
