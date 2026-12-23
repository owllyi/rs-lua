use super::lfunc::{ChunkError, Proto};
use crate::core::string_view;
use crate::defs::{lobject::TValue, lopcodes::*};

/// Legacy selectors retained for source compatibility. All use luaV_execute.
#[derive(Debug, Clone, Copy)]
pub enum Dispatch {
    Compact,
    Decoded,
    Predict,
    DecodedPredict,
    CachedLoop,
}

impl Proto {
    /// Execute one integer result. No general lua_load contract is implied.
    pub fn execute_integer(&self) -> Result<i64, ChunkError> {
        self.execute_with(Dispatch::Compact)
    }
    pub fn execute_with(&self, mode: Dispatch) -> Result<i64, ChunkError> {
        let _ = mode;
        offline::execute(self, None)
    }
    pub fn trace_integer(
        &self,
        hook: impl FnMut(usize, u32, Option<i64>),
    ) -> Result<i64, ChunkError> {
        self.trace_with(Dispatch::Compact, hook)
    }
    /// Count hooks start after VARARGPREP.
    pub fn trace_with(
        &self,
        mode: Dispatch,
        hook: impl FnMut(usize, u32, Option<i64>),
    ) -> Result<i64, ChunkError> {
        let _ = mode;
        let mut hook = hook;
        offline::execute(self, Some(&mut hook))
    }
}

mod offline;

pub(crate) mod runtime;
pub(super) mod validate;
