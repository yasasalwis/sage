use byteorder::{LittleEndian, ReadBytesExt, WriteBytesExt};
use std::io::{Read, Write};

use crate::error::{Result, SageError};

/// ASCII magic bytes at offset 0.
pub const MAGIC: &[u8; 4] = b"SAGE";

/// Fixed size of the file header in bytes.
pub const HEADER_SIZE: usize = 64;

/// File Header (Section 5). Always 64 bytes at offset 0.
#[derive(Debug, Clone)]
pub struct FileHeader {
    pub major_version: u16,
    pub minor_version: u16,
    pub metadata_offset: u64,
    pub stem_index_offset: u64,
    pub grid_index_offset: u64,
    /// 0 if no Mixdown Block is present.
    pub mixdown_offset: u64,
    pub stem_count: u32,
    pub file_size: u64,
    pub crc64: u64,
}

impl FileHeader {
    pub fn new(
        metadata_offset: u64,
        stem_index_offset: u64,
        grid_index_offset: u64,
        mixdown_offset: u64,
        stem_count: u32,
        file_size: u64,
        crc64: u64,
    ) -> Self {
        Self {
            major_version: 0,
            minor_version: 1,
            metadata_offset,
            stem_index_offset,
            grid_index_offset,
            mixdown_offset,
            stem_count,
            file_size,
            crc64,
        }
    }

    pub fn write<W: Write>(&self, w: &mut W) -> std::io::Result<()> {
        w.write_all(MAGIC)?;
        w.write_u16::<LittleEndian>(self.major_version)?;
        w.write_u16::<LittleEndian>(self.minor_version)?;
        w.write_u64::<LittleEndian>(self.metadata_offset)?;
        w.write_u64::<LittleEndian>(self.stem_index_offset)?;
        w.write_u64::<LittleEndian>(self.grid_index_offset)?;
        w.write_u64::<LittleEndian>(self.mixdown_offset)?;
        w.write_u32::<LittleEndian>(self.stem_count)?;
        w.write_u32::<LittleEndian>(0u32)?; // reserved
        w.write_u64::<LittleEndian>(self.file_size)?;
        w.write_u64::<LittleEndian>(self.crc64)?;
        Ok(())
    }

    pub fn read<R: Read>(r: &mut R) -> Result<Self> {
        let mut magic = [0u8; 4];
        r.read_exact(&mut magic)?;
        if &magic != MAGIC {
            return Err(SageError::InvalidMagic);
        }

        let major_version = r.read_u16::<LittleEndian>()?;
        if major_version > 0 {
            return Err(SageError::UnsupportedMajorVersion(major_version));
        }

        let minor_version = r.read_u16::<LittleEndian>()?;
        let metadata_offset = r.read_u64::<LittleEndian>()?;
        let stem_index_offset = r.read_u64::<LittleEndian>()?;
        let grid_index_offset = r.read_u64::<LittleEndian>()?;
        let mixdown_offset = r.read_u64::<LittleEndian>()?;
        let stem_count = r.read_u32::<LittleEndian>()?;
        let _reserved = r.read_u32::<LittleEndian>()?;
        let file_size = r.read_u64::<LittleEndian>()?;
        let crc64 = r.read_u64::<LittleEndian>()?;

        Ok(Self {
            major_version,
            minor_version,
            metadata_offset,
            stem_index_offset,
            grid_index_offset,
            mixdown_offset,
            stem_count,
            file_size,
            crc64,
        })
    }
}
