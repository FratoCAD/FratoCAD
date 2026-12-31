//! Looks for a newer version of the program: once a day by itself, or when somebody asks. What is sent is the request for
//! a public list and the word FratoCAD, nothing about the user, the computer or a drawing (`docs/specs/updates.md`).
//! Loads and installs it only when somebody says so each time.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use egui::Context;
use frato_command::{
    CommandGroup, CommandSpec, Fallback, Language, Message, ParamKind, ParamSpec, Text,
};
use frato_ui::Ui;
use serde_json::{Value, json};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::installer::{self, Approved, Failure, Installer, Progress, Source};
use crate::options::Options;
use crate::releases::{Outcome, Release, Version, judge};

const LIST: &str = concat!(
    "https://api.github.com/repos/",
    include_str!("../../public-repository.txt"),
    "/releases?per_page=10"
);
const PAGES: &str = concat!(
    "https://github.com/",
    include_str!("../../public-repository.txt"),
    "/releases"
);
/// The list of ten versions with their notes is far smaller.
const LARGEST_LIST: u64 = 2 << 20;
const PATIENCE: Duration = Duration::from_secs(20);
/// Not before the window has drawn its first pictures.
const AFTER_START: Duration = Duration::from_secs(5);
const DAY: u64 = 24 * 60 * 60;

pub const ON: &str = "on";
/// The version that a button was made for.
const VERSION: &str = "version";
/// And the language of its installer.
const LANGUAGE: &str = "language";

const fn command(id: &'static str, word: Text, label: Text, help: Text) -> CommandSpec {
    CommandSpec {
        id,
        word,
        label,
        help,
        group: CommandGroup::File,
        shortcut: None,
        params: &[],
    }
}

/// Looks now, and says what came of it.
pub const LOOK: CommandSpec = command(
    "help.versions",
    Text::new("newversion", "neueversion"),
    Text::new("Look for a new version", "Nach neuer Version sehen"),
    Text::new(
        "Asks GitHub now whether there is a newer version, and says what came of it.",
        "Fragt jetzt bei GitHub, ob es eine neuere Version gibt, und sagt, was dabei herauskam.",
    ),
);

/// Opens the page of the version that was found, else the list of all.
pub const NEWS: CommandSpec = command(
    "help.news",
    Text::new("whatsnew", "wasistneu"),
    Text::new("What is new", "Was ist neu"),
    Text::new(
        "Opens the page of the new version in the browser, or the list of all versions.",
        "Öffnet die Seite der neuen Version im Browser oder die Liste aller Versionen.",
    ),
);

pub const SKIP: CommandSpec = command(
    "help.skip_version",
    Text::new("skipversion", "versionüberspringen"),
    Text::new("Skip this version", "Diese Version überspringen"),
    Text::new(
        "The program does not mention the new version again by itself, only the one after it.",
        "Das Programm nennt die neue Version nicht mehr von selbst, erst die nächste danach.",
    ),
);

pub const LOAD: CommandSpec = command(
    "help.load_version",
    Text::new("loadversion", "versionladen"),
    Text::new("Load", "Laden"),
    Text::new(
        "Loads the installer of the new version and checks its signature. Nothing is installed yet.",
        "Lädt das Installationsprogramm der neuen Version und prüft seine Signatur. Installiert wird noch nichts.",
    ),
);

pub const STOP: CommandSpec = command(
    "help.stop_loading",
    Text::new("stoploading", "ladenanhalten"),
    Text::new("Stop", "Anhalten"),
    Text::new(
        "Stops loading the new version and deletes what has come so far.",
        "Hält das Laden der neuen Version an und löscht, was schon da ist.",
    ),
);

pub const INSTALL: CommandSpec = command(
    "help.install_version",
    Text::new("installversion", "versioninstallieren"),
    Text::new("Install now", "Jetzt installieren"),
    Text::new(
        "Checks the loaded installer once more, asks to save, closes this window and starts it.",
        "Prüft das geladene Installationsprogramm noch einmal, fragt nach dem Speichern, schließt dieses Fenster und startet es.",
    ),
);

