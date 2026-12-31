//! Walls as a construction: what `frato-wall` works out becomes elements with the words a carpenter
//! uses, and walls that touch belong to one set. See `recipe.rs`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_command::{Language, Message, number, plural};
use frato_geom::{DVec2, DVec3, Frame};
use frato_timber::{
    Element, ElementId, End, Face, JointParams, ModelError, PlaneCut, Section, Trim,
};
use frato_wall::{
    Bevel, Doubt, DrawnNote, EdgeNote, LayerRole, Member, MemberEnd, MemberRole, Overlap, Side,
    Wall, WallId, WallOutput, WallSet, ends_in, overlaps,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::element_numbers::ElementNumbers;
use crate::elements::{BuiltElement, Densities, PieceOf};
use crate::foot_battens;
use crate::hang::{HandLift, is_sound};
use crate::one_level::{at_junction, is_one_level};
use crate::onward::Line;
use crate::railing_edge::short;
use crate::recipe::{
    Built, BuiltJoint, BuiltPart, Motion, Numbers, Planned, Plans, Recipe, renumber,
};
use crate::roof_plan::{MAX_WORD, is_word};
use crate::screw_wants;
use crate::specs::t;
use crate::wall_layers;

/// The cosine of the steepest slope at which a stud is trimmed by the plate that lies on it. A steeper
/// cut runs far along the stud and is a plane of its own.
const STEEPEST: f64 = 0.26;
/// More places than this where walls meet in doubt are only counted.
const MOST_DOUBTS: usize = 3;

/// A wall that ends at a roof. Its upper edge is worked out from that roof, see `gables.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Under {
    pub wall: u32,
    pub roof: u32,
    /// The studs end level at the height of the wall, and only the layers on them give way to the roof.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub level: bool,
}

// Keep both numbers across regrouping, copying and reopening. The compact
// [wall, floor] pair is automatic; keep earlier named links as manual so
// levelling a floor cannot discard a hand-set link from an older drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum UnderFloor {
    Automatic(u32, u32),
    Manual { wall: u32, floor: u32 },
}
use UnderFloor::{Automatic, Manual};

/// Walls that touch, with their openings and rules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct WallPlan {
    /// Of the names that parts get. They are data of the drawing, not of the window.
    #[serde(default)]
    pub language: Language,
    pub set: WallSet,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub under: Vec<Under>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub under_floor: Vec<UnderFloor>,
    /// Where slings go by hand.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lifts: Vec<HandLift>,
    /// What the drawing says of the weight of its materials.
    #[serde(default, skip_serializing_if = "Densities::is_empty")]
    pub densities: Densities,
}

/// The unit vector along the wall, in plan.
pub(crate) fn direction(wall: &Wall) -> DVec2 {
    (wall.end - wall.start).normalize_or(DVec2::X)
}

/// The unit vector from the base line into the wall, in plan.
pub(crate) fn inward(wall: &Wall) -> DVec2 {
    match wall.side {
        Side::Left => direction(wall).perp(),
        Side::Right => -direction(wall).perp(),
    }
}

fn message(error: &ModelError) -> Message {
    Message::from(error)
}

/// The names of the timbers: all upright ones are studs, whatever they stand beside.
fn member_name(role: MemberRole, language: Language) -> &'static str {
    let name = match role {
        MemberRole::BottomPlate => t("Bottom plate", "Schwelle"),
        MemberRole::TopPlate => t("Top plate", "Rähm"),
        MemberRole::Lintel => t("Lintel", "Sturz"),
        MemberRole::Packing => t("Packing", "Futterholz"),
        MemberRole::Sill => t("Sill", "Brüstungsriegel"),
        MemberRole::Blocking => t("Nogging", "Riegel"),
        MemberRole::BattenHorizontal => t("Batten", "Latte"),
        MemberRole::BattenVertical => t("Counter batten", "Konterlatte"),
        MemberRole::Post => t("Post", "Pfosten"),
        MemberRole::Stud
        | MemberRole::EndStud
        | MemberRole::CornerStud
        | MemberRole::JunctionStud
        | MemberRole::King
        | MemberRole::Jack
        | MemberRole::CrippleAbove
        | MemberRole::CrippleBelow
        | MemberRole::DrawnUpright => t("Stud", "Ständer"),
        MemberRole::Drawn => t("Timber", "Holz"),
    };
    name.get(language)
}

/// How the ends of a timber are cut that is not square there. `others` are all timbers by their keys.
fn cuts(
    element: ElementId,
    member: &Member,
    others: &HashMap<&str, (ElementId, &Member)>,
) -> Vec<BuiltJoint> {
    let mut out = Vec::with_capacity(member.cuts.len());
    for (index, cut) in member.cuts.iter().enumerate() {
        let (end, word) = match cut.end {
            MemberEnd::Start => (End::Start, "start"),
            MemberEnd::End => (End::End, "end"),
        };
        let normal = member.frame.vector_to_local(cut.plane.normal());
        let host = cut.plate.as_ref().filter(|_| {
            // Two planes at one end make a point, which no single face of a plate does.
            let at_end = member.cuts.iter().filter(|other| other.end == cut.end);
            at_end.count() == 1 && normal.x.abs() > STEEPEST
        });
        let params = match host.and_then(|key| others.get(key.as_str())) {
            Some((host, plate)) => JointParams::Trim(Trim {
                guest: element,
                guest_end: end,
                host: *host,
                // Its underside, or the upper one of a bottom plate.
                host_face: if (plate.frame.z().z > 0.0) == (cut.end == MemberEnd::End) {
                    Face::ZMin
                } else {
                    Face::ZMax
                },
            }),
            None => {
                let point = member.frame.point_to_local(cut.plane.origin());
                JointParams::PlaneCut(PlaneCut {
                    element,
                    point,
                    normal,
                    keep: point - normal * 100.0,
                })
            }
        };
        let earlier = member.cuts.iter().take(index);
        let again = match earlier.filter(|other| other.end == cut.end).count() {
            0 => String::new(),
            more => format!("+{}", more + 1),
        };
        out.push(BuiltJoint {
            key: format!("{}/cut/{word}{again}", member.key),
            params,
        });
    }
    out
}

