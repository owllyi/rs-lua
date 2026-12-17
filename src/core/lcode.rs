use super::{
    lfunc::{Constant, DebugData, Proto},
    lobject::exact_integer,
};
use crate::defs::lopcodes::*;
use std::{
    collections::{HashMap, hash_map::Entry},
    sync::Arc,
};

pub(crate) struct Label {
    pub name: Arc<[u8]>,
    pub line: usize,
    // Globals and folded locals have scope but no register. Record
    // their position in Scope::names separately from the stack level.
    pub declarations: usize,
    pub level: usize,
    pub pc: usize,
    pub close: bool,
}
pub(crate) enum DeclKind {
    Literal(Constant),
    Global(bool),
}
pub(crate) struct Declaration {
    pub name: Option<Arc<[u8]>>,
    pub at: usize,
    pub kind: DeclKind,
}
pub(crate) struct Scope {
    pub names: Vec<Declaration>,
    pub base: usize,
    pub is_loop: bool,
    pub labels: Vec<Label>,
    pub pending: Vec<Label>,
}
const COMPACT_LIMIT: usize = 80;
const COMPACT_SIZE: usize = 128;
const _: () = assert!(
    COMPACT_SIZE.is_power_of_two()
        && COMPACT_LIMIT < COMPACT_SIZE
        && COMPACT_LIMIT <= u8::MAX as usize
);

#[derive(Clone, Copy)]
enum SmallKey<'a> {
    Integer(i64),
    Name(&'a [u8]),
}
impl SmallKey<'_> {
    fn home(self) -> usize {
        match self {
            Self::Integer(n) => (n as usize).wrapping_mul(37) & (COMPACT_SIZE - 1),
            Self::Name(s) => {
                let mut h = s.len() as u32;
                for b in s.iter().rev().take(8) {
                    h = h.wrapping_mul(31).wrapping_add(*b as u32);
                }
                h as usize & (COMPACT_SIZE - 1)
            }
        }
    }
    fn matches(self, k: &Constant) -> bool {
        match (self, k) {
            (Self::Integer(a), Constant::Integer(b)) => a == *b,
            (Self::Name(a), Constant::String(_, b)) => a == b.as_ref(),
            _ => false,
        }
    }
}
pub(crate) struct FuncState {
    pub scopes: Vec<Scope>,
    pub p: Proto,
    pool: HashMap<Constant, usize>,
    compact: Option<Box<[u8; COMPACT_SIZE]>>,
    strings: HashMap<Arc<[u8]>, usize>,
    last_target: usize,
    previous: usize,
    since_abs: usize,
    pub local_prefixes: u64,
    pub has_declarations: bool,
    pub needclose: bool,
    pub env_up: Option<u8>,
    pub captured: Vec<usize>,
    pub closing: Vec<usize>,
}