/// Whether the program looks by itself.
pub const DAILY: CommandSpec = CommandSpec {
    params: &[ParamSpec {
        name: ON,
        label: Text::new("Once a day", "Einmal am Tag"),
        kind: ParamKind::Flag,
        fallback: Fallback::Required,
    }],
    ..command(
        "settings.versions",
        Text::new("versioncheck", "versionssuche"),
        Text::new("Look for new versions", "Nach neuen Versionen sehen"),
        Text::new(
            "Whether the program asks GitHub once a day for a newer version. Nothing about the user, the computer \
             or a drawing is sent, and nothing is installed.",
            "Ob das Programm einmal am Tag bei GitHub nach einer neueren Version fragt. Über \
             Benutzer, Rechner und Zeichnungen wird nichts gesendet, und nichts wird installiert.",
        ),
    )
};

pub const COMMANDS: [CommandSpec; 7] = [LOOK, NEWS, SKIP, LOAD, STOP, INSTALL, DAILY];

/// Whether the values of [`DAILY`] switch it on.
pub fn daily_of(params: &Value) -> bool {
    params.get(ON).and_then(Value::as_bool) == Some(true)
}

enum Work {
    Load(Receiver<Result<Installer, Failure>>),
    Check(Receiver<Result<Approved, Failure>>),
}

/// What is done with an installer beside the window.
struct Doing {
    work: Work,
    /// In this language.
    language: Language,
    size: u64,
    progress: Arc<Progress>,
}

pub struct Updates {
    list: String,
    source: Source,
    /// Where installers are kept. None where only the page helps: a copy that was not installed, or a program that knows
    /// no key to check them with.
    folder: Option<PathBuf>,
    started: Instant,
    /// Somebody works in this window. Scripts, pictures and trials never look by themselves.
    looks_by_itself: bool,
    /// A look that is under way.
    under_way: Option<Receiver<Outcome>>,
    /// Somebody waits for what comes of it.
    is_asked: bool,
    /// The newer version on offer.
    found: Option<Release>,
    doing: Option<Doing>,
    /// The installer of the version on offer, and its language.
    loaded: Option<(Installer, Language)>,
    /// What stands on the screen about versions. There is one such card at a time.
    card: Option<Message>,
    /// It is hidden while a command runs.
    is_aside: bool,
}

/// A day later at the earliest. A clock that was put back must not keep it waiting for years.
pub fn is_due(last: u64, now: u64) -> bool {
    now.abs_diff(last) >= DAY
}

/// The value of a variable that only a program built for a trial knows.
pub fn trial(name: &str) -> Option<String> {
    let value = cfg!(debug_assertions).then(|| std::env::var(name).ok());
    value.flatten()
}

/// Does something beside the window. If there is no thread for it, the receiver finds nobody.
fn beside<T: Send + 'static>(
    ctx: &Context,
    work: impl FnOnce() -> T + Send + 'static,
) -> Receiver<T> {
    let (give, take) = channel();
    let ctx = ctx.clone();
    let _ = std::thread::Builder::new()
        .name("versions".into())
        .spawn(move || {
            let _ = give.send(work());
            ctx.request_repaint();
        });
    take
}

impl Updates {
    pub fn new(options: &Options) -> Self {
        let own = dirs::data_local_dir().filter(|_| installer::is_installed());
        let mut updates = Self {
            list: LIST.into(),
            source: Source::published(),
            folder: own.map(|folder| folder.join("FratoCAD").join("updates")),
            started: Instant::now(),
            looks_by_itself: options.is_real(),
            under_way: None,
            is_asked: false,
            found: None,
            doing: None,
            loaded: None,
            card: None,
            is_aside: false,
        };
        if let Some(list) = trial("FRATOCAD_RELEASES") {
            let key = trial("FRATOCAD_KEY").unwrap_or_default();
            updates.source = Source::new(&format!("{list}/"), &[], &key);
            updates.list = list;
            updates.looks_by_itself = options.has_person();
            let own = options.profile_folder.as_ref();
            updates.folder = own.map(|folder| folder.join("updates"));
        }
        updates.folder = updates.folder.filter(|_| updates.source.has_key());
        updates
    }

