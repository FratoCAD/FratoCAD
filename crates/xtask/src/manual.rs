//! `cargo run -p xtask -- manual`: the German manual in `docs/handbuch/*.md` and the English one in
//! `docs/handbuch/en/*.md`, each as one HTML file.
//!
//! A file stands on its own: pictures are embedded as data, the style is inside, there is no script
//! and the page asks for nothing from the network (a content policy in the head says so, too). It has
//! a table of contents and reads on screen and on paper. They land in `<target>/package/`, and
//! `package` puts them next to the program.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use base64::Engine;
use frato_command::Language;
use pulldown_cmark::{CowStr, Event, HeadingLevel, Options, Parser, Tag, TagEnd, html};

use crate::commands_page;
use crate::icons;
use crate::util::{self, Context, Res};

/// The manual in one language.
pub struct Edition {
    language: Language,
    /// The name of the file next to the program.
    pub file_name: &'static str,
    code: &'static str,
    title: &'static str,
    /// Stands before the version.
    about: &'static str,
    contents: &'static str,
}

pub const GERMAN: Edition = Edition {
    language: Language::German,
    file_name: crate::msi_package::GERMAN.manual,
    code: "de",
    title: "FratoCAD Handbuch",
    about: "Zur Alpha",
    contents: "Inhalt",
};

pub const ENGLISH: Edition = Edition {
    language: Language::English,
    file_name: crate::msi_package::ENGLISH.manual,
    code: "en",
    title: "FratoCAD Manual",
    about: "For alpha",
    contents: "Contents",
};

/// The order of the pages. Pages that are not named here follow, sorted by name.
const ORDER: [&str; 24] = [
    "index",
    "diese-alpha",
    "erste-schritte",
    "konstruieren",
    "verbindungen",
    "carport",
    "waende",
    "fachwerk",
    "fenster",
    "detailgruppen",
    "decken",
    "kran",
    "treppen",
    "umwehrung",
    "wiederverwenden",
    "listen",
    "materialien",
    "zeichnungen",
    "bauantrag-plan",
    "austausch",
    "baugruppen-ansichten",
    "ki-zugang",
    "alle-befehle",
    "tasten",
];

/// The most a picture may be: the file should stay far below 10 MB.
const MOST_PICTURE: usize = 300_000;

