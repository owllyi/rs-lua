use super::lfunc::Constant;
use super::lobject::luaO_str2num;
use std::{borrow::Cow, sync::Arc};

#[derive(Debug, PartialEq, Eq)]
pub struct SyntaxError {
    /// One-based source line, or zero for a runtime limit during parsing.
    pub line: usize,
    pub message: Cow<'static, str>,
    /// Semantic errors omit the token. An empty token denotes end of input.
    pub near: Option<Vec<u8>>,
}
impl SyntaxError {
    pub(crate) fn runtime(message: &'static str) -> Box<Self> {
        Box::new(Self {
            line: 0,
            message: Cow::Borrowed(message),
            near: None,
        })
    }
    pub(crate) fn is_runtime(&self) -> bool {
        self.line == 0
    }
}
impl std::fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.is_runtime() {
            return f.write_str(&self.message);
        }
        write!(f, "{}: {}", self.line, self.message)?;
        match self.near.as_deref() {
            None => Ok(()),
            Some([]) => write!(f, " near <eof>"),
            Some(token) => write!(f, " near '{}'", String::from_utf8_lossy(token)),
        }
    }
}
impl std::error::Error for SyntaxError {}

// The lexer and parser pass results on every token. Only allocate a complete
// diagnostic on failure and unwrap it at the public boundary.
pub(crate) type Parse<T> = Result<T, Box<SyntaxError>>;

// Symbols have a fixed vocabulary. Keep their classification on the
// token so parsing never has to compare their input bytes again.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(crate) enum Symbol {
    And,
    Break,
    Do,
    Else,
    ElseIf,
    End,
    False,
    For,
    Function,
    Global,
    Goto,
    If,
    In,
    Local,
    Nil,
    Not,
    Or,
    Repeat,
    Return,
    Then,
    True,
    Until,
    While,
    Plus,
    Minus,
    Star,
    Slash,
    FloorDiv,
    Percent,
    Caret,
    Hash,
    Amp,
    Pipe,
    Tilde,
    Shl,
    Shr,
    Concat,
    Dot,
    Dots,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Assign,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Semicolon,
    Colon,
    Label,
    Comma,
    Unknown,
}
#[derive(Debug)]
pub(crate) enum Token<'a> {
    End,
    Name(&'a [u8]),
    Symbol(Symbol),
    Literal(Constant),
}

