use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("database: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("database migration: {0}")]
    Migration(#[from] rusqlite_migration::Error),
    #[error("secret storage: {0}")]
    Secret(String),
    #[error("network: {0}")]
    Network(String),
    /// A value the user can fix; the message is shown as is.
    #[error("{0}")]
    Invalid(String),
    #[error("{0} not found")]
    NotFound(&'static str),
    #[error("{0} is not built yet (stub)")]
    NotBuilt(&'static str),
}

pub type Result<T> = std::result::Result<T, CoreError>;
