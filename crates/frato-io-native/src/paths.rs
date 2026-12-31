//! File names from agents and from drawings.
//!
//! The caller names the folders. Everything else is refused: relative paths, `..`, links that
//! lead out of a folder, device names, UNC and verbatim paths, alternate data streams and names
//! that Windows would change on the way (trailing dots or spaces). A path is checked on its
//! canonical form, and the command receives that canonical form, not the text the agent sent.
//! The default policy allows no folder at all.

use std::{
    fs,
    path::{Component, Path, PathBuf, Prefix},
};

pub use frato_command::PathAccess as Access;

/// Compare one character at a time: Windows does not expand ß into SS in a file name.
pub fn file_key(path: &Path) -> String {
    path.to_string_lossy()
        .chars()
        .map(|c| {
            if c == '\\' {
                return '/';
            }
            // Windows keeps dotless i and long s distinct from I and S.
            if matches!(c, 'ı' | 'ſ') {
                return c;
            }
            let mut upper = c.to_uppercase();
            let first = upper.next().unwrap_or(c);
            if upper.next().is_none() { first } else { c }
        })
        .collect()
}

/// Folders that agents may read from and write to. Both lists are empty by default.
#[derive(Debug, Clone, Default)]
pub struct PathPolicy {
    read: Vec<Root>,
    write: Vec<Root>,
}

/// Keep the drive spelling for instructions: an agent may not supply the UNC
/// name Windows returns when resolving an allowed mapped drive.
#[derive(Debug, Clone)]
struct Root {
    real: PathBuf,
    shown: String,
}

impl Root {
    fn new(folder: &Path) -> Option<Self> {
        let real = fs::canonicalize(folder).ok()?;
        let shown = if is_share(&real) {
            std::path::absolute(folder).unwrap_or_else(|_| folder.to_owned())
        } else {
            strip_verbatim(real.clone())
        };
        Some(Self {
            real,
            shown: shown.to_string_lossy().into_owned(),
        })
    }
}

fn is_share(path: &Path) -> bool {
    matches!(path.components().next(), Some(Component::Prefix(prefix))
        if matches!(prefix.kind(), Prefix::VerbatimUNC(..)))
}

/// Compare canonical components, never a string prefix. The user chose the root;
/// only its descendants have to be ordinary file names.
fn below(path: &Path, roots: &[Root]) -> Result<(), &'static str> {
    let relative = roots
        .iter()
        .find_map(|root| path.strip_prefix(&root.real).ok())
        .ok_or("the path lies outside the allowed folders.")?;
    if !relative.as_os_str().is_empty() {
        validated(
            relative.to_str().ok_or("the path is not valid text.")?,
            Source::Drawing,
        )?;
    }
    Ok(())
}

/// Why a path was refused. The text is meant for the agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathRefused(pub String);

impl std::fmt::Display for PathRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PathRefused {}

fn refuse<T>(text: impl Into<String>) -> Result<T, PathRefused> {
    Err(PathRefused(text.into()))
}

const MAX_PATH_TEXT: usize = 1024;

thread_local! {
    static REACH: std::cell::RefCell<Option<PathPolicy>> = const { std::cell::RefCell::new(None) };
}

/// Only synchronous command dispatch is scoped. A writer must not defer work to another thread.
pub(crate) fn check_output(path: &Path) -> Result<PathBuf, PathRefused> {
    REACH.with_borrow(|policy| match policy {
        Some(policy) => {
            let text = path
                .to_str()
                .ok_or_else(|| PathRefused("Invalid path.".into()))?;
            policy.resolve(text, Access::Write, true)
        }
        None => Ok(path.to_owned()),
    })
}

impl PathPolicy {
    /// Apply the same reach to implicit and derived outputs inside one synchronous host call.
    /// Install this on the host thread, not on the async thread awaiting the result.
    pub fn during<T>(&self, execute: impl FnOnce() -> T) -> T {
        struct Reset(Option<PathPolicy>);
        impl Drop for Reset {
            fn drop(&mut self) {
                REACH.set(self.0.take());
            }
        }
        let _reset = Reset(REACH.replace(Some(self.clone())));
        execute()
    }

