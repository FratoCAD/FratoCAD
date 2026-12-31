//! The licence check and the third-party notices.
//!
//! Both work on the crates that end up in `fratocad.exe`: the normal (not build, not dev)
//! dependencies of the package `fratocad` for Windows, as `cargo metadata` resolves them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::util::{self, Context, Res};

/// SPDX identifiers that may appear in the program. `CONTRIBUTING.md` allows MIT, Apache-2.0, BSD,
/// Zlib and MPL-2.0. Added because they are equally permissive and already in the tree: ISC, 0BSD,
/// MIT-0, Unlicense, CC0-1.0 and BSL-1.0 (clipboard support), OFL-1.1 and Ubuntu-font-1.0 (fonts,
/// UFL is the licence of the default font of egui) and the Unicode data licences.
pub const ALLOWED: [&str; 17] = [
    "MIT",
    "MIT-0",
    "Apache-2.0",
    "BSD-1-Clause",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "Zlib",
    "MPL-2.0",
    "ISC",
    "0BSD",
    "Unlicense",
    "CC0-1.0",
    "BSL-1.0",
    "OFL-1.1",
    "Ubuntu-font-1.0",
    "Unicode-3.0",
    "Unicode-DFS-2016",
];

/// Exceptions that may follow `WITH`.
const ALLOWED_EXCEPTIONS: [&str; 1] = ["LLVM-exception"];

/// Folders of a crate that never end up in the program. `docs` holds pictures and pages under terms
/// of their own that say nothing about the code (the keyboard pictures of winit, CC-BY-SA).
const NOT_SHIPPED: [&str; 7] = [
    "target", "tests", "examples", "benches", ".git", "docs", "doc",
];
/// Limits of the search in one crate. Beyond them it fails: a font must not go unnoticed.
const MAX_DEPTH: usize = 16;
const MAX_FILES: usize = 50_000;
/// A licence text is smaller than this.
const MAX_TEXT: u64 = 200_000;

const FONT_ENDINGS: [&str; 5] = ["ttf", "otf", "ttc", "woff", "woff2"];
/// Endings of files that are no licence text whatever their name says (`src/license.rs`).
const NO_TEXT_ENDINGS: [&str; 20] = [
    "rs", "toml", "lock", "json", "yml", "yaml", "py", "sh", "js", "ts", "c", "h", "cpp", "html",
    "css", "xml", "svg", "png", "ico", "tmpl",
];

/// Fonts whose text neither has their name nor is certain by the rule in `texts_of_font`:
/// (crate, font, texts beside it). Every text named here has to be there.
const FONT_TEXTS: [(&str, &str, &[&str]); 3] = [
    ("epaint_default_fonts", "Ubuntu-Light.ttf", &["UFL.txt"]),
    (
        "epaint_default_fonts",
        "NotoEmoji-Regular.ttf",
        &["OFL.txt"],
    ),
    (
        "epaint_default_fonts",
        "egui-icons.ttf",
        &["egui-icons.txt", "emoji-icon-font-mit-license.txt"],
    ),
];

/// Terms of others that a crate keeps only in a comment of a source file.
pub struct Head {
    /// The crate, in every version that is in the program.
    krate: &'static str,
    file: &'static str,
    /// Words in the first line of the comment that is printed.
    from: &'static str,
    /// Words in its last line, at most `MAX_HEAD` lines further down.
    to: &'static str,
    /// What to say before the terms, for instance a sentence that they ask for.
    say: &'static str,
}

const MAX_HEAD: usize = 100;

/// `LICENSE.chromium` of AccessKit without the marks of a comment. Its crates refer to the file and do not
/// bring it; this is the copy in the source package `accesskit` 0.7.0 of the same authors on PyPI.
const CHROMIUM: &str = include_str!("../templates/chromium-license.txt");

pub const HEADS: [Head; 17] = [
    Head {
        krate: "accesskit",
        file: "src/lib.rs",
        from: "Derived from Chromium's accessibility abstraction",
        to: "found in the LICENSE.chromium file",
        say: CHROMIUM,
    },
    Head {
        krate: "accesskit_consumer",
        file: "src/iterators.rs",
        from: "Derived from Chromium's accessibility abstraction",
        to: "found in the LICENSE.chromium file",
        say: CHROMIUM,
    },
    Head {
        krate: "accesskit_consumer",
        file: "src/node.rs",
        from: "Derived from Chromium's accessibility abstraction",
        to: "found in the LICENSE.chromium file",
        say: CHROMIUM,
    },
    Head {
        krate: "accesskit_windows",
        file: "src/node.rs",
        from: "Derived from Chromium's accessibility abstraction",
        to: "found in the LICENSE.chromium file",
        say: CHROMIUM,
    },
    Head {
        krate: "futures-channel",
        file: "src/mpsc/queue.rs",
        from: "Copyright (c) 2010-2011 Dmitry Vyukov",
        to: "policies, either expressed or implied, of Dmitry Vyukov",
        say: "",
    },
    Head {
        krate: "image",
        file: "src/codecs/jpeg/transform.rs",
        from: "fdct is a Rust translation of jfdctint.c",
        to: "assumed by the product vendor",
        say: "This software is based in part on the work of the Independent JPEG Group.",
    },
    Head {
        krate: "libm",
        file: "src/math/tan.rs",
        from: "Copyright (C) 1993 by Sun Microsystems",
        to: "is preserved.",
        say: "Also at the head of other files of this package.",
    },
    Head {
        krate: "libm",
        file: "src/math/acos.rs",
        from: "Copyright (C) 1993 by Sun Microsystems",
        to: "is preserved.",
        say: "Also at the head of other files of this package.",
    },
    Head {
        krate: "libm",
        file: "src/math/exp.rs",
        from: "Copyright (C) 2004 by Sun Microsystems",
        to: "is preserved.",
        say: "Also at the head of other files of this package.",
    },
    Head {
        krate: "libm",
        file: "src/math/k_tan.rs",
        from: "Copyright 2004 Sun Microsystems",
        to: "is preserved.",
        say: "Also at the head of other files of this package.",
    },
    Head {
        krate: "libm",
        file: "src/math/exp2.rs",
        from: "Copyright (c) 2005 David Schultz",
        to: "SUCH DAMAGE.",
        say: "Also at the head of src/math/exp2f.rs.",
    },
    Head {
        krate: "libm",
        file: "src/math/cbrt.rs",
        from: "origin: core-math",
        to: "Ported to Rust",
        say: "Under the MIT License, whose text stands with this package.",
    },
    Head {
        krate: "serde_json",
        file: "src/lexical/mod.rs",
        from: "The code in this module is derived from the `lexical` crate",
        to: "copyright Alexander Huszagh",
        say: "",
    },
    Head {
        krate: "cad-geom",
        file: "src/det/atan2.rs",
        from: "Copyright (C) 1993 by Sun Microsystems",
        to: "is preserved.",
        say: "",
    },
    Head {
        krate: "winit",
        file: "src/keyboard.rs",
        from: "This file contains a substantial portion of the UI Events",
        to: "END OF W3C SHORT NOTICE",
        say: "",
    },
    Head {
        krate: "cursor-icon",
        file: "src/lib.rs",
        from: "This file contains a portion of the CSS Basic User Interface",
        to: "END OF W3C SHORT NOTICE",
        say: "",
    },
    Head {
        krate: "schemars",
        file: "src/_private/regex_syntax.rs",
        from: "Copied from regex_syntax crate",
        to: "DEALINGS IN THE SOFTWARE.",
        say: "",
    },
];

