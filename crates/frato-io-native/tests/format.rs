#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Write};

use frato_command::Message;
use frato_io_native::{Error, ErrorKind, Format, Limits, Package, UpgradeStep};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Doc {
    name: String,
    elements: Vec<Elem>,
    joints: Vec<Value>,
    values: Vec<f64>,
    #[serde(flatten)]
    unknown: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Elem {
    id: u32,
    label: String,
    size: [f64; 3],
}

fn sample() -> Doc {
    Doc {
        name: "Dachstuhl Ä".into(),
        elements: (0..3)
            .map(|id| Elem {
                id,
                label: format!("Sparren {id}"),
                size: [5000.0, 120.0, 240.5],
            })
            .collect(),
        joints: vec![json!({"b": 2, "a": [1, 2]}), json!({"id": 7})],
        values: vec![0.5],
        unknown: BTreeMap::from([("zeta".to_owned(), json!({"k": true}))]),
    }
}

fn package() -> Package<Doc> {
    let mut package = Package::new(sample());
    package
        .extras
        .insert("bodies/abc.step".into(), b"ISO-10303".to_vec());
    package.extras.insert(
        "attachments/Notiz äö.txt".into(),
        "Grüße".as_bytes().to_vec(),
    );
    package
        .extras
        .insert("future/thing.bin".into(), vec![0, 1, 2, 255]);
    package
}

fn format() -> Format {
    Format::new(&[])
}

fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in entries {
        zip.start_file(*name, options).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn model(version: u32, body: &str) -> Vec<u8> {
    format!("{{\"format\":\"fratocad\",\"version\":{version},\"unit\":\"mm\",{body}}}").into_bytes()
}

/// The kind of a refusal; every refusal must also speak both languages.
fn kind<T: std::fmt::Debug>(result: Result<T, Error>) -> ErrorKind {
    let error = result.unwrap_err();
    let message = error.message();
    assert!(!message.en.is_empty() && !message.de.is_empty());
    assert_ne!(message.en, message.de);
    error.kind()
}

#[test]
fn same_input_gives_same_bytes() {
    let a = format().to_bytes(&package()).unwrap();
    let b = format().to_bytes(&package()).unwrap();
    assert_eq!(a, b);
    // Loading and saving again changes nothing either.
    let loaded = format().from_bytes::<Doc>(&a).unwrap();
    assert_eq!(format().to_bytes(&loaded.package).unwrap(), a);
}

#[test]
fn model_json_layout_is_fixed() {
    let doc = Doc {
        name: "x".into(),
        elements: vec![
            Elem {
                id: 1,
                label: "a".into(),
                size: [1.0, 2.5, 3.0],
            },
            Elem {
                id: 2,
                label: "b".into(),
                size: [0.1, 0.0, -0.0],
            },
        ],
        joints: vec![],
        values: vec![],
        unknown: BTreeMap::new(),
    };
    let text = String::from_utf8(format().model_json(&doc).unwrap()).unwrap();
    let expected = "{\n\"format\": \"fratocad\",\n\"version\": 1,\n\"unit\": \"mm\",\n\"elements\": [\n{\"id\":1,\"label\":\"a\",\"size\":[1.0,2.5,3.0]},\n{\"id\":2,\"label\":\"b\",\"size\":[0.1,0.0,-0.0]}\n],\n\"joints\": [],\n\"name\": \"x\",\n\"values\": []\n}\n";
    assert_eq!(text, expected);
}

#[test]
fn extreme_numbers_round_trip_exactly() {
    let values = vec![
        f64::MAX,
        f64::MIN,
        f64::MIN_POSITIVE,
        5e-324,
        -5e-324,
        -0.0,
        0.0,
        0.1,
        1.0 / 3.0,
        1e21,
        1e-7,
        123_456_789.123_456_79,
        9_007_199_254_740_993.0,
        std::f64::consts::PI,
        2.225_073_858_507_201e-308,
    ];
    let mut doc = sample();
    doc.values = values.clone();
    let integers = json!([u64::MAX, i64::MIN]);
    doc.unknown.insert("big".into(), integers.clone());
    let bytes = format().to_bytes(&Package::new(doc)).unwrap();
    let loaded = format().from_bytes::<Doc>(&bytes).unwrap();
    assert_eq!(loaded.package.document.unknown["big"], integers);
    assert_eq!(loaded.package.document.values.len(), values.len());
    for (a, b) in loaded.package.document.values.iter().zip(&values) {
        assert_eq!(a.to_bits(), b.to_bits());
    }
}

fn v1_to_v2(mut value: Value) -> Result<Value, Message> {
    let title = value
        .get("title")
        .cloned()
        .ok_or_else(|| Message::new("no title", "kein Titel"))?;
    if let Some(map) = value.as_object_mut() {
        map.remove("title");
        map.insert("name".into(), title);
    }
    Ok(value)
}

fn v2_to_v3(mut value: Value) -> Result<Value, Message> {
    if let Some(map) = value.as_object_mut() {
        map.insert(
            "elements".into(),
            json!([{"id": 1, "label": "neu", "size": [1.0, 2.0, 3.0]}]),
        );
        map.insert("joints".into(), json!([]));
        map.insert("values".into(), json!([]));
    }
    Ok(value)
}

#[test]
fn upgrade_chain_over_two_versions() {
    let steps: [UpgradeStep; 2] = [v1_to_v2, v2_to_v3];
    let format = Format::new(&steps);
    assert_eq!(format.current_version(), 3);
    let archive = zip_of(&[(
        "model.json",
        &model(1, "\"title\":\"Altes Haus\",\"extra\":5"),
    )]);
    let loaded = format.from_bytes::<Doc>(&archive).unwrap();
    assert_eq!(loaded.source_version, 1);
    assert!(loaded.was_upgraded(&format));
    assert_eq!(loaded.package.document.name, "Altes Haus");
    assert_eq!(loaded.package.document.elements.len(), 1);
    assert_eq!(
        loaded.package.document.unknown.get("extra"),
        Some(&json!(5))
    );
    // From version 2 only the second step runs.
    let archive = zip_of(&[("model.json", &model(2, "\"name\":\"B\""))]);
    let loaded = format.from_bytes::<Doc>(&archive).unwrap();
    assert_eq!(loaded.source_version, 2);
    assert_eq!(loaded.package.document.name, "B");
    // Saving writes the current version.
    let bytes = format.to_bytes(&loaded.package).unwrap();
    let again = format.from_bytes::<Doc>(&bytes).unwrap();
    assert_eq!(again.source_version, 3);
}

#[test]
fn failing_upgrade_step_is_reported() {
    let steps: [UpgradeStep; 1] = [v1_to_v2];
    let archive = zip_of(&[("model.json", &model(1, "\"other\":1"))]);
    let error = Format::new(&steps).from_bytes::<Doc>(&archive).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Upgrade);
    assert!(error.message().de.contains("kein Titel"));
}

#[test]
fn newer_version_is_refused_with_its_number() {
    let archive = zip_of(&[("model.json", &model(42, "\"name\":\"x\""))]);
    let error = format().from_bytes::<Doc>(&archive).unwrap_err();
    assert_eq!(
        error.kind(),
        ErrorKind::NewerVersion {
            found: 42,
            supported: 1
        }
    );
    assert!(error.message().en.contains("42"));
    assert!(error.message().de.contains("42"));
}

#[test]
fn wrong_or_missing_header_is_refused() {
    let no_marker = zip_of(&[("model.json", b"{\"version\":1}")]);
    assert_eq!(
        kind(format().from_bytes::<Doc>(&no_marker)),
        ErrorKind::Invalid
    );
    let inches = zip_of(&[(
        "model.json",
        b"{\"format\":\"fratocad\",\"version\":1,\"unit\":\"in\"}",
    )]);
    assert_eq!(
        kind(format().from_bytes::<Doc>(&inches)),
        ErrorKind::Invalid
    );
    let no_model = zip_of(&[("other.txt", b"x")]);
    assert_eq!(
        kind(format().from_bytes::<Doc>(&no_model)),
        ErrorKind::Invalid
    );
    let not_json = zip_of(&[("model.json", b"nope")]);
    assert_eq!(
        kind(format().from_bytes::<Doc>(&not_json)),
        ErrorKind::Invalid
    );
    let array = zip_of(&[("model.json", b"[1]")]);
    assert_eq!(kind(format().from_bytes::<Doc>(&array)), ErrorKind::Invalid);
}

#[test]
fn reserved_fields_and_non_objects_cannot_be_written() {
    let mut doc = sample();
    doc.unknown.insert("version".into(), json!(9));
    assert_eq!(
        kind(format().to_bytes(&Package::new(doc))),
        ErrorKind::Serialize
    );
    assert_eq!(kind(format().model_json(&vec![1, 2])), ErrorKind::Serialize);
}

// Hostile input ---------------------------------------------------------------------------

fn small_zip(names: &[&str]) -> Vec<u8> {
    let mut entries: Vec<(&str, Vec<u8>)> = vec![(
        "model.json",
        model(
            1,
            "\"name\":\"x\",\"elements\":[],\"joints\":[],\"values\":[]",
        ),
    )];
    for name in names {
        entries.push((name, name.as_bytes().to_vec()));
    }
    let refs: Vec<(&str, &[u8])> = entries.iter().map(|(n, d)| (*n, d.as_slice())).collect();
    zip_of(&refs)
}

/// Replaces every occurrence of `from` by `to` (same length) in the raw archive bytes.
fn patch(mut bytes: Vec<u8>, from: &str, to: &str) -> Vec<u8> {
    assert_eq!(from.len(), to.len());
    let from = from.as_bytes();
    let mut found = 0;
    let mut i = 0;
    while i + from.len() <= bytes.len() {
        if &bytes[i..i + from.len()] == from {
            bytes[i..i + from.len()].copy_from_slice(to.as_bytes());
            found += 1;
            i += from.len();
        } else {
            i += 1;
        }
    }
    assert!(found >= 2, "name appears in local and central header");
    bytes
}

#[test]
fn hostile_entry_names_are_refused() {
    let cases = [
        ("bodies/xxxxxx", "../evilxxxxxx"),
        ("bodies/xxxxxx", "bodies/../xxx"),
        ("bodies/xxxxxx", "/etc/passwdxx"),
        ("bodies/xxxxxx", "C:/evil.txtxx"),
        ("bodies/xxxxxx", "bodies\\evilxx"),
        ("bodies/xxxxxx", "bodies//evilx"),
        ("bodies/xxxxxx", "CON/xxxxxxxxx"),
        ("bodies/xxxxxx", "bodies/a.bxx."),
    ];
    for (from, to) in cases {
        let bytes = patch(small_zip(&[from]), from, to);
        let error = format().from_bytes::<Doc>(&bytes).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidName, "{to}");
    }
}

