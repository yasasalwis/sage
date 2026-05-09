pub mod block;
pub mod crc;
pub mod decoder;
pub mod encoder;
pub mod error;
pub mod header;
pub mod types;
mod tests;

pub use decoder::SageDecoder;
pub use encoder::SageEncoder;
pub use error::{Result, SageError};
pub use types::{
    BeatEntry, Compression, GridIndex, SageMetadata, Section, Slice, StemDescriptor, StemSlices,
};
