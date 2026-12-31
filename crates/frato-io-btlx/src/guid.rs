//! Stable identifiers in the form BTLx asks for: `{xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx}`.

fn fnv(seed: u64, parts: &[&[u8]]) -> u64 {
    let mut hash = seed;
    for part in parts {
        for byte in part.iter().chain(&[0xFFu8]) {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    let mut z = hash.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Derived from the document, a role and two numbers, so that the same input gives the same file.
/// It is shaped like a version 4 UUID but is not random.
pub(crate) fn guid(document: &str, role: &str, a: u64, b: u64) -> String {
    let (a, b) = (a.to_le_bytes(), b.to_le_bytes());
    let parts: [&[u8]; 4] = [document.as_bytes(), role.as_bytes(), &a, &b];
    let high = fnv(0xcbf2_9ce4_8422_2325, &parts);
    let low = fnv(0x8422_2325_cbf2_9ce4, &parts);
    let value = (u128::from(high) << 64) | u128::from(low);
    let value = (value & !(0xFu128 << 76)) | (4u128 << 76);
    let value = (value & !(0x3u128 << 62)) | (0x2u128 << 62);
    let part = |shift: u32, bits: u32| -> u64 {
        u64::try_from((value >> shift) & ((1u128 << bits) - 1)).unwrap_or(0)
    };
    format!(
        "{{{:08x}-{:04x}-{:04x}-{:04x}-{:012x}}}",
        part(96, 32),
        part(80, 16),
        part(64, 16),
        part(48, 16),
        part(0, 48)
    )
}
