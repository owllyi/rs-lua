use super::lfunc::{ChunkError, Proto};
use crate::core::string_view;
use crate::defs::{lobject::TValue, lopcodes::*};

/// Legacy selectors retained for source compatibility. All use luaV_execute.
#[derive(Debug, Clone, Copy)]
pub enum Dispatch {
    Compact,
    Decoded,
    Predict,
    DecodedPredict,
    CachedLoop,
}

impl Proto {
    /// Execute one integer result. No general lua_load contract is implied.
    pub fn execute_integer(&self) -> Result<i64, ChunkError> {
        self.execute_with(Dispatch::Compact)
    }
    pub fn execute_with(&self, mode: Dispatch) -> Result<i64, ChunkError> {
        let _ = mode;
        offline::execute(self, None)
    }
    pub fn trace_integer(
        &self,
        hook: impl FnMut(usize, u32, Option<i64>),
    ) -> Result<i64, ChunkError> {
        self.trace_with(Dispatch::Compact, hook)
    }
    /// Count hooks start after VARARGPREP.
    pub fn trace_with(
        &self,
        mode: Dispatch,
        hook: impl FnMut(usize, u32, Option<i64>),
    ) -> Result<i64, ChunkError> {
        let _ = mode;
        let mut hook = hook;
        offline::execute(self, Some(&mut hook))
    }
}

mod offline;

/// Host-state execution. No stack pointer or state reference is kept across
/// callbacks. The frame's function slot roots its closure and prototype.
pub(crate) mod runtime {
    use super::*;
    use crate::core::ltm::*;
    use crate::{
        core::{
            ldo::{luaD_call_c, moveresults},
            lfunc::{LClosure, RuntimeProto},
            lhooks,
            lstate::lua_State,
        },
        ffi::lua::*,
    };
    use std::ffi::c_int;

    #[cold]
    pub(crate) fn error(s: &mut lua_State, msg: &[u8]) -> c_int {
        // A Lua runtime error is located at the failing instruction. C
        // functions (including error and the auxiliary library) decide on
        // their own locations and can also raise non-string objects.
        let mut located = Vec::new();
        let msg = if s.calls.frame().limit() != 0 {
            if let Some((source, line)) = s.caller_location(0) {
                use std::io::Write;
                let end = source.iter().position(|&c| c == 0).unwrap_or(source.len());
                located.extend_from_slice(&source[..end]);
                write!(located, ":{line}: ").unwrap();
            } else {
                located.extend_from_slice(b"?:?: ");
            }
            located.extend_from_slice(msg);
            &located
        } else {
            msg
        };
        // Located messages now own the bytes, and the VM stack still
        // holds the failing function and its registers. Arbitrary C-side
        // callers may supply views that do not survive a collection.
        let string = if s.calls.frame().limit() != 0 {
            s.api_string(msg)
        } else {
            s.luaS_newlstr(msg)
        };
        let (v, rc) = if let Some(v) = string {
            (v, LUA_ERRRUN)
        } else {
            (s.heap.memerrmsg, LUA_ERRMEM)
        };
        s.push(v);
        rc
    }
    #[cold]
    pub(crate) fn memory(s: &mut lua_State) -> c_int {
        s.push(s.heap.memerrmsg);
        LUA_ERRMEM
    }
    #[cold]
    pub(crate) fn bad(s: &mut lua_State) -> c_int {
        error(s, b"unsupported or invalid instruction")
    }