/// A long edge is trimmed only where the actual blank straddles the floor.
/// This also handles a sheet split into several rows and a second top plate.
fn level_cuts(
    wall: &Wall,
    layer: usize,
    key: &str,
    frame: Frame,
    element: ElementId,
    corners: impl Iterator<Item = DVec3> + Clone,
) -> Vec<BuiltJoint> {
    let mut joints = Vec::new();
    if wall.cross.is_empty() {
        return joints;
    }
    let (bottom, drop) = wall.offsets(layer);
    for (top, word, rise) in [
        (true, "top", wall.cross.top),
        (false, "foot", wall.cross.foot),
    ] {
        let Some(rise) = rise else {
            continue;
        };
        let (lo, hi) = wall.across_layer(layer, top);
        if hi - lo <= 1.0
            && wall
                .layers
                .get(layer)
                .is_none_or(|l| l.role != LayerRole::Solid)
        {
            continue;
        }
        let line = if top {
            wall.line.first().copied().zip(wall.line.last().copied())
        } else {
            wall.foot
        };
        let Some((a, b)) = line.filter(|(a, b)| b.x > a.x) else {
            continue;
        };
        let gradient = direction(wall) * ((b.y - a.y) / (b.x - a.x)) + inward(wall) * rise;
        let z = wall.base + a.y + if top { -drop } else { bottom };
        let on = (wall.start + direction(wall) * a.x).extend(z);
        let normal = (-gradient).extend(1.0).normalize();
        let normal = frame.vector_to_local(if top { normal } else { -normal });
        let point = frame.point_to_local(on);
        let (min, max) = corners
            .clone()
            .map(|p| (p - point).dot(normal))
            .fold((f64::MAX, f64::MIN), |(min, max), d| {
                (min.min(d), max.max(d))
            });
        if min < -1e-6 && max > 1e-6 {
            joints.push(BuiltJoint {
                key: format!("{key}/level/{word}"),
                params: JointParams::PlaneCut(PlaneCut {
                    element,
                    point,
                    normal,
                    keep: point - normal * 100.0,
                }),
            });
        }
    }
    joints
}

/// The upright cuts of a part at corners that are not square.
fn bevels<'a>(
    element: ElementId,
    key: &'a str,
    frame: Frame,
    bevels: &'a [Bevel],
) -> impl Iterator<Item = BuiltJoint> + 'a {
    bevels.iter().map(move |bevel| {
        let word = if bevel.at_start { "start" } else { "end" };
        let point = frame.point_to_local(bevel.plane.origin());
        let normal = frame.vector_to_local(bevel.plane.normal());
        BuiltJoint {
            key: format!("{key}/bevel/{word}"),
            params: JointParams::PlaneCut(PlaneCut {
                element,
                point,
                normal,
                keep: point - normal * 100.0,
            }),
        }
    })
}

impl WallPlan {
    pub fn wall(&self, id: u32) -> Option<&Wall> {
        self.set.walls.iter().find(|wall| wall.id.0 == id)
    }

    /// The name the user gave the wall, or its number.
    pub fn wall_name(&self, id: u32, language: Language) -> String {
        match self.wall(id) {
            Some(wall) if !wall.name.is_empty() => wall.name.clone(),
            _ => format!("{} {id}", t("Wall", "Wand").get(language)),
        }
    }

    /// The name of a layer: its own, or what it is.
    fn layer_name(&self, wall: &Wall, index: usize) -> String {
        let Some(layer) = wall.layers.get(index) else {
            return String::new();
        };
        if !layer.name.is_empty() {
            return layer.name.clone();
        }
        let framing = wall
            .layers
            .iter()
            .position(|layer| layer.role == LayerRole::Framing);
        let name = match (layer.role, framing) {
            (LayerRole::Solid, _) => t("Solid course", "Massivschicht"),
            (LayerRole::Framing, _) => t("Framing", "Ständerwerk"),
            (LayerRole::Panel, Some(framing)) if index < framing => {
                t("Inner sheathing", "Beplankung innen")
            }
            (LayerRole::Panel, Some(_)) => t("Outer sheathing", "Beplankung außen"),
            (LayerRole::Panel, None) => t("Sheathing", "Beplankung"),
            (LayerRole::Boards, _) => t("Boarding", "Schalung"),
            (LayerRole::BattensHorizontal, _) => t("Battens", "Lattung"),
            (LayerRole::BattensVertical, _) => t("Counter battens", "Konterlattung"),
            (LayerRole::Membrane, _) => t("Layer", "Schicht"),
        };
        name.get(self.language).to_owned()
    }

