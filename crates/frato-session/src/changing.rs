//! Commands that change parts after they were joined: other measures (`modify.section`).

use std::collections::BTreeSet;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
    ParamSpec, plural,
};
use frato_geom::{DVec2, DVec3, Frame};
use frato_timber::{Element, ElementId, Kind, Model, ModelError, Section};

use crate::commands::{model_error, nothing_selected, refused};
use crate::doc::Doc;
use crate::fit::{Fit, names, say_neighbours};
use crate::heads::follow_measures;
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::session::Session;
use crate::specs::{ELEMENTS, choice, p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "modify.section" => session.modify_section(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, selection| {
        if selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        session.need_elements()
    },
};

pub(crate) static KEEP: [Choice; 9] = [
    choice("axis", "Axis", "Achse"),
    choice("top", "Top", "Oben"),
    choice("bottom", "Bottom", "Unten"),
    choice("left", "Left", "Links"),
    choice("right", "Right", "Rechts"),
    choice("top_left", "Top left", "Oben links"),
    choice("top_right", "Top right", "Oben rechts"),
    choice("bottom_left", "Bottom left", "Unten links"),
    choice("bottom_right", "Bottom right", "Unten rechts"),
];

const fn size(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Length, Fallback::Optional)
}

static SPECS: &[CommandSpec] = &[spec(
    "modify.section",
    t("resize", "querschnitt"),
    t("Change section", "Querschnitt ändern"),
    t(
        "Gives timbers and panels another width, height, diameter or thickness. The axis stays where it is, or a side or an edge: top and bottom as they lie, left and right as seen from the start of the timber; on a post, top is its height side. A panel gets thicker away from the face it was drawn on. Joints are worked out anew, and the notes name what no longer fits.",
        "Gibt Hölzern und Platten eine andere Breite, Höhe, Dicke oder einen anderen Durchmesser. Die Achse bleibt, wo sie ist, oder eine Seite oder Kante: oben und unten, wie sie liegen, links und rechts vom Anfang des Holzes aus gesehen; beim Pfosten ist oben seine Höhenseite. Eine Platte wächst von der Fläche weg, auf der sie gezeichnet ist. Die Verbindungen werden neu berechnet, und die Hinweise nennen, was nicht mehr passt.",
    ),
    CommandGroup::Modify,
    None,
    &[
        ELEMENTS,
        size("width", "Width", "Breite"),
        size("height", "Height", "Höhe"),
        size(
            "diameter",
            "Diameter (round timbers)",
            "Durchmesser (Rundhölzer)",
        ),
        size("thickness", "Thickness (panels)", "Dicke (Platten)"),
        p(
            "keep",
            "Stays (axis, side or edge)",
            "Bleibt (Achse, Seite oder Kante)",
            ParamKind::Choice(&KEEP),
            Fallback::Text("axis"),
        ),
        p(
            "at",
            "Point (the side towards it stays)",
            "Punkt (die Seite zu ihm hin bleibt)",
            ParamKind::Point,
            Fallback::Optional,
        ),
    ],
)];

/// New measures; each counts for the elements that have it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Measures {
    width: Option<f64>,
    height: Option<f64>,
    diameter: Option<f64>,
    thickness: Option<f64>,
}

/// What stays where it is while the measures change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Keep {
    Named(&'static str),
    /// The side or the edge that looks towards this point.
    Towards(DVec3),
    /// The same for a place without a height, which says nothing about top and bottom.
    Beside(DVec2),
    /// These shares of the width and the height.
    Shares(f64, f64),
}

impl Measures {
    fn of(args: &Args) -> Self {
        Self {
            width: args.number("width"),
            height: args.number("height"),
            diameter: args.number("diameter"),
            thickness: args.number("thickness"),
        }
    }

