//! Symbols of one's own: things from a plan that are kept under a name for all drawings, one file each in the folder of
//! the profile. They hang on nothing, and their points are millimetres of the paper around their middle.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use frato_command::{CommandError, Message, Outcome, plural};
use frato_geom::{DVec2, OutlineWork};
use serde_json::{Value, json};

use super::copying::free_group;
use super::placing::{Base, base_in, fine, need_room};
use super::{Kind, Own};
use crate::commands::refused;
use crate::drawings::own_commands::{full, on_paper};
use crate::drawings::pictures::{self, Kept};
use crate::drawings::stored::one_line;
use crate::params::{Args, bad, need};
use crate::session::Session;
use crate::title_blocks::read_whole;

/// Most symbols, most things in one of them, and the longest name.
const MOST: usize = 500;
const MOST_THINGS: usize = 1000;
const MAX_NAME: usize = 60;
/// Largest file of a symbol. Pictures in it are as text a third larger than their own files.
const MAX_FILE: usize = 16 << 20;
const ENDING: &str = "fratosymbol";

#[derive(Debug, Clone)]
struct Symbol {
    name: String,
    things: Vec<Own>,
    file: Option<PathBuf>,
}

/// The symbols of this user, in the order of their names.
#[derive(Debug, Default)]
pub(crate) struct Symbols {
    folder: Option<PathBuf>,
    all: Vec<Symbol>,
    /// Those of which something is missing, and why they are not offered.
    broken: Vec<(String, Message, PathBuf)>,
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Why a file is not offered as a symbol.
fn unread() -> Message {
    Message::new("the file cannot be read", "die Datei ist nicht zu lesen")
}

impl Symbol {
    /// The symbol of a file, or how it is called and what of it is missing. Nobody gets half of one. Its pictures are
    /// only unpacked if it is `put` somewhere: hundreds of them would fill the memory for nothing.
    fn read(path: &Path, is_put: bool) -> Result<Self, (String, Message)> {
        let own = path.file_name().unwrap_or_default().to_string_lossy();
        let name = one_line(&own);
        let most = u64::try_from(MAX_FILE).unwrap_or(u64::MAX);
        let bytes = read_whole(path, most).map_err(|_| (name.clone(), unread()))?;
        let value: Option<Value> = serde_json::from_slice(&bytes).ok();
        let value = value.ok_or_else(|| (name.clone(), unread()))?;
        let own = value.get("name").and_then(Value::as_str).map(one_line);
        let own = own.filter(|own| (1..=MAX_NAME).contains(&own.chars().count()));
        let name = own.ok_or_else(|| (name, unread()))?;
        let mut work = OutlineWork::default();
        let (mut things, _, mut lost) = super::read(value.get("things"), None, &mut work);
        let count = things.len();
        things.retain(|own| own.view.is_empty() && own.kind.drawn().is_some());
        lost += count - things.len();
        for own in &mut things {
            // In a symbol nothing hangs on a part. The numbers of parts mean others in every drawing.
            own.hold = None;
            if let Kind::Note(own) = &mut own.kind {
                own.on = None;
            }
        }
        let all = value.get("pictures");
        let missing = if is_put {
            super::give_pictures(&mut things, &pictures::from_file(all))
        } else {
            let own = things.iter().filter_map(|own| own.kind.picture());
            own.filter(|own| !pictures::has(all, &own.picture)).count()
        };
        let why = if lost > 0 {
            Message::new(
                format!("{lost} of its things cannot be read"),
                format!(
                    "{lost} {} nicht zu lesen",
                    plural(lost, "Ding ist", "Dinge sind")
                ),
            )
        } else if missing > 0 {
            Message::new("a picture is missing", "ein Bild fehlt")
        } else if things.is_empty() {
            Message::new("there is nothing in it", "es ist leer")
        } else if things.len() > MOST_THINGS {
            Message::new(
                format!("it has more than {MOST_THINGS} things"),
                format!("es hat mehr als {MOST_THINGS} Dinge"),
            )
        } else {
            return Ok(Self {
                name,
                things,
                file: Some(path.to_owned()),
            });
        };
        Err((name, why))
    }