    #[inline]
    fn stringable(v: TValue) -> bool {
        matches!(v.tt & 15, LUA_TSTRING | LUA_TNUMBER)
    }
    #[inline]
    fn empty_short(v: TValue) -> bool {
        // SAFETY: both concatenation operand slots remain rooted until reduction.
        v.tt == (LUA_VSHRSTR | 64) && unsafe { v.string_view().unwrap().len() == 0 }
    }
    // lvm.c tostring. Do not retain a string view while converting a number.
    fn concat_string(s: &mut lua_State, at: usize) -> Result<Option<usize>, c_int> {
        let v = s.slot(at);
        // SAFETY: at is within the live input range. Only the length escapes.
        if let Some(st) = unsafe { v.string_view() } {
            return Ok(Some(st.len()));
        }
        if v.tt & 15 != LUA_TNUMBER {
            return Ok(None);
        }
        let mut buf = [0; 64];
        let n = v.luaO_tostringbuff(&mut buf).ok_or_else(|| bad(s))?;
        let text = s.api_string(&buf[..n]).ok_or_else(|| memory(s))?;
        s.put(at, text);
        Ok(Some(n))
    }

    // lapi.c lua_concat. Only an ordinary positive-count call checks GC.
    #[cfg(any(feature = "c-api", feature = "rust-api"))]
    pub(crate) unsafe fn concat_api(
        l: *mut lua_State,
        start: usize,
        n: usize,
    ) -> Result<(), c_int> {
        if n == 0 {
            // SAFETY: the caller reserved one result slot.
            let s = unsafe { &mut *l };
            let v = s.api_string(b"").ok_or_else(|| memory(s))?;
            s.push(v);
        } else {
            // SAFETY: the API caller owns the top n operands. Reborrow the
            // active state after a potential metamethod or relocation.
            unsafe {
                luaV_concat(l, start, n)?;
                (*l).luaC_checkGC();
            }
        }
        Ok(())
    }

    // lvm.c luaV_concat. A resumed opcode finishes this reduction without
    // executing the regular opcode's post-concat checkGC a second time.
    unsafe fn luaV_concat(l: *mut lua_State, start: usize, n: usize) -> Result<(), c_int> {
        let mut end = start + n;
        debug_assert!(n > 0);
        while end > start + 1 {
            // SAFETY: the stack holds the live operands to end. No slot
            // pointer or string view survives a conversion or Lua call.
            let s = unsafe { &mut *l };
            debug_assert_eq!(s.top, end);
            let left = s.slot(end - 2);
            let right = s.slot(end - 1);
            let mut from = end - 2;
            if !stringable(left) || !stringable(right) {
                // SAFETY: both operands remain rooted at their offsets.
                // On yield the resume path takes ownership of the result.
                let result = unsafe { luaT_trybinTM(l, left, right, TM_CONCAT) }?;
                unsafe { (*l).put(from, result) };
            } else {
                let mut len = concat_string(s, end - 1)?.ok_or_else(|| bad(s))?;
                if empty_short(s.slot(end - 1)) {
                    concat_string(s, from)?;
                } else if empty_short(left) {
                    s.put(from, s.slot(end - 1));
                } else {
                    from = end - 1;
                    while from > start {
                        let Some(size) = concat_string(s, from - 1)? else {
                            break;
                        };
                        if size >= crate::core::lstring::CONCAT_LIMIT.saturating_sub(len) {
                            s.top = start;
                            return Err(error(s, b"string length overflow"));
                        }
                        len += size;
                        from -= 1;
                    }
                    let text = s.luaS_join(from, end, len).ok_or_else(|| memory(s))?;
                    s.put(from, text);
                }
            }
            end = from + 1;
            // SAFETY: only logical offsets survived any callback above.
            unsafe { (*l).top = end };
        }
        Ok(())
    }

