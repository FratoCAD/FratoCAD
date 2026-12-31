//! Presets ("Vorgaben"): named sets of values for a command that is used again and again. They are
//! part of the document. A command takes from its preset what is not given to it; `params::parse`
//! does that for every command that has the parameter `preset`. Another drawing gets them through a file.

use std::collections::BTreeMap;
use std::path::PathBuf;

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind, ParamSpec,
    Text, plural,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::commands::refused;
use crate::handed_on::{self, Kind};
use crate::modules::{self, Module};
use crate::params::{Args, bad, inside_params, need, parse, shorten};
use crate::session::Session;
use crate::specs::{PRESET_KINDS, p, spec, t};

/// The parameter that names a preset.
pub(crate) const PRESET: &str = "preset";
/// Longest name of a preset, in characters.
const MAX_NAME: usize = 80;
/// Most names one message lists.
const MOST_LISTED: usize = 20;

/// Most presets in a file.
const MOST: usize = 1000;

/// The files that take presets from one drawing to another.
pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "file.export_presets" => session.export_presets(args),
        "file.import_presets" => session.import_presets(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |_, _, _| Ok(()),
};

const PATH: ParamSpec = p("path", "File", "Datei", ParamKind::Path, Fallback::Required);

static SPECS: &[CommandSpec] = &[
    spec(
        "file.export_presets",
        t("presetsout", "vorgabenaus"),
        t("Write presets", "Vorgaben schreiben"),
        t(
            "Writes the presets of this drawing into a file, for another drawing or a colleague.",
            "Schreibt die Vorgaben dieser Zeichnung in eine Datei, für eine andere Zeichnung oder einen Kollegen.",
        ),
        CommandGroup::File,
        None,
        &[PATH],
    ),
    spec(
        "file.import_presets",
        t("presetsin", "vorgabenein"),
        t("Read presets", "Vorgaben einlesen"),
        t(
            "Takes the presets of a file into this drawing. One of the same name is replaced, and a note names it.",
            "Übernimmt die Vorgaben aus einer Datei in diese Zeichnung. Eine gleichen Namens wird ersetzt, und eine Meldung nennt sie.",
        ),
        CommandGroup::File,
        None,
        &[PATH],
    ),
];

#[derive(Serialize, Deserialize)]
struct PresetFile {
    fratocad_presets: u32,
    presets: Presets,
}

/// The values of each preset, by command id and name.
pub(crate) type Presets = BTreeMap<String, BTreeMap<String, Map<String, Value>>>;

/// True for values that suit many parts alike: measures and choices, but no place, no element and
/// not which end of a beam is meant.
fn storable(param: &ParamSpec) -> bool {
    let alike = matches!(
        param.kind,
        ParamKind::Length
            | ParamKind::Angle
            | ParamKind::Number
            | ParamKind::Count
            | ParamKind::CountFromZero
            | ParamKind::Counts
            | ParamKind::Flag
            | ParamKind::Text
            | ParamKind::Choice(_)
            | ParamKind::Choices(_)
    );
    let of_one = matches!(param.name, "tied" | "tied_start" | "tied_end");
    alike && !of_one && !matches!(param.name, PRESET | "end" | "existing")
}

/// What the command is called where a preset is made.
fn title(command: &str) -> Text {
    let kind = PRESET_KINDS.iter().find(|kind| kind.key == command);
    kind.map_or(Text::new("this", "diesen Befehl"), |kind| kind.label)
}

/// The first key that a preset of this command cannot hold.
pub(crate) fn foreign_key<'a>(
    spec: &CommandSpec,
    values: &'a Map<String, Value>,
) -> Option<&'a str> {
    let known = |key: &str| spec.params.iter().any(|p| p.name == key && storable(p));
    values.keys().map(String::as_str).find(|key| !known(key))
}

/// The preset of that name; `param` is the parameter that named it.
pub(crate) fn find<'a>(
    presets: &'a Presets,
    command: &str,
    name: &str,
    param: &str,
) -> Result<&'a Map<String, Value>, CommandError> {
    let all = presets.get(command);
    let what = title(command);
    all.and_then(|all| all.get(name.trim())).ok_or_else(|| {
        let known: Vec<String> = all
            .into_iter()
            .flat_map(BTreeMap::keys)
            .take(MOST_LISTED)
            .map(|name| shorten(name))
            .collect();
        let list = |none: &str| match known.as_slice() {
            [] => none.to_owned(),
            names => names.join(", "),
        };
        bad(
            param,
            format!(
                "there is no preset of that name for \"{}\"; there are: {}",
                what.en,
                list("none")
            ),
            format!(
                "Für „{}“ gibt es keine Vorgabe dieses Namens; vorhanden: {}",
                what.de,
                list("keine")
            ),
        )
    })
}

