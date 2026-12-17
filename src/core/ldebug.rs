use super::lfunc::{BinaryChunk, Proto};
use crate::defs::lopcodes::{Instruction, opcode_name};

/// Recover the line from the nearest preceding absolute line record.
/// A stripped prototype intentionally has no line information.
pub(crate) fn luaG_getfuncline(
    first: usize,
    lines: &[u8],
    abs: &[[u8; 8]],
    pc: usize,
) -> Option<usize> {
    if pc >= lines.len() {
        return None;
    }
    let position = |a: &[u8; 8]| u32::from_le_bytes(a[..4].try_into().unwrap()) as usize;
    let i = abs.partition_point(|a| position(a) <= pc);
    let (start, mut line) = if i == 0 {
        (0, first)
    } else {
        let a = &abs[i - 1];
        (
            position(a) + 1,
            u32::from_le_bytes(a[4..].try_into().unwrap()) as usize,
        )
    };
    for delta in lines.get(start..pc + 1)? {
        if *delta == 128 {
            return None;
        }
        line = line.checked_add_signed(*delta as i8 as isize)?;
    }
    Some(line)
}

fn word(i: Option<&Instruction>) -> String {
    if let Some(i) = i {
        format!(
            "{} {} {} {} {} {:08x}",
            opcode_name(i.op()).unwrap_or("?"),
            i.a(),
            i.b(),
            i.c(),
            (i.0 >> 15) & 1,
            i.0
        )
    } else {
        "end".to_string()
    }
}

/// One row per prototype. Compare each field directly, including instruction
/// bits not printed by luac -l. Do not include strings from the compiled code.
fn compare(path: &str, x: &Proto, y: &Proto, rows: &mut Vec<String>) {
    let mut fields = vec![];
    if (x.first, x.last, x.params, x.flags) != (y.first, y.last, y.params, y.flags) {
        fields.push("header")
    }
    if x.slots != y.slots {
        fields.push("slots")
    }
    if x.up != y.up {
        fields.push("up")
    }
    if x.constants != y.constants {
        fields.push("constants")
    }
    if x.children.len() != y.children.len() {
        fields.push("children")
    }
    if x.debug.source != y.debug.source {
        fields.push("source")
    }
    if x.debug.names != y.debug.names {
        fields.push("upnames")
    }
    if x.debug.locals != y.debug.locals {
        fields.push("locals")
    }
    let line_mismatch = x.debug.lines != y.debug.lines || x.debug.abs != y.debug.abs;
    if line_mismatch {
        fields.push("lines")
    }
    let mut pc = x.code.iter().zip(&y.code).position(|(a, b)| a.0 != b.0);
    if pc.is_none() && x.code.len() != y.code.len() {
        pc = Some(x.code.len().min(y.code.len()))
    }
    if pc.is_some() {
        fields.push("code")
    } else if line_mismatch {
        pc = x
            .debug
            .lines
            .iter()
            .zip(&y.debug.lines)
            .position(|(a, b)| a != b)
    }
    let mut row = format!(
        "{path}\t{}\t{}\t{}\t{}",
        x.first,
        x.code.len(),
        y.code.len(),
        fields.join("+")
    );
    if let Some(at) = pc {
        let line =
            |p: &Proto| luaG_getfuncline(p.first, &p.debug.lines, &p.debug.abs, at).unwrap_or(0);
        row.push_str(&format!(
            "\t{}\t{}\t{}\t{}\t{}",
            at + 1,
            line(x),
            line(y),
            word(x.code.get(at)),
            word(y.code.get(at))
        ))
    } else {
        row.push_str("\t\t\t\t\t")
    }
    rows.push(row);
    for (i, (a, b)) in x.children.iter().zip(&y.children).enumerate() {
        compare(&format!("{path}.{i}"), a, b, rows)
    }
}
impl BinaryChunk {
    pub fn compare_prototypes(&self, other: &Self) -> Vec<String> {
        let mut rows = vec![];
        compare("0", &self.0, &other.0, &mut rows);
        rows
    }
}
