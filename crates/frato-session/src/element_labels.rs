//! A few words at every part in the viewport, put together from what is known of it. Specification:
//! `docs/specs/names.md`, "Labels at the parts".

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
};
use frato_geom::DVec3;
use frato_timber::{Element, ElementId};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::doc::Doc;
use crate::filled_fields;
use crate::modules::Module;
use crate::params::Args;
use crate::scene::SceneLabel;
use crate::session::Session;
use crate::specs::{p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "view.labels" => session.view_labels(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |_, _, _| Ok(()),
};

static SPECS: &[CommandSpec] = &[spec(
    "view.labels",
    t("labels", "beschriften"),
    t("Label parts", "Hölzer beschriften"),
    t(
        "Shows a few words at every visible part in the view, put together from its data, like `{number} {name}`. Words: name, group, subgroup, storey, material, comment, width, height, number, order_number and keys of own fields. With `selected` only the selected parts have them. Without `text` the labels go away. It is one setting for the whole drawing and is saved with it.",
        "Zeigt in der Ansicht an jedem sichtbaren Holz ein paar Worte aus seinen Angaben, zum Beispiel `{nummer} {name}`. Wörter: name, gruppe, untergruppe, geschoss, material, bemerkung, breite, höhe, nummer, bestellnummer und Schlüssel eigener Felder. Mit `selected` nur an den gewählten Hölzern. Ohne `text` verschwinden die Beschriftungen. Es ist eine Einstellung für die ganze Zeichnung und wird mit ihr gespeichert.",
    ),
    CommandGroup::List,
    None,
    &[
        p(
            "text",
            "Text, like {number} {name} (none: no labels)",
            "Text, zum Beispiel {nummer} {name} (leer: keine Beschriftung)",
            ParamKind::Text,
            Fallback::Optional,
        ),
        p(
            "selected",
            "Only at the selected parts",
            "Nur an den gewählten Hölzern",
            ParamKind::Flag,
            Fallback::Flag(false),
        ),
    ],
)];

/// What the parts are labelled with, and which.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Labels {
    pub text: String,
    #[serde(default)]
    pub selected: bool,
}

impl Labels {
    /// What of a file makes sense.
    pub fn is_fine(&self) -> bool {
        filled_fields::is_fine(&self.text)
    }

    /// The label of a part. None if nothing of what it asks for is known.
    pub fn at(&self, doc: &Doc, id: ElementId, element: &Element) -> Option<SceneLabel> {
        let values = doc.own_values(id, element);
        let text = doc.filled(&self.text, id, element, &values)?;
        let bounds = element.own_bounds()?;
        let half = (bounds.max - bounds.min) * 0.5;
        let axes = [DVec3::X * half.x, DVec3::Y * half.y, DVec3::Z * half.z];
        Some(SceneLabel {
            element: id.0,
            place: element
                .frame
                .point_to_world((bounds.min + bounds.max) * 0.5),
            reach: axes.map(|axis| element.frame.vector_to_world(axis)),
            text,
            only_selected: self.selected,
        })
    }
}

impl Session {
    fn view_labels(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let names = &self.history.state().names;
        let labels = match args.text("text").map(str::trim) {
            None | Some("") => None,
            Some(text) => Some(Labels {
                text: filled_fields::read(text, "text", None, names)?,
                selected: args.flag("selected") == Some(true),
            }),
        };
        let value = json!({ "text": labels.as_ref().map(|labels| &labels.text) });
        let mut outcome = self.edit(
            Message::new("Labels at the parts", "Beschriftung der Hölzer"),
            None,
            move |doc, _| {
                doc.names.labels = labels;
                Ok(())
            },
        )?;
        outcome.value = value;
        Ok(outcome)
    }
}
