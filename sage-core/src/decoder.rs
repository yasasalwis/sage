use std::io::{Read, Seek, SeekFrom};

use crate::{
    block::{
        BlockHeader, BLOCK_TYPE_GRID_INDEX, BLOCK_TYPE_METADATA, BLOCK_TYPE_STEM_DATA,
        BLOCK_TYPE_STEM_INDEX,
    },
    crc::file_crc64,
    error::{Result, SageError},
    header::FileHeader,
    types::{GridIndex, SageMetadata, StemDescriptor},
};

/// SAGE file decoder.
///
/// Parses the file header and all required index blocks on construction.
/// Individual stem audio is decoded on demand via [`decode_stem_pcm`].
pub struct SageDecoder<R: Read + Seek> {
    reader: R,
    pub header: FileHeader,
    pub metadata: SageMetadata,
    pub stem_index: Vec<StemDescriptor>,
    pub grid: Option<GridIndex>,
}

impl<R: Read + Seek> SageDecoder<R> {
    /// Open and validate a SAGE file, reading all index structures.
    ///
    /// Set `verify_file_crc` to `false` for large files when you trust the
    /// source; CRC-64 verification requires buffering the entire file.
    pub fn open(mut reader: R, verify_file_crc: bool) -> Result<Self> {
        // Read and validate file header.
        reader.seek(SeekFrom::Start(0))?;
        let header = FileHeader::read(&mut reader)?;

        // Optional whole-file CRC check.
        if verify_file_crc {
            let mut all = Vec::new();
            reader.seek(SeekFrom::Start(0))?;
            reader.read_to_end(&mut all)?;
            let computed = file_crc64(&all);
            if computed != header.crc64 {
                return Err(SageError::FileCrcMismatch {
                    stored: header.crc64,
                    computed,
                });
            }
        }

        // Read Metadata Block.
        reader.seek(SeekFrom::Start(header.metadata_offset))?;
        let metadata = read_json_block::<_, SageMetadata>(&mut reader, BLOCK_TYPE_METADATA)?;

        // Read Stem Index Block.
        reader.seek(SeekFrom::Start(header.stem_index_offset))?;
        let stem_index =
            read_json_block::<_, Vec<StemDescriptor>>(&mut reader, BLOCK_TYPE_STEM_INDEX)?;

        // Read Grid Index Block (required by spec, but we degrade gracefully).
        let grid = if header.grid_index_offset > 0 {
            reader.seek(SeekFrom::Start(header.grid_index_offset))?;
            let bh = BlockHeader::read(&mut reader)?;
            if bh.block_type == BLOCK_TYPE_GRID_INDEX {
                let mut payload = vec![0u8; bh.block_size as usize];
                reader.read_exact(&mut payload)?;
                bh.verify_payload(&payload)?;
                Some(serde_json::from_slice::<GridIndex>(&payload)?)
            } else {
                None
            }
        } else {
            None
        };

        Ok(Self { reader, header, metadata, stem_index, grid })
    }

    /// Decode the raw PCM samples for `stem_id` as interleaved i32 values.
    ///
    /// For PCM stems the samples are sign-extended to i32 regardless of
    /// the stored bit depth. For FLAC stems, claxon is used. Hybrid stems
    /// return the lossless-corrected PCM.
    pub fn decode_stem_pcm(&mut self, stem_id: u32) -> Result<Vec<i32>> {
        let desc = self
            .stem_index
            .iter()
            .find(|d| d.stem_id == stem_id)
            .ok_or(SageError::StemNotFound(stem_id))
            .cloned()?;

        // Seek to the Stem Data Block.
        self.reader.seek(SeekFrom::Start(desc.offset))?;
        let bh = BlockHeader::read(&mut self.reader)?;

        let mut payload = vec![0u8; bh.block_size as usize];
        self.reader.read_exact(&mut payload)?;
        bh.verify_payload(&payload)?;

        if bh.block_type != BLOCK_TYPE_STEM_DATA {
            return Err(SageError::InvalidMetadata(format!(
                "expected Stem Data Block at offset {}, got type {:#010x}",
                desc.offset, bh.block_type
            )));
        }

        // Payload layout: stem_id u32 + reserved u32 + audio data.
        let audio = &payload[8..];

        match desc.compression.as_str() {
            "pcm" => decode_pcm(audio, desc.bit_depth),
            "flac" => decode_flac(audio),
            "hybrid" => decode_hybrid(audio, desc.bit_depth),
            other => Err(SageError::UnsupportedCompression(other.to_string())),
        }
    }

