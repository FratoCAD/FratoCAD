//! The manual: the files `Handbuch.html` and `Manual.html` that lie next to the program. `xtask package`
//! puts them there; `xtask manual` makes them.

use std::path::{Path, PathBuf};
use std::process::Command;

use frato_command::{CommandGroup, CommandSpec, Language, Message, Text};

/// The names of the files, as the installer and the ZIP carry them.
const FILE: Text = Text::new("Manual.html", "Handbuch.html");

pub const COMMAND: CommandSpec = CommandSpec {
    id: "help.manual",
    word: Text::new("manual", "handbuch"),
    label: Text::new("Manual", "Handbuch"),
    help: Text::new(
        "Opens the manual in the browser. It is the file Manual.html next to the program.",
        "Öffnet das Handbuch im Browser. Es ist die Datei Handbuch.html neben dem Programm.",
    ),
    group: CommandGroup::File,
    shortcut: Some("F1"),
    params: &[],
};

/// The manual of this language in `folder`, the German one if it is missing, or the message that says where it
/// is meant to lie.
fn locate(folder: &Path, language: Language) -> Result<PathBuf, Message> {
    let name = FILE.get(language);
    let paths = [name, FILE.de].map(|name| folder.join(name));
    if let Some(path) = paths.into_iter().find(|path| path.is_file()) {
        return Ok(path);
    }
    let shown = folder.display().to_string();
    Err(Message::new(
        format!("The manual {name} is not in {shown}. It belongs next to the program."),
        format!(
            "Das Handbuch {name} liegt nicht im Ordner {shown}. Es gehört neben das Programm. \
             Kopiere es aus dem ZIP oder installiere das Programm mit der MSI-Datei."
        ),
    ))
}

/// Opens the manual with whatever the computer uses for HTML files.
pub fn open(language: Language) -> Result<(), Message> {
    let folder = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    let path = locate(&folder, language)?;
    start(&path).map_err(|_| {
        // What Windows says about it helps nobody at a saw; the file can be opened by hand.
        let shown = path.display();
        Message::new(
            format!("No browser could be started. The manual is this file: {shown}"),
            format!("Es ließ sich kein Browser starten. Das Handbuch ist diese Datei: {shown}"),
        )
    })
}

/// The licences of the libraries in the program, if they lie next to it.
pub fn licences() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let file = program.with_file_name("THIRD-PARTY-NOTICES.txt");
    file.is_file().then_some(file)
}

/// Opens a file or a folder that is there, as a double click does.
pub fn show(path: &Path) -> Result<(), Message> {
    let shown = path.display();
    let failed = || {
        Message::new(
            format!("This could not be opened: {shown}"),
            format!("Das ließ sich nicht öffnen: {shown}"),
        )
    };
    if !path.exists() {
        return Err(failed());
    }
    start(path).map_err(|_| failed())
}

/// Opens a page of the internet. The address is one of the program's own, never one that came from elsewhere.
pub fn browse(address: &str) -> Result<(), Message> {
    start(Path::new(address)).map_err(|_| {
        Message::new(
            format!("No browser could be started. The page is this: {address}"),
            format!("Es ließ sich kein Browser starten. Die Seite ist diese: {address}"),
        )
    })
}

/// A program that belongs to Windows, by its whole path.
pub fn of_windows(program: &str) -> PathBuf {
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    Path::new(&windows).join(program)
}

#[cfg(windows)]
fn start(path: &Path) -> std::io::Result<()> {
    // The shell of Windows picks the program for the file, as a double click does.
    let explorer = of_windows("explorer.exe");
    Command::new(explorer).arg(path).spawn().map(drop)
}

#[cfg(not(windows))]
fn start(path: &Path) -> std::io::Result<()> {
    Command::new("xdg-open").arg(path).spawn().map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manual_of_the_language_opens_then_the_german_one_and_missing_it_says_where_it_should_lie()
     {
        use Language::{English, German};
        let folder = tempfile::tempdir().expect("temporary folder");
        let missing = locate(folder.path(), German).expect_err("nothing there yet");
        let shown = folder.path().display().to_string();
        assert!(missing.de.contains(&shown), "{}", missing.de);
        assert!(missing.de.contains("Handbuch.html"), "{}", missing.de);
        let missing = locate(folder.path(), English).expect_err("nothing there yet");
        assert!(missing.en.contains("Manual.html"), "{}", missing.en);

        // A folder of that name is no manual.
        std::fs::create_dir(folder.path().join("Manual.html")).expect("creates");
        let german = folder.path().join("Handbuch.html");
        std::fs::write(&german, "<html></html>").expect("writes");
        for language in [German, English] {
            assert_eq!(locate(folder.path(), language).as_ref(), Ok(&german));
        }

        let english = folder.path().join("Manual.html");
        std::fs::remove_dir(&english).expect("removes");
        std::fs::write(&english, "<html></html>").expect("writes");
        assert_eq!(locate(folder.path(), English), Ok(english));
        assert_eq!(locate(folder.path(), German), Ok(german));
    }
}
