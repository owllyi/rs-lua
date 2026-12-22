//! Math library for the default Lua 5.5 number configuration (i64 and f64).
use super::lauxlib::luaL_makeseed;
use super::lcheck::{argument, error, wrong_type};
use crate::{
    core::{lobject::exact_integer, lstate::lua_State, ltm::luaV_order, lvm::runtime::memory},
    defs::lobject::TValue,
    ffi::lua::*,
};
use std::{f64::consts::PI, ffi::c_int};

// Use the platform's libm for exact binary decomposition and scaling,
// including subnormal numbers and exponents outside the f64 range.
unsafe extern "C" {
    fn frexp(x: f64, exponent: *mut c_int) -> f64;
    fn ldexp(x: f64, exponent: c_int) -> f64;
}

// Register the C boundary in src/c_api/shim/math.inc, never the Rust implementation.
// Binding by symbol keeps the two lists independent of their ordering.
macro_rules! math_functions {
    ($($op:ident => $name:ident),+ $(,)?) => {
        #[derive(Clone, Copy, PartialEq)]
        enum Op { $($op),+ }

        impl Op {
            fn name(self) -> &'static str {
                match self { $(Self::$op => stringify!($name)),+ }
            }
        }

        #[cfg(not(feature = "c-api"))]
        pub(crate) use callbacks::{$($op),+};
        #[cfg(feature = "c-api")]
        #[allow(improper_ctypes, reason = "C receives only an opaque lua_State pointer")]
        unsafe extern "C" {
            $(
                #[link_name = concat!("rs_wrap_math_", stringify!($name))]
                fn $op(l: *mut lua_State) -> c_int;
            )+
        }
        const FUNCTIONS: &[(Op, lua_CFunction)] = &[$((Op::$op, $op)),+];

        #[cfg(all(feature = "rust-api", feature = "c-api"))]
        pub(super) const BODIES: &[super::builtin::Entry] = &[
            $(($op, |l| unsafe { evaluate(l, Op::$op) })),+
        ];

        mod callbacks {
            use super::*;
            $(
                #[cfg_attr(any(feature = "c-api",not(feature = "rust-api")),unsafe(export_name = concat!("rs_math_", stringify!($name))))]
                pub(crate) unsafe extern "C" fn $op(l: *mut lua_State) -> c_int {
                    unsafe { evaluate(l, Op::$op) }.unwrap_or_else(|rc| -rc)
                }
            )+
        }
    }
}

math_functions!(
    Abs => abs, Acos => acos, Asin => asin, Atan => atan, Ceil => ceil,
    Cos => cos, Deg => deg, Exp => exp, ToInteger => tointeger, Floor => floor,
    Fmod => fmod, Frexp => frexp, Ult => ult, Ldexp => ldexp, Log => log,
    Max => max, Min => min, Modf => modf, Rad => rad, Sin => sin,
    Sqrt => sqrt, Tan => tan, Type => type,
    Random => random, RandomSeed => randomseed,
);

impl Op {
    #[cold]
    fn arg_error(self, s: &mut lua_State, idx: c_int, reason: &str) -> c_int {
        argument(s, idx, reason.as_bytes())
    }

    #[cold]
    fn number_error(self, s: &mut lua_State, index: c_int) -> c_int {
        wrong_type(s, index, b"number")
    }

    fn number(self, s: &mut lua_State, index: c_int) -> Result<f64, c_int> {
        s.stack_value(index)
            .and_then(TValue::numeric)
            .and_then(TValue::number)
            .ok_or_else(|| self.number_error(s, index))
    }

    fn integer(self, s: &mut lua_State, index: c_int) -> Result<i64, c_int> {
        let v = s
            .stack_value(index)
            .and_then(TValue::numeric)
            .ok_or_else(|| self.number_error(s, index))?;
        v.to_integer()
            .ok_or_else(|| self.arg_error(s, index, "number has no integer representation"))
    }
}

fn integral(n: f64) -> TValue {
    exact_integer(n).map_or_else(|| TValue::float(n), TValue::integer)
}