    /// The name of the whole set, after its walls.
    pub fn title(&self) -> String {
        let first = self.set.walls.first();
        let first = first.map(|wall| self.wall_name(wall.id.0, self.language));
        let first = first.unwrap_or_default();
        match self.set.walls.len().saturating_sub(1) {
            0 => first,
            more => {
                let and = t("and", "und").get(self.language);
                let others = t("more", "weitere").get(self.language);
                format!("{first} {and} {more} {others}")
            }
        }
    }

    /// A file may hold anything.
    fn check(&self) -> Result<(), Message> {
        let mut linked = BTreeSet::new();
        let mut links = self.under.iter();
        if links.all(|link| self.wall(link.wall).is_some() && linked.insert(link.wall))
            && is_sound(&self.lifts, 2)
        {
            return Ok(());
        }
        Err(Message::new(
            "The values of the walls do not fit together.",
            "Die Werte der Wände passen nicht zusammen.",
        ))
    }

    pub(crate) fn worked_out(&self) -> Result<WallOutput, Message> {
        let built = frato_wall::build_with(&self.set, &|layer| self.densities.layer(layer));
        built.map_err(|error| Message::new(error.to_string(), error.german()))
    }

    pub fn build(&self) -> Result<Built, Message> {
        self.check()?;
        let mut layers = self.set.walls.iter().flat_map(|wall| &wall.layers);
        if !layers.all(|layer| is_word(&layer.fill)) {
            return Err(Message::new(
                format!(
                    "What is between the timbers of a layer may have up to {MAX_WORD} characters in one line."
                ),
                format!(
                    "Was zwischen den Hölzern einer Schicht ist, darf bis zu {MAX_WORD} Zeichen in einer Zeile haben."
                ),
            ));
        }
        let mut output = self.worked_out()?;
        // Along the wall, up, and across it: that a wall changes sides does not turn it upside down.
        let mut walls = HashMap::new();
        for wall in &self.set.walls {
            let origin = DVec3::new(wall.start.x, wall.start.y, wall.base);
            let along = direction(wall).extend(0.0);
            let anchor = Frame::new(origin, along, DVec3::Z)
                .map_err(|error| message(&ModelError::Geometry(error)))?;
            let layers: Vec<String> = (0..wall.layers.len())
                .map(|index| self.layer_name(wall, index))
                .collect();
            let name = self.wall_name(wall.id.0, self.language);
            walls.insert(wall.id, (anchor, name, layers));
        }
        let mut screws = screw_wants::wants(self, &output);
        let battens = foot_battens::parts(
            &self.set,
            &output,
            self.language,
            |wall| walls.get(&wall).map(|own| own.0),
            |wall, language| self.wall_name(wall.0, language),
        )?;
        foot_battens::make_room(&self.set, &battens.taken, &mut output)?;
        let elements = self.elements(&output);
        let mut notes = self.say_joints(&output);
        notes.extend(self.say_drawn(&output));
        notes.extend(self.say_edges(&output));
        notes.extend(battens.notes);
        let gable = t("gable", "Giebel").get(self.language);
        let part = |key: String, wall: (WallId, bool), layer: usize, mut element: Element| {
            let (wall, in_gable) = wall;
            let (anchor, group, layers) = walls.get(&wall)?;
            element.attributes.group = if in_gable {
                format!("{group} {gable}")
            } else {
                group.clone()
            };
            let layer = layers.get(layer).cloned().unwrap_or_default();
            if element.attributes.name.is_empty() {
                element.attributes.name.clone_from(&layer);
            }
            element.attributes.subgroup = layer;
            Some(BuiltPart {
                key,
                element,
                anchor: *anchor,
                hold: DVec2::ZERO,
                run: None,
            })
        };
        let mut parts = Vec::with_capacity(output.members.len() + output.panels.len());
        let mut joints = Vec::new();
        if output.members.iter().any(|member| !member.cuts.is_empty()) {
            // Every member becomes a part, in this order.
            let numbered = || (0..).map(ElementId).zip(&output.members);
            let by_key = numbered().map(|(id, member)| (member.key.as_str(), (id, member)));
            let by_key = by_key.collect();
            joints.extend(numbered().flat_map(|(id, member)| cuts(id, member, &by_key)));
        }
        // The sheets come after the members.
        let members = output.members.iter().map(|m| (&m.key, m.frame, &m.bevels));
        let sheets = output
            .panels
            .iter()
            .chain(&output.solids)
            .map(|p| (&p.key, p.frame, &p.bevels));
        let all = (0..).map(ElementId).zip(members.chain(sheets));
        joints.extend(all.flat_map(|(id, (key, frame, own))| bevels(id, key, frame, own)));
        let numbered = (0..)
            .map(ElementId)
            .skip(output.members.len() + output.panels.len());
        for (element, body) in numbered.zip(&output.solids) {
            for (i, head) in body.head.iter().enumerate() {
                let point = body.frame.point_to_local(head.origin());
                let normal = body.frame.vector_to_local(head.normal());
                let mut corners = body
                    .outline
                    .outer()
                    .iter()
                    .flat_map(|p| [p.extend(0.0), p.extend(body.thickness)]);
                if !corners.any(|p| (p - point).dot(normal) > 1e-6) {
                    continue;
                }
                joints.push(BuiltJoint {
                    key: if i == 0 {
                        format!("{}/head", body.key)
                    } else {
                        format!("{}/head-{i}", body.key)
                    },
                    params: JointParams::PlaneCut(PlaneCut {
                        element,
                        point,
                        normal,
                        keep: point - normal * 100.0,
                    }),
                });
            }
        }
        for (element, member) in (0..).map(ElementId).zip(&output.members) {
            if let Some(wall) = self
                .wall(member.wall.0)
                .filter(|wall| !wall.cross.is_empty())
            {
                let corners = (0..8).map(|bits| {
                    DVec3::new(
                        if bits & 1 == 0 { 0.0 } else { member.length },
                        if bits & 2 == 0 {
                            0.0
                        } else {
                            member.section.width
                        },
                        if bits & 4 == 0 {
                            0.0
                        } else {
                            member.section.height
                        },
                    )
                });
                joints.extend(level_cuts(
                    wall,
                    member.layer,
                    &member.key,
                    member.frame,
                    element,
                    corners,
                ));
            }
        }
        let first = output.members.len() as u64;
        for (element, panel) in (first..)
            .map(ElementId)
            .zip(output.panels.iter().chain(&output.solids))
        {
            if let Some(wall) = self
                .wall(panel.wall.0)
                .filter(|wall| !wall.cross.is_empty())
            {
                let corners = panel
                    .outline
                    .outer()
                    .iter()
                    .flat_map(|p| [p.extend(0.0), p.extend(panel.thickness)]);
                joints.extend(level_cuts(
                    wall,
                    panel.layer,
                    &panel.key,
                    panel.frame,
                    element,
                    corners,
                ));
            }
        }
        for member in output.members {
            let section = Section::Rect {
                width: member.section.width,
                height: member.section.height,
            };
            let mut element =
                Element::beam(member.frame, section, member.length).map_err(|e| message(&e))?;
            element.attributes.name = if member.name.is_empty() {
                member_name(member.role, self.language).to_owned()
            } else {
                member.name
            };
            element.attributes.material = member.material;
            let wall = (member.wall, member.in_gable);
            parts.extend(part(member.key, wall, member.layer, element));
        }
        for panel in output.panels.into_iter().chain(output.solids) {
            let mut element = Element::panel(panel.frame, panel.outline, panel.thickness)
                .map_err(|e| message(&e))?;
            element.is_solid = self
                .wall(panel.wall.0)
                .and_then(|wall| wall.layers.get(panel.layer))
                .is_some_and(|layer| layer.role == LayerRole::Solid);
            element.attributes.material = panel.material;
            element.attributes.name = panel.name;
            let wall = (panel.wall, panel.in_gable);
            parts.extend(part(panel.key, wall, panel.layer, element));
        }
        parts.extend(battens.parts);
        screws.extend(battens.screws);
        Ok(Built {
            parts,
            joints,
            notes,
            elements,
            screws,
            ..Built::default()
        })
    }

