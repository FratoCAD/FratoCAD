//! Loose tongues ("Fremdfedern") between panels that lie side by side in one plane: a strip of its own in every seam, and
//! a linked notch for the grooves in both panels.

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, Text, plural,
};
use frato_geom::{DVec3, Frame};
use frato_timber::{Element, ElementId, JointId, JointParams, Kind, Model, Notch};
use serde_json::json;

use crate::braces::mm;
use crate::commands::{model_error, verified};
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::seams::{
    Lane, Seam, TOLERANCE, across_in, blocked, first_of, in_the_way, left_alone, seams_among,
};
use crate::session::Session;
use crate::specs::{ELEMENTS, choice, p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "joint.tongue" => session.joint_tongue(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

static POSITIONS: [Choice; 3] = [
    choice("middle", "In the middle", "In der Mitte"),
    choice("top", "At the upper side", "An der Oberseite"),
    choice("bottom", "At the underside", "An der Unterseite"),
];

/// What tongues are made of if nobody says it, as the delivered list of materials calls it.
const USUAL_MATERIAL: Text = t("Plywood", "Sperrholz");

static SPECS: &[CommandSpec] = &[spec(
    "joint.tongue",
    t("tongue", "fremdfeder"),
    t("Loose tongues", "Fremdfedern"),
    t(
        "Lays loose tongues into the seams between panels that lie side by side in one plane, and cuts the grooves for them into both panels. At a side a tongue becomes a cover strip. The grooves follow when a tongue moves or gets another section.",
        "Legt Fremdfedern in die Fugen zwischen Platten, die in einer Ebene nebeneinander liegen, und schneidet beiden Platten die Nuten dafür. An einer Seite wird die Feder zum Deckbrett. Die Nuten gehen mit, wenn eine Feder bewegt wird oder einen anderen Querschnitt bekommt.",
    ),
    CommandGroup::Joint,
    None,
    &[
        ELEMENTS,
        p(
            "width",
            "Width of the tongue, half in each panel",
            "Breite der Feder, halb in jeder Platte",
            ParamKind::Length,
            Fallback::Number(100.0),
        ),
        p(
            "thickness",
            "Thickness of the tongue",
            "Dicke der Feder",
            ParamKind::Length,
            Fallback::Number(20.0),
        ),
        p(
            "count",
            "Tongues in each seam, one or two",
            "Federn in jeder Fuge, eine oder zwei",
            ParamKind::Count,
            Fallback::Number(1.0),
        ),
        p(
            "position",
            "Position in the thickness",
            "Lage in der Dicke",
            ParamKind::Choice(&POSITIONS),
            Fallback::Text("middle"),
        ),
        p(
            "offset",
            "Distance from this side, of two tongues from either side",
            "Abstand von dieser Seite, bei zwei Federn von beiden",
            ParamKind::Length,
            Fallback::Optional,
        ),
        p(
            "clearance",
            "Clearance around the tongue",
            "Luft rings um die Feder",
            ParamKind::Length,
            Fallback::Number(0.0),
        ),
        p(
            "inset",
            "Distance from both ends of the seam",
            "Abstand von beiden Enden der Fuge",
            ParamKind::Length,
            Fallback::Number(0.0),
        ),
        p("name", "Name", "Name", ParamKind::Text, Fallback::Optional),
        p(
            "material",
            "Material",
            "Material",
            ParamKind::Text,
            Fallback::Optional,
        ),
    ],
)];

/// Where a tongue lies in the thickness of the panels.
#[derive(Clone, Copy)]
enum Position {
    Middle,
    Top(f64),
    Bottom(f64),
    /// Two of them, at this distance from either side or in the middle of either half.
    Two(Option<f64>),
}

#[derive(Clone, Copy)]
struct Options {
    width: f64,
    thickness: f64,
    position: Position,
    clearance: f64,
    inset: f64,
}

/// A tongue before it is a timber. The frame lies at its lower side.
#[derive(Clone, Copy)]
struct Strip {
    panels: [ElementId; 2],
    lane: Lane,
    /// What the panels keep beside the groove, if that is less than half of the thickness of the tongue.
    thin: Option<f64>,
}

impl Options {
    fn of(args: &Args) -> Result<Self, CommandError> {
        let offset = args.number("offset");
        let side = args.choice("position").unwrap_or("middle");
        let position = match (args.count("count"), side) {
            (Some(1), "top") => Position::Top(offset.unwrap_or(0.0)),
            (Some(1), "bottom") => Position::Bottom(offset.unwrap_or(0.0)),
            (Some(1), _) if offset.is_some() => {
                return Err(bad(
                    "offset",
                    "is measured from a side, name it with `position`",
                    "Der Abstand gilt von einer Seite aus, die „position“ nennt",
                ));
            }
            (Some(1), _) => Position::Middle,
            (Some(2), "middle") => Position::Two(offset),
            (Some(2), _) => {
                return Err(bad(
                    "position",
                    "two tongues lie at the same distance from either side, give `offset`",
                    "Zwei Federn liegen gleich weit von beiden Seiten, dafür gibt es „offset“",
                ));
            }
            _ => {
                return Err(bad(
                    "count",
                    "one or two tongues lie in a seam",
                    "In einer Fuge liegen eine oder zwei Federn",
                ));
            }
        };
        Ok(Self {
            width: need(args.number("width"), "width")?,
            thickness: need(args.number("thickness"), "thickness")?,
            position,
            clearance: need(args.number("clearance"), "clearance")?,
            inset: need(args.number("inset"), "inset")?,
        })
    }

    /// The lower sides of the tongues between two levels, or why they have no room. `is_turned` if the upper level is the
    /// lower one in the world.
    fn levels(&self, low: f64, high: f64, is_turned: bool) -> Result<Vec<f64>, Message> {
        let height = high - low;
        let at_top = |offset: f64| high - offset - self.thickness;
        let at_bottom = |offset: f64| low + offset;
        let levels = match self.position {
            Position::Middle => vec![low + (height - self.thickness) / 2.0],
            Position::Top(offset) if is_turned => vec![at_bottom(offset)],
            Position::Bottom(offset) if is_turned => vec![at_top(offset)],
            Position::Top(offset) => vec![at_top(offset)],
            Position::Bottom(offset) => vec![at_bottom(offset)],
            Position::Two(offset) => {
                let offset = offset.unwrap_or(height / 4.0 - self.thickness / 2.0);
                vec![at_bottom(offset), at_top(offset)]
            }
        };
        let is_in =
            |level: &f64| *level >= low - TOLERANCE && level + self.thickness <= high + TOLERANCE;
        if !levels.iter().all(is_in) {
            return Err(Message::new(
                format!("the panels have only {height:.1} mm of thickness in common for it"),
                format!("die Platten haben dafür nur {height:.1} mm Dicke gemeinsam"),
            ));
        }
        let has_wood = |level: &f64| {
            let sides = self.beside(low, high, *level);
            sides.iter().any(|side| *side > TOLERANCE)
        };
        if !levels.iter().all(has_wood) {
            return Err(Message::new(
                format!(
                    "the groove would be as deep as the panels are thick, {} mm, and saw a strip off each of them. Half of the thickness of the tongue is a good measure for the wood above and below it",
                    mm(height, Language::English)
                ),
                format!(
                    "die Nut ginge durch die ganze Dicke der Platten von {} mm und sägte von jeder einen Streifen ab. Über und unter der Feder soll etwa ihre halbe Dicke an Holz stehen bleiben",
                    mm(height, Language::German)
                ),
            ));
        }
        if let [first, second] = levels.as_slice()
            && second - first < self.thickness + 2.0 * self.clearance + TOLERANCE
        {
            return Err(Message::new(
                "the two grooves would run into each other",
                "die beiden Nuten gingen ineinander über",
            ));
        }
        Ok(levels)
    }

    /// What two panels keep below and above the groove of a tongue at this level.
    fn beside(&self, low: f64, high: f64, level: f64) -> [f64; 2] {
        [
            level - self.clearance - low,
            high - level - self.thickness - self.clearance,
        ]
    }

    /// What is left at the side with less, if that is too little. A strip even with a side was meant to have none there.
    fn thin(&self, seam: &Seam, level: f64) -> Option<f64> {
        let sides = self.beside(seam.low, seam.high, level);
        let sides = sides.into_iter().filter(|side| *side > TOLERANCE);
        let least = sides.fold(f64::INFINITY, f64::min);
        (least < self.thickness / 2.0 - TOLERANCE).then_some(least)
    }

    /// The tongues of one seam.
    fn strips(&self, model: &Model, seam: &Seam) -> Result<Vec<Strip>, Message> {
        let groove = self.width / 2.0 + self.clearance - seam.half_gap;
        if groove < TOLERANCE {
            return Err(Message::new(
                "the tongue is no wider than the gap between the panels",
                "die Feder ist nicht breiter als die Fuge zwischen den Platten",
            ));
        }
        if groove > seam.room - TOLERANCE {
            return Err(Message::new(
                "the groove would go right through one of the panels",
                "die Nut ginge ganz durch eine der Platten",
            ));
        }
        if seam.length - 2.0 * self.inset < self.width {
            return Err(Message::new(
                "the seam is shorter than the tongue is wide",
                "die Fuge ist kürzer, als die Feder breit ist",
            ));
        }
        let [first, _] = seam.panels;
        let Some(plane) = model.element(first).map(|element| element.frame) else {
            return Ok(Vec::new());
        };
        let is_turned = plane.z().z < -TOLERANCE;
        let along = plane.vector_to_world(seam.along.extend(0.0));
        let levels = self.levels(seam.low, seam.high, is_turned)?;
        let strips = levels.into_iter().filter_map(|level| {
            let origin = plane.point_to_world(seam.from.extend(level));
            let frame = Frame::new(origin, along, plane.z().cross(along)).ok()?;
            Some(Strip {
                panels: seam.panels,
                lane: Lane {
                    frame,
                    from: self.inset,
                    to: seam.length - self.inset,
                    across: (-self.width / 2.0, self.width / 2.0),
                    levels: (0.0, self.thickness),
                },
                thin: self.thin(seam, level),
            })
        });
        Ok(strips.collect())
    }
}

/// The joint by which both panels have a groove for a timber that lies in the middle of this one already.
fn is_there(model: &Model, strip: &Strip, tongue: &Element) -> Option<JointId> {
    let middle = |element: &Element| match &element.kind {
        Kind::Beam { section, length } => Some(element.frame.point_to_world(DVec3::new(
            length / 2.0,
            section.width() / 2.0,
            section.height() / 2.0,
        ))),
        Kind::Panel { .. } | Kind::Body(_) => None,
    };
    let own = middle(tongue);
    let mut notches = model.joints().filter_map(|joint| match &joint.params {
        JointParams::Notch(notch) => Some((joint.id, notch)),
        _ => None,
    });
    let found = notches.find(|(_, notch)| {
        let mut guests = notch.guests.iter().filter_map(|id| model.element(*id));
        strip.panels.iter().all(|id| notch.hosts.contains(id))
            && guests.any(|guest| {
                let there = middle(guest).zip(own);
                there.is_some_and(|(there, own)| there.distance(own) < 1.0)
            })
    });
    found.map(|(id, _)| id)
}

/// What helps where another timber lies in the seam.
fn beside() -> Message {
    Message::new(
        "Another `position` or `offset` can lead past it, or release that one first",
        "Eine andere „position“ oder ein anderer „offset“ kann daran vorbeiführen, oder löse sie vorher",
    )
}

impl Session {
    fn joint_tongue(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let mut ids = need(args.elements("elements"), "elements")?.to_vec();
        ids.sort();
        ids.dedup();
        let options = Options::of(args)?;
        let usual = t("Loose tongue", "Fremdfeder").get(self.present_language());
        let name = args.text("name").unwrap_or(usual).to_owned();
        let given = args.text("material").map(str::trim);
        let given = given.filter(|text| !text.is_empty()).map(str::to_owned);
        let is_usual = given.is_none();
        let usual = USUAL_MATERIAL.get(self.present_language());
        let material = given.unwrap_or_else(|| usual.to_owned());
        self.edit(
            Message::new("Loose tongues", "Fremdfedern einlegen"),
            None,
            move |doc, outcome| {
                let model = &mut doc.model;
                let is_panel = |id: &ElementId| {
                    let element = model.element(*id);
                    element.is_some_and(|element| matches!(element.kind, Kind::Panel { .. }))
                };
                ids.retain(is_panel);
                let what = Message::new("No tongue", "Keine Feder");
                let (found, mut left) = seams_among(model, &ids, &what)?;
                let before = model.clone();
                let mut strips: Vec<Strip> = Vec::new();
                for seam in &found {
                    match options.strips(model, seam) {
                        Ok(own) => {
                            let across = across_in(&before, seam.panels);
                            for mut strip in own {
                                for other in &across {
                                    strip.lane.end_before(other, options.clearance);
                                }
                                for other in &strips {
                                    strip.lane.end_before(&other.lane, options.clearance);
                                }
                                strips.push(strip);
                            }
                        }
                        Err(why) => left.push(left_alone(model, seam.panels, &what, &why)),
                    }
                }
                let (mut made, mut joints) = (Vec::new(), Vec::new());
                let mut thinnest = f64::INFINITY;
                for strip in &strips {
                    if strip.lane.to - strip.lane.from < options.width {
                        let why = Message::new(
                            "between the other tongues there is no room for one",
                            "zwischen den anderen Federn ist kein Platz für eine",
                        );
                        left.push(left_alone(model, strip.panels, &what, &why));
                        continue;
                    }
                    let mut tongue = strip.lane.body()?;
                    let there = is_there(&before, strip, &tongue).map(|joint| {
                        Message::new(
                            format!("there is one already, joint {joint}"),
                            format!("dort liegt schon eine, Verbindung {joint}"),
                        )
                    });
                    let clearance = options.clearance;
                    let there = there.or_else(|| {
                        let there = in_the_way(&before, strip.panels, &tongue, clearance);
                        (!there.is_empty()).then(|| blocked(&there, &beside()))
                    });
                    if let Some(why) = there {
                        left.push(left_alone(model, strip.panels, &what, &why));
                        continue;
                    }
                    tongue.attributes.name.clone_from(&name);
                    tongue.attributes.material.clone_from(&material);
                    let id = model.add_element(tongue).map_err(model_error)?;
                    let notch = Notch {
                        hosts: strip.panels.to_vec(),
                        guests: vec![id],
                        clearance: options.clearance,
                    };
                    let notch = verified(model, JointParams::Notch(notch))?;
                    joints.push(model.add_joint(notch).map_err(model_error)?.0);
                    made.push(id.0);
                    thinnest = thinnest.min(strip.thin.unwrap_or(f64::INFINITY));
                }
                if made.is_empty() {
                    let why = first_of(&left);
                    return Err(CommandError::Refused(why.unwrap_or_else(|| {
                        Message::new(
                            "There is no room for a tongue.",
                            "Für eine Feder ist kein Platz.",
                        )
                    })));
                }
                let count = made.len();
                outcome.notes.push(Message::new(
                    format!(
                        "{count} {} made",
                        plural(count, "loose tongue", "loose tongues")
                    ),
                    format!(
                        "{count} {} eingelegt",
                        plural(count, "Fremdfeder", "Fremdfedern")
                    ),
                ));
                if thinnest.is_finite() {
                    let half = options.thickness / 2.0;
                    outcome.notes.push(Message::new(
                        format!(
                            "Only {} mm of the panels are left beside the groove. Half of the thickness of the tongue would be {} mm.",
                            mm(thinnest, Language::English),
                            mm(half, Language::English)
                        ),
                        format!(
                            "Neben der Nut bleiben von den Platten nur {} mm. Die halbe Dicke der Feder wären {} mm.",
                            mm(thinnest, Language::German),
                            mm(half, Language::German)
                        ),
                    ));
                }
                if is_usual {
                    outcome.notes.push(Message::new(
                        format!("Material: {material}, as none was given. `material=` names another one."),
                        format!("Material: {material}, weil keins angegeben war. „material=“ nennt ein anderes."),
                    ));
                }
                outcome.notes.extend(left);
                outcome.value = json!({ "elements": made, "joints": joints });
                Ok(())
            },
        )
    }
}
