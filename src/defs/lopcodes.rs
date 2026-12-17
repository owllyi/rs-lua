// Numeric opcode order follows the Lua 5.5.1 instruction format.
pub(crate) const OP_MOVE: u8 = 0;
pub(crate) const OP_LOADI: u8 = 1;
pub(crate) const OP_LOADF: u8 = 2;
pub(crate) const OP_LOADK: u8 = 3;
pub(crate) const OP_LOADKX: u8 = 4;
pub(crate) const OP_LOADFALSE: u8 = 5;
pub(crate) const OP_LFALSESKIP: u8 = 6;
pub(crate) const OP_LOADTRUE: u8 = 7;
pub(crate) const OP_LOADNIL: u8 = 8;
pub(crate) const OP_GETUPVAL: u8 = 9;
pub(crate) const OP_SETUPVAL: u8 = 10;
pub(crate) const OP_GETTABUP: u8 = 11;
pub(crate) const OP_GETTABLE: u8 = 12;
pub(crate) const OP_GETI: u8 = 13;
pub(crate) const OP_GETFIELD: u8 = 14;
pub(crate) const OP_SETTABUP: u8 = 15;
pub(crate) const OP_SETTABLE: u8 = 16;
pub(crate) const OP_SETI: u8 = 17;
pub(crate) const OP_SETFIELD: u8 = 18;
pub(crate) const OP_NEWTABLE: u8 = 19;
pub(crate) const OP_SELF: u8 = 20;
pub(crate) const OP_ADDI: u8 = 21;
pub(crate) const OP_ADDK: u8 = 22;
pub(crate) const OP_SUBK: u8 = 23;
pub(crate) const OP_MULK: u8 = 24;
pub(crate) const OP_MODK: u8 = 25;
pub(crate) const OP_POWK: u8 = 26;
pub(crate) const OP_DIVK: u8 = 27;
pub(crate) const OP_IDIVK: u8 = 28;
pub(crate) const OP_BANDK: u8 = 29;
pub(crate) const OP_BORK: u8 = 30;
pub(crate) const OP_BXORK: u8 = 31;
pub(crate) const OP_SHLI: u8 = 32;
pub(crate) const OP_SHRI: u8 = 33;
pub(crate) const OP_ADD: u8 = 34;
pub(crate) const OP_SUB: u8 = 35;
pub(crate) const OP_MUL: u8 = 36;
pub(crate) const OP_MOD: u8 = 37;
pub(crate) const OP_POW: u8 = 38;
pub(crate) const OP_DIV: u8 = 39;
pub(crate) const OP_IDIV: u8 = 40;
pub(crate) const OP_BAND: u8 = 41;
pub(crate) const OP_BOR: u8 = 42;
pub(crate) const OP_BXOR: u8 = 43;
pub(crate) const OP_SHL: u8 = 44;
pub(crate) const OP_SHR: u8 = 45;
pub(crate) const OP_MMBIN: u8 = 46;
pub(crate) const OP_MMBINI: u8 = 47;
pub(crate) const OP_MMBINK: u8 = 48;
pub(crate) const OP_UNM: u8 = 49;
pub(crate) const OP_BNOT: u8 = 50;
pub(crate) const OP_NOT: u8 = 51;
pub(crate) const OP_LEN: u8 = 52;
pub(crate) const OP_CONCAT: u8 = 53;
pub(crate) const OP_CLOSE: u8 = 54;
pub(crate) const OP_TBC: u8 = 55;
pub(crate) const OP_JMP: u8 = 56;
pub(crate) const OP_EQ: u8 = 57;
pub(crate) const OP_LT: u8 = 58;
pub(crate) const OP_LE: u8 = 59;
pub(crate) const OP_EQK: u8 = 60;
pub(crate) const OP_EQI: u8 = 61;
pub(crate) const OP_LTI: u8 = 62;
pub(crate) const OP_LEI: u8 = 63;
pub(crate) const OP_GTI: u8 = 64;
pub(crate) const OP_GEI: u8 = 65;
pub(crate) const OP_TEST: u8 = 66;
pub(crate) const OP_TESTSET: u8 = 67;
pub(crate) const OP_CALL: u8 = 68;
pub(crate) const OP_TAILCALL: u8 = 69;
pub(crate) const OP_RETURN: u8 = 70;
pub(crate) const OP_RETURN0: u8 = 71;
pub(crate) const OP_RETURN1: u8 = 72;
pub(crate) const OP_FORLOOP: u8 = 73;
pub(crate) const OP_FORPREP: u8 = 74;
pub(crate) const OP_TFORPREP: u8 = 75;
pub(crate) const OP_TFORCALL: u8 = 76;
pub(crate) const OP_TFORLOOP: u8 = 77;
pub(crate) const OP_SETLIST: u8 = 78;
pub(crate) const OP_CLOSURE: u8 = 79;
pub(crate) const OP_VARARG: u8 = 80;
pub(crate) const OP_GETVARG: u8 = 81;
pub(crate) const OP_ERRNNIL: u8 = 82;
pub(crate) const OP_VARARGPREP: u8 = 83;
pub(crate) const OP_EXTRAARG: u8 = 84;

