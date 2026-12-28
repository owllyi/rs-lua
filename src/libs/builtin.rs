//! Keep public function identities intact for lua_tocfunction and equality.
//! Only explicitly audited, synchronous bodies may bypass the C guard.
use crate::{core::lstate::lua_State, ffi::lua::lua_CFunction};
use std::{ffi::c_int, sync::OnceLock};

pub(super) type Body = unsafe fn(*mut lua_State) -> Result<c_int, c_int>;
pub(super) type Entry = (lua_CFunction, Body);

// Fixed storage avoids allocating during a callback or under memory pressure.
// Addresses are lookup keys only. Never reconstruct a pointer from a key.
pub(crate) fn resolve(f: lua_CFunction) -> Option<Body> {
    use super::{lbaselib, lmathlib, lstrlib, ltablib, lutf8lib};
    const N: usize = lmathlib::BODIES.len()
        + lutf8lib::COUNT
        + lstrlib::BODIES.len()
        + ltablib::COUNT
        + lbaselib::BODIES.len();
    // Keep at least half the slots empty, including one terminating slot
    // for unknown foreign functions. Ignore low alignment bits for indexing
    // only. Compare the full address before selecting any Rust body.
    const SIZE: usize = (2 * N).next_power_of_two();
    fn index(f: lua_CFunction) -> usize {
        ((f as usize >> 4) ^ (f as usize >> 12)) & (SIZE - 1)
    }
    static TABLE: OnceLock<[Option<Entry>; SIZE]> = OnceLock::new();
    let rows = TABLE.get_or_init(|| {
        let utf8 = lutf8lib::bodies();
        let table = ltablib::bodies();

        let entries = lmathlib::BODIES
            .iter()
            .chain(&utf8)
            .chain(lstrlib::BODIES)
            .chain(&table)
            .chain(lbaselib::BODIES);
        let mut rows = [None; SIZE];
        for &entry in entries {
            let mut i = index(entry.0);
            while rows[i].is_some() {
                i = (i + 1) & (SIZE - 1);
            }
            rows[i] = Some(entry);
        }
        rows
    });
    let mut i = index(f);
    while let Some((wrapper, body)) = rows[i] {
        if std::ptr::fn_addr_eq(wrapper, f) {
            return Some(body);
        }
        i = (i + 1) & (SIZE - 1);
    }
    None
}