/// The names of the presets for one command, as the commands answer them.
fn names(presets: &Presets, command: &str) -> Value {
    let all = presets.get(command);
    json!({ "presets": all.into_iter().flat_map(BTreeMap::keys).collect::<Vec<_>>() })
}

fn is_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.trim() == name
        && name.chars().count() <= MAX_NAME
        && !name.contains(char::is_control)
}

/// A file is written and read with so many presets at most.
fn too_many(count: usize) -> Result<(), CommandError> {
    if count <= MOST {
        return Ok(());
    }
    Err(refused(
        format!("A file can have up to {MOST} presets, and these are {count}."),
        format!("Eine Datei kann bis zu {MOST} Vorgaben enthalten, und das sind {count}."),
    ))
}

impl Session {
    fn export_presets(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let (bytes, count) = self.preset_bytes()?;
        handed_on::write(&path, &bytes, Kind::Presets)?;
        Ok(Self::said_written(count))
    }

    pub(crate) fn preset_bytes(&self) -> Result<(Vec<u8>, usize), CommandError> {
        let presets = self.history.state().presets.clone();
        let count = presets.values().map(BTreeMap::len).sum();
        if count == 0 {
            return Err(refused(
                "There are no presets in this drawing.",
                "In dieser Zeichnung gibt es keine Vorgaben.",
            ));
        }
        too_many(count)?;
        let file = PresetFile {
            fratocad_presets: handed_on::VERSION,
            presets,
        };
        let bytes = serde_json::to_vec_pretty(&file).map_err(|_| {
            refused(
                "The presets cannot be written.",
                "Die Vorgaben lassen sich nicht schreiben.",
            )
        })?;
        Ok((bytes, count))
    }

    fn said_written(count: usize) -> Outcome {
        let mut outcome = Outcome::default();
        outcome.notes.push(Message::new(
            format!("{count} {} written.", plural(count, "preset", "presets")),
            format!(
                "{count} {} geschrieben.",
                plural(count, "Vorgabe", "Vorgaben")
            ),
        ));
        outcome
    }

    fn import_presets(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let file: PresetFile = handed_on::read_json(&path, Kind::Presets)?;
        self.take_presets(file, true, false)
            .map(|(outcome, _)| outcome)
    }

    pub(crate) fn catalog_presets(
        &mut self,
        bytes: &[u8],
        apply: bool,
    ) -> Result<(Outcome, usize), CommandError> {
        let file = handed_on::parse_json(bytes, Kind::Presets)?;
        self.take_presets(file, apply, true)
    }

