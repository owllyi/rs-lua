//! Lua 5.5 table library. Reads, writes, comparisons and lengths use the
//! VM operations so proxies and ordinary tables observe the same order.
use crate::{
    core::{
        lapi::{number_string, type_name},
        lstate::lua_State,
        ltm::{
            TM_INDEX, TM_LEN, TM_NEWINDEX, luaT_callTM, luaV_equalobj, luaV_get, luaV_objlen,
            luaV_order, luaV_set,
        },
        lvm::runtime::memory,
    },
    defs::lobject::TValue,
    ffi::lua::*,
    libs::lcheck::error,
};
use std::{ffi::c_int, hash::BuildHasher};

type Lua<T> = Result<T, c_int>;
const READ: u8 = 1;
const WRITE: u8 = 2;
const LENGTH: u8 = 4;
const INVALID_ORDER: &[u8] = b"invalid order function for sorting";

/// A library invocation may call back into Lua. Only keep the state pointer
/// across callbacks, and root live elements (including sort pivots) on the
/// Lua stack. Never retain a stack slot address or a borrow of the state.
struct Call(*mut lua_State);

impl Call {
    fn state(&mut self) -> &mut lua_State {
        // Constructed only by the C entries below, for the duration of a call.
        unsafe { &mut *self.0 }
    }

    fn arg(&self, index: c_int) -> TValue {
        unsafe { (*self.0).stack_value(index) }.unwrap_or(TValue::NIL)
    }

    #[cold]
    fn arg_error(&mut self, index: c_int, reason: &str) -> c_int {
        unsafe { super::lcheck::arg_error(self.0, index, reason.as_bytes()) }
    }

    #[cold]
    fn type_error(&mut self, index: c_int, expected: &str) -> c_int {
        unsafe { super::lcheck::type_error(self.0, index, expected.as_bytes()) }
    }

    fn integer(&mut self, index: c_int) -> Lua<i64> {
        let v = self.arg(index);
        if let Some(i) = v.to_integer() {
            Ok(i)
        } else if v.numeric().is_some() {
            Err(self.arg_error(index, "number has no integer representation"))
        } else {
            Err(self.type_error(index, "number"))
        }
    }

    fn optional(&mut self, index: c_int, default: i64) -> Lua<i64> {
        if self.arg(index).tt == LUA_TNIL {
            Ok(default)
        } else {
            self.integer(index)
        }
    }

    fn check_table(&mut self, index: c_int, ops: u8) -> Lua<TValue> {
        let s = self.state();
        if let Some(v) = s.stack_value(index)
            && (v.table().is_some()
                || ((ops & READ == 0 || s.luaT_gettmbyobj(v, TM_INDEX).is_some())
                    && (ops & WRITE == 0 || s.luaT_gettmbyobj(v, TM_NEWINDEX).is_some())
                    && (ops & LENGTH == 0
                        || v.string().is_some()
                        || s.luaT_gettmbyobj(v, TM_LEN).is_some())))
        {
            return Ok(v);
        }
        Err(self.type_error(index, "table"))
    }

    fn length(&mut self, ops: u8) -> Lua<i64> {
        let target = self.check_table(1, ops | LENGTH)?;
        let len = unsafe { luaV_objlen(self.0, target) }?;
        len.to_integer()
            .ok_or_else(|| error(self.state(), b"object length is not an integer"))
    }

    fn get(&mut self, key: i64) -> Lua<()> {
        let v = unsafe { luaV_get(self.0, self.arg(1), TValue::integer(key)) }?;
        self.state().push(v);
        Ok(())
    }

    fn put(&mut self, dest: c_int, key: i64) -> Lua<()> {
        unsafe { luaV_set(self.0, self.arg(dest), TValue::integer(key), self.arg(-1)) }?;
        self.state().pop_slots(1);
        Ok(())
    }

    fn create(&mut self) -> Lua<c_int> {
        let array = self.integer(1)?;
        let hash = self.optional(2, 0)?;
        for (arg, size) in [(1, array), (2, hash)] {
            if !(0..=i64::from(c_int::MAX)).contains(&size) {
                return Err(self.arg_error(arg, "out of range"));
            }
        }
        // Lua rounds the hash size up to a power of two that fits a signed int.
        if hash > (1 << (c_int::BITS - 2)) {
            return Err(error(self.state(), b"table overflow"));
        }
        let s = self.state();
        s.push_table(array as usize, hash as usize)
            .ok_or_else(|| memory(s))?;
        s.luaC_checkGC();
        Ok(1)
    }