/// The crates of others that the standard library of Rust brings into a program for Windows: those
/// with a library of their own in `lib/rustlib/x86_64-pc-windows-msvc/lib` of the toolchain, without
/// the ones for tests and macros.
const STD_CRATES: [&str; 4] = ["cfg-if", "hashbrown", "rustc-demangle", "windows-link"];

#[derive(Debug, Clone)]
pub struct Krate {
    pub name: String,
    pub version: String,
    /// The SPDX expression from `Cargo.toml`.
    pub license: Option<String>,
    pub authors: Vec<String>,
    pub repository: Option<String>,
    pub manifest_dir: PathBuf,
    pub from_git: bool,
}

// ---------------------------------------------------------------------------------------------
// SPDX expressions

/// True if the expression can be satisfied with the allowed licences only: one side of `OR`
/// suffices, both sides of `AND` are needed.
pub fn is_allowed(expression: &str) -> bool {
    let spaced = expression
        .replace('(', " ( ")
        .replace(')', " ) ")
        .replace('/', " OR ");
    let tokens: Vec<&str> = spaced.split_whitespace().collect();
    let mut position = 0;
    parse_or(&tokens, &mut position) == Some(true) && position == tokens.len()
}

fn parse_or(tokens: &[&str], position: &mut usize) -> Option<bool> {
    let mut verdict = parse_and(tokens, position)?;
    while tokens
        .get(*position)
        .is_some_and(|token| token.eq_ignore_ascii_case("OR"))
    {
        *position += 1;
        let next = parse_and(tokens, position)?;
        verdict = verdict || next;
    }
    Some(verdict)
}

fn parse_and(tokens: &[&str], position: &mut usize) -> Option<bool> {
    let mut verdict = parse_atom(tokens, position)?;
    while tokens
        .get(*position)
        .is_some_and(|token| token.eq_ignore_ascii_case("AND"))
    {
        *position += 1;
        let next = parse_atom(tokens, position)?;
        verdict = verdict && next;
    }
    Some(verdict)
}

fn parse_atom(tokens: &[&str], position: &mut usize) -> Option<bool> {
    let token = tokens.get(*position).copied()?;
    *position += 1;
    if token == "(" {
        let verdict = parse_or(tokens, position)?;
        if tokens.get(*position) == Some(&")") {
            *position += 1;
            return Some(verdict);
        }
        return None;
    }
    let mut verdict = ALLOWED.contains(&token.trim_end_matches('+'));
    if tokens
        .get(*position)
        .is_some_and(|word| word.eq_ignore_ascii_case("WITH"))
    {
        *position += 1;
        let exception = tokens.get(*position).copied().unwrap_or("");
        *position += 1;
        verdict = verdict && ALLOWED_EXCEPTIONS.contains(&exception);
    }
    Some(verdict)
}

/// The crates whose licence is missing or not on the list, as readable lines.
pub fn violations(crates: &[Krate]) -> Vec<String> {
    crates
        .iter()
        .filter_map(|krate| match &krate.license {
            Some(license) if is_allowed(license) => None,
            Some(license) => Some(format!(
                "{} {}: licence `{license}` is not allowed",
                krate.name, krate.version
            )),
            None => Some(format!(
                "{} {}: no licence in Cargo.toml",
                krate.name, krate.version
            )),
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The crates in the program

/// Reads `cargo metadata` for Windows and walks the normal dependencies from `fratocad`.
pub fn program_crates() -> Res<(Vec<Krate>, Value)> {
    let bytes = util::cargo_output(&[
        "metadata",
        "--format-version",
        "1",
        "--locked",
        "--filter-platform",
        "x86_64-pc-windows-msvc",
    ])?;
    let metadata: Value = serde_json::from_slice(&bytes).context("reading cargo metadata")?;
    let crates = crates_from_metadata(&metadata)?;
    Ok((crates, metadata))
}

pub fn crates_from_metadata(metadata: &Value) -> Res<Vec<Krate>> {
    let array = |value: &Value, key: &str| -> Vec<Value> {
        value
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let text = |value: &Value, key: &str| -> Option<String> {
        value.get(key).and_then(Value::as_str).map(str::to_owned)
    };
    let packages = array(metadata, "packages");
    let by_id: BTreeMap<String, &Value> = packages
        .iter()
        .filter_map(|package| Some((text(package, "id")?, package)))
        .collect();
    let resolve = metadata
        .get("resolve")
        .ok_or("cargo metadata has no resolve")?;
    let nodes: BTreeMap<String, Value> = array(resolve, "nodes")
        .into_iter()
        .filter_map(|node| Some((text(&node, "id")?, node)))
        .collect();
    let start = packages
        .iter()
        .find(|package| text(package, "name").as_deref() == Some("fratocad"))
        .and_then(|package| text(package, "id"))
        .ok_or("the package fratocad is not in the cargo metadata")?;

    let mut seen = std::collections::BTreeSet::new();
    let mut stack = vec![start.clone()];
    while let Some(id) = stack.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        let Some(node) = nodes.get(&id) else { continue };
        for dependency in array(node, "deps") {
            // A dependency counts when at least one of its kinds is "normal" (null).
            let normal = array(&dependency, "dep_kinds")
                .iter()
                .any(|kind| kind.get("kind").is_none_or(Value::is_null));
            if let (true, Some(next)) = (normal, text(&dependency, "pkg")) {
                stack.push(next);
            }
        }
    }

    let mut crates = Vec::new();
    for id in seen {
        let Some(package) = by_id.get(&id) else {
            continue;
        };
        let is_ours = package.get("source").is_none_or(Value::is_null);
        if is_ours {
            continue;
        }
        let manifest = text(package, "manifest_path").unwrap_or_default();
        let manifest_dir = Path::new(&manifest)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        crates.push(Krate {
            name: text(package, "name").unwrap_or_default(),
            version: text(package, "version").unwrap_or_default(),
            license: text(package, "license"),
            authors: array(package, "authors")
                .iter()
                .filter_map(|author| author.as_str().map(str::to_owned))
                .collect(),
            repository: text(package, "repository"),
            manifest_dir,
            from_git: text(package, "source").is_some_and(|source| source.starts_with("git+")),
        });
    }
    crates.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));
    Ok(crates)
}

// ---------------------------------------------------------------------------------------------
// Licence texts

/// A licence text and where it lies in its crate.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Text {
    path: String,
    text: String,
}

