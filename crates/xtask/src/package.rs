//! `cargo run -p xtask -- package`: from the source tree to the files a carpenter double-clicks.
//!
//! Steps: licence check, release build, notices, manuals, portable ZIP, one MSI per language. Everything
//! lands in `<target>/package/`.
//!
//! `package --trial [--version 0.9.1]...` makes the same for a try of the installer beside a real FratoCAD
//! (`tools/try-installer.ps1`): other names and keys, any version, and in `<target>/package-trial/`.

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::icons;
use crate::manual;
use crate::msi_package::{
    self, ENGLISH, EXE, FILE_ICON_FILE, GERMAN, Input, Names, RELEASED, TRIAL,
};
use crate::notices;
use crate::util::{self, Context, Res};

const README: &str = include_str!("../templates/README.txt");

/// The files next to the program, in the portable ZIP and in the program folder of the MSI.
const DOCUMENTS: [&str; 3] = ["LICENSE-MIT", "LICENSE-APACHE", "NOTICE"];

/// The ZIP: one folder with the program, the licences, the notices and the short readme.
pub fn portable_zip(folder: &str, files: &[(String, Vec<u8>)]) -> Res<Vec<u8>> {
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in files {
        writer
            .start_file(format!("{folder}/{name}"), options)
            .context(format!("adding {name} to the ZIP"))?;
        writer
            .write_all(data)
            .context(format!("writing {name} to the ZIP"))?;
    }
    Ok(writer.finish().context("finishing the ZIP")?.into_inner())
}

/// What the portable ZIP holds: the program, licences, notices and readme, but no installer icon.
pub fn portable_files(all: &[(String, Vec<u8>)]) -> Vec<(String, Vec<u8>)> {
    all.iter()
        .filter(|(name, _)| name != FILE_ICON_FILE)
        .cloned()
        .collect()
}

/// The names to use, and the versions to make of a trial (none: that of the program).
fn read(arguments: &[String]) -> Res<(&'static Names, Vec<String>)> {
    let mut names = &RELEASED;
    let mut versions = Vec::new();
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--trial" => names = &TRIAL,
            "--version" => {
                let version = arguments.next().ok_or("--version needs a value")?;
                versions.push(msi_package::product_version(version)?);
            }
            other => return Err(format!("package does not know {other}")),
        }
    }
    if *names == RELEASED && !versions.is_empty() {
        return Err(
            "a released package has the version of the program; --version is for --trial".into(),
        );
    }
    Ok((names, versions))
}

