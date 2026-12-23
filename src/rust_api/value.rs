use super::*;
use crate::core::string_view;

/// Binary Lua string, distinct from a UTF-8 String or a Lua array of bytes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LuaBytes(pub Vec<u8>);
impl AsRef<[u8]> for LuaBytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}
impl From<Vec<u8>> for LuaBytes {
    fn from(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }
}

#[derive(Clone, Debug)]
pub enum Value {
    Nil,
    Boolean(bool),
    Integer(i64),
    Number(f64),
    String(LuaBytes),
    Table(LuaTable),
    Function(LuaFunction),
    Thread(LuaThread),
    UserData(LuaUserData),
    LightUserData(LightUserData),
}
impl Value {
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Nil => "nil",
            Self::Boolean(_) => "boolean",
            Self::Integer(_) => "integer",
            Self::Number(_) => "number",
            Self::String(_) => "string",
            Self::Table(_) => "table",
            Self::Function(_) => "function",
            Self::Thread(_) => "thread",
            Self::UserData(_) => "userdata",
            Self::LightUserData(_) => "light userdata",
        }
    }
    fn mismatch(&self, expected: &str) -> Error {
        Error::conversion(format!("expected {expected}, got {}", self.type_name()))
    }
}

impl Context<'_> {
    pub(super) fn capture(&self, v: TValue) -> Value {
        match v.tt & 15 {
            LUA_TNIL => Value::Nil,
            LUA_TBOOLEAN => Value::Boolean(v.truth()),
            LUA_TNUMBER => match v.as_integer() {
                Some(i) => Value::Integer(i),
                None => Value::Number(v.as_float().expect("number variant")),
            },
            LUA_TSTRING => {
                // SAFETY: all callers copy a live string before any VM operation.
                let bytes = unsafe { string_view(v.string().unwrap()).as_bytes() };
                Value::String(LuaBytes(bytes.to_owned()))
            }
            LUA_TTABLE => Value::Table(LuaTable(self.roots().pin(v))),
            LUA_TFUNCTION => Value::Function(LuaFunction(self.roots().pin(v))),
            LUA_TTHREAD => Value::Thread(LuaThread(self.roots().pin(v))),
            LUA_TUSERDATA => Value::UserData(LuaUserData(self.roots().pin(v))),
            LUA_TLIGHTUSERDATA => Value::LightUserData(LightUserData(self.roots().pin(v))),
            _ => unreachable!("internal value on public stack"),
        }
    }
    fn push_reserved_bytes(&mut self, bytes: &[u8]) -> Result<()> {
        let s = self.state_mut();
        let value = s.api_string(bytes).ok_or_else(Error::memory)?;
        s.push(value);
        s.luaC_checkGC();
        Ok(())
    }
    pub(super) fn push_value(&mut self, value: Value) -> Result<()> {
        self.reserve(1)?;
        let raw = match value {
            Value::Nil => TValue::NIL,
            Value::Boolean(b) => TValue::boolean(b),
            Value::Integer(i) => TValue::integer(i),
            Value::Number(n) => TValue::float(n),
            Value::String(bytes) => return self.push_reserved_bytes(&bytes.0),
            Value::Table(t) => t.0.get(self)?,
            Value::Function(f) => f.0.get(self)?,
            Value::Thread(t) => t.0.get(self)?,
            Value::UserData(u) => u.0.get(self)?,
            Value::LightUserData(p) => p.0.get(self)?,
        };
        self.state_mut().push(raw);
        Ok(())
    }
    #[inline]
    pub(super) fn push(&mut self, value: impl IntoLua) -> Result<()> {
        // Keys, field values and constants occupy exactly one slot. A
        // custom writer must not be able to change the operand layout.
        let start = self.state().top_index();
        value.write_one(&mut Results::new(self.context()))?;
        if self.state().top_index() != start + 1 {
            return Err(Error::conversion("expected exactly one Lua value"));
        }
        Ok(())
    }
    pub(super) fn write(&mut self, values: impl IntoLuaMulti) -> Result<usize> {
        let start = self.state().top_index();
        values.write(&mut Results { cx: self.context() })?;
        Ok(self.state().top_index() - start)
    }
    pub(super) fn read<T: FromLuaMulti>(&mut self, start: usize) -> Result<T> {
        self.read_with(start, T::read)
    }
    #[inline]
    pub(super) fn read_with<R>(
        &mut self,
        start: usize,
        read: impl FnOnce(&mut Arguments<'_>) -> Result<R>,
    ) -> Result<R> {
        let end = self.state().top_index();
        read(&mut Arguments {
            cx: self.context(),
            start,
            end,
            next: 0,
        })
    }
}