pub fn opcode_name(id: u8) -> Option<&'static str> {
    Some(match id {
        OP_MOVE => "MOVE",
        OP_LOADI => "LOADI",
        OP_LOADF => "LOADF",
        OP_LOADK => "LOADK",
        OP_LOADKX => "LOADKX",
        OP_LOADFALSE => "LOADFALSE",
        OP_LFALSESKIP => "LFALSESKIP",
        OP_LOADTRUE => "LOADTRUE",
        OP_LOADNIL => "LOADNIL",
        OP_GETUPVAL => "GETUPVAL",
        OP_SETUPVAL => "SETUPVAL",
        OP_GETTABUP => "GETTABUP",
        OP_GETTABLE => "GETTABLE",
        OP_GETI => "GETI",
        OP_GETFIELD => "GETFIELD",
        OP_SETTABUP => "SETTABUP",
        OP_SETTABLE => "SETTABLE",
        OP_SETI => "SETI",
        OP_SETFIELD => "SETFIELD",
        OP_NEWTABLE => "NEWTABLE",
        OP_SELF => "SELF",
        OP_ADDI => "ADDI",
        OP_ADDK => "ADDK",
        OP_SUBK => "SUBK",
        OP_MULK => "MULK",
        OP_MODK => "MODK",
        OP_POWK => "POWK",
        OP_DIVK => "DIVK",
        OP_IDIVK => "IDIVK",
        OP_BANDK => "BANDK",
        OP_BORK => "BORK",
        OP_BXORK => "BXORK",
        OP_SHLI => "SHLI",
        OP_SHRI => "SHRI",
        OP_ADD => "ADD",
        OP_SUB => "SUB",
        OP_MUL => "MUL",
        OP_MOD => "MOD",
        OP_POW => "POW",
        OP_DIV => "DIV",
        OP_IDIV => "IDIV",
        OP_BAND => "BAND",
        OP_BOR => "BOR",
        OP_BXOR => "BXOR",
        OP_SHL => "SHL",
        OP_SHR => "SHR",
        OP_MMBIN => "MMBIN",
        OP_MMBINI => "MMBINI",
        OP_MMBINK => "MMBINK",
        OP_UNM => "UNM",
        OP_BNOT => "BNOT",
        OP_NOT => "NOT",
        OP_LEN => "LEN",
        OP_CONCAT => "CONCAT",
        OP_CLOSE => "CLOSE",
        OP_TBC => "TBC",
        OP_JMP => "JMP",
        OP_EQ => "EQ",
        OP_LT => "LT",
        OP_LE => "LE",
        OP_EQK => "EQK",
        OP_EQI => "EQI",
        OP_LTI => "LTI",
        OP_LEI => "LEI",
        OP_GTI => "GTI",
        OP_GEI => "GEI",
        OP_TEST => "TEST",
        OP_TESTSET => "TESTSET",
        OP_CALL => "CALL",
        OP_TAILCALL => "TAILCALL",
        OP_RETURN => "RETURN",
        OP_RETURN0 => "RETURN0",
        OP_RETURN1 => "RETURN1",
        OP_FORLOOP => "FORLOOP",
        OP_FORPREP => "FORPREP",
        OP_TFORPREP => "TFORPREP",
        OP_TFORCALL => "TFORCALL",
        OP_TFORLOOP => "TFORLOOP",
        OP_SETLIST => "SETLIST",
        OP_CLOSURE => "CLOSURE",
        OP_VARARG => "VARARG",
        OP_GETVARG => "GETVARG",
        OP_ERRNNIL => "ERRNNIL",
        OP_VARARGPREP => "VARARGPREP",
        OP_EXTRAARG => "EXTRAARG",
        _ => return None,
    })
}
/// Standard Lua 5.5 iABC/iABx/iAsBx instruction. Keep the original bits,
/// even for fields not needed by the execution fast path.
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
pub(crate) struct Instruction(pub u32);
impl Instruction {
    pub fn c(self) -> usize {
        (self.0 >> 24) as usize
    }
    pub fn op(self) -> u8 {
        (self.0 & 127) as u8
    }
    pub fn a(self) -> usize {
        ((self.0 >> 7) & 255) as usize
    }
    pub fn bx(self) -> usize {
        (self.0 >> 15) as usize
    }
    pub fn sj(self) -> isize {
        (self.0 >> 7) as isize - 16_777_215
    }
    pub fn sbx(self) -> i64 {
        self.bx() as i64 - 65535
    }
    pub fn b(self) -> usize {
        ((self.0 >> 16) & 255) as usize
    }
}

/// Scratch representation only. The persisted instruction remains 4 bytes.
#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct Decoded {
    pub word: Instruction,
    pub op: u8,
    pub a: u8,
    pub b: u8,
    pub c: u8,
}
impl From<Instruction> for Decoded {
    fn from(word: Instruction) -> Self {
        Self {
            word,
            op: word.op(),
            a: word.a() as u8,
            b: word.b() as u8,
            c: word.c() as u8,
        }
    }
}
const _: () = assert!(size_of::<Decoded>() == 8);
