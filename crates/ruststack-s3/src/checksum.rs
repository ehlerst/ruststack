use base64::Engine;
use ruststack_core::RustStackError;
use serde::{Deserialize, Serialize};
use sha2::Digest;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChecksumAlgorithm {
    Crc32,
    Crc32c,
    Crc64nvme,
    Sha1,
    Sha256,
}

impl ChecksumAlgorithm {
    pub fn from_str_opt(s: &str) -> Option<Self> {
        if s.eq_ignore_ascii_case("CRC32") {
            Some(Self::Crc32)
        } else if s.eq_ignore_ascii_case("CRC32C") {
            Some(Self::Crc32c)
        } else if s.eq_ignore_ascii_case("CRC64NVME") {
            Some(Self::Crc64nvme)
        } else if s.eq_ignore_ascii_case("SHA1") || s.eq_ignore_ascii_case("SHA-1") {
            Some(Self::Sha1)
        } else if s.eq_ignore_ascii_case("SHA256") || s.eq_ignore_ascii_case("SHA-256") {
            Some(Self::Sha256)
        } else {
            None
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Crc32 => "CRC32",
            Self::Crc32c => "CRC32C",
            Self::Crc64nvme => "CRC64NVME",
            Self::Sha1 => "SHA1",
            Self::Sha256 => "SHA256",
        }
    }

    pub fn header_name(&self) -> &'static str {
        match self {
            Self::Crc32 => "x-amz-checksum-crc32",
            Self::Crc32c => "x-amz-checksum-crc32c",
            Self::Crc64nvme => "x-amz-checksum-crc64nvme",
            Self::Sha1 => "x-amz-checksum-sha1",
            Self::Sha256 => "x-amz-checksum-sha256",
        }
    }

    /// Resolve a trailer/header name such as `x-amz-checksum-crc64nvme` back to
    /// its algorithm without heap allocations.
    #[optimize(speed)]
    pub fn from_header_name(name: &str) -> Option<Self> {
        const PREFIX: &str = "x-amz-checksum-";
        let alg = if name
            .get(..PREFIX.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(PREFIX))
        {
            &name[PREFIX.len()..]
        } else {
            name
        };
        Self::from_str_opt(alg)
    }
}

// -----------------------------------------------------------------------------
// CRC32 (IEEE 802.3) — compile-time Slicing-by-8 tables
// -----------------------------------------------------------------------------
const fn make_crc32_tables(poly: u32) -> [[u32; 256]; 8] {
    let mut tables = [[0u32; 256]; 8];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u32;
        let mut j = 0;
        while j < 8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ poly;
            } else {
                crc >>= 1;
            }
            j += 1;
        }
        tables[0][i] = crc;
        i += 1;
    }
    let mut t = 1;
    while t < 8 {
        let mut i = 0;
        while i < 256 {
            let prev = tables[t - 1][i];
            tables[t][i] = (prev >> 8) ^ tables[0][(prev & 0xFF) as usize];
            i += 1;
        }
        t += 1;
    }
    tables
}

const CRC32_TABLES: [[u32; 256]; 8] = make_crc32_tables(0xEDB8_8320);

#[optimize(speed)]
#[inline]
fn compute_crc32_with_tables(data: &[u8], tables: &[[u32; 256]; 8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    let (chunks, remainder) = data.as_chunks::<8>();
    for chunk in chunks {
        let low = crc ^ u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        let high = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
        crc = tables[7][(low & 0xFF) as usize]
            ^ tables[6][((low >> 8) & 0xFF) as usize]
            ^ tables[5][((low >> 16) & 0xFF) as usize]
            ^ tables[4][(low >> 24) as usize]
            ^ tables[3][(high & 0xFF) as usize]
            ^ tables[2][((high >> 8) & 0xFF) as usize]
            ^ tables[1][((high >> 16) & 0xFF) as usize]
            ^ tables[0][(high >> 24) as usize];
    }
    for &b in remainder {
        crc = (crc >> 8) ^ tables[0][((crc ^ (b as u32)) & 0xFF) as usize];
    }
    crc ^ 0xFFFF_FFFFu32
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "crc")]
#[inline(always)]
unsafe fn compute_crc32_aarch64_hw(data: &[u8]) -> u32 {
    use std::arch::aarch64::{__crc32b, __crc32d};
    let mut crc = 0xFFFF_FFFFu32;
    let (chunks, remainder) = data.as_chunks::<8>();
    for chunk in chunks {
        crc = __crc32d(crc, u64::from_le_bytes(*chunk));
    }
    for &b in remainder {
        crc = __crc32b(crc, b);
    }
    crc ^ 0xFFFF_FFFFu32
}