/// A font and the texts that apply to it.
#[derive(Debug)]
struct Font {
    path: String,
    texts: Vec<Text>,
}

/// What a crate says about its licences.
#[derive(Debug, Default)]
struct Papers {
    /// Texts at the root of the crate or of its repository: they apply to all of it.
    whole: Vec<Text>,
    /// Texts in subfolders: they apply to the part they lie in.
    parts: Vec<Text>,
    fonts: Vec<Font>,
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// Name without ending, and the ending, both in small letters.
fn stem_and_ending(path: &str) -> (String, String) {
    let name = file_name(path).to_ascii_lowercase();
    match name.rsplit_once('.') {
        Some((stem, ending)) => (stem.to_owned(), ending.to_owned()),
        None => (name, String::new()),
    }
}

fn is_font(path: &str) -> bool {
    FONT_ENDINGS.contains(&stem_and_ending(path).1.as_str())
}

/// True if name or folder say that the file is a licence text or a notice.
fn is_license_file(path: &str) -> bool {
    let (_, ending) = stem_and_ending(path);
    if NO_TEXT_ENDINGS.contains(&ending.as_str()) || is_font(path) {
        return false;
    }
    let name = file_name(path).to_ascii_uppercase();
    let starts = [
        "COPYING",
        "COPYRIGHT",
        "NOTICE",
        "ATTRIBUTION",
        "THIRD-PARTY",
        "THIRD_PARTY",
        "THIRDPARTY",
        "UNLICENSE",
        "OFL",
        "UFL",
    ];
    let above = file_name(folder(path)).to_ascii_uppercase();
    starts.iter().any(|start| name.starts_with(start))
        || name.contains("LICENSE")
        || name.contains("LICENCE")
        || above == "LICENSES"
        || above == "LICENCES"
}

/// The files of a crate by their path in it, without links, without what is not shipped and
/// without other crates in its subfolders.
fn files_of(root: &Path) -> Res<Vec<String>> {
    let mut files = Vec::new();
    let mut open = vec![(String::new(), 0)];
    while let Some((inside, depth)) = open.pop() {
        let place = root.join(&inside);
        let failed = || format!("looking for licence texts in {}", place.display());
        for entry in std::fs::read_dir(&place).context(failed())? {
            let entry = entry.context(failed())?;
            let kind = entry.file_type().context(failed())?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if inside.is_empty() {
                name.clone()
            } else {
                format!("{inside}/{name}")
            };
            if kind.is_file() {
                files.push(path);
            } else if kind.is_dir()
                && !NOT_SHIPPED.contains(&name.to_ascii_lowercase().as_str())
                && !entry.path().join("Cargo.toml").exists()
            {
                open.push((path, depth + 1));
            }
            if files.len() > MAX_FILES || depth > MAX_DEPTH {
                return Err(format!(
                    "{}: more than {MAX_FILES} files or {MAX_DEPTH} folders deep",
                    failed()
                ));
            }
        }
    }
    files.sort();
    Ok(files)
}

/// The text of a file; `None` if it is too large, empty or no text. A link that git has written as
/// a file on Windows (`../../LICENSE`) is no text either.
fn read_license(path: &Path) -> Option<String> {
    let small =
        std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() < MAX_TEXT);
    if !small {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes)
        .replace("\r\n", "\n")
        .trim()
        .to_owned();
    let link = text.starts_with("../") && !text.contains('\n');
    (!text.is_empty() && !text.contains('\0') && !link).then_some(text)
}

/// `Hack-Regular` and `Hack-Regular`, `emoji-icon-font-mit-license` and `emoji-icon-font`,
/// `Hack` and `Hack-Regular` belong together, `Hacker` and `Hack` do not.
fn belong_together(text: &str, font: &str) -> bool {
    let begins = |long: &str, short: &str| {
        long.strip_prefix(short)
            .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric()))
    };
    begins(text, font) || begins(font, text)
}

/// True for `LICENSE`, `OFL`, `LICENSE-MIT`: a licence without the name of a font or a program.
fn is_general(stem: &str) -> bool {
    let general = [
        "license",
        "licence",
        "copying",
        "unlicense",
        "ofl",
        "ufl",
        "mit",
        "apache",
        "font",
        "fonts",
    ];
    let mut words = stem
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .peekable();
    words.peek().is_some()
        && words.all(|word| general.contains(&word) || word.chars().all(|c| c.is_ascii_digit()))
}

/// The texts that apply to a font, out of those beside it; none if that is not certain. `FONT_TEXTS`
/// decides first, then a text with the name of the font. A general text counts only if no font in
/// the folder has a text of its own: otherwise the one of this font is probably missing. The UFL is
/// the licence of the Ubuntu fonts alone.
fn texts_of_font(krate: &str, font: &str, fonts: &[String], beside: &[Text]) -> Vec<Text> {
    let name = file_name(font);
    if let Some((_, _, texts)) = FONT_TEXTS
        .iter()
        .find(|(of, file, _)| *of == krate && *file == name)
    {
        let found: Vec<Text> = texts
            .iter()
            .filter_map(|text| beside.iter().find(|other| file_name(&other.path) == *text))
            .cloned()
            .collect();
        return if found.len() == texts.len() {
            found
        } else {
            Vec::new()
        };
    }
    // A text that only says where the licence lies names no holder.
    let own = |font: &str| -> Vec<Text> {
        let (stem, _) = stem_and_ending(font);
        beside
            .iter()
            .filter(|text| {
                let (name, _) = stem_and_ending(&text.path);
                belong_together(&name, &stem)
                    && !is_general(&name)
                    && text.text.to_ascii_lowercase().contains("copyright")
            })
            .cloned()
            .collect()
    };
    let found = own(font);
    if !found.is_empty() || fonts.iter().any(|other| !own(other).is_empty()) {
        return found;
    }
    let ubuntu = name.to_ascii_lowercase().starts_with("ubuntu");
    beside
        .iter()
        .filter(|text| {
            let (name, _) = stem_and_ending(&text.path);
            is_general(&name)
                && !(name.starts_with("ufl") && !ubuntu)
                && !(name.starts_with("ofl") && ubuntu)
        })
        .cloned()
        .collect()
}