    /// Whether it is time to look without being asked, if the last time was `last`.
    pub fn is_time(&self, last: u64, now: u64, ctx: &Context) -> bool {
        if !self.looks_by_itself || !is_due(last, now) {
            return false;
        }
        let left = AFTER_START.saturating_sub(self.started.elapsed());
        if !left.is_zero() {
            ctx.request_repaint_after(left);
        }
        left.is_zero()
    }

    /// Looks because somebody asked.
    pub fn look(&mut self, ctx: &Context) {
        self.is_asked = true;
        self.begin(ctx);
    }

    pub fn begin(&mut self, ctx: &Context) {
        if self.under_way.is_some() {
            return;
        }
        let (list, folder) = (self.list.clone(), self.folder.clone());
        self.under_way = Some(beside(ctx, move || {
            if let Some(folder) = folder {
                installer::sweep(&folder);
            }
            outcome(&list)
        }));
    }

    /// What the look came to, once, and whether somebody asked for it.
    fn take(&mut self) -> Option<(Outcome, bool)> {
        let outcome = match self.under_way.as_ref()?.try_recv() {
            Ok(outcome) => outcome,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Outcome::Unreachable,
        };
        self.under_way = None;
        Some((outcome, std::mem::take(&mut self.is_asked)))
    }

    /// Keeps the card about versions up to date. While a command runs it is hidden, and nothing in it changes. By itself
    /// it tells only of what comes after the highest version that was skipped. Gives the installer to start once the window
    /// has closed for it.
    pub fn follow(
        &mut self,
        window: &mut Ui,
        is_free: bool,
        skipped: Option<Version>,
    ) -> Option<Approved> {
        if self.is_aside == is_free
            && let Some(card) = &self.card
        {
            window.set_aside(card, !is_free);
        }
        self.is_aside = !is_free;
        if !is_free {
            return None;
        }
        let mut approved = self.follow_work(window);
        let Some((outcome, is_asked)) = self.take() else {
            return approved;
        };
        let offer = match outcome {
            Outcome::Newer(release) => Some(release),
            Outcome::Newest => None,
            // Nobody knows better than before.
            Outcome::Unreachable | Outcome::Strange => self.found,
        };
        if offer != self.found {
            self.found = offer;
            self.leave();
            self.loaded = None;
            approved = None;
            self.clear(window);
        }
        match outcome {
            Outcome::Newer(release) if is_asked || Some(release.version) > skipped => {
                self.tell(window);
            }
            // A failed look knows nothing new about a running download.
            Outcome::Unreachable | Outcome::Strange if self.doing.is_some() => {}
            Outcome::Newer(_) => {}
            _ if is_asked => self.put(window, nothing_new(outcome), Vec::new()),
            _ => {}
        }
        approved
    }

    /// Shows how far a load has come, and what became of it.
    fn follow_work(&mut self, window: &mut Ui) -> Option<Approved> {
        let doing = self.doing.as_ref()?;
        let language = doing.language;
        let gone = Err(Failure::Broken);
        let done = match &doing.work {
            Work::Load(end) => match end.try_recv() {
                Err(TryRecvError::Empty) => {
                    let said = self.said();
                    if let Some((card, said)) = self.card.as_mut().zip(said)
                        && *card != said
                    {
                        window.reword(card, &said);
                        *card = said;
                    }
                    return None;
                }
                end => end.unwrap_or(gone).map(|installer| {
                    self.loaded = Some((installer, language));
                    None
                }),
            },
            Work::Check(end) => match end.try_recv() {
                Err(TryRecvError::Empty) => return None,
                Ok(end) => end.map(Some),
                Err(TryRecvError::Disconnected) => Err(Failure::Broken),
            },
        };
        self.doing = None;
        match done {
            Ok(approved) => {
                self.tell(window);
                approved
            }
            Err(failure) => {
                self.loaded = None;
                let ways = self.ways(window.settings().language);
                self.put(window, failure.said(), ways);
                None
            }
        }
    }

