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

#[cfg(any(feature = "c-api", feature = "rust-api"))]
mod integers;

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
    /// Count hooks start after VARARGPREP and still observe predicted opcodes.
    pub fn trace_with(
        &self,
        mode: Dispatch,
        hook: impl FnMut(usize, u32, Option<i64>),
    ) -> Result<i64, ChunkError> {
        match mode {
            Dispatch::CachedLoop => self.luaV_execute::<false, false, true>(hook),
            Dispatch::Compact => self.luaV_execute::<false, false, false>(hook),
            Dispatch::Decoded => self.luaV_execute::<true, false, false>(hook),
            Dispatch::Predict => self.luaV_execute::<false, true, false>(hook),
            Dispatch::DecodedPredict => self.luaV_execute::<true, true, false>(hook),
        }
    }
    fn luaV_execute<const PRE: bool, const PREDICT: bool, const CACHE: bool>(
        &self,
        mut hook: impl FnMut(usize, u32, Option<i64>),
    ) -> Result<i64, ChunkError> {
        let mut decoded = Vec::new();
        if PRE {
            decoded
                .try_reserve_exact(self.code.len())
                .map_err(|_| OutOfMemory)?;
            decoded.extend(self.code.iter().copied().map(Decoded::from));
        }
        let fetch = |pc: usize| {
            if PRE {
                decoded.get(pc).copied()
            } else {
                self.code.get(pc).copied().map(Decoded::from)
            }
        };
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
                        || (CACHE && self.cached_loop(&mut regs, pc, i, &mut hook)?)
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
            // Avoid a full switch for a following loop backedge. The check
            // applies to any predecessor and does not recognize a program.
            if PREDICT
                && let Some(next) = fetch(pc)
                && next.op == OP_FORLOOP
            {
                hook(pc, next.word.0, regs[0].get().as_integer());
                pc += 1;
                forloop(&mut regs, next, &mut pc)?;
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

impl Proto {
    /// Only straight-line, fully integer bodies can keep their control values
    /// in locals. Prove this before modifying any register. Otherwise use the
    /// normal interpreter. The observer cannot mutate or suspend this frame.
    fn cached_loop(
        &self,
        regs: &mut [StackValue; 256],
        start: usize,
        prep: Instruction,
        hook: &mut impl FnMut(usize, u32, Option<i64>),
    ) -> Result<bool, ChunkError> {
        let a = prep.a();
        let end = start + prep.bx();
        let body = &self.code[start..end];
        let mut known = [false; 256];
        for (k, reg) in known.iter_mut().zip(regs.iter()) {
            *k = reg.get().as_integer().is_some();
        }
        let mut ops = vec![];
        ops.try_reserve_exact(body.len()).map_err(|_| OutOfMemory)?;
        for (offset, &i) in body.iter().enumerate() {
            match i.op() {
                OP_MMBIN => continue,
                OP_LOADK | OP_LOADI => (),
                OP_ADD if known[i.b()] && known[i.c()] => (),
                _ => return Ok(false),
            }
            if (a..=a + 2).contains(&i.a()) {
                return Ok(false);
            }
            known[i.a()] = true;
            ops.push((start + offset, Decoded::from(i)));
        }
        let mut count = integer(regs, a)? as u64;
        let step = integer(regs, a + 1)?;
        let mut idx = integer(regs, a + 2)?;
        loop {
            for &(pc, d) in &ops {
                hook(pc, d.word.0, regs[0].get().as_integer());
                let val = match d.op {
                    OP_LOADI => d.word.sbx(),
                    OP_LOADK => self.constants[d.word.bx()].integer()?,
                    OP_ADD => {
                        integer(regs, d.b as usize)?.wrapping_add(integer(regs, d.c as usize)?)
                    }
                    _ => return Err(InvalidOperand(pc)),
                };
                regs[d.a as usize].set(TValue::integer(val));
            }
            hook(end, self.code[end].0, regs[0].get().as_integer());
            if count == 0 {
                break;
            }
            count -= 1;
            idx = idx.wrapping_add(step);
            regs[a].set(TValue::integer(count as i64));
            regs[a + 2].set(TValue::integer(idx));
        }
        Ok(true)
    }
}

/// Host-state execution. No stack pointer or state reference is kept across
/// callbacks. The frame's function slot roots its closure and prototype.
#[cfg(any(feature = "c-api", feature = "rust-api"))]
pub(crate) mod runtime {
    use super::*;
    use crate::core::ltm::*;
    use crate::{
        core::{
            ldo::{CallInfo, copy_results, luaD_call_c},
            lfunc::{Captures, LClosure, RuntimeProto},
            lhooks,
            lobject::{bitwise, integer_divmod, luaO_rawarith as primitive},
            lstate::lua_State,
            ltable::Table,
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

    #[derive(Clone, Copy)]
    enum NumericOp<'a> {
        Add(u8, u8, u8),
        AddFI(u8, u8, u8),
        AddIF(u8, u8, u8),
        AddFF(u8, u8, u8),
        Indexed(u8, u8, &'a Table),
        IndexedFloat(u8, u8, &'a Table),
        IndexedAdd(u8, u8, u8, u8, &'a Table),
        Read(u8, i64, &'a [i64]),
        ReadAdd(u8, u8, u8, i64, &'a [i64]),
        MoveAdd(u8, u8, u8, u8),
        LoadAdd(u8, u8, u8, i64),
        Move(u8, u8),
        Load(u8, i64),
        MovePair(u8, u8, u8, u8),
        MovePairAdd(u8, u8, u8, u8, u8),
        Integer(u8, u8, u8, u8),
        IntegerK(u8, u8, u8, i64),
    }

    fn bits(v: TValue) -> i64 {
        v.as_integer()
            .unwrap_or_else(|| v.number().unwrap().to_bits() as i64)
    }

    #[derive(Clone, Copy)]
    struct NumericField {
        owner: *mut Table,
        key: TValue,
        tag: u8,
        written: bool,
    }

    // Captures used as block inputs must be invariant. A closure can
    // refer back to any register of this activation via an open upvalue.
    // The final dirty-register check rejects writes through all aliases.
    fn block_capture(
        s: &lua_State,
        function: TValue,
        index: usize,
        base: usize,
        control: usize,
        frozen: &mut [bool],
    ) -> Option<TValue> {
        let closure = function.lua_closure()?;
        // SAFETY: the function, upvalue and any thread owning the cell are
        // rooted by the live activation. Analysis does not call Lua or GC.
        let up = unsafe { LClosure::captures(closure).get(index) }?;
        let cell = up.upval()?;
        if let Some(level) = unsafe { (*cell).local_slot(s) }
            && let Some(r) = level.checked_sub(base)
        {
            if (control..=control + 2).contains(&r) {
                return None;
            }
            *frozen.get_mut(r)? = true;
        }
        s.read_upval(up)
    }

    /// Resolve a short key through table-only delegation. Existing numeric
    /// slots cannot invoke a metamethod on replacement. A table or a function
    /// in the delegation chain can never be overwritten by a numeric store.
    fn field_register(
        s: &lua_State,
        mut object: TValue,
        key: TValue,
        event: usize,
        fields: &mut [Option<NumericField>],
        scratch: &mut [i64],
    ) -> Option<(u8, u8)> {
        if key.tt != (LUA_VSHRSTR | 64) {
            return None;
        }
        for _ in 0..MAXTAGLOOP {
            let owner = object.table()?;
            let value = unsafe { (*owner).luaH_getshort(key) };
            if value.tt == LUA_TNIL {
                object = s.luaT_gettmbyobj(object, event)?;
                continue;
            }
            value.number()?;
            // Extra registers follow the real frame slots. Different source
            // registers or metatables can resolve to the very same table key.
            let slots = 256 - scratch.len();
            for (i, (entry, cell)) in fields.iter_mut().zip(scratch.iter_mut()).enumerate() {
                if let Some(field) = entry {
                    if field.owner != owner || !field.key.raw_equal(key) {
                        continue;
                    }
                    field.written |= event == TM_NEWINDEX;
                } else {
                    *cell = bits(value);
                    *entry = Some(NumericField {
                        owner,
                        key,
                        tag: value.tt,
                        written: event == TM_NEWINDEX,
                    });
                }
                return Some(((slots + i) as u8, value.tt));
            }
            return None;
        }
        None
    }

    // Translate a straight-line hidden-vararg leaf to numeric block operations.
    // PF_VATAB is deliberately excluded: its table must always be allocated.
    // Use separate scratch registers past the caller and numeric field cache.
    #[inline(never)]
    fn hidden_leaf(
        p: &RuntimeProto,
        args: &[bool],
        first: usize,
        scratch: usize,
        ops: &mut [NumericOp<'_>],
        len: &mut usize,
    ) -> Option<NumericOp<'static>> {
        let fixed = usize::from(p.params);
        let slots = usize::from(p.slots);
        if fixed > args.len() || slots > 32 || scratch + slots > 256 || fixed >= slots {
            return None;
        }
        let temp = |r: usize| (scratch + r) as u8;
        let mut known = [false; 32];
        let mut ix = 0;
        while let Some(&i) = p.code.get(ix) {
            let a = i.a();
            let b = i.b();
            let c = i.c();
            if a >= slots {
                return None;
            }
            let reg = |r: usize| {
                if r < fixed && args[r] {
                    Some((first + r) as u8)
                } else if r < slots && known[r] {
                    Some(temp(r))
                } else {
                    None
                }
            };
            let op = match i.op() {
                OP_VARARGPREP if ix == 0 => {
                    ix += 1;
                    continue;
                }
                OP_RETURN if b == 2 && i.0 & (1 << 15) == 0 => {
                    return Some(NumericOp::Move((first - 1) as u8, reg(a)?));
                }
                OP_RETURN1 => return Some(NumericOp::Move((first - 1) as u8, reg(a)?)),
                _ if a < fixed => return None,
                OP_MOVE => NumericOp::Move(temp(a), reg(b)?),
                OP_LOADI | OP_LOADK => {
                    let key = if i.op() == OP_LOADI {
                        TValue::integer(i.sbx())
                    } else {
                        *p.constants.get(i.bx())?
                    };
                    if let Some(&read) = p.code.get(ix + 1)
                        && read.op() == OP_GETVARG
                        && read.a() == a
                        && read.c() == a
                    {
                        ix += 1;
                        if let Some(k) = key.as_integer() {
                            let arg =
                                fixed.checked_add(usize::try_from(k).ok()?.checked_sub(1)?)?;
                            if !*args.get(arg)? {
                                return None;
                            }
                            NumericOp::Move(temp(a), (first + arg) as u8)
                        } else if key
                            .string()
                            // SAFETY: the live prototype owns its constants.
                            .is_some_and(|p| unsafe { string_view(p).as_bytes() == b"n" })
                        {
                            NumericOp::Load(temp(a), (args.len() - fixed) as i64)
                        } else {
                            return None;
                        }
                    } else {
                        NumericOp::Load(temp(a), key.as_integer()?)
                    }
                }
                OP_ADD | OP_SUB | OP_MUL => {
                    ix += 1;
                    let m = p.code.get(ix)?;
                    if m.op() != OP_MMBIN
                        || m.a() != b
                        || m.b() != c
                        || m.c() != TM_ADD + usize::from(i.op() - OP_ADD)
                    {
                        return None;
                    }
                    NumericOp::Integer(i.op(), temp(a), reg(b)?, reg(c)?)
                }
                _ => return None,
            };
            *ops.get_mut(*len)? = op;
            *len += 1;
            known[a] = true;
            ix += 1;
        }
        None
    }

    /// Prove stable input tags across the backedge and no allocation, calls
    /// or suspension. Dirty registers and numeric fields are committed only
    /// if every guard has succeeded.
    #[inline(never)]
    fn run_numeric_block(
        s: &mut lua_State,
        p: &crate::core::lfunc::RuntimeProto,
        base: usize,
        pc: usize,
        prep: Instruction,
    ) -> bool {
        let a = prep.a();
        let control = s.slot(base + a);
        let float_loop = control.tt == LUA_VNUMFLT;
        if float_loop {
            let end = control.number().unwrap();
            let Some(step) = s.slot(base + a + 1).number() else {
                return false;
            };
            let Some(start) = s.slot(base + a + 2).number() else {
                return false;
            };
            // This estimate only decides whether to analyze the block.
            // Never turn a floating-point loop into a counted loop.
            let estimate = (end - start) / step;
            if !estimate.is_finite() || estimate < 32.0 {
                return false;
            }
        } else if !control.as_integer().is_some_and(|v| v as u64 >= 32) {
            return false;
        }
        let end = pc + prep.bx();
        if !p
            .code
            .get(end)
            .is_some_and(|i| i.op() == OP_FORLOOP && i.a() == a && i.bx() == prep.bx() + 1)
        {
            return false;
        }
        const BLOCK_LIMIT: usize = 32;
        let mut ops = [NumericOp::Move(0, 0); BLOCK_LIMIT];
        let mut fields = [None; BLOCK_LIMIT];
        let mut values = [0i64; 256];
        let mut tag = [LUA_TNIL; 256];
        let mut dirty = [false; 256];
        let mut input = [false; 256];
        let slots = usize::from(p.slots);
        for r in 0..slots {
            let v = s.slot(base + r);
            tag[r] = v.tt;
            if v.number().is_some() {
                values[r] = bits(v);
            }
        }
        let mut initial = tag;
        if tag[a + 1] != control.tt || tag[a + 2] != control.tt {
            return false;
        }
        let count = values[a];
        let mut frozen = [false; 256];
        let mut ix = pc;
        let mut len = 0;
        while ix < end {
            let d = Decoded::from(p.code[ix]);
            let dest = usize::from(d.a);
            if len >= ops.len() || dest >= slots || (a..=a + 2).contains(&dest) {
                return false;
            }
            let (x, y) = (d.b as usize, d.c as usize);
            let unused = !input[dest] && !dirty[dest];
            let mut needs = |r: usize| input[r] |= !dirty[r];
            let (op, tt) = match d.op {
                OP_LOADI => (NumericOp::Load(d.a, d.word.sbx()), LUA_TNUMBER),
                OP_LOADF => (
                    NumericOp::Load(d.a, (d.word.sbx() as f64).to_bits() as i64),
                    LUA_VNUMFLT,
                ),
                OP_LOADK => {
                    let Some(&v) = p
                        .constants
                        .get(d.word.bx())
                        .filter(|v| v.number().is_some())
                    else {
                        return false;
                    };
                    (NumericOp::Load(d.a, bits(v)), v.tt)
                }
                OP_MOVE if matches!(tag[x], LUA_TNUMBER | LUA_VNUMFLT) => {
                    needs(x);
                    (NumericOp::Move(d.a, d.b), tag[x])
                }
                // A numeric leaf called through an invariant local has no
                // observable frame when hooks are disabled. Only accept a
                // contiguous argument list at the very end of the frame.
                OP_MOVE if !s.hooks.enabled() && x < dest && !dirty[x] && dest > a + 2 => {
                    let Some(cl) = s.slot(base + x).lua_closure() else {
                        return false;
                    };
                    let proto = unsafe { &*(*cl).prototype };
                    // Hidden lists require the caller slot and value-stack
                    // room a real frame would have needed. Observable frame
                    // growth, captures and pending closes stay in dispatch.
                    let hidden = proto.flags == PF_VAHID;
                    let argc = if hidden {
                        if !s.calls.has_space()
                            || s.top != base + slots
                            || !s.has_space(1 + usize::from(proto.slots))
                            || !s.openupval.is_null()
                            || s.tbclist() >= base
                        {
                            return false;
                        }
                        slots - dest - 1
                    } else {
                        usize::from(proto.params)
                    };
                    if dest + 1 + argc != slots || ix + 1 + argc >= end || len + argc >= ops.len() {
                        return false;
                    }
                    let call = p.code[ix + 1 + argc];
                    if call.op() != OP_CALL
                        || call.a() != dest
                        || call.b() != argc + 1
                        || call.c() != 2
                    {
                        return false;
                    }
                    frozen[x] = true;
                    // False denotes a nil hole. Count every argument, but
                    // never compile arithmetic on a hole as integer zero.
                    // The block capacity check above bounds argc.
                    let mut args = [true; BLOCK_LIMIT];
                    for (j, present) in args[..argc].iter_mut().enumerate() {
                        let arg = p.code[ix + 1 + j];
                        let r = dest + 1 + j;
                        if arg.a() != r {
                            return false;
                        }
                        ops[len] = match arg.op() {
                            OP_MOVE if arg.b() < dest && tag[arg.b()] == LUA_TNUMBER => {
                                needs(arg.b());
                                NumericOp::Move(r as u8, arg.b() as u8)
                            }
                            OP_LOADI => NumericOp::Load(r as u8, arg.sbx()),
                            OP_LOADNIL if hidden && arg.b() == 0 => {
                                *present = false;
                                continue;
                            }
                            _ => return false,
                        };
                        len += 1;
                    }
                    let reg = |n: usize| (dest + 1 + n) as u8;
                    let op = if hidden {
                        let Some(op) = hidden_leaf(
                            proto,
                            &args[..argc],
                            dest + 1,
                            slots + fields.len(),
                            &mut ops,
                            &mut len,
                        ) else {
                            return false;
                        };
                        if len >= ops.len() {
                            return false;
                        }
                        op
                    } else {
                        let Some(leaf) = proto.leaf() else {
                            return false;
                        };
                        match leaf.op() {
                            OP_SETUPVAL => {
                                // The cached accumulator leaf updates a captured
                                // integer. A cell open in this caller aliases an
                                // ordinary register, so stage both writes in the
                                // existing numeric block. Closed and foreign cells
                                // still need write_upval and its barriers.
                                let Some(up) = (unsafe { LClosure::captures(cl).get(leaf.b()) })
                                else {
                                    return false;
                                };
                                let Some(cell) = up.upval() else { return false };
                                let Some(r) = unsafe { (*cell).local_slot(s) }
                                    .and_then(|level| level.checked_sub(base))
                                else {
                                    return false;
                                };
                                if r >= dest
                                    || (a..=a + 2).contains(&r)
                                    || tag[r] != LUA_TNUMBER
                                    || len + 1 >= ops.len()
                                {
                                    return false;
                                }
                                needs(r);
                                dirty[r] = true;
                                ops[len] = NumericOp::Add(r as u8, r as u8, reg(0));
                                len += 1;
                                NumericOp::Move(d.a, r as u8)
                            }
                            OP_GETUPVAL => {
                                let Some(k) = block_capture(
                                    s,
                                    s.slot(base + x),
                                    leaf.b(),
                                    base,
                                    a,
                                    &mut frozen[..slots],
                                )
                                .and_then(TValue::as_integer) else {
                                    return false;
                                };
                                NumericOp::IntegerK(OP_ADD, d.a, reg(0), k)
                            }
                            OP_RETURN1 => NumericOp::Move(d.a, reg(leaf.a())),
                            OP_LOADI => NumericOp::Load(d.a, leaf.sbx()),
                            OP_ADDI => NumericOp::IntegerK(
                                OP_ADD,
                                d.a,
                                reg(leaf.b()),
                                leaf.c() as i64 - 127,
                            ),
                            OP_ADD => NumericOp::Add(d.a, reg(leaf.b()), reg(leaf.c())),
                            _ => return false,
                        }
                    };
                    // Returning one value clears all argument slots.
                    tag[dest + 1..slots].fill(LUA_TNIL);
                    dirty[dest + 1..slots].fill(true);
                    ix += argc + 1;
                    (op, LUA_TNUMBER)
                }
                OP_GETFIELD | OP_GETTABUP | OP_GETUPVAL | OP_SETFIELD => {
                    let read = d.op != OP_SETFIELD;
                    let event = if read { TM_INDEX } else { TM_NEWINDEX };
                    let mut object = if matches!(d.op, OP_GETTABUP | OP_GETUPVAL) {
                        let Some(value) =
                            block_capture(s, s.slot(base - 1), x, base, a, &mut frozen[..slots])
                        else {
                            return false;
                        };
                        value
                    } else {
                        let r = if read { x } else { dest };
                        if r >= slots || dirty[r] {
                            return false;
                        }
                        needs(r);
                        s.slot(base + r)
                    };
                    // A chain can reuse its temporary register for a series
                    // of table reads. Only the final numeric write is live.
                    // Intermediate keys contain tables and cannot alias any
                    // of the same-tag numeric writes accepted by this block.
                    let mut key_index = if read { y } else { x };
                    let mut bare = d.op == OP_GETUPVAL;
                    while read && ix + 1 < end {
                        let next = p.code[ix + 1];
                        if next.op() != OP_GETFIELD || next.a() != dest || next.b() != dest {
                            break;
                        }
                        if !bare {
                            let Some(&k) = p.constants.get(key_index) else {
                                return false;
                            };
                            if k.tt != (LUA_VSHRSTR | 64) {
                                return false;
                            }
                            let Some(t) = luaV_fastget(object, k) else {
                                return false;
                            };
                            object = t;
                        }
                        if object.table().is_none() {
                            return false;
                        }
                        bare = false;
                        key_index = next.c();
                        ix += 1;
                    }
                    if bare {
                        return false;
                    }
                    let Some(&key) = p.constants.get(key_index) else {
                        return false;
                    };
                    let Some((slot, kind)) =
                        field_register(s, object, key, event, &mut fields, &mut values[slots..])
                    else {
                        return false;
                    };
                    if !read {
                        ops[len] = if d.word.0 & (1 << 15) != 0 {
                            let Some(&v) = p.constants.get(y).filter(|v| v.tt == kind) else {
                                return false;
                            };
                            NumericOp::Load(slot, bits(v))
                        } else {
                            if y >= slots || tag[y] != kind {
                                return false;
                            }
                            needs(y);
                            NumericOp::Move(slot, d.c)
                        };
                        len += 1;
                        ix += 1;
                        continue;
                    }
                    (NumericOp::Move(d.a, slot), kind)
                }
                OP_GETTABLE
                    if x < slots
                        && !dirty[x]
                        && y < slots
                        && tag[y] == LUA_TNUMBER
                        && (dirty[y] || y == a + 2) =>
                {
                    frozen[x] = true;
                    needs(y);
                    let Some(t) = s.slot(base + x).table() else {
                        return false;
                    };
                    // SAFETY: the stack roots this table. Block execution only
                    // writes scratch slots, and all borrows end before commit.
                    let table = unsafe { &*t };
                    let first = values[a + 2];
                    let step = values[a + 1];
                    let span = if !float_loop
                        && y == a + 2
                        && step.unsigned_abs() == 1
                        && count as u64 <= i32::MAX as u64
                        && let Some(last) = first.checked_add(count * step)
                    {
                        let lo = first.min(last);
                        table
                            .integer_span(lo, first.max(last))
                            .map(|data| (lo, data))
                    } else {
                        None
                    };
                    match span {
                        Some((lo, data)) => (NumericOp::Read(d.a, lo, data), LUA_TNUMBER),
                        // Choose a speculative result type. Every actual
                        // read below must have that exact tag. A mismatch
                        // discards the entire block before any VM write.
                        None if table.luaH_getint(1).tt == LUA_VNUMFLT => {
                            (NumericOp::IndexedFloat(d.a, d.c, table), LUA_VNUMFLT)
                        }
                        None => (NumericOp::Indexed(d.a, d.c, table), LUA_TNUMBER),
                    }
                }
                OP_GETI | OP_GETTABLE if x < slots && !dirty[x] => {
                    // Only short string fields can be written in this block.
                    // Freeze both inputs through the final dirty-register check.
                    // A miss or a metamethod must stay in normal dispatch.
                    let key = if d.op == OP_GETI {
                        TValue::integer(y as i64)
                    } else {
                        if y >= slots
                            || dirty[y]
                            || (a..=a + 2).contains(&y)
                            || tag[y] != LUA_TNUMBER
                        {
                            return false;
                        }
                        frozen[y] = true;
                        s.slot(base + y)
                    };
                    frozen[x] = true;
                    let Some(v) =
                        luaV_fastget(s.slot(base + x), key).filter(|v| v.number().is_some())
                    else {
                        return false;
                    };
                    (NumericOp::Load(d.a, bits(v)), v.tt)
                }
                OP_UNM | OP_BNOT if tag[x] == LUA_TNUMBER => {
                    needs(x);
                    (NumericOp::IntegerK(d.op, d.a, d.b, 0), LUA_TNUMBER)
                }
                OP_SUB | OP_MUL | OP_ADDI..=OP_MODK | OP_BAND..=OP_SHR | OP_IDIVK..=OP_SHRI
                    if tag[x] == LUA_TNUMBER =>
                {
                    // Require stable integer operands, a matching fallback
                    // instruction and a nonzero constant divisor. Otherwise
                    // use ordinary dispatch at the original instruction.
                    ix += 1;
                    if ix >= end {
                        return false;
                    }
                    let m = p.code[ix];
                    if m.a() != x {
                        return false;
                    }
                    needs(x);
                    let event = |op| TM_ADD + usize::from(op - OP_ADD);
                    let op = match d.op {
                        OP_SUB | OP_MUL | OP_BAND..=OP_SHR
                            if m.op() == OP_MMBIN
                                && m.b() == y
                                && m.c() == event(d.op)
                                && tag[y] == LUA_TNUMBER =>
                        {
                            needs(y);
                            NumericOp::Integer(d.op, d.a, d.b, d.c)
                        }
                        OP_ADDI
                            if m.op() == OP_MMBINI
                                && ((m.c() == event(OP_ADD) && m.b() == y)
                                    || (m.c() == event(OP_SUB)
                                        && m.b() as i64 - 127 == 127 - y as i64)) =>
                        {
                            // Subtraction of a small constant can add its negation.
                            NumericOp::IntegerK(OP_ADD, d.a, d.b, i64::from(d.c) - 127)
                        }
                        OP_ADDK..=OP_MODK | OP_IDIVK..=OP_BXORK
                            if m.op() == OP_MMBINK && m.b() == y =>
                        {
                            let op = d.op - OP_ADDK + OP_ADD;
                            if m.c() != event(op) {
                                return false;
                            }
                            let Some(k) = p.constants.get(y).and_then(|v| v.as_integer()) else {
                                return false;
                            };
                            if matches!(op, OP_MOD | OP_IDIV) && k == 0 {
                                return false;
                            }
                            if op == OP_MOD && k > 0 && k & (k - 1) == 0 {
                                NumericOp::IntegerK(OP_BAND, d.a, d.b, k - 1)
                            } else {
                                NumericOp::IntegerK(op, d.a, d.b, k)
                            }
                        }
                        OP_SHLI if m.op() == OP_MMBINI && m.c() == event(OP_SHL) && m.b() == y => {
                            NumericOp::IntegerK(OP_SHLI, d.a, d.b, i64::from(d.c) - 127)
                        }
                        OP_SHRI
                            if m.op() == OP_MMBINI
                                && ((m.c() == event(OP_SHR) && m.b() == y)
                                    || (m.c() == event(OP_SHL)
                                        && m.b() as i64 - 127 == 127 - y as i64)) =>
                        {
                            // Left shifts by constants can use a negative right shift.
                            NumericOp::IntegerK(OP_SHR, d.a, d.b, i64::from(d.c) - 127)
                        }
                        _ => return false,
                    };
                    (op, LUA_TNUMBER)
                }
                OP_ADD => {
                    ix += 1;
                    if ix >= end {
                        return false;
                    }
                    let m = p.code[ix];
                    if m.op() != OP_MMBIN || m.a() != x || m.b() != y || m.c() != 6 {
                        return false;
                    }
                    // An integer first used as the accumulator of a float
                    // sum converts exactly once, just before the first add.
                    // Never promote an earlier read or a loop-control slot.
                    if unused
                        && tag[dest] == LUA_TNUMBER
                        && ((x == dest && tag[y] == LUA_VNUMFLT)
                            || (y == dest && tag[x] == LUA_VNUMFLT))
                    {
                        values[dest] = (values[dest] as f64).to_bits() as i64;
                        initial[dest] = LUA_VNUMFLT;
                        tag[dest] = LUA_VNUMFLT;
                    }
                    needs(x);
                    needs(y);
                    match (tag[x], tag[y]) {
                        (LUA_TNUMBER, LUA_TNUMBER) => (NumericOp::Add(d.a, d.b, d.c), LUA_TNUMBER),
                        (LUA_VNUMFLT, LUA_TNUMBER) => {
                            (NumericOp::AddFI(d.a, d.b, d.c), LUA_VNUMFLT)
                        }
                        (LUA_TNUMBER, LUA_VNUMFLT) => {
                            (NumericOp::AddIF(d.a, d.b, d.c), LUA_VNUMFLT)
                        }
                        (LUA_VNUMFLT, LUA_VNUMFLT) => {
                            (NumericOp::AddFF(d.a, d.b, d.c), LUA_VNUMFLT)
                        }
                        _ => return false,
                    }
                }
                _ => return false,
            };
            ops[len] = op;
            tag[dest] = tt;
            dirty[dest] = true;
            ix += 1;
            len += 1;
        }
        if (0..slots).any(|r| (frozen[r] && dirty[r]) || (input[r] && tag[r] != initial[r])) {
            return false;
        }
        // Fuse a load feeding an integer add only after the entire block
        // and both operand tags have been validated. Retain both writes:
        // the loaded register can alias either operand or the destination.
        let mut emitted = 0;
        for i in 0..len {
            let op = ops[i];
            // Preserve assignment order even when the second move reads
            // or overwrites the first move's destination.
            if let NumericOp::Move(to, from) = op
                && emitted != 0
                && let NumericOp::Move(r, src) = ops[emitted - 1]
            {
                ops[emitted - 1] = NumericOp::MovePair(r, src, to, from);
                continue;
            }
            if let NumericOp::Add(to, x, y) = op
                && emitted != 0
            {
                let other = |load| {
                    if load == x {
                        Some(y)
                    } else {
                        (load == y).then_some(x)
                    }
                };
                let previous = &mut ops[emitted - 1];
                let fused = match *previous {
                    // Integer addition is commutative. Keep both argument
                    // writes in order, even when their registers alias.
                    NumericOp::MovePair(r, src, t, from)
                        if (r == x && t == y) || (r == y && t == x) =>
                    {
                        Some(NumericOp::MovePairAdd(r, src, t, from, to))
                    }
                    NumericOp::Indexed(r, key, table) => {
                        other(r).map(|src| NumericOp::IndexedAdd(r, to, src, key, table))
                    }
                    NumericOp::Read(r, lo, data) => {
                        other(r).map(|src| NumericOp::ReadAdd(r, to, src, lo, data))
                    }
                    NumericOp::Move(r, from) => {
                        other(r).map(|src| NumericOp::MoveAdd(r, to, src, from))
                    }
                    NumericOp::Load(r, v) => other(r).map(|src| NumericOp::LoadAdd(r, to, src, v)),
                    _ => None,
                };
                if let Some(fused) = fused {
                    *previous = fused;
                    continue;
                }
            }
            ops[emitted] = op;
            emitted += 1;
        }
        let len = emitted;
        fn float(v: i64) -> f64 {
            f64::from_bits(v as u64)
        }
        #[inline(always)]
        fn integer_op(op: u8, x: i64, y: i64) -> i64 {
            match op {
                OP_ADD => x.wrapping_add(y),
                OP_SUB => x.wrapping_sub(y),
                OP_MUL => x.wrapping_mul(y),
                OP_UNM => x.wrapping_neg(),
                OP_MOD | OP_IDIV => integer_divmod(op, x, y),
                OP_SHLI => bitwise(OP_SHL, y, x),
                _ => bitwise(op, x, y),
            }
        }
        #[inline(always)]
        fn execute(ops: &[NumericOp<'_>], values: &mut [i64; 256], idx: i64) -> bool {
            for op in ops {
                match *op {
                    NumericOp::Move(to, from) => values[to as usize] = values[from as usize],
                    NumericOp::MovePair(r, src, to, from) => {
                        values[r as usize] = values[src as usize];
                        values[to as usize] = values[from as usize];
                    }
                    NumericOp::MovePairAdd(r, src, t, from, to) => {
                        values[r as usize] = values[src as usize];
                        values[t as usize] = values[from as usize];
                        values[to as usize] = values[r as usize].wrapping_add(values[t as usize]);
                    }
                    NumericOp::Load(to, n) => values[to as usize] = n,
                    NumericOp::IndexedFloat(to, key, table) => {
                        let Some(v) = table.luaH_getint(values[key as usize]).as_float() else {
                            return false;
                        };
                        values[to as usize] = v.to_bits() as i64;
                    }
                    NumericOp::Indexed(to, key, table) => {
                        // On a miss or type change discard the entire speculative
                        // block. Normal dispatch handles __index and arithmetic.
                        let Some(n) = table.luaH_getint(values[key as usize]).as_integer() else {
                            return false;
                        };
                        values[to as usize] = n;
                    }
                    NumericOp::IndexedAdd(r, to, src, key, table) => {
                        let Some(v) = table.luaH_getint(values[key as usize]).as_integer() else {
                            return false;
                        };
                        values[r as usize] = v;
                        values[to as usize] = v.wrapping_add(values[src as usize]);
                    }
                    NumericOp::Read(to, lo, data) => {
                        values[to as usize] = data[(idx - lo) as usize]
                    }
                    NumericOp::ReadAdd(r, to, src, lo, data) => {
                        let v = data[(idx - lo) as usize];
                        values[r as usize] = v;
                        values[to as usize] = v.wrapping_add(values[src as usize]);
                    }
                    NumericOp::MoveAdd(r, to, src, from) => {
                        let v = values[from as usize];
                        values[r as usize] = v;
                        values[to as usize] = v.wrapping_add(values[src as usize]);
                    }
                    NumericOp::LoadAdd(r, to, src, v) => {
                        values[r as usize] = v;
                        values[to as usize] = v.wrapping_add(values[src as usize]);
                    }
                    NumericOp::AddFI(to, x, y) => {
                        values[to as usize] =
                            (float(values[x as usize]) + values[y as usize] as f64).to_bits() as i64
                    }
                    NumericOp::AddIF(to, x, y) => {
                        values[to as usize] =
                            (values[x as usize] as f64 + float(values[y as usize])).to_bits() as i64
                    }
                    NumericOp::AddFF(to, x, y) => {
                        values[to as usize] =
                            (float(values[x as usize]) + float(values[y as usize])).to_bits() as i64
                    }
                    NumericOp::Integer(op, to, x, y) => {
                        values[to as usize] =
                            integer_op(op, values[x as usize], values[y as usize]);
                    }
                    NumericOp::IntegerK(op, to, x, k) => {
                        values[to as usize] = integer_op(op, values[x as usize], k);
                    }
                    NumericOp::Add(to, x, y) => {
                        values[to as usize] = values[x as usize].wrapping_add(values[y as usize])
                    }
                }
            }
            true
        }
        #[inline(always)]
        fn run(ops: &[NumericOp<'_>], values: &mut [i64; 256], a: usize, float_loop: bool) -> bool {
            let count = values[a];
            if float_loop {
                let end = float(count);
                let step = float(values[a + 1]);
                let mut idx = float(values[a + 2]);
                loop {
                    if crate::CLI_INTERRUPT.load(std::sync::atomic::Ordering::Relaxed) {
                        break;
                    }
                    if !execute(ops, values, idx.to_bits() as i64) {
                        return false;
                    }
                    let next = idx + step;
                    let within = if step > 0.0 { next <= end } else { end <= next };
                    if !within {
                        break;
                    }
                    idx = next;
                    values[a + 2] = next.to_bits() as i64;
                }
            } else {
                let mut remaining = count as u64;
                let step = values[a + 1];
                let mut idx = values[a + 2];
                loop {
                    if !execute(ops, values, idx) {
                        return false;
                    }
                    if remaining == 0
                        || (remaining & 1023 == 0
                            && crate::CLI_INTERRUPT.load(std::sync::atomic::Ordering::Relaxed))
                    {
                        break;
                    }
                    remaining -= 1;
                    idx = idx.wrapping_add(step);
                    values[a] = remaining as i64;
                    values[a + 2] = idx;
                }
            }
            true
        }
        // In a single reduction the validator excludes writes to all three
        // control slots. Keep the accumulator local, polling for interruption
        // on exactly the same iterations as the general integer loop.
        #[inline(always)]
        fn reduce(
            values: &mut [i64; 256],
            a: usize,
            to: u8,
            mut add: impl FnMut(i64, i64) -> i64,
        ) -> bool {
            let mut sum = values[usize::from(to)];
            let mut remaining = values[a] as u64;
            let step = values[a + 1];
            let mut idx = values[a + 2];
            loop {
                // Run up to the next poll without a branch per addition.
                // Keep the boundary iteration separate so a full unsigned
                // range never needs remaining + 1 and the last index stays
                // visible. Floating-point folds retain their original order.
                let span = remaining & 1023;
                for _ in 0..span {
                    sum = add(sum, idx);
                    idx = idx.wrapping_add(step);
                }
                remaining -= span;
                sum = add(sum, idx);
                if remaining == 0 || crate::CLI_INTERRUPT.load(std::sync::atomic::Ordering::Relaxed)
                {
                    break;
                }
                remaining -= 1;
                idx = idx.wrapping_add(step);
            }
            values[usize::from(to)] = sum;
            values[a] = remaining as i64;
            values[a + 2] = idx;
            true
        }
        // An inlined integer accumulator can have argument and result
        // moves on either side of the add. Track where each surviving
        // value came from, including overwritten and aliased registers.
        // Only the accumulator itself may carry state across iterations.
        #[inline(never)]
        fn sum_input(body: &[NumericOp<'_>], index: usize) -> Option<u8> {
            const SUM: u16 = 256;
            let index = index as u16;
            let mut origin: [u16; 256] = std::array::from_fn(|r| r as u16);
            let mut input = None;
            for op in body {
                let (to, x, y) = match *op {
                    NumericOp::Move(to, from) => {
                        origin[to as usize] = origin[from as usize];
                        continue;
                    }
                    NumericOp::MovePair(r, src, to, from) => {
                        origin[r as usize] = origin[src as usize];
                        origin[to as usize] = origin[from as usize];
                        continue;
                    }
                    NumericOp::MovePairAdd(r, src, t, from, to) => {
                        origin[r as usize] = origin[src as usize];
                        origin[t as usize] = origin[from as usize];
                        (to, r, t)
                    }
                    NumericOp::MoveAdd(r, to, src, from) => {
                        origin[r as usize] = origin[from as usize];
                        (to, r, src)
                    }
                    NumericOp::Add(to, x, y) => (to, x, y),
                    _ => return None,
                };
                if input.is_some() {
                    return None;
                }
                let (x, y) = (origin[x as usize], origin[y as usize]);
                let src = if x == index {
                    y
                } else if y == index {
                    x
                } else {
                    return None;
                };
                if src == index {
                    return None;
                }
                input = Some(src);
                origin[to as usize] = SUM;
            }
            let src = input?;
            if origin[src as usize] != SUM
                || origin
                    .iter()
                    .enumerate()
                    .any(|(r, &v)| v != r as u16 && v != index && v != src && v != SUM)
            {
                return None;
            }
            Some(src as u8)
        }
        // Expose fixed bounds for small bodies. All register operands
        // come from the same validation as the general case.
        let completed = match &ops[..len] {
            &[NumericOp::Add(to, x, y)]
                if !float_loop
                    && ((to == x && usize::from(y) == a + 2)
                        || (to == y && usize::from(x) == a + 2)) =>
            {
                reduce(&mut values, a, to, i64::wrapping_add)
            }
            body if !float_loop
                && body.len() >= 2
                && let Some(sum) = sum_input(body, a + 2) =>
            {
                reduce(&mut values, a, sum, i64::wrapping_add);
                // Recreate the input immediately before the last executed
                // addition and replay once, so all argument and result
                // registers have their exact values even on interruption.
                let last = values[a + 2];
                values[sum as usize] = values[sum as usize].wrapping_sub(last);
                execute(body, &mut values, last)
            }
            // Preserve conversion, operand order and rounding at each step.
            &[NumericOp::AddFI(to, x, y)] if !float_loop && to == x && usize::from(y) == a + 2 => {
                reduce(&mut values, a, to, |sum, idx| {
                    (float(sum) + idx as f64).to_bits() as i64
                })
            }
            &[NumericOp::AddIF(to, x, y)] if !float_loop && to == y && usize::from(x) == a + 2 => {
                reduce(&mut values, a, to, |sum, idx| {
                    (idx as f64 + float(sum)).to_bits() as i64
                })
            }
            // ReadAdd already proved the complete integer span. Keep the
            // last loaded register visible, including on interrupted exits.
            &[NumericOp::ReadAdd(r, to, src, lo, data)] if !float_loop && to == src && r != to => {
                // The span has unit stride and count + 1 elements. Wrapping
                // integer addition is associative even for descending reads.
                // Keep each chunk inside the normal interrupt boundaries.
                let forward = values[a + 1] == 1;
                let mut rest = data;
                let mut sum = values[usize::from(to)];
                loop {
                    let n = ((rest.len() - 1) & 1023) + 1;
                    let (chunk, tail) = if forward {
                        rest.split_at(n)
                    } else {
                        let (tail, chunk) = rest.split_at(rest.len() - n);
                        (chunk, tail)
                    };
                    // Give the vectorizer a fixed trip count on full polling
                    // blocks. The first block may be shorter in either direction.
                    #[inline(never)]
                    fn sum_block(block: &[i64; 1024]) -> i64 {
                        block.iter().copied().fold(0, i64::wrapping_add)
                    }
                    sum = match chunk.as_array::<1024>() {
                        Some(block) => sum.wrapping_add(sum_block(block)),
                        None => chunk.iter().copied().fold(sum, i64::wrapping_add),
                    };
                    if tail.is_empty()
                        || crate::CLI_INTERRUPT.load(std::sync::atomic::Ordering::Relaxed)
                    {
                        let offset = if forward {
                            data.len() - tail.len() - 1
                        } else {
                            tail.len()
                        };
                        values[usize::from(r)] = data[offset];
                        values[usize::from(to)] = sum;
                        values[a] = tail.len() as i64;
                        values[a + 2] = lo + offset as i64;
                        break;
                    }
                    rest = tail;
                }
                true
            }
            // Keep the infallible single-operation reductions independent
            // of the dynamic lookup and its per-iteration type guard.
            &[NumericOp::LoadAdd(r, to, src, v)] if !float_loop => {
                run(&[NumericOp::LoadAdd(r, to, src, v)], &mut values, a, false)
            }
            &[NumericOp::MoveAdd(r, to, src, from)] if !float_loop => run(
                &[NumericOp::MoveAdd(r, to, src, from)],
                &mut values,
                a,
                false,
            ),
            [op] => run(std::slice::from_ref(op), &mut values, a, float_loop),
            [x, y] => run(&[*x, *y], &mut values, a, float_loop),
            ops => run(ops, &mut values, a, float_loop),
        };
        if !completed {
            return false;
        }
        dirty[a] = !float_loop;
        dirty[a + 2] = true;
        // No allocation, tracing, callback or array/hash resize can occur
        // between the guarded lookup and these same-tag numeric replacements.
        for (entry, &bits) in fields.iter().zip(&values[slots..]) {
            let Some(field) = entry else { break };
            if field.written {
                let value = if field.tag == LUA_VNUMFLT {
                    TValue::float(float(bits))
                } else {
                    TValue::integer(bits)
                };
                let replaced = unsafe { (*field.owner).update_short(s.alloc, field.key, value) };
                assert!(replaced);
                s.heap.barrier(value);
            }
        }
        for r in 0..slots {
            if dirty[r] {
                s.put(
                    base + r,
                    if tag[r] == LUA_TNIL {
                        TValue::NIL
                    } else if tag[r] == LUA_VNUMFLT {
                        TValue::float(float(values[r]))
                    } else {
                        TValue::integer(values[r])
                    },
                )
            }
        }
        true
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

    /// Cache only leaf operations that need no allocation or callback on
    /// success. Keep the original code for hooks and metamethod fallback.
    pub(crate) fn simple_leaf(p: &RuntimeProto) -> Option<Instruction> {
        let params = usize::from(p.params);
        if p.flags != 0 || params > usize::from(p.slots) {
            return None;
        }
        let &[op, ref rest @ ..] = &*p.code else {
            return None;
        };
        if op.a() >= usize::from(p.slots) {
            return None;
        }
        // One formal parameter plus a captured value. The upvalue itself
        // is bounds-checked on the actual closure at use time, since the
        // descriptor array is populated after this cache is built.
        if op.op() == OP_GETUPVAL {
            let &[add, mm, ret, ..] = rest else {
                return None;
            };
            // A one-argument accumulator writes the sum back to the same
            // cell and returns it. Cache SETUPVAL to distinguish mutation
            // from an addition that only reads its captured operand.
            if let &[store, reload, result, ..] = &rest[2..]
                && params == 1
                && op.a() != 0
                && add.op() == OP_ADD
                && add.a() == op.a()
                && add.b() == op.a()
                && add.c() == 0
                && mm.op() == OP_MMBIN
                && mm.a() == op.a()
                && mm.b() == 0
                && mm.c() == 6
                && store.op() == OP_SETUPVAL
                && store.a() == op.a()
                && store.b() == op.b()
                && reload.0 == op.0
                && result.op() == OP_RETURN1
                && result.a() == op.a()
            {
                return Some(store);
            }
            return (params == 1
                && op.a() != 0
                && add.op() == OP_ADD
                && add.a() < usize::from(p.slots)
                && add.b() == 0
                && add.c() == op.a()
                && mm.op() == OP_MMBIN
                && mm.a() == 0
                && mm.b() == op.a()
                && mm.c() == 6
                && ret.op() == OP_RETURN1
                && ret.a() == add.a())
            .then_some(op);
        }
        if op.op() == OP_RETURN1 {
            return (op.a() < params).then_some(op);
        }
        // Cache the instruction, never the table or its current contents.
        if matches!(op.op(), OP_GETFIELD | OP_GETI | OP_GETTABLE | OP_NOT) {
            let ret = rest.first()?;
            return (op.b() < params
                && (op.op() != OP_GETTABLE || op.c() < params)
                && (op.op() != OP_GETFIELD || op.c() < p.constants.len())
                && ret.op() == OP_RETURN1
                && ret.a() == op.a())
            .then_some(op);
        }
        if matches!(op.op(), OP_LOADI | OP_LOADF) {
            let ret = rest.first()?;
            return (ret.op() == OP_RETURN1 && ret.a() == op.a()).then_some(op);
        }
        let &[mm, ret, ..] = rest else { return None };
        if op.op() == OP_ADDI {
            return (op.b() < params
                && mm.op() == OP_MMBINI
                && mm.a() == op.b()
                && mm.b() == op.c()
                && mm.c() == 6
                && ret.op() == OP_RETURN1
                && ret.a() == op.a())
            .then_some(op);
        }
        if !(OP_ADD..=OP_SHR).contains(&op.op())
            || op.b() >= params
            || op.c() >= params
            || op.a() >= usize::from(p.slots)
            || mm.op() != OP_MMBIN
            || mm.a() != op.b()
            || mm.b() != op.c()
            || mm.c() != usize::from(op.op() - OP_ADD) + 6
            || ret.op() != OP_RETURN1
            || ret.a() != op.a()
        {
            return None;
        }
        Some(op)
    }

    // Lua callers pad missing results and dead registers together. Open
    // returns instead leave the live top for the following instruction.
    #[inline(always)]
    fn finish_results(s: &mut lua_State, dest: usize, n: usize, wanted: c_int, limit: usize) {
        match wanted {
            LUA_MULTRET => return copy_results(s, dest, n, wanted),
            0 => s.top = dest,
            1 if n != 0 => {
                s.put(dest, s.slot(s.top - n));
                s.top = dest + 1;
            }
            _ => copy_results(s, dest, n, wanted),
        }
        if s.top != limit {
            s.set_top(limit);
        }
    }

    #[inline(always)]
    fn reserve_frame(s: &mut lua_State, p: FrameLayout, delta: usize) -> Result<(), c_int> {
        if p.params > p.slots {
            return Err(bad(s));
        }
        // luaD_pretailcall reserves before overwriting the real function.
        // Hidden varargs make the old visible base higher than that slot.
        let extra = usize::from(p.slots).saturating_sub(delta);
        if extra > 0 {
            s.check_stack(extra)?;
        }
        Ok(())
    }

    // The caller has reserved the fixed frame. Only VARARGPREP may now
    // fail, and its errors must already identify the new Lua function.
    #[inline(always)]
    fn prepare(
        s: &mut lua_State,
        func: usize,
        p: FrameLayout,
        tail: bool,
        extraargs: u8,
    ) -> Result<(usize, usize), c_int> {
        let base = func + 1;
        let limit = base + usize::from(p.slots);
        s.base = base;
        if p.flags & (PF_VAHID | PF_VATAB) != 0 {
            // luaD_pretailcall completes fixed parameters before VARARGPREP.
            // A failed second growth must place its error after those nils.
            let fixed_top = base + usize::from(p.params);
            if s.top < fixed_top {
                s.set_top(fixed_top);
            }
            lhooks::publish_lua(s, func, base, limit, tail, extraargs);
            s.hooks.current.pc = 1;
            return luaT_adjustvarargs(s, func, p);
        }
        // Call hooks can inspect excess arguments, even in fixed frames.
        if !s.hooks.calls() {
            s.top = s.top.min(base + usize::from(p.params));
        }
        if s.top < limit {
            s.set_top(limit);
        }
        Ok((base, limit))
    }

    // The prefix and ordinary dispatch share key and value operand
    // checks. A read takes its key from C and a write takes it from B.
    #[inline]
    fn table_key(
        s: &lua_State,
        p: &RuntimeProto,
        base: usize,
        limit: usize,
        op: u8,
        index: usize,
    ) -> Option<TValue> {
        match op {
            OP_GETTABLE | OP_SETTABLE => (base + index < limit).then(|| s.slot(base + index)),
            OP_GETI | OP_SETI => Some(TValue::integer(index as i64)),
            // Copy only the payload and tag. A whole-record copy here can
            // carry padding through the register/constant merge.
            _ => p.constants.get(index).map(|k| TValue {
                value: k.value,
                tt: k.tt,
            }),
        }
    }

    // A miss must leave the destination intact for __index, including
    // reads where the destination aliases the object or key register.
    #[inline(always)]
    fn register_read(
        s: &lua_State,
        p: &RuntimeProto,
        base: usize,
        limit: usize,
        i: Instruction,
    ) -> Option<TValue> {
        let object = s.slot(base + i.b());
        let key = table_key(s, p, base, limit, i.op(), i.c())?;
        if let Some(index) = key.as_integer()
            && let Some(value) = luaV_arrayget(object, index)
        {
            return Some(value);
        }
        luaV_fastget(object, key)
    }

    #[inline]
    fn table_assignment(
        s: &lua_State,
        p: &RuntimeProto,
        base: usize,
        limit: usize,
        i: Instruction,
    ) -> Option<(TValue, TValue)> {
        let key = table_key(s, p, base, limit, i.op(), i.b())?;
        let value = if i.0 & (1 << 15) != 0 {
            *p.constants.get(i.c())?
        } else if base + i.c() < limit {
            s.slot(base + i.c())
        } else {
            return None;
        };
        Some((key, value))
    }

    // A single table-valued __index requires no frame or allocation.
    // Re-read both raw fields on each access. A function, another chain,
    // or an absent metatable still takes the normal path with the same PC.
    #[inline(always)]
    fn indexed_field(s: &lua_State, object: TValue, key: TValue) -> Option<TValue> {
        let methods = luaV_fastget(s.metatable(object), s.heap.tm_names[TM_INDEX])?;
        luaV_fastget(methods, key)
    }

    // No slot mutation on a failed operand check. Unsigned counts may
    // use the full range of the integer slot, including negative bit patterns.
    #[inline(always)]
    fn integer_for_step(s: &mut lua_State, a: usize) -> Option<bool> {
        let count = s.slot(a).as_integer()?;
        if count == 0 {
            return Some(false);
        }
        let step = s.slot(a + 1).as_integer()?;
        let index = s.slot(a + 2).as_integer()?;
        s.put(a, TValue::integer(count.wrapping_sub(1)));
        s.put(a + 2, TValue::integer(index.wrapping_add(step)));
        Some(true)
    }

    #[inline(always)]
    fn equal_immediate(x: TValue, operand: usize) -> bool {
        let n = operand as i64 - 127;
        match x.tt {
            LUA_TNUMBER => x.as_integer() == Some(n),
            LUA_VNUMFLT => x.number() == Some(n as f64),
            _ => false,
        }
    }

    // Checked pure register arithmetic. Failure has no side effects so that
    // dispatch can execute the very same instruction and its metamethod.
    #[inline(always)]
    fn integer_register(
        s: &lua_State,
        base: usize,
        limit: usize,
        i: Instruction,
    ) -> Option<TValue> {
        let x = (base + i.b() < limit)
            .then(|| s.slot(base + i.b()))?
            .as_integer()?;
        let y = if matches!(i.op(), OP_ADDI | OP_SHLI | OP_SHRI) {
            i.c() as i64 - 127
        } else {
            (base + i.c() < limit)
                .then(|| s.slot(base + i.c()))?
                .as_integer()?
        };
        Some(TValue::integer(match i.op() {
            OP_SUB => x.wrapping_sub(y),
            OP_MUL => x.wrapping_mul(y),
            OP_SHLI => bitwise(OP_SHL, y, x),
            OP_SHRI => bitwise(OP_SHR, x, y),
            OP_BAND..=OP_SHR => bitwise(i.op(), x, y),
            _ => x.wrapping_add(y),
        }))
    }

    #[inline(always)]
    fn load_call_source(
        s: &mut lua_State,
        p: &RuntimeProto,
        captures: Captures<'_>,
        base: usize,
        i: Instruction,
    ) -> Option<()> {
        let at = base + i.a();
        match i.op() {
            OP_MOVE => s.put(at, s.slot(base + i.b())),
            OP_GETUPVAL => s.put(at, s.read_upval(captures.get(i.b())?)?),
            OP_GETTABUP => {
                let table = s.read_upval(captures.get(i.b())?)?;
                luaV_fastload(s, at, table, *p.constants.get(i.c())?)?;
            }
            OP_GETFIELD => {
                let object = s.slot(base + i.b());
                luaV_fastload(s, at, object, *p.constants.get(i.c())?)?;
            }
            _ => return None,
        }
        Some(())
    }

    // A synchronous host call in a counted loop can reuse the decoding of
    // its argument moves and integer operations. No register value, closure
    // field or stack reference is cached across a host call.
    #[inline(never)]
    unsafe fn repeat_host(
        l: *mut lua_State,
        base: usize,
        limit: usize,
        p: *const RuntimeProto,
        after: usize,
        closure: *mut LClosure,
    ) -> Result<Option<usize>, c_int> {
        // SAFETY: the active closure keeps p alive. Copy the plan before
        // invoking the host, without borrowing any of the VM stack.
        let code = unsafe { &(*p).code };
        let call = code[after - 1];
        let slot = base + call.a();
        let mut ops = [call; 6];
        let mut nops = 0;
        let mut end = after;
        let back = loop {
            let Some(&i) = code.get(end) else {
                return Ok(None);
            };
            if i.op() == OP_FORLOOP {
                break i;
            }
            if !matches!(i.op(), OP_ADDI | OP_ADD | OP_SUB | OP_MUL)
                || !code
                    .get(end + 1)
                    .is_some_and(|m| matches!(m.op(), OP_MMBIN | OP_MMBINI))
                || base + i.a() >= limit
                || nops == ops.len()
            {
                return Ok(None);
            }
            ops[nops] = i;
            nops += 1;
            end += 2;
        };
        let Some(start) = (end + 1).checked_sub(back.bx()) else {
            return Ok(None);
        };
        let control = base + back.a();
        if control + 2 >= limit || start >= after - 1 {
            return Ok(None);
        }
        let source = code[start];
        if source.a() != call.a()
            || !match source.op() {
                OP_MOVE | OP_GETFIELD => base + source.b() < limit,
                OP_GETTABUP | OP_GETUPVAL => true,
                _ => false,
            }
        {
            return Ok(None);
        }
        // A dotted name can fetch its table and then read a field in
        // the same register. Keep the instruction, never a table address.
        let field = code[start + 1];
        let dotted = start + 1 < after - 1
            && field.op() == OP_GETFIELD
            && field.b() == call.a()
            && field.a() == call.a();
        let first_move = start + 1 + usize::from(dotted);
        // These bounds limit stack use for recursive host calls. Longer
        // sequences go through ordinary dispatch with no change to the PC.
        let mut moves = [(0usize, 0usize); 8];
        if after - 1 - first_move > moves.len() {
            return Ok(None);
        }
        let moves = &mut moves[..after - 1 - first_move];
        for (place, i) in moves.iter_mut().zip(&code[first_move..after - 1]) {
            if i.op() != OP_MOVE || base + i.a() >= limit || base + i.b() >= limit {
                return Ok(None);
            }
            *place = (base + i.a(), base + i.b());
        }
        loop {
            let s = unsafe { &mut *l };
            if s.hooks.enabled() || crate::CLI_INTERRUPT.load(std::sync::atomic::Ordering::Relaxed)
            {
                return Ok(Some(after));
            }
            for (j, &i) in ops[..nops].iter().enumerate() {
                let Some(v) = integer_register(s, base, limit, i) else {
                    return Ok(Some(after + j * 2));
                };
                s.put(base + i.a(), v);
            }
            match integer_for_step(s, control) {
                Some(true) => (),
                Some(false) => return Ok(Some(end + 1)),
                None => return Ok(Some(end)),
            }
            // Re-read the function after each callback, including a
            // replaced _ENV, open upvalue or method table. A missing key
            // can require a metamethod, so dispatch it at the original PC.
            // SAFETY: the active Lua frame roots its closure and prototype.
            // Only the register and constant indices were retained.
            let proto = unsafe { &*p };
            if unsafe { load_call_source(s, proto, LClosure::captures(closure), base, source) }
                .is_none()
            {
                return Ok(Some(start));
            }
            if dotted {
                // On a miss, retain the table for __index and report the
                // field instruction's own line to the ordinary dispatcher.
                let Some(&key) = proto.constants.get(field.c()) else {
                    return Ok(Some(start + 1));
                };
                let object = s.slot(slot);
                if luaV_fastload(s, slot, object, key).is_none() {
                    return Ok(Some(start + 1));
                }
            }
            for &(to, from) in moves.iter() {
                s.put(to, s.slot(from));
            }
            let Some(next) = s.slot(slot).as_c_function() else {
                return Ok(Some(after - 1));
            };
            s.top = slot + call.b();
            s.hooks.current.pc = after as u32;
            // The shared entry still handles hooks, close, stack growth,
            // error objects and yield continuations. The caller PC is the
            // instruction immediately following this call, even on error.
            let rc = unsafe { luaD_call_c(l, slot, call.c() as c_int - 1, 0, next) };
            if rc != LUA_OK {
                return Err(rc);
            }
            unsafe {
                (*l).set_top(limit);
            }
        }
    }

    enum Entry {
        Dispatch(usize),
        Returned(usize),
    }

    // The caller checks hooks and argument bounds. A miss must leave all
    // stack slots and captured values unchanged for regular call dispatch.
    #[inline]
    fn try_leaf(s: &mut lua_State, a: usize, b: usize) -> Option<TValue> {
        let next = s.slot(a).lua_closure()?;
        // SAFETY: the stack roots the closure during this non-allocating call.
        let proto = unsafe { &*(*next).prototype };
        let op = proto.leaf()?;
        if b <= usize::from(proto.params) {
            return None;
        }
        match op.op() {
            OP_SETUPVAL => {
                unsafe { LClosure::captures(next).get(op.b()) }.and_then(|up| {
                    // Commit only after both integer guards. Other
                    // types still use the VM and its metamethods.
                    let left = s.read_upval(up)?.as_integer()?;
                    let right = s.slot(a + 1).as_integer()?;
                    let sum = TValue::integer(left.wrapping_add(right));
                    s.write_upval(up, sum)?;
                    Some(sum)
                })
            }
            OP_GETUPVAL => unsafe { LClosure::captures(next).get(op.b()) }
                .and_then(|up| s.read_upval(up))
                .and_then(|v| primitive(OP_ADD, s.slot(a + 1), v).ok().flatten()),
            OP_GETFIELD | OP_GETI | OP_GETTABLE => {
                let obj = s.slot(a + 1 + op.b());
                table_key(s, proto, a + 1, a + b, op.op(), op.c())
                    .and_then(|key| luaV_fastget(obj, key))
            }
            OP_NOT => Some(TValue::boolean(!s.slot(a + 1 + op.b()).truth())),
            OP_RETURN1 => Some(s.slot(a + 1 + op.a())),
            OP_LOADI => Some(TValue::integer(op.sbx())),
            OP_LOADF => Some(TValue::float(op.sbx() as f64)),
            OP_ADDI => primitive(
                OP_ADD,
                s.slot(a + 1 + op.b()),
                TValue::integer(op.c() as i64 - 127),
            )
            .ok()
            .flatten(),
            _ => primitive(op.op(), s.slot(a + 1 + op.b()), s.slot(a + 1 + op.c()))
                .ok()
                .flatten(),
        }
    }

    // Execute a prefix in a prepared frame. No allocation, callback,
    // collection or hook is allowed inside this path. A failed guard
    // resumes checked dispatch at that instruction, preserving prior
    // changes to registers, upvalues and tables without replaying writes.
    #[inline(never)]
    unsafe fn run_prefix<const LOOP: bool>(
        s: &mut lua_State,
        func: usize,
        base: usize,
        limit: usize,
        closure: *mut LClosure,
        p: *mut RuntimeProto,
        mut pc: usize,
    ) -> Entry {
        if cfg!(feature = "plain-dispatch") || s.hooks.enabled() {
            return Entry::Dispatch(pc);
        }
        // SAFETY: the active closure roots its prototype and upvalue array.
        // This prefix cannot collect, re-enter Lua or resize either array.
        let p = unsafe { &*p };
        let code = &*p.code;
        let up = unsafe { LClosure::captures(closure) };
        while let Some(&i) = code.get(pc) {
            #[cfg(feature = "vm-profile")]
            crate::profile::add(128 + i.op() as usize, 1);
            let a = base + i.a();
            let b = base + i.b();
            let c = base + i.c();
            if LOOP && i.op() == OP_JMP {
                // Poll every back edge. A pending interrupt is handled by
                // dispatch at the jump itself, before any more loop work.
                if crate::CLI_INTERRUPT.load(std::sync::atomic::Ordering::Relaxed) {
                    break;
                }
                let Some(target) = (pc + 1).checked_add_signed(i.sj()) else {
                    break;
                };
                pc = target;
                continue;
            }
            if a >= limit {
                break;
            }
            match i.op() {
                // A method call precludes numeric block compilation. In a
                // function prefix, keep an integer loop in this frame until
                // a guard fails. Conversion and zero-step errors need dispatch.
                OP_FORPREP
                    if !LOOP
                        && a + 2 < limit
                        && code.get(pc + 1).is_some_and(|op| op.op() == OP_SELF) =>
                {
                    if s.slot(a).as_integer().is_none()
                        || s.slot(a + 1).as_integer().is_none()
                        || s.slot(a + 2).as_integer().is_none_or(|step| step == 0)
                    {
                        break;
                    }
                    if !forprep(s, a).expect("nonzero integer range") {
                        pc += i.bx() + 1;
                    }
                }
                // Once a loop body needs dispatch, its remaining iterations
                // stay there. Poll before every counted back edge as for JMP.
                OP_FORLOOP if a + 2 < limit && i.bx() <= pc + 1 => {
                    if crate::CLI_INTERRUPT.load(std::sync::atomic::Ordering::Relaxed) {
                        break;
                    }
                    let Some(again) = integer_for_step(s, a) else {
                        break;
                    };
                    pc = if again { pc + 1 - i.bx() } else { pc + 1 };
                    // Reentering instruction zero is not a fresh frame.
                    if !LOOP && pc == 0 {
                        return Entry::Dispatch(pc);
                    }
                    continue;
                }
                OP_SELF if b < limit && a + 1 < limit => {
                    let object = s.slot(b);
                    let Some(&key) = p.constants.get(i.c()) else {
                        break;
                    };
                    // Read the live method every time. No cached reference may
                    // survive a change to the receiver or its metatable.
                    let Some(method) =
                        luaV_fastget(object, key).or_else(|| indexed_field(s, object, key))
                    else {
                        break;
                    };
                    s.put(a + 1, object);
                    s.put(a, method);
                }
                OP_LOADNIL if a + i.b() < limit => {
                    // prepare already padded non-parameter slots on fixed entry.
                    // Only inspect frame metadata for an actual LOADNIL.
                    if LOOP || pc != 0 || p.flags != 0 || i.a() < usize::from(p.params) {
                        s.clear_slots(a, a + i.b() + 1);
                    }
                }
                OP_LEN if b < limit => {
                    let Some(text) = s.slot(b).string() else {
                        break;
                    };
                    // SAFETY: the rooted string remains live throughout this non-allocating path.
                    s.put(
                        a,
                        TValue::integer(unsafe { string_view(text).len() as i64 }),
                    );
                }
                OP_CALL
                    if i.b() != 0
                        && i.c() != 0
                        && a + i.b() <= limit
                        && a + i.c() - 1 <= limit
                        && s.top == limit =>
                {
                    let Some(f) = s.slot(a).as_c_function() else {
                        let Some(value) = try_leaf(s, a, i.b()) else {
                            break;
                        };
                        count_vm!(Leaf);
                        if i.c() > 1 {
                            s.put(a, value);
                        }
                        s.top = a + usize::from(i.c() > 1);
                        s.set_top(limit);
                        pc += 1;
                        continue;
                    };
                    s.top = a + i.b();
                    let wanted = i.c() - 1;
                    if !s.has_space(LUA_MINSTACK) {
                        s.top = limit;
                        break;
                    }
                    if crate::libs::lstrlib::byte_call(s, a, f, wanted) {
                        count_vm!(Byte);
                    } else if wanted <= 1
                        && i.b() > 1
                        && std::ptr::fn_addr_eq(f, crate::libs::lbaselib::Assert as lua_CFunction)
                        && s.slot(a + 1).truth()
                    {
                        count_vm!(Library);
                        if wanted == 1 {
                            s.put(a, s.slot(a + 1));
                        }
                        s.top = a + wanted;
                    } else if wanted <= 2
                        && let Some((one, two)) = builtin_call(s, a, f)
                    {
                        count_vm!(Library);
                        if wanted > 0 {
                            s.put(a, one);
                        }
                        if wanted > 1 {
                            s.put(a + 1, two);
                        }
                        s.top = a + wanted;
                    } else {
                        // No shortcut modified any slot. Retry the call at this pc.
                        s.top = limit;
                        break;
                    }
                    s.set_top(limit);
                }
                OP_MOVE if b < limit => s.put(a, s.slot(b)),
                OP_LOADF => s.put(a, TValue::float(i.sbx() as f64)),
                OP_LOADI | OP_LOADK => {
                    let key = if i.op() == OP_LOADI {
                        TValue::integer(i.sbx())
                    } else if let Some(&k) = p.constants.get(i.bx()) {
                        k
                    } else {
                        break;
                    };
                    s.put(a, key);
                    // A literal key immediately consumed by a read can use
                    // the same value. Keep the load committed on fallback.
                    if !LOOP
                        && p.flags & (PF_VAHID | PF_VATAB) != 0
                        && let Some(&read) = code.get(pc + 1)
                        && read.c() == i.a()
                        && base + read.a() < limit
                    {
                        pc += 1;
                        let v = match read.op() {
                            OP_GETVARG if p.flags & PF_VAHID != 0 => {
                                let first = func + 1 + usize::from(p.params);
                                luaT_getvararg(s, first, base.saturating_sub(first + 1), key)
                            }
                            OP_GETTABLE if base + read.b() < limit => {
                                let object = s.slot(base + read.b());
                                let Some(t) = object.table() else {
                                    break;
                                };
                                // SAFETY: this path has no callbacks or collection.
                                let table = unsafe { &*t };
                                if table.has_metatable() {
                                    break;
                                }
                                if let Some(k) = key.as_integer() {
                                    let Some(v) = table.array_value(k) else {
                                        break;
                                    };
                                    v
                                } else if key.tt == (LUA_VSHRSTR | 64) {
                                    table.luaH_getshort(key)
                                } else {
                                    break;
                                }
                            }
                            _ => continue,
                        };
                        #[cfg(feature = "vm-profile")]
                        crate::profile::add(128 + read.op() as usize, 1);
                        s.put(base + read.a(), v);
                    }
                }
                OP_GETUPVAL | OP_SETUPVAL => {
                    let Some(u) = up.get(i.b()) else {
                        break;
                    };
                    if i.op() == OP_GETUPVAL {
                        let Some(v) = s.read_upval(u) else {
                            break;
                        };
                        s.put(a, v);
                    } else if s.write_upval(u, s.slot(a)).is_none() {
                        break;
                    }
                }
                OP_GETTABUP => {
                    let Some(object) = up.get(i.b()).and_then(|u| s.read_upval(u)) else {
                        break;
                    };
                    let Some(&key) = p.constants.get(i.c()) else {
                        break;
                    };
                    if luaV_fastload(s, a, object, key).is_none() {
                        break;
                    }
                }
                OP_GETI | OP_GETFIELD | OP_GETTABLE if b < limit => {
                    let Some(v) = register_read(s, p, base, limit, i) else {
                        break;
                    };
                    s.put(a, v);
                }
                OP_SETI if c < limit && i.0 & (1 << 15) == 0 => {
                    if !luaV_arrayset(s, s.slot(a), i.b() as i64, s.slot(c)) {
                        break;
                    }
                }
                OP_NOT if b < limit => s.put(a, TValue::boolean(!s.slot(b).truth())),
                OP_SETTABLE | OP_SETI | OP_SETFIELD => {
                    let Some((key, value)) = table_assignment(s, p, base, limit, i) else {
                        break;
                    };
                    if !luaV_fastset(s, s.slot(a), key, value) {
                        break;
                    }
                }
                OP_VARARGPREP if pc == 0 && p.flags & (PF_VAHID | PF_VATAB) != 0 => {}
                OP_GETVARG if c < limit && p.flags & PF_VAHID != 0 => {
                    let first = func + 1 + usize::from(p.params);
                    s.put(
                        a,
                        luaT_getvararg(s, first, base.saturating_sub(first + 1), s.slot(c)),
                    );
                }
                OP_SHLI | OP_SHRI | OP_BAND..=OP_SHR | OP_BANDK..=OP_BXORK if b < limit => {
                    // Leave float conversion and metamethods to checked dispatch.
                    let Some(x) = s.slot(b).as_integer() else {
                        break;
                    };
                    let imm = i.c() as i64 - 127;
                    let (op, lhs, rhs) = match i.op() {
                        OP_SHLI => (OP_SHL, imm, x),
                        OP_SHRI => (OP_SHR, x, imm),
                        OP_BANDK..=OP_BXORK => {
                            let Some(k) = p.constants.get(i.c()).and_then(|v| v.as_integer())
                            else {
                                break;
                            };
                            (i.op() - OP_BANDK + OP_BAND, x, k)
                        }
                        op if c < limit => {
                            let Some(y) = s.slot(c).as_integer() else {
                                break;
                            };
                            (op, x, y)
                        }
                        _ => break,
                    };
                    s.put(a, TValue::integer(bitwise(op, lhs, rhs)));
                    pc += 1;
                }
                OP_ADDK..=OP_MODK | OP_IDIVK if b < limit => {
                    let Some(&k) = p.constants.get(i.c()) else {
                        break;
                    };
                    let Ok(Some(v)) = primitive(i.op() - OP_ADDK + OP_ADD, s.slot(b), k) else {
                        break;
                    };
                    s.put(a, v);
                    pc += 1;
                }
                OP_ADDI | OP_ADD | OP_SUB | OP_MUL
                    if b < limit && (i.op() == OP_ADDI || c < limit) =>
                {
                    let (op, y) = if i.op() == OP_ADDI {
                        (OP_ADD, TValue::integer(i.c() as i64 - 127))
                    } else {
                        (i.op(), s.slot(c))
                    };
                    let Ok(Some(v)) = primitive(op, s.slot(b), y) else {
                        break;
                    };
                    s.put(a, v);
                    pc += 1;
                }
                OP_LOADTRUE | OP_LOADFALSE | OP_LFALSESKIP => {
                    s.put(a, TValue::boolean(i.op() == OP_LOADTRUE));
                    pc += usize::from(i.op() == OP_LFALSESKIP);
                }
                OP_TEST | OP_TESTSET | OP_EQ..=OP_GEI => {
                    // The short-circuit form transfers its operand only
                    // when taking the branch. Validate the jump first so a
                    // fallback leaves both registers unmodified.
                    let x = if i.op() == OP_TESTSET {
                        if b >= limit {
                            break;
                        }
                        s.slot(b)
                    } else {
                        s.slot(a)
                    };
                    let cond = match i.op() {
                        OP_TEST | OP_TESTSET => x.truth(),
                        OP_EQ if b < limit => {
                            let y = s.slot(b);
                            if x.tt == y.tt && (x.table().is_some() || x.userdata().is_some()) {
                                break;
                            }
                            x.raw_equal(y)
                        }
                        OP_EQK => {
                            let Some(&k) = p.constants.get(i.b()) else {
                                break;
                            };
                            x.raw_equal(k)
                        }
                        OP_LT | OP_LE if b < limit => {
                            let (Some(x), Some(y)) = (x.as_integer(), s.slot(b).as_integer())
                            else {
                                break;
                            };
                            if i.op() == OP_LE { x <= y } else { x < y }
                        }
                        OP_EQI => equal_immediate(x, i.b()),
                        op @ OP_LTI..=OP_GEI => {
                            let Some(x) = x.as_integer() else { break };
                            let y = i.b() as i64 - 127;
                            match op {
                                OP_LTI => x < y,
                                OP_LEI => x <= y,
                                OP_GTI => x > y,
                                _ => x >= y,
                            }
                        }
                        _ => break,
                    };
                    let Some(&jump) = code.get(pc + 1).filter(|j| j.op() == OP_JMP) else {
                        break;
                    };
                    if cond == (i.0 & (1 << 15) != 0) {
                        let Some(target) =
                            (pc + 2).checked_add_signed(jump.sj()).filter(|&t| t > pc)
                        else {
                            break;
                        };
                        if i.op() == OP_TESTSET {
                            s.put(a, x);
                        }
                        pc = target;
                    } else {
                        pc += 2;
                    }
                    continue;
                }
                OP_RETURN0 | OP_RETURN1 | OP_RETURN if !LOOP && s.tbclist() < base => {
                    let count = match i.op() {
                        OP_RETURN0 => 0,
                        OP_RETURN1 => 1,
                        _ if i.b() != 0 => i.b() - 1,
                        _ => break,
                    };
                    if a + count > limit {
                        break;
                    }
                    if !s.openupval.is_null() {
                        s.luaF_closeupval(base);
                    }
                    s.top = a + count;
                    return Entry::Returned(count);
                }
                _ => break,
            }
            pc += 1;
        }
        #[cfg(feature = "vm-profile")]
        if let Some(i) = code.get(pc) {
            use crate::profile::Event::*;
            crate::profile::add(256 + i.op() as usize, 1);
            let a = base + i.a();
            let reason = match i.op() {
                OP_CALL
                    if a >= limit
                        || i.b() == 0
                        || i.c() == 0
                        || a + i.b() > limit
                        || a + i.c() - 1 > limit
                        || s.top != limit =>
                {
                    PrefixCallGuard
                }
                OP_CALL if s.slot(a).lua_closure().is_some() => PrefixCallLua,
                OP_CALL if s.slot(a).as_c_function().is_some() => PrefixCallHost,
                OP_CALL => PrefixCallOther,
                OP_TAILCALL if a < limit && s.slot(a).lua_closure().is_some() => PrefixTailLua,
                OP_TAILCALL => PrefixTailOther,
                OP_JMP if i.sj() >= 0 => PrefixJumpForward,
                OP_JMP => PrefixJumpBack,
                _ => return Entry::Dispatch(pc),
            };
            crate::profile::event(reason, 1);
        }
        Entry::Dispatch(pc)
    }

    // A direct, non-yielding builtin needs no activation when both frame
    // stacks have room. Preserve allocation failures and return-time closes.
    #[inline]
    fn builtin_frame_available(s: &lua_State, func: usize) -> bool {
        s.calls.has_space()
            && !s.activation_would_grow()
            && s.tbclist() <= func
            // Open upvalues are ordered from the highest stack level down.
            // SAFETY: the first cell remains owned by the current thread.
            && (s.openupval.is_null() || unsafe { (*s.openupval).local_slot(s) }.is_some_and(|at| at <= func))
    }

    // Only the original non-capturing generators can run here. The table
    // and control key remain rooted and no stack growth can occur. Invalid
    // continuation keys and __index misses need normal C error/hook frames.
    #[inline]
    fn iterator_pair(s: &lua_State, a: usize, hint: &mut usize) -> Option<(TValue, TValue)> {
        let generator = s.slot(a);
        if generator.tt != LUA_VLCF {
            return None;
        }
        let f = generator.as_c_function()?;
        let state = s.slot(a + 1);
        let key = s.slot(a + 3);
        if std::ptr::fn_addr_eq(f, crate::libs::lbaselib::Next as lua_CFunction) {
            let t = state.table()?;
            // SAFETY: this stack-rooted table is only read until the two
            // result values have been copied. No reference escapes.
            let table = unsafe { &*t };
            // An in-bounds successor proves that the cursor is valid even
            // if its old value was deleted. Resume after any observed hole.
            if let Some(k) = key.as_integer()
                && k > 0
                && k < i32::MAX as i64
                && let Some(value) = table.array_value(k + 1)
            {
                if value.tt != LUA_TNIL {
                    return Some((TValue::integer(k + 1), value));
                }
                // Resolve a single hole inline. Longer gaps continue
                // with the packed tag scan, including the hash tail.
                let mut slot = k as usize + 1;
                if let Some(next) = table.array_value(k + 2) {
                    if next.tt != LUA_TNIL {
                        return Some((TValue::integer(k + 2), next));
                    }
                    slot += 1;
                }
                return Some(
                    table
                        .next_from_slot(slot, hint)
                        .unwrap_or((TValue::NIL, TValue::NIL)),
                );
            }
            return Some(
                table
                    .next_with_hint(key, hint)
                    .ok()?
                    .unwrap_or((TValue::NIL, TValue::NIL)),
            );
        }
        if std::ptr::fn_addr_eq(f, crate::libs::lbaselib::IPairsAux as lua_CFunction) {
            let index = TValue::integer(key.as_integer()?.wrapping_add(1));
            let value = luaV_fastget(state, index)?;
            return Some(if value.tt == LUA_TNIL {
                (TValue::NIL, TValue::NIL)
            } else {
                (index, value)
            });
        }
        None
    }

    #[inline(always)]
    fn builtin_call(s: &mut lua_State, a: usize, f: lua_CFunction) -> Option<(TValue, TValue)> {
        if let Some(value) = crate::libs::lstrlib::short_call(s, a, f) {
            return Some((value, TValue::NIL));
        }
        // Only cacheable calls need the frame checks below.
        let require = crate::libs::loadlib::is_require(f);
        if !require && !crate::libs::lstrlib::cache_candidate(f) {
            return None;
        }
        if !builtin_frame_available(s, a) {
            return None;
        }
        if require {
            return crate::libs::loadlib::cached_require(s, a).map(|v| (v, TValue::NIL));
        }
        crate::libs::lstrlib::cached_result(s, a, f)
    }

    pub(crate) unsafe fn luaV_execute(
        l: *mut lua_State,
        f: TValue,
        nargs: usize,
    ) -> Result<usize, c_int> {
        let closure = f.lua_closure().unwrap();
        let p = unsafe { (*closure).prototype };
        let s = unsafe { &mut *l };
        let stop = s.calls.len();
        let func = s.base - 1;
        debug_assert_eq!(s.top, func + 1 + nargs);
        let layout = unsafe { FrameLayout::from(&*p) };
        reserve_frame(s, layout, 0)?;
        let extraargs = s.hooks.frame().extraargs;
        let (base, limit) = prepare(s, func, layout, false, extraargs)?;
        let pc = match unsafe { run_prefix::<false>(s, func, base, limit, closure, p, 0) } {
            Entry::Returned(n) => return Ok(n),
            Entry::Dispatch(pc) => pc,
        };
        unsafe {
            lhooks::enter_lua(l, func, base, limit, p, false, extraargs)?;
        }
        // A C-to-Lua trampoline often consists of a register prefix and
        // a direct tail call. The Lua frame is fully published: an error,
        // hook or yield in the host must still see that caller and its PC.
        let s = unsafe { &mut *l };
        if !cfg!(any(feature = "plain-dispatch", feature = "vm-profile"))
            && !s.hooks.enabled()
            && let Some(&i) = unsafe { (&*p).code.get(pc) }
            && i.op() == OP_TAILCALL
            && i.b() != 0
            && base + i.a() + i.b() <= limit
            && s.tbclist() < base
            && let Some(c) = s.slot(base + i.a()).as_c_function()
            && !crate::CLI_INTERRUPT.load(std::sync::atomic::Ordering::Relaxed)
        {
            let at = base + i.a();
            s.top = at + i.b();
            s.hooks.current.pc = (pc + 1) as u32;
            if !s.openupval.is_null() {
                s.luaF_closeupval(base);
            }
            let status = unsafe { luaD_call_c(l, at, LUA_MULTRET, 0, c) };
            if status != LUA_OK {
                return Err(status);
            }
            let s = unsafe { &mut *l };
            let count = s.top - at;
            if s.hooks.returns() {
                unsafe {
                    lhooks::on_return(l, at, count)?;
                    (*l).top = at + count;
                }
            }
            return Ok(count);
        }
        unsafe { dispatch(l, stop, pc, None) }
    }

    // The callee's results are in place. Finish the interrupted opcode
    // without calling the callee again. Close instructions can need another pass.
    pub(crate) unsafe fn luaV_resume(l: *mut lua_State, stop: usize) -> Result<usize, c_int> {
        let s = unsafe { &mut *l };
        let frame = s.hooks.frame();
        let closure = s.slot(frame.base - 1).lua_closure().ok_or_else(|| bad(s))?;
        let p = unsafe { (*closure).prototype };
        let mut pc = frame.pc;
        let Some(&i) = (unsafe { (&*p).code.get(pc.wrapping_sub(1)) }) else {
            return Err(bad(s));
        };
        if s.co.hook_yield {
            s.co.hook_yield = false;
            s.hooks.resume_hook();
            if !lhooks::uses_top(i) {
                s.top = s.top.min(frame.limit as usize);
            }
            return unsafe { dispatch(l, stop, pc, Some(i)) };
        }
        let pending = match i.op() {
            OP_CALL | OP_TFORCALL => {
                if i.c() != 0 || i.op() == OP_TFORCALL {
                    s.set_top(frame.limit as usize);
                    // A yield resumes after a real, fully checked call. The
                    // previous result is on the stack and no caller operation
                    // has run since. Match the same straight-line loop guard
                    // used after a synchronous return.
                    if !cfg!(any(feature = "vm-profile", feature = "plain-dispatch"))
                        && i.op() == OP_CALL
                        && i.b() != 0
                        && !s.hooks.enabled()
                        && let Some(at) = (unsafe {
                            repeat_host(l, frame.base, frame.limit as usize, p, pc, closure)
                        })?
                    {
                        pc = at;
                    }
                }
                None
            }
            // A C tail call that yielded resumes at the compiler-emitted
            // RETURN, including the normal line and instruction hooks.
            OP_TAILCALL => {
                // After a yielding tail call, a plain multret RETURN may
                // finish the outermost Lua activation without dispatch.
                let first = frame.base + i.a();
                if !cfg!(any(feature = "plain-dispatch", feature = "vm-profile"))
                    && !s.hooks.enabled()
                    && s.calls.len() == stop
                    && s.tbclist() < frame.base
                    && first <= s.top
                    && unsafe { (&*p).code.get(pc) }
                        .is_some_and(|r| r.op() == OP_RETURN && r.b() == 0 && r.a() == i.a())
                    && !crate::CLI_INTERRUPT.load(std::sync::atomic::Ordering::Relaxed)
                {
                    s.hooks.current.pc = (pc + 1) as u32;
                    return Ok(s.top - first);
                }
                None
            }
            // A closer can yield again. Refetch the interrupted opcode so
            // line and count hooks observe each pass through it.
            OP_CLOSE | OP_RETURN | OP_RETURN0 | OP_RETURN1 => {
                pc -= 1;
                None
            }
            OP_GETTABUP | OP_GETTABLE | OP_GETI | OP_GETFIELD | OP_SELF | OP_LEN | OP_UNM
            | OP_BNOT | OP_MMBIN | OP_MMBINI | OP_MMBINK => {
                let dest = if matches!(i.op(), OP_MMBIN | OP_MMBINI | OP_MMBINK) {
                    frame.base + unsafe { (&*p).code[pc - 2].a() }
                } else {
                    frame.base + i.a()
                };
                s.top -= 1;
                s.put(dest, s.slot(s.top));
                None
            }
            OP_SETI | OP_SETFIELD | OP_SETTABUP | OP_SETTABLE => None,
            OP_EQ | OP_LT | OP_LE | OP_LTI | OP_LEI | OP_GTI | OP_GEI => {
                s.top -= 1;
                let cond = s.slot(s.top).truth();
                let Some(&jump) = unsafe { (&*p).code.get(pc) }.filter(|j| j.op() == OP_JMP) else {
                    return Err(bad(s));
                };
                pc += 1;
                if cond == (i.0 & (1 << 15) != 0) {
                    pc = pc.checked_add_signed(jump.sj()).ok_or_else(|| bad(s))?;
                }
                None
            }
            OP_CONCAT => {
                let start = frame.base + i.a();
                let result = s.slot(s.top - 1);
                s.top -= 2;
                s.put(s.top - 1, result);
                let count = s.top - start;
                unsafe {
                    luaV_concat(l, start, count)?;
                    (*l).set_top(frame.limit as usize);
                }
                None
            }
            _ => return Err(bad(s)),
        };
        unsafe { dispatch(l, stop, pc, pending) }
    }

    unsafe fn dispatch(
        l: *mut lua_State,
        stop: usize,
        mut pc: usize,
        mut pending: Option<Instruction>,
    ) -> Result<usize, c_int> {
        let s = unsafe { &mut *l };
        let CallInfo {
            mut func, mut base, ..
        } = s.hooks.frame();
        let mut limit = s.hooks.current.limit as usize;
        let mut closure = s.slot(base - 1).lua_closure().ok_or_else(|| bad(s))?;
        let mut p = unsafe { (*closure).prototype };
        // A miss only disables speculative library shortcuts. Store an
        // address, never a callable pointer. Even if an address is reused
        // or argument types change, normal dispatch uses the live callee.
        let mut last_miss = 0usize;
        let mut retry_block = None;
        let mut last_iterator_miss = 0;
        // Nested generic loops occupy distinct groups of stack slots.
        // Collisions are safe because next_with_hint rechecks the live key.
        let mut iterator_hints = [usize::MAX; 4];
        'dispatch: loop {
            if crate::CLI_INTERRUPT.load(std::sync::atomic::Ordering::Relaxed)
                && crate::CLI_INTERRUPT.swap(false, std::sync::atomic::Ordering::Relaxed)
            {
                return Err(error(unsafe { &mut *l }, b"interrupted!"));
            }
            let mut i = if let Some(i) = pending.take() {
                i
            } else {
                let Some(&i) = (unsafe { (&*p).code.get(pc) }) else {
                    return Err(bad(unsafe { &mut *l }));
                };
                if unsafe { (*l).hooks.tracing() } {
                    unsafe { lhooks::trace(l, p, pc, i)? };
                }
                pc += 1;
                i
            };
            let s = unsafe { &mut *l };
            // Keep short register operations in source order. Only skip
            // metamethod instructions for an actual pair of integers.
            loop {
                if i.op() > OP_GETUPVAL
                    && (cfg!(feature = "plain-dispatch")
                        || s.hooks.tracing()
                        || !matches!(
                            i.op(),
                            OP_ADDI | OP_ADD | OP_SUB | OP_MUL | OP_SHLI | OP_SHRI | OP_BAND
                                ..=OP_SHR
                                    | OP_FORLOOP
                                    | OP_TEST
                                    | OP_EQK
                                    | OP_EQI
                                    | OP_GETFIELD
                                    | OP_GETTABLE
                                    | OP_GETI
                        ))
                {
                    break;
                }
                s.hooks.current.pc = (pc) as u32;
                let a = base + i.a();
                let b = i.b();
                if a >= limit {
                    return Err(bad(s));
                }
                match i.op() {
                    OP_GETUPVAL => {
                        let Some(up) = (unsafe { LClosure::captures(closure).get(b) }) else {
                            return Err(bad(s));
                        };
                        let Some(v) = s.read_upval(up) else {
                            return Err(bad(s));
                        };
                        s.put(a, v);
                    }
                    OP_GETI | OP_GETFIELD | OP_GETTABLE if base + b < limit => {
                        // SAFETY: the active closure roots p. This lookup cannot reenter.
                        let Some(v) = register_read(s, unsafe { &*p }, base, limit, i) else {
                            break;
                        };
                        s.put(a, v);
                        count_vm!(GetHit);
                    }
                    OP_TEST | OP_EQK | OP_EQI => {
                        // Keep forward branches in register dispatch. Back edges
                        // still return to the interrupt-aware dispatcher.
                        // SAFETY: the active closure roots this prototype and
                        // neither comparison nor instruction fetch can reenter.
                        let proto = unsafe { &*p };
                        let Some(jump) = proto.code.get(pc).filter(|j| j.op() == OP_JMP) else {
                            return Err(bad(s));
                        };
                        if jump.sj() < 0 {
                            break;
                        }
                        let x = s.slot(a);
                        let cond = match i.op() {
                            OP_TEST => x.truth(),
                            OP_EQK => x.raw_equal(*proto.constants.get(b).ok_or_else(|| bad(s))?),
                            _ => equal_immediate(x, b),
                        };
                        pc += 1;
                        if cond == (i.0 & (1 << 15) != 0) {
                            pc += jump.sj() as usize;
                        }
                    }
                    OP_MOVE if base + b < limit => s.put(a, s.slot(base + b)),
                    OP_LOADI => s.put(a, TValue::integer(i.sbx())),
                    OP_LOADF => s.put(a, TValue::float(i.sbx() as f64)),
                    OP_LOADK | OP_LOADKX => {
                        let k = if i.op() == OP_LOADK {
                            i.bx()
                        } else {
                            let Some(next) = (unsafe { (&*p).code.get(pc) }) else {
                                return Err(bad(s));
                            };
                            if next.op() != OP_EXTRAARG {
                                return Err(bad(s));
                            }
                            pc += 1;
                            (next.0 >> 7) as usize
                        };
                        let Some(&v) = (unsafe { (&*p).constants.get(k) }) else {
                            return Err(bad(s));
                        };
                        s.put(a, v);
                    }
                    OP_LOADTRUE | OP_LOADFALSE | OP_LFALSESKIP => {
                        s.put(a, TValue::boolean(i.op() == OP_LOADTRUE));
                        if i.op() == OP_LFALSESKIP {
                            pc += 1
                        }
                    }
                    OP_LOADNIL if a + b < limit => s.clear_slots(a, a + b + 1),
                    OP_FORLOOP => {
                        if a + 2 >= limit
                            || pc < i.bx()
                            || retry_block.is_some()
                            || crate::CLI_INTERRUPT.load(std::sync::atomic::Ordering::Relaxed)
                        {
                            break;
                        }
                        let Some(again) = integer_for_step(s, a) else {
                            break;
                        };
                        if again {
                            pc -= i.bx();
                        }
                    }
                    OP_ADDI | OP_ADD | OP_SUB | OP_MUL | OP_SHLI | OP_SHRI | OP_BAND..=OP_SHR => {
                        let Some(v) = integer_register(s, base, limit, i) else {
                            break;
                        };
                        s.put(a, v);
                        pc += 1;
                    }
                    _ => return Err(bad(s)),
                }
                #[cfg(feature = "vm-profile")]
                crate::profile::add(i.op() as usize, 1);
                if cfg!(feature = "plain-dispatch") || s.hooks.tracing() {
                    continue 'dispatch;
                }
                // Argument moves are often consecutive. No callbacks or
                // tracing here, but overlapping moves still run in order.
                loop {
                    let Some(&next) = (unsafe { (&*p).code.get(pc) }) else {
                        return Err(bad(s));
                    };
                    pc += 1;
                    if next.op() != OP_MOVE {
                        i = next;
                        break;
                    }
                    s.hooks.current.pc = pc as u32;
                    let (dst, src) = (base + next.a(), base + next.b());
                    if dst >= limit || src >= limit {
                        return Err(bad(s));
                    }
                    s.put(dst, s.slot(src));
                    #[cfg(feature = "vm-profile")]
                    crate::profile::add(OP_MOVE as usize, 1);
                }
            }
            #[cfg(feature = "vm-profile")]
            crate::profile::add(i.op() as usize, 1);
            s.hooks.current.pc = (pc) as u32;
            let a = base + i.a();
            let b = i.b();
            let c = i.c();
            if a >= limit
                && !matches!(i.op(), OP_SETTABUP | OP_JMP | OP_RETURN0)
                && !(i.op() == OP_RETURN && b == 1)
            {
                return Err(bad(s));
            }
            match i.op() {
                OP_VARARGPREP if pc == 1 && unsafe { (*p).flags } & (PF_VAHID | PF_VATAB) != 0 => {}
                OP_VARARG | OP_GETVARG => {
                    let first = func + 1 + usize::from(unsafe { (*p).params });
                    let hidden = base.saturating_sub(first + 1);
                    let flags = unsafe { (*p).flags };
                    if i.op() == OP_GETVARG {
                        if flags & PF_VAHID == 0 || base + c >= limit {
                            return Err(bad(s));
                        }
                        s.put(a, luaT_getvararg(s, first, hidden, s.slot(base + c)));
                    } else {
                        if c != 0 && a + c - 1 > limit {
                            return Err(bad(s));
                        }
                        let table = if i.0 & (1 << 15) != 0 {
                            if flags & PF_VATAB == 0 || base + b >= limit {
                                return Err(bad(s));
                            }
                            Some(s.slot(base + b))
                        } else {
                            if flags & PF_VAHID == 0 {
                                return Err(bad(s));
                            }
                            None
                        };
                        luaT_getvarargs(s, first, hidden, a, c, table)?;
                    }
                }
                OP_SETUPVAL => {
                    let Some(up) = (unsafe { LClosure::captures(closure).get(b) }) else {
                        return Err(bad(s));
                    };
                    if s.write_upval(up, s.slot(a)).is_none() {
                        return Err(bad(s));
                    }
                }
                OP_NEWTABLE | OP_SETLIST => {
                    let vb = b & 63;
                    let mut vc = (i.0 >> 22) as usize;
                    if i.op() == OP_NEWTABLE || i.0 & (1 << 15) != 0 {
                        let Some(&extra) = (unsafe { (&*p).code.get(pc) }) else {
                            return Err(bad(s));
                        };
                        if extra.op() != OP_EXTRAARG {
                            return Err(bad(s));
                        }
                        if i.0 & (1 << 15) != 0 {
                            vc += ((extra.0 >> 7) as usize) * 1024
                        }
                        pc += 1;
                    }
                    if i.op() == OP_NEWTABLE {
                        if vb > 31 || vc > i32::MAX as usize {
                            return Err(bad(s));
                        }
                        let hash = if vb == 0 { 0 } else { 1 << (vb - 1) };
                        let Some(table) = s.create_table::<true>(vc, hash) else {
                            return Err(memory(s));
                        };
                        s.put(a, table);
                        s.luaC_checkGC();
                    } else {
                        let count = if vb == 0 && s.top > a {
                            s.top - a - 1
                        } else if vb > 0 && a + vb < limit {
                            vb
                        } else {
                            return Err(bad(s));
                        };
                        let Some(t) = s.slot(a).table() else {
                            return Err(bad(s));
                        };
                        // The last expression of a list can yield any number
                        // of results. Reserve its exact final span before writes.
                        if vb == 0
                            && s.try_alloc(|s| unsafe { (*t).resize_array(s.alloc, vc + count) })
                                .is_none()
                        {
                            return Err(memory(s));
                        }
                        let written = if count < 2 || a + count >= s.top {
                            0
                        } else {
                            // SAFETY: the rooted table and live stack are disjoint.
                            // This pass cannot allocate, collect or invoke Lua.
                            let slots = s.live_slots(a + 1, a + 1 + count);
                            unsafe { (*t).set_scalar_prefix(vc, slots) }
                        };
                        for offset in written + 1..=count {
                            let value = s.slot(a + offset);
                            // SETLIST writes raw integer keys. Avoid planning a
                            // resize for existing slots, keeping both GC barriers.
                            let key = (vc + offset) as i64;
                            if !unsafe { (*t).try_setint(s.alloc, key, value) }
                                && unsafe { s.api_set(t, TValue::integer(key), value) }.is_none()
                            {
                                return Err(memory(s));
                            }
                            s.heap.barrier(value);
                        }
                        if vb == 0 {
                            s.set_top(limit)
                        }
                    }
                }
                OP_GETI if base + b < limit => {
                    let obj = s.slot(base + b);
                    if let Some(value) = luaV_arrayget(obj, c as i64) {
                        count_vm!(GetHit);
                        s.put(a, value);
                    } else {
                        let value = unsafe { luaV_get(l, obj, TValue::integer(c as i64)) }?;
                        unsafe { (*l).put(a, value) };
                    }
                }
                OP_GETTABUP | OP_GETTABLE | OP_GETI | OP_GETFIELD | OP_SELF => {
                    let value = if i.op() == OP_GETTABUP {
                        let Some(v) = (unsafe { LClosure::captures(closure).get(b) })
                            .and_then(|u| s.read_upval(u))
                        else {
                            return Err(bad(s));
                        };
                        v
                    } else if base + b < limit {
                        s.slot(base + b)
                    } else {
                        return Err(bad(s));
                    };
                    let k = table_key(s, unsafe { &*p }, base, limit, i.op(), c)
                        .ok_or_else(|| bad(s))?;
                    if i.op() == OP_SELF {
                        if a + 1 >= limit {
                            return Err(bad(s));
                        }
                        s.put(a + 1, value);
                    }
                    if luaV_fastload(s, a, value, k).is_some() {
                        count_vm!(GetHit);
                    } else if i.op() == OP_SELF
                        && let Some(method) = indexed_field(s, value, k)
                    {
                        count_vm!(TableIndex);
                        s.put(a, method);
                    } else {
                        let v = unsafe { luaV_getmiss(l, value, k) }?;
                        unsafe { (*l).put(a, v) };
                    }
                }
                OP_SETTABLE if base + b < limit && base + c < limit && i.0 & (1 << 15) == 0 => {
                    let dst = s.slot(a);
                    let key = s.slot(base + b);
                    let v = s.slot(base + c);
                    if let Some(k) = key.as_integer()
                        && luaV_arrayset(s, dst, k, v)
                    {
                        count_vm!(SetHit);
                    } else {
                        unsafe { luaV_set_mode::<true>(l, dst, key, v) }?;
                    }
                }
                OP_SETI
                    if base + c < limit
                        && i.0 & (1 << 15) == 0
                        && luaV_arrayset(s, s.slot(a), b as i64, s.slot(base + c)) =>
                {
                    count_vm!(SetHit);
                }
                OP_SETTABUP | OP_SETTABLE | OP_SETI | OP_SETFIELD => {
                    let dst = if i.op() == OP_SETTABUP {
                        let Some(v) = (unsafe { LClosure::captures(closure).get(i.a()) })
                            .and_then(|u| s.read_upval(u))
                        else {
                            return Err(bad(s));
                        };
                        v
                    } else {
                        s.slot(a)
                    };
                    let (k, value) = table_assignment(s, unsafe { &*p }, base, limit, i)
                        .ok_or_else(|| bad(s))?;
                    unsafe { luaV_set_mode::<true>(l, dst, k, value) }?;
                }
                OP_CONCAT if b >= 2 && a + b <= limit => unsafe {
                    luaV_concat(l, a, b)?;
                    (*l).set_top(limit)
                },
                OP_LEN if base + b < limit => {
                    let v = s.slot(base + b);
                    if let Some(text) = v.string() {
                        s.put(
                            a,
                            TValue::integer(unsafe { string_view(text).len() as i64 }),
                        );
                    } else {
                        let v = unsafe { luaV_objlen(l, v) }?;
                        unsafe { (*l).put(a, v) };
                    }
                }
                OP_NOT if base + b < limit => s.put(a, TValue::boolean(!s.slot(base + b).truth())),
                OP_UNM | OP_BNOT if base + b < limit => {
                    let x = s.slot(base + b);
                    let v = match primitive(i.op(), x, x).map_err(|msg| error(s, msg))? {
                        Some(v) => v,
                        None => unsafe {
                            luaT_trybinTM(l, x, x, if i.op() == OP_UNM { TM_UNM } else { TM_BNOT })
                        }?,
                    };
                    unsafe { (*l).put(a, v) };
                }
                OP_ADDI..=OP_SHR if base + b < limit => {
                    let x = s.slot(base + b);
                    let imm = TValue::integer(c as i64 - 127);
                    let (op, x, y) = match i.op() {
                        OP_ADDI => (OP_ADD, x, imm),
                        OP_SHLI => (OP_SHL, imm, x),
                        OP_SHRI => (OP_SHR, x, imm),
                        OP_ADDK..=OP_BXORK => {
                            let Some(&k) = (unsafe { (&*p).constants.get(c) }) else {
                                return Err(bad(s));
                            };
                            (i.op() - OP_ADDK + OP_ADD, x, k)
                        }
                        op if base + c < limit => (op, x, s.slot(base + c)),
                        _ => return Err(bad(s)),
                    };
                    if let Some(v) = primitive(op, x, y).map_err(|msg| error(s, msg))? {
                        s.put(a, v);
                        pc += 1;
                    }
                }
                OP_MMBIN | OP_MMBINI | OP_MMBINK => {
                    if pc < 2 || !(TM_ADD..TM_UNM).contains(&c) {
                        return Err(bad(s));
                    }
                    let prev = unsafe { (&*p).code[pc - 2] };
                    let dest = base + prev.a();
                    if dest >= limit || !(OP_ADDI..=OP_SHR).contains(&prev.op()) {
                        return Err(bad(s));
                    }
                    let mut x = s.slot(a);
                    let mut y = match i.op() {
                        OP_MMBIN if base + b < limit => s.slot(base + b),
                        OP_MMBINI => TValue::integer(b as i64 - 127),
                        OP_MMBINK => *unsafe { (&*p).constants.get(b) }.ok_or_else(|| bad(s))?,
                        _ => return Err(bad(s)),
                    };
                    if i.op() != OP_MMBIN && i.0 & (1 << 15) != 0 {
                        std::mem::swap(&mut x, &mut y)
                    }
                    let result = unsafe { luaT_trybinTM(l, x, y, c) }?;
                    unsafe { (*l).put(dest, result) };
                }
                OP_FORPREP if a + 2 < limit => {
                    if !forprep(s, a)?
                        || (!cfg!(feature = "plain-dispatch") && !s.hooks.tracing() && {
                            // SELF cannot start a numeric block. Skip the large
                            // analysis frame entirely for method-driven loops.
                            count_vm!(NumericAttempt);
                            let method = unsafe { (&*p).code.get(pc) }
                                .is_some_and(|first| first.op() == OP_SELF);
                            if method {
                                count_vm!(NumericSelfSkip);
                            }
                            // A leaf call may require an initial frame allocation.
                            // Execute that first iteration normally, including
                            // allocation failure and its exact stack position.
                            if !method && !s.calls.has_space() {
                                retry_block = Some((func, pc));
                            }
                            if !method && run_numeric_block(s, unsafe { &*p }, base, pc, i) {
                                true
                            } else {
                                let Entry::Dispatch(next) = (unsafe {
                                    run_prefix::<true>(s, func, base, limit, closure, p, pc)
                                }) else {
                                    unreachable!("loop prefixes stop before returns")
                                };
                                pc = next;
                                false
                            }
                        })
                    {
                        pc += i.bx() + 1;
                    }
                }
                OP_FORLOOP if a + 2 < limit && i.bx() <= pc => {
                    if s.slot(a).tt == LUA_VNUMFLT {
                        let end = s.slot(a).number().unwrap();
                        let step = s.slot(a + 1).number().ok_or_else(|| bad(s))?;
                        let idx = s.slot(a + 2).number().ok_or_else(|| bad(s))? + step;
                        if if step > 0.0 { idx <= end } else { end <= idx } {
                            s.put(a + 2, TValue::float(idx));
                            pc -= i.bx()
                        }
                        continue;
                    }
                    let Some(again) = integer_for_step(s, a) else {
                        return Err(bad(s));
                    };
                    if again {
                        pc -= i.bx();
                        if retry_block == Some((func, pc)) {
                            retry_block = None;
                            if s.calls.has_space() && !s.hooks.enabled() && s.top == limit && pc > 0
                            {
                                let proto = unsafe { &*p };
                                let prep = proto.code[pc - 1];
                                if prep.op() == OP_FORPREP
                                    && prep.a() == i.a()
                                    && prep.bx() + 1 == i.bx()
                                    && run_numeric_block(s, proto, base, pc, prep)
                                {
                                    pc += i.bx();
                                }
                            }
                        }
                    }
                }
                OP_ERRNNIL => {
                    if s.slot(a).tt != LUA_TNIL {
                        let name = if i.bx() == 0 {
                            &b"?"[..]
                        } else {
                            let st = unsafe { (&*p).constants.get(i.bx() - 1) }
                                .and_then(|v| v.string())
                                .ok_or_else(|| bad(s))?;
                            unsafe { string_view(st).as_bytes() }
                        };
                        return Err(error(
                            s,
                            &[b"global '".as_slice(), name, b"' already defined"].concat(),
                        ));
                    }
                }
                OP_CLOSURE => {
                    let Some(&child) = (unsafe { (&*p).children.get(i.bx()) }) else {
                        return Err(bad(s));
                    };
                    let Some(new) =
                        s.luaF_newLclosure(child.value(), Some((s.slot(base - 1), base)))
                    else {
                        return Err(memory(s));
                    };
                    s.put(a, new);
                    s.luaC_checkGC();
                }
                OP_TBC => {
                    let name = unsafe { (*p).local_name(pc - 1, i.a()) };
                    s.luaF_newtbcupval(a, name)?;
                }
                OP_CLOSE => unsafe { crate::core::lfunc::luaF_close(l, a, LUA_OK) }?,
                OP_JMP => {
                    pc = pc.checked_add_signed(i.sj()).ok_or_else(|| bad(s))?;
                    if i.sj() < 0
                        && !cfg!(feature = "plain-dispatch")
                        && !s.hooks.enabled()
                        && !crate::CLI_INTERRUPT.load(std::sync::atomic::Ordering::Relaxed)
                    {
                        // The current frame is still live. Resume at the first
                        // instruction that needs the full dispatcher.
                        let Entry::Dispatch(next) =
                            (unsafe { run_prefix::<true>(s, func, base, limit, closure, p, pc) })
                        else {
                            unreachable!("loop prefixes stop before returns")
                        };
                        pc = next;
                    }
                }
                OP_EQ..=OP_TESTSET => {
                    let k = i.0 & (1 << 15) != 0;
                    let x = s.slot(a);
                    // A truth test has no immediate operand or metamethod.
                    // Keep the common jump validation and hook behavior.
                    let cond = if i.op() == OP_TEST {
                        x.truth()
                    } else {
                        // An immediate comparison operand fits exactly in either
                        // representation. For numbers, use the register's type.
                        // Preserve the original type for metamethods.
                        let imm = if x.tt == LUA_VNUMFLT || (x.tt != LUA_TNUMBER && c != 0) {
                            TValue::float((b as i64 - 127) as f64)
                        } else {
                            TValue::integer(b as i64 - 127)
                        };
                        match i.op() {
                            OP_EQ if base + b < limit => {
                                let y = s.slot(base + b);
                                unsafe { luaV_equalobj(l, x, y) }?
                            }
                            OP_EQK => x.raw_equal(
                                *unsafe { (&*p).constants.get(b) }.ok_or_else(|| bad(s))?,
                            ),
                            OP_EQI => equal_immediate(x, b),
                            OP_LT | OP_LE if base + b < limit => {
                                let y = s.slot(base + b);
                                unsafe { luaV_order(l, x, y, i.op() == OP_LE) }?
                            }
                            OP_LTI | OP_LEI => unsafe { luaV_order(l, x, imm, i.op() == OP_LEI) }?,
                            OP_GTI | OP_GEI => unsafe { luaV_order(l, imm, x, i.op() == OP_GEI) }?,
                            OP_TESTSET if base + b < limit => {
                                let v = s.slot(base + b);
                                if v.truth() == k {
                                    s.put(a, v)
                                }
                                v.truth()
                            }
                            _ => return Err(bad(s)),
                        }
                    };
                    let s = unsafe { &mut *l };
                    let Some(&jump) = unsafe { (&*p).code.get(pc) }.filter(|j| j.op() == OP_JMP)
                    else {
                        return Err(bad(s));
                    };
                    pc += 1;
                    // Comparisons used as values branch over LFALSESKIP
                    // to LOADTRUE. Materialize the result in one dispatch
                    // only when both arms write the same valid register.
                    if !cfg!(feature = "plain-dispatch")
                        && jump.sj() == 1
                        && !s.hooks.enabled()
                        && let Some(&[no, yes]) = (unsafe { (&*p).code.get(pc..pc + 2) })
                        && no.op() == OP_LFALSESKIP
                        && yes.op() == OP_LOADTRUE
                        && no.a() == yes.a()
                        && base + no.a() < limit
                    {
                        s.put(base + no.a(), TValue::boolean(cond == k));
                        pc += 2;
                    } else if cond == k {
                        pc = pc.checked_add_signed(jump.sj()).ok_or_else(|| bad(s))?
                    }
                }
                OP_TFORPREP if a + 3 < limit => {
                    let closing = s.slot(a + 3);
                    s.put(a + 3, s.slot(a + 2));
                    s.put(a + 2, closing);
                    // Nil and false have no close action or diagnostic name.
                    if closing.truth() {
                        s.luaF_newtbcupval(a + 2, unsafe { (*p).local_name(pc - 1, i.a() + 2) })?;
                    }
                    pc += i.bx();
                }
                OP_TFORLOOP if a + 3 < limit && i.bx() <= pc => {
                    if s.slot(a + 3).tt != LUA_TNIL {
                        pc -= i.bx()
                    }
                }
                OP_CALL | OP_TFORCALL => {
                    let (a, b, c) = if i.op() == OP_TFORCALL {
                        if a + 5 >= limit || c == 0 {
                            return Err(bad(s));
                        }
                        if !cfg!(feature = "plain-dispatch")
                            && c <= 2
                            && !s.hooks.enabled()
                            && builtin_frame_available(s, a + 3)
                            && s.top == limit
                            && s.has_space(LUA_MINSTACK)
                            && let Some((key, value)) =
                                iterator_pair(s, a, &mut iterator_hints[(a / 4) % 4])
                        {
                            count_vm!(Library);
                            s.put(a + 3, key);
                            if c == 2 {
                                s.put(a + 4, value);
                            }
                            s.top = a + 3 + c;
                            s.set_top(limit);
                            continue;
                        }
                        if !cfg!(feature = "plain-dispatch")
                            && c <= 2
                            && last_iterator_miss != pc
                            && !s.hooks.enabled()
                            && s.calls.has_space()
                            && s.top == limit
                            && s.openupval.is_null()
                            && s.slot(a + 1).as_integer().is_some()
                            && s.slot(a + 3).as_integer().is_some()
                            && let Some(next) = s.slot(a).lua_closure()
                        {
                            // SAFETY: the loop retains the live iterator and its caller.
                            // There are no calls, writes to objects, or allocation here.
                            let callee = unsafe { &*(*next).prototype };
                            if super::integers::iterator(s, base, unsafe { &*p }, pc - 1, callee)
                                .is_some()
                            {
                                s.hooks.current.wanted = c as c_int;
                                continue;
                            }
                            // Missing an optimization is harmless even when another
                            // function later reaches the same bytecode offset.
                            last_iterator_miss = pc;
                        }
                        s.put(a + 5, s.slot(a + 3));
                        s.put(a + 4, s.slot(a + 1));
                        s.put(a + 3, s.slot(a));
                        (a + 3, 3, c + 1)
                    } else {
                        (a, b, c)
                    };
                    if (b != 0 && a + b > limit) || (c != 0 && a + c - 1 > limit) {
                        return Err(bad(s));
                    }
                    if b != 0 {
                        s.top = a + b
                    }
                    if s.top <= a {
                        return Err(bad(s));
                    }
                    let top = s.top;
                    let b = if s.slot(a).tt & 15 != LUA_TFUNCTION {
                        crate::core::ldo::tryfuncTM(s, a)?;
                        s.top - a
                    } else {
                        b
                    };
                    let extraargs = (s.top - top) as u8;
                    let wanted = c as c_int - 1;
                    if let Some(next) = s.slot(a).lua_closure() {
                        let callee = unsafe { (*next).prototype };
                        if !cfg!(feature = "plain-dispatch")
                            && !s.hooks.enabled()
                            && let Some(v) = try_leaf(s, a, b)
                        {
                            count_vm!(Leaf);
                            // The leaf has already executed, including any upvalue
                            // update. Open calls expose exactly one result. Fixed
                            // calls pad missing results with the dead registers.
                            if wanted == 0 {
                                s.top = a;
                            } else {
                                s.put(a, v);
                                s.top = a + 1;
                            }
                            if wanted != LUA_MULTRET && s.top != limit {
                                s.set_top(limit);
                            }
                            continue;
                        }
                        // Reserve both stores before publishing another frame.
                        // Stack overflow can run a finalizer that inspects this caller.
                        let layout = unsafe { FrameLayout::from(&*callee) };
                        reserve_frame(s, layout, 0)?;
                        if s.reserve_call().is_none() {
                            return Err(memory(s));
                        }
                        // Preserve the parent's bytecode and hook bounds.
                        let parent = CallInfo {
                            func,
                            base,
                            pc,
                            wanted,
                            ..s.hooks.frame()
                        };
                        if s.save_caller(parent.save()).is_none() {
                            return Err(memory(s));
                        }
                        let (next_base, next_limit) = prepare(s, a, layout, false, extraargs)?;
                        let start = match unsafe {
                            run_prefix::<false>(s, a, next_base, next_limit, next, callee, 0)
                        } {
                            Entry::Returned(n) => {
                                count_vm!(PrefixReturn);
                                // VARARGPREP may have published a temporary frame.
                                s.hooks.current = s.calls.pop().save();
                                s.base = base;
                                finish_results(s, a, n, wanted, limit);
                                continue;
                            }
                            Entry::Dispatch(pc) => {
                                count_vm!(FullFrame);
                                pc
                            }
                        };
                        func = a;
                        closure = next;
                        p = callee;
                        (base, limit) = (next_base, next_limit);
                        unsafe { lhooks::enter_lua(l, func, base, limit, p, false, extraargs)? };
                        pc = start;
                    } else {
                        let mut try_loop = false;
                        let f = s.slot(a).as_c_function().ok_or_else(|| bad(s))?;
                        if !cfg!(feature = "plain-dispatch")
                            && !s.hooks.enabled()
                            && extraargs == 0
                            && c > 0
                            && s.has_space(LUA_MINSTACK)
                            && f as usize != last_miss
                        {
                            // Generic for requests four results. A plain table has
                            // no __pairs method, and Next has no captured values.
                            if c == 5
                                && b == 2
                                && a + 4 <= limit
                                && s.slot(a).tt == LUA_VLCF
                                && std::ptr::fn_addr_eq(
                                    f,
                                    crate::libs::lbaselib::Pairs as lua_CFunction,
                                )
                                && s.slot(a + 1).table().is_some()
                                && s.metatable(s.slot(a + 1)).tt == LUA_TNIL
                                && builtin_frame_available(s, a)
                                && let Some(generator) =
                                    s.luaF_newCclosure(crate::libs::lbaselib::Next, 0)
                            {
                                count_vm!(Library);
                                s.put(a, generator);
                                // The state already occupies a + 1. Clear both the
                                // control and closing values with the unused slots.
                                s.set_top(limit);
                                continue;
                            }
                            if crate::libs::lstrlib::byte_call(s, a, f, c - 1) {
                                count_vm!(Byte);
                                s.set_top(limit);
                                continue;
                            }
                            let pair = if c > 3 {
                                None
                            } else if std::ptr::fn_addr_eq(
                                f,
                                crate::libs::lbaselib::Assert as lua_CFunction,
                            ) && s.top > a + 1
                                && s.slot(a + 1).truth()
                                && c <= 2
                            {
                                Some((s.slot(a + 1), TValue::NIL))
                            } else if std::ptr::fn_addr_eq(
                                f,
                                crate::libs::lbaselib::Type as lua_CFunction,
                            ) && s.top > a + 1
                            {
                                // Reuse the canonical name only when no GC step is due.
                                let tag = s.slot(a + 1).tt & 15;
                                let name = crate::core::lapi::type_name(tag.into());
                                s.cached_string(name.to_bytes()).map(|v| (v, TValue::NIL))
                            } else if s.top == a + 2
                                && std::ptr::fn_addr_eq(
                                    f,
                                    crate::libs::lbaselib::ToNumber as lua_CFunction,
                                )
                            {
                                // One argument has no explicit base or missing-value
                                // error. Reuse the same parser as the base library.
                                Some((s.slot(a + 1).numeric().unwrap_or(TValue::NIL), TValue::NIL))
                            } else if let Some(v) = crate::libs::lmathlib::numeric_call(s, a, f) {
                                Some((v, TValue::NIL))
                            } else {
                                builtin_call(s, a, f)
                                    .or_else(|| crate::libs::lutf8lib::scan_call(s, a, f))
                            };
                            if let Some((first, second)) = pair {
                                count_vm!(Library);
                                if c >= 2 {
                                    s.put(a, first);
                                }
                                if c == 3 {
                                    s.put(a + 1, second);
                                }
                                s.top = a + c - 1;
                                s.set_top(limit);
                                continue;
                            }
                            if !crate::libs::lstrlib::retry_call(f)
                                && !crate::libs::loadlib::is_require(f)
                            {
                                last_miss = f as usize;
                                try_loop =
                                    !cfg!(feature = "vm-profile") && i.op() == OP_CALL && b > 0;
                            }
                        }
                        #[cfg(feature = "vm-profile")]
                        {
                            count_vm!(GeneralC);
                            use crate::profile::Event::*;
                            let reason = if s.hooks.enabled() {
                                HookC
                            } else if extraargs != 0 {
                                CallableC
                            } else if c == 0 {
                                MultiC
                            } else if !s.has_space(LUA_MINSTACK) {
                                StackC
                            } else {
                                OtherC
                            };
                            crate::profile::event(reason, 1);
                        }
                        let status = unsafe { luaD_call_c(l, a, wanted, extraargs, f) };
                        if status != LUA_OK {
                            return Err(status);
                        }
                        // Stack growth may have invalidated every old slot address.
                        if c != 0 {
                            unsafe { (*l).set_top(limit) }
                            // Only probe after a synchronous return. A yielding
                            // call exits above and resumes at its ordinary PC.
                            if try_loop
                                && let Some(at) =
                                    (unsafe { repeat_host(l, base, limit, p, pc, closure) })?
                            {
                                retry_block = None;
                                pc = at;
                            } else if !cfg!(feature = "plain-dispatch")
                                && i.op() == OP_CALL
                                && b != 0
                                && retry_block.is_none()
                                && !crate::CLI_INTERRUPT.load(std::sync::atomic::Ordering::Relaxed)
                            {
                                // The host has returned and any stack relocation
                                // is over. Re-read all operands and hook flags.
                                // Stop before an observable call or a frame exit.
                                let Entry::Dispatch(next) = (unsafe {
                                    run_prefix::<true>(&mut *l, func, base, limit, closure, p, pc)
                                }) else {
                                    unreachable!("prefix stops before returns")
                                };
                                pc = next;
                            }
                        }
                    }
                }
                OP_TAILCALL | OP_RETURN | OP_RETURN0 | OP_RETURN1 => {
                    let mut first = a;
                    let n = match i.op() {
                        OP_TAILCALL => {
                            if b != 0 {
                                if a + b > limit {
                                    return Err(bad(s));
                                }
                                s.top = a + b;
                            }
                            if s.top <= a {
                                return Err(bad(s));
                            }
                            // Close before resolving __call, as in OP_TAILCALL.
                            if s.tbclist() >= base {
                                return Err(bad(s));
                            }
                            if !s.openupval.is_null() {
                                s.luaF_closeupval(base)
                            }
                            let top = s.top;
                            if s.slot(a).tt & 15 != LUA_TFUNCTION {
                                crate::core::ldo::tryfuncTM(s, a)?;
                            }
                            let extraargs = (s.top - top) as u8;
                            let width = s.top - a;
                            if let Some(next) = s.slot(a).lua_closure() {
                                let same = next == closure;
                                let callee = unsafe { (*next).prototype };
                                let layout = unsafe { FrameLayout::from(&*callee) };
                                let inherited = s.hooks.frame().extraargs;
                                reserve_frame(s, layout, base - (func + 1))?;
                                // No allocator or callback between the first write
                                // and fixed frame setup. Move left, preserving delta.
                                for r in 0..width {
                                    s.put(func + r, s.slot(a + r))
                                }
                                s.top = func + width;
                                closure = next;
                                p = callee;
                                (base, limit) = prepare(s, func, layout, true, inherited)?;
                                if same && !cfg!(feature = "plain-dispatch") && !s.hooks.enabled() {
                                    // SAFETY: the newly prepared frame keeps the closure and
                                    // prototype live. The integer trace cannot collect or call.
                                    unsafe { super::integers::tail(s, base, &*p, closure, pc - 1) };
                                }
                                match unsafe {
                                    run_prefix::<false>(s, func, base, limit, closure, p, 0)
                                } {
                                    Entry::Dispatch(at) => {
                                        unsafe {
                                            lhooks::enter_lua(
                                                l, func, base, limit, p, true, inherited,
                                            )?
                                        };
                                        pc = at;
                                        continue;
                                    }
                                    Entry::Returned(n) => {
                                        first = s.top - n;
                                        n
                                    }
                                }
                            } else {
                                let f = s.slot(a).as_c_function().ok_or_else(|| bad(s))?;
                                let status =
                                    unsafe { luaD_call_c(l, a, LUA_MULTRET, extraargs, f) };
                                if status != LUA_OK {
                                    return Err(status);
                                }
                                unsafe { (*l).top - a }
                            }
                        }
                        OP_RETURN0 => 0,
                        OP_RETURN1 => 1,
                        _ if b != 0 => b - 1,
                        _ if a <= s.top => s.top - a,
                        _ => return Err(bad(s)),
                    };
                    let s = unsafe { &mut *l };
                    let a = first;
                    if i.op() != OP_TAILCALL && a + n > limit && !(i.op() == OP_RETURN && b == 0) {
                        return Err(bad(s));
                    }
                    if s.tbclist() >= base {
                        unsafe { crate::core::lfunc::luaF_close(l, base, LUA_OK) }?;
                    } else if !s.openupval.is_null() {
                        s.luaF_closeupval(base)
                    }
                    let s = unsafe { &mut *l };
                    if s.hooks.returns() {
                        unsafe { lhooks::on_return(l, a, n)? };
                    }
                    let s = unsafe { &mut *l };
                    s.top = a + n;
                    if s.calls.len() == stop {
                        return Ok(n);
                    }
                    let parent = s.calls.pop();
                    lhooks::restore(s, parent);
                    let wanted = parent.wanted;
                    base = parent.base;
                    limit = parent.limit as usize;
                    pc = parent.pc;
                    s.base = base;
                    finish_results(s, func, n, wanted, limit);
                    func = parent.func;
                    closure = s.slot(base - 1).lua_closure().ok_or_else(|| bad(s))?;
                    p = unsafe { (*closure).prototype };
                }
                _ => return Err(bad(s)),
            }
        }
    }
}
