//! Offline luac operations. These only inspect or transform prototypes.
use super::{
    ldebug::luaG_getfuncline,
    lfunc::{BinaryChunk, Constant, Proto},
    llex::SyntaxError,
};
use crate::defs::lopcodes::*;
use std::{
    fmt::{self, Write as _},
    io::{self, Write},
};

impl BinaryChunk {
    /// The standalone compiler loads its inputs under one protected
    /// native call to pmain. A direct, non-embedded compile starts at zero.
    pub fn compile_luac(bytes: &[u8], name: &[u8]) -> Result<Self, SyntaxError> {
        Self::compile_at_depth(bytes, name, 1)
    }

    /// Compile the same sequence of calls as luac, then install the actual
    /// prototypes. Their first upvalue now refers to the wrapper's _ENV.
    pub fn combine(self, others: Vec<Self>) -> Result<Self, SyntaxError> {
        if others.is_empty() {
            return Ok(self);
        }
        let source = b"(function()end)();\n".repeat(1 + others.len());
        let mut wrapper = Self::compile_luac(&source, b"=(luac)")?;
        for (slot, mut chunk) in wrapper
            .0
            .children
            .iter_mut()
            .zip(std::iter::once(self).chain(others))
        {
            if let Some(env) = chunk.0.up.first_mut() {
                env[0] = 0;
            }
            *slot = chunk.0;
        }
        Ok(wrapper)
    }

    /// Unlike an exact encode/decode round trip, a full luac dump of a
    /// stripped chunk writes a null name for each unnamed upvalue.
    pub fn encode_luac(mut self, strip: bool) -> Vec<u8> {
        fn restore_names(p: &mut Proto) {
            p.debug.names.resize(p.up.len(), None);
            for child in &mut p.children {
                restore_names(child);
            }
        }
        if !strip {
            restore_names(&mut self.0);
        }
        self.encode(strip)
    }

    /// Print luac's instruction listing, optionally including the debug tables.
    pub fn list(&self, out: &mut impl Write, full: bool) -> io::Result<()> {
        list_function(out, &self.0, full)
    }
}

// luac uses %.15g unconditionally, unlike Lua's round-trip number conversion.
// Derive the decimal exponent *after* rounding to 15 significant digits.
fn print_float(f: &mut fmt::Formatter<'_>, n: f64) -> fmt::Result {
    if n.is_nan() {
        return f.write_str(if n.is_sign_negative() { "-nan" } else { "nan" });
    }
    if n.is_infinite() {
        return write!(f, "{n}");
    }
    let sci = format!("{n:.14e}");
    let (mantissa, exp) = sci.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    if !(-4..15).contains(&exp) {
        let m = mantissa.trim_end_matches('0').trim_end_matches('.');
        return write!(f, "{m}e{exp:+03}");
    }
    let decimals = (14 - exp) as usize;
    let fixed = format!("{n:.decimals$}");
    let s = if decimals == 0 {
        &fixed
    } else {
        fixed.trim_end_matches('0').trim_end_matches('.')
    };
    f.write_str(s)?;
    if !s.contains('.') {
        f.write_str(".0")?;
    }
    Ok(())
}

struct Literal<'a>(&'a Constant);
impl fmt::Display for Literal<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Constant::Nil => f.write_str("nil"),
            Constant::Boolean(b) => write!(f, "{b}"),
            Constant::Integer(n) => write!(f, "{n}"),
            Constant::Float(bits) => print_float(f, f64::from_bits(*bits)),
            Constant::String(_, bytes) => {
                f.write_char('"')?;
                for &c in bytes.iter() {
                    match c {
                        b'"' => f.write_str("\\\"")?,
                        b'\\' => f.write_str("\\\\")?,
                        7 => f.write_str("\\a")?,
                        8 => f.write_str("\\b")?,
                        9 => f.write_str("\\t")?,
                        10 => f.write_str("\\n")?,
                        11 => f.write_str("\\v")?,
                        12 => f.write_str("\\f")?,
                        13 => f.write_str("\\r")?,
                        b' '..=b'~' => f.write_char(c.into())?,
                        _ => write!(f, "\\{c:03}")?,
                    }
                }
                f.write_char('"')
            }
        }
    }
}

fn invalid_operand() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "bad binary format (invalid instruction operand)",
    )
}

fn name(bytes: &[u8]) -> &[u8] {
    bytes.split(|&b| b == 0).next().unwrap()
}

fn upname(p: &Proto, index: usize) -> io::Result<&[u8]> {
    if index >= p.up.len() {
        return Err(invalid_operand());
    }
    Ok(name(
        p.debug
            .names
            .get(index)
            .and_then(|n| n.as_deref())
            .unwrap_or(b"-"),
    ))
}