#[derive(Clone)]
pub(crate) struct LexState<'a> {
    src: &'a [u8],
    pos: usize,
    start: usize,
    pub line: usize,
}
impl<'a> LexState<'a> {
    pub fn new(src: &'a [u8]) -> Self {
        Self {
            src,
            pos: 0,
            start: 0,
            line: 1,
        }
    }
    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }
    fn take(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        Some(b)
    }
    fn skip(&mut self, b: u8) -> bool {
        if self.peek() == Some(b) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn newline(&mut self, b: u8) {
        if b == b'\n' {
            self.skip(b'\r');
        } else {
            self.skip(b'\n');
        }
        self.line += 1;
    }
    #[cold]
    fn error(&self, message: impl Into<Cow<'static, str>>, mut near: Vec<u8>) -> Box<SyntaxError> {
        // Lua token zero suppresses "near". String tokens are rendered
        // with %s, so embedded zeros end the quoted text.
        let near = if near == [0] {
            None
        } else {
            if let Some(end) = near.iter().position(|&c| c == 0) {
                near.truncate(end);
            }
            Some(near)
        };
        Box::new(SyntaxError {
            line: self.line,
            message: message.into(),
            near,
        })
    }
    #[cold]
    pub fn syntax_error(
        &self,
        token: &Token<'_>,
        message: impl Into<Cow<'static, str>>,
    ) -> Box<SyntaxError> {
        let raw = &self.src[self.start..self.pos];
        // The lexer buffer contains a string's original delimiters
        // around its decoded bytes (including normalized line breaks).
        let near = if let Token::Literal(Constant::String(_, value)) = token {
            let width = if raw[0] == b'[' {
                2 + raw[1..].iter().take_while(|&&c| c == b'=').count()
            } else {
                1
            };
            [&raw[..width], value.as_ref(), &raw[raw.len() - width..]].concat()
        } else {
            raw.to_vec()
        };
        self.error(message, near)
    }
    #[cold]
    fn string_error(&self, message: &'static str, decoded: &[u8], from: usize) -> Box<SyntaxError> {
        // Keep the failing escape verbatim after all successful escapes.
        let near = [
            &self.src[self.start..self.start + 1],
            decoded,
            &self.src[from..self.pos],
        ]
        .concat();
        self.error(message, near)
    }
    fn level(&self, del: u8) -> Option<usize> {
        if self.peek() != Some(del) {
            return None;
        }
        let mut i = self.pos + 1;
        while self.src.get(i) == Some(&b'=') {
            i += 1
        }
        (self.src.get(i) == Some(&del)).then_some(i - self.pos + 1)
    }
    fn long(&mut self, width: usize, comment: bool) -> Parse<Vec<u8>> {
        let line = self.line;
        self.pos += width;
        if let Some(b @ (b'\n' | b'\r')) = self.peek() {
            self.pos += 1;
            self.newline(b)
        }
        let mut out = vec![];
        while let Some(c) = self.peek() {
            if c == b']' && self.level(c) == Some(width) {
                self.pos += width;
                return Ok(out);
            }
            self.pos += 1;
            let b = if matches!(c, b'\n' | b'\r') {
                self.newline(c);
                b'\n'
            } else {
                c
            };
            if !comment {
                out.push(b)
            }
        }
        let what = if comment { "comment" } else { "string" };
        Err(self.error(
            format!("unfinished long {what} (starting at line {line})"),
            vec![],
        ))
    }
    fn whitespace(&mut self) {
        while let Some(b @ (b' ' | 9..=13)) = self.peek() {
            self.pos += 1;
            if matches!(b, b'\n' | b'\r') {
                self.newline(b)
            }
        }
    }
    fn trivia(&mut self) -> Parse<()> {
        loop {
            self.whitespace();
            if !self.src[self.pos..].starts_with(b"--") {
                return Ok(());
            }
            self.pos += 2;
            if let Some(width) = self.level(b'[') {
                self.long(width, true)?;
            } else {
                while self.peek().is_some_and(|b| !matches!(b, b'\r' | b'\n')) {
                    self.pos += 1
                }
            }
        }
    }
    fn numeral(&mut self) -> Parse<Constant> {
        // Decimal integers with at most 18 digits always fit in i64.
        // A dot or a letter can extend this token, even into an error.
        let mut end = self.pos;
        let mut n = 0i64;
        while let Some(&c @ b'0'..=b'9') = self.src.get(end) {
            if end - self.pos == 18 {
                break;
            }
            n = n * 10 + i64::from(c - b'0');
            end += 1;
        }
        if end != self.pos
            && !self
                .src
                .get(end)
                .is_some_and(|&c| c == b'.' || alpha(c) || c.is_ascii_digit())
        {
            self.pos = end;
            return Ok(Constant::Integer(n));
        }
        self.skip(b'.');
        let first = self.take();
        let expo = if first == Some(b'0') && (self.skip(b'x') || self.skip(b'X')) {
            b'p'
        } else {
            b'e'
        };
        while let Some(c) = self.peek() {
            if c.to_ascii_lowercase() == expo {
                self.pos += 1;
                if !self.skip(b'+') {
                    self.skip(b'-');
                }
            } else if c.is_ascii_hexdigit() || c == b'.' {
                self.pos += 1
            } else {
                break;
            }
        }
        if self.peek().is_some_and(alpha) {
            self.pos += 1
        }
        let v = luaO_str2num(&self.src[self.start..self.pos]).ok_or_else(|| {
            self.error("malformed number", self.src[self.start..self.pos].to_vec())
        })?;
        Ok(v.constant())
    }
    fn hex(&mut self) -> Result<u32, &'static str> {
        self.take()
            .and_then(|b| char::from(b).to_digit(16))
            .ok_or("hexadecimal digit expected")
    }
    fn unicode(&mut self, out: &mut Vec<u8>) -> Result<(), &'static str> {
        if !self.skip(b'{') {
            self.take();
            return Err("missing '{'");
        }
        let mut v = self.hex()?;
        while self.peek().is_some_and(|b| b.is_ascii_hexdigit()) {
            if v > 0x07ff_ffff {
                self.take();
                return Err("UTF-8 value too large");
            }
            v = (v << 4) | self.hex()?;
        }
        if !self.skip(b'}') {
            self.take();
            return Err("missing '}'");
        }
        // Lua accepts extended UTF-8 through 31 bits, including values
        // outside the Unicode scalar range accepted by Rust char.
        if v < 128 {
            out.push(v as u8);
            return Ok(());
        }
        let mut tail = [0u8; 5];
        let mut used = 0;
        let mut mask = 0x3f;
        loop {
            tail[used] = (v as u8 & 63) | 128;
            v >>= 6;
            used += 1;
            mask >>= 1;
            if v <= mask {
                break;
            }
        }
        out.push((!(mask as u8 * 2 + 1)) | v as u8);
        out.extend(tail[..used].iter().rev());
        Ok(())
    }
    fn quoted(&mut self, del: u8) -> Parse<Arc<[u8]>> {
        self.pos += 1;
        // Ordinary quoted strings can go straight from source to Arc.
        let start = self.pos;
        let stop = if del == b'\'' {
            SINGLE_QUOTE
        } else {
            DOUBLE_QUOTE
        };
        while self
            .peek()
            .is_some_and(|c| CHAR_CLASS[usize::from(c)] & stop == 0)
        {
            self.pos += 1;
        }
        if self.skip(del) {
            return Ok(Arc::from(&self.src[start..self.pos - 1]));
        }
        let mut out = self.src[start..self.pos].to_vec();
        while let Some(b) = self.take() {
            if b == del {
                return Ok(Arc::from(out));
            }
            if b == b'\n' || b == b'\r' {
                self.pos -= 1;
                return Err(self.string_error("unfinished string", &out, self.pos));
            }
            if b != b'\\' {
                out.push(b);
                continue;
            }
            let escape = self.pos - 1;
            let Some(esc) = self.take() else { break };
            let c = match esc {
                b'a' => 7,
                b'b' => 8,
                b'f' => 12,
                b'n' => 10,
                b'r' => 13,
                b't' => 9,
                b'v' => 11,
                b'\\' | b'\'' | b'"' => esc,
                b'x' => {
                    let hi = self
                        .hex()
                        .map_err(|msg| self.string_error(msg, &out, escape))?;
                    let lo = self
                        .hex()
                        .map_err(|msg| self.string_error(msg, &out, escape))?;
                    ((hi << 4) | lo) as u8
                }
                b'u' => {
                    self.unicode(&mut out)
                        .map_err(|msg| self.string_error(msg, &out, escape))?;
                    continue;
                }
                b'z' => {
                    self.whitespace();
                    continue;
                }
                b'\r' | b'\n' => {
                    self.newline(esc);
                    b'\n'
                }
                b'0'..=b'9' => {
                    let mut n = u16::from(esc - b'0');
                    for _ in 0..2 {
                        if let Some(d @ b'0'..=b'9') = self.peek() {
                            self.pos += 1;
                            n = n * 10 + u16::from(d - b'0')
                        } else {
                            break;
                        }
                    }
                    if n > 255 {
                        self.take(); // Lua includes the character after the decimal escape.
                        return Err(self.string_error("decimal escape too large", &out, escape));
                    }
                    n as u8
                }
                _ => return Err(self.string_error("invalid escape sequence", &out, escape)),
            };
            out.push(c)
        }
        Err(self.error("unfinished string", vec![]))
    }
    pub fn luaX_next(&mut self) -> Parse<Token<'a>> {
        self.trivia()?;
        self.start = self.pos;
        let Some(b) = self.peek() else {
            return Ok(Token::End);
        };
        if alpha(b) {
            self.pos += 1;
            while self
                .peek()
                .is_some_and(|c| CHAR_CLASS[usize::from(c)] & NAME_CONTINUE != 0)
            {
                self.pos += 1
            }
            let name = &self.src[self.start..self.pos];
            return Ok(if let Some(keyword) = reserved(name) {
                Token::Symbol(keyword)
            } else {
                Token::Name(name)
            });
        }
        if b.is_ascii_digit()
            || (b == b'.' && self.src.get(self.pos + 1).is_some_and(u8::is_ascii_digit))
        {
            return Ok(Token::Literal(self.numeral()?));
        }
        let bytes = if matches!(b, b'"' | b'\'') {
            Some(self.quoted(b)?)
        } else if b == b'[' {
            if let Some(n) = self.level(b'[') {
                Some(Arc::from(self.long(n, false)?))
            } else if self.src.get(self.pos + 1) == Some(&b'=') {
                self.pos += 1;
                while self.skip(b'=') {}
                return Err(self.error(
                    "invalid long string delimiter",
                    self.src[self.start..self.pos].to_vec(),
                ));
            } else {
                None
            }
        } else {
            None
        };
        if let Some(bytes) = bytes {
            return Ok(Token::Literal(Constant::String(
                if bytes.len() <= 40 { 4 } else { 20 },
                bytes,
            )));
        }
        self.pos += 1;
        let symbol = match b {
            b'.' if self.skip(b'.') => {
                if self.skip(b'.') {
                    Symbol::Dots
                } else {
                    Symbol::Concat
                }
            }
            b'/' if self.skip(b'/') => Symbol::FloorDiv,
            b'<' if self.skip(b'<') => Symbol::Shl,
            b'>' if self.skip(b'>') => Symbol::Shr,
            b'=' if self.skip(b'=') => Symbol::Eq,
            b'~' if self.skip(b'=') => Symbol::Ne,
            b'<' if self.skip(b'=') => Symbol::Le,
            b'>' if self.skip(b'=') => Symbol::Ge,
            b':' if self.skip(b':') => Symbol::Label,
            b'+' => Symbol::Plus,
            b'-' => Symbol::Minus,
            b'*' => Symbol::Star,
            b'/' => Symbol::Slash,
            b'%' => Symbol::Percent,
            b'^' => Symbol::Caret,
            b'#' => Symbol::Hash,
            b'&' => Symbol::Amp,
            b'|' => Symbol::Pipe,
            b'~' => Symbol::Tilde,
            b'.' => Symbol::Dot,
            b'<' => Symbol::Lt,
            b'>' => Symbol::Gt,
            b'=' => Symbol::Assign,
            b'(' => Symbol::LParen,
            b')' => Symbol::RParen,
            b'{' => Symbol::LBrace,
            b'}' => Symbol::RBrace,
            b'[' => Symbol::LBracket,
            b']' => Symbol::RBracket,
            b';' => Symbol::Semicolon,
            b':' => Symbol::Colon,
            b',' => Symbol::Comma,
            _ => Symbol::Unknown,
        };
        Ok(Token::Symbol(symbol))
    }
}
const NAME_CONTINUE: u8 = 1;
const SINGLE_QUOTE: u8 = 2;
const DOUBLE_QUOTE: u8 = 4;

