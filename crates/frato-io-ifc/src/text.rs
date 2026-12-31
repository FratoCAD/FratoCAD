//! Writing Part 21 text: strings, reals and the 22 character GlobalId.

use std::fmt::Write;

/// A Part 21 string literal; the empty string becomes `$`.
pub(crate) fn string_or_null(text: &str) -> String {
    if text.is_empty() {
        "$".to_owned()
    } else {
        string(text)
    }
}

/// A Part 21 string literal with quotes. Everything outside printable ASCII is written with
/// `\X2\` (or `\X4\` above U+FFFF), as ISO 10303-21 demands.
pub(crate) fn string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('\'');
    let mut wide: Option<bool> = None; // Some(true) = X4 run, Some(false) = X2 run
    for ch in text.chars() {
        if matches!(ch, ' '..='~') {
            close_run(&mut out, &mut wide);
            match ch {
                '\'' => out.push_str("''"),
                '\\' => out.push_str("\\\\"),
                _ => out.push(ch),
            }
            continue;
        }
        let code = u32::from(ch);
        let this_wide = code > 0xFFFF;
        if wide != Some(this_wide) {
            close_run(&mut out, &mut wide);
            out.push_str(if this_wide { "\\X4\\" } else { "\\X2\\" });
            wide = Some(this_wide);
        }
        let _ = if this_wide {
            write!(out, "{code:08X}")
        } else {
            write!(out, "{code:04X}")
        };
    }
    close_run(&mut out, &mut wide);
    out.push('\'');
    out
}

fn close_run(out: &mut String, wide: &mut Option<bool>) {
    if wide.take().is_some() {
        out.push_str("\\X0\\");
    }
}

/// A Part 21 real: always with a decimal point, shortest text that reads back exactly.
pub(crate) fn real(value: f64) -> String {
    let value = if value == 0.0 { 0.0 } else { value };
    let mut text = format!("{value}");
    if !text.contains('.') {
        text.push('.');
    }
    text
}

pub(crate) fn vec3(x: f64, y: f64, z: f64) -> String {
    format!("({},{},{})", real(x), real(y), real(z))
}

const ALPHABET: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";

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

/// A stable IFC GlobalId (22 characters) derived from the document id, a role tag and the
/// element id. Not a standard UUID, but unique enough and equal in every export.
pub(crate) fn global_id(document: &str, role: &str, id: u64) -> String {
    let id = id.to_le_bytes();
    let parts: [&[u8]; 3] = [document.as_bytes(), role.as_bytes(), &id];
    let high = fnv(0xcbf2_9ce4_8422_2325, &parts);
    let low = fnv(0x8422_2325_cbf2_9ce4, &parts);
    let value = (u128::from(high) << 64) | u128::from(low);
    let mut out = String::with_capacity(22);
    let pick = |shift: u32, mask: u128| {
        let index = usize::try_from((value >> shift) & mask).unwrap_or(0);
        char::from(ALPHABET.get(index).copied().unwrap_or(b'0'))
    };
    out.push(pick(126, 3));
    for step in (0..21).rev() {
        out.push(pick(step * 6, 63));
    }
    out
}
