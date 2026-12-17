use crate::core::string_view;
use crate::{defs::lobject::TValue, ffi::lua::*};
use std::ffi::{c_char, c_int};

unsafe extern "C" {
    fn strtod(s: *const c_char, end: *mut *mut c_char) -> f64;
    fn snprintf(out: *mut c_char, n: usize, fmt: *const c_char, ...) -> c_int;
    // The first member of struct lconv is decimal_point.
    fn localeconv() -> *const *const c_char;
}

pub(crate) fn decimal_point() -> u8 {
    unsafe { **localeconv() as u8 }
}

#[inline(always)]
pub(crate) fn exact_integer(n: f64) -> Option<i64> {
    // Once the integer conversion is in range, converting back yields the
    // original number exactly for integral inputs, including signed zero.
    if (-9223372036854775808.0..9223372036854775808.0).contains(&n) {
        let i = n as i64;
        (i as f64 == n).then_some(i)
    } else {
        None
    }
}

// Accumulate the first 18 decimal digits without overflow checks:
// even 10^18 - 1 fits in i64. Keep the negative range for i64::MIN.
// A non-digit or overflow still goes through the locale-aware float path.
fn decimal_integer(digits: &[u8], negative: bool) -> Option<i64> {
    let (head, tail) = digits.split_at(digits.len().min(18));
    let mut value = 0i64;
    for &byte in head {
        let d = byte.wrapping_sub(b'0');
        if d > 9 {
            return None;
        }
        value = value * 10 - i64::from(d);
    }
    for &byte in tail {
        let d = byte.wrapping_sub(b'0');
        if d > 9 {
            return None;
        }
        value = value.checked_mul(10)?.checked_sub(i64::from(d))?;
    }
    if negative {
        Some(value)
    } else {
        value.checked_neg()
    }
}

/// Decimal overflow falls back to float. Hexadecimal integers accumulate
/// modulo 2^64. Floats accept both the locale radix and a literal dot.
pub(crate) fn luaO_str2num(input: &[u8]) -> Option<TValue> {
    let mut s = input;
    while s.first().is_some_and(|c| matches!(c, b' ' | 9..=13)) {
        s = &s[1..]
    }
    while s.last().is_some_and(|c| matches!(c, b' ' | 9..=13)) {
        s = &s[..s.len() - 1]
    }
    let (negative, digits) = match s {
        [b'-', tail @ ..] => (true, tail),
        [b'+', tail @ ..] => (false, tail),
        _ => (false, s),
    };
    if digits.is_empty() {
        return None;
    }
    if let [b'0', b'x' | b'X', hex @ ..] = digits {
        if !hex.is_empty() && hex.iter().all(u8::is_ascii_hexdigit) {
            let mut v = 0i64;
            for &b in hex {
                v = v
                    .wrapping_mul(16)
                    .wrapping_add(char::from(b).to_digit(16)? as i64)
            }
            return Some(TValue::integer(if negative { v.wrapping_neg() } else { v }));
        }
    } else if let Some(i) = decimal_integer(digits, negative) {
        return Some(TValue::integer(i));
    }
    if !digits[0].is_ascii_digit() && digits[0] != b'.' && digits[0] != decimal_point() {
        return None;
    }
    // strtod needs a writable, NUL-terminated copy for the radix retry.
    // Keep short decimal tokens off the heap without truncating long inputs.
    let mut local = [0u8; 64];
    let mut long;
    let bytes = if s.len() < local.len() {
        local[..s.len()].copy_from_slice(s);
        &mut local[..=s.len()]
    } else {
        long = Vec::with_capacity(s.len() + 1);
        long.extend_from_slice(s);
        long.push(0);
        long.as_mut_slice()
    };
    let mut end = std::ptr::null_mut();
    let mut n = unsafe { strtod(bytes.as_ptr().cast(), &mut end) };
    let expected = bytes.as_ptr().wrapping_add(s.len()).cast();
    if end.cast_const() != expected {
        // Lua's L_MAXLENNUM limits only the fallback and counts whitespace.
        if input.len() > 200 {
            return None;
        }
        let dot = s.iter().position(|&c| c == b'.')?;
        let radix = decimal_point();
        if radix == b'.' {
            return None;
        }
        bytes[dot] = radix;
        n = unsafe { strtod(bytes.as_ptr().cast(), &mut end) };
    }
    (end.cast_const() == expected).then(|| TValue::float(n))
}

