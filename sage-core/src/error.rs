use thiserror::Error;

#[derive(Debug, Error)]
pub enum SageError {
    #[error("invalid magic number, expected 'SAGE'")]
    InvalidMagic,

    #[error("unsupported major version: {0} (this implementation supports major=0)")]
    UnsupportedMajorVersion(u16),

    #[error("file CRC-64 mismatch: stored {stored:#018x}, computed {computed:#018x}")]
    FileCrcMismatch { stored: u64, computed: u64 },

    #[error("block CRC-32 mismatch on block type {block_type:#010x}")]
    BlockCrcMismatch { block_type: u32 },

    #[error("missing required block: {0}")]
    MissingBlock(&'static str),

    #[error("stem not found: id={0}")]
    StemNotFound(u32),

    #[error("unsupported compression: '{0}'")]
    UnsupportedCompression(String),

    #[error("invalid metadata: {0}")]
    InvalidMetadata(String),

    #[error("FLAC decode error: {0}")]
    FlacDecode(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, SageError>;