    #[cold]
    fn for_error(s: &mut lua_State, v: TValue, what: &str) -> c_int {
        let name = match object_type(s, v) {
            Ok(name) => name,
            Err(rc) => return rc,
        };
        error(
            s,
            &[
                b"bad 'for' ".as_slice(),
                what.as_bytes(),
                b" (number expected, got ",
                &name,
                b")",
            ]
            .concat(),
        )
    }
    /// False skips the body. Integer loops round the bound toward the
    /// interior of the iteration range and saturate out-of-range endpoints.
    fn forprep(s: &mut lua_State, a: usize) -> Result<bool, c_int> {
        let (start, limit, delta) = (s.slot(a), s.slot(a + 1), s.slot(a + 2));
        if let (Some(init), Some(step)) = (start.as_integer(), delta.as_integer()) {
            if step == 0 {
                return Err(error(s, b"'for' step is zero"));
            }
            let lim = limit
                .numeric()
                .ok_or_else(|| for_error(s, limit, "limit"))?;
            let end = if let Some(n) = lim.as_integer() {
                n
            } else {
                let f = lim.number().unwrap();
                let rounded = if step > 0 { f.floor() } else { f.ceil() };
                if let Some(n) = crate::core::lobject::exact_integer(rounded) {
                    n
                } else if f > 0.0 {
                    if step < 0 {
                        return Ok(false);
                    }
                    i64::MAX
                } else {
                    if step > 0 {
                        return Ok(false);
                    }
                    i64::MIN
                }
            };
            if (step > 0 && init > end) || (step < 0 && init < end) {
                return Ok(false);
            }
            s.put(
                a,
                TValue::integer((init.abs_diff(end) / step.unsigned_abs()) as i64),
            );
            s.put(a + 1, delta);
            s.put(a + 2, start);
        } else {
            let end = limit
                .numeric()
                .and_then(TValue::number)
                .ok_or_else(|| for_error(s, limit, "limit"))?;
            let step = delta
                .numeric()
                .and_then(TValue::number)
                .ok_or_else(|| for_error(s, delta, "step"))?;
            let init = start
                .numeric()
                .and_then(TValue::number)
                .ok_or_else(|| for_error(s, start, "initial value"))?;
            if step == 0.0 {
                return Err(error(s, b"'for' step is zero"));
            }
            if if step > 0.0 { end < init } else { init < end } {
                return Ok(false);
            }
            s.put(a, TValue::float(end));
            s.put(a + 1, TValue::float(step));
            s.put(a + 2, TValue::float(init));
        }
        Ok(true)
    }
    // An integer must not be rounded to double before comparison above 2^53.
    fn int_float(i: i64, f: f64) -> Option<std::cmp::Ordering> {
        use std::cmp::Ordering::*;
        if i.unsigned_abs() <= 1u64 << f64::MANTISSA_DIGITS {
            return (i as f64).partial_cmp(&f);
        }
        if f.is_nan() {
            return None;
        }
        if f >= 9223372036854775808.0 {
            return Some(Less);
        }
        if f < -9223372036854775808.0 {
            return Some(Greater);
        }
        let whole = f as i64;
        match i.cmp(&whole) {
            Equal => (whole as f64).partial_cmp(&f),
            order => Some(order),
        }
    }
    pub(crate) fn order(x: TValue, y: TValue, le: bool) -> Option<bool> {
        match (x.tt, y.tt) {
            (LUA_TNUMBER, LUA_TNUMBER) => {
                let (a, b) = (x.as_integer()?, y.as_integer()?);
                Some(if le { a <= b } else { a < b })
            }
            (LUA_VNUMFLT, LUA_VNUMFLT) => {
                let (a, b) = (x.number()?, y.number()?);
                Some(if le { a <= b } else { a < b })
            }
            _ => mixed_order(x, y, le),
        }
    }

    #[inline(never)]
    fn mixed_order(x: TValue, y: TValue, le: bool) -> Option<bool> {
        use std::cmp::Ordering::*;
        let cmp = match (x.tt, y.tt) {
            (LUA_TNUMBER, LUA_VNUMFLT) => int_float(x.as_integer()?, y.number()?),
            (LUA_VNUMFLT, LUA_TNUMBER) => {
                int_float(y.as_integer()?, x.number()?).map(|o| o.reverse())
            }
            _ => {
                let (a, b) = (x.string()?, y.string()?);
                Some(unsafe { string_view(a).collate(string_view(b)) })
            }
        };
        Some(cmp == Some(Less) || (le && cmp == Some(Equal)))
    }

    mod execute;
    pub(crate) use execute::{luaV_execute, luaV_resume};
}
