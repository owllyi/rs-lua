use super::{
    lcode::{DeclKind, Declaration, FuncState, Label, Scope},
    lfunc::{BinaryChunk, Constant, Proto},
    llex::{LexState, Parse, Symbol as S, SyntaxError, Token},
    lobject::luaO_rawarith,
};
use crate::defs::{lobject::TValue, lopcodes::*};
use std::{borrow::Cow, sync::Arc};

const MAXVARS: usize = 200;
#[cfg(any(feature = "c-api", feature = "rust-api"))]
use super::ldo::MAX_C_CALLS;
#[cfg(not(any(feature = "c-api", feature = "rust-api")))]
const MAX_C_CALLS: u16 = 200;

// Only short-circuit expressions need patch lists. A single allocation
// keeps other expressions as small as their largest ordinary operand.
struct Flow {
    yes: Vec<usize>,
    no: Vec<usize>,
    last: Exp,
}

/// Expressions remain constants or register references until an operand is
/// needed. No AST or second walk is needed to emit a main function.
enum Exp {
    // A declared global is always an index into its environment.
    // Carry the same operands without boxing the expression.
    ReadOnly(u8, usize, usize),
    K(Constant),
    // VCONST is still a variable until discharged. In particular a bare
    // named constant on the RHS of SETTABLE cannot use its K operand.
    NamedK(Constant),
    // Only a direct reference to a named vararg parameter uses GETVARG.
    // A value such as (args) is an ordinary register even at the same slot.
    Vararg(usize),
    Reg(usize),
    Up(usize),
    Index(u8, usize, usize),
    Reloc(usize),
    Cond(usize),
    Not { src: usize, line: usize },
    Flow(Box<Flow>),
    Open { at: usize, r: usize },
}
impl Exp {
    fn discharge_const(self) -> Self {
        match self {
            Self::NamedK(k) => Self::K(k),
            other => other,
        }
    }
    fn number(&self) -> Option<TValue> {
        match self {
            Self::K(Constant::Integer(x)) => Some(TValue::integer(*x)),
            Self::K(Constant::Float(bits)) => Some(TValue::float(f64::from_bits(*bits))),
            _ => None,
        }
    }
}
enum Found {
    Literal(Constant),
    Reg(usize),
    Up(usize),
    Global(bool),
}
struct Local<'a> {
    name: &'a [u8],
    first: u8,
    debug: usize,
    kind: u8,
}
struct Parser<'a> {
    lex: LexState<'a>,
    token: Token<'a>,
    lookahead: Option<Token<'a>>,
    last: usize,
    nesting: usize,
    declarations: usize,
    fs: FuncState,
    locals: Vec<Local<'a>>,
    parents: Vec<(FuncState, Vec<Local<'a>>)>,
    // Sibling functions can reuse the temporary lists left by a
    // finished body. Their debug records are already owned by its Proto.
    spare_locals: Vec<Local<'a>>,
    spare_scopes: Vec<Scope>,
}
impl<'a> Parser<'a> {
    // Statements and subexpressions share the caller's native stack
    // budget. The protected parser itself only disables yielding.
    fn enter_level(&mut self) -> Parse<()> {
        if self.nesting + 1 >= usize::from(MAX_C_CALLS) {
            return Err(SyntaxError::runtime("C stack overflow"));
        }
        self.nesting += 1;
        Ok(())
    }
    fn advance(&mut self) -> Parse<()> {
        self.last = self.lex.line;
        self.token = match self.lookahead.take() {
            Some(next) => next,
            None => self.lex.luaX_next()?,
        };
        Ok(())
    }
    // Lua's lookahead advances the lexer, including its line counter.
    // Keep that token for the next advance instead of lexing it twice.
    fn lookahead(&mut self) -> Parse<&Token<'a>> {
        debug_assert!(self.lookahead.is_none());
        Ok(self.lookahead.insert(self.lex.luaX_next()?))
    }
    #[cold]
    fn syntax_error(&self, message: impl Into<Cow<'static, str>>) -> Box<SyntaxError> {
        self.lex.syntax_error(&self.token, message)
    }
    // Semantic diagnostics name the construct just consumed. The lookahead
    // may already be on another line and is not part of the message.
    #[cold]
    fn semantic_error(&self, message: impl Into<Cow<'static, str>>) -> Box<SyntaxError> {
        Box::new(SyntaxError {
            line: self.last,
            message: message.into(),
            near: None,
        })
    }
    #[cold]
    fn limit_error(&self, what: &str, limit: usize) -> Box<SyntaxError> {
        self.syntax_error(Self::limit_message(self.fs.p.first, what, limit))
    }
    #[cold]
    fn limit_message(first: usize, what: &str, limit: usize) -> String {
        let where_ = if first == 0 {
            "main function".to_owned()
        } else {
            format!("function at line {first}")
        };
        format!("too many {what} (limit is {limit}) in {where_}")
    }
    fn is(&self, s: S) -> bool {
        matches!(self.token, Token::Symbol(t) if t == s)
    }
    #[inline(always)]
    fn eat(&mut self, s: S) -> Parse<bool> {
        if self.is(s) {
            self.advance()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }
    #[inline]
    fn require(&mut self, s: S, msg: &'static str) -> Parse<()> {
        if self.eat(s)? {
            Ok(())
        } else {
            Err(self.syntax_error(msg))
        }
    }
    fn close(&mut self, opener: S, line: usize) -> Parse<()> {
        let (token, end, start) = match opener {
            S::LParen => (S::RParen, ")", "("),
            S::LBrace => (S::RBrace, "}", "{"),
            S::Function => (S::End, "end", "function"),
            S::For => (S::End, "end", "for"),
            S::If => (S::End, "end", "if"),
            S::While => (S::End, "end", "while"),
            S::Repeat => (S::Until, "until", "repeat"),
            S::Do => (S::End, "end", "do"),
            _ => unreachable!(),
        };
        if self.eat(token)? {
            return Ok(());
        }
        let msg = if line == self.lex.line {
            format!("'{end}' expected")
        } else {
            format!("'{end}' expected (to close '{start}' at line {line})")
        };
        Err(self.syntax_error(msg))
    }
    // luaK_setoneret fixes a call at its base register. A single
    // vararg result can instead be written straight to its destination.
    fn single_result(&self, e: Exp) -> Exp {
        match e {
            Exp::Open { at, .. } if self.fs.p.code[at].op() == OP_VARARG => Exp::Reloc(at),
            Exp::Open { r, .. } => Exp::Reg(r),
            other => other,
        }
    }
    // Read a variable now, leaving the result register relocatable. In
    // particular (up)[key()] reads up before evaluating the key, while
    // up[key()] can still access the upvalue after evaluating the key.
    fn discharge(&mut self, e: Exp) -> Exp {
        match e {
            Exp::Up(u) => self.fs.abc(OP_GETUPVAL, 0, u, 0, self.last),
            Exp::Index(op, table, key) | Exp::ReadOnly(op, table, key) => {
                self.fs.abc(op, 0, table, key, self.last)
            }
            other => return self.single_result(other).discharge_const(),
        }
        Exp::Reloc(self.fs.p.code.len() - 1)
    }
    fn place(&mut self, e: Exp, r: usize) -> Parse<usize> {
        if r >= 255 {
            return Err(self.limit_error("registers", 255));
        }
        match self.single_result(e) {
            Exp::Reg(src) | Exp::Vararg(src) => Ok(src),
            Exp::Open { .. } => unreachable!(),
            Exp::Flow(flow) => {
                self.flow_value(r, flow.yes, flow.no, flow.last)?;
                Ok(r)
            }
            Exp::Not { src, line } => {
                self.fs.slots(r + 1);
                self.fs.abc(OP_NOT, r, src, 0, line);
                Ok(r)
            }
            Exp::Cond(at) => {
                self.fs.slots(r + 1);
                self.fs.abc(OP_LFALSESKIP, r, 0, 0, self.last);
                self.patch(at, self.fs.p.code.len())?;
                self.fs.abc(OP_LOADTRUE, r, 0, 0, self.last);
                Ok(r)
            }
            Exp::Reloc(at) => {
                self.fs.slots(r + 1);
                let i = &mut self.fs.p.code[at];
                i.0 = (i.0 & !(255 << 7)) | ((r as u32) << 7);
                Ok(r)
            }
            Exp::Index(op, t, key) | Exp::ReadOnly(op, t, key) => {
                self.fs.slots(r + 1);
                self.fs.abc(op, r, t, key, self.last);
                Ok(r)
            }
            Exp::Up(idx) => {
                self.fs.slots(r + 1);
                self.fs.abc(OP_GETUPVAL, r, idx, 0, self.last);
                Ok(r)
            }
            Exp::K(k) | Exp::NamedK(k) => {
                self.fs.load(r, k, self.last);
                Ok(r)
            }
        }
    }
    // In expression lists, consume the comma before assigning the
    // preceding value. Lua attributes any emitted code to that line.
    fn assign(&mut self, e: Exp, r: usize) -> Parse<()> {
        let src = self.place(e, r)?;
        if src != r {
            self.fs.slots(r + 1);
            self.fs.abc(OP_MOVE, r, src, 0, self.last);
        }
        Ok(())
    }
    fn name(&mut self) -> Parse<&'a [u8]> {
        let Token::Name(name) = self.token else {
            return Err(self.syntax_error("<name> expected"));
        };
        self.advance()?;
        Ok(name)
    }
    // Dyndata.actvar is shared by nested functions. Lua reserves one
    // extra entry, including while initializers hide pending declarations.
    fn reserve_names(&mut self, count: usize) -> Parse<()> {
        if self.declarations + count >= i16::MAX as usize {
            return Err(SyntaxError::runtime(
                "too many variable declarations (limit is 32767)",
            ));
        }
        self.declarations += count;
        Ok(())
    }
    fn addlocal(&mut self, name: &'a [u8], kind: u8) -> Parse<()> {
        // registerlocalvar grows a per-prototype array limited by SHRT_MAX.
        // This is separate from the 200 simultaneously active registers.
        if self.fs.p.debug.locals.len() >= i16::MAX as usize {
            return Err(SyntaxError::runtime(
                "too many local variables (limit is 32767)",
            ));
        }
        if self.locals.len() >= MAXVARS {
            return Err(self.limit_error("local variables", MAXVARS));
        }
        if name == b"_ENV" {
            self.fs.env_up = None;
        }
        let debug = self.fs.p.debug.locals.len();
        self.fs
            .p
            .debug
            .locals
            .push((Some(Arc::from(name)), self.fs.p.code.len(), 0));
        self.fs.local_prefixes |= 1u64.rotate_left(u32::from(name[0]));
        self.locals.push(Local {
            name,
            first: name[0],
            debug,
            kind,
        });
        self.fs.slots(self.locals.len());
        Ok(())
    }
    fn lookup(
        fs: &FuncState,
        locals: &[Local<'_>],
        name: &[u8],
        wildcard: &mut Option<bool>,
        restricted: &mut bool,
    ) -> Option<Found> {
        // Most lookups fail for many locals. Keep the first byte inline so
        // these comparisons need no pointer chasing or slice comparison.
        let first = name[0];
        // Bits may collide or survive the end of a scope. Only a
        // missing bit rules out a match. Verify all possible hits.
        let reg = if fs.local_prefixes & 1u64.rotate_left(u32::from(first)) == 0 {
            None
        } else {
            locals
                .iter()
                .rposition(|v| v.first == first && v.name == name)
        };
        if fs.has_declarations {
            for decl in fs.scopes.iter().rev().flat_map(|s| s.names.iter().rev()) {
                if reg.is_some_and(|i| i >= decl.at) {
                    break;
                }
                match &decl.kind {
                    DeclKind::Literal(value) => {
                        if decl.name.as_deref() == Some(name) {
                            return Some(Found::Literal(value.clone()));
                        }
                    }
                    DeclKind::Global(ro) if decl.name.is_none() => {
                        wildcard.get_or_insert(*ro);
                    }
                    DeclKind::Global(ro) => {
                        if decl.name.as_deref() == Some(name) {
                            return Some(Found::Global(*ro));
                        }
                        *restricted = true;
                    }
                }
            }
        }
        if let Some(i) = reg {
            return Some(Found::Reg(i));
        }
        fs.p.debug
            .names
            .iter()
            .position(|v| v.as_deref() == Some(name))
            .map(Found::Up)
    }
    fn local_ref(&self, i: usize) -> Exp {
        if self.locals[i].kind == 2 {
            Exp::Vararg(i)
        } else {
            Exp::Reg(i)
        }
    }
    fn global_at(&mut self, name: &[u8], ro: bool, r: usize) -> Parse<Exp> {
        // A captured environment keeps its upvalue slot even when its
        // value changes. A new local or declaration can shadow the name.
        let env = if let Some(idx) = self.fs.env_up {
            Exp::Up(usize::from(idx))
        } else {
            match self.binding(b"_ENV")? {
                Found::Reg(i) => self.local_ref(i),
                // buildglobal materializes a constant environment before
                // interning the name, even for a literal short-string key.
                Found::Literal(k) => Exp::Reg(self.place(Exp::K(k), r)?),
                Found::Up(i) => {
                    self.fs.env_up = Some(i as u8);
                    Exp::Up(i)
                }
                Found::Global(_) => {
                    return Err(self.semantic_error(format!(
                        "_ENV is global when accessing variable '{}'",
                        String::from_utf8_lossy(name)
                    )));
                }
            }
        };
        let index = self.named_index(env, name, r)?;
        if ro {
            let Exp::Index(op, table, key) = index else {
                unreachable!("global must index _ENV")
            };
            Ok(Exp::ReadOnly(op, table, key))
        } else {
            Ok(index)
        }
    }
    fn binding(&mut self, name: &[u8]) -> Parse<Found> {
        let mut wildcard = None;
        let mut restricted = false;
        if let Some(binding) =
            Self::lookup(&self.fs, &self.locals, name, &mut wildcard, &mut restricted)
        {
            return Ok(binding);
        }
        for start in (0..self.parents.len()).rev() {
            let (owner, locals) = &mut self.parents[start];
            let (mut desc, captured_name) =
                match Self::lookup(owner, locals, name, &mut wildcard, &mut restricted) {
                    Some(Found::Global(ro)) => return Ok(Found::Global(ro)),
                    Some(Found::Literal(k)) => return Ok(Found::Literal(k)),
                    Some(Found::Reg(i)) => {
                        owner.needclose = true;
                        owner.captured.push(i);
                        if locals[i].kind == 2 {
                            owner.p.flags |= 2
                        }
                        (
                            [1, i as u8, locals[i].kind],
                            owner.p.debug.locals[locals[i].debug].0.clone(),
                        )
                    }
                    Some(Found::Up(i)) => (
                        [0, i as u8, owner.p.up[i][2]],
                        owner.p.debug.names[i].clone(),
                    ),
                    None => continue,
                };
            for (scope, _) in &mut self.parents[start + 1..] {
                if scope.p.up.len() >= 255 {
                    return Err(self.lex.syntax_error(
                        &self.token,
                        Self::limit_message(scope.p.first, "upvalues", 255),
                    ));
                }
                let idx = scope.p.up.len();
                scope.p.up.push(desc);
                scope.p.debug.names.push(captured_name.clone());
                desc = [0, idx as u8, desc[2]];
            }
            let idx = self.fs.p.up.len();
            if idx >= 255 {
                return Err(self.limit_error("upvalues", 255));
            }
            self.fs.p.up.push(desc);
            self.fs.p.debug.names.push(captured_name);
            return Ok(Found::Up(idx));
        }
        if restricted && wildcard.is_none() {
            return Err(self.semantic_error(format!(
                "variable '{}' not declared",
                String::from_utf8_lossy(name)
            )));
        }
        Ok(Found::Global(wildcard.unwrap_or(false)))
    }
    fn resolve(&mut self, name: &[u8], r: usize) -> Parse<Exp> {
        match self.binding(name)? {
            Found::Global(ro) => self.global_at(name, ro, r),
            Found::Reg(i) => Ok(self.local_ref(i)),
            Found::Up(i) => Ok(Exp::Up(i)),
            Found::Literal(k) => Ok(Exp::NamedK(k)),
        }
    }
    fn attribute(&mut self, default: u8) -> Parse<u8> {
        if !self.eat(S::Lt)? {
            return Ok(default);
        }
        let attr = self.name()?;
        self.require(S::Gt, "'>' expected")?;
        match attr {
            b"const" => Ok(1),
            b"close" => Ok(3),
            _ => Err(self.semantic_error(format!(
                "unknown attribute '{}'",
                String::from_utf8_lossy(attr)
            ))),
        }
    }
    fn declare(&mut self, name: Option<&[u8]>, kind: DeclKind) {
        if name == Some(b"_ENV") {
            self.fs.env_up = None;
        }
        self.fs.has_declarations = true;
        self.fs.scopes.last_mut().unwrap().names.push(Declaration {
            name: name.map(Arc::from),
            at: self.locals.len(),
            kind,
        })
    }
    // Lua first records the last consumed token, then attributes the
    // instruction to its operator, call or declaration.
    fn fixed_abc(&mut self, op: u8, a: usize, b: usize, c: usize, line: usize) {
        self.fs.abc(op, a, b, c, self.last);
        self.fs.fix_line(line);
    }
    fn fixed_abx(&mut self, op: u8, a: usize, bx: usize, line: usize) {
        self.fs.abx(op, a, bx, self.last);
        self.fs.fix_line(line);
    }
    fn checkglobal(&mut self, name: &[u8], slot: usize, line: usize) -> Parse<()> {
        if slot >= 255 {
            return Err(self.limit_error("registers", 255));
        }
        let v = self.global_at(name, false, slot)?;
        let key = self.fs.fieldk(name);
        self.fs.slots(slot + 1);
        if let Exp::Index(op, t, k) = v {
            self.fixed_abc(op, slot, t, k, line)
        } else {
            return Err(self.syntax_error("invalid global"));
        }
        self.fixed_abx(
            OP_ERRNNIL,
            slot,
            if key < 131071 { key + 1 } else { 0 },
            line,
        );
        Ok(())
    }
    fn global_target(&mut self, name: &[u8], r: &mut usize) -> Parse<Exp> {
        let dst = self.global_at(name, false, *r)?;
        // Preserve every temporary used by this target while compiling
        // the initializer. A literal _ENV needs a register of its own.
        match dst {
            Exp::Index(OP_GETFIELD, table, _) => *r = (*r).max(table + 1),
            Exp::Index(OP_GETTABLE | OP_GETVARG, _, key) => *r = key + 1,
            _ => {}
        }
        Ok(dst)
    }
    fn globalstat(&mut self, line: usize) -> Parse<()> {
        let mut r = self.locals.len();
        if self.eat(S::Function)? {
            let name = self.name()?;
            self.reserve_names(1)?;
            self.declare(Some(name), DeclKind::Global(false));
            let dst = self.global_target(name, &mut r)?;
            let f = self.body(r, self.lex.line, false)?;
            self.checkglobal(name, r + 1, line)?;
            self.store(dst, f, r, self.last)?;
            self.fs.fix_line(line);
            return Ok(());
        }
        let default = self.attribute(0)?;
        if default == 3 {
            return Err(self.semantic_error("global variables cannot be to-be-closed"));
        }
        if self.eat(S::Star)? {
            self.reserve_names(1)?;
            self.declare(None, DeclKind::Global(default == 1));
            return Ok(());
        }
        let mut names = vec![];
        loop {
            let name = self.name()?;
            let kind = self.attribute(default)?;
            if kind == 3 {
                return Err(self.semantic_error("global variables cannot be to-be-closed"));
            }
            self.reserve_names(1)?;
            names.push((name, kind));
            if !self.eat(S::Comma)? {
                break;
            }
        }
        if self.eat(S::Assign)? {
            let line = self.lex.line;
            let mut dst = vec![];
            for &(name, _) in &names {
                let e = self.global_target(name, &mut r)?;
                // The reference parser keeps one level per initialized
                // global until all right-hand expressions have been read.
                self.enter_level()?;
                dst.push(e)
            }
            let mut n = 0;
            loop {
                let e = self.expr(0, r + n)?;
                let more = self.eat(S::Comma)?;
                if !more {
                    // The check for an existing global needs one extra slot.
                    if r + names.len() >= 255 {
                        return Err(self.limit_error("registers", 255));
                    }
                    if let Exp::Open { at, .. } = e {
                        self.fs.results(at, Some(names.len().saturating_sub(n)));
                        self.fs.slots(r + names.len());
                        n = names.len();
                        break;
                    }
                }
                self.assign(e, r + n)?;
                n += 1;
                if !more {
                    break;
                }
            }
            for i in n..names.len() {
                self.fs.load(r + i, Constant::Nil, self.last)
            }
            for (i, d) in dst.into_iter().enumerate().rev() {
                self.nesting -= 1;
                self.checkglobal(names[i].0, r + i + 1, line)?;
                self.store(d, Exp::Reg(r + i), r + i, self.last)?;
            }
        }
        for (name, kind) in names {
            self.declare(Some(name), DeclKind::Global(kind == 1))
        }
        Ok(())
    }
    fn finish_function(&mut self) {
        self.fs.ret(self.locals.len(), 0, self.last);
        for local in &self.locals {
            self.fs.p.debug.locals[local.debug].2 = self.fs.p.code.len();
        }
        self.fs.finish();
    }
    // Keep the temporary FuncState moves out of the recursive body frame.
    fn enter_function(&mut self, line: usize) {
        let mut child = self.fs.child(line);
        child.scopes = std::mem::take(&mut self.spare_scopes);
        self.parents.push((
            std::mem::replace(&mut self.fs, child),
            std::mem::replace(&mut self.locals, std::mem::take(&mut self.spare_locals)),
        ));
    }
    fn leave_function(&mut self, r: usize) {
        self.finish_function();
        let (parent, locals) = self.parents.pop().unwrap();
        let child = std::mem::replace(&mut self.fs, parent);
        debug_assert!(child.scopes.is_empty());
        self.spare_scopes = child.scopes;
        self.declarations -= self.locals.len();
        self.locals.clear();
        self.spare_locals = std::mem::replace(&mut self.locals, locals);
        let idx = self.fs.p.children.len();
        self.fs.p.children.push(child.p);
        self.fs.slots(r + 1);
        self.fs.abx(OP_CLOSURE, r, idx, self.last);
    }
    fn body(&mut self, r: usize, line: usize, method: bool) -> Parse<Exp> {
        if r >= 255 {
            return Err(self.limit_error("registers", 255));
        }
        if self.fs.p.children.len() >= 1 << 17 {
            return Err(self.syntax_error("function too complex"));
        }
        self.require(S::LParen, "'(' expected")?;
        self.enter_function(line);
        let mut params = usize::from(method);
        if method {
            self.reserve_names(1)?;
            self.addlocal(b"self", 0)?;
        }
        if !self.is(S::RParen) {
            loop {
                if self.eat(S::Dots)? {
                    let (name, kind) = if matches!(self.token, Token::Name(_)) {
                        (self.name()?, 2)
                    } else {
                        (&b"(vararg table)"[..], 0)
                    };
                    self.reserve_names(1)?;
                    self.fs.p.flags = 1;
                    self.fs.abc(OP_VARARGPREP, 0, 0, 0, self.last);
                    self.addlocal(name, kind)?;
                    break;
                }
                if !matches!(self.token, Token::Name(_)) {
                    return Err(self.syntax_error("<name> or '...' expected"));
                }
                let name = self.name()?;
                self.reserve_names(1)?;
                params += 1;
                if params <= MAXVARS {
                    self.addlocal(name, 0)?;
                }
                if !self.eat(S::Comma)? {
                    break;
                }
            }
        }
        // Lua activates the parameters after parsing the complete list.
        if params > MAXVARS {
            return Err(self.limit_error("local variables", MAXVARS));
        }
        self.fs.p.params = params as u8;
        self.require(S::RParen, "')' expected")?;
        self.statlist()?;
        self.fs.p.last = self.lex.line;
        self.close(S::Function, line)?;
        self.leave_scope()?;
        self.leave_function(r);
        Ok(Exp::Reg(r))
    }
    fn primary(&mut self, r: usize) -> Parse<Exp> {
        let may_suffix = matches!(self.token, Token::Name(_) | Token::Symbol(S::LParen));
        let e = self.atom(r)?;
        if may_suffix {
            self.suffixed(e, r)
        } else {
            Ok(e)
        }
    }
    fn starts_arguments(&self) -> bool {
        matches!(
            self.token,
            Token::Symbol(S::LParen | S::LBrace) | Token::Literal(Constant::String(..))
        )
    }
    fn suffixed(&mut self, mut e: Exp, r: usize) -> Parse<Exp> {
        loop {
            if self.is(S::Dot) || self.is(S::LBracket) {
                if !matches!(e, Exp::Reg(_) | Exp::Vararg(_) | Exp::Up(_)) {
                    e = Exp::Reg(self.place(e, r)?)
                }
                e = if self.eat(S::Dot)? {
                    let name = self.name()?;
                    self.named_index(e, name, r)?
                } else {
                    self.advance()?;
                    let kr = if matches!(e,Exp::Reg(i) if i<r)
                        || matches!(e, Exp::Vararg(_) | Exp::Up(_))
                    {
                        r
                    } else {
                        r + 1
                    };
                    let k = self.index_key(kr)?;
                    self.index(e, k, r)?
                };
                continue;
            }
            let mut b = if self.eat(S::Colon)? {
                // A method call reads its receiver after the method name.
                let name = self.name()?;
                let receiver = self.place(e, r)?;
                if r + 1 >= 255 {
                    return Err(self.limit_error("registers", 255));
                }
                self.fs.slots(r + 2);
                let idx = self.fs.fieldk(name);
                if name.len() <= 40 && idx < 256 {
                    self.fs.abc(OP_SELF, r, receiver, idx, self.last);
                } else {
                    let reg = self.place(Exp::K(Self::field(name)), r + 2)?;
                    self.fs.abc(OP_MOVE, r + 1, receiver, 0, self.last);
                    self.fs.abc(OP_GETTABLE, r, receiver, reg, self.last);
                }
                2
            } else if self.starts_arguments() {
                self.assign(e, r)?;
                1
            } else {
                break;
            };
            let line = self.lex.line;
            if self.eat(S::LParen)? {
                if !self.is(S::RParen) {
                    loop {
                        let arg = self.expr(0, r + b)?;
                        if self.eat(S::Comma)? {
                            self.assign(arg, r + b)?;
                            b += 1;
                            continue;
                        }
                        self.close(S::LParen, line)?;
                        if let Exp::Open { at, .. } = arg {
                            self.fs.results(at, None);
                            b = 0;
                        } else {
                            self.assign(arg, r + b)?;
                            b += 1;
                        }
                        break;
                    }
                } else {
                    self.advance()?;
                }
            } else if self.is(S::LBrace) {
                // The constructor already writes to the argument register.
                self.constructor(r + b)?;
                b += 1;
            } else if matches!(self.token, Token::Literal(Constant::String(..))) {
                let arg = self.atom(r + b)?;
                self.assign(arg, r + b)?;
                b += 1;
            } else {
                return Err(self.syntax_error("function arguments expected"));
            }
            let at = self.fs.p.code.len();
            self.fixed_abc(OP_CALL, r, b, 2, line);
            e = Exp::Open { at, r };
        }
        Ok(e)
    }
    fn listword(op: u8, r: usize, count: usize, offset: usize) -> Instruction {
        Instruction(
            u32::from(op)
                | ((r as u32) << 7)
                | (((offset >= 1024) as u32) << 15)
                | ((count as u32) << 16)
                | (((offset & 1023) as u32) << 22),
        )
    }
    fn setlist(&mut self, r: usize, offset: usize, count: usize) {
        self.fs
            .emit(Self::listword(OP_SETLIST, r, count, offset), self.last);
        if offset >= 1024 {
            self.fs.emit(
                Instruction(u32::from(OP_EXTRAARG) | (((offset >> 10) as u32) << 7)),
                self.last,
            )
        }
    }
    fn constructor(&mut self, r: usize) -> Parse<Exp> {
        let line = self.lex.line;
        if r >= 255 {
            return Err(self.limit_error("registers", 255));
        }
        let pc = self.fs.p.code.len();
        self.fs.slots(r + 1);
        self.fs.abc(OP_NEWTABLE, r, 0, 0, self.last);
        self.fs.abc(OP_EXTRAARG, 0, 0, 0, self.last);
        self.advance()?;
        let free = 254 - r;
        let max = if free >= 160 {
            free / 5
        } else if free >= 80 {
            10
        } else {
            1
        };
        let (mut flushed, mut pending, mut hash) = (0, 0, 0usize);
        let mut last = None;
        while !self.is(S::RBrace) {
            if let Some(e) = last.take() {
                self.assign(e, r + pending)?;
                if pending >= max {
                    self.setlist(r, flushed, pending);
                    flushed += pending;
                    pending = 0;
                }
            }
            let next = r + 1 + pending;
            let key = if self.eat(S::LBracket)? {
                Some(self.index_key(next)?)
            } else if matches!(self.token, Token::Name(_))
                && matches!(self.lookahead()?, Token::Symbol(S::Assign))
            {
                Some(Exp::K(Self::field(self.name()?)))
            } else {
                None
            };
            if let Some(key) = key {
                self.require(S::Assign, "'=' expected")?;
                let dst = self.index(Exp::Reg(r), key, next)?;
                let temp = if let Exp::Index(OP_GETTABLE, _, i) = dst {
                    next.max(i + 1)
                } else {
                    next
                };
                let value = self.expr(0, temp)?;
                self.store(dst, value, temp, self.last)?;
                hash += 1;
            } else {
                last = Some(self.expr(0, next)?);
                pending += 1;
            }
            if !(self.eat(S::Comma)? || self.eat(S::Semicolon)?) {
                break;
            }
        }
        self.close(S::LBrace, line)?;
        if pending > 0 {
            if let Some(Exp::Open { at, .. }) = last {
                self.fs.results(at, None);
                self.setlist(r, flushed, 0);
                flushed += pending - 1;
            } else {
                if let Some(e) = last {
                    self.assign(e, r + pending)?
                }
                self.setlist(r, flushed, pending);
                flushed += pending;
            }
        }
        let log = if hash == 0 {
            0
        } else {
            hash.next_power_of_two().ilog2() as usize + 1
        };
        self.fs.p.code[pc] = Self::listword(OP_NEWTABLE, r, log, flushed);
        self.fs.p.code[pc + 1] =
            Instruction(u32::from(OP_EXTRAARG) | (((flushed >> 10) as u32) << 7));
        Ok(Exp::Reg(r))
    }
    fn atom(&mut self, r: usize) -> Parse<Exp> {
        if self.is(S::LBrace) {
            return self.constructor(r);
        }
        if self.eat(S::LParen)? {
            let line = self.last;
            let e = self.expr(0, r)?;
            self.close(S::LParen, line)?;
            return Ok(self.discharge(e));
        }
        if let Token::Name(name) = self.token {
            self.advance()?;
            let e = self.resolve(name, r)?;
            if let Exp::Vararg(i) = e
                && !self.is(S::Dot)
                && !self.is(S::LBracket)
            {
                self.fs.p.flags |= 2;
                return Ok(Exp::Reg(i));
            }
            return Ok(e);
        }
        if self.eat(S::Function)? {
            return self.body(r, self.lex.line, false);
        }
        let previous = self.last;
        if self.is(S::Dots) {
            if self.fs.p.flags & 3 == 0 {
                return Err(self.syntax_error("cannot use '...' outside a vararg function"));
            }
            self.advance()?;
            if r >= 255 {
                return Err(self.limit_error("registers", 255));
            }
            let at = self.fs.p.code.len();
            self.fs
                .abc(OP_VARARG, r, self.fs.p.params as usize, 2, previous);
            return Ok(Exp::Open { at, r });
        }
        if let Token::Symbol(op @ (S::Minus | S::Tilde | S::Not | S::Hash)) = self.token {
            let line = self.lex.line;
            self.advance()?;
            let e = self.expr(12, r)?.discharge_const();
            if op == S::Not {
                return self.negate(e, r);
            }
            let op = match op {
                S::Minus => OP_UNM,
                S::Tilde => OP_BNOT,
                S::Hash => OP_LEN,
                _ => OP_NOT,
            };
            if op != OP_LEN
                && let Some(x) = e.number()
                && let Some(k) = fold(op, x, x)
            {
                return Ok(Exp::K(k));
            }
            let src = self.place(e, r)?;
            self.fixed_abc(op, r, src, 0, line);
            return Ok(Exp::Reloc(self.fs.p.code.len() - 1));
        }
        if matches!(
            self.token,
            Token::Literal(_) | Token::Symbol(S::Nil | S::True | S::False)
        ) {
            let token = std::mem::replace(&mut self.token, Token::End);
            self.advance()?;
            return Ok(Exp::K(match token {
                Token::Literal(k) => k,
                Token::Symbol(S::Nil) => Constant::Nil,
                Token::Symbol(b) => Constant::Boolean(b == S::True),
                _ => unreachable!(),
            }));
        }
        Err(self.syntax_error("unexpected symbol"))
    }
    fn expr(&mut self, min: u8, r: usize) -> Parse<Exp> {
        self.enter_level()?;
        let mut lhs = self.primary(r)?;
        if r >= 255 && !self.is(S::RParen) {
            // Lua consumes the separator before reserving the preceding
            // operand. The last argument is assigned after closing ')'.
            self.eat(S::Comma)?;
            return Err(self.limit_error("registers", 255));
        }
        while let Token::Symbol(symbol) = self.token {
            let Some((op, left, right)) = precedence(symbol) else {
                break;
            };
            if left <= min {
                break;
            }
            let line = self.lex.line;
            self.advance()?;
            lhs = lhs.discharge_const();
            if op == OP_CONCAT {
                self.assign(lhs, r)?;
                let rhs = self.expr(right, r + 1)?;
                self.assign(rhs, r + 1)?;
                if let Some(last) = self.fs.previous_instruction()
                    && last.op() == OP_CONCAT
                    && last.a() == r + 1
                {
                    last.0 = (last.0 & !(255 << 7)) | ((r as u32) << 7);
                    last.0 += 1 << 16;
                } else {
                    self.fixed_abc(OP_CONCAT, r, 2, 0, line)
                }
                lhs = Exp::Reg(r);
                continue;
            }
            if left <= 2 {
                let is_or = left == 1;
                let kept = self.branch(lhs, r, is_or)?;
                let rhs = self.expr(right, r)?;
                let rhs = self.discharge(rhs);
                if kept.is_empty() {
                    lhs = rhs;
                    continue;
                }
                // Reuse the list from the left across runs of the same
                // operator. Recopying every pending jump would be quadratic.
                let (yes, no) = if is_or {
                    (kept, vec![])
                } else {
                    (vec![], kept)
                };
                lhs = Exp::Flow(match rhs {
                    Exp::Flow(mut flow) => {
                        flow.yes.extend(yes);
                        flow.no.extend(no);
                        flow
                    }
                    last => Box::new(Flow { yes, no, last }),
                });
                continue;
            }
            if matches!(
                lhs,
                Exp::ReadOnly(..)
                    | Exp::Flow(_)
                    | Exp::Not { .. }
                    | Exp::Cond(_)
                    | Exp::Up(_)
                    | Exp::Reloc(_)
                    | Exp::Index(..)
            ) {
                lhs = Exp::Reg(self.place(lhs, r)?)
            }
            if let Exp::K(k) = &lhs {
                let eq = matches!(symbol, S::Eq | S::Ne);
                let number = lhs.number();
                let fits = number
                    .and_then(TValue::to_integer)
                    .is_some_and(|i| (-127..=128).contains(&i));
                if eq && number.is_none() {
                    if self.fs.addk(k.clone()) >= 256 {
                        lhs = Exp::Reg(self.place(lhs, r)?)
                    }
                } else if !eq && (number.is_none() || (left == 3 && !fits)) {
                    lhs = Exp::Reg(self.place(lhs, r)?)
                }
            }
            let next = if matches!(lhs, Exp::K(_)) || matches!(lhs,Exp::Reg(i) if i<r) {
                r
            } else {
                r + 1
            };
            let rhs = self.expr(right, next)?.discharge_const();
            if left == 3 {
                lhs = self.compare(symbol, lhs, rhs, r)?;
                continue;
            }
            if let (Some(x), Some(y)) = (lhs.number(), rhs.number())
                && let Some(k) = fold(op, x, y)
            {
                lhs = Exp::K(k);
            } else {
                self.binary(op, lhs, rhs, r, line)?;
                lhs = Exp::Reloc(self.fs.p.code.len() - 2);
            }
        }
        self.nesting -= 1;
        Ok(lhs)
    }
    fn binary(&mut self, op: u8, mut lhs: Exp, mut rhs: Exp, r: usize, line: usize) -> Parse<()> {
        let flip = match op {
            OP_ADD | OP_MUL => lhs.number().is_some(),
            OP_BAND..=OP_BXOR => matches!(lhs, Exp::K(Constant::Integer(_))),
            OP_SHL => matches!(lhs, Exp::K(Constant::Integer(-127..=128))),
            _ => false,
        };
        if flip {
            std::mem::swap(&mut lhs, &mut rhs)
        }
        let prim = match &rhs {
            Exp::K(Constant::Integer(n))
                if (-127..=128).contains(n)
                    && (op == OP_ADD || op == OP_SHR || (op == OP_SHL && flip)) =>
            {
                let arg = (n + 127) as usize;
                Some((
                    match op {
                        OP_ADD => OP_ADDI,
                        OP_SHL => OP_SHLI,
                        _ => OP_SHRI,
                    },
                    arg,
                    OP_MMBINI,
                    arg,
                ))
            }
            Exp::K(Constant::Integer(n))
                if (-127..=127).contains(n) && matches!(op, OP_SUB | OP_SHL) =>
            {
                Some((
                    if op == OP_SUB { OP_ADDI } else { OP_SHRI },
                    (127 - n) as usize,
                    OP_MMBINI,
                    (n + 127) as usize,
                ))
            }
            Exp::K(k)
                if (op <= OP_IDIV && rhs.number().is_some())
                    || (matches!(op, OP_BAND..=OP_BXOR) && matches!(k, Constant::Integer(_))) =>
            {
                let idx = self.fs.addk(k.clone());
                (idx < 256).then_some((op - OP_ADD + OP_ADDK, idx, OP_MMBINK, idx))
            }
            _ => None,
        };
        let (primary, arg, mm, arg2, l) = if let Some((primary, arg, mm, arg2)) = prim {
            (primary, arg, mm, arg2, self.place(lhs, r)?)
        } else {
            if flip {
                std::mem::swap(&mut lhs, &mut rhs)
            }
            let occupied = matches!(lhs,Exp::Reg(i)|Exp::Open{r:i,..} if i==r);
            let right = self.place(rhs, r + usize::from(occupied))?;
            let left = self.place(lhs, r + usize::from(right == r))?;
            (op, right, OP_MMBIN, right, left)
        };
        self.fixed_abc(primary, r, l, arg, line);
        self.fixed_abc(mm, l, arg2, usize::from(op - OP_ADD) + 6, line);
        if flip && mm != OP_MMBIN {
            self.fs.p.code.last_mut().unwrap().0 |= 1 << 15
        }
        Ok(())
    }
    fn field(name: &[u8]) -> Constant {
        Constant::String(if name.len() <= 40 { 4 } else { 20 }, Arc::from(name))
    }
    fn named_index(&mut self, object: Exp, name: &[u8], r: usize) -> Parse<Exp> {
        if name.len() <= 40 && !matches!(object, Exp::Vararg(_)) {
            let idx = self.fs.fieldk(name);
            if idx < 256 {
                return self.direct_index(object, idx, r);
            }
        }
        self.index(object, Exp::K(Self::field(name)), r)
    }
    fn direct_index(&mut self, object: Exp, idx: usize, r: usize) -> Parse<Exp> {
        if let Exp::Up(u) = object {
            return Ok(Exp::Index(OP_GETTABUP, u, idx));
        }
        let t = self.place(object, r)?;
        Ok(Exp::Index(OP_GETFIELD, t, idx))
    }
    // yindex closes a key's jumps and discharges variables before ']'.
    // With an upvalue table, the key's code must precede GETUPVAL.
    fn index_key(&mut self, r: usize) -> Parse<Exp> {
        let key = self.expr(0, r)?;
        let key = match key {
            Exp::Flow(_) | Exp::Cond(_) => Exp::Reg(self.place(key, r)?),
            Exp::Not { src, line } => {
                self.fs.abc(OP_NOT, 0, src, 0, line);
                Exp::Reloc(self.fs.p.code.len() - 1)
            }
            other => self.discharge(other),
        };
        self.require(S::RBracket, "']' expected")?;
        Ok(key)
    }
    fn index(&mut self, object: Exp, key: Exp, r: usize) -> Parse<Exp> {
        let vararg = matches!(object, Exp::Vararg(_));
        if !vararg && let Exp::K(k @ Constant::String(4, _)) = &key {
            let idx = self.fs.addk(k.clone());
            if idx < 256 {
                return self.direct_index(object, idx, r);
            }
        }
        let occupied = matches!(key,Exp::Reg(i)|Exp::Open{r:i,..} if i==r);
        let t = self.place(object, r + usize::from(occupied))?;
        if !vararg
            && let Exp::K(Constant::Integer(n)) = key
            && (0..=255).contains(&n)
        {
            return Ok(Exp::Index(OP_GETI, t, n as usize));
        }
        let k = self.place(key, if t == r { r + 1 } else { r })?;
        Ok(Exp::Index(
            if vararg { OP_GETVARG } else { OP_GETTABLE },
            t,
            k,
        ))
    }
    // Check each named target before parsing the next target or RHS. A
    // constant binding can still be used to write fields in its table.
    fn check_writable(&self, dst: &Exp, name: &[u8]) -> Parse<()> {
        let readonly = match dst {
            Exp::Reg(i) => self.locals.get(*i).is_some_and(|v| v.kind != 0),
            Exp::Up(i) => self.fs.p.up[*i][2] != 0,
            Exp::NamedK(_) | Exp::ReadOnly(..) | Exp::Vararg(_) => true,
            _ => false,
        };
        if readonly {
            return Err(self.semantic_error(format!(
                "attempt to assign to const variable '{}'",
                String::from_utf8_lossy(name)
            )));
        }
        Ok(())
    }
    fn store(&mut self, dst: Exp, src: Exp, r: usize, line: usize) -> Parse<()> {
        match dst {
            Exp::Reg(slot) if slot < self.locals.len() => {
                debug_assert_eq!(self.locals[slot].kind, 0);
                if let Exp::Reg(from) = src {
                    if from != slot {
                        self.fs.abc(OP_MOVE, slot, from, 0, line)
                    }
                } else {
                    self.assign(src, slot)?
                }
            }
            Exp::Up(u) => {
                debug_assert_eq!(self.fs.p.up[u][2], 0);
                let from = self.place(src, r)?;
                self.fs.abc(OP_SETUPVAL, from, u, 0, line)
            }
            Exp::Index(get, t, key) => {
                let op = if get == OP_GETVARG {
                    self.fs.p.flags |= 2;
                    OP_SETTABLE
                } else {
                    get + 4
                };
                if let Exp::K(ref k) = src
                    && let Some(idx) = self.fs.shortk(k)
                {
                    self.fs.abc(op, t, key, idx, line);
                    self.fs.p.code.last_mut().unwrap().0 |= 1 << 15;
                } else {
                    let from = self.place(src, r)?;
                    self.fs.abc(op, t, key, from, line)
                }
            }
            _ => return Err(self.syntax_error("syntax error")),
        }
        Ok(())
    }
    fn statement_expr(&mut self, r: usize, target: bool) -> Parse<Exp> {
        let name = match self.token {
            Token::Name(name) => Some(name),
            Token::Symbol(S::LParen) => None,
            _ => return Err(self.syntax_error("unexpected symbol")),
        };
        let e = self.atom(r)?;
        // Parentheses turn a variable into a value. A following field or
        // index can form a new assignment target, as in (t).x = 1.
        if name.is_none()
            && !matches!(self.token, Token::Symbol(S::Dot | S::LBracket | S::Colon))
            && !self.starts_arguments()
        {
            return Err(self.syntax_error("syntax error"));
        }
        let dst = self.suffixed(e, r)?;
        if target || self.is(S::Assign) || self.is(S::Comma) {
            if matches!(dst, Exp::Open { .. }) {
                return Err(self.syntax_error("syntax error"));
            }
            if let Some(name) = name {
                self.check_writable(&dst, name)?;
            }
        }
        Ok(dst)
    }
    fn exprstat(&mut self) -> Parse<()> {
        let mut base = self.locals.len();
        let first = self.statement_expr(base, false)?;
        if !self.is(S::Assign) && !self.is(S::Comma) {
            if let Exp::Open { at, .. } = first
                && self.fs.p.code[at].op() == OP_CALL
            {
                self.fs.results(at, Some(0));
                return Ok(());
            }
            return Err(self.syntax_error("syntax error"));
        }
        let saved_level = self.nesting;
        let mut targets = vec![];
        let mut current = first;
        loop {
            if let Exp::Index(op, t, k) = current {
                if op != OP_GETTABUP {
                    base = base.max(t + 1)
                }
                if matches!(op, OP_GETTABLE | OP_GETVARG) {
                    base = base.max(k + 1)
                }
            }
            if let Exp::Reg(slot) = current {
                let mut copy = false;
                for dst in &mut targets {
                    if let Exp::Index(op, t, k) = dst {
                        if *op != OP_GETTABUP && *t == slot {
                            *t = base;
                            copy = true
                        }
                        if matches!(*op, OP_GETTABLE | OP_GETVARG) && *k == slot {
                            *k = base;
                            copy = true
                        }
                    }
                }
                if copy {
                    self.assign(Exp::Reg(slot), base)?;
                    base += 1
                }
            }
            if let Exp::Up(slot) = current {
                let mut copy = false;
                for dst in &mut targets {
                    if let Exp::Index(OP_GETTABUP, u, key) = *dst
                        && u == slot
                    {
                        *dst = Exp::Index(OP_GETFIELD, base, key);
                        copy = true;
                    }
                }
                if copy {
                    self.assign(Exp::Up(slot), base)?;
                    base += 1;
                }
            }
            if !self.eat(S::Comma)? {
                break;
            }
            targets.push(current);
            // The reference parser recurses for each extra target and
            // keeps those calls active while parsing the right-hand side.
            self.enter_level()?;
            current = self.statement_expr(base, true)?;
        }
        self.require(S::Assign, "'=' expected")?;
        let mut n = 0;
        loop {
            let e = self.expr(0, base + n)?;
            if self.eat(S::Comma)? {
                self.assign(e, base + n)?;
                n += 1;
                continue;
            }
            // The last target is still in hand. Single assignments need
            // no vector allocation and can store their result directly.
            if n == targets.len() {
                self.store(current, e, base + n, self.last)?;
                break;
            }
            targets.push(current);
            if base + targets.len() > 255 {
                return Err(self.limit_error("registers", 255));
            }
            if let Exp::Open { at, .. } = e {
                self.fs.results(at, Some(targets.len().saturating_sub(n)));
                self.fs.slots(base + targets.len());
            } else {
                self.assign(e, base + n)?;
                for i in n + 1..targets.len() {
                    self.fs.load(base + i, Constant::Nil, self.last)
                }
            }
            break;
        }
        self.nesting = saved_level;
        for (idx, dst) in targets.into_iter().enumerate().rev() {
            self.store(dst, Exp::Reg(base + idx), base + idx, self.last)?;
        }
        Ok(())
    }
    fn localstat(&mut self) -> Parse<()> {
        let base = self.locals.len();
        if self.eat(S::Function)? {
            let name = self.name()?;
            let line = self.lex.line;
            self.reserve_names(1)?;
            self.addlocal(name, 0)?;
            let index = self.locals[base].debug;
            self.body(base, line, false)?;
            self.fs.p.debug.locals[index].1 = self.fs.p.code.len();
            return Ok(());
        }
        let default = self.attribute(0)?;
        // One declaration needs no temporary vector. Multiple targets
        // remain inactive until their initializers have been parsed.
        let first = (self.name()?, self.attribute(default)?);
        self.reserve_names(1)?;
        let mut close = (first.1 == 3).then_some(base);
        let mut list = Vec::new();
        let mut names = if self.is(S::Comma) {
            list.push(first);
            while self.eat(S::Comma)? {
                let name = self.name()?;
                let kind = self.attribute(default)?;
                self.reserve_names(1)?;
                if kind == 3 && close.replace(base + list.len()).is_some() {
                    return Err(
                        self.semantic_error("multiple to-be-closed variables in local list")
                    );
                }
                list.push((name, kind));
            }
            list.as_slice()
        } else {
            std::slice::from_ref(&first)
        };
        let mut n = 0;
        let mut literal = None;
        if self.eat(S::Assign)? {
            loop {
                let e = self.expr(0, base + n)?;
                let more = self.eat(S::Comma)?;
                if !more {
                    if let Exp::Open { at, .. } = e {
                        // A call already occupies one slot. A vararg
                        // expression reserves its first slot only after
                        // validating the requested result count.
                        let count = names.len().saturating_sub(n);
                        let occupied = base + n + usize::from(self.fs.p.code[at].op() == OP_CALL);
                        if occupied + count.saturating_sub(1) > 255 {
                            return Err(self.limit_error("registers", 255));
                        }
                        if count >= 255 {
                            return Err(self.limit_error("multiple results", 255));
                        }
                        self.fs.results(at, Some(count));
                        n = names.len();
                        break;
                    }
                    if n + 1 == names.len()
                        && names[n].1 == 1
                        && let Exp::K(k) | Exp::NamedK(k) = e
                    {
                        literal = Some((names[n].0, k));
                        names = &names[..n];
                        break;
                    }
                }
                self.assign(e, base + n)?;
                n += 1;
                if !more {
                    break;
                }
            }
        }
        // Initializers can exhaust registers first, or fold the final
        // declaration into a literal that needs no local register.
        if base + names.len() > 255 {
            return Err(self.limit_error("registers", 255));
        }
        if base + names.len() > MAXVARS {
            return Err(self.limit_error("local variables", MAXVARS));
        }
        for i in n..names.len() {
            self.fs.load(base + i, Constant::Nil, self.last)
        }
        for &(name, kind) in names {
            self.addlocal(name, kind)?
        }
        if let Some((name, k)) = literal {
            self.declare(Some(name), DeclKind::Literal(k))
        }
        if let Some(r) = close {
            self.fs.needclose = true;
            self.fs.captured.push(r);
            self.fs.closing.push(r);
            self.fs.abc(OP_TBC, r, 0, 0, self.last);
        }
        Ok(())
    }
    fn retstat(&mut self) -> Parse<()> {
        let base = self.locals.len();
        if matches!(
            self.token,
            Token::End | Token::Symbol(S::Semicolon | S::End | S::Else | S::ElseIf | S::Until)
        ) {
            self.fs.ret(base, 0, self.last);
        } else {
            let mut n = 0;
            loop {
                let e = self.expr(0, base + n)?;
                if self.eat(S::Comma)? {
                    self.assign(e, base + n)?;
                    n += 1;
                    continue;
                }
                if let Exp::Open { at, .. } = e {
                    self.fs.results(at, None);
                    let i = &mut self.fs.p.code[at];
                    if n == 0 && i.op() == OP_CALL && self.fs.closing.is_empty() {
                        i.0 = (i.0 & !127) | u32::from(OP_TAILCALL)
                    }
                    self.fs.abc(OP_RETURN, base, 0, 0, self.last);
                } else if n == 0 {
                    let r = self.place(e, base)?;
                    self.fs.ret(r, 1, self.last)
                } else {
                    if n >= 254 {
                        return Err(self.limit_error("returns", 255));
                    }
                    self.assign(e, base + n)?;
                    self.fs.ret(base, n + 1, self.last)
                }
                break;
            }
        }
        self.eat(S::Semicolon)?;
        Ok(())
    }
    fn leave(&mut self, base: usize) {
        if self.fs.captured.iter().any(|&i| i >= base) {
            if let Some(outer) = self.fs.scopes.last_mut()
                && outer.is_loop
            {
                for j in &mut outer.pending {
                    j.close |= j.level > base;
                }
            }
            self.fs.abc(OP_CLOSE, base, 0, 0, self.last);
            self.fs.captured.retain(|&i| i < base);
            self.fs.closing.retain(|&i| i < base);
        }
        let end = self.fs.p.code.len();
        self.declarations -= self.locals.len() - base;
        for local in self.locals.drain(base..) {
            self.fs.p.debug.locals[local.debug].2 = end;
        }
    }
    fn block(&mut self) -> Parse<()> {
        let saved = self.locals.len();
        self.statlist()?;
        self.leave_scope()?;
        self.leave(saved);
        Ok(())
    }
    fn jump(&mut self) -> usize {
        let at = self.fs.p.code.len();
        self.fs.emit(Instruction(u32::from(OP_JMP)), self.last);
        at
    }
    fn patch(&mut self, at: usize, target: usize) -> Parse<()> {
        if target == self.fs.p.code.len() {
            self.fs.mark_target();
        }
        let delta = (target as isize) - (at as isize) - 1;
        if !(-16_777_215..=16_777_216).contains(&delta) {
            return Err(self.syntax_error("control structure too long"));
        }
        self.fs.p.code[at].0 = u32::from(OP_JMP) | (((delta + 16_777_215) as u32) << 7);
        Ok(())
    }
    fn compare(&mut self, sym: S, mut lhs: Exp, mut rhs: Exp, r: usize) -> Parse<Exp> {
        fn immediate(e: &Exp, is_float: &mut usize) -> Option<usize> {
            // isSCnumber sets the float bit before testing jumps or range.
            // If its first probe fails, the second inherits that same bit.
            let (value, jumps) = match e {
                Exp::Flow(flow) => (&flow.last, true),
                other => (other, false),
            };
            let n = value.number()?;
            let i = n.to_integer()?;
            *is_float |= usize::from(n.as_integer().is_none());
            (!jumps && (-127..=128).contains(&i)).then(|| (i + 127) as usize)
        }
        let equal = matches!(sym, S::Eq | S::Ne);
        let le = matches!(sym, S::Le | S::Ge);
        if (equal && matches!(lhs, Exp::K(_))) || matches!(sym, S::Gt | S::Ge) {
            std::mem::swap(&mut lhs, &mut rhs)
        }
        let mut is_float = 0;
        // Equality discharges its first operand before inserting the second constant.
        if equal {
            lhs = Exp::Reg(self.place(lhs, r)?);
        }
        let (op, a, b) = if let Some(imm) = immediate(&rhs, &mut is_float) {
            (
                if equal {
                    OP_EQI
                } else if le {
                    OP_LEI
                } else {
                    OP_LTI
                },
                self.place(lhs, r)?,
                imm,
            )
        } else if !equal && let Some(imm) = immediate(&lhs, &mut is_float) {
            (if le { OP_GEI } else { OP_GTI }, self.place(rhs, r)?, imm)
        } else if equal
            && let Exp::K(ref k) = rhs
            && let Some(idx) = self.fs.shortk(k)
        {
            (OP_EQK, self.place(lhs, r)?, idx)
        } else {
            let op = if equal {
                OP_EQ
            } else if le {
                OP_LE
            } else {
                OP_LT
            };
            let occupied = matches!(rhs,Exp::Reg(i)|Exp::Open{r:i,..} if i==r);
            let a = self.place(lhs, r + usize::from(occupied))?;
            let b = self.place(rhs, if a == r { r + 1 } else { r })?;
            (op, a, b)
        };
        self.fs.abc(op, a, b, is_float, self.last);
        if sym != S::Ne {
            self.fs.p.code.last_mut().unwrap().0 |= 1 << 15
        }
        Ok(Exp::Cond(self.jump()))
    }
    fn negate(&mut self, e: Exp, r: usize) -> Parse<Exp> {
        Ok(match e {
            Exp::Flow(mut flow) => {
                for &at in flow.yes.iter().chain(&flow.no) {
                    self.patch_test(at, None);
                }
                std::mem::swap(&mut flow.yes, &mut flow.no);
                flow.last = self.negate(flow.last, r)?;
                Exp::Flow(flow)
            }
            Exp::Cond(at) => {
                self.fs.p.code[at - 1].0 ^= 1 << 15;
                Exp::Cond(at)
            }
            Exp::K(k) => Exp::K(Constant::Boolean(matches!(
                k,
                Constant::Nil | Constant::Boolean(false)
            ))),
            e => Exp::Not {
                src: self.place(e, r)?,
                line: self.last,
            },
        })
    }
    fn patch_test(&mut self, j: usize, dest: Option<usize>) -> bool {
        let op = &mut self.fs.p.code[j - 1];
        if op.op() != OP_TESTSET {
            return false;
        }
        if let Some(r) = dest
            && r != op.b()
        {
            op.0 = (op.0 & !(255 << 7)) | ((r as u32) << 7);
        } else {
            op.0 = u32::from(OP_TEST) | ((op.b() as u32) << 7) | (op.0 & (1 << 15));
        }
        true
    }
    fn branch(&mut self, expr: Exp, r: usize, when: bool) -> Parse<Vec<usize>> {
        let (mut kept, drop, last) = match expr {
            Exp::Flow(flow) => {
                if when {
                    (flow.yes, flow.no, flow.last)
                } else {
                    (flow.no, flow.yes, flow.last)
                }
            }
            other => (vec![], vec![], other),
        };
        match last.discharge_const() {
            Exp::K(ref k) if when == matches!(k, Constant::Boolean(false) | Constant::Nil) => {}
            Exp::Cond(at) => {
                if !when {
                    self.fs.p.code[at - 1].0 ^= 1 << 15
                }
                kept.push(at)
            }
            Exp::Not { src, .. } => {
                self.fs.abc(OP_TEST, src, 0, 0, self.last);
                if !when {
                    self.fs.p.code.last_mut().unwrap().0 |= 1 << 15
                }
                kept.push(self.jump())
            }
            e => {
                let src = self.place(e, r)?;
                self.fs.abc(OP_TESTSET, 255, src, 0, self.last);
                if when {
                    self.fs.p.code.last_mut().unwrap().0 |= 1 << 15
                }
                kept.push(self.jump())
            }
        }
        for j in drop {
            self.patch_test(j, None);
            self.patch(j, self.fs.p.code.len())?
        }
        Ok(kept)
    }
    fn flow_value(
        &mut self,
        r: usize,
        mut yes: Vec<usize>,
        no: Vec<usize>,
        last: Exp,
    ) -> Parse<()> {
        let test = matches!(last, Exp::Cond(_));
        if let Exp::Cond(j) = last {
            yes.push(j);
        } else {
            self.assign(last, r)?
        }
        self.fs.slots(r + 1);
        let mut value_at = self.fs.p.code.len();
        if yes
            .iter()
            .chain(no.iter())
            .any(|&j| self.fs.p.code[j - 1].op() != OP_TESTSET)
        {
            let skip = (!test).then(|| self.jump());
            value_at = self.fs.p.code.len();
            self.fs.abc(OP_LFALSESKIP, r, 0, 0, self.last);
            self.fs.abc(OP_LOADTRUE, r, 0, 0, self.last);
            if let Some(at) = skip {
                self.patch(at, self.fs.p.code.len())?
            }
        }
        for (jumps, at) in [(no, value_at), (yes, value_at + 1)] {
            for j in jumps {
                let target = if self.patch_test(j, Some(r)) {
                    self.fs.p.code.len()
                } else {
                    at
                };
                self.patch(j, target)?
            }
        }
        Ok(())
    }
    fn condition(&mut self) -> Parse<Vec<usize>> {
        let r = self.locals.len();
        let mut e = self.expr(0, r)?;
        let tail = match &mut e {
            Exp::Flow(flow) => &mut flow.last,
            other => other,
        };
        if matches!(tail, Exp::K(Constant::Nil)) {
            *tail = Exp::K(Constant::Boolean(false));
        }
        let list = self.branch(e, r, false)?;
        for &j in &list {
            self.patch_test(j, None);
        }
        Ok(list)
    }
    fn ifstat(&mut self) -> Parse<()> {
        let line = self.last;
        let mut exits = vec![];
        loop {
            let fail = self.condition()?;
            self.require(S::Then, "'then' expected")?;
            self.block()?;
            if self.is(S::ElseIf) || self.is(S::Else) {
                exits.push(self.jump())
            }
            for j in fail {
                self.patch(j, self.fs.p.code.len())?
            }
            if !self.eat(S::ElseIf)? {
                break;
            }
        }
        if self.eat(S::Else)? {
            self.block()?
        }
        self.close(S::If, line)?;
        for j in exits {
            self.patch(j, self.fs.p.code.len())?
        }
        Ok(())
    }
    fn forlist(&mut self, name: &'a [u8], start: usize) -> Parse<()> {
        let base = self.locals.len();
        self.reserve_names(4)?; // three internal states and the control variable
        let mut names = vec![name];
        while self.eat(S::Comma)? {
            names.push(self.name()?);
            self.reserve_names(1)?;
        }
        self.require(S::In, "'in' expected")?;
        let line = self.lex.line;
        let mut n = 0;
        loop {
            let e = self.expr(0, base + n)?;
            if self.eat(S::Comma)? {
                self.assign(e, base + n)?;
                n += 1;
                continue;
            }
            if let Exp::Open { at, .. } = e {
                self.fs.results(at, Some(4usize.saturating_sub(n)));
            } else {
                self.assign(e, base + n)?;
                for i in n + 1..4 {
                    self.fs.load(base + i, Constant::Nil, self.last)
                }
            }
            break;
        }
        for _ in 0..3 {
            self.addlocal(b"(for state)", 0)?
        }
        self.fs.needclose = true;
        self.fs.captured.push(base + 2);
        self.fs.closing.push(base + 2);
        self.fs.slots(base + 6);
        self.require(S::Do, "'do' expected")?;
        let prep = self.fs.p.code.len();
        self.fs.abx(OP_TFORPREP, base, 0, self.last);
        let count = names.len();
        for (i, var) in names.into_iter().enumerate() {
            self.addlocal(var, u8::from(i == 0))?
        }
        self.block()?;
        self.leave(base + 3);
        let distance = self.fs.p.code.len() - prep - 1;
        if distance + 2 >= 1 << 17 {
            return Err(self.syntax_error("control structure too long"));
        }
        self.fs.p.code[prep].0 |= (distance as u32) << 15;
        self.fixed_abc(OP_TFORCALL, base, 0, count, line);
        self.fixed_abx(OP_TFORLOOP, base, distance + 2, line);
        self.close(S::For, start)?;
        self.leave(base);
        Ok(())
    }
    fn forstat(&mut self, line: usize) -> Parse<()> {
        let name = self.name()?;
        if self.is(S::Comma) || self.is(S::In) {
            return self.forlist(name, line);
        }
        self.reserve_names(3)?; // two internal states and the control variable
        self.require(S::Assign, "'=' or 'in' expected")?;
        let base = self.locals.len();
        for i in 0..3 {
            if i == 1 {
                self.require(S::Comma, "',' expected")?
            }
            if i == 2 && !self.eat(S::Comma)? {
                self.fs.load(base + i, Constant::Integer(1), self.last);
            } else {
                let e = self.expr(0, base + i)?;
                self.assign(e, base + i)?;
            }
        }
        self.addlocal(b"(for state)", 0)?;
        self.addlocal(b"(for state)", 0)?;
        self.require(S::Do, "'do' expected")?;
        let prep = self.fs.p.code.len();
        self.fs.abx(OP_FORPREP, base, 0, self.last);
        self.addlocal(name, 1)?;
        self.block()?;
        self.leave(base + 2);
        let distance = self.fs.p.code.len() - prep - 1;
        if distance + 1 >= 1 << 17 {
            return Err(self.syntax_error("control structure too long"));
        }
        self.fs.p.code[prep].0 |= (distance as u32) << 15;
        self.fixed_abx(OP_FORLOOP, base, distance + 1, line);
        self.close(S::For, line)?;
        self.leave(base);
        Ok(())
    }
    fn enter_scope(&mut self, is_loop: bool) {
        // Lua opens the function block before declaring its parameters.
        // A final label therefore exits their scope, including captured
        // parameters and the implicit vararg table.
        let base = if self.fs.scopes.is_empty() {
            0
        } else {
            self.locals.len()
        };
        self.fs.scopes.push(Scope {
            base,
            is_loop,
            labels: vec![],
            names: vec![],
            pending: vec![],
        })
    }
    fn goto(&mut self, name: &[u8], line: usize) {
        let pc = self.jump();
        self.fs.abc(OP_CLOSE, 0, 1, 0, self.last);
        let scope = self.fs.scopes.last_mut().unwrap();
        scope.pending.push(Label {
            name: Arc::from(name),
            line,
            declarations: scope.names.len(),
            pc,
            level: self.locals.len(),
            close: false,
        });
    }
    fn label(&mut self, name: &[u8], line: usize, last: bool) -> Parse<()> {
        if let Some(previous) = self
            .fs
            .scopes
            .iter()
            .flat_map(|s| &s.labels)
            .find(|l| &*l.name == name)
        {
            return Err(self.semantic_error(format!(
                "label '{}' already defined on line {}",
                String::from_utf8_lossy(name),
                previous.line
            )));
        }
        self.fs.mark_target();
        let scope = self.fs.scopes.last_mut().unwrap();
        scope.labels.push(Label {
            name: Arc::from(name),
            line,
            declarations: if last { 0 } else { scope.names.len() },
            pc: self.fs.p.code.len(),
            level: if last { scope.base } else { self.locals.len() },
            close: false,
        });
        Ok(())
    }
    fn leave_scope(&mut self) -> Parse<()> {
        let scope = self.fs.scopes.pop().unwrap();
        self.declarations -= scope.names.len();
        let up = self.fs.captured.iter().any(|&i| i >= scope.base);
        let mut undefined = None;
        for mut pending in scope.pending {
            if let Some(label) = scope.labels.iter().find(|l| l.name == pending.name) {
                if pending.level < label.level || pending.declarations < label.declarations {
                    // Recover the first skipped declaration in source order.
                    // A declaration at the current register comes before
                    // the next local allocated in that register.
                    let variable = match scope.names.get(pending.declarations) {
                        Some(d) if d.at == pending.level => d.name.as_deref().unwrap_or(b"*"),
                        _ => self.locals[pending.level].name,
                    };
                    return Err(self.semantic_error(format!(
                        "<goto {}> at line {} jumps into the scope of '{}'",
                        String::from_utf8_lossy(&pending.name),
                        pending.line,
                        String::from_utf8_lossy(variable)
                    )));
                }
                let exits =
                    pending.level > label.level || pending.declarations > label.declarations;
                if pending.close || (exits && up) {
                    self.fs.p.code[pending.pc] =
                        Instruction(u32::from(OP_CLOSE) | ((label.level as u32) << 7));
                    pending.pc += 1;
                }
                self.patch(pending.pc, label.pc)?;
            } else if let Some(parent) = self.fs.scopes.last_mut() {
                pending.close |= up && pending.level > scope.base;
                pending.level = scope.base;
                pending.declarations = parent.names.len();
                parent.pending.push(pending);
            } else {
                undefined.get_or_insert(pending);
            }
        }
        if let Some(pending) = undefined {
            return Err(self.semantic_error(format!(
                "no visible label '{}' for <goto> at line {}",
                String::from_utf8_lossy(&pending.name),
                pending.line
            )));
        }
        Ok(())
    }
    fn end_loop(&mut self) -> Parse<()> {
        if self
            .fs
            .scopes
            .last()
            .unwrap()
            .pending
            .iter()
            .any(|j| &*j.name == b"break")
        {
            self.label(b"break", 0, true)?;
        } else {
            // Keep the jump target barrier even without a synthetic label.
            self.fs.mark_target();
        }
        self.leave_scope()
    }
    fn labels(&mut self) -> Parse<()> {
        let mut names = vec![];
        loop {
            let line = self.last;
            names.push((self.name()?, line));
            self.require(S::Label, "'::' expected")?;
            while self.eat(S::Semicolon)? {}
            if !self.eat(S::Label)? {
                break;
            }
            self.enter_level()?;
        }
        let last = matches!(
            self.token,
            Token::End | Token::Symbol(S::End | S::Else | S::ElseIf)
        );
        // Lua skips subsequent empty statements recursively before
        // registering each label. A run of labels is installed in reverse.
        for (name, line) in names.into_iter().rev() {
            self.label(name, line, last)?
        }
        Ok(())
    }
    // Leave this scope at the end of its enclosing construct. In particular
    // the condition of a repeat loop can still see the body's declarations.
    fn statlist(&mut self) -> Parse<()> {
        let outer = self.nesting;
        self.enter_scope(false);
        while !matches!(
            self.token,
            Token::End | Token::Symbol(S::End | S::Else | S::ElseIf | S::Until)
        ) {
            self.nesting = outer;
            self.enter_level()?;
            if self.eat(S::Semicolon)? {
                continue;
            }
            let line = self.lex.line;
            if matches!(self.token, Token::Symbol(S::Global))
                || (matches!(self.token, Token::Name(b"global"))
                    && matches!(
                        self.lookahead()?,
                        Token::Name(_) | Token::Symbol(S::Lt | S::Star | S::Function)
                    ))
            {
                self.advance()?;
                self.globalstat(line)?;
            } else if self.eat(S::Label)? {
                self.labels()?
            } else if self.eat(S::Goto)? {
                let line = self.last;
                let name = self.name()?;
                self.goto(name, line)
            } else if self.is(S::Break) {
                if !self.fs.scopes.iter().any(|s| s.is_loop) {
                    return Err(self.syntax_error("break outside loop"));
                }
                self.advance()?;
                self.goto(b"break", self.last)
            } else if self.eat(S::If)? {
                self.ifstat()?;
            } else if self.eat(S::While)? {
                let line = self.last;
                self.enter_scope(true);
                let start = self.fs.mark_target();
                let fail = self.condition()?;
                self.require(S::Do, "'do' expected")?;
                self.block()?;
                let back = self.jump();
                self.patch(back, start)?;
                self.close(S::While, line)?;
                for j in fail {
                    self.patch(j, self.fs.p.code.len())?
                }
                self.end_loop()?;
            } else if self.eat(S::Repeat)? {
                let line = self.last;
                self.enter_scope(true);
                let start = self.fs.mark_target();
                let saved = self.locals.len();
                self.statlist()?;
                self.close(S::Repeat, line)?;
                let again = self.condition()?;
                let captured = self.fs.captured.iter().any(|&i| i >= saved);
                if captured {
                    let exit = self.jump();
                    for at in again {
                        self.patch(at, self.fs.p.code.len())?;
                    }
                    self.fs.abc(OP_CLOSE, saved, 0, 0, self.last);
                    let back = self.jump();
                    self.patch(back, start)?;
                    self.patch(exit, self.fs.p.code.len())?;
                } else {
                    for at in again {
                        self.patch(at, start)?
                    }
                }
                self.leave_scope()?;
                self.leave(saved);
                self.end_loop()?;
            } else if self.eat(S::Do)? {
                let line = self.last;
                self.block()?;
                self.close(S::Do, line)?;
            } else if self.eat(S::For)? {
                self.enter_scope(true);
                self.forstat(self.last)?;
                self.end_loop()?;
            } else if self.eat(S::Local)? {
                self.localstat()?
            } else if self.eat(S::Return)? {
                self.retstat()?;
                break;
            } else if self.eat(S::Function)? {
                let line = self.last;
                let name = self.name()?;
                let mut dst = self.resolve(name, self.locals.len())?;
                let mut r = self.locals.len();
                let mut method = false;
                while self.is(S::Dot) || self.is(S::Colon) {
                    method = self.is(S::Colon);
                    // Function declarations use field selection. Read
                    // each table before consuming its dot or colon.
                    if !matches!(dst, Exp::Reg(_) | Exp::Vararg(_) | Exp::Up(_)) {
                        dst = Exp::Reg(self.place(dst, r)?)
                    }
                    self.advance()?;
                    let key = self.name()?;
                    dst = self.named_index(dst, key, r)?;
                    if method {
                        break;
                    }
                }
                if let Exp::Index(op, t, k) = dst {
                    if op != OP_GETTABUP {
                        r = r.max(t + 1)
                    }
                    if matches!(op, OP_GETTABLE | OP_GETVARG) {
                        r = r.max(k + 1)
                    }
                }
                self.check_writable(&dst, name)?;
                let value = self.body(r, line, method)?;
                self.store(dst, value, r, self.last)?;
                self.fs.fix_line(line);
            } else if matches!(self.token, Token::Name(_)) || self.is(S::LParen) {
                self.exprstat()?;
            } else {
                return Err(self.syntax_error("unexpected symbol"));
            }
        }
        self.nesting = outer;
        Ok(())
    }
    fn mainfunc(&mut self) -> Parse<()> {
        self.advance()?;
        self.statlist()?;
        if !matches!(self.token, Token::End) {
            return Err(self.syntax_error("<eof> expected"));
        }
        self.leave_scope()?;
        debug_assert_eq!(self.declarations, self.locals.len());
        self.finish_function();
        Ok(())
    }
}