/// Reads the licence texts and the fonts in a crate, its subfolders included.
fn papers_in(krate: &str, root: &Path) -> Res<Papers> {
    let files = files_of(root)?;
    let load = |path: &String| {
        read_license(&root.join(path)).map(|text| Text {
            path: path.clone(),
            text,
        })
    };
    let mut papers = Papers::default();
    let all_fonts: Vec<String> = files.iter().filter(|path| is_font(path)).cloned().collect();
    for font in &all_fonts {
        let place = folder(font);
        let beside: Vec<Text> = files
            .iter()
            .filter(|path| {
                let (_, ending) = stem_and_ending(path);
                folder(path) == place
                    && (matches!(ending.as_str(), "" | "txt" | "md") || is_license_file(path))
            })
            .filter_map(load)
            .collect();
        let fonts: Vec<String> = all_fonts
            .iter()
            .filter(|other| folder(other) == place)
            .cloned()
            .collect();
        papers.fonts.push(Font {
            path: font.clone(),
            texts: texts_of_font(krate, font, &fonts, &beside),
        });
    }
    for text in files
        .iter()
        .filter(|path| is_license_file(path))
        .filter_map(load)
    {
        if folder(&text.path).is_empty() {
            papers.whole.push(text);
        } else if !papers.fonts.iter().any(|font| font.texts.contains(&text)) {
            papers.parts.push(text);
        }
    }
    Ok(papers)
}

/// The licence texts and fonts of a crate. Crates from a git repository also bring the files at
/// the root of the repository (SolidCore keeps its `LICENSE` and `NOTICE` there).
fn papers_of(krate: &Krate) -> Res<Papers> {
    let mut papers = papers_in(&krate.name, &krate.manifest_dir)?;
    let mut above = krate.manifest_dir.clone();
    for _ in 0..4 {
        if !krate.from_git || above.join(".git").exists() || !above.pop() {
            break;
        }
        let entries = std::fs::read_dir(&above).context(format!("reading {}", above.display()))?;
        let mut names: Vec<String> = entries
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| is_license_file(name))
            .collect();
        names.sort();
        for path in names {
            if let Some(text) = read_license(&above.join(&path)) {
                papers.whole.push(Text { path, text });
            }
        }
    }
    Ok(papers)
}

/// Takes the terms of `head` out of its source file, without the marks of the comment.
fn terms_in_source(root: &Path, head: &Head) -> Res<Text> {
    let row = format!(
        "row {} {} of HEADS in crates/xtask/src/notices.rs",
        head.krate, head.file
    );
    let help = "The crate has changed: look where the terms are now and mend or remove the row.";
    let source = util::read_text(&root.join(head.file))
        .map_err(|error| format!("{row}: {error}. {help}"))?;
    let lines: Vec<&str> = source
        .lines()
        .skip_while(|line| !line.contains(head.from))
        .take(MAX_HEAD)
        .collect();
    let missing = |words: &str| format!("{row}: {words:?} is not there any more. {help}");
    if lines.is_empty() {
        return Err(missing(head.from));
    }
    let end = lines
        .iter()
        .position(|line| line.contains(head.to))
        .ok_or_else(|| missing(head.to))?;
    let mut text = String::new();
    if !head.say.is_empty() {
        text.push_str(head.say.trim_end());
        text.push_str("\n\n");
    }
    for line in lines.iter().take(end + 1) {
        let bare = line.trim_start();
        let bare = ["//", "/*", "* "]
            .iter()
            .find_map(|mark| bare.strip_prefix(mark))
            .map_or(*line, |rest| rest.strip_prefix(' ').unwrap_or(rest));
        text.push_str(if bare.trim() == "*" {
            ""
        } else {
            bare.trim_end()
        });
        text.push('\n');
    }
    Ok(Text {
        path: format!("{} (comment in the source)", head.file),
        text: text.trim().to_owned(),
    })
}

/// The text of a piece of HTML, without tags and without empty lines at its ends.
fn plain(html: &str) -> String {
    let mut out = String::new();
    for (index, piece) in html.split('<').enumerate() {
        out.push_str(match piece.split_once('>') {
            Some((_, text)) if index > 0 => text,
            _ => piece,
        });
    }
    for (code, sign) in [
        ("&#34;", "\""),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&#x27;", "'"),
        ("&#60;", "<"),
        ("&lt;", "<"),
        ("&#62;", ">"),
        ("&gt;", ">"),
        ("&#38;", "&"),
        ("&amp;", "&"),
    ] {
        out = out.replace(code, sign);
    }
    out.trim_matches(['\r', '\n', ' ']).replace("\r\n", "\n")
}

/// The part of `text` between two marks.
fn between<'a>(text: &'a str, from: &str, to: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(from)?;
    rest.split_once(to).map(|(part, _)| part)
}

/// The notices of the standard library of Rust out of `COPYRIGHT-library.html` of the toolchain:
/// (whom it applies to, text). Of the crates in it only `STD_CRATES` are taken; the others are for
/// other systems or for building.
fn rust_notices(html: &str) -> Res<Vec<(String, Text)>> {
    let failed = |what: &str| format!("COPYRIGHT-library.html of the Rust toolchain: {what}");
    let own = between(
        html,
        "<h2 id=\"in-tree-files\">",
        "<h2 id=\"out-of-tree-dependencies\">",
    )
    .ok_or_else(|| failed("the part about its own files is not there"))?;
    let mut list = String::new();
    for line in own.lines().filter(|line| line.contains("<b>")) {
        let line = plain(line);
        if line.starts_with("File/Directory:") {
            list.push('\n');
        }
        list.push_str(&line);
        list.push('\n');
    }
    if !list.contains("License:") {
        return Err(failed("no licence is named for its own files"));
    }
    let mut found = vec![(
        "the standard library of Rust".to_owned(),
        Text {
            path: "Licences and holders by folder of its source".to_owned(),
            text: format!("{}\n\n{}", list.trim(), rust_terms()),
        },
    )];
    for name in STD_CRATES {
        let before = found.len();
        for section in html.split("<h3>").skip(1) {
            let title = section.split("</h3>").next().unwrap_or_default();
            // "(sign) cfg-if-1.0.4"
            let version = title
                .split_whitespace()
                .last()
                .and_then(|title| title.strip_prefix(name)?.strip_prefix('-'));
            if !version.is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit())) {
                continue;
            }
            for file in section.split("<summary>").skip(1) {
                let path = between(file, "<code>", "</code>").map(plain);
                let text = between(file, "<pre>", "</pre>").map(plain);
                if let (Some(path), Some(text)) = (path, text)
                    && !text.is_empty()
                {
                    let user = format!("{name} (in the standard library of Rust)");
                    found.push((user, Text { path, text }));
                }
            }
        }
        if found.len() == before {
            return Err(failed(&format!(
                "no text for {name}; look whether the library still uses it and mend STD_CRATES \
                 in crates/xtask/src/notices.rs"
            )));
        }
    }
    Ok(found)
}