    fn to_bytes(&self) -> Option<Vec<u8>> {
        let kept: Kept = (self.things.iter())
            .filter_map(|own| Some((own.kind.picture()?, own.kind.picture()?.is.as_ref()?)))
            .map(|(own, is)| (own.picture.clone(), Arc::clone(is)))
            .collect();
        let things: Vec<Value> = self.things.iter().map(Own::to_value).collect();
        let value = json!({
            "name": self.name,
            "things": things,
            "pictures": pictures::to_file(&kept),
        });
        serde_json::to_vec(&value).ok()
    }
}

impl Symbols {
    fn in_folder(folder: Option<PathBuf>) -> Self {
        let entries = folder.as_deref().map(std::fs::read_dir);
        let entries = entries.and_then(Result::ok).into_iter().flatten();
        let paths = entries.filter_map(|entry| Some(entry.ok()?.path()));
        let mut paths: Vec<PathBuf> = paths
            .filter(|path| path.extension().is_some_and(|own| own == ENDING))
            .take(MOST)
            .collect();
        paths.sort();
        let (mut all, mut broken): (Vec<Symbol>, _) = (Vec::new(), Vec::new());
        for path in &paths {
            match Symbol::read(path, false) {
                Ok(own) if all.iter().all(|known| !same(&known.name, &own.name)) => all.push(own),
                Ok(_) => {}
                Err((name, why)) => broken.push((name, why, path.clone())),
            }
        }
        all.sort_by_key(|own| own.name.to_lowercase());
        Self {
            folder,
            all,
            broken,
        }
    }

    fn named(&self, name: &str) -> Option<&Symbol> {
        self.all.iter().find(|own| same(&own.name, name))
    }

    /// Writes a symbol and has it from now on. True if it takes the place of one with its name.
    fn keep(&mut self, mut symbol: Symbol) -> Result<bool, Message> {
        let old = self.named(&symbol.name).cloned();
        if old.is_none() && self.all.len() >= MOST {
            return Err(Message::new(
                format!("There can be up to {MOST} symbols."),
                format!("Es kann bis zu {MOST} Symbole geben."),
            ));
        }
        if let Some(folder) = &self.folder {
            let bytes = symbol.to_bytes().filter(|bytes| bytes.len() <= MAX_FILE);
            let bytes = bytes.ok_or_else(|| {
                Message::new(
                    "The symbol is too large, most likely because of its pictures.",
                    "Das Symbol ist zu groß, wahrscheinlich wegen seiner Bilder.",
                )
            })?;
            let path = old.as_ref().and_then(|own| own.file.clone());
            let path = match path {
                Some(path) => path,
                None => free_file(folder, &symbol.name).ok_or_else(no_place)?,
            };
            std::fs::create_dir_all(folder).map_err(|_| no_place())?;
            frato_io_native::write_file_keeping_previous(&path, &bytes).map_err(|_| no_place())?;
            symbol.file = Some(path);
            // They are in the file.
            for own in &mut symbol.things {
                if let Kind::Picture(own) = &mut own.kind {
                    own.is = None;
                }
            }
        }
        self.all.retain(|own| !same(&own.name, &symbol.name));
        self.all.push(symbol);
        self.all.sort_by_key(|own| own.name.to_lowercase());
        Ok(old.is_some())
    }

