//! Reads many cadwork files and prints numbers about them, no texts: versions, kinds of elements,
//! links, visibility, and the notes a user would see.
//!
//! `cargo run --release -p frato-io-cadwork --example overview [folder or file...]`, without an
//! argument every file below `FRATOCAD_SAMPLES`. With `--solids folder` the solids are written there,
//! for the survey of `frato-io-acis`.

use std::collections::BTreeMap;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::Instant;

use frato_io_cadwork::{CadworkFile, Element};

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let mut solids = None;
    if arguments
        .first()
        .is_some_and(|first| first == Path::new("--solids"))
    {
        solids = arguments.get(1).cloned();
        arguments.drain(..arguments.len().min(2));
    }
    if arguments.is_empty() {
        let root = std::env::var_os("FRATOCAD_SAMPLES").ok_or("name a folder")?;
        arguments.push(root.into());
    }
    let mut files = Vec::new();
    for path in arguments {
        find(path, &mut files)?;
    }
    files.sort();
    for path in files {
        let bytes = std::fs::read(&path)?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let start = Instant::now();
        match frato_io_cadwork::read(&bytes) {
            Ok(file) => {
                println!("{name}: read in {:.0?}", start.elapsed());
                overview(&file);
                if let (Some(folder), Some(content)) = (&solids, &file.solids) {
                    std::fs::write(folder.join(format!("{name}.sab")), content)?;
                }
            }
            Err(error) => println!("{name}: {error}\n    {}", error.message().en),
        }
    }
    Ok(())
}

fn overview(file: &CadworkFile) {
    let program = file.program.as_ref().map(|program| program.build.as_str());
    println!(
        "    database {:?}, program {program:?}",
        file.database_version
    );
    let count = |what: &dyn Fn(&Element) -> String| {
        let mut counts = BTreeMap::<String, usize>::new();
        for key in file.elements.iter().map(what).filter(|key| !key.is_empty()) {
            *counts.entry(key).or_default() += 1;
        }
        let counts: Vec<String> = counts.iter().map(|(k, n)| format!("{n} {k}")).collect();
        counts.join(", ")
    };
    println!(
        "    kinds: {}",
        count(&|e| {
            let shape = e.section.map(|section| format!("/{:?}", section.shape));
            let raw = (e.raw_type, e.raw_flags, e.raw_envelope);
            format!("{:?}{} {raw:?}", e.kind, shape.unwrap_or_default())
        })
    );
    println!("    seen: {}", count(&|e| format!("{:?}", e.visibility)));
    let mut links = BTreeMap::<String, usize>::new();
    for parent in file.elements.iter().flat_map(|element| &element.parents) {
        let kind = file.element(parent.id).map(|parent| parent.kind);
        *links
            .entry(format!("{:?} of {kind:?}", parent.relation))
            .or_default() += 1;
    }
    println!("    links: {links:?}");
    println!(
        "    filled: {}",
        [
            (
                "name",
                file.elements.iter().filter(|e| e.name.is_some()).count()
            ),
            (
                "group",
                file.elements.iter().filter(|e| e.group.is_some()).count()
            ),
            (
                "subgroup",
                file.elements
                    .iter()
                    .filter(|e| e.subgroup.is_some())
                    .count()
            ),
            (
                "comment",
                file.elements.iter().filter(|e| e.comment.is_some()).count()
            ),
            (
                "article",
                file.elements.iter().filter(|e| e.article.is_some()).count()
            ),
            (
                "production number",
                file.elements
                    .iter()
                    .filter(|e| e.production_number.is_some())
                    .count()
            ),
            (
                "part number",
                file.elements
                    .iter()
                    .filter(|e| e.part_number.is_some())
                    .count()
            ),
            (
                "assembly number",
                file.elements
                    .iter()
                    .filter(|e| e.assembly_number.is_some())
                    .count()
            ),
            (
                "joined",
                file.elements.iter().filter(|e| e.joined.is_some()).count()
            ),
            (
                "body",
                file.elements.iter().filter(|e| e.body.is_some()).count()
            ),
        ]
        .iter()
        .filter(|(_, count)| *count > 0)
        .map(|(what, count)| format!("{count} {what}"))
        .collect::<Vec<_>>()
        .join(", ")
    );
    println!(
        "    ends: {}; user attributes: {}; others: {}",
        count(&|e| {
            let shape = |end: &Option<frato_io_cadwork::EndType>| end.as_ref().map(|end| end.shape);
            match (shape(&e.start_end_type), shape(&e.end_end_type)) {
                (None, None) => String::new(),
                ends => format!("{ends:?}"),
            }
        }),
        count(&|e| {
            let numbers: Vec<i64> = e
                .user_attributes
                .iter()
                .map(|a| i64::from(a.number))
                .collect();
            if numbers.is_empty() {
                String::new()
            } else {
                format!("{numbers:?}")
            }
        }),
        count(&|e| {
            let kinds: Vec<i64> = e.other_attributes.iter().map(|a| a.raw_type).collect();
            if kinds.is_empty() {
                String::new()
            } else {
                format!("{kinds:?}")
            }
        }),
    );
    for note in &file.notes {
        println!("    note: {}", note.en);
    }
}

fn find(path: PathBuf, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if path.is_dir() {
        for entry in std::fs::read_dir(path)? {
            find(entry?.path(), files)?;
        }
    } else if path
        .extension()
        .is_some_and(|end| end == "3d" || end == "3dc")
    {
        files.push(path);
    }
    Ok(())
}
