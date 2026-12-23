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

use super::{lfunc::LClosure, lstate::lua_State, lvm::runtime::numeric::ForError};
use crate::{defs::lobject::TValue, ffi::lua::*};

// lobject.c luaO_chunkid. Preserve byte strings; C consumers stop at NUL.
pub(super) fn chunk_id(source: &[u8]) -> [u8; 60] {
    let mut out = [0; 60];
    match source.first() {
        Some(b'=') | Some(b'@') if source.len() <= 60 => {
            out[..source.len() - 1].copy_from_slice(&source[1..])
        }
        Some(b'=') => out[..59].copy_from_slice(&source[1..60]),
        Some(b'@') => {
            out[..3].copy_from_slice(b"...");
            out[3..59].copy_from_slice(&source[source.len() - 56..]);
        }
        _ => {
            let prefix = b"[string \"";
            let room = 59 - prefix.len() - 5;
            let line = source.split(|&v| v == b'\n').next().unwrap_or_default();
            let n = line.len().min(room);
            out[..prefix.len()].copy_from_slice(prefix);
            let mut end = prefix.len() + n;
            out[prefix.len()..end].copy_from_slice(&line[..n]);
            if source.len() >= room || source.len() != line.len() {
                out[end..end + 3].copy_from_slice(b"...");
                end += 3;
            }
            out[end..end + 2].copy_from_slice(b"\"]");
        }
    }
    out
}

unsafe fn report(l: *mut lua_State, parts: &[&[u8]]) -> i32 {
    unsafe {
        let ci = (*l).ci;
        let mut text = Vec::new();
        let Some(capacity) = parts
            .iter()
            .try_fold(80usize, |n, p| n.checked_add(p.len()))
        else {
            return LUA_ERRMEM;
        };
        if text.try_reserve_exact(capacity).is_err() {
            return LUA_ERRMEM;
        }
        if (*ci).is_lua() {
            let Some(cl) = (*(*ci).func.ptr).get().lua_closure() else {
                return LUA_ERRRUN;
            };
            let p = (*cl).prototype;
            if let Some(src) = (*p).source.value().string_view() {
                let id = chunk_id(src.as_bytes());
                text.extend_from_slice(id.split(|&c| c == 0).next().unwrap_or_default());
                let pc = (*ci).state.lua.savedpc.address();
                let i =
                    pc.addr().saturating_sub((*p).code.as_ptr().addr()) / size_of::<Instruction>();
                let line = super::lhooks::line_at(p, i.saturating_sub(1));
                use std::io::Write;
                let _ = write!(text, ":{line}: ");
            } else {
                text.extend_from_slice(b"?:?: ")
            }
        }
        for part in parts {
            text.extend_from_slice(part)
        }
        // luaG_runerror checks GC before allocating the Lua message. Copy
        // borrowed names first since a finalizer can change their owners.
        lua_State::check_gc(l);
        let Some(v) = (*l).api_string(&text) else {
            return LUA_ERRMEM;
        };
        (*l).push(v);
        LUA_ERRRUN
    }
}

pub(super) unsafe fn run_error(l: *mut lua_State, msg: &[u8]) -> i32 {
    unsafe { report(l, &[msg]) }
}
// luaT_objtypename. The caller keeps the operand rooted through report.
unsafe fn typename(l: &lua_State, v: TValue) -> &[u8] {
    unsafe {
        if (v.table().is_some() || v.userdata().is_some())
            && let Some(mt) = l.metatable(v).table()
            && let Some(key) = l.existing_short_key(b"__name")
            && let Some(name) = (*mt).luaH_getshort(key).string_view()
        {
            return name
                .as_bytes()
                .split(|&b| b == 0)
                .next()
                .unwrap_or_default();
        }
    }
    super::lapi::type_name((v.tt & 15).into()).to_bytes()
}
pub(super) unsafe fn integer_error(l: *mut lua_State, v: TValue) -> i32 {
    unsafe {
        if let Some((kind, name)) = (*l).operand_name(b"integer conversion", v) {
            report(
                l,
                &[
                    b"number (",
                    kind.to_bytes(),
                    b" '",
                    name.to_bytes(),
                    b"') has no integer representation",
                ],
            )
        } else {
            run_error(l, b"number has no integer representation")
        }
    }
}
pub(super) unsafe fn type_error(l: *mut lua_State, v: TValue, op: &[u8]) -> i32 {
    unsafe {
        let ty = typename(&*l, v);
        if let Some((kind, name)) = (*l).operand_name(op, v) {
            report(
                l,
                &[
                    b"attempt to ",
                    op,
                    b" a ",
                    ty,
                    b" value (",
                    kind.to_bytes(),
                    b" '",
                    name.to_bytes(),
                    b"')",
                ],
            )
        } else {
            report(l, &[b"attempt to ", op, b" a ", ty, b" value"])
        }
    }
}
pub(super) unsafe fn call_error(l: *mut lua_State, v: TValue) -> i32 {
    unsafe { type_error(l, v, b"call") }
}
pub(super) unsafe fn order_error(l: *mut lua_State, x: TValue, y: TValue) -> i32 {
    unsafe {
        let (a, b) = (typename(&*l, x), typename(&*l, y));
        if a == b {
            report(l, &[b"attempt to compare two ", a, b" values"])
        } else {
            report(l, &[b"attempt to compare ", a, b" with ", b])
        }
    }
}
pub(super) unsafe fn for_error(l: *mut lua_State, reason: ForError) -> i32 {
    unsafe {
        match reason {
            ForError::ZeroStep => run_error(l, b"'for' step is zero"),
            ForError::Conversion(kind, v) => report(
                l,
                &[
                    b"bad 'for' ",
                    kind.as_bytes(),
                    b" (number expected, got ",
                    typename(&*l, v),
                    b")",
                ],
            ),
            ForError::InvalidControl => run_error(l, b"invalid 'for' control"),
        }
    }
}
pub(super) unsafe fn global_error(l: *mut lua_State, cl: *mut LClosure, k: usize) -> i32 {
    unsafe {
        let p = (*cl).prototype;
        let name = k
            .checked_sub(1)
            .and_then(|i| (&(*p).constants).get(i))
            .and_then(|v| v.string_view());
        report(
            l,
            &[
                b"global '",
                name.map_or(&b"?"[..], |s| s.as_bytes()),
                b"' already defined",
            ],
        )
    }
}

pub(super) unsafe fn close_error(l: *mut lua_State, index: usize) -> i32 {
    unsafe {
        let name = (*l).close_name(index);
        report(
            l,
            &[
                b"variable '",
                name.to_bytes(),
                b"' got a non-closable value",
            ],
        )
    }
}
