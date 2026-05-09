#[cfg(test)]
mod tests {
    use std::io::{BufReader, Cursor};

    use crate::{
        decoder::SageDecoder,
        encoder::{SageEncoder, StemAudioData, StemInput},
        types::{Compression, SageMetadata},
    };

    fn make_metadata(stem_count: u32, sample_rate: u32, duration_samples: u64) -> SageMetadata {
        SageMetadata {
            sage_version: "0.1".to_string(),
            title: "Test Track".to_string(),
            bpm: 120.0,
            time_signature_numerator: 4,
            time_signature_denominator: 4,
            sample_rate,
            bit_depth: 16,
            duration_samples,
            duration_seconds: duration_samples as f64 / sample_rate as f64,
            stem_count,
            artist: Some("Test Artist".to_string()),
            album: None,
            year: None,
            key: None,
            genre: None,
            isrc: None,
            encoder: Some("sage-core/test".to_string()),
            encoded_at: None,
            bpm_variable: Some(false),
            sections: None,
            tags: None,
            custom: None,
        }
    }

    fn sine_samples(freq_hz: f64, sample_rate: u32, duration_samples: u64) -> Vec<i32> {
        (0..duration_samples)
            .map(|i| {
                let t = i as f64 / sample_rate as f64;
                let v = (2.0 * std::f64::consts::PI * freq_hz * t).sin();
                (v * i16::MAX as f64) as i32
            })
            .collect()
    }

    #[test]
    fn round_trip_single_stem_pcm() {
        let sample_rate = 44100u32;
        let duration_samples = 44100u64; // 1 second
        let samples = sine_samples(440.0, sample_rate, duration_samples);

        let meta = make_metadata(1, sample_rate, duration_samples);
        let mut enc = SageEncoder::new(meta);
        enc.add_stem(StemInput {
            slot: "vocals".to_string(),
            label: "Lead Vocals".to_string(),
            channels: 1,
            sample_rate,
            bit_depth: 16,
            duration_samples,
            compression: Compression::Pcm,
            audio: StemAudioData::PcmSamples(samples.clone()),
        });
        enc.generate_grid();

        let bytes = enc.encode().expect("encode should succeed");

        // File must start with SAGE magic.
        assert_eq!(&bytes[0..4], b"SAGE");

        // Decode and verify samples round-trip.
        let cursor = Cursor::new(bytes.clone());
        let reader = BufReader::new(cursor);
        let mut dec = SageDecoder::open(reader, true).expect("open should succeed");

        assert_eq!(dec.metadata.title, "Test Track");
        assert_eq!(dec.metadata.stem_count, 1);
        assert_eq!(dec.stem_index.len(), 1);
        assert_eq!(dec.stem_index[0].slot, "vocals");
        assert!(dec.grid.is_some());

        let decoded = dec.decode_stem_pcm(0).expect("decode stem 0 should succeed");
        assert_eq!(decoded.len(), samples.len());
        for (orig, got) in samples.iter().zip(decoded.iter()) {
            assert_eq!(*orig as i16 as i32, *got, "sample mismatch");
        }
    }

    #[test]
    fn round_trip_multi_stem() {
        let sample_rate = 44100u32;
        let duration_samples = 22050u64;

        let meta = make_metadata(3, sample_rate, duration_samples);
        let mut enc = SageEncoder::new(meta);

        for (i, slot) in ["beats", "bass", "melody"].iter().enumerate() {
            let freq = 100.0 * (i + 1) as f64;
            let s = sine_samples(freq, sample_rate, duration_samples);
            enc.add_stem(StemInput {
                slot: slot.to_string(),
                label: slot.to_string(),
                channels: 1,
                sample_rate,
                bit_depth: 16,
                duration_samples,
                compression: Compression::Pcm,
                audio: StemAudioData::PcmSamples(s),
            });
        }
        enc.generate_grid();

        let bytes = enc.encode().unwrap();
        let cursor = Cursor::new(bytes);
        let mut dec = SageDecoder::open(BufReader::new(cursor), true).unwrap();

        assert_eq!(dec.metadata.stem_count, 3);
        assert_eq!(dec.stem_index.len(), 3);

        for id in 0..3u32 {
            let samples = dec.decode_stem_pcm(id).unwrap();
            assert_eq!(samples.len(), duration_samples as usize);
        }
    }

