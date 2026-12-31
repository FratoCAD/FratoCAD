//! Parts in the clipboard. The window hands the text to the clipboard of the system and back, so that parts go from
//! one window to another; without a window the session keeps it. What comes back is as foreign as any file.
//! Specification: `docs/specs/catalogue.md`, section 3.

use std::collections::BTreeSet;
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use frato_command::{
    CLIPBOARD_HEAD, CommandError, CommandGroup, CommandSpec, Message, Outcome, no_parts,
};
use frato_geom::DVec3;
use frato_io_native::{Format, Limits, Package};
use frato_timber::ElementId;
use serde_json::json;

use crate::bringing_in::{BASE, Placing, TO, TURN};
use crate::commands::nothing_selected;
use crate::doc::{Doc, FileDoc, Opened, PartData, newest_format};
use crate::modules::Module;
use crate::params::{Args, need};
use crate::session::Session;
use crate::specs::{ELEMENTS, spec, t};
use crate::taking_out::take_out;

/// Longest text that is looked at.
const MAX_TEXT: usize = 48 << 20;
const MAX_UNPACKED: u64 = 256 << 20;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "clipboard.copy" => session.clipboard_copy(args),
        "clipboard.paste" => session.clipboard_paste(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, selection| match id {
        "clipboard.copy" if selection && session.selection.is_empty() => Err(nothing_selected()),
        "clipboard.copy" => session.need_elements(),
        "clipboard.paste" if session.clip.is_none() => Err(CommandError::NotAvailable(no_parts())),
        _ => Ok(()),
    },
};

static SPECS: &[CommandSpec] = &[
    spec(
        "clipboard.copy",
        t("clip", "merken"),
        t("Copy to clipboard", "In die Zwischenablage"),
        t(
            "Puts the chosen parts into the clipboard, with their joints and with the walls and roofs of which all parts are chosen, for this drawing or for one in another window.",
            "Legt die gewählten Teile in die Zwischenablage, mit ihren Verbindungen und mit den Wänden und Dächern, von denen alle Teile gewählt sind, für diese Zeichnung oder eine in einem anderen Fenster.",
        ),
        CommandGroup::Edit,
        Some("Ctrl+C"),
        &[ELEMENTS, BASE],
    ),
    spec(
        "clipboard.paste",
        t("paste", "einsetzen"),
        t("Paste", "Einsetzen"),
        t(
            "Places the parts of the clipboard. They hang at the cursor by their base point, one after the other until Esc.",
            "Setzt die Teile aus der Zwischenablage ein. Sie hängen mit ihrem Basispunkt am Zeiger, eins nach dem anderen bis Esc.",
        ),
        CommandGroup::Edit,
        Some("Ctrl+V"),
        &[TO, TURN, BASE],
    ),
];

/// Parts in the clipboard.
#[derive(Debug, Clone)]
pub(crate) struct Clip {
    text: Arc<str>,
    /// Counts what this session had in the clipboard.
    number: u64,
    pub doc: Arc<Doc>,
    /// What could not be read as it was meant.
    remarks: Vec<Message>,
}

/// The file that holds the drawing, in the lowest version that can.
pub(crate) fn file_of(doc: &Doc) -> (Format, Package<FileDoc>) {
    let document = FileDoc::of(doc, &BTreeSet::new(), &Default::default());
    (doc.format(), Package::new(document))
}

impl Session {
    /// The chosen parts as a drawing of their own.
    pub(crate) fn taken_out(
        &self,
        args: &Args,
        remark: &str,
        notes: &mut Vec<Message>,
    ) -> Result<Doc, CommandError> {
        let ids: BTreeSet<ElementId> = need(args.elements("elements"), "elements")?
            .iter()
            .copied()
            .collect();
        let doc = self.history.state();
        let part = PartData {
            base: args.vector("base"),
            remark: PartData::remark(remark),
        };
        take_out(doc, &ids, &self.materials, part, notes)
    }

