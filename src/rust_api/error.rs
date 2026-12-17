use super::Value;
use std::fmt;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    Syntax,
    Runtime,
    Memory,
    Stack,
    Conversion,
    ForeignVm,
    Expired,
    Duplicate,
    Busy,
    Closed,
    Panic,
    MissingLibrary,
}

/// Lua failures preserve the actual thrown object in addition to a diagnostic.
#[derive(Debug, Clone)]
pub struct Error {
    kind: ErrorKind,
    message: String,
    pub(super) object: Option<Box<Value>>,
}
impl Error {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            object: None,
        }
    }
    pub fn runtime(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Runtime, message)
    }
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }
    pub fn message(&self) -> &str {
        &self.message
    }
    pub fn object(&self) -> Option<&Value> {
        self.object.as_deref()
    }
    pub fn into_object(self) -> Option<Value> {
        self.object.map(|v| *v)
    }
    pub(super) fn with_object(mut self, object: Value) -> Self {
        self.object = Some(Box::new(object));
        self
    }
    pub(super) fn memory() -> Self {
        Self::new(ErrorKind::Memory, "not enough memory")
    }
    pub(super) fn conversion(msg: impl Into<String>) -> Self {
        Self::new(ErrorKind::Conversion, msg)
    }
    pub(super) fn context(mut self, context: impl fmt::Display) -> Self {
        self.message = format!("{context}: {}", self.message);
        self
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for Error {}
impl From<String> for Error {
    fn from(message: String) -> Self {
        Self::runtime(message)
    }
}
impl From<&str> for Error {
    fn from(message: &str) -> Self {
        Self::runtime(message)
    }
}
impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::runtime(error.to_string())
    }
}