    /// Stops what is being done beside the window.
    pub fn leave(&mut self) {
        if let Some(doing) = self.doing.take() {
            doing.progress.stop();
        }
    }

    /// Puts a card on the screen in place of the one before.
    fn put(&mut self, window: &mut Ui, message: Message, ways: Vec<(Text, &'static str, Value)>) {
        self.clear(window);
        window.ask_among(message.clone(), ways);
        self.card = Some(message);
        self.is_aside = false;
    }

    fn clear(&mut self, window: &mut Ui) {
        if let Some(card) = self.card.take() {
            window.answered(&card);
        }
    }

    /// Shows the newer version, how far it is and what can be done about it.
    fn tell(&mut self, window: &mut Ui) {
        if let Some(said) = self.said() {
            let ways = self.ways(window.settings().language);
            self.put(window, said, ways);
        }
    }

    fn said(&self) -> Option<Message> {
        let release = self.found?;
        let version = release.version;
        let named = |language| match language {
            Language::German => [
                format!("{version} (German)"),
                format!("{version} (deutsch)"),
            ],
            Language::English => [
                format!("{version} (English)"),
                format!("{version} (englisch)"),
            ],
        };
        Some(match (&self.doing, &self.loaded) {
            (Some(doing), _) => {
                let [en, de] = named(doing.language);
                if matches!(doing.work, Work::Check(_)) {
                    Message::new(
                        format!("The installer of FratoCAD {en} is being checked."),
                        format!("Das Installationsprogramm von FratoCAD {de} wird geprüft."),
                    )
                } else {
                    let percent = doing.progress.percent(doing.size);
                    Message::new(
                        format!("FratoCAD {en} is being loaded: {percent} %"),
                        format!("FratoCAD {de} wird geladen: {percent} %"),
                    )
                }
            }
            (None, Some((_, language))) => {
                let [en, de] = named(*language);
                Message::new(
                    format!(
                        "FratoCAD {en} is loaded and its signature is right. To install it, this window closes; the \
                         program asks to save before. Other windows of FratoCAD have to be closed first."
                    ),
                    format!(
                        "FratoCAD {de} ist geladen, die Signatur stimmt. Zum Installieren schließt sich dieses Fenster; \
                         vorher fragt das Programm nach dem Speichern. Andere Fenster von FratoCAD vorher schließen."
                    ),
                )
            }
            (None, None) => release.said(),
        })
    }

    /// The buttons of the card as things stand. Each names the version and the language that it was made for.
    fn ways(&self, own: Language) -> Vec<(Text, &'static str, Value)> {
        let Some(release) = self.found else {
            return Vec::new();
        };
        let loads = self.folder.is_some() && release.installer(own).is_some();
        let (ways, language): (&[CommandSpec], _) = match (&self.doing, &self.loaded) {
            (Some(doing), _) if matches!(doing.work, Work::Check(_)) => (&[], doing.language),
            (Some(doing), _) => (&[STOP], doing.language),
            (None, Some((_, language))) => (&[INSTALL], *language),
            (None, None) if loads => (&[LOAD, NEWS, SKIP], own),
            (None, None) => (&[NEWS, SKIP], own),
        };
        let of = json!({ VERSION: release.version.to_string(), LANGUAGE: language });
        let ways = ways.iter().map(|way| (way.label, way.id, of.clone()));
        ways.collect()
    }

    /// Begins to load the version on offer, in the language of the window.
    pub fn load(&mut self, window: &mut Ui, params: &Value, ctx: &Context) -> Result<(), Message> {
        let language = window.settings().language;
        let release = self.offered_in(params, language)?;
        if self.doing.is_some() {
            return Ok(());
        }
        let Some(((name, size), folder)) = release.installer(language).zip(self.folder.clone())
        else {
            let page = self.page(params)?;
            return Err(Message::new(
                format!(
                    "This program cannot load the new version itself. It lies on this page: {page}"
                ),
                format!(
                    "Dieses Programm kann die neue Version nicht selbst laden. Sie liegt auf dieser Seite: {page}"
                ),
            ));
        };
        let progress = Arc::new(Progress::default());
        let (source, seen, version) = (
            self.source.clone(),
            progress.clone(),
            release.version.to_string(),
        );
        let shown = ctx.clone();
        let end = beside(ctx, move || {
            let what = (version.as_str(), name.as_str(), size);
            installer::load(&source, what, &folder, &seen, || shown.request_repaint())
        });
        self.loaded = None;
        self.doing = Some(Doing {
            work: Work::Load(end),
            language,
            size,
            progress,
        });
        self.tell(window);
        Ok(())
    }

    pub fn stop(&mut self, window: &mut Ui, params: &Value) -> Result<(), Message> {
        let Some(doing) = &self.doing else {
            return Ok(());
        };
        self.offered_in(params, doing.language)?;
        self.leave();
        self.tell(window);
        Ok(())
    }

    /// Checks the loaded installer once more, beside the window. [`Self::follow`] gives it out.
    pub fn install(
        &mut self,
        window: &mut Ui,
        params: &Value,
        ctx: &Context,
    ) -> Result<(), Message> {
        if self.doing.is_some() {
            return Ok(());
        }
        let Some((installer, language)) = self.loaded.clone() else {
            let (load, laden) = (LOAD.word.en, LOAD.word.de);
            return Err(Message::new(
                format!("No new version is loaded. `{load}` loads it."),
                format!("Es ist keine neue Version geladen. `{laden}` lädt sie."),
            ));
        };
        self.offered_in(params, language)?;
        self.doing = Some(Doing {
            work: Work::Check(beside(ctx, move || installer.check())),
            language,
            size: 0,
            progress: Arc::default(),
        });
        self.tell(window);
        Ok(())
    }

    /// The same as [`Self::offered`] for a button that also names the language of an installer.
    fn offered_in(&self, params: &Value, language: Language) -> Result<Release, Message> {
        let is_meant = params
            .get(LANGUAGE)
            .is_none_or(|meant| *meant == json!(language));
        let none = json!({ VERSION: "" });
        self.offered(if is_meant { params } else { &none })
    }

    /// The version that a command is about: the one on offer. A button says which one it was made for, and does nothing
    /// if that is not on offer any more.
    fn offered(&self, params: &Value) -> Result<Release, Message> {
        let meant = params.get(VERSION).and_then(Value::as_str);
        let offer = self.found.filter(|release| {
            meant.is_none_or(|meant| Version::read(meant) == Some(release.version))
        });
        offer.ok_or_else(|| {
            Message::new(
                format!("No such new version is on offer. `{}` looks again.", LOOK.word.en),
                format!(
                    "Eine solche neue Version steht nicht zur Auswahl. `{}` sieht noch einmal nach.",
                    LOOK.word.de
                ),
            )
        })
    }

    /// The version that is not to be mentioned any more.
    pub fn skip(&mut self, window: &mut Ui, params: &Value) -> Result<Version, Message> {
        let release = self.offered(params)?;
        self.leave();
        self.clear(window);
        Ok(release.version)
    }

    /// The page to read about it, or that of all versions. Made here and not taken from the answer.
    pub fn page(&self, params: &Value) -> Result<String, Message> {
        if self.found.is_none() && params.get(VERSION).is_none() {
            return Ok(PAGES.into());
        }
        let release = self.offered(params)?;
        Ok(format!("{PAGES}/tag/v{}", release.version))
    }
}

/// Said to whoever asked, if there is no newer version to tell of.
pub fn nothing_new(outcome: Outcome) -> Message {
    let own = env!("CARGO_PKG_VERSION");
    match outcome {
        Outcome::Newer(_) | Outcome::Newest => Message::new(
            format!("There is no newer version than {own}."),
            format!("Es gibt keine neuere Version als {own}."),
        ),
        Outcome::Unreachable => Message::new(
            "GitHub cannot be reached. Whether there is a newer version is therefore open. A later try may help.",
            "GitHub ist nicht zu erreichen. Ob es eine neuere Version gibt, ist deshalb offen. Später noch einmal versuchen.",
        ),
        Outcome::Strange => Message::new(
            format!("GitHub gave no list of versions. The versions stand here: {PAGES}"),
            format!(
                "GitHub hat keine Liste der Versionen geliefert. Die Versionen stehen hier: {PAGES}"
            ),
        ),
    }
}

fn outcome(list: &str) -> Outcome {
    let Some(own) = Version::own() else {
        return Outcome::Strange;
    };
    match fetch(list) {
        Ok(answer) => judge(&answer, own),
        Err(outcome) => outcome,
    }
}

/// Asks with the certificates and the proxy of Windows, and follows no redirect. Without encryption only a server of a
/// trial or a test can be asked.
pub fn agent(place: &str, patience: Duration) -> ureq::Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier);
    ureq::Agent::config_builder()
        .tls_config(tls.build())
        .https_only(place.starts_with("https:"))
        .max_redirects(0)
        .timeout_connect(Some(PATIENCE))
        .timeout_recv_response(Some(PATIENCE))
        .timeout_global(Some(patience))
        .user_agent("FratoCAD")
        .build()
        .new_agent()
}