    /// The names of what is given.
    fn given(&self) -> Vec<&'static str> {
        let all = [
            ("width", self.width),
            ("height", self.height),
            ("diameter", self.diameter),
            ("thickness", self.thickness),
        ];
        let given = all.into_iter().filter(|(_, value)| value.is_some());
        given.map(|(name, _)| name).collect()
    }

    /// The section of an element, or the thickness of a panel. None for a shape from another program.
    pub fn section_of(kind: &Kind) -> Option<Self> {
        let nothing = Self {
            width: None,
            height: None,
            diameter: None,
            thickness: None,
        };
        match kind {
            Kind::Beam { section, .. } => Some(match *section {
                Section::Rect { width, height } => Self {
                    width: Some(width),
                    height: Some(height),
                    ..nothing
                },
                Section::Round { diameter } => Self {
                    diameter: Some(diameter),
                    ..nothing
                },
            }),
            Kind::Panel { thickness, .. } => Some(Self {
                thickness: Some(*thickness),
                ..nothing
            }),
            Kind::Body(_) => None,
        }
    }

    /// The element with these measures, or `None` if it has none of them.
    pub fn applied(&self, kind: &Kind) -> Option<Kind> {
        match kind {
            Kind::Beam { section, length } => {
                let section = match *section {
                    Section::Rect { width, height } if self.width.or(self.height).is_some() => {
                        Section::Rect {
                            width: self.width.unwrap_or(width),
                            height: self.height.unwrap_or(height),
                        }
                    }
                    Section::Round { .. } => Section::Round {
                        diameter: self.diameter?,
                    },
                    Section::Rect { .. } => return None,
                };
                Some(Kind::Beam {
                    section,
                    length: *length,
                })
            }
            Kind::Panel { outline, .. } => Some(Kind::Panel {
                outline: outline.clone(),
                thickness: self.thickness?,
            }),
            Kind::Body(_) => None,
        }
    }

    /// Reads `140x140`, `ø160` or `22`: width and height of squared timbers, the diameter of round
    /// ones, the thickness of panels.
    pub fn read(text: &str) -> Option<Self> {
        let text = text.trim().to_lowercase().replace(',', ".");
        let (text, factor) = match text.strip_suffix("cm") {
            Some(rest) => (rest, 10.0),
            None => (text.strip_suffix("mm").unwrap_or(&text), 1.0),
        };
        let measure = |text: &str| {
            let value = text.trim().parse::<f64>().ok()? * factor;
            let fine = value.is_finite() && value > 0.0 && value <= frato_timber::MAX_DIMENSION;
            fine.then_some(value)
        };
        let round = ["ø", "⌀", "d"]
            .iter()
            .find_map(|sign| text.trim().strip_prefix(sign));
        if let Some(diameter) = round {
            return Some(Self {
                diameter: Some(measure(diameter)?),
                ..Self::default()
            });
        }
        let mut values = text.split(['x', '×', '*', '/']).map(measure);
        match (values.next()?, values.next(), values.next()) {
            (Some(one), None, None) => Some(Self {
                diameter: Some(one),
                thickness: Some(one),
                ..Self::default()
            }),
            (Some(width), Some(Some(height)), None) => Some(Self {
                width: Some(width),
                height: Some(height),
                ..Self::default()
            }),
            _ => None,
        }
    }
}