pub fn run(arguments: &[String]) -> Res<()> {
    let (names, mut versions) = read(arguments)?;
    let root = util::root();
    println!("package: checking licences and writing the notices");
    let (notices_text, without_text) = notices::build_notices()?;
    if !without_text.is_empty() {
        println!(
            "package: no licence file shipped by: {}",
            without_text.join(", ")
        );
    }

    println!("package: building the release");
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let home = home();
    let target = icons::target_dir()?;
    let status = Command::new(cargo)
        .args(["build", "--release", "--locked", "-p", "fratocad"])
        .env("CARGO_ENCODED_RUSTFLAGS", flags(&root, &target, &home))
        .current_dir(&root)
        .status()
        .context("starting cargo build")?;
    if !status.success() {
        return Err("the release build failed".into());
    }

    let metadata = icons::cargo_metadata_no_deps()?;
    if versions.is_empty() {
        versions.push(util::version(&metadata)?);
    }
    let out = target.join(names.out);
    let exe = util::read(&target.join("release").join(EXE))?;
    if contains_path(&exe, &home) {
        return Err(format!(
            "{EXE} names the folder {} of whoever built it",
            home.display()
        ));
    }

    if let Some(library) = missing_library(&exe) {
        return Err(format!(
            "{EXE} asks for {library}, which a new Windows does not have"
        ));
    }

    let assets = icons::assets();
    let mut files: Vec<(String, Vec<u8>)> = vec![(EXE.to_owned(), exe)];
    for name in DOCUMENTS {
        files.push((name.to_owned(), util::read(&root.join(name))?));
    }
    files.push((
        "THIRD-PARTY-NOTICES.txt".to_owned(),
        notices_text.into_bytes(),
    ));
    println!("package: writing the manuals");
    for edition in [&manual::GERMAN, &manual::ENGLISH] {
        let (html, _) = manual::render(edition)?;
        files.push((edition.file_name.to_owned(), html.into_bytes()));
    }
    let readme = files.len();
    files.push(("README.txt".to_owned(), Vec::new()));
    files.push((
        FILE_ICON_FILE.to_owned(),
        util::read(&assets.join(FILE_ICON_FILE))?,
    ));

    let app_icon = util::read(&assets.join("fratocad.ico"))?;
    let file_icon = util::read(&assets.join(FILE_ICON_FILE))?;
    for version in &versions {
        if let Some((_, text)) = files.get_mut(readme) {
            *text = README.replace("{version}", version).into_bytes();
        }
        // Check before compression: neither the ZIP nor the MSI cabinet exposes all strings.
        for (name, bytes) in &files {
            if names_private_repository(bytes) {
                return Err(format!("{name} names the private repository"));
            }
        }
        let stem = format!("{}-{version}", names.product);
        let folder = format!("{stem}-portable");
        let zip_path = out.join(format!("{folder}.zip"));
        util::write(&zip_path, &portable_zip(&folder, &portable_files(&files))?)?;
        report(&zip_path)?;
        let input = Input {
            names,
            version,
            files: &files,
            app_icon: &app_icon,
            file_icon: &file_icon,
        };
        for language in [&GERMAN, &ENGLISH] {
            let bytes = msi_package::build(&input, language)?;
            msi_package::check(bytes.clone(), version, names).map_err(|problems| {
                format!(
                    "the {} package is inconsistent:\n  {problems}",
                    language.tag
                )
            })?;
            let path = out.join(format!("{stem}-{}.msi", language.tag));
            util::write(&path, &bytes)?;
            report(&path)?;
        }
    }
    Ok(())
}

/// The folder of whoever builds. Its name is nobody else's business.
fn home() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    home.map(PathBuf::from).unwrap_or_default()
}

/// The library of Visual C++, which only comes with other programs. Without it Windows does not start ours. The
/// names go on in some of its files (`vcruntime140_1.dll`).
const RUNTIME: [&str; 5] = [
    "vcruntime140",
    "msvcp140",
    "concrt140",
    "vccorlib140",
    "vcomp140",
];

/// The file of that library which the program names.
fn missing_library(exe: &[u8]) -> Option<&'static str> {
    RUNTIME.into_iter().find(|name| contains(exe, name))
}

/// Flags for the compiler: the library of Visual C++ goes into the program, the step of LLVM that `.cargo/config.toml` switches
/// off stays off (these flags replace the ones there), and [`neutral_paths`].
fn flags(root: &Path, target: &Path, home: &Path) -> String {
    let paths = neutral_paths(root, target, home);
    format!("-Ctarget-feature=+crt-static\u{1f}-Cllvm-args=-join-liveintervals=false\u{1f}{paths}")
}

/// Flags for the compiler that write `cargo/…` and `fratocad/…` instead of the folders on this
/// machine into the places a panic names. The last one that matches counts.
fn neutral_paths(root: &Path, target: &Path, home: &Path) -> String {
    let cargo = std::env::var_os("CARGO_HOME").map_or_else(|| home.join(".cargo"), PathBuf::from);
    let folders = [
        (home, "home"),
        (&cargo, "cargo"),
        (root, "fratocad"),
        (target, "target"),
    ];
    folders
        .map(|(from, to)| format!("--remap-path-prefix={}={to}", from.display()))
        .join("\u{1f}")
}

/// The program can contain both narrow strings and Windows wide strings.
pub(crate) fn names_private_repository(bytes: &[u8]) -> bool {
    const PRIVATE: &str = concat!("oh", "tor", "ben/FratoCAD");
    let wide: Vec<_> = PRIVATE.encode_utf16().flat_map(u16::to_le_bytes).collect();
    contains(bytes, PRIVATE)
        || bytes
            .windows(wide.len())
            .any(|part| part.eq_ignore_ascii_case(&wide))
}

