use thiserror::Error;

pub type Result<T> = std::result::Result<T, StorefrontCoreError>;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum StorefrontCoreError {
    #[error("invalid user id: {0}")]
    InvalidUserId(String),
    #[error("invalid category: {0}")]
    InvalidCategory(String),
    #[error("invalid path: {0}")]
    InvalidPath(String),
}

