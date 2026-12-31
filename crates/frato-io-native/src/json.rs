//! Deterministic writing and bounded reading of `model.json`.

use serde_json::{Map, Value};

use crate::error::{Error, ErrorKind, Result};
use frato_command::Message;

pub const FORMAT: &str = "fratocad";
pub const UNIT: &str = "mm";
const HEADER_KEYS: [&str; 3] = ["format", "version", "unit"];
/// Top-level arrays written with one element per line.
const LINE_ARRAYS: [&str; 2] = ["elements", "joints"];

/// Rejects nesting deeper than `max_depth` without parsing or allocating.
pub fn check_depth(bytes: &[u8], max_depth: usize) -> Result<()> {
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for &byte in bytes {
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'[' | b'{' => {
                depth += 1;
                if depth > max_depth {
                    return Err(Error::limit(
                        format!("model.json is nested deeper than {max_depth} levels"),
                        format!("model.json ist tiefer als {max_depth} Ebenen verschachtelt"),
                    ));
                }
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    Ok(())
}

fn serialize_error(en: &str, de: &str) -> Error {
    Error::new(ErrorKind::Serialize, Message::new(en, de))
}

/// Writes `value` compactly with sorted object keys.
fn write_compact(out: &mut String, value: &Value, depth: usize, max_depth: usize) -> Result<()> {
    if depth > max_depth {
        return Err(Error::limit(
            format!("The document is nested deeper than {max_depth} levels"),
            format!("Das Dokument ist tiefer als {max_depth} Ebenen verschachtelt"),
        ));
    }
    match value {
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {
            let text = serde_json::to_string(value).map_err(|error| {
                serialize_error(
                    &format!("Could not write a value: {error}"),
                    &format!("Ein Wert konnte nicht geschrieben werden: {error}"),
                )
            })?;
            out.push_str(&text);
        }
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_compact(out, item, depth + 1, max_depth)?;
            }
            out.push(']');
        }
        Value::Object(map) => {
            out.push('{');
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            for (index, key) in keys.into_iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                let text = serde_json::to_string(key)
                    .map_err(|error| serialize_error(&error.to_string(), &error.to_string()))?;
                out.push_str(&text);
                out.push(':');
                if let Some(item) = map.get(key) {
                    write_compact(out, item, depth + 1, max_depth)?;
                }
            }
            out.push('}');
        }
    }
    Ok(())
}

/// Builds the bytes of `model.json`: header first, then the other keys sorted, one element or
/// joint per line.
pub fn write_model(document: Value, version: u32, max_depth: usize) -> Result<Vec<u8>> {
    let Value::Object(map) = document else {
        return Err(serialize_error(
            "The document must serialize to a JSON object",
            "Das Dokument muss als JSON-Objekt serialisiert werden",
        ));
    };
    for key in HEADER_KEYS {
        if map.contains_key(key) {
            return Err(serialize_error(
                &format!("The document must not use the reserved field '{key}'"),
                &format!("Das Dokument darf das reservierte Feld „{key}“ nicht benutzen"),
            ));
        }
    }
    let mut out = String::from("{\n");
    out.push_str(&format!(
        "\"format\": \"{FORMAT}\",\n\"version\": {version},\n\"unit\": \"{UNIT}\""
    ));
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    for key in keys {
        let Some(value) = map.get(key) else { continue };
        out.push_str(",\n");
        let name = serde_json::to_string(key)
            .map_err(|error| serialize_error(&error.to_string(), &error.to_string()))?;
        out.push_str(&name);
        out.push_str(": ");
        match value {
            Value::Array(items) if LINE_ARRAYS.contains(&key.as_str()) && !items.is_empty() => {
                out.push_str("[\n");
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push_str(",\n");
                    }
                    write_compact(&mut out, item, 2, max_depth)?;
                }
                out.push_str("\n]");
            }
            other => write_compact(&mut out, other, 1, max_depth)?,
        }
    }
    out.push_str("\n}\n");
    Ok(out.into_bytes())
}

/// Parses `model.json` after the depth check and returns the object.
pub fn parse_model(bytes: &[u8], max_depth: usize) -> Result<Map<String, Value>> {
    check_depth(bytes, max_depth)?;
    let value: Value = serde_json::from_slice(bytes).map_err(|_| Error::damaged())?;
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(Error::damaged()),
    }
}

/// Validates the header and returns the file's version.
pub fn read_header(map: &Map<String, Value>) -> Result<u32> {
    if map.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(Error::invalid(
            "This is not a FratoCAD file (format marker missing)",
            "Das ist keine FratoCAD-Datei (Formatkennung fehlt)",
        ));
    }
    if let Some(unit) = map.get("unit")
        && unit.as_str() != Some(UNIT)
    {
        return Err(Error::invalid(
            "Unsupported unit: files must use millimetres",
            "Nicht unterstützte Einheit: Dateien müssen Millimeter verwenden",
        ));
    }
    map.get("version")
        .and_then(Value::as_u64)
        .map(|v| u32::try_from(v).unwrap_or(u32::MAX))
        .filter(|&v| v >= 1)
        .ok_or_else(|| {
            Error::invalid(
                "The file has no valid version number",
                "Die Datei hat keine gültige Versionsnummer",
            )
        })
}

pub fn strip_header(map: &mut Map<String, Value>) {
    for key in HEADER_KEYS {
        map.remove(key);
    }
}
