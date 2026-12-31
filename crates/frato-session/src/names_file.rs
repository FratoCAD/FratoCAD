//! The table of names and the own fields as a file, for another drawing or a colleague. Specification:
//! `docs/specs/names.md`, "As a file".

use std::path::PathBuf;

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind, ParamSpec,
    plural,
};
use serde_json::{Value, json};

use crate::commands::refused;
use crate::handed_on::{self, Kind};
use crate::modules::Module;
use crate::names::Names;
use crate::params::{Args, need, shorten};
use crate::session::Session;
use crate::specs::{p, spec, t};

/// Most names one message lists.
const MOST_LISTED: usize = 20;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "file.export_names" => session.export_names(args),
        "file.import_names" => session.import_names(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |_, _, _| Ok(()),
};

const PATH: ParamSpec = p("path", "File", "Datei", ParamKind::Path, Fallback::Required);

static SPECS: &[CommandSpec] = &[
    spec(
        "file.export_names",
        t("namesout", "namenaus"),
        t("Write names", "Namen schreiben"),
        t(
            "Writes the table of names and the own fields of this drawing into a file, for another drawing or a colleague. The built-in names and the values on the parts are not in it.",
            "Schreibt die Liste der Namen und die eigenen Felder dieser Zeichnung in eine Datei, für eine andere Zeichnung oder einen Kollegen. Die eingebauten Namen und die Werte an den Hölzern stehen nicht darin.",
        ),
        CommandGroup::File,
        None,
        &[PATH],
    ),
    spec(
        "file.import_names",
        t("namesin", "namenein"),
        t("Read names", "Namen einlesen"),
        t(
            "Takes the table of names and the own fields of a file into this drawing. A row for the same name and a field with the same key are replaced, and a note names them. The parts stay as they are.",
            "Übernimmt die Liste der Namen und die eigenen Felder aus einer Datei in diese Zeichnung. Eine Zeile für denselben Namen und ein Feld mit demselben Schlüssel werden ersetzt, und eine Meldung nennt sie. Die Hölzer bleiben unverändert.",
        ),
        CommandGroup::File,
        None,
        &[PATH],
    ),
];

/// `2 names and 1 own field`, in both languages.
fn counted([rows, fields]: [usize; 2]) -> Message {
    Message::new(
        format!(
            "{rows} {} and {fields} {}",
            plural(rows, "name", "names"),
            plural(fields, "own field", "own fields")
        ),
        format!(
            "{rows} {} und {fields} {}",
            plural(rows, "Name", "Namen"),
            plural(fields, "eigenes Feld", "eigene Felder")
        ),
    )
}

impl Session {
    fn export_names(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let names = &self.history.state().names;
        let count = names.counts();
        if count == [0, 0] {
            return Err(refused(
                "This drawing has no names and no fields of its own.",
                "Diese Zeichnung hat keine eigenen Namen und keine eigenen Felder.",
            ));
        }
        let all = names.to_file();
        let part = |key: &str| all.get(key).cloned().unwrap_or_default();
        let file = json!({
            "fratocad_names": handed_on::VERSION,
            "rows": part("rows"),
            "fields": part("fields"),
        });
        let bytes = serde_json::to_vec_pretty(&file).map_err(|_| {
            refused(
                "The names cannot be written.",
                "Die Namen lassen sich nicht schreiben.",
            )
        })?;
        handed_on::write(&path, &bytes, Kind::Names)?;
        let count = counted(count);
        Ok(Outcome {
            notes: vec![Message::new(
                format!("{} written.", count.en),
                format!("{} geschrieben.", count.de),
            )],
            ..Outcome::default()
        })
    }

    fn import_names(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let file: Value = handed_on::read_json(&path, Kind::Names)?;
        let read = Names::from_exchange(&file);
        let [rows, fields] = read.counts();
        if rows + fields == 0 {
            return Err(refused(
                "There is no name and no field in the file that can be used. Nothing was read.",
                "In der Datei steht kein brauchbarer Name und kein brauchbares Feld. Es wurde nichts gelesen.",
            ));
        }
        let count = counted([rows, fields]);
        let mut notes = vec![Message::new(
            format!("{} read.", count.en),
            format!("{} gelesen.", count.de),
        )];
        let written = |key: &str| file.get(key).and_then(Value::as_array).map_or(0, Vec::len);
        let left_out = (written("rows") + written("fields")).saturating_sub(rows + fields);
        if left_out > 0 {
            notes.push(Message::new(
                format!("Left out, because they cannot be used or stand there twice: {left_out}"),
                format!("Weggelassen, weil nicht brauchbar oder doppelt: {left_out}"),
            ));
        }
        let mut names = self.history.state().names.clone();
        let replaced = names.take_over(read)?;
        if !replaced.is_empty() {
            let few = replaced.iter().take(MOST_LISTED).map(|name| shorten(name));
            let mut list = few.collect::<Vec<_>>().join(", ");
            if replaced.len() > MOST_LISTED {
                list.push_str(", …");
            }
            notes.push(Message::new(
                format!("These were here with other values and have been replaced: {list}"),
                format!("Diese gab es hier mit anderen Werten; sie wurden ersetzt: {list}"),
            ));
        }
        if names == self.history.state().names {
            return Ok(Outcome {
                notes,
                ..Outcome::default()
            });
        }
        self.edit(
            Message::new("Read names", "Namen einlesen"),
            None,
            move |doc, outcome| {
                doc.names = names;
                outcome.notes.extend(notes);
                Ok(())
            },
        )
    }
}