    /// What is to be said about edges of walls and sheets that have too little behind them.
    fn say_edges(&self, output: &frato_wall::WallOutput) -> Vec<Message> {
        let name = |wall: WallId, language| self.wall_name(wall.0, language);
        let notes = output.edge_notes.iter().map(|note| match *note {
            EdgeNote::NoTeeStud { wall, other } => Message::new(
                format!(
                    "{}: at one edge of {} there is no room for a stud behind it, so there is little wood to screw it to.",
                    name(wall, Language::English),
                    name(other, Language::English)
                ),
                format!(
                    "{}: Hinter einer Kante von {} ist kein Platz für einen Ständer, darum ist dort wenig Holz zum Verschrauben.",
                    name(wall, Language::German),
                    name(other, Language::German)
                ),
            ),
            EdgeNote::WideField { wall, width, .. } => Message::new(
                format!(
                    "{}: two battens lie {} mm apart, more than their spacing, and there is no room for one more. Take narrower battens or a wider spacing.",
                    name(wall, Language::English),
                    number(width, 0, Language::English)
                ),
                format!(
                    "{}: Zwei Latten liegen {} mm auseinander, weiter als ihr Abstand, und für eine weitere ist kein Platz. Nimm schmalere Latten oder einen größeren Abstand.",
                    name(wall, Language::German),
                    number(width, 0, Language::German)
                ),
            ),
            EdgeNote::Overhang { wall, at_start, by } => {
                let end = if at_start {
                    t("start", "Anfang")
                } else {
                    t("end", "Ende")
                };
                Message::new(
                    format!(
                        "{}: at its {} a sheet stands {} mm past the last timber, over a thick layer of the other wall. Put a batten there if it has to be held.",
                        name(wall, Language::English),
                        end.get(Language::English),
                        number(by, 0, Language::English)
                    ),
                    format!(
                        "{}: Am {} steht eine Platte {} mm über das letzte Holz hinaus, vor einer dicken Schicht der anderen Wand. Setze dort eine Leiste, wenn sie Halt braucht.",
                        name(wall, Language::German),
                        end.get(Language::German),
                        number(by, 0, Language::German)
                    ),
                )
            }
        });
        let mut notes: Vec<Message> = notes.collect();
        notes.dedup();
        notes
    }