fn rust_terms() -> String {
    format!(
        "MIT OR Apache-2.0. The Apache License 2.0 is printed in section 4.\n\n\
         MIT License\n\nCopyright (c) The Rust Project contributors\n\n{MIT_BODY}"
    )
}

/// The notices of the standard library from the toolchain that builds the program; the standard
/// text if the toolchain was installed without them.
fn rust_library() -> Res<Vec<(String, Text)>> {
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let output = std::process::Command::new(rustc)
        .args(["--print", "sysroot"])
        .current_dir(util::root())
        .output()
        .context("asking rustc for its folder")?;
    if !output.status.success() {
        return Err("rustc does not say where it lies".into());
    }
    let sysroot = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let place = Path::new(&sysroot).join("share/doc/rust");
    let page = place.join("COPYRIGHT-library.html");
    if !page.exists() {
        println!(
            "notices: no {}, the standard text is used for Rust",
            page.display()
        );
        return Ok(vec![(
            "the standard library of Rust".to_owned(),
            Text {
                path: "Standard text".to_owned(),
                text: rust_terms(),
            },
        )]);
    }
    let mut found = rust_notices(&util::read_text(&page)?)?;
    let unicode = util::read_text(&place.join("licenses/Unicode-3.0.txt"))?;
    found.push((
        "the standard library of Rust (Unicode tables)".to_owned(),
        Text {
            path: "Unicode-3.0.txt".to_owned(),
            text: unicode.replace("\r\n", "\n").trim().to_owned(),
        },
    ));
    Ok(found)
}

// ---------------------------------------------------------------------------------------------
// The notice file

/// What the notices need beside the crates.
pub struct Sources<'a> {
    /// The folders of our own crates, of which only the fonts matter.
    pub own_crates: &'a [PathBuf],
    pub heads: &'a [Head],
    /// The standard library of Rust: whom a text applies to, and the text.
    rust: &'a [(String, Text)],
    pub apache_text: &'a str,
}

/// Licence texts by their wording, each with its heading and with those it applies to.
type Groups = BTreeMap<String, (String, Vec<String>)>;

fn add_text(groups: &mut Groups, found: &Text, user: String) {
    let entry = groups.entry(found.text.clone()).or_insert_with(|| {
        let whole = format!("{}\n\n{}\n", found.path, found.text);
        (whole, Vec::new())
    });
    if !entry.1.contains(&user) {
        entry.1.push(user);
    }
}