    fn shift(&mut self, pos: i64, end: i64, right: bool) -> bool {
        let Some(t) = self.arg(1).table() else {
            return false;
        };
        let alloc = self.state().allocator();
        // SAFETY: argument 1 roots the table. No allocation or callback
        // is possible while the table is borrowed.
        unsafe { (*t).shift_plain(alloc, pos, end, right) }
    }

    fn insert(&mut self) -> Lua<c_int> {
        let end = self.length(READ | WRITE)?.wrapping_add(1);
        let s = self.state();
        let pos = match s.top_index() - s.base_index() {
            2 => end,
            3 => {
                let pos = self.integer(2)?;
                if (pos as u64).wrapping_sub(1) >= end as u64 {
                    return Err(self.arg_error(2, "position out of bounds"));
                }
                if pos < end && !self.shift(pos, end, true) {
                    let mut i = end;
                    while i > pos {
                        self.get(i - 1)?;
                        self.put(1, i)?;
                        i -= 1;
                    }
                }
                pos
            }
            _ => return Err(error(s, b"wrong number of arguments to 'insert'")),
        };
        self.put(1, pos)?;
        Ok(0)
    }

    fn remove(&mut self) -> Lua<c_int> {
        let size = self.length(READ | WRITE)?;
        let mut pos = self.optional(2, size)?;
        if pos != size && (pos as u64).wrapping_sub(1) > size as u64 {
            return Err(self.arg_error(2, "position out of bounds"));
        }
        self.get(pos)?; // keep the removed value rooted while shifting
        if pos < size && self.shift(pos, size, false) {
            pos = size;
        }
        while pos < size {
            self.get(pos + 1)?;
            self.put(1, pos)?;
            pos += 1;
        }
        self.state().push(TValue::NIL);
        self.put(1, pos)?;
        Ok(1)
    }

    fn move_range(&mut self) -> Lua<c_int> {
        let first = self.integer(2)?;
        let last = self.integer(3)?;
        let to = self.integer(4)?;
        let dest = if self.arg(5).tt == LUA_TNIL { 1 } else { 5 };
        let src = self.check_table(1, READ)?;
        let dst = self.check_table(dest, WRITE)?;
        if last >= first {
            let n = last
                .checked_sub(first)
                .and_then(|v| v.checked_add(1))
                .ok_or_else(|| self.arg_error(3, "too many elements to move"))?;
            if to.checked_add(n - 1).is_none() {
                return Err(self.arg_error(4, "destination wrap around"));
            }
            if let (Some(a), Some(b)) = (src.table(), dst.table())
                && a != b
            {
                let alloc = self.state().allocator();
                // SAFETY: both are distinct rooted table arguments. The guarded
                // array loop never resizes, allocates, or calls Lua or the host.
                if unsafe { (*b).copy_plain_range(alloc, &*a, first, last, to) } {
                    self.state().push(dst);
                    return Ok(1);
                }
            }
            // Explicit destinations can compare equal through __eq. Lua
            // asks only if the intervals would otherwise overlap.
            let backwards = to > first
                && to <= last
                && (dest == 1 || unsafe { luaV_equalobj(self.0, src, dst) }?);
            for i in 0..n {
                let offset = if backwards { n - 1 - i } else { i };
                self.get(first + offset)?;
                self.put(dest, to + offset)?;
            }
        }
        self.state().push(dst);
        Ok(1)
    }

    fn pack(&mut self) -> Lua<c_int> {
        let s = self.state();
        let n = s.top_index() - s.base_index();
        // ltablib.c tpack uses the API table constructor, then inserts
        // the table before the arguments and consumes them from the top.
        s.push_table(n, 1).ok_or_else(|| memory(s))?;
        s.luaC_checkGC();
        let table = s.slot(s.top_index() - 1);
        for i in (s.base_index()..s.top_index() - 1).rev() {
            s.put(i + 1, s.slot(i));
        }
        s.put(s.base_index(), table);
        for i in (1..=n).rev() {
            self.put(1, i as i64)?;
        }
        let s = self.state();
        s.push(TValue::integer(n as i64));
        let key = s.api_string(b"n").ok_or_else(|| memory(s))?;
        // SAFETY: both operands are rooted. No stack borrow crosses the
        // assignment, which uses the library's ordinary setfield path.
        unsafe { luaV_set(self.0, self.arg(1), key, self.arg(-1))? };
        self.state().pop_slots(1);
        Ok(1)
    }