// One lookup per byte for identifier tails and plain quoted text.
// Each quote stops only its own string. Escapes and line breaks stop both.
const CHAR_CLASS: [u8; 256] = {
    let mut map = [0; 256];
    let mut i = 0;
    while i < map.len() {
        map[i] = match i as u8 {
            b'\'' => SINGLE_QUOTE,
            b'"' => DOUBLE_QUOTE,
            b'\\' | b'\r' | b'\n' => SINGLE_QUOTE | DOUBLE_QUOTE,
            c if alpha(c) || c.is_ascii_digit() => NAME_CONTINUE,
            _ => 0,
        };
        i += 1;
    }
    map
};

const fn alpha(c: u8) -> bool {
    c == b'_' || c.is_ascii_alphabetic()
}
// One inventory for lexer recognition and the state's permanent short
// strings. Lua also interns "global" when the parser treats it as a name.
macro_rules! reserved_words {
    ($($word:literal => $token:ident),+ $(,)?) => {
        #[cfg(any(feature = "c-api", feature = "rust-api"))]
        pub(super) const RESERVED_WORDS: &[&[u8]] = &[$($word),+];
        fn reserved(s: &[u8]) -> Option<Symbol> {
            Some(match s {
                b"global" if !cfg!(feature = "reserved-global") => return None,
                $($word => Symbol::$token,)+
                _ => return None,
            })
        }
    };
}
reserved_words! {
    b"and" => And,
    b"break" => Break,
    b"do" => Do,
    b"else" => Else,
    b"elseif" => ElseIf,
    b"end" => End,
    b"false" => False,
    b"for" => For,
    b"function" => Function,
    b"global" => Global,
    b"goto" => Goto,
    b"if" => If,
    b"in" => In,
    b"local" => Local,
    b"nil" => Nil,
    b"not" => Not,
    b"or" => Or,
    b"repeat" => Repeat,
    b"return" => Return,
    b"then" => Then,
    b"true" => True,
    b"until" => Until,
    b"while" => While,
}

