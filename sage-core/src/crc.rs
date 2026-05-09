use crc::{Crc, CRC_64_ECMA_182};
use crc32fast::Hasher as Crc32Hasher;

static CRC64: Crc<u64> = Crc::<u64>::new(&CRC_64_ECMA_182);

/// CRC-32 of a payload (used for block integrity).
pub fn crc32(data: &[u8]) -> u32 {
    let mut h = Crc32Hasher::new();
    h.update(data);
    h.finalize()
}

/// CRC-64/ECMA-182 of the entire file, excluding the 8-byte CRC field at offset 56.
///
/// The header is 64 bytes. The CRC field occupies bytes [56, 64).
/// Coverage: bytes [0, 56) + bytes [64, file_len).
pub fn file_crc64(data: &[u8]) -> u64 {
    let mut digest = CRC64.digest();
    digest.update(&data[..56.min(data.len())]);
    if data.len() > 64 {
        digest.update(&data[64..]);
    }
    digest.finalize()
}