    /// What is to be said about drawn details that are not here as they were drawn.
    fn say_drawn(&self, output: &frato_wall::WallOutput) -> Vec<Message> {
        let name = |wall: WallId, language| self.wall_name(wall.0, language);
        let notes = output.drawn_notes.iter().map(|note| match note {
            DrawnNote::Overlap {
                wall,
                opening,
                parts: [one, other],
            } => {
                let place = |language, word: &str| match opening {
                    Some(opening) => format!("{}, {word} {}", name(*wall, language), opening.0),
                    None => name(*wall, language),
                };
                Message::new(
                    format!(
                        "{}: “{one}” and “{other}” of the drawn detail overlap here. Both stay.",
                        place(Language::English, "opening")
                    ),
                    format!(
                        "{}: „{one}“ und „{other}“ aus dem gezeichneten Detail überschneiden sich hier. Beide bleiben.",
                        place(Language::German, "Öffnung")
                    ),
                )
            }
            DrawnNote::NotSquare { wall, other } => Message::new(
                format!(
                    "{} and {} do not meet at a right angle, so the drawn corner cannot be there. The rules build it.",
                    name(*wall, Language::English),
                    name(*other, Language::English)
                ),
                format!(
                    "{} und {} treffen sich nicht im rechten Winkel, darum geht die gezeichnete Ecke dort nicht. Die Regeln bauen sie.",
                    name(*wall, Language::German),
                    name(*other, Language::German)
                ),
            ),
        });
        let mut notes: Vec<Message> = notes.collect();
        notes.dedup();
        notes
    }

    /// The wall in a key such as `w2/l1/stud5` or `w2/l1/o3/sill`, if the wall and the opening are
    /// there. An opening that is taken out and one that gets its number later have nothing to do with
    /// each other.
    pub fn wall_of(&self, key: &str) -> Option<u32> {
        let number = |part: Option<&str>, letter: char| -> Option<u32> {
            part?.strip_prefix(letter)?.parse().ok()
        };
        let mut steps = key.split('/');
        let wall = number(steps.next(), 'w')?;
        self.wall(wall)?;
        let opening = number(steps.nth(1), 'o');
        let mut openings = self.set.openings.iter();
        let is_there = opening.is_none_or(|id| openings.any(|o| (o.id.0, o.wall.0) == (id, wall)));
        is_there.then_some(wall)
    }

    /// The wall and the layer that a part with this key belongs to.
    pub fn layer_of(&self, key: &str) -> Option<(&Wall, usize)> {
        let mut steps = key.split('/');
        let number = |part: Option<&str>, letter: char| -> Option<usize> {
            part?.strip_prefix(letter)?.parse().ok()
        };
        let (wall, layer) = (number(steps.next(), 'w')?, number(steps.next(), 'l')?);
        Some((self.wall(u32::try_from(wall).ok()?)?, layer))
    }

    /// For a part of a layer that is not the framing (sheets, battens, membranes): whether it lies
    /// inside of the framing, and which way the outside of the wall lies. None for the framing and for
    /// a key that is no part of a wall.
    pub fn layer_side(&self, key: &str) -> Option<(bool, DVec3)> {
        let (wall, layer) = self.layer_of(key)?;
        let own = wall.layers.get(layer)?;
        if own.role == LayerRole::Framing {
            return None;
        }
        let framing = wall
            .layers
            .iter()
            .position(|layer| layer.role == LayerRole::Framing);
        Some((
            framing.is_some_and(|framing| layer < framing),
            inward(wall).extend(0.0),
        ))
    }

    pub fn moved(&self, walls: &BTreeSet<u32>, motion: &Motion) -> Option<Self> {
        let mut next = self.clone();
        let all = next.set.walls.iter_mut();
        for wall in all.filter(|wall| walls.contains(&wall.id.0)) {
            wall.start = motion.in_plan(wall.start)?;
            wall.end = motion.in_plan(wall.end)?;
            wall.base += motion.up();
        }
        for lift in &mut next.lifts {
            if self
                .wall_of(&lift.element)
                .is_some_and(|wall| walls.contains(&wall))
            {
                for point in &mut lift.points {
                    *point = motion.in_plan(*point)?;
                }
            }
        }
        Some(next)
    }

    pub fn without(&self, walls: &BTreeSet<u32>) -> Option<Self> {
        let mut next = self.clone();
        let stays = |id: WallId| !walls.contains(&id.0);
        next.set.walls.retain(|wall| stays(wall.id));
        next.set.openings.retain(|opening| stays(opening.wall));
        next.under_floor
            .retain(|(Automatic(wall, _) | Manual { wall, .. })| !walls.contains(wall));
        next.under.retain(|link| !walls.contains(&link.wall));
        next.lifts.retain(|lift| {
            let wall = self.wall_of(&lift.element);
            wall.is_some_and(|wall| !walls.contains(&wall))
        });
        (!next.set.walls.is_empty()).then_some(next)
    }

