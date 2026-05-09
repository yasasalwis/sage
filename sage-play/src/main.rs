//! sage-play — inspect and extract stems from a `.sage` file.
//!
//! Subcommands
//!   info   <file.sage>              — print metadata, stems, and grid summary
//!   stems  <file.sage>              — list stem descriptors
//!   grid   <file.sage>              — print beat map and slice counts
//!   extract <file.sage> --stem N --out stem.wav
//!                                   — decode stem N and write it as a WAV file

use std::{fs::File, io::BufReader, path::PathBuf};

use clap::{Parser, Subcommand};
use hound::{SampleFormat, WavSpec, WavWriter};
use sage_core::SageDecoder;

#[derive(Parser)]
#[command(name = "sage-play", about = "Inspect and extract stems from a .sage file")]
struct Cli {
    #[command(subcommand)]
    cmd: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print track metadata, stem list, and grid summary.
    Info {
        #[arg(value_name = "FILE")]
        file: PathBuf,
        /// Verify whole-file CRC-64 (requires reading entire file into memory).
        #[arg(long, default_value_t = false)]
        verify_crc: bool,
    },
    /// List all stem descriptors.
    Stems {
        #[arg(value_name = "FILE")]
        file: PathBuf,
    },
    /// Print beat map and per-stem slice counts.
    Grid {
        #[arg(value_name = "FILE")]
        file: PathBuf,
    },
    /// Decode a single stem and write it as a WAV file.
    Extract {
        #[arg(value_name = "FILE")]
        file: PathBuf,
        /// Zero-based stem ID to extract.
        #[arg(long)]
        stem: u32,
        /// Output WAV path.
        #[arg(long, short)]
        out: PathBuf,
    },
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn run() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.cmd {
        Command::Info { file, verify_crc } => cmd_info(&file, verify_crc),
        Command::Stems { file } => cmd_stems(&file),
        Command::Grid { file } => cmd_grid(&file),
        Command::Extract { file, stem, out } => cmd_extract(&file, stem, &out),
    }
}

fn open(path: &PathBuf, verify_crc: bool) -> anyhow::Result<SageDecoder<BufReader<File>>> {
    let f = File::open(path)?;
    let r = BufReader::new(f);
    Ok(SageDecoder::open(r, verify_crc)?)
}

fn cmd_info(path: &PathBuf, verify_crc: bool) -> anyhow::Result<()> {
    let dec = open(path, verify_crc)?;
    let m = &dec.metadata;

    println!("=== SAGE File ===");
    println!("  Path          : {}", path.display());
    println!("  SAGE version  : {}", m.sage_version);
    println!("  Major/Minor   : {}/{}", dec.header.major_version, dec.header.minor_version);
    println!("  File size     : {} bytes", dec.header.file_size);
    println!();
    println!("=== Track Metadata ===");
    println!("  Title         : {}", m.title);
    if let Some(a) = &m.artist { println!("  Artist        : {a}"); }
    if let Some(a) = &m.album  { println!("  Album         : {a}"); }
    if let Some(y) = &m.year   { println!("  Year          : {y}"); }
    if let Some(k) = &m.key    { println!("  Key           : {k}"); }
    if let Some(g) = &m.genre  { println!("  Genre         : {g}"); }
    println!("  BPM           : {}", m.bpm);
    println!(
        "  Time sig      : {}/{}",
        m.time_signature_numerator, m.time_signature_denominator
    );
    println!("  Sample rate   : {} Hz", m.sample_rate);
    println!("  Bit depth     : {}", m.bit_depth);
    println!(
        "  Duration      : {:.3} s  ({} samples)",
        m.duration_seconds, m.duration_samples
    );
    println!("  Stems         : {}", m.stem_count);
    if let Some(enc) = &m.encoder { println!("  Encoder       : {enc}"); }
    if let Some(tags) = &m.tags {
        println!("  Tags          : {}", tags.join(", "));
    }
    if let Some(sections) = &m.sections {
        println!("  Sections ({}):", sections.len());
        for s in sections {
            println!("    beats {:>4}–{:<4}  {}", s.start_beat, s.end_beat, s.label);
        }
    }

    println!();
    println!("=== Stems ===");
    for d in &dec.stem_index {
        println!(
            "  [{}] {:<10} {:>2} ch  {:>6} Hz  {:>2}-bit  {:>10} smp  {:>8} bytes  {}",
            d.stem_id,
            d.slot,
            d.channels,
            d.sample_rate,
            d.bit_depth,
            d.duration_samples,
            d.size_bytes,
            d.label,
        );
    }

    if let Some(grid) = &dec.grid {
        println!();
        println!("=== Grid ===");
        println!("  BPM           : {}", grid.bpm);
        println!("  Ticks/beat    : {}", grid.ticks_per_beat);
        println!("  Total beats   : {}", grid.total_beats);
        println!("  Beat map      : {} entries", grid.beat_map.len());
        for ss in &grid.stem_slices {
            println!("  Stem {} slices : {}", ss.stem_id, ss.slices.len());
        }
    }

    Ok(())
}