#[test]
fn duplicate_names_are_refused() {
    let bytes = patch(
        small_zip(&["attachments/aa", "attachments/ab"]),
        "attachments/ab",
        "attachments/aa",
    );
    assert_eq!(
        kind(format().from_bytes::<Doc>(&bytes)),
        ErrorKind::InvalidName
    );
    let bytes = patch(
        small_zip(&["attachments/aa", "attachments/ab"]),
        "attachments/ab",
        "Attachments/aa",
    );
    assert_eq!(
        kind(format().from_bytes::<Doc>(&bytes)),
        ErrorKind::InvalidName
    );
}

#[test]
fn file_used_as_folder_is_refused() {
    let bytes = small_zip(&["attachments", "attachments/x"]);
    assert_eq!(
        kind(format().from_bytes::<Doc>(&bytes)),
        ErrorKind::InvalidName
    );
}

#[test]
fn bad_names_cannot_be_written() {
    for name in ["../x", "/abs", "C:/x", "a\\b", "model.json", ""] {
        let mut package = Package::new(sample());
        package.extras.insert(name.to_owned(), vec![1]);
        assert_eq!(
            kind(format().to_bytes(&package)),
            ErrorKind::InvalidName,
            "{name:?}"
        );
    }
}

#[test]
fn the_ratio_counts_for_all_entries_together() {
    let model = model(
        1,
        "\"name\":\"x\",\"elements\":[],\"joints\":[],\"values\":[]",
    );
    // Zeros shrink to about a thousandth. Up to 32 MiB in all they are taken, however many entries hold them.
    for (sizes, opens) in [
        (&[64][..], false),
        (&[16, 15][..], true),
        (&[16, 16, 16][..], false),
    ] {
        let zeros = vec![0u8; 64 << 20];
        let names: Vec<String> = (0..sizes.len()).map(|n| format!("bodies/{n}")).collect();
        let bodies = names.iter().zip(sizes);
        let bodies = bodies.map(|(name, mib)| (name.as_str(), &zeros[..mib << 20]));
        let entries: Vec<_> = std::iter::once(("model.json", &model[..]))
            .chain(bodies)
            .collect();
        let read = format().from_bytes::<Doc>(&zip_of(&entries));
        assert_eq!(read.is_ok(), opens, "{sizes:?}");
        if !opens {
            assert_eq!(kind(read), ErrorKind::LimitExceeded, "{sizes:?}");
        }
    }
}