/// Whether the bytes hold this path, with either kind of slash and in upper or lower case.
fn contains_path(bytes: &[u8], path: &Path) -> bool {
    contains(bytes, &path.to_string_lossy())
}

fn contains(bytes: &[u8], text: &str) -> bool {
    let plain = |byte: &u8| match byte {
        b'/' => b'\\',
        byte => byte.to_ascii_lowercase(),
    };
    let text: Vec<u8> = text.bytes().map(|b| plain(&b)).collect();
    let mut windows = bytes.windows(text.len().max(1));
    text.len() > 3 && windows.any(|part| part.iter().map(plain).eq(text.iter().copied()))
}

fn report(path: &Path) -> Res<()> {
    let size = std::fs::metadata(path).context("reading the size")?.len();
    println!(
        "package: {} ({:.1} MiB)",
        path.display(),
        size as f64 / 1_048_576.0
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_private_link_is_refused_in_both_kinds_of_program_text() {
        for (link, refused) in [
            (concat!("OH", "TOR", "BEN/FratoCAD/issues"), true),
            ("https://github.com/FratoCAD/FratoCAD", false),
        ] {
            let wide: Vec<_> = link.encode_utf16().flat_map(u16::to_le_bytes).collect();
            assert_eq!(names_private_repository(link.as_bytes()), refused);
            assert_eq!(names_private_repository(&wide), refused);
        }
    }

    #[test]
    fn a_program_that_names_the_home_folder_is_noticed() {
        let home = Path::new("C:\\Users\\Jo");
        for (bytes, expected) in [
            ("src c:/users/jo/.cargo/registry", true),
            ("panicked at C:\\Users\\JO\\code\\main.rs", true),
            ("cargo\\registry\\src, C:\\Users", false),
        ] {
            assert_eq!(contains_path(bytes.as_bytes(), home), expected, "{bytes}");
        }
    }

    #[test]
    fn a_program_that_asks_for_the_library_of_visual_c_is_noticed() {
        for (names, expected) in [
            ("KERNEL32.dll\0VCRUNTIME140.dll\0", Some("vcruntime140")),
            ("vcruntime140_1.dll\0", Some("vcruntime140")),
            ("ole32.dll\0MSVCP140.dll\0", Some("msvcp140")),
            ("VCOMP140.DLL\0", Some("vcomp140")),
            // These are parts of Windows.
            ("msvcrt.dll\0api-ms-win-crt-heap-l1-1-0.dll\0", None),
        ] {
            assert_eq!(missing_library(names.as_bytes()), expected, "{names}");
        }
    }

    #[test]
    fn the_portable_zip_holds_exactly_the_documented_files_in_one_folder() {
        let all: Vec<(String, Vec<u8>)> = [
            EXE,
            "LICENSE-MIT",
            "LICENSE-APACHE",
            "NOTICE",
            "THIRD-PARTY-NOTICES.txt",
            "README.txt",
            manual::GERMAN.file_name,
            manual::ENGLISH.file_name,
            FILE_ICON_FILE,
        ]
        .iter()
        .map(|name| ((*name).to_owned(), name.as_bytes().to_vec()))
        .collect();
        let bytes =
            portable_zip("FratoCAD-1.2.3-portable", &portable_files(&all)).expect("zip is written");
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).expect("zip reads back");
        let names: Vec<String> = archive
            .file_names()
            .filter_map(|name| name.ok().map(|name| name.into_owned()))
            .collect();
        let folder = "FratoCAD-1.2.3-portable/";
        let expected = [
            "fratocad.exe",
            "LICENSE-MIT",
            "LICENSE-APACHE",
            "NOTICE",
            "THIRD-PARTY-NOTICES.txt",
            "README.txt",
            "Handbuch.html",
            "Manual.html",
        ];
        assert_eq!(
            names,
            expected
                .iter()
                .map(|name| format!("{folder}{name}"))
                .collect::<Vec<_>>()
        );
        // The content went in unchanged.
        let mut exe = String::new();
        std::io::Read::read_to_string(
            &mut archive
                .by_name(&format!("{folder}fratocad.exe"))
                .expect("exe is in"),
            &mut exe,
        )
        .expect("reads");
        assert_eq!(exe, "fratocad.exe");
    }
}