    fn take_presets(
        &mut self,
        file: PresetFile,
        apply: bool,
        catalogue: bool,
    ) -> Result<(Outcome, usize), CommandError> {
        too_many(file.presets.values().map(BTreeMap::len).sum())?;
        let mut taken: Vec<(String, String, Map<String, Value>)> = Vec::new();
        let mut strange = 0;
        for (kind, named) in file.presets {
            // A newer version has presets for more commands.
            if !PRESET_KINDS.iter().any(|own| own.key == kind) {
                strange += named.len();
                continue;
            }
            let (_, spec) = modules::find(&kind)?;
            for (name, values) in named {
                let is_read = is_name(&name)
                    && !values.is_empty()
                    && foreign_key(spec, &values).is_none()
                    && parse(
                        spec,
                        &Value::Object(values.clone()),
                        &self.lookup(),
                        true,
                        true,
                    )
                    .is_ok();
                if !is_read {
                    let (name, title) = (shorten(&name), title(&kind));
                    return Err(refused(
                        format!(
                            "The preset {name} for \"{}\" in the file cannot be used. Nothing was read.",
                            title.en
                        ),
                        format!(
                            "Die Vorgabe {name} für „{}“ in der Datei ist nicht brauchbar. Es wurde nichts gelesen.",
                            title.de
                        ),
                    ));
                }
                taken.push((kind.clone(), name, values));
            }
        }
        let here = &self.history.state().presets;
        let old = |kind: &str, name: &str| here.get(kind).and_then(|all| all.get(name));
        let replaced = taken
            .iter()
            .filter(|(kind, name, values)| old(kind, name).is_some_and(|old| old != values));
        let replaced: Vec<String> = replaced
            .map(|(kind, name, _)| {
                let name = shorten(name);
                if catalogue {
                    format!("{kind}: {name}")
                } else {
                    name
                }
            })
            .collect();
        // Ordinary exchange limits the file; a catalogue Get also limits the result.
        if apply && catalogue {
            let added = taken
                .iter()
                .filter(|(kind, name, _)| old(kind, name).is_none())
                .count();
            too_many(here.values().map(BTreeMap::len).sum::<usize>() + added)?;
        }
        let count = taken.len();
        let mut notes = vec![Message::new(
            format!("{count} {} read.", plural(count, "preset", "presets")),
            format!("{count} {} gelesen.", plural(count, "Vorgabe", "Vorgaben")),
        )];
        if !replaced.is_empty() {
            let more = if replaced.len() > MOST_LISTED {
                ", …"
            } else {
                ""
            };
            let few = replaced.iter().take(MOST_LISTED).cloned();
            let list = few.collect::<Vec<_>>().join(", ") + more;
            notes.push(Message::new(
                format!("These were here with other values and have been replaced: {list}"),
                format!("Diese gab es hier mit anderen Werten; sie wurden ersetzt: {list}"),
            ));
        }
        if strange > 0 {
            notes.push(Message::new(
                format!(
                    "Left out, because only a newer version knows what they are for: {strange}"
                ),
                format!(
                    "Weggelassen, weil erst eine neuere Version weiß, wofür sie sind: {strange}"
                ),
            ));
        }
        if !apply
            || taken
                .iter()
                .all(|(kind, name, values)| old(kind, name) == Some(values))
        {
            return Ok((
                Outcome {
                    notes,
                    ..Outcome::default()
                },
                count,
            ));
        }
        self.edit(
            Message::new("Read presets", "Vorgaben einlesen"),
            None,
            move |doc, outcome| {
                for (kind, name, values) in taken {
                    doc.presets.entry(kind).or_default().insert(name, values);
                }
                outcome.notes.extend(notes);
                Ok(())
            },
        )
        .map(|outcome| (outcome, count))
    }

    pub(crate) fn preset_save(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let kind = need(args.choice("kind"), "kind")?;
        let name = need(args.text("name"), "name")?.trim().to_owned();
        if !is_name(&name) {
            return Err(bad(
                "name",
                "must have 1 to 80 characters in one line",
                "Der Name muss 1 bis 80 Zeichen in einer Zeile haben",
            ));
        }
        let (_, spec) = modules::find(kind)?;
        // A value that is null is one the preset leaves open.
        let mut values = need(args.object("params"), "params")?.clone();
        values.retain(|_, value| !value.is_null());
        if values.is_empty() {
            return Err(bad(
                "params",
                "give at least one value to keep",
                "Es fehlt mindestens ein Wert, der gemerkt werden soll",
            ));
        }
        if let Some(key) = foreign_key(spec, &values) {
            let known: Vec<&str> = spec
                .params
                .iter()
                .filter(|p| storable(p))
                .map(|p| p.name)
                .collect();
            let known = known.join(", ");
            return Err(inside_params(bad(
                &shorten(key),
                format!("a preset for \"{}\" can hold: {known}", title(kind).en),
                format!(
                    "Eine Vorgabe für „{}“ kann enthalten: {known}",
                    title(kind).de
                ),
            )));
        }
        parse(
            spec,
            &Value::Object(values.clone()),
            &self.lookup(),
            true,
            true,
        )
        .map_err(inside_params)?;
        self.edit(
            Message::new("Save preset", "Vorgabe speichern"),
            None,
            move |doc, outcome| {
                let all = doc.presets.entry(kind.to_owned()).or_default();
                if all.insert(name.clone(), values).is_some() {
                    outcome.notes.push(Message::new(
                        format!("The preset {name} was there before and has been replaced"),
                        format!("Die Vorgabe {name} gab es schon; sie wurde ersetzt"),
                    ));
                }
                outcome.value = names(&doc.presets, kind);
                Ok(())
            },
        )
    }

    pub(crate) fn preset_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let kind = need(args.choice("kind"), "kind")?;
        let name = need(args.text("name"), "name")?.trim().to_owned();
        self.edit(
            Message::new("Delete preset", "Vorgabe löschen"),
            None,
            move |doc, outcome| {
                find(&doc.presets, kind, &name, "name")?;
                if let Some(all) = doc.presets.get_mut(kind) {
                    all.remove(&name);
                }
                doc.presets.retain(|_, all| !all.is_empty());
                outcome.value = names(&doc.presets, kind);
                Ok(())
            },
        )
    }
}
