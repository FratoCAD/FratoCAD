//! Boards by the metre: which panels of the drawing are bought in lengths like timbers, and what each of the two cutting
//! plans does not contain. Specification: `docs/specs/lists.md`, section 3.

use std::collections::{BTreeMap, HashMap};

use frato_command::{CommandError, Language, Message, plural};
use frato_geom::POINT_TOLERANCE;
use frato_lists::{ListItem, Section};
use frato_materials::Filling;
use frato_timber::ElementId;
use frato_wall::{LayerRole, PanelRules, boards_stand};
use serde_json::{Value, json};

use crate::boards::{counted, few, named};
use crate::doc::Doc;
use crate::layer_slots::Slot;
use crate::recipe::Recipe;
use crate::session::Session;

/// A single part is a board up to this width, if it is so many times as long as wide.
const WIDEST: f64 = 300.0;
const LEAST_LONG: f64 = 4.0;
/// Less than this is no difference in width.
const ALIKE: f64 = 0.05;

/// How the boards of a layer lie.
#[derive(Debug, Clone, Copy)]
struct Laid {
    /// The width they are bought in.
    width: f64,
    /// Whether they run across the length of the part.
    stands: bool,
}

/// So many panels of a material that are in neither plan.
pub(crate) struct Neither {
    material: String,
    count: usize,
    is_wood: bool,
}

/// The parts of a cutting plan by the plan that has them.
pub(crate) struct Sorted {
    /// Timbers, and boards by the metre.
    pub bars: Vec<ListItem>,
    /// Panels that are cut from whole boards.
    pub sheets: Vec<ListItem>,
    /// Panels of materials that have no sizes of boards, by material: they are in neither plan. Of wood they are too wide or
    /// too short for a board by the metre.
    pub neither: Vec<Neither>,
    /// Parts whose name keeps them out of the cutting plans.
    pub kept_out: usize,
    pub omitted: Option<Message>,
}

impl Sorted {
    /// The timbers and the boards by the metre.
    fn in_bars(&self) -> [usize; 2] {
        let boards = self.bars.iter().filter(|item| item.board.is_some()).count();
        [self.bars.len() - boards, boards]
    }

    pub fn neither_value(&self) -> Vec<Value> {
        let all = self.neither.iter();
        all.map(|own| json!({"material": own.material, "count": own.count}))
            .collect()
    }

    /// What the plan for bars does not contain.
    pub fn not_in_bars(&self) -> Value {
        json!({"panels": self.sheets.len(), "neither": self.neither_value(), "kept_out": self.kept_out})
    }

    /// What the plan for boards does not contain.
    pub fn not_in_boards(&self) -> Value {
        let [timbers, boards] = self.in_bars();
        json!({"timbers": timbers, "boards": boards, "kept_out": self.kept_out})
    }
}

/// The layers of boards in the drawing, by the parts in them.
fn laid_boards(doc: &Doc) -> HashMap<ElementId, Laid> {
    let mut all = HashMap::new();
    for construction in doc.constructions.iter() {
        let recipe = &construction.recipe;
        let mut laid = HashMap::new();
        for (unit, slot, layers) in recipe.build_ups() {
            for (index, layer) in layers.iter().enumerate() {
                if layer.role != LayerRole::Boards {
                    continue;
                }
                let is_wall = matches!(slot, Slot::Wall | Slot::Dormer(_));
                let width = match recipe {
                    Recipe::Roof(plan) if !is_wall => plan.layers.boards.width,
                    _ => PanelRules::boards().sheet_width,
                };
                let stands = is_wall && boards_stand(layers, index);
                laid.insert((unit, slot, index), Laid { width, stands });
            }
        }
        if laid.is_empty() {
            continue;
        }
        for (key, element) in construction.part_keys() {
            let at = recipe.layer_at(key);
            if let Some(own) = at.and_then(|at| laid.get(&(at.unit, at.slot, at.index))) {
                all.insert(element, *own);
            }
        }
    }
    all
}

/// Marks a panel as a board by the metre, if it is one, and turns it so that its length is that of the board.
fn mark(item: &mut ListItem, laid: Option<&Laid>) {
    let Section::Panel { thickness, width } = item.part.section else {
        return;
    };
    let length = item.part.length;
    let (long, short) = (length.max(width), length.min(width));
    let (board, stands) = match laid {
        // Wider than its layer has them only the long side can be; of a short piece the layer says how it lies.
        Some(laid) if long <= laid.width + ALIKE => (laid.width, laid.stands),
        Some(laid) => (laid.width.max(short), width > length),
        None => {
            // One with slanting ends is sawn from the rectangle around it.
            // Projecting turned corners can put either dimension just across the limit.
            if short > WIDEST + POINT_TOLERANCE || long + POINT_TOLERANCE < LEAST_LONG * short {
                return;
            }
            (short, width > length)
        }
    };
    let own = if stands { length } else { width };
    if stands {
        item.part.length = width;
        item.part.section = Section::Panel {
            thickness,
            width: length,
        };
    }
    // What is a hair wider is that board.
    item.board = Some(if own > board - ALIKE { own } else { board });
}

impl Session {
    /// Marks the panels that are boards by the metre: those in a layer of boards, and single ones that look like one. Both
    /// only of wood that does not come in whole boards.
    pub(crate) fn mark_boards(&self, items: &mut [ListItem]) -> Result<(), CommandError> {
        let laid = laid_boards(self.history.state());
        let mut in_lengths: HashMap<String, bool> = HashMap::new();
        for item in items.iter_mut().filter(|item| !item.is_bar()) {
            let material = item.part.material.trim();
            let is_in_lengths = match in_lengths.get(material) {
                Some(known) => *known,
                None => {
                    let is_wood = self.materials.look(material).filling == Filling::Timber;
                    let own = is_wood && !self.has_sizes(material)?;
                    in_lengths.insert(material.to_owned(), own);
                    own
                }
            };
            if is_in_lengths {
                mark(item, laid.get(&ElementId(item.part.id)));
            }
        }
        Ok(())
    }