    fn unpack(&mut self) -> Lua<c_int> {
        let len = self.length(READ)?;
        let first = self.optional(2, 1)?;
        let last = self.optional(3, len)?;
        if first > last {
            return Ok(0);
        }
        let diff = last.abs_diff(first);
        if diff >= c_int::MAX as u64 || !self.state().api_reserve(diff as usize + 1) {
            return Err(error(self.state(), b"too many results to unpack"));
        }
        for i in first..=last {
            self.get(i)?;
        }
        Ok(diff as c_int + 1)
    }

    fn concat_string(&mut self, index: c_int) -> Lua<bool> {
        let value = self.arg(index);
        if matches!(value.tt, LUA_TNUMBER | LUA_VNUMFLT) {
            let s = self.state();
            number_string(s, index, value).ok_or_else(|| memory(s))?;
            return Ok(true);
        }
        Ok(value.string().is_some())
    }

    fn concat(&mut self) -> Lua<c_int> {
        let len = self.length(READ)?;
        // luaL_optlstring converts the separator in place before __index.
        let separator = self.arg(2).tt != LUA_TNIL;
        if separator && !self.concat_string(2)? {
            return Err(self.type_error(2, "string"));
        }
        let first = self.optional(3, 1)?;
        let last = self.optional(4, len)?;
        let l = self.0;
        let fill = |buf: &mut super::lbuffer::Buffer| {
            for i in first..=last {
                self.get(i)?;
                if !self.concat_string(-1)? {
                    let ty = type_name((self.arg(-1).tt & 15).into()).to_string_lossy();
                    let msg = format!("invalid value ({ty}) at index {i} in table for 'concat'");
                    return Err(error(self.state(), msg.as_bytes()));
                }
                // As in luaL_addvalue, keep the element above the buffer
                // during box creation, including any emergency collection.
                buf.append_slot(-1)?;
                self.state().pop_slots(1);
                if i != last && separator {
                    buf.append_slot(2)?;
                }
            }
            Ok(())
        };
        unsafe { super::lbuffer::with_buffer(l, fill) }?;
        Ok(1)
    }
}

impl Call {
    fn less(&mut self, a: c_int, b: c_int) -> Lua<bool> {
        let (x, y, f) = (self.arg(a), self.arg(b), self.arg(2));
        if f.tt == LUA_TNIL {
            unsafe { luaV_order(self.0, x, y, false) }
        } else {
            // Use the VM's protected callback path for Lua and C closures.
            unsafe { luaT_callTM(self.0, f, &[x, y], true) }.map(TValue::truth)
        }
    }

    fn set_pair(&mut self, i: i64, j: i64) -> Lua<()> {
        self.put(1, i)?;
        self.put(1, j)
    }

    /// The pivot stays on the stack through each comparison. The left
    /// and right sentinels were ordered before we entered this loop.
    fn partition(&mut self, lo: i64, hi: i64) -> Lua<i64> {
        let mut i = lo;
        let mut j = hi - 1;
        loop {
            loop {
                i += 1;
                self.get(i)?;
                if !self.less(-1, -2)? {
                    break;
                }
                if i == hi - 1 {
                    return Err(error(self.state(), INVALID_ORDER));
                }
                self.state().pop_slots(1);
            }
            loop {
                j -= 1;
                self.get(j)?;
                if !self.less(-3, -1)? {
                    break;
                }
                if j < i {
                    return Err(error(self.state(), INVALID_ORDER));
                }
                self.state().pop_slots(1);
            }
            if j < i {
                self.state().pop_slots(1);
                self.set_pair(hi - 1, i)?;
                return Ok(i);
            }
            self.set_pair(i, j)?;
        }
    }

