use byteorder::{LittleEndian, ReadBytesExt, WriteBytesExt};
use std::io::{Read, Write};

use crate::{
    crc::crc32,
    error::{Result, SageError},
};

/// Fixed size of every block header in bytes (Section 6).
pub const BLOCK_HEADER_SIZE: usize = 24;

// Block Type IDs (Section 6)
pub const BLOCK_TYPE_METADATA: u32 = 0x00000001;
pub const BLOCK_TYPE_STEM_INDEX: u32 = 0x00000002;
pub const BLOCK_TYPE_GRID_INDEX: u32 = 0x00000003;
pub const BLOCK_TYPE_STEM_DATA: u32 = 0x00000004;
pub const BLOCK_TYPE_MIXDOWN: u32 = 0x00000005;

/// Common block header that precedes every block payload (Section 6).
#[derive(Debug, Clone)]
pub struct BlockHeader {
    pub block_type: u32,
    pub block_version: u32,
    /// Size of the block payload, excluding this 24-byte header.
    pub block_size: u64,
    pub crc32: u32,
}

impl BlockHeader {
    /// Create a block header, computing the CRC-32 from the payload.
    pub fn new(block_type: u32, block_version: u32, payload: &[u8]) -> Self {
        Self {
            block_type,
            block_version,
            block_size: payload.len() as u64,
            crc32: crc32(payload),
        }
    }

    pub fn write<W: Write>(&self, w: &mut W) -> std::io::Result<()> {
        w.write_u32::<LittleEndian>(self.block_type)?;
        w.write_u32::<LittleEndian>(self.block_version)?;
        w.write_u64::<LittleEndian>(self.block_size)?;
        w.write_u32::<LittleEndian>(self.crc32)?;
        w.write_u32::<LittleEndian>(0u32)?; // reserved
        Ok(())
    }

    pub fn read<R: Read>(r: &mut R) -> Result<Self> {
        let block_type = r.read_u32::<LittleEndian>()?;
        let block_version = r.read_u32::<LittleEndian>()?;
        let block_size = r.read_u64::<LittleEndian>()?;
        let crc32 = r.read_u32::<LittleEndian>()?;
        let _reserved = r.read_u32::<LittleEndian>()?;
        Ok(Self { block_type, block_version, block_size, crc32 })
    }

    pub fn verify_payload(&self, payload: &[u8]) -> Result<()> {
        let computed = crc32(payload);
        if computed != self.crc32 {
            return Err(SageError::BlockCrcMismatch { block_type: self.block_type });
        }
        Ok(())
    }
}

/// Write a complete block (header + payload) to `w`.
pub fn write_block<W: Write>(
    w: &mut W,
    block_type: u32,
    block_version: u32,
    payload: &[u8],
) -> Result<()> {
    let hdr = BlockHeader::new(block_type, block_version, payload);
    hdr.write(w)?;
    w.write_all(payload)?;
    Ok(())
}