fn fetch(list: &str) -> Result<Vec<u8>, Outcome> {
    let failed = |error| match error {
        ureq::Error::StatusCode(_) | ureq::Error::BodyExceedsLimit(_) => Outcome::Strange,
        _ => Outcome::Unreachable,
    };
    let request = agent(list, PATIENCE).get(list);
    let request = request.header("accept", "application/vnd.github+json");
    let mut answer = request.call().map_err(failed)?;
    if answer.status() != 200 {
        return Err(Outcome::Strange);
    }
    let body = answer.body_mut().with_config().limit(LARGEST_LIST);
    body.read_to_vec().map_err(failed)
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::thread::JoinHandle;

    use super::*;

    /// Gives one answer on this computer and returns what it was asked.
    fn server(answer: Vec<u8>) -> (String, JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/releases", listener.local_addr().unwrap());
        let thread = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let asked = lines
                .map(Result::unwrap)
                .take_while(|line| !line.is_empty());
            let asked = asked.map(|line| line.to_lowercase()).collect();
            // Whoever has read enough hangs up.
            let _ = stream.write_all(&answer);
            asked
        });
        (address, thread)
    }

    #[test]
    fn an_answer_counts_only_if_it_is_whole_small_and_from_the_place_itself() {
        let list = r#"[{"tag_name": "v255.0.0", "published_at": "2027-01-14T05:13:00Z"}]"#;
        let whole = |status: &str, length: usize, body: &str| {
            format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\n\r\n{body}").into_bytes()
        };
        let elsewhere = TcpListener::bind("127.0.0.1:0").unwrap();
        elsewhere.set_nonblocking(true).unwrap();
        let there = elsewhere.local_addr().unwrap();
        let huge = format!("[{}{}", " ".repeat(3 << 20), &list[1..]);
        for (name, answer, expected) in [
            ("missing", whole("404 Not Found", 2, "{}"), Outcome::Strange),
            ("limit", whole("403 Forbidden", 2, "{}"), Outcome::Strange),
            (
                "moved",
                format!(
                    "HTTP/1.1 302 Found\r\nLocation: http://{there}/\r\nContent-Length: 0\r\n\r\n"
                )
                .into_bytes(),
                Outcome::Strange,
            ),
            ("huge", whole("200 OK", huge.len(), &huge), Outcome::Strange),
            // The list is complete, but more was promised.
            ("cut off", whole("200 OK", 5000, list), Outcome::Unreachable),
        ] {
            let (address, server) = server(answer);
            assert_eq!(outcome(&address), expected, "{name}");
            server.join().unwrap();
        }
        assert!(
            elsewhere.accept().is_err(),
            "the redirect leads to nobody else"
        );
        drop(elsewhere);
        assert_eq!(outcome(&format!("http://{there}/")), Outcome::Unreachable);

        let (address, server) = server(whole("200 OK", list.len(), list));
        assert!(matches!(outcome(&address), Outcome::Newer(_)));
        // Everything that is sent.
        let host = address.trim_start_matches("http://").split_once('/');
        let mut asked = server.join().unwrap();
        asked.sort();
        let expected = [
            "accept: application/vnd.github+json".to_owned(),
            "get /releases http/1.1".to_owned(),
            format!("host: {}", host.unwrap().0),
            "user-agent: fratocad".to_owned(),
        ];
        assert_eq!(asked, expected);
    }

    #[test]
    fn it_looks_by_itself_once_a_day_and_only_where_somebody_works() {
        let ctx = Context::default();
        let real = Options::default();
        let own = Some("folder".into());
        let trial = Options {
            profile_folder: own,
            ..Options::default()
        };
        let picture = Options {
            picture: Some("a.png".into()),
            ..Options::default()
        };
        let agent = Options {
            mcp: true,
            ..Options::default()
        };
        let script = Options {
            typed: "beam".into(),
            ..Options::default()
        };
        let now = 40 * DAY;
        for (options, since_start, last, expected) in [
            (&real, 6, 0, true),
            (&real, 6, now - DAY, true),
            (&real, 6, now - DAY + 1, false),
            // The clock was put back.
            (&real, 6, now + 2 * DAY, true),
            (&real, 1, 0, false),
            (&trial, 6, 0, false),
            (&picture, 6, 0, false),
            (&agent, 6, 0, false),
            (&script, 6, 0, false),
        ] {
            let mut updates = Updates::new(options);
            updates.started = Instant::now() - Duration::from_secs(since_start);
            let is_time = updates.is_time(last, now, &ctx);
            assert_eq!(is_time, expected, "{options:?} {since_start} {last}");
        }
    }

    struct NoFiles;

    impl frato_ui::FileDialogs for NoFiles {
        fn ask(&mut self, _: frato_ui::FileRequest) {}

        fn reply(&mut self) -> Option<frato_ui::FileReply> {
            None
        }
    }

    #[test]
    fn one_card_at_a_time_speaks_of_versions_and_its_buttons_mean_what_it_shows() {
        let mut window = Ui::new(frato_ui::Settings::default(), Box::new(NoFiles));
        let mut updates = Updates::new(&Options::default());
        let skipped = Version::read("0.9.0");
        let newer = |version: &str| {
            let entry = json!([{"tag_name": format!("v{version}"), "published_at": "2027-01-14T05:13:00Z"}]);
            judge(
                entry.to_string().as_bytes(),
                Version::read("0.8.0").unwrap(),
            )
        };
        // What comes of a look, whether somebody asked and whether no command runs; then what the card says and which
        // version is on offer.
        for (outcome, is_asked, is_free, card, offer) in [
            (newer("0.8.5"), false, true, None, Some("0.8.5")),
            (newer("0.9.0"), false, true, None, Some("0.9.0")),
            (newer("0.9.0"), true, true, Some("0.9.0"), Some("0.9.0")),
            // It waits for the command, and the card of the older one stays behind it.
            (newer("0.10.0"), false, false, Some("0.9.0"), Some("0.9.0")),
            (
                Outcome::Unreachable,
                false,
                true,
                Some("0.10.0"),
                Some("0.10.0"),
            ),
            (Outcome::Newest, false, true, None, None),
            (Outcome::Newest, true, true, Some("keine neuere"), None),
            (newer("0.11.0"), false, true, Some("0.11.0"), Some("0.11.0")),
        ] {
            // What waited for the end of a command comes first.
            updates.follow(&mut window, is_free, skipped);
            let (give, take) = channel();
            give.send(outcome).unwrap();
            updates.under_way = Some(take);
            updates.is_asked = is_asked;
            updates.follow(&mut window, is_free, skipped);
            let shown = updates.card.as_ref();
            let is_right = card.map_or(shown.is_none(), |card| shown.unwrap().de.contains(card));
            assert!(is_right, "{outcome:?}: {shown:?}");
            for version in ["0.8.5", "0.9.0", "0.10.0", "0.11.0"] {
                let of = json!({ VERSION: version });
                assert_eq!(
                    updates.offered(&of).is_ok(),
                    offer == Some(version),
                    "{outcome:?}"
                );
                assert_eq!(updates.page(&of).is_ok(), offer == Some(version));
            }
        }
    }

    #[test]
    fn a_newer_version_puts_an_end_to_what_was_loaded_of_an_older_one() {
        let newer = |version: &str| {
            let assets = ["de", "en"].map(|language| {
                let name = format!("FratoCAD-{version}-{language}.msi");
                let place = format!("{}v{version}/{name}", crate::releases::FILES);
                json!({"name": name, "browser_download_url": place, "size": 9})
            });
            let entry = json!([{
                "tag_name": format!("v{version}"), "published_at": "2027-01-14T05:13:00Z", "assets": assets,
            }]);
            let (give, take) = channel();
            let own = Version::read("0.8.0").unwrap();
            give.send(judge(entry.to_string().as_bytes(), own)).unwrap();
            Some(take)
        };
        let of = |version: &str, language: Language| json!({VERSION: version, LANGUAGE: language});
        let ctx = Context::default();
        for is_loaded in [false, true] {
            let mut window = Ui::new(frato_ui::Settings::default(), Box::new(NoFiles));
            let mut updates = Updates::new(&Options::default());
            updates.folder = Some("nowhere".into());
            updates.under_way = newer("0.9.0");
            updates.follow(&mut window, true, None);
            let (give, take) = channel();
            let progress = Arc::new(Progress::default());
            updates.doing = Some(Doing {
                work: Work::Load(take),
                language: Language::German,
                size: 9,
                progress: progress.clone(),
            });
            if !is_loaded {
                updates.tell(&mut window);
                let (send, receive) = channel();
                send.send(Outcome::Unreachable).unwrap();
                updates.under_way = Some(receive);
                updates.is_asked = true;
                updates.follow(&mut window, true, None);
                assert_eq!(updates.card, updates.said());
            }
            if is_loaded {
                give.send(Ok(Installer::default())).unwrap();
                updates.follow(&mut window, true, None);
            }
            let way = if is_loaded { INSTALL } else { STOP };
            let expected = vec![(way.label, way.id, of("0.9.0", Language::German))];
            assert_eq!(updates.ways(Language::English), expected);
            // The German one is loaded, so a button for the English one means nothing.
            let english = of("0.9.0", Language::English);
            let refused = if is_loaded {
                updates.install(&mut window, &english, &ctx)
            } else {
                updates.stop(&mut window, &english)
            };
            assert!(refused.is_err());
            assert!(progress.go_on().is_ok());

            updates.under_way = newer("0.10.0");
            updates.follow(&mut window, true, None);
            assert!(updates.card.as_ref().unwrap().de.contains("0.10.0"));
            assert_eq!(progress.go_on().is_err(), !is_loaded);
            for button in [json!({}), of("0.9.0", Language::German)] {
                assert!(updates.install(&mut window, &button, &ctx).is_err());
            }
            let old = of("0.9.0", Language::German);
            assert!(updates.load(&mut window, &old, &ctx).is_err());
            assert!(updates.doing.is_none());
        }
    }
}
