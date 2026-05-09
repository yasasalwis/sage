//! sage-encode — encode WAV stems into a `.sage` file.
//!
//! Usage:
//!   sage-encode --title "My Track" --bpm 95 --out track.sage \
//!               --stem vocals:Lead\ Vocals:vocals.wav \
//!               --stem beats:Drum\ Kit:beats.wav
//!
//! Each --stem argument has the form  slot:label:path.wav
//! Slot must be a valid SAGE slot name (vocals, beats, bass, …).
//! All WAV files must share the same sample rate.

use std::{fs, path::PathBuf};

use clap::Parser;
use hound::{SampleFormat, WavReader};
use sage_core::{
    encoder::{StemAudioData, StemInput, SageEncoder},
    types::{Compression, SageMetadata},
};

#[derive(Parser)]
#[command(name = "sage-encode", about = "Encode WAV stems into a .sage file")]
struct Cli {
    /// Track title.
    #[arg(long)]
    title: String,

    /// Tempo in BPM (beats per minute).
    #[arg(long)]
    bpm: f64,

    /// Output .sage file path.
    #[arg(long, short)]
    out: PathBuf,

    /// Stem specification: slot:label:path.wav  (repeatable)
    #[arg(long = "stem", value_name = "SLOT:LABEL:PATH")]
    stems: Vec<String>,

    /// Time signature numerator (default 4).
    #[arg(long, default_value_t = 4)]
    ts_num: u32,

    /// Time signature denominator (default 4).
    #[arg(long, default_value_t = 4)]
    ts_den: u32,

    /// Optional artist name.
    #[arg(long)]
    artist: Option<String>,

    /// Skip whole-file CRC verification on re-read (unused here, documents the flag).
    #[arg(long, default_value_t = false)]
    no_crc: bool,
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn run() -> anyhow::Result<()> {
    let cli = Cli::parse();

    if cli.stems.is_empty() {
        anyhow::bail!("at least one --stem argument is required");
    }

    // Parse and load stems.
    let mut loaded: Vec<(String, String, Vec<i32>, u32, u32, u32, u64)> = Vec::new();
    for spec in &cli.stems {
        let parts: Vec<&str> = spec.splitn(3, ':').collect();
        if parts.len() != 3 {
            anyhow::bail!("invalid --stem format '{}': expected slot:label:path", spec);
        }
        let slot = parts[0].to_string();
        let label = parts[1].to_string();
        let path = parts[2];

        let (samples, sample_rate, channels, bit_depth, duration_samples) = load_wav(path)?;
        println!(
            "  loaded stem '{}' ({}) — {} ch, {} Hz, {} bits, {} samples",
            label, slot, channels, sample_rate, bit_depth, duration_samples
        );
        loaded.push((slot, label, samples, sample_rate, channels, bit_depth, duration_samples));
    }

    // All stems must share the same sample rate.
    let sample_rate = loaded[0].3;
    for (slot, label, _, sr, _, _, _) in &loaded {
        if *sr != sample_rate {
            anyhow::bail!(
                "stem '{}' ({}) has sample_rate={} but first stem has {}",
                label, slot, sr, sample_rate
            );
        }
    }

    let duration_samples = loaded.iter().map(|l| l.6).max().unwrap_or(0);
    let bit_depth = loaded[0].5;
    let duration_seconds = duration_samples as f64 / sample_rate as f64;

    let metadata = SageMetadata {
        sage_version: "0.1".to_string(),
        title: cli.title.clone(),
        bpm: cli.bpm,
        time_signature_numerator: cli.ts_num,
        time_signature_denominator: cli.ts_den,
        sample_rate,
        bit_depth,
        duration_samples,
        duration_seconds,
        stem_count: loaded.len() as u32,
        artist: cli.artist.clone(),
        album: None,
        year: None,
        key: None,
        genre: None,
        isrc: None,
        encoder: Some("sage-encode/0.1.0".to_string()),
        encoded_at: None,
        bpm_variable: Some(false),
        sections: None,
        tags: None,
        custom: None,
    };

    let mut encoder = SageEncoder::new(metadata);

    for (slot, label, samples, sr, channels, bd, duration_samples) in loaded {
        encoder.add_stem(StemInput {
            slot,
            label,
            channels,
            sample_rate: sr,
            bit_depth: bd,
            duration_samples,
            compression: Compression::Pcm,
            audio: StemAudioData::PcmSamples(samples),
        });
    }

    encoder.generate_grid();

    println!("encoding…");
    let bytes = encoder.encode()?;

    fs::write(&cli.out, &bytes)?;
    println!(
        "wrote {} bytes to {}",
        bytes.len(),
        cli.out.display()
    );

    Ok(())
}

/// Load a WAV file and return (interleaved i32 samples, sample_rate, channels, bit_depth, duration_samples).
fn load_wav(path: &str) -> anyhow::Result<(Vec<i32>, u32, u32, u32, u64)> {
    let mut reader = WavReader::open(path)
        .map_err(|e| anyhow::anyhow!("cannot open '{}': {}", path, e))?;

    let spec = reader.spec();
    let sample_rate = spec.sample_rate;
    let channels = spec.channels as u32;
    let bit_depth = spec.bits_per_sample as u32;

    let samples: Vec<i32> = match spec.sample_format {
        SampleFormat::Int => reader
            .samples::<i32>()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| anyhow::anyhow!("WAV read error in '{}': {}", path, e))?,
        SampleFormat::Float => reader
            .samples::<f32>()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| anyhow::anyhow!("WAV read error in '{}': {}", path, e))?
            .into_iter()
            .map(|f| (f * i32::MAX as f32) as i32)
            .collect(),
    };

    let duration_samples = samples.len() as u64 / channels as u64;
    Ok((samples, sample_rate, channels, bit_depth, duration_samples))
}
