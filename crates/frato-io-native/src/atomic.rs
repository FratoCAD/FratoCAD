//! Replacing a file without ever leaving it half written.

use crate::paths::{check_output, link};
use frato_command::Message;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::error::{Error, Result};

/// Windows: ERROR_ACCESS_DENIED and ERROR_SHARING_VIOLATION / ERROR_LOCK_VIOLATION.
fn is_locked(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(5 | 32 | 33))
        || error.kind() == io::ErrorKind::PermissionDenied
}

fn shown(path: &Path) -> String {
    path.display().to_string()
}

/// One checked destination. Planning touches no contents and creates no files.
/// Keep these together until the entire set (including format checks) has passed.
#[derive(Debug, PartialEq, Eq)]
pub struct Output {
    requested: PathBuf,
    path: PathBuf,
    parent: PathBuf,
    exists: bool,
    backup: bool,
}

impl Output {
    pub fn plan<'a>(paths: impl IntoIterator<Item = &'a Path>) -> Result<Vec<Self>> {
        let mut seen = std::collections::HashSet::new();
        paths
            .into_iter()
            .map(|path| {
                let output = Self::check(path)?;
                let name = output.path.file_name().ok_or_else(|| changed(path))?;
                if !seen.insert(crate::paths::file_key(&output.parent.join(name))) {
                    return Err(changed(path));
                }
                Ok(output)
            })
            .collect()
    }

    fn check(requested: &Path) -> Result<Self> {
        Self::inspect(requested, false)
    }

    fn inspect(requested: &Path, backup: bool) -> Result<Self> {
        // Do not even resolve an optional backup through a link. Repeat this before placement.
        if backup {
            match fs::symlink_metadata(requested) {
                Ok(meta) if meta.is_file() && !link(&meta) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                _ => return Err(changed(requested)),
            }
        }
        let path = check_output(requested).map_err(|why| {
            Error::new(
                crate::ErrorKind::Io,
                Message::new(
                    why.0,
                    format!("Hier darf nicht geschrieben werden: {}", shown(requested)),
                ),
            )
        })?;
        if backup && path != requested {
            return Err(changed(requested));
        }
        let problem = |error: io::Error| Error::io("write", "geschrieben", &shown(&path), &error);
        let parent = fs::canonicalize(folder(&path)).map_err(problem)?;
        let exists = match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_file() || meta.is_symlink() => {
                if fs::metadata(&path).is_ok_and(|about| about.permissions().readonly()) {
                    return Err(Error::read_only(&shown(&path)));
                }
                true
            }
            Ok(_) => return Err(problem(io::ErrorKind::InvalidInput.into())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            Err(e) => return Err(problem(e)),
        };
        Ok(Self {
            requested: requested.to_owned(),
            path,
            parent,
            exists,
            backup,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn exists(&self) -> bool {
        self.exists
    }

    fn recheck(&self) -> Result<()> {
        if Self::inspect(&self.requested, self.backup)? != *self {
            return Err(changed(&self.requested));
        }
        Ok(())
    }

    pub fn write(self, bytes: &[u8]) -> Result<()> {
        self.write_with(|file| file.write_all(bytes), None)
    }

    /// Pass the synced sibling to the caller's final check so it can exclude
    /// that one entry when counting the contents of the destination folder.
    pub fn write_checked(self, bytes: &[u8], unchanged: impl FnOnce(&Path) -> bool) -> Result<()> {
        self.commit(|file| file.write_all(bytes), None, unchanged)
    }

    fn write_with(
        self,
        fill: impl FnOnce(&mut File) -> io::Result<()>,
        backup: Option<Output>,
    ) -> Result<()> {
        self.commit(fill, backup, |_| true)
    }

    fn commit(
        self,
        fill: impl FnOnce(&mut File) -> io::Result<()>,
        backup: Option<Output>,
        unchanged: impl FnOnce(&Path) -> bool,
    ) -> Result<()> {
        self.recheck()?;
        let target = &self.path;
        // An ordinary file: rename does not clear Windows' temporary-file attribute.
        let mut file = tempfile::Builder::new()
            .make_in(folder(target), |path| File::create_new(path))
            .map_err(|error| {
                if error.kind() == io::ErrorKind::PermissionDenied {
                    Error::no_entry(&shown(folder(target)))
                } else {
                    Error::io("create", "angelegt", &shown(target), &error)
                }
            })?;
        fill(file.as_file_mut())
            .and_then(|()| file.flush())
            .and_then(|()| file.as_file().sync_all())
            .map_err(|error| Error::io("write", "geschrieben", &shown(file.path()), &error))?;
        let mut temp = file.into_temp_path();
        let backup = backup.and_then(|out| keep_previous(target, out));
        let result = self.recheck().and_then(|()| {
            if !unchanged(temp.as_ref()) {
                return Err(changed(target));
            }
            let placed = if self.exists {
                // Unlike persist, rename can replace a file held open with delete sharing.
                fs::rename(&temp, target).map(|()| temp.disable_cleanup(true))
            } else {
                // A last check followed by a replacing rename still has a race.
                temp.persist_noclobber(target).map_err(io::Error::from)
            };
            placed.map_err(|e| {
                if is_locked(&e) {
                    Error::locked(&shown(target))
                } else {
                    Error::io("replace", "ersetzt", &shown(target), &e)
                }
            })
        });
        if result.is_err()
            && let Some(backup) = backup
        {
            forget_backup(target, &backup);
        }
        result
    }
}

fn folder(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn changed(path: &Path) -> Error {
    let name = shown(path);
    Error::new(
        crate::ErrorKind::Io,
        Message::new(
            format!("The file name is no longer free or the destination changed: {name}."),
            format!("Der Dateiname ist nicht mehr frei oder das Ziel hat sich geändert: {name}."),
        ),
    )
}

/// The files whose previous version this program run has already put aside.
static BACKED_UP: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

pub(crate) fn backup_name(target: &Path) -> PathBuf {
    let mut name = target.as_os_str().to_owned();
    name.push(".bak");
    PathBuf::from(name)
}

/// Before the first overwrite of an existing file in this program run, copies it to the same name
/// with `.bak` added, so that one bad save never costs the version the work started from. The
/// copy is a comfort: if it fails, saving goes on. Returns the copy if one was made now.
fn keep_previous(target: &Path, out: Output) -> Option<PathBuf> {
    if !target.is_file() {
        return None;
    }
    let mut done = BACKED_UP.lock().ok()?;
    if done.iter().any(|path| path == target) {
        return None;
    }
    let backup = out.path.clone();
    out.write_with(
        |file| {
            let mut original = File::open(target)?;
            let modified = original.metadata()?.modified()?;
            io::copy(&mut original, file)?;
            file.set_modified(modified)
        },
        None,
    )
    .ok()?;
    done.push(target.to_path_buf());
    Some(backup)
}

/// The save did not happen after all: the copy is not the version that was replaced.
fn forget_backup(target: &Path, backup: &Path) {
    let _ = fs::remove_file(backup);
    if let Ok(mut done) = BACKED_UP.lock() {
        done.retain(|path| path != target);
    }
}

/// The bytes of a file that has no more than this many.
pub fn read_file(path: &Path, most: u64) -> io::Result<Vec<u8>> {
    if !fs::metadata(path)?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut bytes = Vec::new();
    let file = File::open(path)?;
    // Only what is read counts: the file can grow in the meantime.
    let count = file.take(most.saturating_add(1)).read_to_end(&mut bytes)?;
    if u64::try_from(count).is_ok_and(|count| count <= most) {
        Ok(bytes)
    } else {
        Err(io::ErrorKind::FileTooLarge.into())
    }
}

/// Like [`write_file`], and the version that was there stays as `NAME.bak`, once per program run.
pub fn write_file_keeping_previous(target: &Path, bytes: &[u8]) -> Result<()> {
    let output = Output::check(target)?;
    let backup = if output.exists
        && !BACKED_UP
            .lock()
            .is_ok_and(|done| done.contains(&output.path))
    {
        Output::inspect(&backup_name(&output.path), true).ok()
    } else {
        None
    };
    output.write_with(|file| file.write_all(bytes), backup)
}

/// Replaces `target` with `bytes`, or leaves it as it was if anything goes wrong. For exports.
pub fn write_file(target: &Path, bytes: &[u8]) -> Result<()> {
    Output::check(target)?.write(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leftovers(dir: &Path) -> usize {
        fs::read_dir(dir).map(|d| d.count()).unwrap_or(0)
    }

    #[test]
    fn failed_write_keeps_old_file_and_removes_temp() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("a.frato");
        fs::write(&target, b"old").unwrap();
        let result = Output::check(&target).unwrap().write_with(
            |file| {
                file.write_all(b"new but incompl")?;
                Err(io::Error::other("disk full"))
            },
            None,
        );
        assert!(result.is_err());
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert_eq!(leftovers(dir.path()), 1);
    }

    #[test]
    fn a_content_check_can_stop_replacement_after_the_sibling_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("list.csv");
        fs::write(&path, b"610").unwrap();
        let target = Output::check(&path).unwrap();
        let result = target.write_checked(b"630", |sibling| {
            assert_eq!(fs::read(sibling).unwrap(), b"630");
            assert_eq!(leftovers(dir.path()), 2);
            fs::write(&path, b"620").unwrap();
            fs::read(&path).unwrap() == b"610"
        });
        assert!(result.is_err());
        assert_eq!(fs::read(path).unwrap(), b"620");
        assert_eq!(leftovers(dir.path()), 1);
    }

    #[test]
    fn a_new_target_is_not_replaced_during_the_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("list.csv");
        let target = Output::check(&path).unwrap();
        let result = target.write_with(
            |file| {
                file.write_all(b"ours")?;
                fs::write(&path, b"other")
            },
            None,
        );
        assert!(result.is_err());
        assert_eq!(fs::read(path).unwrap(), b"other");
        assert_eq!(leftovers(dir.path()), 1);
    }

    #[cfg(windows)]
    #[test]
    fn replacing_an_open_file_depends_on_delete_sharing() {
        use crate::paths::PathPolicy;
        use std::os::windows::fs::OpenOptionsExt;

        let dir = tempfile::tempdir().unwrap();
        let policy = PathPolicy::none().allow_write(dir.path());
        let target = dir.path().join("list.csv");
        // Read and write are shared in both cases; only the second permits deletion.
        for share in [3, 7] {
            for agent in [false, true] {
                fs::write(&target, b"old").unwrap();
                let held = File::options()
                    .read(true)
                    .share_mode(share)
                    .open(&target)
                    .unwrap();
                let save = || write_file(&target, b"new");
                let result = if agent { policy.during(save) } else { save() };
                if share == 7 {
                    result.unwrap();
                    assert_eq!(fs::read(&target).unwrap(), b"new");
                } else {
                    assert_eq!(result.unwrap_err().kind(), crate::ErrorKind::FileLocked);
                    assert_eq!(fs::read(&target).unwrap(), b"old");
                }
                drop(held);
                assert_eq!(leftovers(dir.path()), 1);
            }
        }
    }

    #[test]
    fn the_previous_version_is_kept_once_per_run() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("a.frato");
        let backup = dir.path().join("a.frato.bak");
        write_file_keeping_previous(&target, b"first").unwrap();
        assert!(!backup.exists(), "nothing to keep for a new file");
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
        File::options()
            .write(true)
            .open(&target)
            .unwrap()
            .set_modified(old)
            .unwrap();
        write_file_keeping_previous(&target, b"second").unwrap();
        write_file_keeping_previous(&target, b"third").unwrap();
        // The .bak holds the version from before this run's first overwrite, not the last one.
        assert_eq!(fs::read(&backup).unwrap(), b"first");
        assert_eq!(fs::metadata(&backup).unwrap().modified().unwrap(), old);
        assert_eq!(fs::read(&target).unwrap(), b"third");
    }

    #[test]
    fn a_protected_file_is_named_as_such_and_stays() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("a.frato");
        fs::write(&target, b"old").unwrap();
        let mut rights = fs::metadata(&target).unwrap().permissions();
        rights.set_readonly(true);
        fs::set_permissions(&target, rights.clone()).unwrap();
        for write in [write_file, write_file_keeping_previous] {
            let error = write(&target, b"new").unwrap_err();
            assert!(error.message().de.contains("schreibgeschützt"), "{error}");
        }
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert_eq!(leftovers(dir.path()), 1);
        // Windows deletes no protected file, and the folder has to go.
        #[expect(clippy::permissions_set_readonly_false, reason = "a file of this test")]
        rights.set_readonly(false);
        fs::set_permissions(&target, rights).unwrap();
    }

    #[test]
    fn targets_that_cannot_be_files_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.csv");
        let other = dir.path().join("A.csv");
        assert!(Output::plan([a.as_path(), other.as_path()]).is_err());
        assert!(write_file(dir.path(), b"x").is_err());
        assert!(write_file(&dir.path().join("missing").join("a.frato"), b"x").is_err());
        assert_eq!(leftovers(dir.path()), 0);
    }
}