impl Keep {
    /// For the width and the height, or for the thickness of a panel in the second place: 0 for the
    /// side at 0, 1 for the side at the full measure, 0.5 for the middle. The axis of a panel is the face it was
    /// drawn on: what lies on that keeps its place.
    pub(crate) fn shares(self, element: &Element) -> (f64, f64) {
        let middle = (0.5, 0.5);
        let is_panel = matches!(element.kind, Kind::Panel { .. });
        let (width, height) = match &element.kind {
            Kind::Panel { thickness, .. } => (0.0, *thickness),
            Kind::Beam { .. } | Kind::Body(_) => element
                .section()
                .map_or((0.0, 0.0), |s| (s.width(), s.height())),
        };
        let share = |sign: f64| if sign > 0.0 { 1.0 } else { 0.0 };
        match self {
            Self::Shares(width, height) => (width, height),
            Self::Named("axis") if is_panel => (0.5, 0.0),
            Self::Named(name) => {
                // The side that looks up most clearly; if none does, the one in the direction of the height.
                let sides = [DVec3::Z, DVec3::NEG_Z, DVec3::Y, DVec3::NEG_Y];
                let count = if is_panel { 2 } else { 4 };
                let rise = |side: &DVec3| element.frame.vector_to_world(*side).z;
                let sides = sides.into_iter().take(count);
                let sides = sides.filter(|side| rise(side) > 0.1);
                let up = sides.reduce(|a, b| if rise(&b) > rise(&a) + 1e-9 { b } else { a });
                let up = up.unwrap_or(DVec3::Z);
                let left = up.cross(DVec3::X);
                let mut towards = DVec3::ZERO;
                for part in name.split('_') {
                    towards += match part {
                        "top" => up,
                        "bottom" => -up,
                        "left" => left,
                        "right" => -left,
                        _ => DVec3::ZERO,
                    };
                }
                let pick = |along: f64| if along == 0.0 { 0.5 } else { share(along) };
                (pick(towards.y), pick(towards.z))
            }
            Self::Beside(place) => {
                let middle = DVec2::new(width, height) / 2.0;
                Self::Towards(at_height_of(&element.frame, middle, place)).shares(element)
            }
            Self::Towards(point) => {
                let local = element.frame.point_to_local(point);
                let from = |at: f64, size: f64| {
                    if size > 0.0 {
                        (at - size / 2.0) / (size / 2.0)
                    } else {
                        0.0
                    }
                };
                let (y, z) = (from(local.y, width), from(local.z, height));
                let most = y.abs().max(z.abs());
                // Near the axis no side is meant, and in the direction of an edge both of its sides are.
                if most < 0.5 {
                    return middle;
                }
                let pick = |along: f64| {
                    if along.abs() >= 0.9 * most {
                        share(along)
                    } else {
                        0.5
                    }
                };
                (pick(y), pick(z))
            }
        }
    }
}

/// Gives the elements other measures and lets everything follow that depends on them. Notes say what
/// did not.
pub(crate) fn change_measures(
    doc: &mut Doc,
    ids: &[ElementId],
    measures: &Measures,
    keep: Keep,
    outcome: &mut Outcome,
) -> Result<(), CommandError> {
    let before = doc.model.clone();
    let mut without = Vec::new();
    let mut bodies = Vec::new();
    let mut changed = 0;
    for id in ids {
        let element = before
            .element(*id)
            .ok_or_else(|| model_error(ModelError::UnknownElement(*id)))?;
        let Some(kind) = measures.applied(&element.kind) else {
            let list = match element.kind {
                Kind::Body(_) => &mut bodies,
                _ => &mut without,
            };
            list.push(*id);
            continue;
        };
        if kind == element.kind {
            continue;
        }
        let next = element
            .resized(kind, keep.shares(element))
            .map_err(model_error)?;
        doc.model.replace_element(*id, next).map_err(model_error)?;
        changed += 1;
    }
    let left_out = left_out(&before, &bodies, &without);
    if bodies.len() + without.len() == ids.len()
        && let Some(why) = left_out.first()
    {
        return Err(CommandError::Refused(why.clone()));
    }
    outcome.notes.extend(left_out);
    if changed == 0 {
        outcome.notes.push(Message::new(
            "Nothing changed: these are their measures already.",
            "Nichts geändert: Das sind schon ihre Maße.",
        ));
        return Ok(());
    }
    follow(doc, &before, outcome)
}

/// Lets joints, fasteners and bores follow parts with another section, and says what did not.
pub(crate) fn follow(
    doc: &mut Doc,
    before: &Model,
    outcome: &mut Outcome,
) -> Result<(), CommandError> {
    doc.model.settle(before).map_err(model_error)?;
    doc.model.hold_wood(before).map_err(model_error)?;
    follow_measures(&mut doc.model, before)?;
    let (was, is) = (Fit::of(before), Fit::of_doc(doc));
    is.say_issues(&was, &doc.model, &mut outcome.notes);
    say_neighbours(before, &doc.model, &mut outcome.notes);
    is.say_measures(&was, &doc.model, &BTreeSet::new(), &mut outcome.notes);
    Ok(())
}