    /// Walls and openings with other numbers.
    pub fn renumbered(&self, numbers: &Numbers) -> Self {
        let new = |kind: &'static str, id: &mut u32| {
            *id = numbers.get(&(kind, *id)).copied().unwrap_or(*id);
        };
        let mut next = self.clone();
        for wall in &mut next.set.walls {
            new("wall", &mut wall.id.0);
        }
        for opening in &mut next.set.openings {
            new("opening", &mut opening.id.0);
            new("wall", &mut opening.wall.0);
        }
        for pair in &mut next.set.run_through {
            new("wall", &mut pair.runs_through.0);
            new("wall", &mut pair.butts.0);
        }
        for Automatic(wall, floor) | Manual { wall, floor } in &mut next.under_floor {
            new("wall", wall);
            new("floor", floor);
        }
        for link in &mut next.under {
            new("wall", &mut link.wall);
            new("roof", &mut link.roof);
        }
        for lift in &mut next.lifts {
            if let Some(element) = Self::renamed(&lift.element, numbers) {
                lift.element = element;
            }
        }
        next
    }

    /// A key names its wall, and may name an opening or the wall that is joined there.
    pub fn renamed(key: &str, numbers: &Numbers) -> Option<String> {
        let mut steps: Vec<String> = key.split('/').map(str::to_owned).collect();
        let wall = steps.first_mut()?;
        *wall = renumber(wall, "w", "wall", numbers)?;
        if let Some(step) = steps.get_mut(2) {
            let opening = renumber(step, "o", "opening", numbers);
            let other = ["junction-stud", "junction-nogging"];
            let mut other = other
                .into_iter()
                .filter_map(|prefix| renumber(step, prefix, "wall", numbers));
            if let Some(new) = opening.or_else(|| other.next()) {
                *step = new;
            }
        }
        foot_battens::renamed(&mut steps, numbers);
        Some(steps.join("/"))
    }

    /// The set as it is stored, and with each wall its name, its build-up as a line of text and its
    /// elements.
    pub fn view(
        &self,
        parts: &BTreeMap<String, ElementId>,
        apart: &[BuiltElement],
        numbers: &ElementNumbers,
    ) -> Value {
        let mut elements: BTreeMap<u32, Vec<u64>> = BTreeMap::new();
        for (key, element) in parts {
            if let Some(wall) = self.wall_of(key) {
                elements.entry(wall).or_default().push(element.0);
            }
        }
        let mut view = json!(self.set);
        let walls = view.get_mut("walls").and_then(Value::as_array_mut);
        for (view, wall) in walls.into_iter().flatten().zip(&self.set.walls) {
            if let Some(view) = view.as_object_mut() {
                let id = wall.id.0;
                view.insert("name".into(), json!(self.wall_name(id, self.language)));
                let build_up = wall_layers::write(&wall.layers, self.language);
                view.insert("build_up".into(), json!(build_up));
                view.insert("elements".into(), json!(elements.remove(&id)));
                let own = apart
                    .iter()
                    .filter(|own| own.of == PieceOf::Wall(id) && !own.is_whole);
                let own: Vec<Value> = own.map(|element| element.view(parts, numbers)).collect();
                if !own.is_empty() {
                    view.insert("apart".into(), json!(own));
                }
                let whole = apart.iter().find(|own| {
                    own.of == PieceOf::Wall(id) && own.is_whole && own.hang.origin.z <= wall.base
                });
                if let Some(number) = whole.and_then(|own| numbers.get(&own.key)) {
                    view.insert("element_number".into(), json!(number));
                }
                let mut links = self.under.iter();
                if let Some(link) = links.find(|link| link.wall == id && !link.level) {
                    view.insert("roof".into(), json!(link.roof));
                }
            }
        }
        if let Some(view) = view.as_object_mut() {
            let language = t("en", "de").get(self.language);
            view.insert("language".into(), json!(language));
        }
        view
    }
}

/// How far a point is from the base line of a wall, in plan.
pub(crate) fn distance(point: DVec2, wall: &Wall) -> f64 {
    let along = (point - wall.start).dot(direction(wall));
    let nearest = wall.start + direction(wall) * along.clamp(0.0, wall.length());
    point.distance(nearest)
}

/// True if the walls stand on one level and an end of one meets the base line or the body of the other: the
/// same rule by which `frato-wall` finds corners and tees.
pub(crate) fn touch(a: &Wall, b: &Wall, tolerance: f64) -> bool {
    let meets = |end: DVec2, other: &Wall| {
        is_one_level(a, b, end, at_junction(tolerance)) && distance(end, other) <= tolerance
    };
    meets(a.start, b)
        || meets(a.end, b)
        || meets(b.start, a)
        || meets(b.end, a)
        || ends_in(a, b, tolerance)
        || ends_in(b, a, tolerance)
}

/// Which wall butts against which, where that could be meant in another way.
fn doubts<'a>(
    recipes: impl Iterator<Item = &'a Recipe>,
) -> BTreeMap<(WallId, WallId, Doubt), &'a WallPlan> {
    let mut found = BTreeMap::new();
    for recipe in recipes {
        let Recipe::Walls(plan) = recipe else {
            continue;
        };
        for junction in frato_wall::junctions(&plan.set).unwrap_or_default() {
            if let Some(doubt) = junction.doubt {
                found.insert((junction.butts, junction.runs_through, doubt), plan);
            }
        }
    }
    found
}

