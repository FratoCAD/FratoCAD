//! What is chosen besides elements: a joint, by its bolt in the view, construction aids, or a roof
//! without timbers. The session keeps only the selection of elements, so this belongs to the window.
//! The two exclude each other: whoever deletes must see at once what will be gone.

use egui::Ui;
use frato_command::{AidView, CommandSpec, Language, Text};
use serde_json::{Value, json};

use crate::{
    format,
    icons::Icon,
    prompt::Request,
    snapshot::Snapshot,
    texts,
    theme::{Theme, space},
    widgets,
};

/// How something clicked changes what is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choose {
    /// Only this from now on.
    Only,
    Add,
    Remove,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum Chosen {
    #[default]
    Nothing,
    Joint(u64),
    /// In rising order, never empty.
    Aids(Vec<u64>),
    /// By its number.
    Roof(u64),
}

impl Chosen {
    pub fn aids(&self) -> &[u64] {
        match self {
            Self::Aids(aids) => aids,
            Self::Nothing | Self::Joint(_) | Self::Roof(_) => &[],
        }
    }

    pub fn joint(&self) -> Option<u64> {
        match self {
            Self::Joint(joint) => Some(*joint),
            Self::Nothing | Self::Aids(_) | Self::Roof(_) => None,
        }
    }

    pub fn roof(&self) -> Option<u64> {
        match self {
            Self::Roof(roof) => Some(*roof),
            Self::Nothing | Self::Joint(_) | Self::Aids(_) => None,
        }
    }

    pub fn choose_aids(&mut self, aids: &[u64], mode: Choose) {
        let mut chosen = match mode {
            Choose::Only => Vec::new(),
            Choose::Add | Choose::Remove => self.aids().to_vec(),
        };
        if mode == Choose::Remove {
            chosen.retain(|aid| !aids.contains(aid));
        } else {
            chosen.extend(aids);
            chosen.sort_unstable();
            chosen.dedup();
        }
        *self = if chosen.is_empty() {
            Self::Nothing
        } else {
            Self::Aids(chosen)
        };
    }

    /// Lets go of what is gone, and of everything as soon as elements are selected.
    pub fn follow(&mut self, snapshot: &Snapshot) {
        let is_there = |id: &u64| snapshot.aid(*id).is_some();
        match self {
            Self::Nothing => return,
            Self::Joint(joint) if snapshot.joint(*joint).is_none() => *self = Self::Nothing,
            Self::Roof(roof) if snapshot.roof(*roof).is_none() => *self = Self::Nothing,
            Self::Joint(_) | Self::Roof(_) => {}
            Self::Aids(aids) => {
                aids.retain(is_there);
                if aids.is_empty() {
                    *self = Self::Nothing;
                }
            }
        }
        if !snapshot.selection.is_empty() {
            *self = Self::Nothing;
        }
    }

    pub fn is_deleted_by(&self, spec: &CommandSpec) -> bool {
        let own = match self {
            Self::Nothing => return false,
            Self::Joint(_) => "joint.delete",
            Self::Roof(_) => "roof.delete",
            Self::Aids(_) => "aid.delete",
        };
        spec.id == "edit.delete" || spec.id == own
    }

    /// What a command that deletes does to it. Empty if the command has to ask as usual.
    pub fn deleted_by(&self, spec: &CommandSpec) -> Vec<Request> {
        let request = |id: &'static str, params: Value| Request { id, params };
        if !self.is_deleted_by(spec) {
            return Vec::new();
        }
        match self {
            Self::Joint(joint) => {
                vec![request("joint.delete", json!({ "joint": joint }))]
            }
            Self::Roof(roof) => {
                vec![request("roof.delete", json!({ "roof": roof }))]
            }
            Self::Aids(aids) => {
                let aids = aids.iter();
                aids.map(|aid| request("aid.delete", json!({ "aid": aid })))
                    .collect()
            }
            Self::Nothing => Vec::new(),
        }
    }
}

pub(crate) fn aid_icon(aid: &AidView) -> Icon {
    match aid.kind {
        "line" => Icon::AidLine,
        "point" => Icon::AidPoint,
        "rectangle" => Icon::AidRectangle,
        "dimension" => Icon::AidDimension,
        _ => Icon::AidGrid,
    }
}

pub(crate) fn aid_name(aid: &AidView) -> Text {
    match aid.kind {
        "dimension" => texts::DIMENSION,
        "line" if aid.endless => texts::ENDLESS_LINE,
        "line" => texts::AID_LINE,
        "point" => texts::AID_POINT,
        "rectangle" => texts::AID_RECTANGLE,
        _ => texts::AID_GRID,
    }
}

/// Its measures, or the place of a point.
pub(crate) fn aid_measures(aid: &AidView, language: Language) -> String {
    let number = |value| format::decimal(value, 1, language);
    let length = |from: usize, to: usize| {
        let (from, to) = (aid.points.get(from), aid.points.get(to));
        let ends = from.zip(to).into_iter();
        let squares = ends.flat_map(|(from, to)| from.iter().zip(to));
        let sum: f64 = squares.map(|(a, b)| (a - b).powi(2)).sum();
        number(sum.sqrt())
    };
    match aid.kind {
        "line" if aid.endless => String::new(),
        "line" => format!("{} mm", length(0, 1)),
        "dimension" => format!("{} mm", length(0, aid.points.len().saturating_sub(1))),
        "rectangle" => format!("{} × {} mm", length(0, 1), length(1, 2)),
        "point" => {
            let place = aid.points.first().map(|point| point.map(number));
            place.map_or_else(String::new, |place| place.join("; "))
        }
        _ => aid.labels.join(" "),
    }
}

/// What the properties say about chosen aids. Returns true if they are to be deleted.
pub(crate) fn aid_facts(
    ui: &mut Ui,
    aids: &[&AidView],
    snapshot: &Snapshot,
    fact: impl Fn(&mut Ui, &str, &str),
    theme: &Theme,
    language: Language,
) -> bool {
    for aid in aids.iter().take(MOST_FACTS) {
        let name = format!("{} {}", aid_name(aid).get(language), aid.id);
        fact(ui, &name, &aid_measures(aid, language));
    }
    ui.add_space(space::M);
    delete_button(ui, snapshot, theme, language)
}

/// A button that does what the key does as well.
pub(crate) fn delete_button(
    ui: &mut Ui,
    snapshot: &Snapshot,
    theme: &Theme,
    language: Language,
) -> bool {
    let clicked = ui.horizontal(|ui| {
        ui.add_space(space::L);
        let delete = snapshot.spec("edit.delete");
        let keys = delete.and_then(|spec| snapshot.shortcut(spec, language));
        let label = texts::DELETE.get(language);
        widgets::text_button(ui, theme, label, keys.as_deref(), false).clicked()
    });
    clicked.inner
}

/// More lines than this say nothing any more.
const MOST_FACTS: usize = 12;