    /// No folder allowed.
    pub fn none() -> Self {
        Self::default()
    }

    /// Allows reading below `folder`. The folder must exist; if it cannot be resolved it is left
    /// out, so a wrong setting never opens more than intended.
    pub fn allow_read(mut self, folder: impl AsRef<Path>) -> Self {
        if let Some(path) = Root::new(folder.as_ref()) {
            self.read.push(path);
        }
        self
    }

    /// Allows writing (and reading) below `folder`.
    pub fn allow_write(mut self, folder: impl AsRef<Path>) -> Self {
        if let Some(path) = Root::new(folder.as_ref()) {
            self.read.push(path.clone());
            self.write.push(path);
        }
        self
    }

    pub fn is_empty(&self) -> bool {
        self.read.is_empty() && self.write.is_empty()
    }

    /// The folders for reading, as text for the instructions.
    pub fn read_folders(&self) -> Vec<String> {
        self.read.iter().map(|root| root.shown.clone()).collect()
    }

    pub fn write_folders(&self) -> Vec<String> {
        self.write.iter().map(|root| root.shown.clone()).collect()
    }

    /// Checks `text` and returns the canonical path to hand to the command.
    pub fn check(&self, text: &str, access: Access) -> Result<PathBuf, PathRefused> {
        self.resolve(text, access, false)
    }

    fn resolve(&self, text: &str, access: Access, internal: bool) -> Result<PathBuf, PathRefused> {
        let folders = match access {
            Access::Read => &self.read,
            Access::Write | Access::Folder => &self.write,
        };
        if folders.is_empty() {
            return refuse(match access {
                Access::Read => {
                    "Reading files is off: the user has not allowed any folder for agents."
                }
                Access::Write | Access::Folder => {
                    "Writing files is off: the user has not allowed any folder for agents to write to."
                }
            });
        }
        let hint = format!(
            "Give an absolute path inside one of these folders: {}.",
            folders
                .iter()
                .map(|root| root.shown.clone())
                .collect::<Vec<_>>()
                .join("; ")
        );
        let refused = |reason: &str| PathRefused(format!("Path refused: {reason} {hint}"));

        let path = Path::new(text);
        // Only a command already running on the host can supply a resolved share.
        // Check its root before I/O, then check the result again after resolving links.
        if internal && is_share(path) {
            below(path, folders).map_err(refused)?;
        } else {
            validated(text, Source::Agent).map_err(refused)?;
        }
        let canonical = match access {
            Access::Read | Access::Folder => match fs::canonicalize(path) {
                Ok(canonical) => canonical,
                Err(_) => {
                    return Err(refused(
                        "the file or folder does not exist or cannot be reached.",
                    ));
                }
            },
            Access::Write => canonical_for_write(path).map_err(|reason| refused(&reason))?,
        };
        below(&canonical, folders).map_err(refused)?;
        match access {
            Access::Read => {
                if !canonical.is_file() {
                    return Err(refused("it is not a file."));
                }
            }
            Access::Folder => {
                if !canonical.is_dir() {
                    return Err(refused("it is not a folder."));
                }
            }
            Access::Write => {
                if let Ok(meta) = fs::symlink_metadata(&canonical)
                    && (meta.file_type().is_symlink() || !meta.is_file())
                {
                    return Err(refused("the target exists and is not an ordinary file."));
                }
            }
        }
        let path = strip_verbatim(canonical);
        let text = path
            .to_str()
            .ok_or_else(|| refused("the path is not valid text."))?;
        if !is_share(&path) {
            validated(text, Source::Agent).map_err(refused)?;
        } else if text.len() > MAX_PATH_TEXT {
            return Err(refused("the path is too long."));
        }
        Ok(path)
    }
}

