use serde::{Deserialize, Serialize};

/// Metadata Block JSON payload (Section 7).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SageMetadata {
    // --- required fields ---
    pub sage_version: String,
    pub title: String,
    pub bpm: f64,
    pub time_signature_numerator: u32,
    pub time_signature_denominator: u32,
    pub sample_rate: u32,
    pub bit_depth: u32,
    pub duration_samples: u64,
    pub duration_seconds: f64,
    pub stem_count: u32,

    // --- optional fields ---
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub genre: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub isrc: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encoder: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encoded_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bpm_variable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sections: Option<Vec<Section>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom: Option<serde_json::Value>,
}

/// A named section of the track (e.g., Intro, Verse, Chorus).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Section {
    pub label: String,
    pub start_beat: u32,
    pub end_beat: u32,
}

/// Entry in the Stem Index Block (Section 8).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StemDescriptor {
    pub stem_id: u32,
    pub slot: String,
    pub label: String,
    /// Byte offset of the Stem Data Block from the start of the file.
    pub offset: u64,
    /// Size of the Stem Data Block payload in bytes.
    pub size_bytes: u64,
    pub compression: String,
    pub channels: u32,
    pub sample_rate: u32,
    pub bit_depth: u32,
    pub duration_samples: u64,
    pub is_standard_slot: bool,
}

/// Grid Index Block JSON payload (Section 10).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GridIndex {
    pub bpm: f64,
    pub sample_rate: u32,
    pub ticks_per_beat: u32,
    pub total_beats: u32,
    pub beat_map: Vec<BeatEntry>,
    pub stem_slices: Vec<StemSlices>,
}

/// One entry in the beat map: maps a beat number to a sample offset.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeatEntry {
    pub beat: f64,
    pub sample: u64,
}

/// Slice index for a single stem.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StemSlices {
    pub stem_id: u32,
    pub slices: Vec<Slice>,
}

/// One grid slice within a stem.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Slice {
    pub id: u32,
    /// Beat position (1-indexed, fractional e.g. 1.25 = beat 1, tick 4 of 16).
    pub beat: f64,
    pub sample_start: u64,
    pub sample_end: u64,
    pub is_transient: bool,
}

/// Compression mode for a stem (Section 12).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Compression {
    Pcm,
    Flac,
    Hybrid,
}

impl Compression {
    pub fn from_str(s: &str) -> crate::error::Result<Self> {
        match s {
            "pcm" => Ok(Self::Pcm),
            "flac" => Ok(Self::Flac),
            "hybrid" => Ok(Self::Hybrid),
            other => Err(crate::error::SageError::UnsupportedCompression(other.to_string())),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pcm => "pcm",
            Self::Flac => "flac",
            Self::Hybrid => "hybrid",
        }
    }
}

/// Standard slot names defined in Appendix A.
pub const STANDARD_SLOTS: &[&str] = &[
    "vocals", "beats", "bass", "harmony", "melody", "fx", "strings", "brass", "custom",
];

pub fn is_standard_slot(slot: &str) -> bool {
    STANDARD_SLOTS.contains(&slot)
}