/// The text of `THIRD-PARTY-NOTICES.txt` and the crates without any licence file. Crates and fonts
/// with the same licence text share one copy. A font without a text is an error, and so is a row of
/// `heads` that finds nothing.
pub fn render_notices(crates: &[Krate], sources: &Sources) -> Res<(String, Vec<String>)> {
    let mut papers = Vec::new();
    // Every font with the crate it lies in: (crate, folder of the crate, font).
    let mut fonts: Vec<(String, PathBuf, Font)> = Vec::new();
    for folder in sources.own_crates {
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        for font in papers_in(&name, folder)?.fonts {
            fonts.push((format!("FratoCAD, {name}"), folder.clone(), font));
        }
    }
    for krate in crates {
        let mut found = papers_of(krate)?;
        for font in std::mem::take(&mut found.fonts) {
            let label = format!("{} {}", krate.name, krate.version);
            fonts.push((label, krate.manifest_dir.clone(), font));
        }
        papers.push((krate, found));
    }
    let bare: Vec<String> = fonts
        .iter()
        .filter(|(_, _, font)| font.texts.is_empty())
        .map(|(label, folder, font)| format!("{label}: {} (in {})", font.path, folder.display()))
        .collect();
    if !bare.is_empty() {
        return Err(format!(
            "no licence text found for these fonts in the program:\n  {}\n\
             Look up the licence of the font where it comes from. A font of our own needs its text \
             beside it, named like the font, LICENSE.txt or OFL.txt. If a crate of others brings \
             the font, use a version that ships the text or one without the font. If the text lies \
             beside it under another name, enter it in FONT_TEXTS in crates/xtask/src/notices.rs.",
            bare.join("\n  ")
        ));
    }

    let mut out = String::new();
    let mut without_text = Vec::new();
    out.push_str("FratoCAD: third-party notices / Hinweise zu Drittsoftware\n");
    out.push_str("===========================================================\n\n");
    out.push_str(
        "FratoCAD itself is licensed under the MIT License or the Apache License 2.0, at your\n\
         option (files LICENSE-MIT and LICENSE-APACHE). The program contains the following\n\
         software of others, each under its own licence. Where a crate offers a choice of\n\
         licences (OR), you may use it under any one of them.\n\n\
         FratoCAD enthaelt die folgende Software Dritter unter deren jeweiliger Lizenz. Bietet ein\n\
         Paket mehrere Lizenzen zur Wahl an (OR), darfst du eine davon waehlen.\n\n",
    );

    out.push_str("1. Packages / Pakete\n--------------------\n\n");
    out.push_str("The standard library of Rust  (MIT OR Apache-2.0)\n");
    for krate in crates {
        let license = krate.license.as_deref().unwrap_or("(none)");
        out.push_str(&format!("{} {}  ({license})\n", krate.name, krate.version));
    }

    out.push_str(
        "\n2. Fonts / Schriften\n--------------------\n\n\
         As their packages ship them, with the texts from section 3 that apply. A package may bring fonts\n\
         that the program does not use. / Unveraendert aus ihren Paketen, mit den Texten aus Abschnitt 3, die\n\
         fuer sie gelten. Ein Paket kann Schriften enthalten, die das Programm nicht benutzt.\n\n",
    );
    for (label, _, font) in &fonts {
        let texts: Vec<&str> = font.texts.iter().map(|text| text.path.as_str()).collect();
        out.push_str(&format!("{}  ({label}): {}\n", font.path, texts.join(", ")));
    }

    out.push_str("\n3. Licence texts / Lizenztexte\n------------------------------\n");
    // The terms of the standard library of Rust refer to it.
    let mut needs_apache = !sources.rust.is_empty();
    let mut groups = Groups::new();
    for (user, text) in sources.rust {
        add_text(&mut groups, text, user.clone());
    }
    for head in sources.heads {
        let mut found = false;
        for krate in crates.iter().filter(|krate| krate.name == head.krate) {
            found = true;
            let text = terms_in_source(&krate.manifest_dir, head)?;
            let user = format!("{} {} (a part of it)", krate.name, krate.version);
            add_text(&mut groups, &text, user);
        }
        if !found {
            return Err(format!(
                "row {} {} of HEADS in crates/xtask/src/notices.rs: the crate is not in the \
                 program any more. Remove the row.",
                head.krate, head.file
            ));
        }
    }
    for (label, _, font) in &fonts {
        for text in &font.texts {
            add_text(&mut groups, text, format!("{} ({label})", font.path));
        }
    }
    for (krate, found) in &papers {
        let label = format!("{} {}", krate.name, krate.version);
        for text in &found.whole {
            add_text(&mut groups, text, label.clone());
        }
        for text in &found.parts {
            add_text(
                &mut groups,
                text,
                format!("{label} ({})", folder(&text.path)),
            );
        }
        if !found.whole.is_empty() {
            continue;
        }
        let of_parts = !found.parts.is_empty() || fonts.iter().any(|(owner, _, _)| *owner == label);
        let mut note = if of_parts {
            "The licence files in this package are for its fonts or other parts and stand there.\n\
             Licence"
                .to_owned()
        } else {
            without_text.push(label.clone());
            "No licence file ships with this package. Licence".to_owned()
        };
        note.push_str(&format!(
            " according to its Cargo.toml: {}.\n",
            krate.license.as_deref().unwrap_or("(none)")
        ));
        if !krate.authors.is_empty() {
            note.push_str(&format!("Authors: {}\n", krate.authors.join(", ")));
        }
        if let Some(repository) = &krate.repository {
            note.push_str(&format!("Source: {repository}\n"));
        }
        let expression = krate.license.as_deref().unwrap_or("");
        if expression.contains("MIT") {
            let holders: Vec<String> = krate
                .authors
                .iter()
                .map(|author| author.split('<').next().unwrap_or("").trim().to_owned())
                .collect();
            // Without authors the package names nobody; its repository says who they are.
            let holders = if holders.is_empty() {
                let place = krate.repository.as_deref().unwrap_or("crates.io");
                format!("the authors of {} ({place})", krate.name)
            } else {
                holders.join(", ")
            };
            note.push_str(&format!(
                "\nMIT License (standard text; the holder is taken from the authors of the package)\n\nCopyright (c) {holders}\n\n{MIT_BODY}\n"
            ));
        }
        if expression.contains("Apache-2.0") {
            note.push_str(
                "\nThe Apache License 2.0 applies as well; its text is printed in section 4.\n",
            );
            needs_apache = true;
        }
        let entry = groups.entry(note.clone()).or_insert((note, Vec::new()));
        entry.1.push(label);
    }
    let mut ordered: Vec<(String, Vec<String>)> = groups.into_values().collect();
    ordered.sort_by(|a, b| a.1.cmp(&b.1));
    for (text, users) in ordered {
        out.push_str("\n================================================================\n");
        out.push_str(&format!("Applies to: {}\n\n", users.join(", ")));
        out.push_str(&text);
    }
    if needs_apache {
        out.push_str("\n================================================================\n");
        out.push_str("4. Apache License 2.0 (standard text)\n\n");
        out.push_str(sources.apache_text.trim());
        out.push('\n');
    }
    Ok((out, without_text))
}

/// The MIT permission text without the copyright line.
const MIT_BODY: &str = "Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the \"Software\"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:\n\nThe above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.\n\nTHE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.";

/// The folders of our own crates.
fn own_crates() -> Res<Vec<PathBuf>> {
    let place = util::root().join("crates");
    let mut folders = Vec::new();
    for entry in std::fs::read_dir(&place).context(format!("reading {}", place.display()))? {
        let folder = entry
            .context(format!("reading {}", place.display()))?
            .path();
        if folder.is_dir() {
            folders.push(folder);
        }
    }
    folders.sort();
    Ok(folders)
}

/// Notice text for the current tree.
pub fn build_notices() -> Res<(String, Vec<String>)> {
    let (crates, _) = program_crates()?;
    let problems = violations(&crates);
    if !problems.is_empty() {
        return Err(format!(
            "licence check failed:\n  {}",
            problems.join("\n  ")
        ));
    }
    let apache = util::read_text(&util::root().join("LICENSE-APACHE"))?;
    render_notices(
        &crates,
        &Sources {
            own_crates: &own_crates()?,
            heads: &HEADS,
            rust: &rust_library()?,
            apache_text: &apache,
        },
    )
}

// ---------------------------------------------------------------------------------------------
// Commands

pub fn check_command() -> Res<()> {
    let (crates, _) = program_crates()?;
    let problems = violations(&crates);
    if problems.is_empty() {
        println!(
            "licenses: {} crates in the program, all on the allowed list",
            crates.len()
        );
        Ok(())
    } else {
        Err(format!(
            "licence check failed:\n  {}",
            problems.join("\n  ")
        ))
    }
}