/// The canonical form of a file that may not exist yet: its folder is resolved, the name is kept.
fn canonical_for_write(path: &Path) -> Result<PathBuf, String> {
    let Some(name) = path.file_name() else {
        return Err("the path names no file.".into());
    };
    let Some(parent) = path.parent() else {
        return Err("the path names no file.".into());
    };
    let parent = fs::canonicalize(parent)
        .map_err(|_| "the folder does not exist or cannot be reached.".to_string())?;
    if !parent.is_dir() {
        return Err("the folder does not exist.".into());
    }
    let target = parent.join(name);
    // An existing target is resolved too, so that a link in the folder cannot lead out of it.
    match fs::symlink_metadata(&target) {
        Ok(_) => {
            fs::canonicalize(&target).map_err(|_| "the target cannot be resolved.".to_string())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(target),
        Err(_) => Err("the target cannot be checked.".into()),
    }
}

#[derive(Clone, Copy)]
enum Source {
    Agent,
    Drawing,
}

fn validated(text: &str, source: Source) -> Result<&Path, &'static str> {
    if text.is_empty() || text.len() > MAX_PATH_TEXT {
        return Err("the path is empty or too long.");
    }
    if text.chars().any(|c| {
        c.is_control()
            || matches!(c,
        '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{206f}')
    }) {
        return Err("the path contains control or direction characters.");
    }
    let path = Path::new(text);
    let separator = ['/', '\\'];
    if text
        .strip_prefix(separator)
        .is_some_and(|rest| rest.starts_with(separator))
    {
        return Err("network paths, device paths and verbatim paths are not allowed.");
    }
    match source {
        Source::Agent if !path.is_absolute() => return Err("the path is not absolute."),
        Source::Drawing if text.starts_with(separator) || text.contains(':') => {
            return Err("the path is not relative to the drawing.");
        }
        _ => {}
    }
    for component in path.components() {
        match component {
            Component::Prefix(prefix) if !matches!(prefix.kind(), Prefix::Disk(_)) => {
                return Err("the drive name is not allowed.");
            }
            Component::ParentDir => return Err("`..` is not allowed."),
            Component::Normal(name) => {
                if let Some(problem) = bad_name(name.to_str().ok_or("invalid path")?) {
                    return Err(problem);
                }
            }
            _ => {}
        }
    }
    Ok(path)
}

#[cfg(windows)]
pub(crate) fn link(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    // Not all reparse points (0x400) are symbolic links.
    meta.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
pub(crate) fn link(meta: &fs::Metadata) -> bool {
    meta.is_symlink()
}

/// Resolve a relative output from an untrusted drawing. Only `folder` is trusted (it may
/// itself be on a share). Reject absolute text before even consulting that folder. Inspect
/// one entry at a time: canonicalizing a whole path first could contact a foreign server.
pub fn drawing_target(folder: &Path, text: &str) -> Result<PathBuf, PathRefused> {
    let invalid = |reason: &str| PathRefused(reason.to_owned());
    let relative = validated(text, Source::Drawing).map_err(invalid)?;
    if relative.file_name().is_none() || text.ends_with(['/', '\\']) {
        return refuse("the path names no file.");
    }
    let root = fs::canonicalize(folder).map_err(|_| invalid("cannot find the drawing folder."))?;
    let mut pending = relative.to_owned();
    for _ in 0..32 {
        let mut path = root.clone();
        let mut parts = pending.components();
        loop {
            let Some(part) = parts.next() else {
                return refuse("the path names no file.");
            };
            if part == Component::CurDir {
                continue;
            }
            path.push(part);
            let last = parts.as_path().as_os_str().is_empty();
            match fs::symlink_metadata(&path) {
                Ok(meta) if link(&meta) => {
                    let dest = fs::read_link(&path).map_err(|_| invalid("unresolved link."))?;
                    let resolved = path
                        .parent()
                        .ok_or_else(|| invalid("invalid link."))?
                        .join(dest);
                    let below = resolved
                        .strip_prefix(&root)
                        .map_err(|_| invalid("link outside the drawing folder."))?;
                    let next = below.join(parts.as_path());
                    validated(
                        next.to_str().ok_or_else(|| invalid("invalid link."))?,
                        Source::Drawing,
                    )
                    .map_err(invalid)?;
                    pending = next;
                    break;
                }
                Ok(meta) if last && meta.is_file() => return Ok(strip_verbatim(path)),
                Ok(meta) if !last && meta.is_dir() => {}
                Err(e) if last && e.kind() == std::io::ErrorKind::NotFound => {
                    return Ok(strip_verbatim(path));
                }
                _ => return refuse("the destination cannot be checked."),
            }
        }
    }
    refuse("too many links in the path.")
}

/// `None` if the name is fine.
fn bad_name(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return Some("a name in the path is empty.");
    }
    if name.contains(':') {
        return Some("`:` in a name (alternate data stream) is not allowed.");
    }
    if name.chars().any(|c| "<>\"|?*/\\".contains(c)) {
        return Some("the name contains characters that Windows does not allow.");
    }
    if name.ends_with(' ') || (name.ends_with('.') && name != "." && name != "..") {
        return Some("a name ends with a dot or a space.");
    }
    // Device names are reserved with any extension: `NUL`, `nul.txt`, `COM1.log`.
    let stem = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    if short_stem(stem) {
        return Some("use the long name instead of a short file name.");
    }
    let upper = stem.to_uppercase();
    let reserved = matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        upper.strip_prefix(prefix).is_some_and(|rest| {
            let mut chars = rest.chars();
            match (chars.next(), chars.next()) {
                (Some(digit), None) => {
                    digit.is_ascii_digit() || matches!(digit, '\u{b9}' | '\u{b2}' | '\u{b3}')
                }
                _ => false,
            }
        })
    });
    if reserved {
        return Some("a device name such as CON, NUL or COM1 is not allowed.");
    }
    None
}

