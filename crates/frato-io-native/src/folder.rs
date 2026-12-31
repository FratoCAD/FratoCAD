//! The same content as an unpacked folder (the form for Git).

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::atomic;
use crate::error::{Error, Result};
use crate::limits::Limits;
use crate::names::Collector;

fn shown(path: &Path) -> String {
    path.display().to_string()
}

/// Reads all files below `root` except those of Git (`.git`, `.gitignore`). Links are refused; counts and
/// sizes are checked first.
pub(crate) fn read(root: &Path, limits: &Limits) -> Result<Collector> {
    let mut collector = Collector::new(*limits);
    let mut pending: Vec<(PathBuf, String)> = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = pending.pop() {
        let listing =
            fs::read_dir(&dir).map_err(|e| Error::io("read", "gelesen", &shown(&dir), &e))?;
        for item in listing {
            let item = item.map_err(|e| Error::io("read", "gelesen", &shown(&dir), &e))?;
            let path = item.path();
            let file_name = item.file_name();
            let Some(part) = file_name.to_str() else {
                return Err(Error::name(
                    &file_name.to_string_lossy(),
                    "not valid text",
                    "kein gültiger Text",
                ));
            };
            // What Git keeps beside the drawing is not part of it.
            if prefix.is_empty() && part.starts_with(".git") {
                continue;
            }
            let name = if prefix.is_empty() {
                part.to_owned()
            } else {
                format!("{prefix}/{part}")
            };
            let meta = fs::symlink_metadata(&path)
                .map_err(|e| Error::io("read", "gelesen", &shown(&path), &e))?;
            let kind = meta.file_type();
            collector.register(&name)?;
            if kind.is_symlink() {
                return Err(Error::name(
                    &name,
                    "links are not followed",
                    "Verknüpfungen werden nicht verfolgt",
                ));
            } else if kind.is_dir() {
                pending.push((path, name));
            } else if kind.is_file() {
                let size = meta.len();
                collector.reserve(&name, size)?;
                let mut data = Vec::new();
                fs::File::open(&path)
                    .and_then(|file| file.take(size.saturating_add(1)).read_to_end(&mut data))
                    .map_err(|e| Error::io("read", "gelesen", &shown(&path), &e))?;
                if data.len() as u64 > size {
                    return Err(Error::invalid(
                        format!("File '{name}' changed while reading"),
                        format!("Die Datei „{name}“ wurde beim Lesen verändert"),
                    ));
                }
                collector.insert(name, data);
            }
        }
    }
    crate::names::check_conflicts(collector.files.keys().map(String::as_str))?;
    Ok(collector)
}

/// Writes `model` and `extras` into `root`. Every file is replaced atomically; `model.json` is
/// written last. Files under `bodies/` and `attachments/` that are no longer part of the package
/// are removed; everything else in the folder (such as `.git`) is left alone.
pub(crate) fn write(root: &Path, model: &[u8], extras: &BTreeMap<String, Vec<u8>>) -> Result<()> {
    fs::create_dir_all(root).map_err(|e| Error::io("create", "angelegt", &shown(root), &e))?;
    for (name, data) in extras {
        let path = root.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| Error::io("create", "angelegt", &shown(parent), &e))?;
        }
        atomic::write_file(&path, data)?;
    }
    atomic::write_file(&root.join(crate::archive::MODEL), model)?;
    for managed in ["bodies", "attachments"] {
        remove_stale(&root.join(managed), managed, extras);
    }
    Ok(())
}

/// Best effort: a leftover file is harmless, so failures are ignored.
fn remove_stale(dir: &Path, prefix: &str, extras: &BTreeMap<String, Vec<u8>>) {
    let Ok(listing) = fs::read_dir(dir) else {
        return;
    };
    for item in listing.flatten() {
        let Some(part) = item.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let name = format!("{prefix}/{part}");
        let Ok(kind) = item.file_type() else { continue };
        if kind.is_dir() {
            remove_stale(&item.path(), &name, extras);
        } else if kind.is_file() && !extras.contains_key(&name) {
            let _ = fs::remove_file(item.path());
        }
    }
}