fn cmd_stems(path: &PathBuf) -> anyhow::Result<()> {
    let dec = open(path, false)?;
    println!(
        "{:<4} {:<12} {:<24} {:>6} {:>6} {:>8} {:>12} {:>12} {:<8}",
        "ID", "SLOT", "LABEL", "CH", "BITS", "SR", "SAMPLES", "BYTES", "CODEC"
    );
    println!("{}", "-".repeat(100));
    for d in &dec.stem_index {
        println!(
            "{:<4} {:<12} {:<24} {:>6} {:>6} {:>8} {:>12} {:>12} {:<8}",
            d.stem_id,
            d.slot,
            d.label,
            d.channels,
            d.bit_depth,
            d.sample_rate,
            d.duration_samples,
            d.size_bytes,
            d.compression,
        );
    }
    Ok(())
}

fn cmd_grid(path: &PathBuf) -> anyhow::Result<()> {
    let dec = open(path, false)?;
    let Some(grid) = &dec.grid else {
        println!("(no Grid Index Block in this file)");
        return Ok(());
    };

    println!("BPM={} sample_rate={} ticks_per_beat={} total_beats={}", grid.bpm, grid.sample_rate, grid.ticks_per_beat, grid.total_beats);
    println!();
    println!("Beat map (first 16 entries):");
    for entry in grid.beat_map.iter().take(16) {
        println!("  beat {:>8.4}  sample {:>12}", entry.beat, entry.sample);
    }
    if grid.beat_map.len() > 16 {
        println!("  … ({} more)", grid.beat_map.len() - 16);
    }

    println!();
    for ss in &grid.stem_slices {
        let transients = ss.slices.iter().filter(|s| s.is_transient).count();
        println!(
            "Stem {} — {} slices, {} transients",
            ss.stem_id,
            ss.slices.len(),
            transients
        );
        for sl in ss.slices.iter().take(8) {
            println!(
                "  id={:>4}  beat={:>8.4}  [{:>12}–{:>12})  transient={}",
                sl.id, sl.beat, sl.sample_start, sl.sample_end, sl.is_transient
            );
        }
        if ss.slices.len() > 8 {
            println!("  … ({} more)", ss.slices.len() - 8);
        }
    }

    Ok(())
}

fn cmd_extract(path: &PathBuf, stem_id: u32, out: &PathBuf) -> anyhow::Result<()> {
    let f = File::open(path)?;
    let r = BufReader::new(f);
    let mut dec = SageDecoder::open(r, false)?;

    let desc = dec
        .stem_descriptor(stem_id)
        .ok_or_else(|| anyhow::anyhow!("stem {} not found", stem_id))?
        .clone();

    println!("decoding stem {} ('{}' / '{}')…", stem_id, desc.slot, desc.label);

    let samples = dec.decode_stem_pcm(stem_id)?;

    let spec = WavSpec {
        channels: desc.channels as u16,
        sample_rate: desc.sample_rate,
        bits_per_sample: desc.bit_depth as u16,
        sample_format: SampleFormat::Int,
    };

    let mut writer = WavWriter::create(out, spec)?;
    match desc.bit_depth {
        16 => {
            for s in samples {
                writer.write_sample(s as i16)?;
            }
        }
        24 | 32 => {
            for s in samples {
                writer.write_sample(s)?;
            }
        }
        d => anyhow::bail!("unsupported bit depth {d} for WAV export"),
    }
    writer.finalize()?;

    println!("wrote {}", out.display());
    Ok(())
}