impl TValue {
    pub fn numeric(self) -> Option<Self> {
        if self.tt & 15 == LUA_TNUMBER {
            return Some(self);
        }
        let t = self.string()?;
        luaO_str2num(unsafe { string_view(t).as_bytes() })
    }
    pub fn to_integer(self) -> Option<i64> {
        if let Some(i) = self.as_integer() {
            return Some(i);
        }
        let v = self.numeric()?;
        if let Some(n) = v.as_float() {
            exact_integer(n)
        } else {
            v.as_integer()
        }
    }
    pub fn number(self) -> Option<f64> {
        match self.tt {
            LUA_TNUMBER => self.as_integer().map(|i| i as f64),
            LUA_VNUMFLT => self.as_float(),
            _ => None,
        }
    }
    pub fn normalize_key(self) -> Self {
        if let Some(i) = self.as_float().and_then(exact_integer) {
            return Self::integer(i);
        }
        self
    }
    pub fn truth(self) -> bool {
        !matches!(self.tt, LUA_TNIL | LUA_TBOOLEAN)
    }
    pub fn luaO_tostringbuff(self, buf: &mut [u8; 64]) -> Option<usize> {
        let ptr = buf.as_mut_ptr().cast();
        unsafe {
            if self.tt == LUA_TNUMBER {
                return Some(snprintf(ptr, 64, c"%lld".as_ptr(), self.value.i) as usize);
            }
            if self.tt != LUA_VNUMFLT {
                return None;
            }
            let n = self.value.n;
            let mut len = snprintf(ptr, 64, c"%.15g".as_ptr(), n) as usize;
            if strtod(ptr, std::ptr::null_mut()) != n {
                len = snprintf(ptr, 64, c"%.17g".as_ptr(), n) as usize;
            }
            if buf[..len].iter().all(|&b| b == b'-' || b.is_ascii_digit()) {
                buf[len..len + 3].copy_from_slice(&[decimal_point(), b'0', 0]);
                len += 2;
            }
            Some(len)
        }
    }
}

use crate::defs::lopcodes::*;
pub(crate) fn shift(x: i64, n: i64) -> i64 {
    if n.unsigned_abs() >= 64 {
        0
    } else if n < 0 {
        ((x as u64) >> (-n)) as i64
    } else {
        x.wrapping_shl(n as u32)
    }
}

#[inline(always)]
pub(crate) fn bitwise(op: u8, a: i64, b: i64) -> i64 {
    match op {
        OP_BAND => a & b,
        OP_BOR => a | b,
        OP_BXOR => a ^ b,
        OP_SHL => shift(a, b),
        OP_SHR => shift(a, b.wrapping_neg()),
        OP_BNOT => !a,
        _ => unreachable!(),
    }
}

// For a normal power-of-two divisor the integral multiple is obtained
// by clearing the dividend's low significand bits. The subtraction is
// exact because its nonzero operands differ by less than a factor of two.
// Restore the dividend sign when the result is zero, as fmod does.
#[inline(always)]
fn float_remainder(a: f64, b: f64) -> f64 {
    const FRAC: u32 = f64::MANTISSA_DIGITS - 1;
    const MASK: u64 = (1 << FRAC) - 1;
    let divisor = b.abs().to_bits();
    if divisor & MASK != 0 || divisor == 0 || !b.is_finite() || !a.is_finite() {
        return a % b;
    }
    let dividend = a.abs().to_bits();
    if dividend < divisor {
        return a;
    }
    let gap = (dividend - divisor) >> FRAC;
    if gap >= u64::from(FRAC) {
        return 0.0f64.copysign(a);
    }
    let multiple = f64::from_bits(a.to_bits() & !(MASK >> gap));
    (a - multiple).copysign(a)
}