/// Offline lexical inventory. This never produces or executes a prototype.
#[derive(Debug, Default)]
pub struct LexStats {
    pub names: usize,
    pub symbols: usize,
    pub numbers: usize,
    pub strings: usize,
    pub literal_bytes: usize,
}
pub fn lex_stats(bytes: &[u8]) -> Result<LexStats, SyntaxError> {
    let mut ls = LexState::new(bytes);
    let mut counts = LexStats::default();
    loop {
        match ls.luaX_next().map_err(|e| *e)? {
            Token::End => return Ok(counts),
            Token::Name(name) => {
                debug_assert!(!name.is_empty());
                counts.names += 1
            }
            Token::Symbol(_) => counts.symbols += 1,
            Token::Literal(Constant::String(_, s)) => {
                counts.strings += 1;
                counts.literal_bytes += s.len()
            }
            Token::Literal(_) => counts.numbers += 1,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn name_continuations_cover_the_ascii_identifier_set() {
        for byte in 0..=u8::MAX {
            let source = [b'x', byte, b'_'];
            let mut ls = LexState::new(&source);
            let Token::Name(name) = ls.luaX_next().unwrap() else {
                panic!()
            };
            let count = if byte.is_ascii_alphanumeric() || byte == b'_' {
                3
            } else {
                1
            };
            assert_eq!(name, &source[..count]);
        }
    }

    #[test]
    fn plain_quoted_bytes_stop_only_at_the_active_delimiter() {
        for &delimiter in b"'\"" {
            for byte in 0..=u8::MAX {
                let source = [delimiter, b'x', byte, b'y', delimiter];
                let mut ls = LexState::new(&source);
                let token = ls.luaX_next();
                if matches!(byte, b'\\' | b'\n' | b'\r') {
                    assert!(token.is_err());
                } else {
                    let Token::Literal(Constant::String(_, bytes)) = token.unwrap() else {
                        panic!()
                    };
                    let end = if byte == delimiter { 2 } else { 4 };
                    assert_eq!(&*bytes, &source[1..end]);
                }
            }
        }
    }

    #[test]
    fn escape_forms() {
        let mut ls = LexState::new(
            br#""a\0b\x63\u{1F680}\z
          d" [=[
a
b]=]"#,
        );
        let Token::Literal(Constant::String(_, s)) = ls.luaX_next().unwrap() else {
            panic!()
        };
        assert_eq!(&*s, "a\0bc🚀d".as_bytes());
        let Token::Literal(Constant::String(_, s)) = ls.luaX_next().unwrap() else {
            panic!()
        };
        assert_eq!(&*s, b"a\nb");
    }
}