#[test]
fn size_count_and_unpacked_limits() {
    let bytes = small_zip(&["attachments/a", "attachments/b", "attachments/c"]);
    let limits = |f: fn(&mut Limits)| {
        let mut l = Limits::default();
        f(&mut l);
        Format::new(&[]).with_limits(l)
    };
    assert!(format().from_bytes::<Doc>(&bytes).is_ok());
    let tiny = limits(|l| l.max_archive_bytes = 100);
    assert_eq!(
        kind(tiny.from_bytes::<Doc>(&bytes)),
        ErrorKind::LimitExceeded
    );
    let few = limits(|l| l.max_entries = 3);
    assert_eq!(
        kind(few.from_bytes::<Doc>(&bytes)),
        ErrorKind::LimitExceeded
    );
    let small = limits(|l| l.max_unpacked_bytes = 50);
    assert_eq!(
        kind(small.from_bytes::<Doc>(&bytes)),
        ErrorKind::LimitExceeded
    );
    let short = limits(|l| l.max_model_bytes = 10);
    assert_eq!(
        kind(short.from_bytes::<Doc>(&bytes)),
        ErrorKind::LimitExceeded
    );
}

/// `model.json` may be larger than what is free if the archive is large as well.
#[test]
fn the_size_of_a_model_is_limited_by_the_length_of_its_archive() {
    let limited = Format::new(&[]).with_limits(Limits {
        free_model_bytes: 10_000,
        max_model_ratio: 5,
        max_model_bytes: 40_000,
        ..Limits::default()
    });
    let mut rng = Rng(7);
    let mut mixed = |n: usize| -> String {
        (0..n)
            .map(|_| char::from(b'a' + rng.below(26) as u8))
            .collect()
    };
    let folder = tempfile::tempdir().unwrap();
    // The text, whether it fits into an archive and into a folder.
    let cases = [
        ("a".repeat(8_000), true, true),
        ("a".repeat(20_000), false, true),
        (mixed(20_000), true, true),
        (mixed(50_000), false, false),
    ];
    for (row, (text, in_archive, in_folder)) in cases.into_iter().enumerate() {
        let mut document = sample();
        document.name = text;
        let package = Package::new(document);
        let bytes = format().to_bytes(&package).unwrap();
        assert_eq!(limited.to_bytes(&package).is_ok(), in_archive, "{row}");
        let read = limited.from_bytes::<Doc>(&bytes);
        assert_eq!(read.is_ok(), in_archive, "{row}");
        if !in_archive {
            assert_eq!(kind(read), ErrorKind::LimitExceeded, "{row}");
        }
        let root = folder.path().join(row.to_string());
        assert_eq!(
            limited.save_folder(&root, &package).is_ok(),
            in_folder,
            "{row}"
        );
        format().save_folder(&root, &package).unwrap();
        assert_eq!(
            limited.load_folder::<Doc>(&root).is_ok(),
            in_folder,
            "{row}"
        );
    }
    // What the directory claims is refused before anything is unpacked: else it were damaged.
    let mut bytes = small_zip(&[]);
    let entry = bytes.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    bytes[entry + 24..entry + 28].copy_from_slice(&20_000_u32.to_le_bytes());
    assert_eq!(
        kind(limited.from_bytes::<Doc>(&bytes)),
        ErrorKind::LimitExceeded
    );
}