impl FuncState {
    pub fn main(name: &[u8]) -> Self {
        let mut fs = Self {
            p: Proto {
                slots: 2,
                flags: 1,
                up: vec![[1, 0, 0]],
                debug: DebugData {
                    source: Some(Arc::from(name)),
                    names: vec![Some(Arc::from(&b"_ENV"[..]))],
                    ..Default::default()
                },
                ..Default::default()
            },
            pool: HashMap::new(),
            compact: None,
            strings: HashMap::new(),
            previous: 0,
            since_abs: 0,
            last_target: 0,
            local_prefixes: 0,
            has_declarations: false,
            needclose: false,
            env_up: Some(0),
            captured: vec![],
            closing: vec![],
            scopes: vec![],
        };
        fs.abc(OP_VARARGPREP, 0, 0, 0, 1);
        fs
    }
    pub fn mark_target(&mut self) -> usize {
        self.last_target = self.p.code.len();
        self.last_target
    }
    pub fn previous_instruction(&mut self) -> Option<&mut Instruction> {
        if self.p.code.len() > self.last_target {
            self.p.code.last_mut()
        } else {
            None
        }
    }
    pub fn slots(&mut self, n: usize) {
        self.p.slots = self.p.slots.max(n as u8)
    }
    pub fn emit(&mut self, i: Instruction, line: usize) {
        self.p.code.push(i);
        self.save_line(line);
    }
    // luaK_fixline rewrites the last entry after emission. An absolute
    // entry stays absolute even when the corrected line is close enough
    // for a delta. This also resets the interval for the next anchor.
    pub fn fix_line(&mut self, line: usize) {
        if self.previous == line {
            return;
        }
        let delta = self.p.debug.lines.pop().unwrap();
        if delta == 128 {
            self.p.debug.abs.pop();
            self.since_abs = 128;
        } else {
            self.previous = self
                .previous
                .checked_add_signed(-isize::from(delta as i8))
                .unwrap();
            self.since_abs -= 1;
        }
        self.save_line(line);
    }
    fn save_line(&mut self, line: usize) {
        let pc = self.p.code.len() - 1;
        let delta = line as isize - self.previous as isize;
        if delta.unsigned_abs() >= 128 || self.since_abs >= 128 {
            let mut info = [0u8; 8];
            info[..4].copy_from_slice(&(pc as i32).to_le_bytes());
            info[4..].copy_from_slice(&(line as i32).to_le_bytes());
            self.p.debug.abs.push(info);
            self.p.debug.lines.push(128);
            self.since_abs = 1;
        } else {
            self.p.debug.lines.push(delta as u8);
            self.since_abs += 1;
        }
        self.previous = line;
    }
    pub fn abc(&mut self, op: u8, a: usize, b: usize, c: usize, line: usize) {
        debug_assert!(a < 256 && b < 256 && c < 256);
        self.emit(
            Instruction(
                u32::from(op) | ((a as u32) << 7) | ((b as u32) << 16) | ((c as u32) << 24),
            ),
            line,
        );
    }
    pub fn abx(&mut self, op: u8, a: usize, bx: usize, line: usize) {
        debug_assert!(a < 256 && bx < 1 << 17);
        self.emit(
            Instruction(u32::from(op) | ((a as u32) << 7) | ((bx as u32) << 15)),
            line,
        )
    }
    // Probe only the first 80 constant slots in a byte index. The
    // full compiler maps remain the fallback for larger functions. At most
    // 80 records can collide. Compare the original values for equality.
    // A miss below the limit reserves the next constant slot, which the
    // caller must append immediately. Later entries go into the full maps.
    fn compact_key(&mut self, key: SmallKey<'_>) -> Option<usize> {
        let n = self.p.constants.len();
        if n < 8 {
            return self.p.constants.iter().position(|k| key.matches(k));
        }
        if self.compact.is_none() {
            let mut slots = Box::new([0u8; COMPACT_SIZE]);
            for (i, value) in self.p.constants.iter().take(COMPACT_LIMIT).enumerate() {
                let key = match value {
                    Constant::Integer(v) => SmallKey::Integer(*v),
                    Constant::String(_, name) => SmallKey::Name(name),
                    _ => continue,
                };
                let mut pos = key.home();
                while slots[pos] != 0 {
                    pos = (pos + 1) & (COMPACT_SIZE - 1)
                }
                slots[pos] = (i + 1) as u8;
            }
            self.compact = Some(slots);
        }
        let slots = self.compact.as_mut().unwrap();
        let mut pos = key.home();
        while slots[pos] != 0 {
            let i = slots[pos] as usize - 1;
            if key.matches(&self.p.constants[i]) {
                return Some(i);
            }
            pos = (pos + 1) & (COMPACT_SIZE - 1);
        }
        if n < COMPACT_LIMIT {
            slots[pos] = (n + 1) as u8
        }
        None
    }
    pub fn fieldk(&mut self, name: &[u8]) -> usize {
        if let Some(i) = self.compact_key(SmallKey::Name(name)) {
            return i;
        }
        let t = if name.len() <= 40 { 4 } else { 20 };
        let n = self.p.constants.len();
        if n < COMPACT_LIMIT {
            return self.appendk(Constant::String(t, Arc::from(name)));
        }
        if let Some(&i) = self.strings.get(name) {
            return i;
        }
        let k = Arc::<[u8]>::from(name);
        self.strings.insert(k.clone(), n);
        self.appendk(Constant::String(t, k))
    }
    pub fn addk(&mut self, k: Constant) -> usize {
        if let Constant::String(kind, bytes) = k {
            if let Some(i) = self.compact_key(SmallKey::Name(&bytes)) {
                return i;
            }
            let idx = self.p.constants.len();
            if idx < COMPACT_LIMIT {
                return self.appendk(Constant::String(kind, bytes));
            }
            return *self.strings.entry(bytes).or_insert_with_key(|s| {
                self.p.constants.push(Constant::String(kind, s.clone()));
                idx
            });
        }
        if let Constant::Integer(n) = k {
            if let Some(i) = self.compact_key(SmallKey::Integer(n)) {
                return i;
            }
            if self.p.constants.len() < COMPACT_LIMIT {
                return self.appendk(k);
            }
        }
        let key = if let Constant::Float(bits) = k {
            // Match luaK_numberK's perturbed cache key. When it is still an
            // integer or collides, the reference appends a fresh constant.
            let n = f64::from_bits(bits);
            let scaled = n * (1.0 + f64::EPSILON);
            if n == 0.0 {
                Constant::Float(0)
            } else if exact_integer(scaled).is_some() {
                return self.appendk(k);
            } else {
                Constant::Float(scaled.to_bits())
            }
        } else {
            k.clone()
        };
        match self.pool.entry(key) {
            Entry::Occupied(entry) => {
                let idx = *entry.get();
                if self.p.constants[idx] == k || entry.key() == &Constant::Float(0) {
                    return idx;
                }
            }
            Entry::Vacant(entry) => {
                entry.insert(self.p.constants.len());
            }
        }
        self.appendk(k)
    }
    fn appendk(&mut self, k: Constant) -> usize {
        let idx = self.p.constants.len();
        self.p.constants.push(k);
        idx
    }
    // RK operands encode a pool index, even if the pool has grown past 256.
    // Insert on a miss as well: later instructions see that constant.
    pub fn shortk(&mut self, k: &Constant) -> Option<usize> {
        let idx = self.addk(k.clone());
        (idx < 256).then_some(idx)
    }
    pub fn load(&mut self, r: usize, k: Constant, line: usize) {
        self.slots(r + 1);
        match k {
            Constant::Nil => {
                if let Some(prev) = self.previous_instruction()
                    && prev.op() == OP_LOADNIL
                    && prev.a() <= r + 1
                    && r <= prev.a() + prev.b() + 1
                {
                    let first = prev.a().min(r);
                    let last = (prev.a() + prev.b()).max(r);
                    prev.0 = u32::from(OP_LOADNIL)
                        | ((first as u32) << 7)
                        | (((last - first) as u32) << 16);
                    return;
                }
                self.abc(OP_LOADNIL, r, 0, 0, line)
            }
            Constant::Boolean(b) => {
                self.abc(if b { OP_LOADTRUE } else { OP_LOADFALSE }, r, 0, 0, line)
            }
            Constant::Integer(i) if (-65535..=65536).contains(&i) => {
                self.abx(OP_LOADI, r, (i + 65535) as usize, line)
            }
            Constant::Float(bits)
                if exact_integer(f64::from_bits(bits))
                    .is_some_and(|i| (-65535..=65536).contains(&i)) =>
            {
                self.abx(
                    OP_LOADF,
                    r,
                    (f64::from_bits(bits) as i64 + 65535) as usize,
                    line,
                )
            }
            other => {
                let idx = self.addk(other);
                if idx < 1 << 17 {
                    self.abx(OP_LOADK, r, idx, line)
                } else {
                    self.abx(OP_LOADKX, r, 0, line);
                    self.emit(
                        Instruction(u32::from(OP_EXTRAARG) | ((idx as u32) << 7)),
                        line,
                    )
                }
            }
        }
    }
    pub fn child(&self, first: usize) -> Self {
        Self {
            p: Proto {
                slots: 2,
                first,
                debug: DebugData {
                    source: self.p.debug.source.clone(),
                    ..Default::default()
                },
                ..Default::default()
            },
            pool: HashMap::new(),
            compact: None,
            strings: HashMap::new(),
            previous: first,
            since_abs: 0,
            last_target: 0,
            local_prefixes: 0,
            has_declarations: false,
            needclose: false,
            env_up: None,
            captured: vec![],
            closing: vec![],
            scopes: vec![],
        }
    }
    pub fn ret(&mut self, r: usize, n: usize, line: usize) {
        let op = match n {
            0 => OP_RETURN0,
            1 => OP_RETURN1,
            _ => OP_RETURN,
        };
        self.abc(op, r, n + 1, 0, line)
    }
    pub fn results(&mut self, at: usize, count: Option<usize>) {
        let i = &mut self.p.code[at];
        i.0 = (i.0 & 0x00ff_ffff) | ((count.map_or(0, |n| n + 1) as u32) << 24);
        if i.op() == OP_VARARG {
            let base = i.a();
            self.slots(base + 1);
        }
    }
    pub fn finish(&mut self) {
        // Follow jump chains only after the last forward label was bound.
        for pc in 0..self.p.code.len() {
            if self.p.code[pc].op() != OP_JMP {
                continue;
            }
            let mut dst = pc;
            for _ in 0..100 {
                let Some(ins) = self.p.code.get(dst).filter(|i| i.op() == OP_JMP) else {
                    break;
                };
                dst = (dst + 1).wrapping_add_signed(ins.sj());
            }
            let offset = dst as isize - pc as isize - 1;
            if (-16_777_215..=16_777_216).contains(&offset) {
                self.p.code[pc].0 = u32::from(OP_JMP) | (((offset + 16_777_215) as u32) << 7)
            }
        }
        if self.p.flags & 2 != 0 {
            self.p.flags &= !1
        }
        for i in &mut self.p.code {
            match i.op() {
                OP_RETURN0 | OP_RETURN1 | OP_RETURN | OP_TAILCALL => {
                    if self.needclose || self.p.flags & 1 != 0 {
                        if i.op() != OP_TAILCALL {
                            i.0 = (i.0 & !127) | u32::from(OP_RETURN)
                        }
                        if self.needclose {
                            i.0 |= 1 << 15
                        }
                        if self.p.flags & 1 != 0 {
                            i.0 |= (self.p.params as u32 + 1) << 24
                        }
                    }
                }
                OP_GETVARG if self.p.flags & 2 != 0 => i.0 = (i.0 & !127) | u32::from(OP_GETTABLE),
                OP_VARARG if self.p.flags & 2 != 0 => i.0 |= 1 << 15,
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrected_lines_keep_absolute_markers() {
        let mut fs = FuncState::main(b"=lines");
        // The first line shift is absolute before correction, the next
        // one only after correction. The final delta is relative again.
        for (raw, corrected) in [(129, 2), (2, 130), (129, 128)] {
            fs.abc(OP_MOVE, 0, 0, 0, raw);
            fs.fix_line(corrected);
        }
        let debug = &fs.p.debug;
        assert_eq!(debug.lines, [1, 128, 128, 254]);
        assert_eq!(debug.abs.len(), 2);
        for (pc, line) in [1, 2, 130, 128].into_iter().enumerate() {
            assert_eq!(
                crate::core::ldebug::luaG_getfuncline(0, &debug.lines, &debug.abs, pc),
                Some(line)
            );
        }
    }

    #[test]
    fn field_and_literal_keep_one_constant_slot_across_index_growth() {
        let mut fs = FuncState::main(b"=pool");
        let key = Constant::String(4, Arc::from(b"field".as_slice()));
        assert_eq!(fs.fieldk(b"field"), 0);
        for n in 0..32 {
            assert_eq!(fs.addk(Constant::Integer(n)), n as usize + 1);
            assert_eq!(fs.addk(key.clone()), 0);
            assert_eq!(fs.fieldk(b"field"), 0);
        }
        assert_eq!(fs.p.constants.len(), 33);
    }
}
