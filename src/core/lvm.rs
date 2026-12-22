use super::lfunc::{
    ChunkError::{self, *},
    Proto,
};
#[cfg(any(feature = "c-api", feature = "rust-api"))]
use crate::core::string_view;
use crate::defs::{
    lobject::{StackValue, TValue},
    lopcodes::*,
};

/// Dispatch experiments all share the same opcode bodies and PC numbering.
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
        self.trace_with(mode, |_, _, _| {})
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
        // Keep the public selector for source compatibility. All modes
        // now trace the same unmodified bytecode.
        let _ = mode;
        let mut hook = hook;
        let fetch = |pc| self.code.get(pc).copied().map(Decoded::from);
        let mut regs = [StackValue::EMPTY; 256];
        let mut pc = 0;
        loop {
            let d = fetch(pc).ok_or(MissingReturn)?;
            let i = d.word;
            if pc > 0 {
                hook(pc, i.0, regs[0].get().as_integer())
            }
            pc += 1;
            match d.op {
                OP_VARARGPREP => (),
                OP_LOADI => regs[d.a as usize].set(TValue::integer(i.sbx())),
                OP_LOADK => {
                    regs[d.a as usize].set(TValue::integer(self.constants[i.bx()].integer()?))
                }
                OP_ADD => {
                    let x = regs[d.b as usize].get().as_integer();
                    let y = regs[d.c as usize].get().as_integer();
                    if let (Some(x), Some(y)) = (x, y) {
                        regs[d.a as usize].set(TValue::integer(x.wrapping_add(y)));
                        pc += 1; // paired MMBIN is only executed on fallback
                    }
                }
                OP_MMBIN => return Err(Unsupported("__add metamethod")),
                OP_FORPREP => {
                    if forprep(&mut regs, d.a as usize)?

                    {
                        pc += i.bx() + 1
                    }
                }
                OP_FORLOOP => forloop(&mut regs, d, &mut pc)?,
                OP_RETURN if d.b as usize == 2 => {
                    return regs[d.a as usize]
                        .get()
                        .as_integer()
                        .ok_or(Unsupported("expected an integer result"));
                }
                OP_RETURN => return Err(Unsupported("expected one result")),
                op => return Err(Opcode { pc: pc - 1, op }),
            }
        }
    }
}

#[inline]
fn integer(regs: &[StackValue; 256], a: usize) -> Result<i64, ChunkError> {
    regs[a]
        .get()
        .as_integer()
        .ok_or(Unsupported("non-integer loop operand"))
}

fn forprep(regs: &mut [StackValue; 256], a: usize) -> Result<bool, ChunkError> {
    let init = integer(regs, a)?;
    let limit = integer(regs, a + 1)?;
    let step = integer(regs, a + 2)?;
    if step == 0 {
        return Err(Unsupported("zero for step"));
    }
    if (step > 0 && init > limit) || (step < 0 && init < limit) {
        return Ok(true);
    }
    // abs_diff and unsigned_abs cover [MIN,MAX] and the MIN step.
    let count = init.abs_diff(limit) / step.unsigned_abs();
    regs[a].set(TValue::integer(count as i64));
    regs[a + 1].set(TValue::integer(step));
    regs[a + 2].set(TValue::integer(init));
    Ok(false)
}

#[inline(always)]
fn forloop(regs: &mut [StackValue; 256], d: Decoded, pc: &mut usize) -> Result<(), ChunkError> {
    let [counter, step, index] = regs
        .as_mut_slice()
        .get_disjoint_mut([d.a as usize, d.a as usize + 1, d.a as usize + 2])
        .map_err(|_| InvalidOperand(*pc - 1))?;
    let count = counter
        .get()
        .as_integer()
        .ok_or(Unsupported("loop count"))? as u64;
    if count != 0 {
        let step = step.get().as_integer().ok_or(Unsupported("loop step"))?;
        let n = index.get().as_integer().ok_or(Unsupported("loop index"))?;
        counter.set(TValue::integer((count - 1) as i64));
        index.set(TValue::integer(n.wrapping_add(step)));
        *pc -= d.word.bx();
    }
    Ok(())
}