    /// Match Lua's median-of-three comparison and write order. Recurse
    /// into the shorter side only, keeping the Rust stack logarithmic.
    fn quicksort(&mut self, mut lo: i64, mut hi: i64, mut random: u32) -> Lua<()> {
        while lo < hi {
            self.get(lo)?;
            self.get(hi)?;
            if self.less(-1, -2)? {
                self.set_pair(lo, hi)?;
            } else {
                self.state().pop_slots(2);
            }
            if hi - lo == 1 {
                return Ok(());
            }
            let mid = if hi - lo < 100 || random == 0 {
                (lo + hi) / 2
            } else {
                let quarter = (hi - lo) / 4;
                lo + quarter + (i64::from(random) ^ lo ^ hi) % (quarter * 2)
            };
            self.get(mid)?;
            self.get(lo)?;
            if self.less(-2, -1)? {
                self.set_pair(mid, lo)?;
            } else {
                self.state().pop_slots(1);
                self.get(hi)?;
                if self.less(-1, -2)? {
                    self.set_pair(mid, hi)?;
                } else {
                    self.state().pop_slots(2);
                }
            }
            if hi - lo == 2 {
                return Ok(());
            }
            self.get(mid)?;
            let pivot = self.arg(-1);
            self.state().push(pivot);
            self.get(hi - 1)?;
            self.set_pair(mid, hi - 1)?;
            let p = self.partition(lo, hi)?;
            let short = (p - lo).min(hi - p);
            if p - lo < hi - p {
                self.quicksort(lo, p - 1, random)?;
                lo = p + 1;
            } else {
                self.quicksort(p + 1, hi, random)?;
                hi = p - 1;
            }
            if (hi - lo) / 128 > short {
                random = std::collections::hash_map::RandomState::new().hash_one((lo, hi)) as u32;
            }
        }
        Ok(())
    }

    fn sort(&mut self) -> Lua<c_int> {
        let n = self.length(READ | WRITE)?;
        if n > 1 {
            if n >= i64::from(c_int::MAX) {
                return Err(self.arg_error(1, "array too big"));
            }
            if !matches!(self.arg(2).tt & 15, LUA_TNIL | LUA_TFUNCTION) {
                return Err(self.type_error(2, "function"));
            }
            let s = self.state();
            s.set_top(s.base_index() + 2);
            self.quicksort(1, n, 0)?;
        }
        Ok(0)
    }

    fn open(&mut self) -> Lua<c_int> {
        let funcs = functions();
        let s = self.state();
        let lib = s
            .create_table::<true>(0, funcs.len())
            .ok_or_else(|| memory(s))?;
        s.push(lib);
        let table = lib.table().unwrap();
        for (name, func) in funcs {
            let key = s.api_string(name).ok_or_else(|| memory(s))?;
            let value = s.luaF_newCclosure(func, 0).ok_or_else(|| memory(s))?;
            unsafe { (*table).luaH_set(s.allocator(), key, value) }.ok_or_else(|| memory(s))?;
        }
        s.luaC_checkGC();
        Ok(1)
    }
}

macro_rules! entry {
    ($symbol:ident, $method:ident) => {
        #[cfg_attr(feature = "c-api", unsafe(no_mangle))]
        pub(super) unsafe extern "C" fn $symbol(l: *mut lua_State) -> c_int {
            Call(l).$method().unwrap_or_else(|status| -status)
        }
    };
}

entry!(rs_luaopen_table, open);
// Generate registration, C adapters and the direct route from one list.
macro_rules! table_functions {
    ($($name:literal, $wrapper:ident, $symbol:ident, $method:ident;)+) => {
        #[cfg(not(feature = "c-api"))]
        use self::{$($symbol as $wrapper),+};
        #[cfg(feature = "c-api")]
        unsafe extern "C" {
            $(static $wrapper: lua_CFunction;)+
        }
        $(entry!($symbol, $method);)+

        pub(super) const COUNT: usize = [$(stringify!($name)),+].len();
        fn functions() -> [(&'static [u8], lua_CFunction); COUNT] {
            // SAFETY: immutable wrapper addresses from src/c_api/shim/table.inc.
            #[cfg_attr(not(feature="c-api"),allow(unused_unsafe))]
            unsafe { [$(($name, $wrapper)),+] }
        }

        #[cfg(all(feature = "rust-api", feature = "c-api"))]
        pub(super) fn bodies() -> [super::builtin::Entry; COUNT] {
            // SAFETY: the same immutable addresses used by functions().
            [$( (unsafe { $wrapper }, |l| Call(l).$method()) ),+]
        }
    }
}

table_functions! {
    b"concat", rs_table_fn_concat, rs_table_concat, concat;
    b"create", rs_table_fn_create, rs_table_create, create;
    b"insert", rs_table_fn_insert, rs_table_insert, insert;
    b"pack", rs_table_fn_pack, rs_table_pack, pack;
    b"unpack", rs_table_fn_unpack, rs_table_unpack, unpack;
    b"remove", rs_table_fn_remove, rs_table_remove, remove;
    b"move", rs_table_fn_move, rs_table_move, move_range;
    b"sort", rs_table_fn_sort, rs_table_sort, sort;
}