// The runtime metamethod table is only built with c-api. MMBIN uses
// the contiguous arithmetic event indices, TM_ADD through TM_SHR.
fn event(c: usize) -> io::Result<&'static str> {
    const BINARY: [&str; 12] = [
        "__add", "__sub", "__mul", "__mod", "__pow", "__div", "__idiv", "__band", "__bor",
        "__bxor", "__shl", "__shr",
    ];
    BINARY
        .get(c.wrapping_sub(6))
        .copied()
        .ok_or_else(invalid_operand)
}

struct Count(usize);
impl fmt::Display for Count {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 == 0 {
            f.write_str("all")
        } else {
            write!(f, "{}", self.0 - 1)
        }
    }
}

fn operands(out: &mut impl Write, p: &Proto, pc: usize, i: Instruction) -> io::Result<()> {
    let (a, b, c, bx) = (i.a(), i.b(), i.c(), i.bx());
    let (sb, sc) = (b as i32 - 127, c as i32 - 127);
    let k = (i.0 >> 15) & 1;
    let suffix = if k == 1 { "k" } else { "" };
    let next = pc as isize + 2;
    let constant = |idx: usize| {
        p.constants
            .get(idx)
            .map(Literal)
            .ok_or_else(invalid_operand)
    };
    let extra = || {
        p.code
            .get(pc + 1)
            .filter(|x| x.op() == OP_EXTRAARG)
            .map(|x| (x.0 >> 7) as usize)
            .ok_or_else(invalid_operand)
    };
    match i.op() {
        OP_MOVE | OP_UNM..=OP_CONCAT => write!(out, "{a} {b}"),
        OP_LOADI | OP_LOADF => write!(out, "{a} {}", i.sbx()),
        OP_LOADK => write!(out, "{a} {bx}\t; {}", constant(bx)?),
        OP_LOADKX => write!(out, "{a}\t; {}", constant(extra()?)?),
        OP_LOADFALSE..=OP_LOADTRUE | OP_CLOSE | OP_TBC | OP_RETURN1 | OP_VARARGPREP => {
            write!(out, "{a}")
        }
        OP_LOADNIL => write!(out, "{a} {b}\t; {} out", b + 1),
        OP_GETUPVAL | OP_SETUPVAL => {
            write!(out, "{a} {b}\t; ")?;
            out.write_all(upname(p, b)?)
        }
        OP_GETTABUP => {
            write!(out, "{a} {b} {c}\t; ")?;
            out.write_all(upname(p, b)?)?;
            write!(out, " {}", constant(c)?)
        }
        OP_GETTABLE | OP_GETI | OP_ADD..=OP_SHR | OP_GETVARG => write!(out, "{a} {b} {c}"),
        OP_GETFIELD | OP_ADDK..=OP_BXORK => write!(out, "{a} {b} {c}\t; {}", constant(c)?),
        OP_SETTABUP | OP_SETFIELD => {
            write!(out, "{a} {b} {c}{suffix}\t; ")?;
            if i.op() == OP_SETTABUP {
                out.write_all(upname(p, a)?)?;
                out.write_all(b" ")?;
            }
            write!(out, "{}", constant(b)?)?;
            if k == 1 {
                write!(out, " {}", constant(c)?)?;
            }
            Ok(())
        }
        OP_SETTABLE | OP_SETI | OP_SELF => {
            write!(out, "{a} {b} {c}{suffix}")?;
            if k == 1 {
                write!(out, "\t; {}", constant(c)?)?;
            }
            Ok(())
        }
        OP_NEWTABLE | OP_SETLIST => {
            let (vb, vc) = (b & 63, (i.0 >> 22) as usize);
            write!(out, "{a} {vb} {vc}{suffix}")?;
            // 5.5.1 luac prints EXTRAARG * (MAXARG_C + 1), using C
            // rather than vC for the low part of a SETLIST comment.
            if i.op() == OP_NEWTABLE {
                write!(out, "\t; {}", vc + extra()? * 256)?;
            } else if k == 1 {
                write!(out, "\t; {}", c + extra()? * 256)?;
            }
            Ok(())
        }
        OP_ADDI | OP_SHLI | OP_SHRI => write!(out, "{a} {b} {sc}"),
        OP_MMBIN => write!(out, "{a} {b} {c}\t; {}", event(c)?),
        OP_MMBINI | OP_MMBINK => {
            let arg = if i.op() == OP_MMBINI { sb } else { b as i32 };
            write!(out, "{a} {arg} {c} {k}\t; {}", event(c)?)?;
            if i.op() == OP_MMBINK {
                write!(out, " {}", constant(b)?)?;
            }
            if k == 1 {
                out.write_all(b" flip")?;
            }
            Ok(())
        }
        OP_JMP => write!(out, "{}\t; to {}", i.sj(), next + i.sj()),
        OP_EQ..=OP_LE | OP_TESTSET => write!(out, "{a} {b} {k}"),
        OP_EQK => write!(out, "{a} {b} {k}\t; {}", constant(b)?),
        OP_EQI..=OP_GEI => write!(out, "{a} {sb} {k}"),
        OP_TEST => write!(out, "{a} {k}"),
        OP_CALL => write!(out, "{a} {b} {c}\t; {} in {} out", Count(b), Count(c)),
        OP_TAILCALL => write!(out, "{a} {b} {c}{suffix}\t; {} in", b as i32 - 1),
        OP_RETURN => write!(out, "{a} {b} {c}{suffix}\t; {} out", Count(b)),
        OP_RETURN0 => Ok(()),
        OP_FORLOOP | OP_TFORLOOP => write!(out, "{a} {bx}\t; to {}", next - bx as isize),
        OP_FORPREP => write!(out, "{a} {bx}\t; exit to {}", next + bx as isize + 1),
        OP_TFORPREP => write!(out, "{a} {bx}\t; to {}", next + bx as isize),
        OP_TFORCALL => write!(out, "{a} {c}"),
        OP_CLOSURE => write!(
            out,
            "{a} {bx}\t; {:p}",
            p.children.get(bx).ok_or_else(invalid_operand)?
        ),
        OP_VARARG => write!(out, "{a} {b} {c}{suffix}\t; {} out", Count(c)),
        OP_ERRNNIL if bx == 0 => write!(out, "{a} 0\t; ?"),
        OP_ERRNNIL => write!(out, "{a} {bx}\t; {}", constant(bx - 1)?),
        OP_EXTRAARG => write!(out, "{}", i.0 >> 7),
        _ => Err(invalid_operand()),
    }
}