pub fn write_command(file: Option<&str>) -> Res<()> {
    let (text, without_text) = build_notices()?;
    let path = match file {
        Some(file) => PathBuf::from(file),
        None => crate::icons::target_dir()?.join("package/THIRD-PARTY-NOTICES.txt"),
    };
    util::write(&path, text.as_bytes())?;
    println!("notices: {} bytes in {}", text.len(), path.display());
    if !without_text.is_empty() {
        println!(
            "notices: {} packages ship no licence file, noted by Cargo.toml data: {}",
            without_text.len(),
            without_text.join(", ")
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn krate(name: &str, license: Option<&str>) -> Krate {
        Krate {
            name: name.into(),
            version: "1.0.0".into(),
            license: license.map(str::to_owned),
            authors: Vec::new(),
            repository: None,
            manifest_dir: PathBuf::new(),
            from_git: false,
        }
    }

    #[test]
    fn licence_expressions_are_judged_by_or_and_and() {
        // (expression, allowed?). OR needs one allowed side, AND needs both, an unknown name or
        // exception fails, and a copyleft licence is refused even next to a permissive one with AND.
        let table = [
            ("MIT", true),
            ("MIT OR Apache-2.0", true),
            ("MIT/Apache-2.0", true),
            ("(MIT OR Apache-2.0) AND Unicode-3.0", true),
            ("Apache-2.0 WITH LLVM-exception", true),
            ("MIT OR GPL-3.0-only", true),
            ("Apache-2.0 OR LGPL-2.1-or-later OR MIT", true),
            ("GPL-3.0-only", false),
            ("LGPL-2.1-or-later", false),
            ("MIT AND GPL-2.0-only", false),
            ("AGPL-3.0 OR GPL-2.0", false),
            ("Apache-2.0 WITH GCC-exception-3.1", false),
            ("MIT OR", false),
            ("", false),
        ];
        for (expression, expected) in table {
            assert_eq!(is_allowed(expression), expected, "{expression}");
        }
    }

    #[test]
    fn a_forbidden_or_missing_licence_is_reported_by_name() {
        let crates = [
            krate("good", Some("MIT OR Apache-2.0")),
            krate("copyleft", Some("GPL-3.0-only")),
            krate("unknown", None),
        ];
        let found = violations(&crates);
        assert_eq!(found.len(), 2);
        assert!(found.iter().any(|line| line.starts_with("copyleft 1.0.0")));
        assert!(found.iter().any(|line| line.starts_with("unknown 1.0.0")));
    }

    #[test]
    fn only_normal_dependencies_of_the_program_are_collected() {
        // fratocad -> normal: a, dev-only: t; a -> build-only: b. Our own crates are left out.
        let metadata: Value = serde_json::json!({
            "packages": [
                {"id": "f", "name": "fratocad", "version": "0.1.0", "source": null, "manifest_path": "/f/Cargo.toml"},
                {"id": "a", "name": "a", "version": "1.0.0", "source": "registry+x", "license": "MIT", "manifest_path": "/a/Cargo.toml"},
                {"id": "t", "name": "t", "version": "1.0.0", "source": "registry+x", "license": "GPL-3.0", "manifest_path": "/t/Cargo.toml"},
                {"id": "b", "name": "b", "version": "1.0.0", "source": "registry+x", "license": "GPL-3.0", "manifest_path": "/b/Cargo.toml"}
            ],
            "resolve": {"nodes": [
                {"id": "f", "deps": [
                    {"pkg": "a", "dep_kinds": [{"kind": null, "target": null}]},
                    {"pkg": "t", "dep_kinds": [{"kind": "dev", "target": null}]}]},
                {"id": "a", "deps": [{"pkg": "b", "dep_kinds": [{"kind": "build", "target": null}]}]},
                {"id": "t", "deps": []},
                {"id": "b", "deps": []}
            ]}
        });
        let crates = crates_from_metadata(&metadata).expect("metadata is well formed");
        let names: Vec<&str> = crates.iter().map(|krate| krate.name.as_str()).collect();
        assert_eq!(names, ["a"]);
    }

    /// The notices of one crate with these files, or the error.
    fn notices_of(name: &str, files: &[(&str, &str)], heads: &[Head]) -> Res<String> {
        let place = tempfile::tempdir().expect("a folder for the crate");
        for (path, text) in files {
            util::write(&place.path().join(path), text.as_bytes()).expect("a file");
        }
        let mut one = krate(name, Some("MIT"));
        one.manifest_dir = place.path().to_path_buf();
        let sources = Sources {
            own_crates: &[],
            heads,
            rust: &[],
            apache_text: "apache",
        };
        render_notices(&[one], &sources).map(|(text, _)| text + "(end)")
    }

    /// What the notices say, or what the error names.
    type Expected<'a> = Result<&'a [&'a str], &'a [&'a str]>;

    fn compare(case: &str, found: Res<String>, expected: Expected) {
        let (text, needles) = match (found, expected) {
            (Ok(text), Ok(needles)) | (Err(text), Err(needles)) => (text, needles),
            (other, _) => panic!("{case}: {other:?}"),
        };
        for needle in needles {
            assert!(
                text.contains(needle),
                "{case}: {needle:?} is not in\n{text}"
            );
        }
    }

    #[test]
    fn a_font_needs_its_licence_text_and_texts_in_subfolders_are_found() {
        // The folder of fonts of egui: two with a text of their name, three by `FONT_TEXTS`.
        const EGUI: [(&str, &str); 10] = [
            ("f/Hack-Regular.ttf", ""),
            ("f/Hack-Regular.txt", "Copyright of Hack"),
            ("f/egui-icons.ttf", ""),
            (
                "f/egui-icons.txt",
                "The license: see emoji-icon-font-mit-license.txt.",
            ),
            ("f/emoji-icon-font.ttf", ""),
            ("f/emoji-icon-font-mit-license.txt", "Copyright of emoji"),
            ("f/NotoEmoji-Regular.ttf", ""),
            ("f/OFL.txt", "open font"),
            ("f/Ubuntu-Light.ttf", ""),
            ("f/UFL.txt", "ubuntu font"),
        ];
        let egui = "epaint_default_fonts";
        let compare_egui = |without: &str, more: &[(&str, &str)], expected: Expected| {
            let mut files: Vec<(&str, &str)> = EGUI.to_vec();
            files.retain(|(path, _)| *path != without);
            files.extend(more);
            let case = format!("egui without {without:?}, with {more:?}");
            compare(&case, notices_of(egui, &files, &[]), expected);
        };
        compare_egui(
            "",
            &[],
            Ok(&[
                "f/Hack-Regular.ttf  (epaint_default_fonts 1.0.0): f/Hack-Regular.txt\n",
                "f/NotoEmoji-Regular.ttf  (epaint_default_fonts 1.0.0): f/OFL.txt\n",
                "f/Ubuntu-Light.ttf  (epaint_default_fonts 1.0.0): f/UFL.txt\n",
                "f/emoji-icon-font.ttf  (epaint_default_fonts 1.0.0): f/emoji-icon-font-mit-license.txt\n",
                "f/egui-icons.ttf  (epaint_default_fonts 1.0.0): f/egui-icons.txt, f/emoji-icon-font-mit-license.txt\n",
                "Applies to: f/Ubuntu-Light.ttf (epaint_default_fonts 1.0.0)\n\nf/UFL.txt\n\nubuntu font\n",
            ]),
        );
        // A text that goes missing in an update must not be replaced by the one of a neighbour.
        compare_egui("f/Hack-Regular.txt", &[], Err(&["f/Hack-Regular.ttf"]));
        compare_egui(
            "f/emoji-icon-font-mit-license.txt",
            &[],
            Err(&["f/emoji-icon-font.ttf", "f/egui-icons.ttf"]),
        );
        compare_egui("", &[("f/NewSigns.ttf", "")], Err(&["f/NewSigns.ttf"]));

        // (case, files of the crate `x` with their text, what comes out).
        type Case<'a> = (&'a str, &'a [(&'a str, &'a str)], Expected<'a>);
        let table: [Case; 7] = [
            (
                "a text for a part of the crate, and none for the crate itself",
                &[
                    ("src/spin/LICENSE", "terms of spin"),
                    ("src/license.rs", "code"),
                ],
                Ok(&[
                    "Applies to: x 1.0.0 (src/spin)\n\nsrc/spin/LICENSE\n\nterms of spin\n",
                    "for its fonts or other parts",
                    "Copyright (c) the authors of x (crates.io)",
                ]),
            ),
            (
                "one general text for all fonts of a folder",
                &[
                    ("f/A-Bold.ttf", ""),
                    ("f/A-Thin.ttf", ""),
                    ("f/OFL.txt", "open font"),
                ],
                Ok(&["f/A-Bold.ttf  (x 1.0.0): f/OFL.txt\nf/A-Thin.ttf  (x 1.0.0): f/OFL.txt\n"]),
            ),
            (
                "a font without a text",
                &[("LICENSE", "of the code"), ("f/Bare.otf", "")],
                Err(&["x 1.0.0: f/Bare.otf"]),
            ),
            (
                "a text with the name of a font that is not there",
                &[
                    ("f/Bare.woff2", ""),
                    ("f/Inter-license.txt", "Copyright of Inter"),
                ],
                Err(&["x 1.0.0: f/Bare.woff2"]),
            ),
            (
                "a text in tests does not count for a font elsewhere",
                &[("tests/f/OFL.txt", "open font"), ("f/Bare.ttf", "")],
                Err(&["x 1.0.0: f/Bare.ttf"]),
            ),
            (
                "a font in tests is not in the program",
                &[("tests/f/Bare.ttf", ""), ("LICENSE", "of the code")],
                Ok(&["Applies to: x 1.0.0\n\nLICENSE\n\nof the code\n"]),
            ),
            (
                "a link that git wrote as a file is no text",
                &[("LICENSE", "../../LICENSE")],
                Ok(&["No licence file ships with this package"]),
            ),
        ];
        for (case, files, expected) in table {
            compare(case, notices_of("x", files, &[]), expected);
        }
    }

    #[test]
    fn terms_in_a_source_file_are_printed_and_missed_when_they_go() {
        let head = |krate| Head {
            krate,
            file: "src/a.rs",
            from: "Copyright Ann",
            to: "is preserved.",
            say: "Based on work of Ann.",
        };
        // (case, crate of the row, source file, what comes out).
        let table: [(&str, &str, (&str, &str), Expected); 5] = [
            (
                "line comments, the code around them stays out",
                "x",
                (
                    "src/a.rs",
                    "use a;\n// Copyright Ann\n//\n//   1. This notice\n// is preserved.\nfn b() {}\n",
                ),
                Ok(&[
                    "Applies to: x 1.0.0 (a part of it)\n\nsrc/a.rs (comment in the source)\n\n\
                     Based on work of Ann.\n\nCopyright Ann\n\n  1. This notice\nis preserved.\n(end)",
                ]),
            ),
            (
                "a block comment",
                "x",
                (
                    "src/a.rs",
                    "/* Copyright Ann\n *\n * This notice\n * is preserved.\n */\n",
                ),
                Ok(&["Copyright Ann\n\nThis notice\nis preserved.\n(end)"]),
            ),
            (
                "the last words are gone",
                "x",
                ("src/a.rs", "// Copyright Ann\nfn b() {}\n"),
                Err(&["row x src/a.rs", "\"is preserved.\""]),
            ),
            (
                "the file is gone",
                "x",
                ("src/b.rs", "// Copyright Ann\n// is preserved.\n"),
                Err(&["row x src/a.rs"]),
            ),
            (
                "the crate is gone",
                "y",
                ("src/a.rs", ""),
                Err(&["row y src/a.rs"]),
            ),
        ];
        for (case, of, file, expected) in table {
            compare(case, notices_of("x", &[file], &[head(of)]), expected);
        }
    }

    #[test]
    fn the_page_of_the_rust_library_gives_its_own_terms_and_those_of_its_crates() {
        let section = |name: &str| {
            format!(
                "<h3>* {name}</h3><details><summary><code>LICENSE-MIT</code></summary>\n<pre>\n\
                 Copyright &#34;{name}&#34;\n</pre></details>\n"
            )
        };
        let page = |crates: &[&str]| {
            let sections: String = crates.iter().map(|name| section(name)).collect();
            format!(
                "<h2 id=\"in-tree-files\">Files</h2>\n<b>File/Directory:</b> <code>core</code>\n\
                 <p><b>License:</b> MIT</p>\n<h2 id=\"out-of-tree-dependencies\">Crates</h2>\n{sections}"
            )
        };
        let all = [
            "cfg-if-1.0.4",
            "hashbrown-0.17.1",
            "clap-4.6.0",
            "rustc-demangle-0.1.28",
            "windows-link-0.2.1",
        ];
        let found = rust_notices(&page(&all)).expect("the page is complete");
        let own = found.first().expect("the library itself");
        assert!(
            own.1
                .text
                .starts_with("File/Directory: core\nLicense: MIT\n")
        );
        let texts: Vec<&str> = found[1..]
            .iter()
            .map(|(_, text)| text.text.as_str())
            .collect();
        // Without clap, which only builds the library.
        assert_eq!(
            texts,
            [
                "Copyright \"cfg-if-1.0.4\"",
                "Copyright \"hashbrown-0.17.1\"",
                "Copyright \"rustc-demangle-0.1.28\"",
                "Copyright \"windows-link-0.2.1\"",
            ]
        );
        let error = rust_notices(&page(&all[1..])).expect_err("cfg-if has no text");
        assert!(error.contains("cfg-if"), "{error}");
    }
}
