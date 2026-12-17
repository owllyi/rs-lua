//! Lua 5.5 GC parameters. Each input is a percentage stored in one byte.
//! The public value is the result of applying that byte to 100. Applying
//! it to other byte counts must retain the fractional part of the ratio.
use std::ffi::c_int;

// These indices match LUA_GCP* in lua.h.
pub(crate) const MINORMUL: usize = 0;
pub(crate) const MAJORMINOR: usize = 1;
pub(crate) const MINORMAJOR: usize = 2;
pub(crate) const PAUSE: usize = 3;
pub(crate) const STEPMUL: usize = 4;
pub(crate) const STEPSIZE: usize = 5;

#[derive(Clone, Copy)]
pub(crate) struct GcParams([u8; 6]);

impl Default for GcParams {
    fn default() -> Self {
        // LUAI_GCSTEPSIZE is 200 times the size of a C Lua Table. The
        // reference layout has five pointers and eight bytes of scalars,
        // independent of the Rust hash table's internal representation.
        const TABLE_BYTES: u32 = (5 * size_of::<usize>() + 8) as u32;
        let mut values = [0; 6];
        values[MINORMUL] = 20;
        values[MAJORMINOR] = 50;
        values[MINORMAJOR] = 70;
        values[PAUSE] = 250;
        values[STEPMUL] = 200;
        values[STEPSIZE] = 200 * TABLE_BYTES;
        Self(values.map(encode))
    }
}

impl GcParams {
    /// LUA_GCPARAM returns the previous value. All negative inputs query
    /// without writing. C callers must supply an index in 0..LUA_GCPN.
    pub(crate) fn param(&mut self, index: c_int, value: c_int) -> c_int {
        let index = index as usize;
        if index >= self.0.len() {
            return -1;
        }
        let old = self.apply(index, 100);
        if value >= 0 {
            self.0[index] = encode(value as u32);
        }
        old as c_int
    }

    #[inline]
    pub(crate) fn apply(&self, index: usize, bytes: usize) -> usize {
        self.apply_signed(index, bytes.min(isize::MAX as usize) as isize) as usize
    }

    /// Signed l_mem inputs include the net change in bytes since a major
    /// collection, which can be negative after releasing large objects.
    #[inline]
    pub(crate) fn apply_signed(&self, index: usize, bytes: isize) -> isize {
        scale(self.0[index], bytes)
    }
}

/// Normalize a ceiling-rounded ratio in units of 1/128. A nonzero
/// exponent stores the number of discarded low bits plus one, with
/// the leading mantissa bit implicit.
fn encode(percent: u32) -> u8 {
    if percent >= 31 * 128 * 100 {
        return u8::MAX;
    }
    let units = (percent * 128).div_ceil(100);
    if units < 16 {
        return units as u8;
    }
    let shift = units.ilog2() - 4;
    (((shift + 1) << 4) | ((units >> shift) - 16)) as u8
}

#[inline]
fn scale(code: u8, x: isize) -> isize {
    let exponent = u32::from(code >> 4);
    let mantissa = isize::from(code & 15) + if exponent == 0 { 0 } else { 16 };
    let shift = exponent.saturating_sub(1);
    if x < 0 {
        // Widen signed deltas to avoid overflowing an intermediate product.
        let scaled = ((x as i128 * mantissa as i128) << shift) >> 7;
        return scaled.max(isize::MIN as i128) as isize;
    }
    // Use Lua's conservative bound for the largest possible mantissa,
    // including the strict comparison exactly at each overflow threshold.
    const LIMIT: isize = isize::MAX / 31;
    if shift >= 7 {
        let left = shift - 7;
        if x < LIMIT >> left {
            (x * mantissa) << left
        } else {
            isize::MAX
        }
    } else {
        let right = 7 - shift;
        if x < LIMIT {
            (x * mantissa) >> right
        } else if x >> right < LIMIT {
            (x >> right) * mantissa
        } else {
            isize::MAX
        }
    }
}

// Only the isolated GC parameter harness exports these two test probes.
#[cfg(feature = "gc-param-probe")]
#[cfg_attr(any(feature = "c-api", not(feature = "rust-api")), unsafe(no_mangle))]
extern "C" fn rs_test_codeparam(percent: u32) -> u8 {
    encode(percent)
}

#[cfg(feature = "gc-param-probe")]
#[cfg_attr(any(feature = "c-api", not(feature = "rust-api")), unsafe(no_mangle))]
extern "C" fn rs_test_applyparam(code: u8, value: isize) -> isize {
    scale(code, value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_ratios_keep_fractional_bits() {
        let mut params = GcParams::default();
        assert_eq!(size_of::<GcParams>(), 6);
        assert_eq!(params.param(MINORMAJOR as c_int, -1), 68);
        assert_eq!(params.apply(MINORMAJOR, 1000), 687);
        assert_eq!(params.apply(MINORMUL, 1000), 203);
        assert_eq!(params.apply_signed(MAJORMINOR, -5), -3);
        assert_eq!(params.param(-1, 100), -1);
        assert_eq!(params.param(6, 100), -1);
        #[cfg(target_pointer_width = "64")]
        assert_eq!(params.0, [26, 48, 54, 84, 80, 168]);
    }

    #[test]
    fn encoding_boundaries() {
        for (percent, code, public) in [
            (0, 0, 0),
            (1, 2, 1),
            (11, 15, 11),
            (12, 16, 12),
            (25, 32, 25),
            (33, 37, 32),
            (70, 54, 68),
            (99, 63, 96),
            (100, 64, 100),
            (999, 115, 950),
            (30000, 194, 28800),
            (396799, 254, 384000),
            (396800, 255, 396800),
            (u32::MAX, 255, 396800),
        ] {
            assert_eq!(encode(percent), code);
            assert_eq!(scale(code, 100), public);
        }
    }

    #[test]
    fn overflow_and_shift_order() {
        let limit = isize::MAX / 31;
        assert_eq!(scale(0x70, limit - 1), ((limit - 1) * 16) >> 1);
        assert_eq!(scale(0x70, limit + 1), ((limit + 1) >> 1) * 16);
        assert_eq!(scale(0x70, limit * 2), isize::MAX);
        assert_eq!(scale(0x80, limit), isize::MAX);
        assert_eq!(scale(0xff, (limit >> 7) - 1), ((limit >> 7) - 1) * 31 * 128);
        assert_eq!(scale(0xff, limit >> 7), isize::MAX);
        assert_eq!(scale(0, isize::MAX), 0);
        assert_eq!(scale(0xff, isize::MIN), isize::MIN);
    }
}