/// Why some of the elements keep their measures.
pub(crate) fn left_out(model: &Model, bodies: &[ElementId], without: &[ElementId]) -> Vec<Message> {
    let mut notes = Vec::new();
    let is_steel = |id: &ElementId| (model.element(*id)).is_some_and(|own| own.profile().is_some());
    let (steel, bodies): (Vec<ElementId>, Vec<ElementId>) =
        bodies.iter().partition(|id| is_steel(id));
    if !steel.is_empty() {
        let names = names(model, &steel);
        notes.push(Message::new(
            format!(
                "Width and height of steel beams follow from their profile, and these keep theirs: {names}. \"steelprofile\" gives them another one."
            ),
            format!(
                "Breite und Höhe von Stahlträgern folgen aus dem Profil, und diese behalten ihres: {names}. Ein anderes gibt „stahlprofil“."
            ),
        ));
    }
    if !bodies.is_empty() {
        let (n, names) = (bodies.len(), names(model, &bodies));
        notes.push(Message::new(
            format!(
                "The shape of {names} was made in another program; {} measures cannot be changed.",
                plural(n, "its", "their")
            ),
            format!(
                "Die Form von {names} stammt aus einem anderen Programm; {} Maße lassen sich nicht ändern.",
                plural(n, "seine", "ihre")
            ),
        ));
    }
    if !without.is_empty() {
        let names = names(model, without);
        notes.push(Message::new(
            format!(
                "These measures do not belong to {names}: squared timbers have width and height, round ones a diameter, panels a thickness."
            ),
            format!(
                "Diese Maße gehören nicht zu {names}: Kanthölzer haben Breite und Höhe, Rundhölzer einen Durchmesser, Platten eine Dicke."
            ),
        ));
    }
    notes
}

/// How far along its length a timber passes a place in plan. None if it stands plumb.
pub(crate) fn reach_in_plan(frame: &Frame, place: DVec2) -> Option<f64> {
    let way = frame.x().truncate();
    let is_plumb = way.length() < 1e-6;
    let from_start = place - frame.origin().truncate();
    (!is_plumb).then(|| from_start.dot(way) / way.length_squared())
}

/// A place without a height, as high as the part is there: at its axis, which goes through `middle` of the section.
pub(crate) fn at_height_of(frame: &Frame, middle: DVec2, place: DVec2) -> DVec3 {
    let start = frame.point_to_world(DVec3::new(0.0, middle.x, middle.y));
    let along = reach_in_plan(frame, place).unwrap_or_default();
    place.extend(start.z + frame.x().z * along)
}

impl Session {
    fn modify_section(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let measures = Measures::of(args);
        let given = measures.given();
        if given.is_empty() {
            return Err(refused(
                "Give the new width and height, or a diameter for round timbers, or a thickness for panels.",
                "Es fehlen die neue Breite und Höhe, oder für Rundhölzer der Durchmesser, oder für Platten die Dicke.",
            ));
        }
        let named = need(args.choice("keep"), "keep")?;
        let keep = match args.vector("at") {
            // A form sends the axis along, as that is what it starts with.
            Some(_) if named != "axis" => {
                return Err(bad(
                    "at",
                    "give either what stays, or a point towards it",
                    "Entweder sagen, was bleibt, oder einen Punkt auf dessen Seite geben",
                ));
            }
            Some(point) => args
                .in_plan("at")
                .map_or(Keep::Towards(point), Keep::Beside),
            None => Keep::Named(named),
        };
        // Typing in one field is one step.
        let sorted: BTreeSet<u64> = ids.iter().map(|id| id.0).collect();
        let key = format!("section:{sorted:?}:{}:{keep:?}", given.join(","));
        self.edit(
            Message::new("Change section", "Querschnitt ändern"),
            Some(key),
            move |doc, outcome| change_measures(doc, &ids, &measures, keep, outcome),
        )
    }
}