    /// Takes a symbol out. Its file stays with another ending.
    fn drop(&mut self, name: &str) -> Result<(), Message> {
        let own = self.named(name).map(|own| own.file.as_ref());
        let broken = self.broken.iter().find(|own| same(&own.0, name));
        if let Some(path) = own.unwrap_or_else(|| broken.map(|own| &own.2)) {
            let mut aside = path.as_os_str().to_owned();
            aside.push(".bak");
            std::fs::rename(path, aside).map_err(|_| no_place())?;
        }
        if own.is_some() {
            self.all.retain(|own| !same(&own.name, name));
        } else {
            self.broken.retain(|own| !same(&own.0, name));
        }
        Ok(())
    }
}

/// A file for a new symbol: only letters and digits of its name, so that every folder takes it.
fn free_file(folder: &Path, name: &str) -> Option<PathBuf> {
    let clean = |letter: char| {
        if letter.is_alphanumeric() {
            letter
        } else {
            '-'
        }
    };
    let name: String = name.chars().map(clean).collect();
    let mut paths = (1..1000).map(|number| folder.join(format!("symbol-{name}-{number}.{ENDING}")));
    paths.find(|path| !path.exists())
}

fn no_place() -> Message {
    Message::new(
        "The folder for symbols cannot be written to.",
        "In den Ordner für Symbole lässt sich nicht schreiben.",
    )
}

impl Session {
    /// The folder for the symbols that the user keeps for all drawings. Without one they last as long as the program
    /// runs.
    pub fn set_symbol_folder(&mut self, folder: Option<PathBuf>) {
        self.symbols = Symbols::in_folder(folder);
        self.revision += 1;
    }

    /// The names of the kept symbols.
    pub(crate) fn symbol_names(&self) -> Vec<String> {
        self.symbols
            .all
            .iter()
            .map(|own| own.name.clone())
            .collect()
    }

    /// Which symbols of the folder are not offered, and why.
    pub fn symbols_missing(&self) -> Option<Message> {
        let all = &self.symbols.broken;
        let first = all.iter().take(5);
        let (en, de): (Vec<String>, Vec<String>) = first
            .map(|(name, why, _)| {
                (
                    format!("“{name}”: {}", why.en),
                    format!("„{name}“: {}", why.de),
                )
            })
            .unzip();
        let more = all.len().saturating_sub(en.len());
        let more = |word: &str| (more > 0).then(|| format!(" (+ {more} {word})"));
        (!all.is_empty()).then(|| {
            Message::new(
                format!(
                    "Not offered as a symbol, because something is missing: {}{}. `deletesymbol` takes one away.",
                    en.join("; "),
                    more("more").unwrap_or_default()
                ),
                format!(
                    "Nicht als Symbol angeboten, weil etwas fehlt: {}{}. „symbollöschen“ nimmt eins weg.",
                    de.join("; "),
                    more("weitere").unwrap_or_default()
                ),
            )
        })
    }

    fn unknown_symbol(&self, name: &str) -> CommandError {
        let broken = &self.symbols.broken;
        if let Some((name, why, _)) = broken.iter().find(|own| same(&own.0, name)) {
            return refused(
                format!("The symbol “{name}” is incomplete: {}.", why.en),
                format!("Das Symbol „{name}“ ist unvollständig: {}.", why.de),
            );
        }
        let names = self.symbol_names();
        if names.is_empty() {
            return bad(
                "name",
                "no symbol is kept yet; symbolsave keeps chosen things of a plan as one",
                "Es ist noch kein Symbol gemerkt; „symbolmerken“ merkt gewählte Dinge eines Plans als Symbol",
            );
        }
        let names: Vec<&str> = names.iter().take(20).map(String::as_str).collect();
        let (name, names) = (one_line(name), names.join(", "));
        let name: String = name.chars().take(MAX_NAME).collect();
        bad(
            "name",
            format!("there is no symbol {name}; there are: {names}"),
            format!("Es gibt kein Symbol {name}; vorhanden: {names}"),
        )
    }