    fn clipboard_copy(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let mut outcome = Outcome::default();
        let doc = self.taken_out(args, "", &mut outcome.notes)?;
        let (format, package) = file_of(&doc);
        let bytes = format.to_bytes(&package);
        let bytes = bytes.map_err(|error| CommandError::Refused(error.message().clone()))?;
        let text = format!("{CLIPBOARD_HEAD}\n{}", BASE64.encode(bytes));
        if text.len() > MAX_TEXT {
            return Err(CommandError::Refused(too_large()));
        }
        let (elements, joints) = (doc.model.elements().count(), doc.model.joints().count());
        outcome.value = json!({ "elements": elements, "joints": joints });
        self.clip = Some(Clip {
            number: self.clipboard_state() + 1,
            text: text.into(),
            doc: Arc::new(doc),
            remarks: Vec::new(),
        });
        Ok(outcome)
    }

    fn clipboard_paste(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let placing = Placing::of(args)?;
        let clip = self.clip.clone();
        let clip = clip.ok_or_else(|| CommandError::NotAvailable(no_parts()))?;
        let step = Message::new("Paste", "Einsetzen");
        self.place(step, &clip.doc, &placing, clip.remarks)
    }

    /// Another number means other parts in the clipboard.
    pub fn clipboard_state(&self) -> u64 {
        self.clip.as_ref().map_or(0, |clip| clip.number)
    }

    pub(crate) fn clip_text(&self) -> Option<String> {
        self.clip.as_ref().map(|clip| clip.text.to_string())
    }

    pub(crate) fn take_clip(&mut self, text: &str) -> Result<(), Message> {
        if text.len() > MAX_TEXT {
            return Err(too_large());
        }
        let text = text.trim();
        if let Some(clip) = &self.clip
            && *clip.text == *text
        {
            return Ok(());
        }
        let coded = text.strip_prefix(CLIPBOARD_HEAD).ok_or_else(no_parts)?;
        // Programs that keep texts may break lines.
        let coded: String = coded.split_ascii_whitespace().collect();
        let bytes = BASE64.decode(coded).map_err(|_| damaged())?;
        let limits = Limits {
            max_archive_bytes: MAX_TEXT as u64,
            max_unpacked_bytes: MAX_UNPACKED,
            ..Limits::default()
        };
        let format = newest_format().with_limits(limits);
        let loaded = format.from_bytes::<FileDoc>(&bytes);
        let loaded = loaded.map_err(|error| error.message().clone())?;
        let (opened, remarks) = Opened::with_remarks(loaded.package);
        self.clip = Some(Clip {
            number: self.clipboard_state() + 1,
            text: text.into(),
            doc: Arc::new(opened.doc),
            remarks,
        });
        Ok(())
    }

    /// The drawing that a command would bring in with these parameters, as a session of its own, and its base point:
    /// for showing it before it is placed. None if the command brings nothing in or cannot.
    pub fn hanging(&self, id: &str, params: &serde_json::Value) -> Option<(Self, DVec3)> {
        let text = |name: &str| params.get(name)?.as_str();
        let doc = match id {
            "clipboard.paste" => Doc::clone(&self.clip.as_ref()?.doc),
            "file.insert" => self.read_part(text("path")?.as_ref()).ok()?.0.doc,
            "catalog.insert" => {
                let path = self.catalog_path(text("part")?).ok()?;
                self.read_part(&path).ok()?.0.doc
            }
            _ => return None,
        };
        let geometry = self.with_engine(|engine| Arc::clone(engine.geometry()))?;
        let mut session = Self::with_workers(geometry, 2);
        session.catalog.shelf.materials = self.materials.folder().to_vec();
        session.set_profile_materials(self.profile_materials().to_vec());
        let base = crate::taking_out::base_of(&doc);
        let opened = Opened {
            doc,
            ..Opened::default()
        };
        session.start_with(opened, true, None);
        Some((session, base))
    }
}

fn too_large() -> Message {
    Message::new(
        "That is too much for the clipboard. Save it as a file and insert that.",
        "Das ist zu viel für die Zwischenablage. Als Datei speichern und die einfügen.",
    )
}

fn damaged() -> Message {
    Message::new(
        "The parts in the clipboard are damaged. Copy them again.",
        "Die Teile in der Zwischenablage sind beschädigt. Noch einmal kopieren.",
    )
}