/// Says what was assumed where walls meet in a way that was not there before and that can be meant in
/// another way.
pub(crate) fn assumed<'a>(
    before: impl Iterator<Item = &'a Recipe>,
    after: impl Iterator<Item = &'a Recipe>,
) -> Vec<Message> {
    let known = doubts(before);
    let mut fresh = doubts(after);
    fresh.retain(|doubt, _| !known.contains_key(doubt));
    let more = fresh.len().saturating_sub(MOST_DOUBTS);
    let notes = fresh.iter().take(MOST_DOUBTS).map(|(doubt, plan)| {
        let (butts, runs, doubt) = doubt;
        let [[a, b], [a_de, b_de]] = [Language::English, Language::German]
            .map(|language| [butts, runs].map(|wall| plan.wall_name(wall.0, language)));
        let id = butts.0;
        match doubt {
            Doubt::EndInEachOther => {
                let line = Line::new("wall.edit", t("Turn round", "Umdrehen"));
                let line = line.bare("wall", id).with("runs_through", true);
                let (en, de) = line.quoted();
                Message::new(
                    format!("{a} and {b} end in each other. Assumed: {a} ends at {b}. {en} turns it round."),
                    format!("{a_de} und {b_de} enden ineinander. Angenommen ist: {a_de} endet an {b_de}. {de} dreht es um."),
                )
                .going_on(line)
            }
            Doubt::SeveralEnds => Message::new(
                format!("More than two walls end where {a} does. Assumed: {a} ends at {b}."),
                format!("Am Ende von {a_de} treffen sich mehr als zwei Wände. Angenommen ist: {a_de} endet an {b_de}."),
            ),
            Doubt::AtOpening(opening) => Message::new(
                format!("{a} ends at opening {} of {b}. There are no studs to join it to.", opening.0),
                format!("{a_de} endet an der Öffnung {} von {b_de}. Dort fehlt der Anschlussständer.", opening.0),
            ),
        }
    });
    let mut notes: Vec<Message> = notes.collect();
    if more > 0 {
        notes.push(Message::new(
            format!(
                "The same at {more} more {}.",
                plural(more, "place", "places")
            ),
            format!(
                "Ebenso an {more} {}.",
                plural(more, "weiteren Stelle", "weiteren Stellen")
            ),
        ));
    }
    notes
}

/// Which walls stand in each other because their feet are too far apart for a tee, and what is said of them. Asks for all walls
/// of the drawing: walls that are not cut are in sets of their own.
pub(crate) fn uncut<'a>(recipes: impl Iterator<Item = &'a Recipe>) -> Vec<(Overlap, Message)> {
    let plans = recipes.filter_map(|recipe| match recipe {
        Recipe::Walls(plan) => Some(plan),
        _ => None,
    });
    let plans: Vec<&WallPlan> = plans.collect();
    let sets: Vec<&WallSet> = plans.iter().map(|plan| &plan.set).collect();
    let note = |own: Overlap| {
        let [plan, host] = [own.wall, own.host].map(|id| {
            let mut plans = plans.iter();
            plans.find(|plan| plan.wall(id.0).is_some())
        });
        let (plan, host) = (plan?, host?);
        let [x, y] = own
            .end
            .to_array()
            .map(|at| (at * 10.0).round() / 10.0 + 0.0);
        let line = Line::new("wall.edit", t("End at the face", "An der Fläche enden"));
        let end = if own.at_start { "start" } else { "end" };
        let line = line.bare("wall", own.wall.0).with(end, json!([x, y, 0]));
        let words = |language| {
            let names = (
                plan.wall_name(own.wall.0, language),
                host.wall_name(own.host.0, language),
            );
            (
                names,
                [own.by, own.lower.abs()].map(|value| short(value, language)),
            )
        };
        let ((a, b), [by, apart]) = words(Language::English);
        let ((a_de, b_de), [by_de, apart_de]) = words(Language::German);
        let (way, way_de) = if own.lower > 0.0 {
            ("lower", "tiefer")
        } else {
            ("higher", "höher")
        };
        let (en, de) = line.quoted();
        let mut note = Message::new(
            format!(
                "{a} stands {by} deep in {b} and is not cut there, because its foot is {apart} {way}. {en} lets it end at the face."
            ),
            format!(
                "{a_de} steckt {by_de} tief in {b_de} und wird dort nicht geschnitten, weil ihr Fuß {apart_de} {way_de} liegt. {de} lässt sie an der Fläche enden."
            ),
        );
        if let Some(foot) = own.foot {
            let [foot, foot_de] = [Language::English, Language::German].map(|l| short(foot, l));
            note.en += &format!(" With its foot at {foot} it can be cut there.");
            note.de += &format!(" Mit der Fußhöhe {foot_de} lässt sie sich dort schneiden.");
        }
        Some((own, note.going_on(line)))
    };
    let found = overlaps(&sets).unwrap_or_default();
    found.into_iter().filter_map(note).collect()
}

pub(crate) fn walls_before<'a>(before: &[&'a Recipe]) -> BTreeMap<WallId, &'a Wall> {
    let walls = before.iter().flat_map(|r| match r {
        Recipe::Walls(p) => p.set.walls.as_slice(),
        _ => &[],
    });
    walls.map(|w| (w.id, w)).collect()
}

