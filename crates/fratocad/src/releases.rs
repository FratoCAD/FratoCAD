//! What the list of published versions says. It comes from the network, so everything in it is checked here, and no
//! address, name or text of it is used: only which version there is, of which day, and how large its installers are.

use frato_command::{Language, Message};
use jiff::civil::Date;
use serde_json::Value;

/// Where the installers lie, each in a folder with the tag of its version.
pub const FILES: &str = concat!(
    "https://github.com/",
    include_str!("../../public-repository.txt"),
    "/releases/download/"
);
const LARGEST_INSTALLER: u64 = 400 << 20;

/// Three numbers as the installer of Windows takes them, so nothing larger was ever published.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u32; 3]);

impl Version {
    pub fn read(text: &str) -> Option<Self> {
        let parts: Vec<&str> = text.split('.').take(4).collect();
        let [major, minor, build] = <[&str; 3]>::try_from(parts).ok()?;
        let number = |part: &str, most: u32| {
            let is_plain = part.bytes().all(|byte| byte.is_ascii_digit());
            let is_plain = is_plain && (part.len() == 1 || !part.starts_with('0'));
            part.parse().ok().filter(|own| is_plain && *own <= most)
        };
        Some(Self([
            number(major, 255)?,
            number(minor, 255)?,
            number(build, 65535)?,
        ]))
    }

    /// The version of this program.
    pub fn own() -> Option<Self> {
        Self::read(env!("CARGO_PKG_VERSION"))
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [major, minor, build] = self.0;
        write!(f, "{major}.{minor}.{build}")
    }
}

/// A published version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub day: Date,
    /// The bytes of the German and of the English installer, where there is one.
    sizes: [Option<u64>; 2],
}

impl Release {
    fn read(value: &Value) -> Option<Self> {
        let flag = |key| value.get(key).map_or(Some(false), Value::as_bool);
        let (is_draft, _) = (flag("draft")?, flag("prerelease")?);
        if is_draft {
            return None;
        }
        let tag = value.get("tag_name")?.as_str()?;
        // GitHub gives the time in one form only: 2027-01-14T05:13:00Z.
        let time = value.get("published_at")?.as_str()?;
        time.parse::<jiff::Timestamp>().ok()?;
        if time.len() != 20 || !time.ends_with('Z') {
            return None;
        }
        let version = Version::read(tag.strip_prefix('v')?)?;
        let assets = match value.get("assets") {
            Some(assets) => Some(assets.as_array()?),
            None => None,
        };
        let size = |language| {
            let name = installer_name(version, language);
            let place = format!("{FILES}v{version}/{name}");
            let is_it = |asset: &&Value| {
                let is = |key, text: &str| asset.get(key).and_then(Value::as_str) == Some(text);
                is("name", &name) && is("browser_download_url", &place)
            };
            let size = assets?.iter().find(is_it)?.get("size")?.as_u64()?;
            (1..=LARGEST_INSTALLER).contains(&size).then_some(size)
        };
        Some(Self {
            version,
            day: time.get(..10)?.parse().ok()?,
            sizes: [size(Language::German), size(Language::English)],
        })
    }

    /// The name and the size of its installer in this language, if there is one.
    pub fn installer(&self, language: Language) -> Option<(String, u64)> {
        let [german, english] = self.sizes;
        let size = match language {
            Language::German => german,
            Language::English => english,
        };
        Some((installer_name(self.version, language), size?))
    }

    /// What the window says about it.
    pub fn said(&self) -> Message {
        let (version, own) = (self.version, env!("CARGO_PKG_VERSION"));
        Message::new(
            format!(
                "There is a new version: FratoCAD {version} of {}. This is {own}.",
                self.day.strftime("%Y-%m-%d")
            ),
            format!(
                "Es gibt eine neue Version: FratoCAD {version} vom {}. Hier läuft {own}.",
                self.day.strftime("%d.%m.%Y")
            ),
        )
    }
}

fn installer_name(version: Version, language: Language) -> String {
    let language = match language {
        Language::German => "de",
        Language::English => "en",
    };
    format!("FratoCAD-{version}-{language}.msi")
}

/// What came of a look at the published versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Newer(Release),
    /// There is none after this one.
    Newest,
    /// No connection, or it broke off.
    Unreachable,
    /// Somebody answered, but not with a list of versions.
    Strange,
}