#[inline(always)]
unsafe fn extreme(l: *mut lua_State, op: Op) -> Result<c_int, c_int> {
    let (mut best, top) = unsafe { ((*l).base, (*l).top) };
    if best == top {
        return Err(op.arg_error(unsafe { &mut *l }, 1, "value expected"));
    }
    for index in best + 1..top {
        // __lt can re-enter the VM, collect garbage and relocate the stack.
        // Keep both arguments rooted and reacquire values via their indices.
        let (a, b) = if op == Op::Min {
            (index, best)
        } else {
            (best, index)
        };
        let (x, y) = unsafe { ((*l).slot(a), (*l).slot(b)) };
        if unsafe { luaV_order(l, x, y, false) }? {
            best = index;
        }
    }
    let s = unsafe { &mut *l };
    s.push(s.slot(best));
    Ok(1)
}

// Each C entry supplies a constant operation. Specialize the argument
// checks and the return path without changing the protected C boundary.
#[inline(always)]
unsafe fn evaluate(l: *mut lua_State, op: Op) -> Result<c_int, c_int> {
    if matches!(op, Op::Min | Op::Max) {
        return unsafe { extreme(l, op) };
    }
    let s = unsafe { &mut *l };
    let first = s.stack_value(1);
    let second = s.stack_value(2).unwrap_or(TValue::NIL);
    let int = first.and_then(TValue::as_integer);
    let result = match op {
        Op::Abs => match int {
            Some(i) => TValue::integer(i.wrapping_abs()),
            None => TValue::float(op.number(s, 1)?.abs()),
        },
        Op::Acos => TValue::float(op.number(s, 1)?.acos()),
        Op::Asin => TValue::float(op.number(s, 1)?.asin()),
        Op::Atan => {
            let y = op.number(s, 1)?;
            let x = if second.tt == LUA_TNIL {
                1.0
            } else {
                op.number(s, 2)?
            };
            TValue::float(y.atan2(x))
        }
        Op::Ceil | Op::Floor => match int {
            Some(i) => TValue::integer(i),
            None => {
                let x = op.number(s, 1)?;
                integral(if op == Op::Ceil { x.ceil() } else { x.floor() })
            }
        },
        Op::Cos => TValue::float(op.number(s, 1)?.cos()),
        Op::Deg => TValue::float(op.number(s, 1)? * (180.0 / PI)),
        Op::Exp => TValue::float(op.number(s, 1)?.exp()),
        Op::ToInteger | Op::Type => {
            let v = first.ok_or_else(|| op.arg_error(s, 1, "value expected"))?;
            if op == Op::ToInteger {
                v.to_integer().map_or(TValue::NIL, TValue::integer)
            } else if v.tt & 15 == LUA_TNUMBER {
                let name: &[u8] = if int.is_some() { b"integer" } else { b"float" };
                s.api_string(name).ok_or_else(|| memory(s))?
            } else {
                TValue::NIL
            }
        }
        Op::Fmod => match (int, second.as_integer()) {
            (Some(_), Some(0)) => return Err(op.arg_error(s, 2, "zero")),
            (Some(x), Some(y)) => TValue::integer(x.wrapping_rem(y)),
            _ => TValue::float(op.number(s, 1)? % op.number(s, 2)?),
        },
        Op::Frexp => {
            let x = op.number(s, 1)?;
            let mut exponent = 0;
            let fraction = unsafe { frexp(x, &mut exponent) };
            s.push(TValue::float(fraction));
            s.push(TValue::integer(exponent.into()));
            return Ok(2);
        }
        Op::Ult => TValue::boolean((op.integer(s, 1)? as u64) < op.integer(s, 2)? as u64),
        Op::Ldexp => {
            let x = op.number(s, 1)?;
            let exponent = op.integer(s, 2)? as c_int;
            TValue::float(unsafe { ldexp(x, exponent) })
        }
        Op::Log => {
            let x = op.number(s, 1)?;
            TValue::float(if second.tt == LUA_TNIL {
                x.ln()
            } else {
                match op.number(s, 2)? {
                    2.0 => x.log2(),
                    10.0 => x.log10(),
                    base => x.ln() / base.ln(),
                }
            })
        }
        Op::Modf => {
            let (whole, fractional) = if let Some(i) = int {
                (TValue::integer(i), 0.0)
            } else {
                let x = op.number(s, 1)?;
                let whole = x.trunc();
                // Subtracting equal infinities would incorrectly produce NaN.
                (integral(whole), if x == whole { 0.0 } else { x - whole })
            };
            s.push(whole);
            s.push(TValue::float(fractional));
            return Ok(2);
        }
        Op::Random => RanState::draw(s)?,
        Op::RandomSeed => {
            let (a, b) = RanState::reseed(s)?;
            s.push(TValue::integer(a));
            s.push(TValue::integer(b));
            return Ok(2);
        }
        Op::Rad => TValue::float(op.number(s, 1)? * (PI / 180.0)),
        Op::Sin => TValue::float(op.number(s, 1)?.sin()),
        Op::Sqrt => TValue::float(op.number(s, 1)?.sqrt()),
        Op::Tan => TValue::float(op.number(s, 1)?.tan()),
        Op::Min | Op::Max => unreachable!(),
    };
    s.push(result);
    if op == Op::Type {
        s.luaC_checkGC();
    }
    Ok(1)
}