/// Puts walls that touch, directly or through others, into one set, and walls that do not into sets of
/// their own. A set keeps the number of the construction its walls were in; where a set falls apart,
/// the part with the lowest wall does. Other constructions stay as they are.
pub(crate) fn regrouped(mut plans: Plans, before: &[&Recipe]) -> Plans {
    let known: BTreeSet<u64> = plans.keys().copied().collect();
    let named = plans.named.clone();
    let mut next = Plans::of(std::iter::empty(), named.clone());
    let building = std::mem::take(&mut plans.building);
    let mut homes = BTreeMap::new();
    let mut weights: BTreeMap<u64, Densities> = BTreeMap::new();
    let mut walls: Vec<(Wall, u64)> = Vec::new();
    let mut openings = Vec::new();
    let mut pairs = Vec::new();
    let mut links = Vec::new();
    let mut floors = Vec::new();
    let mut all_lifts: Vec<HandLift> = Vec::new();
    let surveyed = |wall: &Wall| building.mark("wall", wall.id.0).is_some();
    let mut keep = BTreeSet::new();
    for (id, plan) in plans {
        let Recipe::Walls(walls_plan) = plan.recipe else {
            next.insert(id, plan);
            continue;
        };
        let WallPlan {
            language,
            set,
            under,
            under_floor,
            lifts,
            densities,
        } = walls_plan;
        links.extend(under);
        floors.extend(under_floor);
        all_lifts.extend(lifts);
        homes.insert(id, (language, set.junction_tolerance));
        weights.insert(id, densities);
        if set.walls.iter().any(surveyed) && !set.walls.iter().all(surveyed) {
            keep.insert(id);
        }
        walls.extend(set.walls.into_iter().map(|wall| (wall, id)));
        openings.extend(set.openings);
        pairs.extend(set.run_through);
    }
    walls.sort_by_key(|(wall, _)| wall.id);
    openings.sort_by_key(|opening| opening.id);

    // Keep a mixed set until a wall in it makes a new contact, inside or outside.
    // The members of a copied set already knew one another in the original.
    if !keep.is_empty() {
        let old = walls_before(before);
        for (wall, home) in &walls {
            if !keep.contains(home) {
                continue;
            }
            let tolerance = homes.get(home).map_or(0.0, |(_, t)| *t);
            let fresh = walls.iter().any(|(other, there)| {
                if wall.id == other.id || !touch(wall, other, tolerance) {
                    return false;
                }
                match (old.get(&wall.id), old.get(&other.id)) {
                    (Some(a), Some(b)) => !touch(a, b, tolerance),
                    (None, None) => home != there,
                    _ => true,
                }
            });
            if fresh {
                keep.remove(home);
            }
        }
    }

    // Which set each wall is in; the first wall of a set gives it its number.
    let mut sets: Vec<Option<usize>> = vec![None; walls.len()];
    for first in 0..walls.len() {
        if sets.get(first).copied().flatten().is_some() {
            continue;
        }
        if let Some(slot) = sets.get_mut(first) {
            *slot = Some(first);
        }
        let mut open = vec![first];
        while let Some((wall, home)) = open.pop().and_then(|at| walls.get(at)) {
            let tolerance = homes.get(home).map_or(0.0, |(_, tolerance)| *tolerance);
            for ((at, (other, there)), set) in walls.iter().enumerate().zip(&mut sets) {
                if set.is_none()
                    && (surveyed(wall) == surveyed(other) || (home == there && keep.contains(home)))
                    && touch(wall, other, tolerance)
                {
                    *set = Some(first);
                    open.push(at);
                }
            }
        }
    }
    next.building = building;
    let home_of: HashMap<WallId, usize> = walls
        .iter()
        .zip(&sets)
        .filter_map(|((wall, _), set)| Some((wall.id, (*set)?)))
        .collect();
    let mut groups: BTreeMap<usize, Vec<(Wall, u64)>> = BTreeMap::new();
    for (wall, set) in walls.into_iter().zip(sets) {
        groups
            .entry(set.unwrap_or_default())
            .or_default()
            .push(wall);
    }

    for (group, walls) in groups {
        let before: BTreeSet<u64> = walls.iter().map(|(_, home)| *home).collect();
        let kept = before.iter().copied().find(|id| !next.contains_key(id));
        let is_free = |id: &u64| {
            !known.contains(id) && !next.contains_key(id) && !named.has_construction(*id)
        };
        let fresh = || (1..).find(is_free);
        let Some(id) = kept.or_else(fresh) else {
            continue;
        };
        let (language, junction_tolerance) = before
            .first()
            .and_then(|home| homes.get(home).copied())
            .unwrap_or_default();
        let mut densities = Densities::default();
        for home in &before {
            densities.add(weights.get(home).cloned().unwrap_or_default());
        }
        let inside = |wall: &WallId| home_of.get(wall) == Some(&group);
        let mut run_through: Vec<frato_wall::RunThrough> = Vec::new();
        for pair in pairs
            .iter()
            .filter(|p| inside(&p.runs_through) && inside(&p.butts))
        {
            // What was said last about two walls counts.
            run_through.retain(|other| {
                (other.runs_through, other.butts) != (pair.runs_through, pair.butts)
                    && (other.butts, other.runs_through) != (pair.runs_through, pair.butts)
            });
            run_through.push(*pair);
        }
        let mut plan = WallPlan {
            language,
            set: WallSet {
                walls: walls.into_iter().map(|(wall, _)| wall).collect(),
                openings: openings
                    .iter()
                    .filter(|opening| inside(&opening.wall))
                    .cloned()
                    .collect(),
                run_through,
                junction_tolerance,
            },
            under_floor: floors
                .iter()
                .filter(|(Automatic(wall, _) | Manual { wall, .. })| inside(&WallId(*wall)))
                .copied()
                .collect(),
            under: links
                .iter()
                .filter(|link| inside(&WallId(link.wall)))
                .copied()
                .collect(),
            lifts: Vec::new(),
            densities,
        };
        let lifts = all_lifts.iter();
        let own = lifts.filter(|lift| plan.wall_of(&lift.element).is_some());
        plan.lifts = own.cloned().collect();
        next.insert(
            id,
            Planned {
                name: plan.title(),
                recipe: Recipe::Walls(plan),
            },
        );
    }
    next
}