#[test]
fn forged_entry_count_is_refused_before_reading() {
    let mut bytes = small_zip(&[]);
    let n = bytes.len();
    // End record: 22 bytes without comment; total entries at offset 10, per disk at 8.
    bytes[n - 22 + 8] = 0xF0;
    bytes[n - 22 + 9] = 0xEA;
    bytes[n - 22 + 10] = 0xF0;
    bytes[n - 22 + 11] = 0xEA;
    assert_eq!(
        kind(format().from_bytes::<Doc>(&bytes)),
        ErrorKind::LimitExceeded
    );
}

#[test]
fn deep_json_is_refused() {
    let deep = format!("\"a\":{}1{}", "[".repeat(5000), "]".repeat(5000));
    let bytes = zip_of(&[("model.json", &model(1, &deep))]);
    assert_eq!(
        kind(format().from_bytes::<Doc>(&bytes)),
        ErrorKind::LimitExceeded
    );
    // Brackets inside strings do not count.
    let text = format!(
        "\"name\":\"{}\",\"elements\":[],\"joints\":[],\"values\":[]",
        "[".repeat(5000)
    );
    let bytes = zip_of(&[("model.json", &model(1, &text))]);
    assert!(format().from_bytes::<Doc>(&bytes).is_ok());
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[test]
fn damaged_and_random_input_never_panics() {
    let valid = format().to_bytes(&package()).unwrap();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    // Truncations: every length of the first and last 300 bytes and random ones.
    for len in (0..300).chain(valid.len().saturating_sub(300)..valid.len()) {
        assert!(
            format().from_bytes::<Doc>(&valid[..len]).is_err(),
            "truncated at {len}"
        );
    }
    for _ in 0..400 {
        let len = rng.below(valid.len());
        assert!(format().from_bytes::<Doc>(&valid[..len]).is_err());
    }
    // Flipped bytes.
    for _ in 0..800 {
        let mut bytes = valid.clone();
        for _ in 0..=rng.below(8) {
            let at = rng.below(bytes.len());
            bytes[at] ^= 1 << rng.below(8);
        }
        let _ = format().from_bytes::<Doc>(&bytes);
    }
    // Random bytes, with and without a zip signature.
    for i in 0..400 {
        let len = rng.below(2000);
        let mut bytes: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        if i % 2 == 0 {
            bytes.splice(0..0, *b"PK\x03\x04");
        }
        let _ = format().from_bytes::<Doc>(&bytes);
    }
    // Damaged model.json inside a valid archive.
    let text = String::from_utf8(format().model_json(&sample()).unwrap()).unwrap();
    for _ in 0..300 {
        let mut json = text.clone().into_bytes();
        for _ in 0..=rng.below(5) {
            let at = rng.below(json.len());
            json[at] = rng.next() as u8;
        }
        let _ = format().from_bytes::<Doc>(&zip_of(&[("model.json", &json)]));
    }
}

// Files and folders -----------------------------------------------------------------------

#[test]
fn saving_replaces_the_file_and_loading_gives_everything_back() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Mein Projekt äöü ß");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("Dachstuhl Größe.frato");
    format().save(&path, &Package::new(sample())).unwrap();
    format().save(&path, &package()).unwrap();
    let loaded = format().load::<Doc>(&path).unwrap();
    assert_eq!(loaded.package, package());
    assert_eq!(loaded.source_version, 1);
    assert!(!loaded.was_upgraded(&format()));
    let mut names: Vec<_> = fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    // No temporary file is left; the first version stays as the .bak of the second.
    assert_eq!(
        names,
        ["Dachstuhl Größe.frato", "Dachstuhl Größe.frato.bak"]
    );
    let kept = format()
        .load::<Doc>(&folder.join("Dachstuhl Größe.frato.bak"))
        .unwrap();
    assert_eq!(kept.package, Package::new(sample()));

    // Half a file: the words are for somebody who draws, and say where the version before is.
    let whole = fs::read(&path).unwrap();
    fs::write(&path, &whole[..whole.len() / 2]).unwrap();
    let error = format().load::<Doc>(&path).unwrap_err();
    let told = &error.message().de;
    assert!(
        told.contains("beschädigt") && told.contains("Größe.frato.bak"),
        "{told}"
    );
    assert!(!told.to_lowercase().contains("zip"), "{told}");
}