fn fold(op: u8, x: TValue, y: TValue) -> Option<Constant> {
    if matches!(op, OP_DIV | OP_IDIV | OP_MOD) && y.number() == Some(0.0) {
        return None;
    }
    let v = luaO_rawarith(op, x, y).ok()??;
    if v.as_integer().is_none() && v.number().is_some_and(|f| f == 0.0 || f.is_nan()) {
        return None;
    }
    Some(v.constant())
}
fn precedence(sym: S) -> Option<(u8, u8, u8)> {
    Some(match sym {
        S::Or => (OP_TEST, 1, 1),
        S::And => (OP_TEST, 2, 2),
        S::Eq | S::Ne | S::Lt | S::Le | S::Gt | S::Ge => (OP_EQ, 3, 3),
        S::Pipe => (OP_BOR, 4, 4),
        S::Tilde => (OP_BXOR, 5, 5),
        S::Amp => (OP_BAND, 6, 6),
        S::Shl => (OP_SHL, 7, 7),
        S::Shr => (OP_SHR, 7, 7),
        S::Concat => (OP_CONCAT, 9, 8),
        S::Plus => (OP_ADD, 10, 10),
        S::Minus => (OP_SUB, 10, 10),
        S::Star => (OP_MUL, 11, 11),
        S::Slash => (OP_DIV, 11, 11),
        S::FloorDiv => (OP_IDIV, 11, 11),
        S::Percent => (OP_MOD, 11, 11),
        S::Caret => (OP_POW, 14, 13),
        _ => return None,
    })
}
impl BinaryChunk {
    pub fn compile(bytes: &[u8], name: &[u8]) -> Result<Self, SyntaxError> {
        Self::compile_at_depth(bytes, name, 0)
    }
    pub(crate) fn compile_at_depth(
        bytes: &[u8],
        name: &[u8],
        native_calls: u16,
    ) -> Result<Self, SyntaxError> {
        let (p, err) = Self::compile_parts(bytes, name, native_calls);
        match err {
            Some(err) => Err(err),
            None => Ok(Self(p)),
        }
    }

