//! Source names, file preambles and diagnostics shared by the host and luac.
use super::{
    lfunc::{BinaryChunk, ChunkError},
    llex::SyntaxError,
};

impl BinaryChunk {
    /// A file (including stdin) may have both a BOM and a Unix interpreter line.
    /// Preserve the newline for text line numbers, never for a binary signature.
    pub fn file_payload(bytes: &[u8]) -> &[u8] {
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        if !bytes.starts_with(b"#") {
            return bytes;
        }
        match bytes.iter().position(|&b| b == b'\n') {
            None => b"\n",
            Some(i) if bytes.get(i + 1) == Some(&0x1b) => &bytes[i + 1..],
            Some(i) => &bytes[i..],
        }
    }
}

impl ChunkError {
    pub fn binary_reason(self, size: usize) -> &'static str {
        use ChunkError::*;
        match self {
            Truncated(_) => "truncated chunk",
            Invalid(pos, "header") => {
                // luac reads the signature, data and numeric sentinels in blocks.
                let (end, reason) = match pos {
                    0..=3 => (4, "not a binary chunk"),
                    4 => (5, "version mismatch"),
                    5 => (6, "format mismatch"),
                    6..=11 => (12, "corrupted chunk"),
                    12 => (13, "int size mismatch"),
                    13..=16 => (17, "int format mismatch"),
                    17 => (18, "instruction size mismatch"),
                    18..=21 => (22, "instruction format mismatch"),
                    22 => (23, "Lua integer size mismatch"),
                    23..=30 => (31, "Lua integer format mismatch"),
                    31 => (32, "Lua number size mismatch"),
                    _ => (40, "Lua number format mismatch"),
                };
                if size < end {
                    "truncated chunk"
                } else {
                    reason
                }
            }
            Invalid(_, "varint overflow" | "count overflow") => "integer overflow",
            Invalid(_, "main upvalue count") => "corrupted chunk",
            Invalid(_, reason) | Unsupported(reason) => reason,
            Opcode { .. } | InvalidOperand(_) | MissingReturn => "invalid instruction",
            OutOfMemory => "not enough memory",
        }
    }
}

impl SyntaxError {
    /// Format a Lua source identifier in the 59 usable bytes of LUA_IDSIZE.
    pub fn source_message(&self, name: &[u8]) -> Vec<u8> {
        let mut message = self.source_location(name);
        self.append_near(&mut message);
        message
    }
    pub(super) fn source_location(&self, name: &[u8]) -> Vec<u8> {
        if self.is_runtime() {
            return self.message.as_bytes().to_vec();
        }
        let mut message = match name {
            [b'=', text @ ..] => text[..text.len().min(59)].to_vec(),
            [b'@', file @ ..] if file.len() > 59 => [b"...", &file[file.len() - 56..]].concat(),
            [b'@', file @ ..] => file.to_vec(),
            text => {
                let line = text.split(|&b| b == b'\n').next().unwrap();
                let suffix = if line.len() >= 45 || line.len() != text.len() {
                    &b"...\"]"[..]
                } else {
                    &b"\"]"[..]
                };
                [b"[string \"", &line[..line.len().min(45)], suffix].concat()
            }
        };
        message.extend_from_slice(format!(":{}: {}", self.line, self.message).as_bytes());
        message
    }
    pub(super) fn append_near(&self, message: &mut Vec<u8>) {
        let Some(near) = &self.near else { return };
        message.extend_from_slice(b" near ");
        match near.as_slice() {
            [] => message.extend_from_slice(b"<eof>"),
            [c] if !(b' '..=b'~').contains(c) => {
                message.extend_from_slice(format!("'<\\{c}>'").as_bytes());
            }
            token => {
                message.push(b'\'');
                message.extend_from_slice(token);
                message.push(b'\'');
            }
        }
    }
}