#[cfg(windows)]
#[test]
fn target_open_in_another_program_gives_a_clear_error() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("offen.frato");
    format().save(&path, &package()).unwrap();
    let before = fs::read(&path).unwrap();
    // Another program: opened for reading, deletion and renaming not shared.
    let holder = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&path)
        .unwrap();
    let error = format().save(&path, &Package::new(sample())).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::FileLocked);
    assert!(error.message().de.contains("geöffnet"));
    drop(holder);
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    format().save(&path, &Package::new(sample())).unwrap();
}

#[test]
fn folder_round_trip_matches_the_archive() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Projekt Ü");
    format().save_folder(&root, &package()).unwrap();
    assert!(root.join("model.json").is_file());
    assert!(root.join("bodies").join("abc.step").is_file());
    let loaded = format().load_folder::<Doc>(&root).unwrap();
    assert_eq!(loaded.package, package());
    // The folder's model.json is the archive's model.json.
    let model_json = fs::read(root.join("model.json")).unwrap();
    assert_eq!(model_json, format().model_json(&sample()).unwrap());
}

#[test]
fn folder_save_keeps_foreign_files_and_removes_stale_bodies() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("p");
    format().save_folder(&root, &package()).unwrap();
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::write(root.join(".git").join("HEAD"), "ref").unwrap();
    let mut smaller = package();
    smaller.extras.remove("bodies/abc.step");
    format().save_folder(&root, &smaller).unwrap();
    assert!(!root.join("bodies").join("abc.step").exists());
    assert!(root.join(".git").join("HEAD").is_file());
    // Nor do they get into the drawing when the folder is read.
    let loaded = format().load_folder::<Doc>(&root).unwrap();
    assert_eq!(loaded.package, smaller);
}