    pub(in crate::drawings) fn drawing_symbol_save(
        &mut self,
        args: &Args,
    ) -> Result<Outcome, CommandError> {
        let name = one_line(need(args.text("name"), "name")?);
        if !(1..=MAX_NAME).contains(&name.chars().count()) {
            return Err(bad(
                "name",
                format!("needs 1 to {MAX_NAME} characters"),
                format!("Der Name braucht 1 bis {MAX_NAME} Zeichen"),
            ));
        }
        if !self.profile.is_allowed() {
            return Err(refused(
                "Symbols can only be kept or taken away in the program itself.",
                "Symbole lassen sich nur im Programm selbst merken oder löschen.",
            ));
        }
        if args.flag("remove") == Some(true) {
            let broken = self.symbols.broken.iter().map(|own| &own.0);
            let broken = broken.into_iter().find(|own| same(own, &name)).cloned();
            let known = self.symbols.named(&name).map(|own| own.name.clone());
            let known = known.or(broken);
            let name = known.ok_or_else(|| self.unknown_symbol(&name))?;
            self.symbols.drop(&name).map_err(CommandError::Refused)?;
            self.revision += 1;
            return Ok(Outcome {
                notes: vec![Message::new(
                    format!("The symbol “{name}” is gone. Plans that have it keep it."),
                    format!(
                        "Das Symbol „{name}“ ist gelöscht. Pläne, auf denen es steht, behalten es."
                    ),
                )],
                ..Outcome::default()
            });
        }
        let old = self.drawing_of(args)?;
        let ids = self.own_ids(&old, args)?;
        let page = self.page_now(&old)?;
        let (mut things, mut left, mut asleep) = (Vec::new(), 0usize, 0usize);
        for own in old.own.iter().filter(|own| ids.contains(&own.id)) {
            if own.kind.drawn().is_none() {
                left += 1;
                continue;
            }
            let base = base_in(&page, &old, own.id)?;
            let shift = self
                .around(&page.seen)
                .shift(&own.view, own.hold.as_deref());
            let mut kind = own.kind.clone();
            if let Kind::Note(own) = &mut kind {
                let here = page.seen.scene(base.key(), &self.history.state().model);
                let tip = own.on.take().map(|on| on.now(here));
                if let Some(tip) = tip {
                    let Ok(tip) = tip else {
                        asleep += 1;
                        continue;
                    };
                    own.at = fine(base.flat(tip) - shift);
                }
            }
            kind.carry(|at| base.paper_of(at + shift), 1.0 / base.scale());
            let id = u64::try_from(things.len()).unwrap_or(u64::MAX - 1) + 1;
            things.push(Own::new(id, "", kind));
        }
        if things.is_empty() {
            return Err(refused(
                "Dimensions measure the model and cannot be part of a symbol. Choose lines, texts, faces, signs or pictures.",
                "Maße messen das Modell und können nicht in ein Symbol. Wähl Linien, Texte, Flächen, Zeichen oder Bilder.",
            ));
        }
        if things.len() > MOST_THINGS {
            return Err(refused(
                format!("A symbol has {MOST_THINGS} things at most."),
                format!("Ein Symbol hat höchstens {MOST_THINGS} Dinge."),
            ));
        }
        let mut span = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        // The dimensions stay behind, so their lines do not count.
        let keys: std::collections::BTreeSet<String> = (old.own.iter())
            .filter(|own| ids.contains(&own.id) && own.kind.drawn().is_some())
            .map(Own::key)
            .collect();
        for thing in page
            .sheet
            .things
            .iter()
            .filter(|own| keys.contains(&own.key))
        {
            span = (span.0.min(thing.low), span.1.max(thing.high));
        }
        let middle = (span.0 + span.1) / 2.0;
        let middle = if middle.is_finite() {
            middle
        } else {
            DVec2::ZERO
        };
        for own in &mut things {
            own.kind.carry(|at| at - middle, 1.0);
        }
        let symbol = Symbol {
            name: name.clone(),
            things,
            file: None,
        };
        let is_other = self.symbols.keep(symbol).map_err(CommandError::Refused)?;
        self.revision += 1;
        let mut notes = vec![if is_other {
            Message::new(
                format!("The symbol “{name}” is now this one."),
                format!("Das Symbol „{name}“ ist jetzt dieses."),
            )
        } else {
            Message::new(
                format!("Kept as the symbol “{name}” for all drawings."),
                format!("Als Symbol „{name}“ für alle Zeichnungen gemerkt."),
            )
        }];
        if left > 0 {
            notes.push(Message::new(
                format!(
                    "{left} {} left out: they measure the model.",
                    plural(left, "dimension was", "dimensions were")
                ),
                format!(
                    "{left} {} nicht im Symbol, weil Maße das Modell messen.",
                    plural(left, "Maß ist", "Maße sind")
                ),
            ));
        }
        if asleep > 0 {
            notes.push(Message::new(
                format!(
                    "{asleep} {} left out: what {} at is not there now.",
                    plural(asleep, "note was", "notes were"),
                    plural(asleep, "it points", "they point")
                ),
                format!(
                    "{asleep} {} nicht im Symbol: Worauf {}, ist gerade nicht da.",
                    plural(asleep, "Hinweis ist", "Hinweise sind"),
                    plural(asleep, "er zeigt", "sie zeigen")
                ),
            ));
        }
        Ok(Outcome {
            value: json!({ "name": name }),
            notes,
            ..Outcome::default()
        })
    }