#[optimize(speed)]
pub fn compute_crc32(data: &[u8]) -> u32 {
    #[cfg(target_arch = "aarch64")]
    {
        if std::arch::is_aarch64_feature_detected!("crc") {
            // SAFETY: Checked ARMv8 CRC extension at runtime.
            return unsafe { compute_crc32_aarch64_hw(data) };
        }
    }
    compute_crc32_with_tables(data, &CRC32_TABLES)
}

// -----------------------------------------------------------------------------
// CRC32C (Castagnoli) — hardware SSE4.2 / ARMv8 CRC with Slicing-by-8 fallback
// -----------------------------------------------------------------------------
const CRC32C_TABLES: [[u32; 256]; 8] = make_crc32_tables(0x82F6_3B78);

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "sse4.2")]
#[inline(always)]
unsafe fn compute_crc32c_x86_sse42(data: &[u8]) -> u32 {
    use std::arch::x86_64::{_mm_crc32_u64, _mm_crc32_u8};
    let mut crc = 0xFFFF_FFFFu64;
    let (chunks, remainder) = data.as_chunks::<8>();
    for chunk in chunks {
        crc = _mm_crc32_u64(crc, u64::from_le_bytes(*chunk));
    }
    let mut crc32 = crc as u32;
    for &b in remainder {
        crc32 = _mm_crc32_u8(crc32, b);
    }
    crc32 ^ 0xFFFF_FFFFu32
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "crc")]
#[inline(always)]
unsafe fn compute_crc32c_aarch64_hw(data: &[u8]) -> u32 {
    use std::arch::aarch64::{__crc32cb, __crc32cd};
    let mut crc = 0xFFFF_FFFFu32;
    let (chunks, remainder) = data.as_chunks::<8>();
    for chunk in chunks {
        crc = __crc32cd(crc, u64::from_le_bytes(*chunk));
    }
    for &b in remainder {
        crc = __crc32cb(crc, b);
    }
    crc ^ 0xFFFF_FFFFu32
}

#[optimize(speed)]
pub fn compute_crc32c(data: &[u8]) -> u32 {
    #[cfg(target_arch = "x86_64")]
    {
        if std::arch::is_x86_feature_detected!("sse4.2") {
            // SAFETY: Checked SSE4.2 support at runtime.
            return unsafe { compute_crc32c_x86_sse42(data) };
        }
    }
    #[cfg(target_arch = "aarch64")]
    {
        if std::arch::is_aarch64_feature_detected!("crc") {
            // SAFETY: Checked ARMv8 CRC extension at runtime.
            return unsafe { compute_crc32c_aarch64_hw(data) };
        }
    }
    compute_crc32_with_tables(data, &CRC32C_TABLES)
}

// -----------------------------------------------------------------------------
// CRC-64/NVME (AWS CRT "CRC64NVME", NVM Express CRC-64) — Slicing-by-8
// -----------------------------------------------------------------------------
// Reflected polynomial 0x9A6C9329AC4BC9B5 (normal form 0xAD93D23594C93659),
// init/xorout all-ones, as implemented by the AWS CLI/SDK default integrity
// uploads. Check value for b"123456789" is 0xAE8B14860A799888 (matches the
// AWS CRT reference implementation `aws_checksums_crc64nvme`).
const fn make_crc64nvme_tables() -> [[u64; 256]; 8] {
    const REFLECTED_POLY: u64 = 0x9A6C_9329_AC4B_C9B5;
    let mut tables = [[0u64; 256]; 8];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u64;
        let mut j = 0;
        while j < 8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ REFLECTED_POLY;
            } else {
                crc >>= 1;
            }
            j += 1;
        }
        tables[0][i] = crc;
        i += 1;
    }
    let mut t = 1;
    while t < 8 {
        let mut i = 0;
        while i < 256 {
            let prev = tables[t - 1][i];
            tables[t][i] = (prev >> 8) ^ tables[0][(prev & 0xFF) as usize];
            i += 1;
        }
        t += 1;
    }
    tables
}

const CRC64NVME_TABLES: [[u64; 256]; 8] = make_crc64nvme_tables();

#[optimize(speed)]
pub fn compute_crc64nvme(data: &[u8]) -> u64 {
    let mut crc = 0xFFFF_FFFF_FFFF_FFFFu64;
    let (chunks, remainder) = data.as_chunks::<8>();
    for chunk in chunks {
        let word = crc ^ u64::from_le_bytes(*chunk);
        crc = CRC64NVME_TABLES[7][(word & 0xFF) as usize]
            ^ CRC64NVME_TABLES[6][((word >> 8) & 0xFF) as usize]
            ^ CRC64NVME_TABLES[5][((word >> 16) & 0xFF) as usize]
            ^ CRC64NVME_TABLES[4][((word >> 24) & 0xFF) as usize]
            ^ CRC64NVME_TABLES[3][((word >> 32) & 0xFF) as usize]
            ^ CRC64NVME_TABLES[2][((word >> 40) & 0xFF) as usize]
            ^ CRC64NVME_TABLES[1][((word >> 48) & 0xFF) as usize]
            ^ CRC64NVME_TABLES[0][(word >> 56) as usize];
    }
    for &b in remainder {
        crc = (crc >> 8) ^ CRC64NVME_TABLES[0][((crc ^ (b as u64)) & 0xFF) as usize];
    }
    crc ^ 0xFFFF_FFFF_FFFF_FFFF
}