/// The newest version in the list, if it is newer than `own`. Entries that make no sense do not count; if none does, the
/// whole answer is strange.
pub fn judge(answer: &[u8], own: Version) -> Outcome {
    let Ok(Value::Array(all)) = serde_json::from_slice(answer) else {
        return Outcome::Strange;
    };
    let newest = all.iter().filter_map(Release::read);
    match newest.max_by_key(|release| release.version) {
        Some(release) if release.version > own => Outcome::Newer(release),
        None if !all.is_empty() => Outcome::Strange,
        _ => Outcome::Newest,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_a_sane_and_newer_version_is_told() {
        let entry = |tag: &str| json!({"tag_name": tag, "published_at": "2027-01-14T05:13:00Z"});
        let newer = |version: &str| {
            Outcome::Newer(Release {
                version: Version::read(version).unwrap(),
                day: jiff::civil::date(2027, 1, 14),
                sizes: [None; 2],
            })
        };
        let with = |key: &str, value: Value| {
            let mut own = entry("v0.9.0");
            own[key] = value;
            json!([own])
        };
        let deep = "[".repeat(100_000);
        for (answer, expected) in [
            // Not in order, and numbers instead of letters: 0.10.0 is after 0.9.0.
            (
                json!([entry("v0.9.0"), entry("v0.10.0"), entry("v0.7.0")]),
                newer("0.10.0"),
            ),
            (with("prerelease", json!(true)), newer("0.9.0")),
            (json!([entry("v0.8.0"), entry("v0.7.9")]), Outcome::Newest),
            (json!([]), Outcome::Newest),
            // One entry that makes no sense does not hide the others, and does not win.
            (
                json!([entry("v9999999999.0.0"), entry("v0.8.1"), 7, null]),
                newer("0.8.1"),
            ),
            // Addresses in the answer are not used, wherever they lead.
            (
                with("html_url", json!("http://example.org/FratoCAD.exe")),
                newer("0.9.0"),
            ),
            (with("draft", json!(true)), Outcome::Strange),
            (with("draft", json!("true")), Outcome::Strange),
            (with("prerelease", json!(1)), Outcome::Strange),
            (with("assets", json!("none")), Outcome::Strange),
            // A higher version with such a time does not win over one that makes sense.
            (
                json!([entry("v0.8.1"), {"tag_name": "v0.9.0", "published_at": "2027-01-14garbage"}]),
                newer("0.8.1"),
            ),
            (with("published_at", json!("2027-01-14")), Outcome::Strange),
            (
                with("published_at", json!("2027-13-40T05:13:00Z")),
                Outcome::Strange,
            ),
            (
                with("published_at", json!("2027-01-14T05:61:00Z")),
                Outcome::Strange,
            ),
            (
                with("published_at", json!("2027-01-14T05:13:00Zä")),
                Outcome::Strange,
            ),
            (with("tag_name", json!(9)), Outcome::Strange),
            (json!({"message": "Not Found"}), Outcome::Strange),
        ] {
            let bytes = answer.to_string().into_bytes();
            let own = Version::read("0.8.0").unwrap();
            assert_eq!(judge(&bytes, own), expected, "{answer}");
        }
        for tag in [
            "v9999999999",
            "v9999999999.0.0",
            "v256.0.0",
            "v0.9",
            "v0.9.0.1",
            "v0.09.0",
            "v0.+9.0",
            "v0.9.0-alpha",
            "0.9.0",
            "v0.9.0/../../setup",
            "",
        ] {
            let bytes = json!([entry(tag)]).to_string().into_bytes();
            let own = Version::read("0.8.0").unwrap();
            assert_eq!(judge(&bytes, own), Outcome::Strange, "{tag}");
        }
        for bytes in [b"<html>".as_slice(), b"", b"[{]", deep.as_bytes()] {
            let own = Version::read("0.8.0").unwrap();
            assert_eq!(judge(bytes, own), Outcome::Strange);
        }
    }

    #[test]
    fn an_installer_counts_only_with_its_own_name_place_and_size() {
        let place = "https://github.com/FratoCAD/FratoCAD/releases/download/v0.9.0/";
        let name = "FratoCAD-0.9.0-de.msi";
        let good = format!("{place}{name}");
        let path = "../FratoCAD-0.9.0-de.msi";
        for (name, address, size, expected) in [
            (name, good.as_str(), json!(150_000_000), Some(150_000_000)),
            (name, &good, json!(0), None),
            (name, &good, json!(u64::MAX), None),
            (name, &good, json!(-1), None),
            (name, &good, json!("150"), None),
            (name, &good.replace("https:", "http:"), json!(9), None),
            (
                name,
                &good.replace("github.com", "github.com.example.org"),
                json!(9),
                None,
            ),
            (name, &good.replace("v0.9.0", "v0.8.0"), json!(9), None),
            (path, &format!("{place}{path}"), json!(9), None),
            ("FratoCAD-0.8.0-de.msi", &good, json!(9), None),
        ] {
            let asset = json!({"name": name, "browser_download_url": address, "size": size});
            let answer = json!([{
                "tag_name": "v0.9.0", "published_at": "2027-01-14T05:13:00Z", "assets": [7, asset],
            }]);
            let own = Version::read("0.8.0").unwrap();
            let Outcome::Newer(release) = judge(answer.to_string().as_bytes(), own) else {
                panic!("the version counts without its installer: {asset}");
            };
            let found = release.installer(Language::German);
            let expected = expected.map(|size| ("FratoCAD-0.9.0-de.msi".to_owned(), size));
            assert_eq!(found, expected, "{asset}");
            assert_eq!(release.installer(Language::English), None);
        }
    }
}