/// xoshiro256** with the initialization sequence used in Lua 5.5.1.
struct RanState([u64; 4]);

impl RanState {
    fn seeded(first: i64, second: i64) -> Self {
        let mut state = Self([first as u64, 0xff, second as u64, 0]);
        for _ in 0..16 {
            state.next();
        }
        state
    }

    fn next(&mut self) -> u64 {
        let [a, b, c, d] = self.0;
        let output = b.wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let c = c ^ a;
        let d = d ^ b;
        self.0 = [a ^ d, b ^ c, c ^ (b << 17), d.rotate_left(45)];
        output
    }

    fn project(&mut self, mut bits: u64, low: i64, high: i64) -> i64 {
        let span = (high as u64).wrapping_sub(low as u64);
        if span == 0 {
            return low;
        }
        // Sample the smallest enclosing power-of-two interval, then
        // reject its excess. A full-width interval needs all 64 bits.
        let mask = u64::MAX >> span.leading_zeros();
        while bits & mask > span {
            bits = self.next();
        }
        (low as u64).wrapping_add(bits & mask) as i64
    }

    fn draw(s: &mut lua_State) -> Result<TValue, c_int> {
        // Lua advances the state even when the arguments are rejected.
        let state = random_state::address(s)?;
        let bits = unsafe { (*state).next() };
        let (low, high) = match s.top - s.base {
            0 => {
                const DIGITS: u32 = f64::MANTISSA_DIGITS;
                let mantissa = bits >> (u64::BITS - DIGITS);
                return Ok(TValue::float(mantissa as f64 / (1u64 << DIGITS) as f64));
            }
            1 => match Op::Random.integer(s, 1)? {
                0 => return Ok(TValue::integer(bits as i64)),
                upper => (1, upper),
            },
            2 => (Op::Random.integer(s, 1)?, Op::Random.integer(s, 2)?),
            _ => return Err(error(s, b"wrong number of arguments")),
        };
        if low > high {
            return Err(Op::Random.arg_error(s, 1, "interval is empty"));
        }
        Ok(TValue::integer(unsafe {
            (*state).project(bits, low, high)
        }))
    }

    fn reseed(s: &mut lua_State) -> Result<(i64, i64), c_int> {
        let state = random_state::address(s)?;
        let (a, b) = if s.top == s.base {
            let seed = luaL_makeseed(s);
            (i64::from(seed), unsafe { (*state).next() } as i64)
        } else {
            let a = Op::RandomSeed.integer(s, 1)?;
            let b = if s.stack_value(2).is_none_or(|v| v.tt == LUA_TNIL) {
                0
            } else {
                Op::RandomSeed.integer(s, 2)?
            };
            (a, b)
        };
        unsafe { state.write(Self::seeded(a, b)) };
        Ok((a, b))
    }
}

// Like the C library, each open has one full userdata shared by the
// random and randomseed closures and no extra user values.
mod random_state {
    use super::*;
    use crate::core::luserdata::Udata;

    pub(super) fn new(s: &mut lua_State) -> Option<TValue> {
        let value = s.try_alloc(|s| s.luaS_newudata(size_of::<RanState>(), 0))?;
        let p = value.userdata()?;
        let seed = i64::from(luaL_makeseed(s));
        unsafe {
            Udata::data(p)
                .cast::<RanState>()
                .write(RanState::seeded(seed, 0));
            (*p).mark_rng();
        }
        Some(value)
    }

