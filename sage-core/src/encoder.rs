use byteorder::{LittleEndian, WriteBytesExt};
use std::io::Write;

use crate::{
    block::{
        write_block, BLOCK_HEADER_SIZE, BLOCK_TYPE_GRID_INDEX, BLOCK_TYPE_METADATA,
        BLOCK_TYPE_MIXDOWN, BLOCK_TYPE_STEM_DATA, BLOCK_TYPE_STEM_INDEX,
    },
    crc::file_crc64,
    error::{Result, SageError},
    header::{FileHeader, HEADER_SIZE},
    types::{
        is_standard_slot, BeatEntry, Compression, GridIndex, SageMetadata, Slice, StemDescriptor,
        StemSlices,
    },
};

/// Raw audio data for a single stem.
pub enum StemAudioData {
    /// Interleaved signed PCM samples (range depends on bit_depth).
    PcmSamples(Vec<i32>),
    /// Pre-encoded FLAC bitstream (self-contained, as per Section 12.2).
    FlacBytes(Vec<u8>),
    /// Pre-encoded Hybrid layers (Section 12.3): lossy Opus + FLAC correction.
    HybridBytes { lossy: Vec<u8>, correction: Vec<u8> },
}

/// Input descriptor for a single stem.
pub struct StemInput {
    pub slot: String,
    pub label: String,
    pub channels: u32,
    pub sample_rate: u32,
    pub bit_depth: u32,
    pub duration_samples: u64,
    pub compression: Compression,
    pub audio: StemAudioData,
}

/// Pre-encoded mixdown audio (Section 11).
pub struct MixdownInput {
    /// 4-byte ASCII compression tag, e.g. b"FLAC" or b"OPUS".
    pub compression_tag: [u8; 4],
    pub channels: u32,
    pub sample_rate: u32,
    pub bit_depth: u32,
    pub duration_samples: u64,
    pub audio_data: Vec<u8>,
}

/// SAGE file encoder.
///
/// Usage: create a `SageMetadata`, add `StemInput` values, call
/// `generate_grid()`, then `encode()` to obtain the file bytes.
pub struct SageEncoder {
    pub metadata: SageMetadata,
    stems: Vec<StemInput>,
    pub grid: Option<GridIndex>,
    mixdown: Option<MixdownInput>,
}

impl SageEncoder {
    pub fn new(metadata: SageMetadata) -> Self {
        Self { metadata, stems: Vec::new(), grid: None, mixdown: None }
    }

    pub fn add_stem(&mut self, stem: StemInput) {
        self.stems.push(stem);
    }

    pub fn set_grid(&mut self, grid: GridIndex) {
        self.grid = Some(grid);
    }

    pub fn set_mixdown(&mut self, mixdown: MixdownInput) {
        self.mixdown = Some(mixdown);
    }

    /// Generate a uniform beat grid at 1/16th-note resolution from BPM + sample rate.
    pub fn generate_grid(&mut self) {
        let bpm = self.metadata.bpm;
        let sample_rate = self.metadata.sample_rate;
        let duration_samples = self.metadata.duration_samples;
        let ticks_per_beat: u32 = 16;

        let samples_per_beat = (sample_rate as f64 * 60.0 / bpm).round() as u64;
        let total_beats = duration_samples.div_ceil(samples_per_beat) as u32;

        let beat_map: Vec<BeatEntry> = (0..total_beats)
            .map(|i| BeatEntry {
                beat: (i + 1) as f64,
                sample: i as u64 * samples_per_beat,
            })
            .collect();

        let samples_per_tick = samples_per_beat / ticks_per_beat as u64;

        let stem_slices: Vec<StemSlices> = (0..self.stems.len())
            .map(|stem_id| {
                let mut slices = Vec::new();
                let mut id = 0u32;
                let mut sample = 0u64;
                let mut tick = 0u32;
                let mut beat = 1u32;

                while sample < duration_samples {
                    let beat_pos = beat as f64 + tick as f64 / ticks_per_beat as f64;
                    let end = (sample + samples_per_tick).min(duration_samples);
                    slices.push(Slice {
                        id,
                        beat: beat_pos,
                        sample_start: sample,
                        sample_end: end,
                        is_transient: tick == 0,
                    });
                    id += 1;
                    sample = end;
                    tick += 1;
                    if tick >= ticks_per_beat {
                        tick = 0;
                        beat += 1;
                    }
                }

                StemSlices { stem_id: stem_id as u32, slices }
            })
            .collect();

        self.grid = Some(GridIndex {
            bpm,
            sample_rate,
            ticks_per_beat,
            total_beats,
            beat_map,
            stem_slices,
        });
    }

