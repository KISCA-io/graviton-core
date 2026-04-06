use thiserror::Error;

/// Unified error type for all Graviton crates.
#[derive(Error, Debug)]
pub enum GvError {
    #[error("Channel error: {0}")]
    Channel(String),

    #[error("Routing error: {0}")]
    Routing(String),

    #[error("Simulation error: {0}")]
    Simulation(String),

    #[error("Intent error: {0}")]
    Intent(String),

    #[error("Builder error: {0}")]
    Builder(String),

    #[error("Config error: {0}")]
    Config(String),

    #[error("Timeout: {0}")]
    Timeout(String),

    #[error("SpectralFlow error: {0}")]
    SpectralFlow(#[from] sf_core::error::SfError),

    #[error("HTTP error: {0}")]
    Http(String),

    #[error("Serialization error: {0}")]
    Serialization(String),
}

/// Convenience alias used throughout Graviton crates.
pub type GvResult<T> = Result<T, GvError>;
