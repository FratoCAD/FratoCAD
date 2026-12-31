//! Small helpers shared by the commands.

use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::process::Command;

pub type Res<T> = Result<T, String>;

/// Adds what was being done to an error.
pub trait Context<T> {
    fn context(self, what: impl Display) -> Res<T>;
}

impl<T, E: Display> Context<T> for Result<T, E> {
    fn context(self, what: impl Display) -> Res<T> {
        self.map_err(|error| format!("{what}: {error}"))
    }
}

/// The repository root: two levels above this crate.
pub fn root() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.parent()
        .and_then(Path::parent)
        .map_or_else(|| here.to_path_buf(), Path::to_path_buf)
}

pub fn read(path: &Path) -> Res<Vec<u8>> {
    std::fs::read(path).context(format!("reading {}", path.display()))
}

pub fn read_text(path: &Path) -> Res<String> {
    std::fs::read_to_string(path).context(format!("reading {}", path.display()))
}

pub fn write(path: &Path, data: &[u8]) -> Res<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).context(format!("creating {}", folder.display()))?;
    }
    std::fs::write(path, data).context(format!("writing {}", path.display()))
}

/// Runs `cargo` in the repository root and returns its standard output.
pub fn cargo_output(arguments: &[&str]) -> Res<Vec<u8>> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo)
        .args(arguments)
        .current_dir(root())
        .output()
        .context("starting cargo")?;
    if !output.status.success() {
        return Err(format!(
            "cargo {} failed: {}",
            arguments.join(" "),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(output.stdout)
}

/// The version from `workspace.package.version`, as `cargo metadata` reports it for `fratocad`.
pub fn version(metadata: &serde_json::Value) -> Res<String> {
    metadata
        .get("packages")
        .and_then(|packages| packages.as_array())
        .into_iter()
        .flatten()
        .find(|package| package.get("name").and_then(|name| name.as_str()) == Some("fratocad"))
        .and_then(|package| package.get("version"))
        .and_then(|version| version.as_str())
        .map(str::to_owned)
        .ok_or_else(|| "the package fratocad is not in the cargo metadata".to_owned())
}