    pub(in crate::drawings) fn drawing_symbol_put(
        &mut self,
        args: &Args,
    ) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        let page = self.page_now(&old)?;
        let name = need(args.text("name"), "name")?;
        let symbol = self.symbols.named(name).cloned();
        let mut symbol = symbol.ok_or_else(|| self.unknown_symbol(name))?;
        let has_pictures = symbol.things.iter().any(|own| own.kind.picture().is_some());
        if let Some(path) = symbol.file.as_ref().filter(|_| has_pictures) {
            symbol = Symbol::read(path, true).map_err(|(_, why)| {
                refused(
                    format!("The symbol “{name}” cannot be put: {}.", why.en),
                    format!(
                        "Das Symbol „{name}“ lässt sich nicht einsetzen: {}.",
                        why.de
                    ),
                )
            })?;
        }
        let base = Self::base_of(&page, args)?;
        let at = need(args.vector("at"), "at")?;
        base.check("at", &[at])?;
        let place = match &base {
            Base::View(view) => on_paper(view, at),
            Base::Sheet => at.truncate(),
        };
        need_room(&old, symbol.things.iter().map(|own| &own.kind))?;
        let mut pictures = self.history.state().drawings.pictures();
        let mut next = self.to_put_on(&old);
        let group = (symbol.things.len() > 1).then(|| free_group(&next));
        let (mut made, mut left) = (Vec::new(), 0usize);
        for own in symbol.things {
            let mut kind = own.kind;
            kind.carry(|at| base.flat_of(at + place), base.scale());
            if let Kind::Picture(own) = &mut kind {
                let Some(is) = &own.is else { continue };
                let is = pictures::join(&pictures, is).ok_or_else(|| {
                    refused(
                        "There is no room for more pictures in this drawing: 50 MB in all at most.",
                        "In dieser Zeichnung ist kein Platz für weitere Bilder: höchstens 50 MB insgesamt.",
                    )
                })?;
                own.picture.clone_from(&is.name);
                pictures.insert(is.name.clone(), Arc::clone(&is));
                own.is = Some(is);
            }
            let Some(kind) = self.with_north(kind, &page, &base) else {
                left += 1;
                continue;
            };
            let id = next.put_own(base.key(), kind).ok_or_else(full)?;
            if let Some(own) = next.own_mut(id) {
                own.group = group;
            }
            made.push(id);
        }
        let label = Message::new("Symbol on the plan", "Symbol im Plan");
        let mut outcome = self.put_changed(label, &old, next, &made)?;
        if left > 0 {
            outcome.notes.push(Message::new(
                "Its north arrow was left out: no view here says where north is.",
                "Sein Nordpfeil fehlt: Keine Ansicht sagt hier, wo Norden ist.",
            ));
        }
        Ok(outcome)
    }
}
