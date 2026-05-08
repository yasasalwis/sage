# [RESEARCH] - SAGE Format Specification
## Version 0.1 — Draft

**Full Name:** Stem Aware Grid Encoding  
**File Extension:** `.sage`  
**MIME Type:** `audio/sage`  
**Spec Status:** Draft  
**Authors:** TBD  
**Last Updated:** 2026-05-08

---

## Table of Contents

1. [Overview](#1-overview)
2. [Design Principles](#2-design-principles)
3. [Terminology](#3-terminology)
4. [File Structure](#4-file-structure)
5. [File Header](#5-file-header)
6. [Block Architecture](#6-block-architecture)
7. [Metadata Block](#7-metadata-block)
8. [Stem Index Block](#8-stem-index-block)
9. [Stem Data Block](#9-stem-data-block)
10. [Grid Index Block](#10-grid-index-block)
11. [Mixdown Block](#11-mixdown-block)
12. [Compression Specification](#12-compression-specification)
13. [Versioning and Compatibility](#13-versioning-and-compatibility)
14. [Conformance Levels](#14-conformance-levels)
15. [Reference Implementation](#15-reference-implementation)
16. [Appendix A — Standard Stem Slots](#appendix-a--standard-stem-slots)
17. [Appendix B — Metadata Field Reference](#appendix-b--metadata-field-reference)
18. [Appendix C — Example File Layout](#appendix-c--example-file-layout)

---

## 1. Overview

SAGE (Stem Aware Grid Encoding) is an open audio container format designed for music production and DAW (Digital Audio Workstation) workflows. A `.sage` file is simultaneously:

- A **finished, playable audio track** — any SAGE-aware player can play it as normal music
- A **multi-stem session** — individual layers (vocals, beats, bass, etc.) are independently accessible
- A **musical object** — the file carries a beat grid, enabling musically quantized manipulation of any stem

SAGE solves a fundamental limitation of existing formats: when a producer exports audio today, all production information is discarded. The exported file is a "dead" waveform with no knowledge of its own structure. SAGE retains this structure, making exported audio re-editable, remixable, and DAW-importable without requiring proprietary project files.

### What SAGE is NOT

- SAGE is not a streaming format. It is designed for production, distribution, and DAW workflows.
- SAGE is not a replacement for DAW project files. It is a portable, shareable artifact.
- SAGE is not a lossy consumer format. Quality preservation is a first-class concern.

---

## 2. Design Principles

**P1 — Backward Playability**  
A `.sage` file must be playable as normal audio on any conformant player. The optional Mixdown Block enables basic players to render the track without understanding stems.

**P2 — Stem Independence**  
Each stem must be independently decodable without decoding the entire file or other stems. Random access to any stem must be possible.

**P3 — Musical Awareness**  
The format carries a beat grid and slice index. All stems share a unified timeline. Beat positions are first-class data, not inferred.

**P4 — Forward Compatibility**  
Unknown blocks must be safely skippable. A parser encountering an unknown block type must ignore it without error.

**P5 — Lossless by Default**  
Stems are lossless by default. Lossy compression is opt-in, per stem.

**P6 — Open Standard**  
The SAGE specification is open and freely implementable. No licensing fee is required to read or write `.sage` files.

---

## 3. Terminology

| Term | Definition |
|---|---|
| **Stem** | An isolated audio layer within a production (e.g., Vocals, Beats, Bass) |
| **Beat Grid** | A map of musical time positions (bars, beats, subdivisions) to sample positions |
| **Slice** | A segment of a stem aligned to a beat grid subdivision |
| **Transient** | A sudden amplitude onset within audio, typically marking a hit or note start |
| **Mixdown** | A pre-rendered stereo mix of all stems combined |
| **Block** | A self-contained chunk of data within the SAGE container |
| **BPM** | Beats Per Minute — the tempo of the track |
| **Subdivision** | A fraction of a beat (e.g., 1/4, 1/8, 1/16) |
| **Conformant** | A parser or encoder that correctly implements this specification |

---

## 4. File Structure

A `.sage` file consists of a fixed-size File Header followed by a sequence of Blocks. Blocks may appear in any order after the header, except where noted.

```
┌─────────────────────────────┐
│         File Header         │  Fixed size: 64 bytes
├─────────────────────────────┤
│       Metadata Block        │  Required
├─────────────────────────────┤
│      Stem Index Block       │  Required
├─────────────────────────────┤
│      Grid Index Block       │  Required
├─────────────────────────────┤
│     Stem Data Block [0]     │  One per stem
│     Stem Data Block [1]     │
│     Stem Data Block [n]     │
├─────────────────────────────┤
│      Mixdown Block          │  Optional
└─────────────────────────────┘
```

All multi-byte integer values are stored in **little-endian** byte order unless explicitly stated otherwise.

---

## 5. File Header

The File Header is always 64 bytes and begins at byte offset 0.

```
Offset  Size    Field
──────────────────────────────────────────────────────
0       4       Magic Number: ASCII "SAGE" (0x53 0x41 0x47 0x45)
4       2       Major Version (uint16)
6       2       Minor Version (uint16)
8       8       Metadata Block offset (uint64)
16      8       Stem Index Block offset (uint64)
24      8       Grid Index Block offset (uint64)
32      8       Mixdown Block offset (uint64, 0 if absent)
40      4       Total number of stems (uint32)
44      4       Reserved (must be 0x00000000)
48      8       File size in bytes (uint64)
56      8       CRC-64 checksum of entire file excluding this field (uint64)
```

**Total: 64 bytes**

A parser must verify the magic number before processing any other field. If the magic number does not match `SAGE`, the file must be rejected.

---

## 6. Block Architecture

Every block (Metadata, Stem Index, Grid Index, Stem Data, Mixdown) follows a common block header:

```
Offset  Size    Field
──────────────────────────────────────────────
0       4       Block Type (uint32, see below)
4       4       Block Version (uint32)
8       8       Block Size in bytes, excluding this header (uint64)
16      4       CRC-32 checksum of block payload (uint32)
20      4       Reserved (0x00000000)
```

**Total Block Header: 24 bytes**

### Block Type IDs

| Type ID    | Block Name       |
|------------|------------------|
| 0x00000001 | Metadata Block   |
| 0x00000002 | Stem Index Block |
| 0x00000003 | Grid Index Block |
| 0x00000004 | Stem Data Block  |
| 0x00000005 | Mixdown Block    |
| 0x000000FF | Custom/Extension |

A conformant parser encountering an unknown Block Type ID must skip it using the Block Size field and continue parsing.

---

## 7. Metadata Block

The Metadata Block carries structured information about the track. It is **required** and must appear before all Stem Data Blocks.

The payload is a UTF-8 encoded JSON object. The JSON must be valid UTF-8 and must not contain a BOM.

### Required Fields

```json
{
  "sage_version": "0.1",
  "title": "string",
  "bpm": 120.0,
  "time_signature_numerator": 4,
  "time_signature_denominator": 4,
  "sample_rate": 44100,
  "bit_depth": 24,
  "duration_samples": 10584000,
  "duration_seconds": 240.0,
  "stem_count": 4
}
```

| Field | Type | Description |
|---|---|---|
| `sage_version` | string | Spec version used to encode this file |
| `title` | string | Track title |
| `bpm` | float64 | Tempo in beats per minute. May be a decimal for non-integer tempos |
| `time_signature_numerator` | uint32 | Top number of time signature (e.g., 4 in 4/4) |
| `time_signature_denominator` | uint32 | Bottom number of time signature (e.g., 4 in 4/4) |
| `sample_rate` | uint32 | Sample rate in Hz (e.g., 44100, 48000, 96000) |
| `bit_depth` | uint32 | Bit depth of stems (16, 24, or 32) |
| `duration_samples` | uint64 | Total track duration in samples |
| `duration_seconds` | float64 | Total track duration in seconds |
| `stem_count` | uint32 | Number of stems in this file |

### Optional Fields

```json
{
  "artist": "string",
  "album": "string",
  "year": 2026,
  "key": "C minor",
  "genre": "string",
  "isrc": "string",
  "encoder": "sage-encode/0.1.0",
  "encoded_at": "2026-05-08T10:00:00Z",
  "bpm_variable": false,
  "sections": [
    { "label": "Intro",   "start_beat": 1,  "end_beat": 8  },
    { "label": "Verse 1", "start_beat": 9,  "end_beat": 40 },
    { "label": "Chorus",  "start_beat": 41, "end_beat": 72 }
  ],
  "tags": ["electronic", "instrumental"],
  "custom": {}
}
```

The `custom` field is a free-form object reserved for producer-defined metadata. Keys within `custom` should be namespaced to avoid collisions (e.g., `"my_daw_name:project_id"`).

---

## 8. Stem Index Block

The Stem Index Block is a directory of all stems in the file. It is **required** and must appear before all Stem Data Blocks.

The payload is a UTF-8 encoded JSON array of stem descriptors.

```json
[
  {
    "stem_id": 0,
    "slot": "vocals",
    "label": "Lead Vocals",
    "offset": 8192,
    "size_bytes": 48204800,
    "compression": "flac",
    "channels": 2,
    "sample_rate": 44100,
    "bit_depth": 24,
    "duration_samples": 10584000,
    "is_standard_slot": true
  },
  {
    "stem_id": 1,
    "slot": "beats",
    "label": "Drum Kit",
    "offset": 48213000,
    "size_bytes": 36153600,
    "compression": "flac",
    "channels": 2,
    "sample_rate": 44100,
    "bit_depth": 24,
    "duration_samples": 10584000,
    "is_standard_slot": true
  }
]
```

| Field | Type | Description |
|---|---|---|
| `stem_id` | uint32 | Zero-based index of this stem |
| `slot` | string | Standard slot name or custom name (see Appendix A) |
| `label` | string | Human-readable label for display in DAW UI |
| `offset` | uint64 | Byte offset of this stem's Stem Data Block from start of file |
| `size_bytes` | uint64 | Size of the Stem Data Block payload in bytes |
| `compression` | string | Compression type: `"flac"`, `"hybrid"`, or `"pcm"` |
| `channels` | uint32 | Number of audio channels (1 = mono, 2 = stereo) |
| `sample_rate` | uint32 | Sample rate of this stem in Hz |
| `bit_depth` | uint32 | Bit depth of this stem |
| `duration_samples` | uint64 | Duration in samples |
| `is_standard_slot` | bool | Whether `slot` matches a standard slot name |

All stems in a SAGE file **must share the same sample rate** as declared in the Metadata Block.

---

## 9. Stem Data Block

Each stem has its own Stem Data Block. The block payload contains the raw compressed (or uncompressed) audio data for that stem.

The audio data is encoded independently from other stems and must be decodable without reference to any other stem.

### Stem Data Block Payload

```
Offset  Size        Field
───────────────────────────────────────────────────
0       4           Stem ID (uint32, matches Stem Index)
4       4           Reserved (0x00000000)
8       variable    Encoded audio data (FLAC, hybrid, or raw PCM)
```

### Encoding rules

- **PCM:** Raw interleaved samples, signed integer, little-endian, at declared bit depth
- **FLAC:** Standard FLAC bitstream. The FLAC stream must be self-contained and decodable by any standard FLAC decoder
- **Hybrid:** See Section 12

---

## 10. Grid Index Block

The Grid Index Block is the defining feature of SAGE. It maps musical time (bars, beats, subdivisions) to exact sample positions, for every stem.

The payload is a UTF-8 encoded JSON object.

```json
{
  "bpm": 95.0,
  "sample_rate": 44100,
  "ticks_per_beat": 16,
  "total_beats": 128,
  "beat_map": [
    { "beat": 1, "sample": 0      },
    { "beat": 2, "sample": 27789  },
    { "beat": 3, "sample": 55578  },
    { "beat": 4, "sample": 83368  }
  ],
  "stem_slices": [
    {
      "stem_id": 0,
      "slices": [
        { "id": 0, "beat": 1.0,    "sample_start": 0,     "sample_end": 6947,  "is_transient": true  },
        { "id": 1, "beat": 1.25,   "sample_start": 6947,  "sample_end": 13895, "is_transient": false },
        { "id": 2, "beat": 1.5,    "sample_start": 13895, "sample_end": 20842, "is_transient": false },
        { "id": 3, "beat": 1.75,   "sample_start": 20842, "sample_end": 27789, "is_transient": true  }
      ]
    }
  ]
}
```

### Beat Map

The `beat_map` array defines the exact sample offset for every beat in the track. This handles variable BPM — if the track has a tempo change, each beat maps independently.

| Field | Type | Description |
|---|---|---|
| `beat` | float64 | Beat number (1-indexed) |
| `sample` | uint64 | Sample offset at which this beat falls |

### Stem Slices

For each stem, the `stem_slices` array provides a complete slice index at the grid resolution defined by `ticks_per_beat`.

| Field | Type | Description |
|---|---|---|
| `id` | uint32 | Slice ID (zero-based, per stem) |
| `beat` | float64 | Musical position of slice start (e.g., 1.25 = beat 1, tick 4 of 16) |
| `sample_start` | uint64 | Inclusive start sample of this slice |
| `sample_end` | uint64 | Exclusive end sample of this slice |
| `is_transient` | bool | Whether a detected transient onset falls within this slice |

The default grid resolution is `ticks_per_beat: 16` (1/16th note precision). Encoders may use finer resolution. Decoders must handle any resolution.

---

## 11. Mixdown Block

The Mixdown Block is **optional**. When present, it contains a pre-rendered stereo mix of all stems at a standard compressed quality, allowing any audio player to play the `.sage` file without understanding the stem structure.

```
Offset  Size        Field
───────────────────────────────────────────────────
0       4           Compression type tag (ASCII, 4 bytes e.g. "FLAC", "OPUS")
4       4           Channels (uint32, must be 2 for stereo)
8       4           Sample rate (uint32)
12      4           Bit depth (uint32)
16      8           Duration in samples (uint64)
24      variable    Encoded audio data
```

The Mixdown Block is a convenience layer only. It must not be used as the authoritative audio source when stems are available. Conformant DAW implementations must reconstruct the mix from stems, not from the Mixdown Block.

---

## 12. Compression Specification

SAGE defines three compression modes for stem audio:

### 12.1 PCM (Uncompressed)

Raw interleaved signed integer PCM. No compression. Largest file size, zero decode overhead.

- Supported bit depths: 16, 24, 32
- Byte order: little-endian
- Channel interleaving: L, R, L, R...

### 12.2 FLAC (Lossless Compressed)

Standard FLAC encoding. Conformant SAGE decoders must support FLAC-encoded stems.

- All standard FLAC compression levels are permitted (0–8)
- Recommended level for production: 5
- The FLAC stream must be self-contained

### 12.3 Hybrid (Lossless + Compressed Preview)

The Hybrid mode stores two layers in a single stem block:

```
┌──────────────────────────────────┐
│   Lossy preview layer (Opus)     │  Fast decode, streaming-ready
│   Lossless correction layer      │  Delta from lossy → bit-perfect
└──────────────────────────────────┘
```

A basic player decodes only the lossy layer. A conformant DAW decoder applies the correction layer to recover bit-perfect audio.

The correction layer is the binary XOR difference between the original PCM and the decoded lossy layer, compressed with FLAC.

**Hybrid Block Layout:**

```
Offset  Size    Field
─────────────────────────────────────────────
0       8       Lossy layer size in bytes (uint64)
8       8       Correction layer size in bytes (uint64)
16      variable Lossy layer (Opus bitstream)
variable variable Correction layer (FLAC bitstream)
```

---

## 13. Versioning and Compatibility

### Version Numbers

The File Header carries a Major and Minor version:

- **Major version** increment indicates a breaking change. Parsers must reject files with a higher major version than they implement.
- **Minor version** increment indicates backward-compatible additions. Parsers must not reject files with a higher minor version.

### Block Forward Compatibility

Parsers encountering unknown block type IDs must skip them using the Block Size field. This allows new block types to be defined in future minor versions without breaking older parsers.

### Current Version

This document defines SAGE version **0.1**. Files encoded under this spec must set Major=0, Minor=1 in the File Header.

---

## 14. Conformance Levels

### Level 1 — Basic Player
A Level 1 implementation can:
- Validate the File Header magic number and version
- Read the Metadata Block
- Decode and play the Mixdown Block (if present)

### Level 2 — Stem Player
A Level 2 implementation can:
- All Level 1 capabilities
- Read the Stem Index Block
- Decode and play any individual Stem Data Block independently
- Mix stems in real time with per-stem volume control

### Level 3 — Grid-Aware DAW
A Level 3 implementation can:
- All Level 2 capabilities
- Read and utilize the Grid Index Block
- Perform beat-quantized stem manipulation
- Loop any stem slice at any musical subdivision (1/4, 1/8, 1/16, etc.)
- Snap edits to beat positions

---

## 15. Reference Implementation

The reference implementation of SAGE is written in pure Rust and is provided as open-source software. It consists of:

| Crate | Description |
|---|---|
| `sage-core` | Library implementing the full SAGE spec (encoder + decoder) |
| `sage-encode` | CLI tool for encoding `.sage` files from stem audio files |
| `sage-play` | Reference player application with stem controls and grid visualization |

---

## Appendix A — Standard Stem Slots

SAGE defines the following standard slot names. Encoders should use these names where applicable to ensure interoperability.

| Slot Name | Description |
|---|---|
| `vocals` | Lead and/or backing vocals |
| `beats` | Drums, percussion, rhythm elements |
| `bass` | Bass guitar, sub bass, bass synth |
| `harmony` | Chords, pads, keys, harmonic elements |
| `melody` | Lead melody, lead synth, lead guitar |
| `fx` | Effects, atmospheres, risers, transitions |
| `strings` | String instruments, orchestral elements |
| `brass` | Brass instruments, horns |
| `custom` | Producer-defined, use `label` field for identification |

Custom slot names are permitted. They must be lowercase, alphanumeric, and may include underscores. Maximum length: 64 characters.

---

## Appendix B — Metadata Field Reference

### Complete Required Fields

| Field | Type | Constraints |
|---|---|---|
| `sage_version` | string | Must match encoder spec version |
| `title` | string | Max 512 UTF-8 characters |
| `bpm` | float64 | Range: 20.0 – 999.0 |
| `time_signature_numerator` | uint32 | Range: 1 – 32 |
| `time_signature_denominator` | uint32 | Must be power of 2: 1, 2, 4, 8, 16, 32 |
| `sample_rate` | uint32 | Must be one of: 44100, 48000, 88200, 96000, 192000 |
| `bit_depth` | uint32 | Must be one of: 16, 24, 32 |
| `duration_samples` | uint64 | Must match actual audio length |
| `duration_seconds` | float64 | Must match `duration_samples / sample_rate` within ±0.001s |
| `stem_count` | uint32 | Must match actual number of Stem Data Blocks |

---

## Appendix C — Example File Layout

A minimal `.sage` file with 4 stems and no mixdown:

```
Byte 0       File Header (64 bytes)
             magic="SAGE", major=0, minor=1
             metadata_offset=64
             stem_index_offset=4160
             grid_index_offset=18560
             mixdown_offset=0
             stem_count=4

Byte 64      Block Header — Metadata (24 bytes)
Byte 88      Metadata JSON payload (~4072 bytes)

Byte 4160    Block Header — Stem Index (24 bytes)
Byte 4184    Stem Index JSON payload (~14352 bytes)

Byte 18560   Block Header — Grid Index (24 bytes)
Byte 18584   Grid Index JSON payload (variable)

Byte X       Block Header — Stem Data [0] vocals (24 bytes)
Byte X+24    FLAC audio data for vocals

Byte Y       Block Header — Stem Data [1] beats (24 bytes)
Byte Y+24    FLAC audio data for beats

Byte Z       Block Header — Stem Data [2] bass (24 bytes)
Byte Z+24    FLAC audio data for bass

Byte W       Block Header — Stem Data [3] harmony (24 bytes)
Byte W+24    FLAC audio data for harmony
```

---

*End of SAGE Specification v0.1*