    // The active closure roots its first upvalue. Argument errors can
    // re-enter Lua, so borrow the state only for each actual update.
    #[inline]
    pub(super) fn address(s: &mut lua_State) -> Result<*mut RanState, c_int> {
        let p = s
            .slot(s.base - 1)
            .c_upvalue(1)
            .and_then(|up| unsafe { up.read().userdata() })
            .filter(|&p| unsafe { (*p).is_rng() })
            .ok_or_else(|| error(s, b"invalid random state"))?;
        Ok(unsafe { Udata::data(p).cast() })
    }
}

fn register(s: &mut lua_State) -> Option<()> {
    let constants = [
        ("pi", TValue::float(PI)),
        ("huge", TValue::float(f64::INFINITY)),
        ("maxinteger", TValue::integer(i64::MAX)),
        ("mininteger", TValue::integer(i64::MIN)),
    ];
    let library = s.create_table::<true>(0, FUNCTIONS.len() + constants.len())?;
    s.push(library);
    let table = library.table()?;
    let set = |s: &mut lua_State, name: &str, value: TValue| {
        // A newly created random closure may only be held by this local.
        s.push(value);
        let k = s.api_string(name.as_bytes())?;
        s.top -= 1;
        unsafe { (*table).luaH_set(s.alloc, k, value)? };
        s.heap.barrier(k);
        s.heap.barrier(value);
        Some(())
    };
    let state = random_state::new(s)?;
    s.push(state);
    for &(op, callback) in FUNCTIONS {
        let shared = matches!(op, Op::Random | Op::RandomSeed);
        if shared {
            s.push(state);
        }
        let f = s.try_alloc(|s| s.luaF_newCclosure(callback, u8::from(shared)))?;
        set(s, op.name(), f)?;
    }
    s.top -= 1; // both closures now keep their shared state alive
    for (name, value) in constants {
        set(s, name, value)?;
    }
    s.luaC_checkGC();
    Some(())
}

#[cfg_attr(feature = "c-api", unsafe(no_mangle))]
pub(super) unsafe extern "C" fn rs_math_open(l: *mut lua_State) -> c_int {
    let l = crate::core::active::resolve(l);
    let s = unsafe { &mut *l };
    if register(s).is_some() { 1 } else { -memory(s) }
}

// Only exact numeric operands. Validate before drawing so fallback advances
// the generator exactly once, even for a rejected interval.
#[inline]
pub(crate) fn numeric_call(s: &mut lua_State, a: usize, f: lua_CFunction) -> Option<TValue> {
    let n = s.top - a - 1;
    if n == 1 {
        let floor = std::ptr::fn_addr_eq(f, Floor as lua_CFunction);
        if floor || std::ptr::fn_addr_eq(f, Ceil as lua_CFunction) {
            let arg = s.slot(a + 1);
            if arg.as_integer().is_some() {
                return Some(arg);
            }
            // String coercion and argument errors stay in the library.
            let x = arg.as_float()?;
            return Some(integral(if floor { x.floor() } else { x.ceil() }));
        }
    }
    let max = std::ptr::fn_addr_eq(f, Max as lua_CFunction);
    if n == 2 && (max || std::ptr::fn_addr_eq(f, Min as lua_CFunction)) {
        let x = s.slot(a + 1);
        let y = s.slot(a + 2);
        if x.tt != y.tt {
            return None;
        }
        let replace = if let Some(i) = x.as_integer() {
            let j = y.as_integer()?;
            if max { i < j } else { j < i }
        } else {
            let (i, j) = (x.number()?, y.number()?);
            if max { i < j } else { j < i }
        };
        return Some(if replace { y } else { x });
    }
    if !std::ptr::fn_addr_eq(f, Random as lua_CFunction) {
        return None;
    }
    match n {
        0 => (),
        1 if s.slot(a + 1).as_integer()? >= 0 => (),
        2 if s.slot(a + 1).as_integer()? <= s.slot(a + 2).as_integer()? => (),
        _ => return None,
    }
    let up = s.slot(a).c_upvalue(1)?;
    let p = unsafe { up.read().userdata()? };
    if !unsafe { (*p).is_rng() } {
        return None;
    }
    // Exact arguments and the validated shared state exclude errors.
    let base = s.base;
    s.base = a + 1;
    let value = RanState::draw(s);
    s.base = base;
    Some(value.expect("validated random draw"))
}