fn debug_tables(out: &mut impl Write, p: &Proto) -> io::Result<()> {
    writeln!(out, "constants ({}) for {p:p}:", p.constants.len())?;
    for (index, k) in p.constants.iter().enumerate() {
        let tag = match k {
            Constant::Nil => 'N',
            Constant::Boolean(_) => 'B',
            Constant::Float(_) => 'F',
            Constant::Integer(_) => 'I',
            Constant::String(..) => 'S',
        };
        writeln!(out, "\t{index}\t{tag}\t{}", Literal(k))?;
    }
    writeln!(out, "locals ({}) for {p:p}:", p.debug.locals.len())?;
    for (index, (local, first, last)) in p.debug.locals.iter().enumerate() {
        write!(out, "\t{index}\t")?;
        out.write_all(name(local.as_deref().unwrap_or(b"-")))?;
        writeln!(out, "\t{}\t{}", first + 1, last + 1)?;
    }
    writeln!(out, "upvalues ({}) for {p:p}:", p.up.len())?;
    for (index, [stack, slot, _]) in p.up.iter().enumerate() {
        write!(out, "\t{index}\t")?;
        out.write_all(upname(p, index)?)?;
        writeln!(out, "\t{stack}\t{slot}")?;
    }
    Ok(())
}

fn list_function(out: &mut impl Write, p: &Proto, full: bool) -> io::Result<()> {
    let kind = if p.first == 0 { "main" } else { "function" };
    let source = match p.debug.source.as_deref().unwrap_or(b"=?") {
        [b'@' | b'=', rest @ ..] => name(rest),
        [0x1b, ..] => b"(bstring)",
        _ => b"(string)",
    };
    let plural = |n: usize| if n == 1 { "" } else { "s" };
    let vararg = if p.flags & 3 != 0 { "+" } else { "" };
    write!(out, "\n{kind} <")?;
    out.write_all(source)?;
    writeln!(
        out,
        ":{},{}> ({} instruction{} at {p:p})",
        p.first,
        p.last,
        p.code.len(),
        plural(p.code.len())
    )?;
    write!(
        out,
        "{}{vararg} param{}",
        p.params,
        plural(usize::from(p.params))
    )?;
    for (n, what) in [
        (usize::from(p.slots), "slot"),
        (p.up.len(), "upvalue"),
        (p.debug.locals.len(), "local"),
        (p.constants.len(), "constant"),
        (p.children.len(), "function"),
    ] {
        write!(out, ", {n} {what}{}", plural(n))?;
    }
    writeln!(out)?;
    for (pc, &i) in p.code.iter().enumerate() {
        let line = luaG_getfuncline(p.first, &p.debug.lines, &p.debug.abs, pc);
        let op = opcode_name(i.op()).ok_or_else(invalid_operand)?;
        write!(out, "\t{}\t", pc + 1)?;
        match line {
            Some(n) if n > 0 => write!(out, "[{n}]\t")?,
            _ => out.write_all(b"[-]\t")?,
        }
        write!(out, "{op:<9}\t")?;
        operands(out, p, pc, i)?;
        writeln!(out)?;
    }
    if full {
        debug_tables(out, p)?;
    }
    for child in &p.children {
        list_function(out, child, full)?;
    }
    Ok(())
}