    // A failed parse still owns the active prototype. The runtime loader
    // keeps it, including its diagnostic strings, until the error is ready.
    pub(super) fn compile_parts(
        bytes: &[u8],
        name: &[u8],
        native_calls: u16,
    ) -> (Proto, Option<SyntaxError>) {
        let mut parser = Parser {
            lex: LexState::new(bytes),
            token: Token::End,
            lookahead: None,
            last: 1,
            nesting: usize::from(native_calls),
            declarations: 0,
            fs: FuncState::main(name),
            locals: vec![],
            parents: vec![],
            spare_locals: vec![],
            spare_scopes: vec![],
        };
        let error = parser.mainfunc().err().map(|e| *e);
        (parser.fs.p, error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(source: &str) -> Proto {
        BinaryChunk::compile(source.as_bytes(), b"=syntax")
            .unwrap()
            .0
    }

    #[test]
    fn comparisons_keep_the_float_flag_after_a_failed_immediate_probe() {
        for (source, op, flag) in [
            ("return 1 < 65536.0", OP_GTI, 1),
            ("return 1 < 65536", OP_GTI, 0),
            ("local a;return a == (a and 1.0)", OP_EQ, 1),
            ("local a;return a == (a and 1.5)", OP_EQ, 0),
            ("local a;return a > (a or 1.0)", OP_LT, 1),
        ] {
            let p = parsed(source);
            let word = p.code.iter().find(|i| i.op() == op).unwrap();
            assert_eq!(word.c(), flag, "{source}");
        }
    }

    #[test]
    fn declaration_targets_keep_their_registers_across_initializers() {
        let p = parsed("local _ENV<const> = nil;global x=1");
        let set = p.code.iter().find(|i| i.op() == OP_SETFIELD).unwrap();
        assert_eq!((set.a(), set.c()), (0, 1));
        let p = parsed("return function(...args)function args:m()end end");
        let set = p.children[0]
            .code
            .iter()
            .find(|i| i.op() == OP_SETTABLE)
            .unwrap();
        assert_eq!((set.a(), set.b(), set.c()), (0, 1, 2));
    }

    #[test]
    fn parentheses_read_the_upvalue_before_evaluating_the_key() {
        for (table, before) in [("(up)", true), ("up", false)] {
            let p = parsed(&format!(
                "local up;return function(f)return {table}[f()] end"
            ));
            let code = &p.children[0].code;
            let pos = |op| code.iter().position(|i| i.op() == op).unwrap();
            assert_eq!(pos(OP_GETUPVAL) < pos(OP_CALL), before);
        }
    }

    #[test]
    fn goto_final_label_exits_the_parameter_scope() {
        let p = parsed("return function(a)local function f()return a end;goto L;::L::end");
        let code = &p.children[0].code;
        assert_eq!(
            (code[1].op(), code[1].a(), code[2].op()),
            (OP_CLOSE, 0, OP_JMP)
        );
    }

    #[test]
    fn single_varargs_relocate_but_open_returns_reserve_a_slot() {
        for text in ["x=...", "x=(...)", "x=1 and (...)"] {
            let src = format!("local x,y,z\n{text}");
            let p = BinaryChunk::compile(src.as_bytes(), b"=single").unwrap().0;
            assert_eq!(p.slots, 3);
            assert_eq!(p.code.len(), 4);
            let vararg = p.code[2];
            assert_eq!((vararg.op(), vararg.a(), vararg.c()), (OP_VARARG, 0, 2));
        }
        let p = BinaryChunk::compile(b"local x,y,z\nreturn ...", b"=open")
            .unwrap()
            .0;
        assert_eq!(p.slots, 4);
        let vararg = p.code[2];
        assert_eq!((vararg.op(), vararg.a(), vararg.c()), (OP_VARARG, 3, 0));
    }

    #[test]
    fn sibling_functions_keep_their_own_locals_and_capture_names() {
        let src = b"local shared
            local function first()
              local hidden
              return function() return shared, hidden end
            end
            local function second() return shared, hidden end";
        let root = BinaryChunk::compile(src, b"=siblings").unwrap().0;
        let first = &root.children[0].children[0].debug;
        let second = &root.children[1].debug;
        assert_eq!(first.names[0].as_deref(), Some(b"shared".as_slice()));
        assert_eq!(first.names[1].as_deref(), Some(b"hidden".as_slice()));
        assert_eq!(second.names[0].as_deref(), Some(b"shared".as_slice()));
        assert_eq!(second.names[1].as_deref(), Some(b"_ENV".as_slice()));
        assert!(second.locals.is_empty());
    }

    #[test]
    fn readonly_assignment_names_the_first_target_before_the_rhs() {
        let src = b"local function f(... extra)\nreturn function() extra, x =\n1, 2 end end";
        let err = BinaryChunk::compile(src, b"=test").unwrap_err();
        assert_eq!(
            err.to_string(),
            "2: attempt to assign to const variable 'extra'"
        );
        assert_eq!(
            err.source_message(b"=test"),
            b"test:2: attempt to assign to const variable 'extra'"
        );
    }

    #[test]
    fn nested_function_and_table_arguments_share_one_limit() {
        // Run the public entry point on a normal Rust test worker stack.
        let src = format!(
            "{}return {}1{}{}",
            "global function f() ".repeat(95),
            "f{".repeat(110),
            "}".repeat(110),
            " end".repeat(95)
        );
        let error = BinaryChunk::compile(src.as_bytes(), b"=nested").unwrap_err();
        assert_eq!(error.message, "C stack overflow");
    }
}