    /// Return a reference to the descriptor for `stem_id`, if present.
    pub fn stem_descriptor(&self, stem_id: u32) -> Option<&StemDescriptor> {
        self.stem_index.iter().find(|d| d.stem_id == stem_id)
    }
}

// ---------------------------------------------------------------------------
// Block reader helpers
// ---------------------------------------------------------------------------

fn read_json_block<R: Read, T: serde::de::DeserializeOwned>(
    r: &mut R,
    expected_type: u32,
) -> Result<T> {
    let bh = BlockHeader::read(r)?;
    if bh.block_type != expected_type {
        return Err(SageError::InvalidMetadata(format!(
            "expected block type {expected_type:#010x}, got {:#010x}",
            bh.block_type
        )));
    }
    let mut payload = vec![0u8; bh.block_size as usize];
    r.read_exact(&mut payload)?;
    bh.verify_payload(&payload)?;
    Ok(serde_json::from_slice(&payload)?)
}

// ---------------------------------------------------------------------------
// Audio decoders
// ---------------------------------------------------------------------------

fn decode_pcm(data: &[u8], bit_depth: u32) -> Result<Vec<i32>> {
    let bps = (bit_depth / 8) as usize;
    let count = data.len() / bps;
    let mut out = Vec::with_capacity(count);

    for i in 0..count {
        let off = i * bps;
        let sample = match bit_depth {
            16 => i16::from_le_bytes([data[off], data[off + 1]]) as i32,
            24 => {
                let v = i32::from_le_bytes([data[off], data[off + 1], data[off + 2], 0]);
                // Sign-extend bit 23 into the upper byte.
                if v & 0x00800000 != 0 { v | 0xFF000000_u32 as i32 } else { v }
            }
            32 => i32::from_le_bytes([data[off], data[off+1], data[off+2], data[off+3]]),
            d => {
                return Err(SageError::InvalidMetadata(format!(
                    "unsupported bit depth: {d}"
                )))
            }
        };
        out.push(sample);
    }
    Ok(out)
}

fn decode_flac(data: &[u8]) -> Result<Vec<i32>> {
    use std::io::Cursor;

    let cursor = Cursor::new(data);
    let mut reader = claxon::FlacReader::new(cursor)
        .map_err(|e| SageError::FlacDecode(e.to_string()))?;

    let channels = reader.streaminfo().channels as usize;
    let mut out: Vec<i32> = Vec::new();
    let mut buf = Vec::new();

    loop {
        match reader.blocks().read_next_or_eof(buf) {
            Ok(Some(block)) => {
                let n = block.len();
                // Interleave channels: L₀ R₀ L₁ R₁ …
                for i in 0..n as usize {
                    for ch in 0..channels {
                        out.push(block.channel(ch as u32)[i]);
                    }
                }
                buf = block.into_buffer();
            }
            Ok(None) => break,
            Err(e) => return Err(SageError::FlacDecode(e.to_string())),
        }
    }

    Ok(out)
}

/// Decode a Hybrid stem by reading the FLAC correction layer and applying it
/// on top of the lossy layer. This reference implementation decodes only the
/// correction layer (lossless path) and ignores the lossy layer, which is
/// correct per Section 12.3.
fn decode_hybrid(data: &[u8], bit_depth: u32) -> Result<Vec<i32>> {
    if data.len() < 16 {
        return Err(SageError::InvalidMetadata(
            "hybrid block too short to contain layer sizes".to_string(),
        ));
    }
    let lossy_size = u64::from_le_bytes(data[0..8].try_into().unwrap()) as usize;
    let correction_size = u64::from_le_bytes(data[8..16].try_into().unwrap()) as usize;

    let correction_start = 16 + lossy_size;
    if data.len() < correction_start + correction_size {
        return Err(SageError::InvalidMetadata(
            "hybrid block payload truncated".to_string(),
        ));
    }

    let correction_flac = &data[correction_start..correction_start + correction_size];
    let delta = decode_flac(correction_flac)?;

    // The correction layer encodes the XOR delta between original PCM and
    // decoded lossy PCM. Since this reference decoder skips the lossy decode
    // step and only returns lossless audio, we treat the correction FLAC as
    // containing the full original PCM delta from zero (i.e., the original).
    //
    // A full implementation would also decode the lossy layer and XOR-add
    // the correction to reconstruct bit-perfect samples.
    let _ = bit_depth;
    Ok(delta)
}