    /// Encode to a complete `.sage` file in memory.
    pub fn encode(&self) -> Result<Vec<u8>> {
        self.validate()?;

        let grid = self.grid.as_ref().unwrap();

        // --- encode block payloads ---
        let metadata_payload = serde_json::to_vec(&self.metadata)?;
        let grid_payload = serde_json::to_vec(grid)?;

        let stem_payloads: Vec<Vec<u8>> = self
            .stems
            .iter()
            .enumerate()
            .map(|(id, s)| encode_stem_payload(id as u32, s))
            .collect::<Result<Vec<_>>>()?;

        let mixdown_payload = self.mixdown.as_ref().map(encode_mixdown_payload);

        // --- layout pass (may iterate once if stem-index JSON size changes) ---
        let (stem_index_payload, stem_offsets, mixdown_file_offset, total_size) =
            compute_layout(&metadata_payload, &stem_payloads, &grid_payload, &mixdown_payload, &self.stems)?;

        // --- assemble file ---
        let mut buf: Vec<u8> = Vec::with_capacity(total_size as usize);

        // Write placeholder header (CRC = 0 for now)
        FileHeader::new(
            HEADER_SIZE as u64,
            HEADER_SIZE as u64 + (BLOCK_HEADER_SIZE as u64 + metadata_payload.len() as u64),
            0, // grid_index_offset — filled below
            mixdown_file_offset.unwrap_or(0),
            self.stems.len() as u32,
            total_size,
            0,
        )
        .write(&mut buf)?;
        // We'll patch the real offsets right now by rewriting the header after we know them.
        // Easier: just compute all offsets here in order.

        // Re-derive the exact offsets from the layout we already computed.
        let metadata_off = HEADER_SIZE as u64;
        let stem_index_off = metadata_off + BLOCK_HEADER_SIZE as u64 + metadata_payload.len() as u64;
        let grid_index_off = stem_index_off + BLOCK_HEADER_SIZE as u64 + stem_index_payload.len() as u64;

        // Overwrite the placeholder header with correct offsets.
        buf.clear();
        FileHeader::new(
            metadata_off,
            stem_index_off,
            grid_index_off,
            mixdown_file_offset.unwrap_or(0),
            self.stems.len() as u32,
            total_size,
            0, // CRC patched at the end
        )
        .write(&mut buf)?;

        write_block(&mut buf, BLOCK_TYPE_METADATA, 1, &metadata_payload)?;
        write_block(&mut buf, BLOCK_TYPE_STEM_INDEX, 1, &stem_index_payload)?;
        write_block(&mut buf, BLOCK_TYPE_GRID_INDEX, 1, &grid_payload)?;

        for payload in &stem_payloads {
            write_block(&mut buf, BLOCK_TYPE_STEM_DATA, 1, payload)?;
        }

        if let Some(mp) = &mixdown_payload {
            write_block(&mut buf, BLOCK_TYPE_MIXDOWN, 1, mp)?;
        }

        // Patch CRC-64 at offset 56.
        let crc = file_crc64(&buf);
        buf[56..64].copy_from_slice(&crc.to_le_bytes());

        let _ = stem_offsets; // offsets are embedded in stem_index_payload

        Ok(buf)
    }

