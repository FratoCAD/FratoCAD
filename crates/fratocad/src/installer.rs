//! Fetches the installer of a newer version and starts it. Whatever comes from the network is only a file until its
//! signature was checked with the key that is built in here (`docs/specs/updates.md`).

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use frato_command::Message;
use minisign_verify::{PublicKey, Signature};
use ureq::{Agent, Body, http::Response};

use crate::releases::{FILES, Version};
use crate::updates;

/// The public key of the releases, in the form of minisign. An installed copy trusts only this one: what is signed with
/// another key it does not load.
const KEY: &str = "RWRdRc1f8Z7r39CULZIY1DnEZTtjoBFG+prjgY4WwNeFo71NWh/koIiF";
/// Where GitHub keeps the files of releases and sends whoever asks for one.
const STORES: [&str; 2] = [
    "https://release-assets.githubusercontent.com/",
    "https://objects.githubusercontent.com/",
];
const MOST_REDIRECTS: usize = 3;
const LARGEST_SIGNATURE: u64 = 4 << 10;
/// For a slow line. Whoever does not want to wait stops it.
const PATIENCE: Duration = Duration::from_secs(3 * 60 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// For [`open`]: others may read the file, but neither write, rename nor delete it.
const READ_ONLY: u32 = 1;
const NOBODY: u32 = 0;

/// Where the installers lie and whose signature counts.
#[derive(Debug, Clone)]
pub struct Source {
    files: String,
    /// How an address may begin, up to the slash after the host.
    hosts: Vec<String>,
    key: String,
}

impl Source {
    pub fn published() -> Self {
        Self::new(FILES, &STORES, KEY)
    }

    pub fn new(files: &str, others: &[&str], key: &str) -> Self {
        let hosts = std::iter::once(&files).chain(others);
        Self {
            files: files.into(),
            hosts: hosts.map(|host| (*host).to_owned()).collect(),
            key: key.into(),
        }
    }

    pub fn has_key(&self) -> bool {
        !self.key.is_empty()
    }

    /// Asks for a file and follows redirects, but only to the hosts that are known.
    fn ask(
        &self,
        agent: &Agent,
        address: String,
        progress: &Progress,
    ) -> Result<Response<Body>, Failure> {
        let mut address = address;
        for _ in 0..=MOST_REDIRECTS {
            progress.go_on()?;
            if !self.hosts.iter().any(|host| address.starts_with(host)) {
                return Err(Failure::Wrong);
            }
            let answer = agent.get(&address).call().map_err(|_| Failure::Broken)?;
            match answer.status().as_u16() {
                200 => return Ok(answer),
                300..400 => {
                    let next = answer.headers().get("location");
                    let next = next.and_then(|next| next.to_str().ok());
                    address = next.ok_or(Failure::Wrong)?.to_owned();
                }
                _ => return Err(Failure::Broken),
            }
        }
        Err(Failure::Wrong)
    }
}

/// How far a load has come. Seen from the window and from the thread that loads.
#[derive(Debug, Default)]
pub struct Progress {
    loaded: AtomicU64,
    is_stopped: AtomicBool,
}

impl Progress {
    pub fn percent(&self, size: u64) -> u64 {
        let loaded = self.loaded.load(Ordering::Relaxed);
        (loaded.saturating_mul(100) / size.max(1)).min(100)
    }

    pub fn go_on(&self) -> Result<(), Failure> {
        let is_stopped = self.is_stopped.load(Ordering::Relaxed);
        if is_stopped {
            Err(Failure::Stopped)
        } else {
            Ok(())
        }
    }

    pub fn stop(&self) {
        self.is_stopped.store(true, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Stopped,
    /// No connection, no such file, or it broke off.
    Broken,
    /// Not the file that was published: other size, other place, other signature, other version.
    Wrong,
    /// It cannot be written.
    Disk,
    /// What was loaded is gone or not the same any more.
    Changed,
}

impl Failure {
    pub fn said(self) -> Message {
        match self {
            // Nobody hears it: whoever stopped it does not wait for the end.
            Self::Stopped | Self::Broken => Message::new(
                "The installer could not be loaded completely. What had come was deleted, nothing was started.",
                "Das Installationsprogramm ließ sich nicht vollständig laden. Was schon da war, ist gelöscht, gestartet wurde nichts.",
            ),
            Self::Wrong => Message::new(
                "What was loaded is not the published installer. It was deleted, nothing was started.",
                "Das Geladene ist nicht das veröffentlichte Installationsprogramm. Es ist gelöscht, gestartet wurde nichts.",
            ),
            Self::Changed => Message::new(
                "The loaded installer is no longer there or was changed. It has to be loaded again. Nothing was started.",
                "Das geladene Installationsprogramm ist nicht mehr da oder wurde verändert. Es muss neu geladen werden. Gestartet wurde nichts.",
            ),
            Self::Disk => Message::new(
                "The installer cannot be stored. Is the disk full, or is another window of FratoCAD just installing it? Nothing was started.",
                "Das Installationsprogramm lässt sich nicht speichern. Ist die Platte voll, oder installiert es gerade ein anderes Fenster von FratoCAD? Gestartet wurde nichts.",
            ),
        }
    }
}

/// Opens a file and says what others may do with it meanwhile.
fn open(options: &mut OpenOptions, file: &Path, others: u32) -> std::io::Result<File> {
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(options, others);
    #[cfg(not(windows))]
    let _ = others;
    options.open(file)
}

/// An installer that was checked right now. As long as this is held, nobody can put another file in its place.
#[derive(Debug)]
pub struct Approved {
    file: PathBuf,
    _held: File,
}

/// An installer on this computer whose signature was right when it was loaded.
#[derive(Debug, Clone)]
#[cfg_attr(test, derive(Default))]
pub struct Installer {
    file: PathBuf,
    key: String,
    signature: String,
}

impl Installer {
    /// Checks the file once more and holds it. Deletes it if it is not the one that was loaded.
    pub fn check(&self) -> Result<Approved, Failure> {
        let name = self.file.file_name().and_then(|name| name.to_str());
        let held = open(OpenOptions::new().read(true), &self.file, READ_ONLY);
        let held = held.map_err(|_| Failure::Changed)?;
        if is_signed(&held, name.unwrap_or(""), &self.signature, &self.key).is_err() {
            drop(held);
            let _ = std::fs::remove_file(&self.file);
            return Err(Failure::Changed);
        }
        Ok(Approved {
            file: self.file.clone(),
            _held: held,
        })
    }
}

impl Approved {
    /// Hands the file to Windows Installer, which asks everything else itself.
    pub fn start(&self) -> Result<(), Message> {
        if updates::trial("FRATOCAD_RELEASES").is_some() {
            println!("would install {}", self.file.display());
            return Ok(());
        }
        let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let program = Path::new(&windows).join(r"System32\msiexec.exe");
        let started = Command::new(program).arg("/i").arg(&self.file).spawn();
        started.map(drop).map_err(|error| {
            let file = self.file.display();
            Message::new(
                format!("The installer does not start: {error}. It lies in {file}."),
                format!("Das Installationsprogramm startet nicht: {error}. Es liegt in {file}."),
            )
        })
    }
}

/// Whether the key signed exactly this file under this name. The name holds the version, so an older installer does not
/// pass for a newer one.
fn is_signed(mut file: &File, name: &str, signature: &str, key: &str) -> Result<(), Failure> {
    let wrong = |_| Failure::Wrong;
    let key = PublicKey::from_base64(key).map_err(wrong)?;
    let signature = Signature::decode(signature).map_err(wrong)?;
    if signature.trusted_comment() != name {
        return Err(Failure::Wrong);
    }
    let mut check = key.verify_stream(&signature).map_err(wrong)?;
    let mut buffer = vec![0; 1 << 16];
    loop {
        let read = file.read(&mut buffer).map_err(|_| Failure::Disk)?;
        let Some(part) = buffer.get(..read).filter(|part| !part.is_empty()) else {
            break;
        };
        check.update(part);
    }
    // This also checks the signature over the name.
    check.finalize().map_err(wrong)
}

/// Loads `<version>/<name>` with its signature into the folder. The file gets its name only after everything was right;
/// until then it is a temporary one that goes with every failure.
pub fn load(
    source: &Source,
    (version, name, size): (&str, &str, u64),
    folder: &Path,
    progress: &Progress,
    tell: impl Fn(),
) -> Result<Installer, Failure> {
    let agent = updates::agent(&source.files, PATIENCE);
    let address = format!("{}v{version}/{name}", source.files);
    let mut answer = source.ask(&agent, format!("{address}.minisig"), progress)?;
    let signature = answer.body_mut().with_config().limit(LARGEST_SIGNATURE);
    let signature = signature.read_to_string().map_err(|_| Failure::Wrong)?;

    let answer = source.ask(&agent, address, progress)?;
    let disk = |_| Failure::Disk;
    std::fs::create_dir_all(folder).map_err(disk)?;
    let mut part = tempfile::Builder::new();
    let start = format!("{name}.");
    let part = part.prefix(&start).suffix(".part").rand_bytes(RANDOM);
    let mut part = part.tempfile_in(folder).map_err(disk)?;
    // One byte more shows that the file is too large.
    let mut body = answer.into_body().into_reader().take(size + 1);
    let mut buffer = vec![0; 1 << 16];
    let mut loaded = 0;
    loop {
        progress.go_on()?;
        let read = body.read(&mut buffer).map_err(|_| Failure::Broken)?;
        let Some(bytes) = buffer.get(..read).filter(|bytes| !bytes.is_empty()) else {
            break;
        };
        part.write_all(bytes).map_err(disk)?;
        let before = progress.percent(size);
        loaded += bytes.len() as u64;
        progress.loaded.store(loaded, Ordering::Relaxed);
        if progress.percent(size) != before {
            tell();
        }
    }
    if loaded != size {
        return Err(Failure::Wrong);
    }
    part.as_file().sync_all().map_err(disk)?;
    let written = File::open(part.path()).map_err(disk)?;
    is_signed(&written, name, &signature, &source.key)?;
    drop(written);
    progress.go_on()?;
    let file = folder.join(name);
    part.persist(&file).map_err(|_| Failure::Disk)?;
    Ok(Installer {
        file,
        key: source.key.clone(),
        signature,
    })
}

/// How many letters and digits stand between the name of an installer and `.part`.
const RANDOM: usize = 6;

/// Whether this is the whole name of an installer (false) or of a part of one (true), as [`load`] makes them.
fn is_part(name: &str) -> Option<bool> {
    let (version, rest) = name.strip_prefix("FratoCAD-")?.split_once('-')?;
    Version::read(version)?;
    let rest = rest.strip_prefix("de").or(rest.strip_prefix("en"))?;
    let rest = rest.strip_prefix(".msi")?;
    if rest.is_empty() {
        return Some(false);
    }
    let random = rest.strip_prefix('.')?.strip_suffix(".part")?;
    let is_random = random.bytes().all(|byte| byte.is_ascii_alphanumeric());
    (is_random && random.len() == RANDOM).then_some(true)
}

/// Deletes what lies there from earlier loads: parts that nobody writes any more, and installers of the days before.
/// Another window may have one open or offer it.
pub fn sweep(folder: &Path) {
    let Ok(files) = std::fs::read_dir(folder) else {
        return;
    };
    for file in files.flatten() {
        let Some(is_part) = file.file_name().to_str().and_then(is_part) else {
            continue;
        };
        let changed = file.metadata().and_then(|about| about.modified());
        let age = changed.map(|time| SystemTime::now().duration_since(time));
        let is_old = is_part || matches!(age, Ok(Ok(age)) if age > DAY);
        let path = file.path();
        if is_old && open(OpenOptions::new().write(true), &path, NOBODY).is_ok() {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Whether this is the very program that the installer puts on the computer. A copy elsewhere, also below that folder, is not.
pub fn is_installed() -> bool {
    let place = dirs::data_local_dir().map(|folder| folder.join(r"Programs\FratoCAD\fratocad.exe"));
    let program = std::env::current_exe().ok();
    (program.zip(place)).is_some_and(|(program, place)| is_same_file(&program, &place))
}

fn is_same_file(one: &Path, other: &Path) -> bool {
    let whole = (one.canonicalize(), other.canonicalize());
    matches!(whole, (Ok(one), Ok(other)) if one == other)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::Arc;

    use minisign::{KeyAlgorithm, KeyPair};

    use super::*;

    const NAME: &str = "FratoCAD-0.9.0-de.msi";

    /// Answers on this computer until the test ends, with an empty 404 to everything it does not know.
    fn server(answers: impl FnOnce(&str) -> HashMap<String, Vec<u8>>) -> String {
        watched(answers, |_| ())
    }

    /// The same, and tells of each request before it answers.
    fn watched(
        answers: impl FnOnce(&str) -> HashMap<String, Vec<u8>>,
        asked: impl Fn(&str) + Send + 'static,
    ) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/", listener.local_addr().unwrap());
        let answers = answers(&address);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let first = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
                let path = first.split(' ').nth(1).unwrap().trim_start_matches('/');
                asked(path);
                let missing = b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec();
                // Whoever has read enough hangs up.
                let _ = stream.write_all(answers.get(path).unwrap_or(&missing));
            }
        });
        address
    }

    fn whole(length: usize, body: &[u8]) -> Vec<u8> {
        let head =
            format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n");
        [head.as_bytes(), body].concat()
    }

    fn moved(to: &str) -> Vec<u8> {
        format!(
            "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
        .into_bytes()
    }

    #[test]
    fn only_the_whole_signed_file_of_this_version_is_ever_kept() {
        // Larger than the buffer, and not a multiple of it.
        let body: Vec<u8> = (0..200_001_u32).map(|i| (i % 251) as u8).collect();
        let ours = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
        let other = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
        let sign = |pair: &KeyPair, body: &[u8], comment: &str| {
            let signed = minisign::sign(Some(&pair.pk), &pair.sk, body, Some(comment), None);
            signed.unwrap().into_string()
        };
        let good = sign(&ours, &body, NAME);
        // The name was changed by hand in the signature of an older version.
        let older = sign(&ours, &body, "FratoCAD-0.8.0-de.msi");
        let renamed = older.replace("0.8.0", "0.9.0");
        let mut changed = body.clone();
        changed[150_000] ^= 1;
        let longer = [&body[..], b"x"].concat();
        let short = &body[..150_000];
        let stranger = server(|_| HashMap::from([("a.msi".to_owned(), whole(body.len(), &body))]));
        let key = ours.pk.to_base64();
        let n = body.len();
        for (case, signature, file, expected) in [
            ("good", &good, whole(n, &body), None),
            (
                "other key",
                &sign(&other, &body, NAME),
                whole(n, &body),
                Some(Failure::Wrong),
            ),
            (
                "older version",
                &older,
                whole(n, &body),
                Some(Failure::Wrong),
            ),
            (
                "name changed",
                &renamed,
                whole(n, &body),
                Some(Failure::Wrong),
            ),
            (
                "no signature",
                &"x".repeat(9000),
                whole(n, &body),
                Some(Failure::Wrong),
            ),
            ("changed", &good, whole(n, &changed), Some(Failure::Wrong)),
            (
                "too large",
                &good,
                whole(n + 1, &longer),
                Some(Failure::Wrong),
            ),
            ("short", &good, whole(150_000, short), Some(Failure::Wrong)),
            ("cut off", &good, whole(n, short), Some(Failure::Broken)),
            (
                "other host",
                &good,
                moved(&format!("{stranger}a.msi")),
                Some(Failure::Wrong),
            ),
            ("no host", &good, moved("/a.msi"), Some(Failure::Wrong)),
        ] {
            let address = server(|_| {
                HashMap::from([
                    (format!("v0.9.0/{NAME}"), file),
                    (
                        format!("v0.9.0/{NAME}.minisig"),
                        whole(signature.len(), signature.as_bytes()),
                    ),
                ])
            });
            let folder = tempfile::tempdir().unwrap();
            let source = Source::new(&address, &[], &key);
            let what = ("0.9.0", NAME, n as u64);
            let loaded = load(&source, what, folder.path(), &Progress::default(), || ());
            assert_eq!(loaded.as_ref().err().copied(), expected, "{case}");
            let left = std::fs::read_dir(folder.path()).unwrap().count();
            assert_eq!(left, usize::from(expected.is_none()), "{case}");
            let Ok(installer) = loaded else { continue };
            // From the check to the start nobody can put another file in its place, but Windows Installer can read it.
            let file = &installer.file;
            let aside = folder.path().join("aside");
            let held = installer.check().unwrap();
            if cfg!(windows) {
                assert!(std::fs::write(file, &changed).is_err());
                assert!(std::fs::rename(file, &aside).is_err());
                assert!(std::fs::rename(folder.path(), folder.path().with_extension("x")).is_err());
                assert!(std::fs::remove_file(file).is_err());
            }
            assert_eq!(std::fs::read(&held.file).unwrap(), body);
            drop(held);
            // Before the check anybody can.
            std::fs::write(file, &changed).unwrap();
            assert_eq!(installer.check().err(), Some(Failure::Changed));
            assert!(!file.exists());
        }
    }

    #[test]
    fn a_known_store_is_followed_a_circle_is_not_and_a_stopped_load_leaves_nothing() {
        let body = b"installer".to_vec();
        let pair = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
        let signed = minisign::sign(Some(&pair.pk), &pair.sk, &body[..], Some(NAME), None);
        let signed = signed.unwrap().into_string();
        let store = server(|_| {
            HashMap::from([
                ("a".to_owned(), whole(body.len(), &body)),
                ("b".to_owned(), whole(signed.len(), signed.as_bytes())),
            ])
        });
        let address = server(|own| {
            let circle = format!("{own}v0.9.1/{NAME}.minisig");
            HashMap::from([
                (format!("v0.9.0/{NAME}"), moved(&format!("{store}a"))),
                (
                    format!("v0.9.0/{NAME}.minisig"),
                    moved(&format!("{store}b")),
                ),
                (format!("v0.9.1/{NAME}.minisig"), moved(&circle)),
            ])
        });
        let source = Source::new(&address, &[&store], &pair.pk.to_base64());
        let stopped = Progress::default();
        stopped.stop();
        for (version, progress, expected) in [
            ("0.9.0", Progress::default(), None),
            ("0.9.1", Progress::default(), Some(Failure::Wrong)),
            ("0.9.2", Progress::default(), Some(Failure::Broken)),
            ("0.9.0", stopped, Some(Failure::Stopped)),
        ] {
            let folder = tempfile::tempdir().unwrap();
            let what = (version, NAME, body.len() as u64);
            let loaded = load(&source, what, folder.path(), &progress, || ());
            assert_eq!(loaded.err(), expected, "{version}");
            let left = std::fs::read_dir(folder.path()).unwrap().count();
            assert_eq!(left, usize::from(expected.is_none()), "{version}");
        }
    }

    /// Stopped while the signature comes, while the first bytes come, and after the last one, during the check.
    #[test]
    fn a_stopped_load_asks_for_nothing_more_and_gives_no_file_its_name() {
        let body = vec![7; 200_000];
        let pair = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
        let signed = minisign::sign(Some(&pair.pk), &pair.sk, &body[..], Some(NAME), None);
        let signed = signed.unwrap().into_string();
        for (stops_at, requests) in [("signature", 1), ("installer", 2), ("end", 2)] {
            let progress = Arc::new(Progress::default());
            let count = Arc::new(AtomicU64::new(0));
            let (seen, counted) = (progress.clone(), count.clone());
            let files = HashMap::from([
                (format!("v0.9.0/{NAME}"), whole(body.len(), &body)),
                (
                    format!("v0.9.0/{NAME}.minisig"),
                    whole(signed.len(), signed.as_bytes()),
                ),
            ]);
            let address = watched(
                |_| files,
                move |path| {
                    counted.fetch_add(1, Ordering::Relaxed);
                    let is_signature = path.ends_with(".minisig");
                    if stops_at == "signature" && is_signature
                        || stops_at == "installer" && !is_signature
                    {
                        seen.stop();
                    }
                },
            );
            let folder = tempfile::tempdir().unwrap();
            let source = Source::new(&address, &[], &pair.pk.to_base64());
            let size = body.len() as u64;
            let tell = || {
                if progress.percent(size) == 100 {
                    progress.stop();
                }
            };
            let loaded = load(
                &source,
                ("0.9.0", NAME, size),
                folder.path(),
                &progress,
                tell,
            );
            assert_eq!(loaded.err(), Some(Failure::Stopped), "{stops_at}");
            assert_eq!(count.load(Ordering::Relaxed), requests, "{stops_at}");
            assert_eq!(
                std::fs::read_dir(folder.path()).unwrap().count(),
                0,
                "{stops_at}"
            );
        }
    }

    #[test]
    fn only_old_files_of_our_own_are_cleared_away() {
        let folder = tempfile::tempdir().unwrap();
        let days = |days: u32| SystemTime::now() - days * DAY - DAY / 2;
        let mut open = Vec::new();
        for (name, age, is_open, stays) in [
            ("FratoCAD-0.9.0-de.msi", 1, false, false),
            ("FratoCAD-0.10.0-en.msi", 0, false, true),
            ("FratoCAD-0.7.0-en.msi", 1, true, true),
            // Left behind when a window closed, and one that is being loaded.
            ("FratoCAD-0.9.0-de.msi.aB3xY9.part", 0, false, false),
            ("FratoCAD-0.9.0-en.msi.aB3xY9.part", 0, true, true),
            // Not ours.
            ("FratoCAD-roof.frato", 9, false, true),
            ("FratoCAD-0.9.0-de.msi.bak", 9, false, true),
            ("FratoCAD-0.9.0-fr.msi", 9, false, true),
            ("FratoCAD-0.9-de.msi", 9, false, true),
            ("FratoCAD-0.9.0-de-roof.msi", 9, false, true),
            ("FratoCAD-0.9.0-de.msi.roof 1.part", 9, false, true),
            ("My FratoCAD-0.9.0-de.msi", 9, false, true),
        ] {
            let path = folder.path().join(name);
            let file = File::create(&path).unwrap();
            file.set_modified(days(age)).unwrap();
            if is_open {
                open.push(file);
            } else {
                drop(file);
            }
            sweep(folder.path());
            assert_eq!(path.exists(), stays || is_open && !cfg!(windows), "{name}");
        }
    }

    #[test]
    fn a_copy_below_the_folder_of_the_installer_is_not_the_installed_program() {
        let folder = tempfile::tempdir().unwrap();
        let place = folder.path().join("fratocad.exe");
        let below = folder.path().join("portable");
        std::fs::create_dir(&below).unwrap();
        let below = below.join("fratocad.exe");
        std::fs::write(&below, "").unwrap();
        assert!(!is_same_file(&below, &place), "nothing is installed");
        std::fs::write(&place, "").unwrap();
        assert!(!is_same_file(&below, &place));
        let written_otherwise = folder.path().join("portable/../FRATOCAD.exe");
        assert!(is_same_file(&written_otherwise, &place) || !cfg!(windows));
    }
}
