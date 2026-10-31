//! One error type for the whole tool; each kind maps to a fixed exit code.
use std::fmt;

#[derive(Debug)]
pub enum KbError {
    NotFound(String),
    Stale { current: String },
    Denied(String),
    Bad(String),
    Sql(rusqlite::Error),
    Io(std::io::Error),
}

pub type Result<T> = std::result::Result<T, KbError>;

impl KbError {
    pub fn exit_code(&self) -> i32 {
        match self {
            KbError::NotFound(_) => 3,
            KbError::Stale { .. } => 4,
            KbError::Denied(_) => 5,
            KbError::Bad(_) => 2,
            KbError::Sql(_) | KbError::Io(_) => 1,
        }
    }
}

impl fmt::Display for KbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KbError::NotFound(what) => write!(f, "not found: {what}"),
            KbError::Stale { current } => write!(
                f,
                "stale: section changed since you read it (now updated_at={current}); re-read with `kb get`, merge, retry with --if-updated {current}"
            ),
            KbError::Denied(why) => write!(f, "denied: {why}"),
            KbError::Bad(why) => write!(f, "{why}"),
            KbError::Sql(e) => write!(f, "store error: {e}"),
            KbError::Io(e) => write!(f, "io error: {e}"),
        }
    }
}

impl From<rusqlite::Error> for KbError {
    fn from(e: rusqlite::Error) -> Self {
        KbError::Sql(e)
    }
}

impl From<std::io::Error> for KbError {
    fn from(e: std::io::Error) -> Self {
        KbError::Io(e)
    }
}