const STYLE: &str = "\
html { font-family: 'Segoe UI', Roboto, 'Helvetica Neue', Arial, sans-serif; line-height: 1.5; color: #1d1d1b; background: #fff; }
body { margin: 0 auto; padding: 1rem 1.25rem 4rem; max-width: 50rem; }
header.titel { border-bottom: 3px solid #8a5a2b; margin-bottom: 1.5rem; }
header.titel p { margin: 0 0 .75rem; color: #555; }
h1 { font-size: 1.9rem; margin: 2.5rem 0 .75rem; border-bottom: 1px solid #bbb; padding-bottom: .25rem; }
h2 { font-size: 1.4rem; margin: 2rem 0 .5rem; }
h3 { font-size: 1.15rem; margin: 1.5rem 0 .4rem; }
h4 { font-size: 1rem; margin: 1.2rem 0 .3rem; }
a { color: #0b5394; }
nav.inhalt { background: #f6f3ee; border: 1px solid #ddd; border-radius: 4px; padding: .5rem 1.25rem; margin-bottom: 2rem; }
nav.inhalt ol, nav.inhalt ul { margin: .15rem 0; padding-left: 1.25rem; }
nav.inhalt > ol > li { margin: .4rem 0; font-weight: 600; }
nav.inhalt > ol > li > ul { font-weight: 400; font-size: .95rem; columns: 2; column-gap: 2rem; }
code { font-family: Consolas, 'Cascadia Mono', monospace; font-size: .92em; background: #f1efeb; padding: 0 .25em; border-radius: 3px; }
pre { background: #f1efeb; padding: .6rem .8rem; border-radius: 4px; overflow-x: auto; white-space: pre-wrap; word-break: break-word; }
pre code { background: none; padding: 0; }
table { border-collapse: collapse; margin: 1rem 0; max-width: 100%; display: block; overflow-x: auto; }
th, td { border: 1px solid #c8c3ba; padding: .3rem .6rem; text-align: left; vertical-align: top; }
th { background: #efebe3; }
img { max-width: 100%; height: auto; border: 1px solid #ccc; }
blockquote { margin: 1rem 0; padding: .1rem 1rem; border-left: 4px solid #c9a46b; background: #faf7f1; }
@media print {
  html { font-size: 10.5pt; }
  body { max-width: none; padding: 0; }
  h1 { break-before: page; }
  header.titel + nav.inhalt + section h1:first-child { break-before: auto; }
  h1, h2, h3, h4 { break-after: avoid; }
  pre, table, img, blockquote { break-inside: avoid; }
  a { color: inherit; text-decoration: none; }
  nav.inhalt { border: none; background: none; }
}
";

/// One file of the manual: its name without the ending and its Markdown text.
pub struct Page {
    pub stem: String,
    pub text: String,
}

/// A heading for the table of contents.
struct Entry {
    level: u8,
    id: String,
    title: String,
}

/// The finished HTML file and the number of pages.
pub fn render(edition: &Edition) -> Res<(String, usize)> {
    let folder = util::root().join("docs").join("handbuch");
    let german = all_pages(&folder, Language::German)?;
    let translated = match edition.language {
        Language::German => None,
        Language::English => Some(all_pages(&folder.join("en"), Language::English)?),
    };
    let metadata = icons::cargo_metadata_no_deps()?;
    let version = util::version(&metadata)?;
    let pages = translated.as_ref().unwrap_or(&german);
    let html = build(edition, pages, &german, &version, &|name| {
        read_picture(&folder, name)
    })?;
    Ok((html, pages.len()))
}

pub fn run() -> Res<()> {
    for edition in [&GERMAN, &ENGLISH] {
        let (html, pages) = render(edition)?;
        let target = icons::target_dir()?.join("package").join(edition.file_name);
        util::write(&target, html.as_bytes())?;
        println!(
            "manual: {pages} pages, {} ({:.1} MiB)",
            target.display(),
            html.len() as f64 / 1_048_576.0
        );
    }
    Ok(())
}

/// The pages of the folder and the page of all commands, which is made and not written, in their order.
fn all_pages(folder: &Path, language: Language) -> Res<Vec<Page>> {
    let mut pages = read_pages(folder)?;
    pages.push(Page {
        stem: commands_page::STEM.to_owned(),
        text: commands_page::page(&frato_session::SPECS, language),
    });
    pages.sort_by_key(|page| {
        let place = ORDER.iter().position(|name| *name == page.stem);
        (place.unwrap_or(ORDER.len()), page.stem.clone())
    });
    Ok(pages)
}

fn read_pages(folder: &Path) -> Res<Vec<Page>> {
    let mut stems = Vec::new();
    for entry in std::fs::read_dir(folder).context(format!("reading {}", folder.display()))? {
        let path = entry.context("reading the folder")?.path();
        if path.extension().is_some_and(|ext| ext == "md")
            && let Some(stem) = path.file_stem().and_then(|stem| stem.to_str())
        {
            stems.push(stem.to_owned());
        }
    }
    stems
        .into_iter()
        .map(|stem| {
            let text = util::read_text(&folder.join(format!("{stem}.md")))?;
            Ok(Page { stem, text })
        })
        .collect()
}

fn read_picture(folder: &Path, name: &str) -> Res<Vec<u8>> {
    // Only pictures inside the folder of the manual.
    let plain = !name.starts_with('/')
        && !name.contains("..")
        && !name.contains('\\')
        && !name.contains(':');
    if !plain {
        return Err(format!("the picture {name} lies outside the manual"));
    }
    util::read(&folder.join(name))
}

/// The whole document. `picture` returns the bytes of a picture by the name used in the Markdown.
///
/// `german` are the pages of the German manual. Links in a translation name the headings of these, and
/// lead to the heading at the same place of the translated page.
pub fn build(
    edition: &Edition,
    pages: &[Page],
    german: &[Page],
    version: &str,
    picture: &dyn Fn(&str) -> Res<Vec<u8>>,
) -> Res<String> {
    let toc = headings(pages)?;
    let german_entries = headings(german)?;
    let anchors = Anchors {
        own: by_stem(pages, &toc),
        german: by_stem(german, &german_entries),
    };
    let mut body = String::new();
    for (page, entries) in pages.iter().zip(&toc) {
        body.push_str(&render_page(page, entries, &anchors, picture)?);
    }

    let mut out = String::new();
    out.push_str(&format!(
        "<!DOCTYPE html>\n<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">\n",
        edition.code
    ));
    out.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    // Nothing may be loaded from anywhere, and nothing may run.
    out.push_str("<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'\">\n");
    out.push_str(&format!("<title>{}</title>\n<style>\n", edition.title));
    out.push_str(STYLE);
    out.push_str("</style>\n</head>\n<body>\n");
    out.push_str(&format!(
        "<header class=\"titel\"><h1 style=\"border:0;margin:.5rem 0 .25rem;break-before:auto\">{}</h1><p>{} {}</p></header>\n",
        edition.title,
        edition.about,
        escape(version)
    ));
    out.push_str(&format!(
        "<nav class=\"inhalt\" aria-label=\"{}\">\n<ol>\n",
        edition.contents
    ));
    for entries in &toc {
        let mut iter = entries.iter();
        let Some(first) = iter.next() else { continue };
        out.push_str(&format!(
            "<li><a href=\"#{}\">{}</a>",
            first.id,
            escape(&first.title)
        ));
        let subs: Vec<&Entry> = iter.filter(|entry| entry.level == 2).collect();
        if !subs.is_empty() {
            out.push_str("\n<ul>");
            for sub in subs {
                out.push_str(&format!(
                    "<li><a href=\"#{}\">{}</a></li>",
                    sub.id,
                    escape(&sub.title)
                ));
            }
            out.push_str("</ul>\n");
        }
        out.push_str("</li>\n");
    }
    out.push_str("</ol>\n</nav>\n<main>\n");
    out.push_str(&body);
    out.push_str("</main>\n</body>\n</html>\n");
    Ok(out)
}

fn events(page: &Page) -> Parser<'_> {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    Parser::new_ext(&page.text, options)
}

/// The headings of every page, with an anchor that no other one has.
fn headings(pages: &[Page]) -> Res<Vec<Vec<Entry>>> {
    let mut taken = HashSet::new();
    let mut all = Vec::new();
    for page in pages {
        let mut entries: Vec<Entry> = Vec::new();
        let mut open: Option<(HeadingLevel, String)> = None;
        for event in events(page) {
            match event {
                Event::Start(Tag::Heading { level, .. }) => open = Some((level, String::new())),
                Event::Text(text) | Event::Code(text) => {
                    if let Some((_, title)) = open.as_mut() {
                        title.push_str(&text);
                    }
                }
                Event::End(TagEnd::Heading(_)) => {
                    let Some((level, title)) = open.take() else {
                        continue;
                    };
                    let id = if entries.is_empty() {
                        page.stem.clone()
                    } else {
                        unique(&format!("{}-{}", page.stem, slug(&title)), &taken)
                    };
                    taken.insert(id.clone());
                    entries.push(Entry {
                        level: heading_number(level),
                        id,
                        title: title.trim().to_owned(),
                    });
                }
                _ => {}
            }
        }
        if entries.is_empty() {
            return Err(format!("the page {} has no heading", page.stem));
        }
        all.push(entries);
    }
    Ok(all)
}

fn by_stem<'a>(pages: &'a [Page], entries: &'a [Vec<Entry>]) -> HashMap<&'a str, &'a [Entry]> {
    let stems = pages.iter().map(|page| page.stem.as_str());
    stems.zip(entries.iter().map(Vec::as_slice)).collect()
}

/// Where links can lead.
struct Anchors<'a> {
    own: HashMap<&'a str, &'a [Entry]>,
    german: HashMap<&'a str, &'a [Entry]>,
}

impl Anchors<'_> {
    /// `waende.md` becomes `#waende`, `waende.md#x` becomes the anchor of that heading.
    /// Addresses outside the manual stay as they are.
    fn target(&self, page: &str, dest: &str) -> Res<String> {
        let (path, fragment) = match dest.split_once('#') {
            Some((path, fragment)) => (path, Some(fragment)),
            None => (dest, None),
        };
        let stem = match path.strip_suffix(".md") {
            Some(stem) => stem,
            None if path.is_empty() => page,
            None => return Ok(dest.to_owned()),
        };
        let nowhere = || format!("the page {page} has a link to {dest}, which is not there");
        let german = self.german.get(stem).ok_or_else(nowhere)?;
        let place = match fragment {
            None => 0,
            Some(fragment) => {
                let id = format!("{stem}-{}", slug(fragment));
                let mut entries = german.iter();
                entries
                    .position(|entry| entry.id == id)
                    .ok_or_else(nowhere)?
            }
        };
        let own = self.own.get(stem).ok_or_else(nowhere)?;
        let entry = own.get(place).ok_or_else(nowhere)?;
        Ok(format!("#{}", entry.id))
    }
}

fn render_page(
    page: &Page,
    entries: &[Entry],
    anchors: &Anchors<'_>,
    picture: &dyn Fn(&str) -> Res<Vec<u8>>,
) -> Res<String> {
    let mut shown: Vec<Event> = Vec::new();
    let mut ids = entries.iter().map(|entry| entry.id.clone());

    for event in events(page) {
        match event {
            // Raw HTML would let a page carry script or ask the network for something.
            Event::Html(_) | Event::InlineHtml(_) => {}
            Event::Start(Tag::Heading { level, .. }) => {
                shown.push(Event::Start(Tag::Heading {
                    level,
                    id: ids.next().map(CowStr::from),
                    classes: Vec::new(),
                    attrs: Vec::new(),
                }));
            }
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => shown.push(Event::Start(Tag::Link {
                link_type,
                dest_url: CowStr::from(anchors.target(&page.stem, &dest_url)?),
                title,
                id,
            })),
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                // The translated pages lie one folder deeper than the pictures.
                let name = dest_url.strip_prefix("../").unwrap_or(&dest_url);
                let bytes = picture(name)?;
                if bytes.len() > MOST_PICTURE {
                    return Err(format!(
                        "the picture {dest_url} has {} bytes, more than the {MOST_PICTURE} allowed",
                        bytes.len()
                    ));
                }
                let kind = if dest_url.ends_with(".png") {
                    "png"
                } else if dest_url.ends_with(".jpg") || dest_url.ends_with(".jpeg") {
                    "jpeg"
                } else if dest_url.ends_with(".svg") {
                    "svg+xml"
                } else {
                    return Err(format!(
                        "the picture {dest_url} is neither PNG nor JPEG nor SVG"
                    ));
                };
                let data = base64::engine::general_purpose::STANDARD.encode(bytes);
                shown.push(Event::Start(Tag::Image {
                    link_type,
                    dest_url: CowStr::from(format!("data:image/{kind};base64,{data}")),
                    title,
                    id,
                }));
            }
            other => shown.push(other),
        }
    }
    let mut section = String::new();
    section.push_str(&format!(
        "<section class=\"seite\" id=\"seite-{}\">\n",
        page.stem
    ));
    html::push_html(&mut section, shown.into_iter());
    section.push_str("</section>\n");
    Ok(section)
}

fn heading_number(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

/// A name for an anchor: lower case, umlauts spelled out, other signs become hyphens.
fn slug(text: &str) -> String {
    let mut out = String::new();
    for character in text.chars().flat_map(char::to_lowercase) {
        match character {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'ß' => out.push_str("ss"),
            c if c.is_ascii_alphanumeric() => out.push(c),
            _ => {
                if !out.ends_with('-') && !out.is_empty() {
                    out.push('-');
                }
            }
        }
    }
    let trimmed = out.trim_end_matches('-');
    if trimmed.is_empty() {
        "teil".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn unique(base: &str, taken: &HashSet<String>) -> String {
    if !taken.contains(base) {
        return base.to_owned();
    }
    (2..)
        .map(|number| format!("{base}-{number}"))
        .find(|candidate| !taken.contains(candidate))
        .unwrap_or_else(|| base.to_owned())
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(stem: &str, text: &str) -> Page {
        Page {
            stem: stem.to_owned(),
            text: text.to_owned(),
        }
    }

    fn picture(name: &str) -> Res<Vec<u8>> {
        if name == "bilder/a.png" {
            Ok(vec![1, 2, 3])
        } else {
            Err(format!("no picture {name}"))
        }
    }

    #[test]
    fn the_file_stands_alone_and_its_links_lead_to_its_own_pages() {
        let pages = [
            page(
                "index",
                "# Anfang\n\nSiehe [Wände](waende.md) und [Dach](waende.md#Dächer) und [außen](https://example.org/x).\n\n<script>alert(1)</script>\n\n<!-- TODO -->\n\n\
                 ![Bild](bilder/a.png)\n",
            ),
            page(
                "waende",
                "# Wände\n\n## Dächer\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n## Dächer\n",
            ),
        ];
        let out = build(&GERMAN, &pages, &pages, "0.1.0", &picture).expect("builds");
        // Hostile or leftover raw HTML is gone, the picture is inside the file.
        assert!(!out.contains("<script>"), "script survived");
        assert!(!out.contains("TODO"), "comment survived");
        assert!(out.contains("src=\"data:image/png;base64,AQID\""), "{out}");
        // Links between pages become anchors, outside links stay.
        assert!(out.contains("href=\"#waende\""));
        assert!(out.contains("href=\"#waende-daecher\""));
        assert!(out.contains("href=\"https://example.org/x\""));
        // Equal headings get different anchors, and the contents lists both pages.
        assert!(out.contains("id=\"waende-daecher\""));
        assert!(out.contains("id=\"waende-daecher-2\""));
        assert!(out.contains("<nav class=\"inhalt\""));
        assert!(out.contains("<li><a href=\"#waende\">Wände</a>"));
        // Nothing is fetched: the only address in an attribute that loads is a data address.
        assert!(!out.contains("src=\"http"));
        assert!(out.contains("default-src 'none'"));
    }

    #[test]
    fn a_translation_leads_to_its_own_headings_and_a_link_to_nowhere_stops_the_build() {
        let german = [
            page("index", "# Anfang\n\n[Dach](waende.md#dächer)\n"),
            page(
                "waende",
                "# Wände\n\n## Türen\n\n## Dächer\n\n[oben](#türen)\n",
            ),
        ];
        let english = [
            page(
                "index",
                "# Start\n\n[roof](waende.md#dächer) ![a](../bilder/a.png)\n",
            ),
            page(
                "waende",
                "# Walls\n\n## Doors\n\n## Roofs\n\n[above](#türen)\n",
            ),
        ];
        let out = build(&ENGLISH, &english, &german, "1", &picture).expect("builds");
        // The third heading of the German page is the third of the English one, "Roofs".
        assert!(out.contains("<a href=\"#waende-roofs\">roof</a>"), "{out}");
        assert!(out.contains("<a href=\"#waende-doors\">above</a>"), "{out}");
        // The pictures lie one folder higher.
        assert!(out.contains("</a> <img"), "{out}");
        // A page that nobody has translated stops the build where a link leads to it.
        let untranslated = build(&ENGLISH, &english[..1], &german, "1", &picture);
        let error = untranslated.expect_err("a link to a missing page");
        assert!(error.contains("waende.md#dächer"), "{error}");
        // In either language a link to a heading that is gone stops the build.
        for dest in ["waende.md#fenster", "#fenster", "fort.md"] {
            let broken = [page("waende", &format!("# Wände\n\n[x]({dest})\n"))];
            let error = build(&GERMAN, &broken, &broken, "1", &picture).expect_err(dest);
            assert!(error.contains(dest), "{error}");
        }
    }

    #[test]
    fn a_picture_outside_the_manual_or_of_a_wrong_kind_stops_the_build() {
        let outside = [page("index", "# A\n\n![x](bilder/b.png)\n")];
        assert!(build(&GERMAN, &outside, &outside, "1", &picture).is_err());
        let wrong = [page("index", "# A\n\n![x](bilder/a.gif)\n")];
        let reads_anything = |_: &str| Ok(vec![0u8]);
        assert!(build(&GERMAN, &wrong, &wrong, "1", &reads_anything).is_err());
        assert!(read_picture(Path::new("."), "../x.png").is_err());
        assert!(read_picture(Path::new("."), "C:/x.png").is_err());
    }
}