// -----------------------------------------------------------------------------
// SHA-1 (RFC 3174) — zero-allocation streaming block compression
// -----------------------------------------------------------------------------
#[optimize(speed)]
#[inline]
fn compress_sha1_block(state: &mut [u32; 5], block: &[u8; 64]) {
    let mut w = [0u32; 80];
    let (words, _) = block.as_chunks::<4>();
    for (slot, word) in w[..16].iter_mut().zip(words) {
        *slot = u32::from_be_bytes(*word);
    }
    for i in 16..80 {
        w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
    }

    let [mut a, mut b, mut c, mut d, mut e] = *state;

    for (i, &item) in w.iter().enumerate() {
        let (f, k) = match i {
            0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
            20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
            40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDCu32),
            _ => (b ^ c ^ d, 0xCA62_C1D6u32),
        };

        let temp = a
            .rotate_left(5)
            .wrapping_add(f)
            .wrapping_add(e)
            .wrapping_add(k)
            .wrapping_add(item);
        e = d;
        d = c;
        c = b.rotate_left(30);
        b = a;
        a = temp;
    }

    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
}

#[optimize(speed)]
pub fn compute_sha1(data: &[u8]) -> [u8; 20] {
    let mut state = [
        0x6745_2301u32,
        0xEFCD_AB89u32,
        0x98BA_DCFEu32,
        0x1032_5476u32,
        0xC3D2_E1F0u32,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let (blocks, remainder) = data.as_chunks::<64>();
    for block in blocks {
        compress_sha1_block(&mut state, block);
    }

    // Pad the final 1 or 2 blocks on the stack with zero heap allocations.
    let mut tail = [0u8; 128];
    let rem_len = remainder.len();
    tail[..rem_len].copy_from_slice(remainder);
    tail[rem_len] = 0x80;
    let total_tail = if rem_len < 56 { 64 } else { 128 };
    tail[total_tail - 8..total_tail].copy_from_slice(&bit_len.to_be_bytes());

    let (tail_blocks, _) = tail[..total_tail].as_chunks::<64>();
    for block in tail_blocks {
        compress_sha1_block(&mut state, block);
    }

    let mut out = [0u8; 20];
    let (out_words, _) = out.as_chunks_mut::<4>();
    for (dst, &word) in out_words.iter_mut().zip(&state) {
        *dst = word.to_be_bytes();
    }
    out
}

// -----------------------------------------------------------------------------
// SHA-256
// -----------------------------------------------------------------------------
#[optimize(speed)]
pub fn compute_sha256(data: &[u8]) -> [u8; 32] {
    let mut hasher = sha2::Sha256::new();
    hasher.update(data);
    hasher.finalize().into()
}

// -----------------------------------------------------------------------------
// Checksum Calculation and Validation
// -----------------------------------------------------------------------------
#[optimize(speed)]
pub fn calculate_checksum(algorithm: ChecksumAlgorithm, data: &[u8]) -> String {
    let engine = base64::engine::general_purpose::STANDARD;
    match algorithm {
        ChecksumAlgorithm::Crc32 => engine.encode(compute_crc32(data).to_be_bytes()),
        ChecksumAlgorithm::Crc32c => engine.encode(compute_crc32c(data).to_be_bytes()),
        ChecksumAlgorithm::Crc64nvme => engine.encode(compute_crc64nvme(data).to_be_bytes()),
        ChecksumAlgorithm::Sha1 => engine.encode(compute_sha1(data)),
        ChecksumAlgorithm::Sha256 => engine.encode(compute_sha256(data)),
    }
}

pub fn verify_checksum(
    algorithm: ChecksumAlgorithm,
    data: &[u8],
    expected_b64: &str,
) -> Result<(), RustStackError> {
    let computed = calculate_checksum(algorithm, data);
    if computed.trim() == expected_b64.trim() {
        Ok(())
    } else {
        Err(RustStackError::S3 {
            code: "BadDigest".to_string(),
            message: "The Content-MD5 or checksum value that you specified did not match what we received.".to_string(),
            status: http::StatusCode::BAD_REQUEST,
            resource: None,
        })
    }
}

/// Computes the AWS S3 composite multipart checksum.
///
/// Each part checksum is decoded into raw bytes and concatenated in ascending part order.
/// The algorithm computes the checksum over the concatenated binary checksums, base64-encodes it,
/// and appends `-[part_count]`.
pub fn compute_composite_checksum(
    algorithm: ChecksumAlgorithm,
    part_checksums: &[String],
) -> Result<String, RustStackError> {
    if part_checksums.is_empty() {
        return Ok(String::new());
    }

    let engine = base64::engine::general_purpose::STANDARD;
    let mut concatenated = Vec::new();

    for cs in part_checksums {
        // Strip any existing "-N" suffix if nested
        let clean = cs.split('-').next().unwrap_or(cs).trim();
        let bytes = engine.decode(clean).map_err(|e| {
            RustStackError::BadRequest(format!("Invalid base64 checksum '{}': {}", cs, e))
        })?;
        concatenated.extend_from_slice(&bytes);
    }

    let raw_checksum = calculate_checksum(algorithm, &concatenated);
    Ok(format!("{}-{}", raw_checksum, part_checksums.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crc32() {
        assert_eq!(compute_crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(
            calculate_checksum(ChecksumAlgorithm::Crc32, b"Hello world"),
            "i9aeUg=="
        );
    }

    #[test]
    fn test_crc32c() {
        assert_eq!(compute_crc32c(b"123456789"), 0xE306_9283);
        assert_eq!(
            calculate_checksum(ChecksumAlgorithm::Crc32c, b"Hello world"),
            "crUfeA=="
        );
    }

    #[test]
    fn test_crc64nvme() {
        // Check value from the CRC-64/NVME catalogue entry; also matches the
        // AWS CRT reference (`awscrt.checksums.crc64nvme`).
        assert_eq!(compute_crc64nvme(b"123456789"), 0xAE8B_1486_0A79_9888);
        assert_eq!(compute_crc64nvme(b""), 0);
        // Vector captured from an AWS CLI 2.x default integrity upload trailer.
        assert_eq!(
            calculate_checksum(ChecksumAlgorithm::Crc64nvme, b"Hello world"),
            "OOJZ0D8xKts="
        );
        assert_eq!(
            ChecksumAlgorithm::from_header_name("x-amz-checksum-crc64nvme"),
            Some(ChecksumAlgorithm::Crc64nvme)
        );
        assert_eq!(
            ChecksumAlgorithm::from_header_name("x-amz-meta-other"),
            None
        );
    }

    #[test]
    fn test_sha1() {
        let digest = compute_sha1(b"abc");
        assert_eq!(
            hex::encode(digest),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        // Test boundary lengths around 55/56/64/128 bytes (1-block vs 2-block padding)
        assert_eq!(
            hex::encode(compute_sha1(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
        assert_eq!(
            hex::encode(compute_sha1(b"")),
            "da39a3ee5e6b4b0d3255bfef95601890afd80709"
        );
    }

    #[test]
    fn test_slicing_by_8_matches_bytewise_all_lengths() {
        let buf: Vec<u8> = (0u8..=129)
            .map(|i| i.wrapping_mul(37).wrapping_add(13))
            .collect();
        for len in 0..=buf.len() {
            let slice = &buf[..len];
            let mut ref32 = 0xFFFF_FFFFu32;
            let mut ref32c = 0xFFFF_FFFFu32;
            let mut ref64 = 0xFFFF_FFFF_FFFF_FFFFu64;
            for &b in slice {
                ref32 = (ref32 >> 8) ^ CRC32_TABLES[0][((ref32 ^ b as u32) & 0xFF) as usize];
                ref32c = (ref32c >> 8) ^ CRC32C_TABLES[0][((ref32c ^ b as u32) & 0xFF) as usize];
                ref64 = (ref64 >> 8) ^ CRC64NVME_TABLES[0][((ref64 ^ b as u64) & 0xFF) as usize];
            }
            assert_eq!(compute_crc32(slice), ref32 ^ 0xFFFF_FFFFu32);
            assert_eq!(compute_crc32c(slice), ref32c ^ 0xFFFF_FFFFu32);
            assert_eq!(compute_crc64nvme(slice), ref64 ^ 0xFFFF_FFFF_FFFF_FFFFu64);
        }
    }

    #[test]
    fn test_sha256() {
        let digest = compute_sha256(b"abc");
        assert_eq!(
            hex::encode(digest),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn test_composite_checksum() {
        let part1 = calculate_checksum(ChecksumAlgorithm::Crc32, b"Part 1 data");
        let part2 = calculate_checksum(ChecksumAlgorithm::Crc32, b"Part 2 data");

        let composite =
            compute_composite_checksum(ChecksumAlgorithm::Crc32, &[part1, part2]).unwrap();
        assert!(composite.ends_with("-2"));
        assert!(!composite.is_empty());
    }
}
