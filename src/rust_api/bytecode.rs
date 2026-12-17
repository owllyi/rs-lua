//! Owned binary chunks. Only the copying loader is used here, so neither
//! input bytes nor the producing VM must outlive the loaded function.
use super::*;

/// Lua 5.5.1 bytecode from a trusted compiler. The bytes are independent of
/// VM state. Upvalue contents and Rust closure environments are not stored.
///
/// ```
/// use rs_lua::rust_api::{Lua, Result};
/// fn main() -> Result<()> {
///     let mut producer = Lua::new()?;
///     let f = producer.load("return (...) * 2")?;
///     let image = f.dump(&mut producer, true)?;
///     drop(producer);
///     let mut consumer = Lua::new()?;
///     let run = consumer.load_bytecode(&image)?;
///     drop(image);
///     assert_eq!(run.call::<i64>(&mut consumer, 21)?, 42);
///     Ok(())
/// }
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bytecode(Vec<u8>);

impl Bytecode {
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.0
    }

    /// Import a complete chunk produced outside this API. Rejects structural
    /// errors and trailing bytes. Decoding does not validate control flow.
    ///
    /// # Safety
    /// The caller must guarantee that the bytes are unmodified output of
    /// a trusted, compatible Lua 5.5.1 compiler and obey the VM's register,
    /// call-frame and instruction invariants. Do not use with untrusted input.
    pub unsafe fn from_trusted_bytes(bytes: Vec<u8>) -> Result<Self> {
        crate::BinaryChunk::decode(&bytes)
            .map_err(|e| Error::new(ErrorKind::Syntax, format!("invalid binary chunk: {e:?}")))?;
        Ok(Self(bytes))
    }
}

impl LuaFunction {
    /// Serialize a Lua function just like string.dump. Setting strip removes
    /// debug information. Rust callbacks and C functions cannot be dumped.
    pub fn dump(&self, vm: &mut impl AsContext, strip: bool) -> Result<Bytecode> {
        let mut cx = vm.context();
        let f = self.0.get(&cx)?;
        if f.lua_closure().is_none() {
            return Err(Error::conversion("cannot dump a non-Lua function"));
        }
        let image =
            crate::core::ldump::encode_live(cx.state_mut(), f, strip).ok_or_else(Error::memory)?;
        cx.state_mut().luaC_checkGC();
        Ok(Bytecode(image))
    }
}

impl Lua {
    /// Load an owned binary chunk into this VM with a fresh environment.
    pub fn load_bytecode(&mut self, chunk: &Bytecode) -> Result<LuaFunction> {
        self.context().load_bytecode(chunk)
    }
}

impl Context<'_> {
    pub fn load_bytecode(&mut self, chunk: &Bytecode) -> Result<LuaFunction> {
        self.load_mode("=rust", chunk.as_bytes(), c"b")
    }
}