#[test]
fn folder_limits_apply() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("p");
    format().save_folder(&root, &package()).unwrap();
    let limits = Limits {
        max_unpacked_bytes: 10,
        ..Limits::default()
    };
    let error = Format::new(&[])
        .with_limits(limits)
        .load_folder::<Doc>(&root)
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::LimitExceeded);
    let limits = Limits {
        max_entries: 2,
        ..Limits::default()
    };
    let error = Format::new(&[])
        .with_limits(limits)
        .load_folder::<Doc>(&root)
        .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::LimitExceeded);
}

#[test]
fn loading_a_missing_file_is_an_io_error() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        kind(format().load::<Doc>(&dir.path().join("none.frato"))),
        ErrorKind::Io
    );
    assert_eq!(
        kind(format().load_folder::<Doc>(&dir.path().join("none"))),
        ErrorKind::Io
    );
}

#[test]
fn a_model_with_many_equal_parts_opens_again() {
    let mut document = sample();
    document.elements = (0..50_000)
        .map(|_| Elem {
            id: 1,
            label: "Sparren".into(),
            size: [5000.0, 120.0, 240.0],
        })
        .collect();
    let bytes = format().to_bytes(&Package::new(document.clone())).unwrap();
    let loaded = format().from_bytes::<Doc>(&bytes).unwrap();
    assert_eq!(loaded.package.document, document);
}

#[test]
fn a_file_that_could_not_be_opened_again_is_not_written() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("model.frato");
    format().save(&path, &package()).unwrap();
    let before = fs::read(&path).unwrap();
    let all = Limits {
        max_unpacked_bytes: 100,
        ..Limits::default()
    };
    let model = Limits {
        max_model_bytes: 100,
        ..Limits::default()
    };
    for limits in [all, model] {
        let small = Format::new(&[]).with_limits(limits);
        let root = folder.path().join("unpacked");
        for error in [
            small.save(&path, &package()).unwrap_err(),
            small.save_folder(&root, &package()).unwrap_err(),
        ] {
            assert_eq!(error.kind(), ErrorKind::LimitExceeded);
            assert!(error.message().en.starts_with("Not saved"), "{error:?}");
        }
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(!root.exists());
    }
}