/// Conversion of one Rust value to exactly one Lua value.
pub trait IntoLua {
    fn into_lua(self, cx: &mut Context<'_>) -> Result<Value>;

    // Standard types can directly append a value without constructing an
    // intermediate enum. Custom conversions need only implement into_lua.
    #[doc(hidden)]
    fn write_one(self, out: &mut Results<'_>) -> Result<()>
    where
        Self: Sized,
    {
        let value = self.into_lua(&mut out.cx.context())?;
        out.cx.push_value(value)
    }
}
/// Conversion of exactly one Lua value. Numeric strings are never coerced.
pub trait FromLua: Sized {
    fn from_lua(value: Value, cx: &mut Context<'_>) -> Result<Self>;

    #[doc(hidden)]
    fn read_one(args: &mut Arguments<'_>, index: usize) -> Result<Self> {
        let value = args.cx.capture(args.slot(index)?);
        Self::from_lua(value, &mut args.cx.context())
    }
}
impl IntoLua for Value {
    fn into_lua(self, _: &mut Context<'_>) -> Result<Value> {
        Ok(self)
    }
}
impl FromLua for Value {
    fn from_lua(value: Value, _: &mut Context<'_>) -> Result<Self> {
        Ok(value)
    }
}
macro_rules! variants {
    ($($t:ty => $variant:ident,$expected:literal);* $(;)?) => {$(
        impl IntoLua for $t {
            fn into_lua(self,_:&mut Context<'_>)->Result<Value>{Ok(Value::$variant(self))}
        }
        impl IntoLua for &$t {
            fn into_lua(self,_:&mut Context<'_>)->Result<Value>{Ok(Value::$variant(self.clone()))}
        }
        impl FromLua for $t {
            fn from_lua(value:Value,_:&mut Context<'_>)->Result<Self> {
                if let Value::$variant(v)=value { Ok(v) } else { Err(value.mismatch($expected)) }
            }
        }
    )*}
}
variants! {
    LuaBytes=>String,"string"; LuaTable=>Table,"table";
    LuaFunction=>Function,"function"; LuaThread=>Thread,"thread";
    LuaUserData=>UserData,"userdata"; LightUserData=>LightUserData,"light userdata";
}
impl IntoLua for bool {
    fn into_lua(self, _: &mut Context<'_>) -> Result<Value> {
        Ok(Value::Boolean(self))
    }
    #[inline]
    fn write_one(self, out: &mut Results<'_>) -> Result<()> {
        out.push_boolean(self)
    }
}
impl IntoLua for &bool {
    fn into_lua(self, _: &mut Context<'_>) -> Result<Value> {
        Ok(Value::Boolean(*self))
    }
}
impl FromLua for bool {
    fn from_lua(value: Value, _: &mut Context<'_>) -> Result<Self> {
        if let Value::Boolean(b) = value {
            Ok(b)
        } else {
            Err(value.mismatch("boolean"))
        }
    }
    #[inline]
    fn read_one(args: &mut Arguments<'_>, index: usize) -> Result<Self> {
        let slot = args.slot(index)?;
        if slot.tt & 15 == LUA_TBOOLEAN {
            Ok(slot.truth())
        } else {
            Err(args.wrong_type(slot, "boolean"))
        }
    }
}
impl IntoLua for &Value {
    fn into_lua(self, _: &mut Context<'_>) -> Result<Value> {
        Ok(self.clone())
    }
}
impl IntoLua for String {
    fn into_lua(self, _: &mut Context<'_>) -> Result<Value> {
        Ok(Value::String(LuaBytes(self.into_bytes())))
    }
}
impl IntoLua for &str {
    fn into_lua(self, _: &mut Context<'_>) -> Result<Value> {
        Ok(Value::String(LuaBytes(self.as_bytes().to_owned())))
    }
    #[inline]
    fn write_one(self, out: &mut Results<'_>) -> Result<()> {
        out.push_bytes(self.as_bytes())
    }
}
impl IntoLua for &String {
    fn into_lua(self, cx: &mut Context<'_>) -> Result<Value> {
        self.as_str().into_lua(cx)
    }
    #[inline]
    fn write_one(self, out: &mut Results<'_>) -> Result<()> {
        out.push_bytes(self.as_bytes())
    }
}
impl FromLua for String {
    fn from_lua(value: Value, cx: &mut Context<'_>) -> Result<Self> {
        String::from_utf8(LuaBytes::from_lua(value, cx)?.0)
            .map_err(|_| Error::conversion("expected a UTF-8 string"))
    }
}
impl IntoLua for f64 {
    fn into_lua(self, _: &mut Context<'_>) -> Result<Value> {
        Ok(Value::Number(self))
    }
    #[inline]
    fn write_one(self, out: &mut Results<'_>) -> Result<()> {
        out.push_number(self)
    }
}
impl FromLua for f64 {
    fn from_lua(value: Value, _: &mut Context<'_>) -> Result<Self> {
        match value {
            Value::Integer(i) => Ok(i as f64),
            Value::Number(n) => Ok(n),
            other => Err(other.mismatch("number")),
        }
    }
    #[inline]
    fn read_one(args: &mut Arguments<'_>, index: usize) -> Result<Self> {
        let slot = args.slot(index)?;
        slot.number().ok_or_else(|| args.wrong_type(slot, "number"))
    }
}
impl IntoLua for i64 {
    fn into_lua(self, _: &mut Context<'_>) -> Result<Value> {
        Ok(Value::Integer(self))
    }
    #[inline]
    fn write_one(self, out: &mut Results<'_>) -> Result<()> {
        out.push_integer(self)
    }
}
impl FromLua for i64 {
    fn from_lua(value: Value, _: &mut Context<'_>) -> Result<Self> {
        match value {
            Value::Integer(n) => Ok(n),
            Value::Number(f) => crate::core::lobject::exact_integer(f).ok_or_else(|| {
                Error::conversion("expected integer, got fractional or out-of-range number")
            }),
            other => Err(other.mismatch("integer")),
        }
    }
    #[inline]
    fn read_one(args: &mut Arguments<'_>, index: usize) -> Result<Self> {
        let slot = args.slot(index)?;
        if let Some(n) = slot.as_integer() {
            return Ok(n);
        }
        if let Some(n) = slot.as_float() {
            return crate::core::lobject::exact_integer(n).ok_or_else(|| {
                Error::conversion("expected integer, got fractional or out-of-range number")
            });
        }
        Err(args.wrong_type(slot, "integer"))
    }
}

macro_rules! integers {
    ($($t:ty),*)=>{$(
        impl IntoLua for $t {
            #[inline]
            fn write_one(self,out:&mut Results<'_>)->Result<()> {
                out.push_integer(i64::try_from(self).map_err(|_|Error::conversion("value outside Lua integer range"))?)
            }
            fn into_lua(self,_:&mut Context<'_>)->Result<Value>{
                i64::try_from(self).map(Value::Integer).map_err(|_| Error::conversion("value outside Lua integer range"))
            }
        }
        impl FromLua for $t {
            #[inline]
            fn read_one(args:&mut Arguments<'_>,index:usize)->Result<Self> {
                Self::try_from(i64::read_one(args,index)?).map_err(|_| Error::conversion(concat!("value outside ",stringify!($t)," range")))
            }
            fn from_lua(value:Value,cx:&mut Context<'_>)->Result<Self>{
                Self::try_from(i64::from_lua(value,cx)?).map_err(|_| Error::conversion(concat!("value outside ",stringify!($t)," range")))
            }
        }
    )*}
}
integers!(u8, u16, u32, u64, usize, i8, i16, i32, isize, i128, u128);
impl<T: IntoLua> IntoLua for Option<T> {
    fn into_lua(self, cx: &mut Context<'_>) -> Result<Value> {
        match self {
            Some(v) => v.into_lua(cx),
            None => Ok(Value::Nil),
        }
    }
}
impl<T: FromLua> FromLua for Option<T> {
    fn from_lua(value: Value, cx: &mut Context<'_>) -> Result<Self> {
        match value {
            Value::Nil => Ok(None),
            other => T::from_lua(other, cx).map(Some),
        }
    }
}

/// Dynamically sized arguments or results. In contrast, Vec<T> is one table.
#[derive(Debug, Clone, Default)]
pub struct MultiValue(pub Vec<Value>);

/// Read-only, one-based view of a fixed set of arguments or results.
/// Indices are resolved on every access, even after Lua has resized its stack.
pub struct Arguments<'a> {
    cx: Context<'a>,
    start: usize,
    end: usize,
    next: usize,
}
impl Arguments<'_> {
    #[inline]
    pub fn len(&self) -> usize {
        self.end - self.start
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    #[inline]
    fn slot(&self, index: usize) -> Result<TValue> {
        if index == 0 {
            return Err(Error::conversion("argument indices start at one"));
        }
        if index > self.len() {
            return Ok(TValue::NIL);
        }
        Ok(self.cx.state().slot(self.start + index - 1))
    }

    /// Inspect immutable string bytes without allocating an owned copy.
    /// The view cannot escape the closure and remains rooted during reentry.
    ///
    /// ```compile_fail
    /// fn escape(args: &rs_lua::rust_api::Arguments<'_>) -> &'static [u8] {
    ///     args.with_bytes(1, |bytes| bytes).unwrap()
    /// }
    /// ```
    pub fn with_bytes<R>(&self, index: usize, read: impl FnOnce(&[u8]) -> R) -> Result<R> {
        let v = self.slot(index)?;
        let p = v
            .string()
            .ok_or_else(|| Error::conversion(format!("argument #{index}: expected string")))?;
        let roots = self.cx.roots().clone();
        Ok(roots.scoped(v, || {
            // SAFETY: Lua strings are immutable and nonmoving. The scoped
            // root survives any reentry, even a debug edit of the source slot.
            read(unsafe { string_view(p).as_bytes() })
        }))
    }
    /// Compare identity without allocating another persistent table handle.
    #[inline]
    pub fn same_table(&self, index: usize, table: &LuaTable) -> Result<bool> {
        Ok(self.slot(index)?.raw_equal(table.0.get(&self.cx)?))
    }
    #[inline]
    pub fn is_table(&self, index: usize) -> Result<bool> {
        Ok(self.slot(index)?.table().is_some())
    }
    #[cold]
    fn wrong_type(&self, slot: TValue, expected: &str) -> Error {
        // A mismatched value may be a very large string or a table. Report
        // its type without copying the payload or allocating a new root.
        let actual = match slot.tt & 15 {
            LUA_TLIGHTUSERDATA => "light userdata",
            LUA_TNUMBER if slot.as_integer().is_some() => "integer",
            tag => crate::core::lapi::type_name(i32::from(tag))
                .to_str()
                .unwrap(),
        };
        Error::conversion(format!("expected {expected}, got {actual}"))
    }

    /// Read a checked integer. Numeric strings and fractional numbers fail.
    #[inline]
    pub fn integer(&mut self, index: usize) -> Result<i64> {
        self.get(index)
    }
    /// Read an integer or a floating-point value as a Lua number.
    #[inline]
    pub fn number(&mut self, index: usize) -> Result<f64> {
        self.get(index)
    }
    /// Read a boolean without making a Lua truthiness conversion.
    #[inline]
    pub fn boolean(&mut self, index: usize) -> Result<bool> {
        self.get(index)
    }
    #[inline]
    pub fn get<T: FromLua>(&mut self, index: usize) -> Result<T> {
        T::read_one(self, index).map_err(|e| e.context(format_args!("argument #{index}")))
    }
    #[inline]
    pub fn next_arg<T: FromLua>(&mut self) -> Result<T> {
        self.next += 1;
        self.get(self.next)
    }
}
/// Append-only result writer. No slot address or Lua borrow can escape.
pub struct Results<'a> {
    cx: Context<'a>,
}
impl Results<'_> {
    /// Append bytes as a Lua string without constructing a Rust Vec first.
    #[inline]
    pub fn push_bytes(&mut self, bytes: &[u8]) -> Result<()> {
        self.cx.reserve(1)?;
        self.cx.push_reserved_bytes(bytes)
    }

    /// Append the exact value in a source slot on this Lua thread. A
    /// missing argument produces nil, matching get::<Option<_>>.
    pub fn push_argument(&mut self, args: &Arguments<'_>, index: usize) -> Result<()> {
        if self.cx.ptr != args.cx.ptr {
            return Err(Error::new(
                ErrorKind::ForeignVm,
                "argument belongs to another Lua thread",
            ));
        }
        self.cx.reserve(1)?;
        let value = args.slot(index)?;
        self.cx.state_mut().push(value);
        Ok(())
    }
    #[inline]
    pub(super) fn new(cx: Context<'_>) -> Results<'_> {
        Results { cx }
    }
    #[inline]
    fn append(&mut self, value: TValue) -> Result<()> {
        self.cx.reserve(1)?;
        self.cx.state_mut().push(value);
        Ok(())
    }
    #[inline]
    pub fn push_integer(&mut self, value: i64) -> Result<()> {
        self.append(TValue::integer(value))
    }
    #[inline]
    pub fn push_number(&mut self, value: f64) -> Result<()> {
        self.append(TValue::float(value))
    }
    #[inline]
    pub fn push_boolean(&mut self, value: bool) -> Result<()> {
        self.append(TValue::boolean(value))
    }
    #[inline]
    pub fn push(&mut self, value: impl IntoLua) -> Result<()> {
        value.write_one(self)
    }
}

pub trait IntoLuaMulti {
    fn write(self, out: &mut Results<'_>) -> Result<()>;
}
pub trait FromLuaMulti: Sized {
    fn read(args: &mut Arguments<'_>) -> Result<Self>;
}
impl<T: IntoLua> IntoLuaMulti for T {
    fn write(self, out: &mut Results<'_>) -> Result<()> {
        out.push(self)
    }
}
impl<T: FromLua> FromLuaMulti for T {
    fn read(args: &mut Arguments<'_>) -> Result<Self> {
        args.next_arg()
    }
}
impl IntoLuaMulti for () {
    fn write(self, _: &mut Results<'_>) -> Result<()> {
        Ok(())
    }
}
impl FromLuaMulti for () {
    fn read(_: &mut Arguments<'_>) -> Result<Self> {
        Ok(())
    }
}
impl<T: IntoLuaMulti, E: Into<Error>> IntoLuaMulti for std::result::Result<T, E> {
    fn write(self, out: &mut Results<'_>) -> Result<()> {
        self.map_err(Into::into)?.write(out)
    }
}
impl IntoLuaMulti for MultiValue {
    fn write(self, out: &mut Results<'_>) -> Result<()> {
        for v in self.0 {
            out.push(v)?
        }
        Ok(())
    }
}
impl FromLuaMulti for MultiValue {
    fn read(args: &mut Arguments<'_>) -> Result<Self> {
        (0..args.len().saturating_sub(args.next))
            .map(|_| args.next_arg())
            .collect::<Result<_>>()
            .map(Self)
    }
}
macro_rules! tuples {
    ($a:ident $(,$b:ident)*)=>{
        impl<$a:IntoLua,$($b:IntoLua),*> IntoLuaMulti for ($a,$($b,)*) {
            fn write(self,out:&mut Results<'_>)->Result<()> {
                let ($a,$($b,)*)=self;
                out.push($a)?;
                $(out.push($b)?;)*
                Ok(())
            }
        }
        impl<$a:FromLua,$($b:FromLua),*> FromLuaMulti for ($a,$($b,)*) {
            fn read(args:&mut Arguments<'_>)->Result<Self>{
                Ok((args.next_arg::<$a>()?,$(args.next_arg::<$b>()?,)*))
            }
        }
        tuples!($($b),*);
    };
    ()=>{};
}
tuples!(A, B, C, D, E, F, G, H, I, J, K, L);

impl Context<'_> {
    pub(super) fn raw_callback(
        &mut self,
        start: usize,
        callback: impl FnOnce(&mut Arguments<'_>, &mut Results<'_>) -> Result<()>,
    ) -> Result<usize> {
        let end = self.state().top_index();
        // Neither view contains a borrowed slot or reference to the VM.
        // The reader has a fixed upper bound and the writer only appends.
        let mut input = Arguments {
            cx: Context {
                ptr: self.ptr,
                path: self.path,
                borrow: PhantomData,
            },
            start,
            end,
            next: 0,
        };
        let mut output = Results { cx: self.context() };
        callback(&mut input, &mut output)?;
        Ok(self.state().top_index() - end)
    }
}
impl AsContext for Arguments<'_> {
    fn context(&mut self) -> Context<'_> {
        self.cx.context()
    }
}