/// Host-state execution. No stack pointer or state reference is kept across
/// callbacks. The frame's function slot roots its closure and prototype.
#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) mod runtime {
    use super::*;
    use crate::core::ltm::*;
    use crate::{
        core::{
            ldo::{moveresults, luaD_call_c},
            lfunc::{LClosure, RuntimeProto},
            lhooks,
            lobject::{luaO_rawarith as primitive},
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
        let msg = if s.hooks.current.limit != 0 {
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
        let string = if s.hooks.current.limit != 0 {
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
        v.tt == (LUA_VSHRSTR | 64) && unsafe { v.string_view().unwrap().len() == 0 }
    }
    #[inline(never)]
    fn number_slot(s: &mut lua_State, at: usize, v: TValue) -> Result<usize, c_int> {
        let mut buf = [0; 64];
        let n = v.luaO_tostringbuff(&mut buf).ok_or_else(|| bad(s))?;
        let text = s.api_string(&buf[..n]).ok_or_else(|| memory(s))?;
        s.put(at, text);
        Ok(n)
    }
    pub(crate) unsafe fn luaV_concat(
        l: *mut lua_State,
        start: usize,
        n: usize,
    ) -> Result<(), c_int> {
        let mut end = start + n;
        if n == 0 {
            let s = unsafe { &mut *l };
            let v = s.api_string(b"").ok_or_else(|| memory(s))?;
            s.push(v);
            // lua_concat with zero operands only pushes an empty string.
            // A pending collection is checked for positive counts only.
            return Ok(());
        }
        // Fold from right to left. A metamethod sees unconverted numbers
        // when its operand pair cannot use primitive concatenation.
        while end > start + 1 {
            let s = unsafe { &mut *l };
            s.top = end;
            let left = s.slot(end - 2);
            let right = s.slot(end - 1);
            if !stringable(left) || !stringable(right) {
                let result = unsafe { luaT_trybinTM(l, left, right, TM_CONCAT) }?;
                unsafe { (*l).put(end - 2, result) };
                end -= 1;
                continue;
            }
            let mut len = if let Some(st) = unsafe { right.string_view() } {
                st.len()
            } else {
                number_slot(s, end - 1, right)?
            };
            if len == 0 && right.tt == (LUA_VSHRSTR | 64) {
                if left.string().is_none() {
                    number_slot(s, end - 2, left)?;
                }
                end -= 1;
            } else if empty_short(left) {
                s.put(end - 2, s.slot(end - 1));
                end -= 1;
            } else {
                let mut from = end - 1;
                // Scan a string run under one stack bounds check. End the
                // borrow before a numeric conversion can allocate.
                while from > start {
                    let mut other = None;
                    for slot in s.live_slots(start, from).iter().rev() {
                        let v = slot.get();
                        let Some(st) = (unsafe { v.string_view() }) else {
                            other = Some(v);
                            break;
                        };
                        from -= 1;
                        let Some(total) = len.checked_add(st.len()) else {
                            return Err(memory(s));
                        };
                        len = total;
                    }
                    let Some(number) = other.filter(|v| v.tt & 15 == LUA_TNUMBER) else {
                        break;
                    };
                    from -= 1;
                    let size = number_slot(s, from, number)?;
                    len = len.checked_add(size).ok_or_else(|| memory(s))?;
                }
                let text = s.luaS_join(from, end, len).ok_or_else(|| memory(s))?;
                s.put(from, text);
                end = from + 1;
            }
        }
        let s = unsafe { &mut *l };
        s.top = end;
        s.luaC_checkGC();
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
    #[inline(always)]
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
    pub(crate) use execute::{luaV_execute,luaV_resume};
}