    #[test]
    fn file_header_fields_correct() {
        let sample_rate = 48000u32;
        let duration_samples = 48000u64;
        let meta = make_metadata(1, sample_rate, duration_samples);
        let mut enc = SageEncoder::new(meta);
        enc.add_stem(StemInput {
            slot: "bass".to_string(),
            label: "Bass".to_string(),
            channels: 2,
            sample_rate,
            bit_depth: 16,
            duration_samples,
            compression: Compression::Pcm,
            audio: StemAudioData::PcmSamples(vec![0i32; duration_samples as usize * 2]),
        });
        enc.generate_grid();

        let bytes = enc.encode().unwrap();

        // Major=0, Minor=1 at offsets 4–7
        let major = u16::from_le_bytes([bytes[4], bytes[5]]);
        let minor = u16::from_le_bytes([bytes[6], bytes[7]]);
        assert_eq!(major, 0);
        assert_eq!(minor, 1);

        // stem_count at offset 40
        let sc = u32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]);
        assert_eq!(sc, 1);

        // Reserved at offset 44 must be 0
        let reserved = u32::from_le_bytes([bytes[44], bytes[45], bytes[46], bytes[47]]);
        assert_eq!(reserved, 0);

        // file_size at offset 48 matches actual length
        let file_size = u64::from_le_bytes(bytes[48..56].try_into().unwrap());
        assert_eq!(file_size as usize, bytes.len());
    }

    #[test]
    fn crc64_mismatch_detected() {
        let sample_rate = 44100u32;
        let duration_samples = 100u64;
        let meta = make_metadata(1, sample_rate, duration_samples);
        let mut enc = SageEncoder::new(meta);
        enc.add_stem(StemInput {
            slot: "fx".to_string(),
            label: "FX".to_string(),
            channels: 1,
            sample_rate,
            bit_depth: 16,
            duration_samples,
            compression: Compression::Pcm,
            audio: StemAudioData::PcmSamples(vec![0i32; duration_samples as usize]),
        });
        enc.generate_grid();

        let mut bytes = enc.encode().unwrap();

        // Corrupt a byte in the first block payload.
        bytes[100] ^= 0xFF;

        // CRC-64 should now fail.
        let cursor = Cursor::new(bytes);
        let result = SageDecoder::open(BufReader::new(cursor), true);
        assert!(result.is_err());
    }

    #[test]
    fn generate_grid_beat_map_length() {
        let sample_rate = 44100u32;
        let bpm = 120.0f64;
        let beats = 8u32;
        let samples_per_beat = (sample_rate as f64 * 60.0 / bpm).round() as u64;
        let duration_samples = samples_per_beat * beats as u64;

        let mut meta = make_metadata(1, sample_rate, duration_samples);
        meta.bpm = bpm;
        meta.duration_samples = duration_samples;
        meta.duration_seconds = duration_samples as f64 / sample_rate as f64;

        let mut enc = SageEncoder::new(meta);
        enc.add_stem(StemInput {
            slot: "harmony".to_string(),
            label: "Chords".to_string(),
            channels: 1,
            sample_rate,
            bit_depth: 16,
            duration_samples,
            compression: Compression::Pcm,
            audio: StemAudioData::PcmSamples(vec![0i32; duration_samples as usize]),
        });
        enc.generate_grid();

        let grid = enc.grid.as_ref().unwrap();
        assert_eq!(grid.total_beats, beats);
        assert_eq!(grid.beat_map.len(), beats as usize);
        assert_eq!(grid.beat_map[0].beat, 1.0);
        assert_eq!(grid.beat_map[0].sample, 0);
    }

    #[test]
    fn stem_index_offsets_are_valid() {
        let sample_rate = 44100u32;
        let duration_samples = 44100u64;
        let meta = make_metadata(2, sample_rate, duration_samples);
        let mut enc = SageEncoder::new(meta);
        for slot in ["beats", "bass"] {
            enc.add_stem(StemInput {
                slot: slot.to_string(),
                label: slot.to_string(),
                channels: 1,
                sample_rate,
                bit_depth: 16,
                duration_samples,
                compression: Compression::Pcm,
                audio: StemAudioData::PcmSamples(vec![0i32; duration_samples as usize]),
            });
        }
        enc.generate_grid();

        let bytes = enc.encode().unwrap();
        let file_len = bytes.len() as u64;

        let cursor = Cursor::new(bytes.clone());
        let dec = SageDecoder::open(BufReader::new(cursor), false).unwrap();

        for d in &dec.stem_index {
            assert!(
                d.offset < file_len,
                "stem {} offset {} >= file_len {}",
                d.stem_id, d.offset, file_len
            );
            // The 4 bytes at the stem data block payload[0..4] must equal stem_id.
            // Skip the 24-byte block header.
            let payload_start = d.offset as usize + 24;
            let stored_id =
                u32::from_le_bytes(bytes[payload_start..payload_start + 4].try_into().unwrap());
            assert_eq!(stored_id, d.stem_id);
        }
    }
}