    fn validate(&self) -> Result<()> {
        if self.metadata.stem_count as usize != self.stems.len() {
            return Err(SageError::InvalidMetadata(format!(
                "metadata.stem_count={} but {} stems provided",
                self.metadata.stem_count,
                self.stems.len()
            )));
        }
        for s in &self.stems {
            if s.sample_rate != self.metadata.sample_rate {
                return Err(SageError::InvalidMetadata(format!(
                    "stem '{}' sample_rate={} differs from metadata sample_rate={}",
                    s.label, s.sample_rate, self.metadata.sample_rate
                )));
            }
        }
        if self.grid.is_none() {
            return Err(SageError::MissingBlock(
                "Grid Index — call generate_grid() or set_grid() before encoding",
            ));
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Layout helpers
// ---------------------------------------------------------------------------

/// Returns (stem_index_payload, stem_offsets, mixdown_offset, total_file_size).
///
/// The stem index contains absolute file offsets for each Stem Data Block, so
/// we do two passes to handle the case where the offset digit count changes.
fn compute_layout(
    metadata_payload: &[u8],
    stem_payloads: &[Vec<u8>],
    grid_payload: &[u8],
    mixdown_payload: &Option<Vec<u8>>,
    stems: &[StemInput],
) -> Result<(Vec<u8>, Vec<u64>, Option<u64>, u64)> {
    let bh = BLOCK_HEADER_SIZE as u64;
    let h = HEADER_SIZE as u64;

    // First pass: use placeholder offsets (0) to get approximate stem-index JSON size.
    let placeholder_index =
        build_stem_index_payload(stems, stem_payloads, &vec![0u64; stems.len()])?;

    let (stem_offsets, mixdown_off, total) =
        derive_offsets(h, metadata_payload.len() as u64, placeholder_index.len() as u64, bh, grid_payload.len() as u64, stem_payloads, mixdown_payload);

    // Second pass: real offsets.
    let real_index = build_stem_index_payload(stems, stem_payloads, &stem_offsets)?;

    // If the JSON length changed (different digit count for larger offsets), iterate once more.
    let (stem_offsets, mixdown_off, total, real_index) =
        if real_index.len() != placeholder_index.len() {
            let (so2, mo2, t2) = derive_offsets(
                h,
                metadata_payload.len() as u64,
                real_index.len() as u64,
                bh,
                grid_payload.len() as u64,
                stem_payloads,
                mixdown_payload,
            );
            let idx2 = build_stem_index_payload(stems, stem_payloads, &so2)?;
            (so2, mo2, t2, idx2)
        } else {
            (stem_offsets, mixdown_off, total, real_index)
        };

    Ok((real_index, stem_offsets, mixdown_off, total))
}

fn derive_offsets(
    header_size: u64,
    metadata_size: u64,
    stem_index_size: u64,
    bh: u64,
    grid_size: u64,
    stem_payloads: &[Vec<u8>],
    mixdown_payload: &Option<Vec<u8>>,
) -> (Vec<u64>, Option<u64>, u64) {
    let mut cursor = header_size
        + bh + metadata_size
        + bh + stem_index_size
        + bh + grid_size;

    let stem_offsets: Vec<u64> = stem_payloads
        .iter()
        .map(|p| {
            let off = cursor;
            cursor += bh + p.len() as u64;
            off
        })
        .collect();

    let (mixdown_off, total) = if let Some(mp) = mixdown_payload {
        let off = cursor;
        cursor += bh + mp.len() as u64;
        (Some(off), cursor)
    } else {
        (None, cursor)
    };

    (stem_offsets, mixdown_off, total)
}

fn build_stem_index_payload(
    stems: &[StemInput],
    stem_payloads: &[Vec<u8>],
    stem_offsets: &[u64],
) -> Result<Vec<u8>> {
    let descriptors: Vec<StemDescriptor> = stems
        .iter()
        .enumerate()
        .map(|(i, s)| StemDescriptor {
            stem_id: i as u32,
            slot: s.slot.clone(),
            label: s.label.clone(),
            offset: stem_offsets[i],
            size_bytes: stem_payloads[i].len() as u64,
            compression: s.compression.as_str().to_string(),
            channels: s.channels,
            sample_rate: s.sample_rate,
            bit_depth: s.bit_depth,
            duration_samples: s.duration_samples,
            is_standard_slot: is_standard_slot(&s.slot),
        })
        .collect();

    Ok(serde_json::to_vec(&descriptors)?)
}

// ---------------------------------------------------------------------------
// Payload encoders
// ---------------------------------------------------------------------------

fn encode_stem_payload(stem_id: u32, stem: &StemInput) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    buf.write_u32::<LittleEndian>(stem_id)?;
    buf.write_u32::<LittleEndian>(0u32)?; // reserved

    match &stem.audio {
        StemAudioData::PcmSamples(samples) => {
            encode_pcm_samples(&mut buf, samples, stem.bit_depth)?;
        }
        StemAudioData::FlacBytes(bytes) => {
            buf.extend_from_slice(bytes);
        }
        StemAudioData::HybridBytes { lossy, correction } => {
            buf.write_u64::<LittleEndian>(lossy.len() as u64)?;
            buf.write_u64::<LittleEndian>(correction.len() as u64)?;
            buf.extend_from_slice(lossy);
            buf.extend_from_slice(correction);
        }
    }

    Ok(buf)
}

fn encode_pcm_samples(buf: &mut Vec<u8>, samples: &[i32], bit_depth: u32) -> Result<()> {
    match bit_depth {
        16 => {
            for &s in samples {
                buf.write_i16::<LittleEndian>(s as i16)?;
            }
        }
        24 => {
            for &s in samples {
                let le = s.to_le_bytes();
                buf.write_all(&le[..3])?;
            }
        }
        32 => {
            for &s in samples {
                buf.write_i32::<LittleEndian>(s)?;
            }
        }
        d => {
            return Err(SageError::InvalidMetadata(format!(
                "unsupported bit depth for PCM: {d}"
            )))
        }
    }
    Ok(())
}

fn encode_mixdown_payload(m: &MixdownInput) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&m.compression_tag);
    buf.extend_from_slice(&m.channels.to_le_bytes());
    buf.extend_from_slice(&m.sample_rate.to_le_bytes());
    buf.extend_from_slice(&m.bit_depth.to_le_bytes());
    buf.extend_from_slice(&m.duration_samples.to_le_bytes());
    buf.extend_from_slice(&m.audio_data);
    buf
}