fn short_stem(stem: &str) -> bool {
    stem.len() <= 8
        && stem
            .rsplit_once('~')
            .is_some_and(|(_, n)| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
}

/// The catalogue also checks group and part names before creating any directories.
pub fn agent_short_name(name: &str) -> bool {
    REACH.with_borrow(Option::is_some)
        && short_stem(name.split('.').next().unwrap_or(name).trim_end_matches(' '))
}

/// A drawing named by the user at startup, not text from an agent. Resolve once
/// on opening, so that a later save checks the same absolute destination.
pub fn start_file(path: &Path) -> std::io::Result<PathBuf> {
    fs::canonicalize(path).map(strip_verbatim)
}

fn strip_verbatim(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if Path::new(rest).is_absolute() && !rest.starts_with('\\') => {
            PathBuf::from(rest)
        }
        _ => path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> (tempfile::TempDir, PathPolicy) {
        let dir = tempfile::tempdir().expect("temp dir");
        let policy = PathPolicy::none().allow_write(dir.path());
        (dir, policy)
    }

    #[test]
    fn hostile_names_are_refused() {
        let (dir, policy) = policy();
        let base = dir.path().to_string_lossy().into_owned();
        let hostile = [
            format!("{base}\\safe\u{202e}txt.csv"),
            format!("{base}\\PRICES~1.CSV"),
            format!("{base}\\Com².log"),
            "//server/share/test.csv".to_owned(),
            format!("{base}\\..\\outside.txt"),
            format!("{base}\\sub\\..\\..\\outside.txt"),
            format!("{base}\\nul"),
            format!("{base}\\NUL.txt"),
            format!("{base}\\com1"),
            format!("{base}\\lpt9.log"),
            format!("{base}\\con"),
            format!("{base}\\file.txt:stream"),
            format!("{base}\\file.txt::$DATA"),
            format!("{base}\\trailing."),
            format!("{base}\\trailing "),
            format!("{base}\\what?.txt"),
            "relative\\file.txt".to_string(),
            "file.txt".to_string(),
            String::new(),
            "\\\\server\\share\\file.txt".to_string(),
            "\\\\?\\C:\\Windows\\win.ini".to_string(),
            "\\\\?\\UNC\\server\\share\\x".to_string(),
            "\\\\.\\PhysicalDrive0".to_string(),
            "\\\\.\\C:\\x".to_string(),
            "C:file.txt".to_string(),
            format!("{base}\\a\0b"),
            "C:\\Windows\\win.ini".to_string(),
            format!("{base}\\{}", "a".repeat(2000)),
        ];
        for relative in [
            "../out.csv",
            "COM¹.csv",
            "a.csv:notes",
            "dir./x",
            "bad /x",
            "LOCALE~1/file",
            "X:work.csv",
            "Z:/share/out.csv",
            r"\foo.csv",
            r"\\server\share\x",
            "//server/share/x",
            r"\\?\C:\x",
            "a\u{2067}b",
            &"a".repeat(1025),
        ] {
            assert!(validated(relative, Source::Drawing).is_err(), "{relative}");
        }
        for text in hostile {
            for access in [Access::Read, Access::Write] {
                let result = policy.check(&text, access);
                assert!(result.is_err(), "should be refused: {text:?} ({access:?})");
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn only_a_resolved_drive_may_use_the_allowed_share() {
        let roots = [Root {
            real: PathBuf::from(r"\\?\UNC\server\share\work"),
            shown: r"Z:\work".into(),
        }];
        let policy = PathPolicy {
            write: roots.to_vec(),
            ..Default::default()
        };
        let file = r"\\?\UNC\server\share\work\out.csv";
        assert!(below(Path::new(file), &roots).is_ok());
        for path in [
            file,
            r"\\server\share\work\out.csv",
            "//server/share/work/out.csv",
        ] {
            assert!(policy.check(path, Access::Write).is_err());
        }
        for suffix in [
            r"work2\out.csv",
            r"work\..\out.csv",
            r"work\NUL.csv",
            r"work\out.csv:notes",
        ] {
            let name = format!(r"\\?\UNC\server\share\{suffix}");
            assert!(below(Path::new(&name), &roots).is_err(), "{name}");
        }
    }

    #[test]
    fn a_read_only_folder_cannot_be_written() {
        let dir = tempfile::tempdir().expect("temp dir");
        let policy = PathPolicy::none().allow_read(dir.path());
        let target = dir.path().join("a.frato");
        fs::write(&target, b"x").expect("write");
        assert!(
            policy
                .check(&target.to_string_lossy(), Access::Read)
                .is_ok()
        );
        assert!(
            policy
                .check(&target.to_string_lossy(), Access::Write)
                .is_err()
        );
    }

    #[test]
    fn a_sibling_with_the_same_prefix_is_outside() {
        let root = tempfile::tempdir().expect("temp dir");
        let allowed = root.path().join("models");
        let sibling = root.path().join("models-private");
        fs::create_dir(&allowed).expect("dir");
        fs::create_dir(&sibling).expect("dir");
        let secret = sibling.join("secret.frato");
        fs::write(&secret, b"x").expect("write");
        let policy = PathPolicy::none().allow_read(&allowed);
        assert!(
            policy
                .check(&secret.to_string_lossy(), Access::Read)
                .is_err()
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_junction_that_leads_out_is_refused() {
        let root = tempfile::tempdir().expect("temp dir");
        let allowed = root.path().join("in");
        let outside = root.path().join("out");
        fs::create_dir(&allowed).expect("dir");
        fs::create_dir(&outside).expect("dir");
        fs::write(outside.join("secret.txt"), b"x").expect("write");
        let link = allowed.join("link.frato.bak");
        // A directory junction needs no privilege.
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&outside)
            .output()
            .expect("mklink");
        assert!(made.status.success(), "{made:?}");
        let policy = PathPolicy::none().allow_write(&allowed);
        assert!(drawing_target(&allowed, "link.frato.bak/new.txt").is_err());
        assert_eq!(
            drawing_target(&allowed, "new.txt").unwrap(),
            allowed.join("new.txt")
        );
        // The backup is optional. Neither a real folder nor a junction in its
        // place should redirect the copy or block the drawing itself.
        fs::create_dir(allowed.join("dir.frato.bak")).unwrap();
        for stem in ["dir", "link"] {
            let drawing = allowed.join(format!("{stem}.frato"));
            fs::write(&drawing, b"old").unwrap();
            policy
                .during(|| crate::write_file_keeping_previous(&drawing, b"new"))
                .unwrap();
            assert_eq!(fs::read(drawing).unwrap(), b"new");
            assert!(allowed.join(format!("{stem}.frato.bak")).is_dir());
        }
        let through = link.join("secret.txt");
        assert!(
            policy
                .check(&through.to_string_lossy(), Access::Read)
                .is_err()
        );
        let new_file = link.join("new.txt");
        assert!(
            policy
                .check(&new_file.to_string_lossy(), Access::Write)
                .is_err()
        );
    }
}