    /// Says for each part which of the two cutting plans has it.
    pub(crate) fn sorted_out(
        &self,
        (items, kept_out, omitted): (Vec<ListItem>, usize, Option<Message>),
    ) -> Result<Sorted, CommandError> {
        let (bars, panels): (Vec<_>, Vec<_>) = items.into_iter().partition(ListItem::is_bar);
        let mut in_sizes: HashMap<String, bool> = HashMap::new();
        let mut neither: BTreeMap<String, usize> = BTreeMap::new();
        let mut sheets = Vec::new();
        for item in panels {
            let material = item.part.material.trim();
            let has_sizes = match in_sizes.get(material) {
                Some(known) => *known,
                None => {
                    let own = self.has_sizes(material)?;
                    in_sizes.insert(material.to_owned(), own);
                    own
                }
            };
            if has_sizes {
                sheets.push(item);
            } else {
                *neither.entry(material.to_owned()).or_default() += 1;
            }
        }
        Ok(Sorted {
            bars,
            sheets,
            neither: (neither.into_iter())
                .map(|(material, count)| Neither {
                    is_wood: self.materials.look(&material).filling == Filling::Timber,
                    material,
                    count,
                })
                .collect(),
            kept_out,
            omitted,
        })
    }

    /// One line that names everything a plan leaves out and where it is.
    pub(crate) fn note_on_left_out(&self, sorted: &Sorted, of_boards: bool) -> Option<Message> {
        let [timbers, boards] = sorted.in_bars();
        let sheets = sorted.sheets.len();
        let kept_out = sorted.kept_out;
        let say = |language: Language| {
            let en = language == Language::English;
            let mut said: Vec<String> = Vec::new();
            if of_boards && timbers + boards > 0 {
                let mut own: Vec<String> = Vec::new();
                if timbers > 0 {
                    own.push(match en {
                        true => format!("{timbers} {}", plural(timbers, "timber", "timbers")),
                        false => format!("{timbers} {}", plural(timbers, "Holz", "Hölzer")),
                    });
                }
                if boards > 0 {
                    own.push(match en {
                        true => format!(
                            "{boards} {} by the metre",
                            plural(boards, "board", "boards")
                        ),
                        false => {
                            format!("{boards} {} in Längen", plural(boards, "Brett", "Bretter"))
                        }
                    });
                }
                said.push(match en {
                    true => format!("{} (cutting plan for bars)", own.join(" and ")),
                    false => format!("{} (im Zuschnittplan für Stangen)", own.join(" und ")),
                });
            }
            if !of_boards && sheets > 0 {
                said.push(match en {
                    true => format!(
                        "{sheets} {} (plan for whole boards)",
                        plural(sheets, "panel", "panels")
                    ),
                    false => format!(
                        "{sheets} {} (im Plattenzuschnitt)",
                        plural(sheets, "Platte", "Platten")
                    ),
                });
            }
            for is_wood in [false, true] {
                let own = sorted.neither.iter().filter(|own| own.is_wood == is_wood);
                let materials =
                    own.map(|own| (named(&own.material, &self.materials, language), own.count));
                let materials = counted(materials).into_iter();
                let materials = few(materials.map(|(own, count)| format!("{own} ({count})")));
                if materials.is_empty() {
                    continue;
                }
                said.push(match (is_wood, en) {
                    (false, true) => format!(
                        "panels in neither of the two plans, because their material has no sizes of boards: {materials}"
                    ),
                    (false, false) => format!(
                        "Platten in keinem der beiden Pläne, weil ihr Material keine Plattenformate hat: {materials}"
                    ),
                    (true, true) => format!(
                        "panels of wood in neither of the two plans, because they are wider than {WIDEST} mm or shorter than {LEAST_LONG} times their width and so no boards by the metre: {materials}"
                    ),
                    (true, false) => format!(
                        "Platten aus Holz in keinem der beiden Pläne, weil sie breiter als {WIDEST} mm oder kürzer als das {LEAST_LONG}-Fache ihrer Breite sind und damit keine Bretter in Längen: {materials}"
                    ),
                });
            }
            if kept_out > 0 {
                said.push(match en {
                    true => format!(
                        "{kept_out} {} whose name keeps {} out of the cutting plans",
                        plural(kept_out, "part", "parts"),
                        plural(kept_out, "it", "them")
                    ),
                    false => format!(
                        "{kept_out} {} Name den Zuschnitt ausschließt",
                        plural(kept_out, "Teil, dessen", "Teile, deren")
                    ),
                });
            }
            if let Some(note) = &sorted.omitted {
                let words = if en { &note.en } else { &note.de };
                said.push(words.trim_end_matches('.').to_owned());
            }
            let hint = match (sorted.neither.iter().all(|own| own.is_wood), en) {
                (true, _) => "",
                (false, true) => " Sizes can be entered in the row of the material.",
                (false, false) => " Formate lassen sich in der Materialliste eintragen.",
            };
            let start = if en {
                "Not in this plan"
            } else {
                "Nicht in diesem Plan"
            };
            (!said.is_empty()).then(|| format!("{start}: {}.{hint}", said.join("; ")))
        };
        Some(Message::new(
            say(Language::English)?,
            say(Language::German)?,
        ))
    }
}