/// Integer floor division and modulo share the sign correction. The
/// caller must reject a zero divisor before committing any results.
#[inline(always)]
pub(super) fn integer_divmod(op: u8, a: i64, b: i64) -> i64 {
    debug_assert!(matches!(op, OP_MOD | OP_IDIV) && b != 0);
    // Arithmetic right shift rounds toward negative infinity.
    // The low bits are then exactly Lua's nonnegative residue.
    if b > 0 && b & (b - 1) == 0 {
        return if op == OP_IDIV {
            a >> b.trailing_zeros()
        } else {
            a & (b - 1)
        };
    }
    let rem = a.wrapping_rem(b);
    let fix = rem != 0 && (a ^ b) < 0;
    if op == OP_IDIV {
        a.wrapping_div(b).wrapping_sub(i64::from(fix))
    } else if fix {
        rem.wrapping_add(b)
    } else {
        rem
    }
}

/// Returns None for a missing primitive operation. The VM can then execute
/// its paired metamethod instruction. Folding never crosses this boundary.
#[inline(always)]
pub(crate) fn luaO_rawarith(op: u8, x: TValue, y: TValue) -> Result<Option<TValue>, &'static [u8]> {
    if matches!(op, OP_BAND..=OP_SHR | OP_BNOT) {
        // Bitwise primitives accept only numbers. String coercion belongs
        // to the metatable fallback, so an integral float is the only
        // other representation to consider here.
        let integer = |v: TValue| match v.tt {
            LUA_TNUMBER => v.as_integer(),
            LUA_VNUMFLT => v.number().and_then(exact_integer),
            _ => None,
        };
        let (Some(a), Some(b)) = (integer(x), integer(y)) else {
            return Ok(None);
        };
        return Ok(Some(TValue::integer(bitwise(op, a, b))));
    }
    if !matches!(op, OP_DIV | OP_POW)
        && let (Some(a), Some(b)) = (x.as_integer(), y.as_integer())
    {
        let i = match op {
            OP_ADD => a.wrapping_add(b),
            OP_SUB => a.wrapping_sub(b),
            OP_MUL => a.wrapping_mul(b),
            OP_UNM => a.wrapping_neg(),
            OP_MOD | OP_IDIV => {
                if b == 0 {
                    return Err(if op == OP_MOD {
                        b"attempt to perform 'n%0'"
                    } else {
                        b"attempt to divide by zero"
                    });
                }
                integer_divmod(op, a, b)
            }
            _ => return Ok(None),
        };
        return Ok(Some(TValue::integer(i)));
    }
    let (Some(a), Some(b)) = (x.number(), y.number()) else {
        return Ok(None);
    };
    Ok(Some(TValue::float(match op {
        OP_ADD => a + b,
        OP_SUB => a - b,
        OP_MUL => a * b,
        OP_DIV => a / b,
        OP_IDIV => (a / b).floor(),
        OP_UNM => -a,
        OP_POW => {
            if b == 2.0 {
                a * a
            } else {
                a.powf(b)
            }
        }
        OP_MOD => {
            let r = float_remainder(a, b);
            if r != 0.0 && (r < 0.0) != (b < 0.0) {
                r + b
            } else {
                r
            }
        }
        _ => return Ok(None),
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_tokens_across_scratch_boundary() {
        for len in [62, 63, 64, 65, 256] {
            let text = format!("1.25{}", "0".repeat(len - 4));
            assert_eq!(
                luaO_str2num(text.as_bytes()).unwrap().as_float(),
                Some(1.25)
            );
            let mut invalid = text.into_bytes();
            invalid[len - 1] = 0;
            assert!(luaO_str2num(&invalid).is_none());
        }
    }

    #[test]
    fn decimal_boundaries_and_invalid_bytes() {
        for prefix in ["", "00000000000000000000000000"] {
            for magnitude in [
                0u64,
                1,
                999_999_999_999_999_999,
                1_000_000_000_000_000_000,
                i64::MAX as u64,
                1 << 63,
                (1 << 63) + 1,
                u64::MAX,
            ] {
                let digits = format!("{prefix}{magnitude}");
                for negative in [true, false] {
                    let signed = if negative {
                        format!("-{digits}")
                    } else {
                        digits.clone()
                    };
                    assert_eq!(
                        decimal_integer(digits.as_bytes(), negative),
                        signed.parse().ok()
                    );
                }
            }
        }
        for b in 0..=255u8 {
            let mut digits = [b'0'; 20];
            for i in [0, 17, 18, 19] {
                digits[i] = b;
                assert_eq!(
                    decimal_integer(&digits, false).is_some(),
                    b.is_ascii_digit() && (i != 0 || b == b'0')
                );
                digits[i] = b'0';
            }
        }
    }

    #[test]
    fn exact_integers_preserve_range_and_reject_fractional_floats() {
        let bound = 9223372036854775808.0_f64;
        assert_eq!(exact_integer(-bound), Some(i64::MIN));
        assert_eq!(exact_integer(bound.next_down()), Some(i64::MAX - 1023));
        for n in [-bound.next_up(), bound, f64::INFINITY, f64::NAN] {
            assert_eq!(exact_integer(n), None);
        }
        let last_fraction = 4503599627370496.0_f64.next_down();
        for sign in [1.0, -1.0] {
            assert_eq!(exact_integer(sign * 0.0), Some(0));
            assert_eq!(exact_integer(sign * 123.0), Some((sign * 123.0) as i64));
            for n in [f64::from_bits(1), 1.0_f64.next_up(), 1.5, last_fraction] {
                assert_eq!(exact_integer(sign * n), None);
            }
        }
    }

    #[test]
    fn integer_power_of_two_divisors_round_down() {
        for shift in 0..63 {
            let b = 1i64 << shift;
            for a in [i64::MIN, -b - 1, -b, -1, 0, 1, b - 1, b, b + 1, i64::MAX] {
                let eval = |op| {
                    luaO_rawarith(op, TValue::integer(a), TValue::integer(b))
                        .unwrap()
                        .unwrap()
                        .as_integer()
                };
                assert_eq!(eval(OP_MOD), Some(a.rem_euclid(b)));
                assert_eq!(eval(OP_IDIV), Some(a.div_euclid(b)));
            }
        }
    }

    #[test]
    fn float_remainders_match_fmod_at_significand_boundaries() {
        // Include subnormals, zero, infinity and NaN at the exponent limits.
        let fractions = [0, 1, 0x5555_5555_5555, (1 << 52) - 1];
        for e in 0..=2047u64 {
            for fraction in fractions {
                let x = f64::from_bits(e << 52 | fraction);
                for d in [
                    0,
                    1,
                    1023,
                    2046,
                    2047,
                    e,
                    e + 1,
                    e.wrapping_sub(51),
                    e.wrapping_sub(52),
                    e.wrapping_sub(53),
                ] {
                    if d > 2047 {
                        continue;
                    }
                    let y = f64::from_bits(d << 52);
                    for (a, b) in [(x, y), (-x, y), (x, -y), (-x, -y)] {
                        let expected = a % b;
                        let actual = float_remainder(a, b);
                        if expected.is_nan() {
                            assert!(actual.is_nan());
                        } else {
                            assert_eq!(actual.to_bits(), expected.to_bits(), "{a} % {b}");
                        }
                    }
                }
            }
        }
    }
}
