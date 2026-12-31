//! `roof.dormer`: dormers with a shed, a gable or a hipped roof. A dormer is a part of its roof. The timbers it needs
//! in there and those of its own roof come from `frato-roof`; its front and its cheeks are walls with layers, which `frato-wall`
//! builds. Specification: `docs/specs/dormers.md`.

use std::f64::consts::PI;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, ParamSpec, number,
};
use frato_geom::{DVec2, DVec3};
use frato_roof::{
    Dormer, DormerKind, DormerRoof, DormerShape, Gap, LEAST_BEND, LineKind, Opening, OpeningKind,
    OpeningPart, OwnSection, Role, Roof, RoofError, RoofLayers, Section, What, dormer_roof,
    dormer_shape,
};
use frato_timber::{Birdsmouth, Element, ElementId, Face, JointParams};
use frato_wall::{Layer, LayerRole, OpeningId, RunThrough, Side, Wall, WallId, WallSet};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::elements::Densities;
use crate::gables::{Piece, Underside, at, lowered, pieces};
use crate::params::{Args, bad};
use crate::recipe::{Built, BuiltJoint};
use crate::roof_openings::{Rise, has_room, nowhere, roof_with, surface_at};
use crate::roof_plan::RoofPlan;
use crate::roofs::{ROOF, change_roofs, chosen_side};
use crate::session::Session;
use crate::specs::{PRESET, choice, p, spec, t};
use crate::wall_layers;
use crate::wall_plan::WallPlan;
use crate::walls::{LAYERS, count, flag, length, next_number, one_of};

/// The walls of a dormer. Their numbers are part of the keys of its parts.
const FRONT: WallId = WallId(1);
const LEFT: WallId = WallId(2);
const RIGHT: WallId = WallId(3);
const WINDOW: OpeningId = OpeningId(1);
/// Across the studs and plates of its walls, and the height of a lintel.
const STUD: f64 = 60.0;
const LINTEL: f64 = 160.0;
/// Of a sheet on the front and the cheeks.
const LEAST_STRIP: f64 = 300.0;
/// Of the front of a dormer.
const HIGHEST: i32 = 5_000;
/// Of a cheek behind the front.
const LEAST_CHEEK: f64 = 100.0;
/// A window that nobody gave a size is as large as fits, but not smaller than this.
const LEAST_WINDOW: f64 = 200.0;
/// A part lies between others if it reaches out by less than this.
const TOUCH: f64 = 0.5;

/// Two pitches that differ by less are the same, in radians.
const SAME_PITCH: f64 = 1.0e-6;

/// The usual pitch of a shed dormer, and the greatest one of the other kinds, in radians.
const FLAT: f64 = 15.0 * PI / 180.0;
const STEEP: f64 = 45.0 * PI / 180.0;

const KINDS: [Choice; 3] = [
    choice("shed", "Shed roof", "Schleppgaube"),
    choice("gable", "Gable roof", "Satteldach"),
    choice("hip", "Hipped roof", "Walm"),
];

const fn point(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Point, Fallback::Optional)
}

pub(crate) const DORMER: CommandSpec = spec(
    "roof.dormer",
    t("dormer", "gaube"),
    t("Dormer", "Gaube"),
    t(
        "Puts a dormer on a roof: a front with a window, two cheeks and a roof over them, a flat shed, a gable or a hipped one. It goes where its front is: from one end to the other, by the middle, or by the distance from the end and the eaves of a side. How deep it gets follows from its height and the pitches. With the number of a dormer, that one is changed or removed.",
        "Setzt eine Gaube auf ein Dach: eine Front mit Fenster, zwei Wangen und ein Dach darüber, als Schleppgaube, mit Satteldach oder mit Walm. Ihr Ort ist der ihrer Front: von einem Ende zum anderen, mit der Mitte oder mit dem Abstand von Ende und Traufe einer Seite. Wie tief sie wird, ergibt sich aus der Höhe und den Neigungen. Mit der Nummer einer Gaube wird diese geändert oder entfernt.",
    ),
    CommandGroup::Create,
    None,
    &[
        point("from", "One end of the front", "Ein Ende der Front"),
        point("to", "Other end of the front", "Anderes Ende der Front"),
        point("at", "Middle of the front", "Mitte der Front"),
        length(
            "width",
            "Width (over the studs of the cheeks)",
            "Breite (über die Ständer der Wangen)",
        ),
        length(
            "height",
            "Height of the front (from the roof up to that of the dormer)",
            "Höhe der Front (vom Dach bis zum Dach der Gaube)",
        ),
        p(
            "pitch",
            "Pitch of the dormer",
            "Neigung der Gaube",
            ParamKind::Angle,
            Fallback::Optional,
        ),
        length(
            "overhang",
            "Overhang at the front",
            "Überstand an der Front",
        ),
        count("side", "Number of the side", "Nummer der Seite"),
        length(
            "position",
            "From the left end (of the side, seen from outside)",
            "Abstand vom linken Ende (der Seite, von außen gesehen)",
        ),
        length(
            "up",
            "From the eaves to the front (up the slope)",
            "Abstand von der Traufe zur Front (in der Dachneigung)",
        ),
        flag("window", "With a window", "Mit Fenster"),
        length("window_width", "Width of the window", "Breite des Fensters"),
        length("window_height", "Height of the window", "Höhe des Fensters"),
        length(
            "sill",
            "Sill (above the foot of the front)",
            "Brüstung (über dem Fuß der Front)",
        ),
        LAYERS,
        length(
            "rafter_width",
            "Width of its rafters",
            "Breite der Gaubensparren",
        ),
        length(
            "rafter_height",
            "Height of its rafters",
            "Höhe der Gaubensparren",
        ),
        flag(
            "double",
            "Two rafters under each cheek",
            "Zwei Sparren unter jeder Wange",
        ),
        count("dormer", "Number of the dormer", "Nummer der Gaube"),
        ROOF,
        p(
            "remove",
            "Remove the dormer",
            "Gaube entfernen",
            ParamKind::Flag,
            Fallback::Flag(false),
        ),
        // Behind the values that were there before them, so that older lines mean the same.
        one_of("kind", "Roof of the dormer", "Dach der Gaube", &KINDS),
        length(
            "side_overhang",
            "Overhang over the cheeks (with a ridge)",
            "Überstand an den Wangen (mit First)",
        ),
        crate::roof_rules::TRIMMER,
        PRESET,
    ],
);

fn is_shed(kind: &DormerKind) -> bool {
    *kind == DormerKind::Shed
}

/// The pitch of a dormer of a kind on a surface, if nobody says anything. That of a shed is flatter than the roof,
/// however flat that is.
fn usual_pitch(kind: DormerKind, roof: f64) -> f64 {
    match kind {
        DormerKind::Shed => (roof - LEAST_BEND).min(FLAT),
        DormerKind::Gable | DormerKind::Hip => roof.clamp(LEAST_BEND, STEEP),
    }
}

/// The values of a dormer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct DormerPlan {
    pub id: u32,
    #[serde(default, skip_serializing_if = "is_shed")]
    pub kind: DormerKind,
    /// Seen from above: the middle of the front, on the outer faces of its studs.
    pub place: DVec2,
    pub width: f64,
    /// Over the front, from the surface of the roof to that of the dormer.
    pub height: f64,
    /// Radians.
    pub pitch: f64,
    /// Whether somebody gave the pitch. If not, it is the usual one and goes along with that of the roof. Drawings from before
    /// do not say it: there the usual one counts as not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_pitch: Option<bool>,
    pub overhang: f64,
    /// Of a roof with a ridge over the cheeks; without it the same as over the front.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side_overhang: Option<f64>,
    /// Of the front and the cheeks, from the inside to the outside.
    pub layers: Vec<Layer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<DormerWindow>,
    /// What of the section of its rafters was given. The rest follows the roof: as wide as its rafters, and as high as fits.
    /// Up to version 0.5.0 a drawing has both measures if one was given.
    #[serde(default, skip_serializing_if = "OwnSection::is_empty")]
    pub rafter: OwnSection,
    pub double: bool,
}

/// What nobody gave is as large as fits, or as low.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct DormerWindow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sill: Option<f64>,
}

/// The areas of a dormer in square millimetres, over the outer faces of its studs.
pub(crate) struct Areas {
    /// Of the roof under it.
    pub taken: f64,
    /// Of its own roof, all surfaces.
    pub roof: f64,
    /// Of both together.
    pub cheeks: f64,
    /// Without the window.
    pub front: f64,
}

/// The build-up in its three parts: inside of the studs, the studs, and outside of them.
fn depths(layers: &[Layer]) -> [f64; 3] {
    let is_studs = |layer: &Layer| layer.role == LayerRole::Framing;
    let studs = layers.iter().position(is_studs).unwrap_or(layers.len());
    let sum = |layers: &mut dyn Iterator<Item = &Layer>| layers.map(|layer| layer.thickness).sum();
    [
        sum(&mut layers.iter().take(studs)),
        sum(&mut layers.iter().skip(studs).take(1)),
        sum(&mut layers.iter().skip(studs.saturating_add(1))),
    ]
}

impl DormerPlan {
    fn new(id: u32) -> Self {
        Self {
            id,
            kind: DormerKind::Shed,
            place: DVec2::ZERO,
            width: 2400.0,
            height: 1200.0,
            pitch: FLAT,
            own_pitch: Some(false),
            overhang: 300.0,
            side_overhang: None,
            layers: vec![
                Layer::new("", 120.0, "C24", LayerRole::Framing),
                Layer::new("", 15.0, "OSB/3", LayerRole::Panel),
            ],
            window: Some(DormerWindow::default()),
            rafter: OwnSection::default(),
            double: true,
        }
    }

    /// `on` are the layers of its roof.
    pub fn in_roof(&self, on: &RoofLayers) -> Dormer {
        let [lining, studs, cladding] = depths(&self.layers);
        Dormer {
            id: self.id,
            kind: self.kind,
            place: self.place,
            width: self.width,
            front: self.height,
            pitch: self.pitch,
            overhang: self.overhang,
            side_overhang: self.side_overhang.unwrap_or(self.overhang),
            studs,
            lining,
            cladding,
            rafter: self.rafter,
            double_trimmers: self.double,
            layers: on.above.iter().map(|layer| layer.thickness).sum(),
            strip: on.beside_cheeks(),
            lined: !(on.between.is_empty() && on.below.is_empty()),
        }
    }

    /// None under a shed roof, which ends with the cheeks.
    fn overhang_at_sides(&self) -> Option<f64> {
        let given = self.side_overhang.unwrap_or(self.overhang);
        (self.kind != DormerKind::Shed).then_some(given)
    }

    /// From the front to where its roof ends on a surface of a pitch, level.
    fn reach(&self, steep: f64) -> f64 {
        let (steep, flat) = (steep.tan(), self.pitch.tan());
        match self.kind {
            DormerKind::Shed => self.height / (steep - flat),
            DormerKind::Gable | DormerKind::Hip => (self.height + self.width / 2.0 * flat) / steep,
        }
    }

    /// How far the inner face of the front and the cheeks lies inside the nominal width, in mm.
    pub(crate) fn inner_wall_depth(&self) -> f64 {
        let [inner, studs, _] = depths(&self.layers);
        inner + studs
    }

    /// Where its front is, as an opening without any length.
    pub(crate) fn front(&self) -> Opening {
        Opening {
            id: self.id,
            kind: OpeningKind::Chimney,
            middle: self.place,
            width: self.width,
            length: 0.0,
            clear: 0.0,
            u_value: None,
        }
    }

    /// The window in the front: its width, its height and its sill. None if there is to be none, or if
    /// nobody said how large and there is no room for one.
    fn opening(&self, shape: &DormerShape) -> Result<Option<[f64; 3]>, Message> {
        let Some(window) = self.window else {
            return Ok(None);
        };
        let studs = depths(&self.layers)[1];
        // A stud at each end and one that carries the lintel; the bottom plate and the sill timber.
        let widest = self.width - 2.0 * studs - 4.0 * STUD;
        let lowest = 2.0 * STUD;
        let sill = window.sill.unwrap_or(lowest);
        let whole = |size: f64| (size / 10.0 + 1e-6).floor() * 10.0;
        let width = window.width.unwrap_or(whole(widest));
        // The lintel lies under the plate. That of a gable is highest in the middle, and the ends of the lintel
        // come nearest to it, on the studs beside the window.
        let under_plate = if self.kind == DormerKind::Gable {
            let aside = (self.width - width.min(widest)) / 2.0 - STUD;
            shape.underside + aside * self.pitch.tan() - STUD / self.pitch.cos()
        } else {
            shape.plate - STUD
        };
        let highest = under_plate - LINTEL - sill;
        let height = window.height.unwrap_or(whole(highest));
        let is_free = window == DormerWindow::default();
        if is_free && width.min(height) < LEAST_WINDOW {
            return Ok(None);
        }
        let fits = width > 0.0
            && height > 0.0
            && width <= widest + TOUCH
            && height <= highest + TOUCH
            && sill >= lowest - TOUCH;
        if fits {
            return Ok(Some([width, height, sill]));
        }
        let largest = |size: f64| (size.max(0.0) + 1e-6).floor();
        let highest = largest(under_plate - LINTEL - lowest);
        let (id, widest) = (self.id, largest(widest));
        Err(Message::new(
            format!(
                "The window does not fit into dormer {id}: with a sill of {lowest:.0} mm it can be {widest:.0} mm wide and {highest:.0} mm high."
            ),
            format!(
                "Das Fenster passt nicht in Gaube {id}: Bei {lowest:.0} mm Brüstung kann es {widest:.0} mm breit und {highest:.0} mm hoch sein."
            ),
        ))
    }

    /// The front between the cheeks, and the cheeks on the slope of the roof.
    /// With a ridge all three end at `own`, their roof.
    fn walls(
        &self,
        shape: &DormerShape,
        own: Option<&DormerRoof>,
        language: Language,
    ) -> Result<WallPlan, Message> {
        let [inner, studs, outer] = depths(&self.layers);
        let (steep, flat) = (shape.slope.tan(), self.pitch.tan());
        // The base lines are the inner faces. How far those of the cheeks begin behind the front, and how
        // far that of the front lies there.
        let back = studs + inner;
        if shape.opening < back + LEAST_CHEEK {
            let (id, length) = (self.id, shape.opening);
            let mut text = Message::new(
                format!("The cheeks of dormer {id} would be only {length:.0} mm long. "),
                format!("Die Wangen von Gaube {id} wären nur {length:.0} mm lang. "),
            );
            let help = if own.is_some() {
                t(
                    "A higher front makes them longer.",
                    "Mit einer höheren Front werden sie länger.",
                )
            } else {
                t(
                    "A higher front or a steeper roof of the dormer makes them longer.",
                    "Mit einer höheren Front oder einem steileren Gaubendach werden sie länger.",
                )
            };
            text.en += help.en;
            text.de += help.de;
            return Err(text);
        }
        let half = self.width / 2.0 - back;
        let foot = shape.foot.truncate() + shape.uphill * back;
        let corners = [foot - shape.right * half, foot + shape.right * half];
        let is_outer = {
            let role = |layer: &Layer| layer.role == LayerRole::Framing;
            let framing = self.layers.iter().position(role).unwrap_or_default();
            move |index: usize| index > framing
        };
        let wall = |id, from: DVec2, to: DVec2, side| {
            let mut wall = Wall::new(id, from, to, shape.plate, side, self.layers.clone());
            wall.base = shape.foot.z;
            wall.framing.top_plates = 1;
            wall.framing.stud_width = STUD;
            wall.framing.plate_height = STUD;
            wall.framing.sill_thickness = STUD;
            wall.framing.lintel_large = LINTEL;
            // The walls are small, so the first joint of the sheets need not lie at their start.
            wall.panels.smallest_strip = LEAST_STRIP;
            // For the lining, where there is one.
            wall.framing.corner_nailing = inner > 0.0;
            wall
        };
        // What lies on the outside ends under the rafters, which fall to the front.
        let mut front = wall(FRONT, corners[0], corners[1], Side::Right);
        let lower = shape.plate - shape.underside + outer * flat;
        for (index, layer) in front.layers.iter_mut().enumerate() {
            if is_outer(index) && own.is_none() {
                layer.top = lower;
            }
        }
        // The cheeks reach up to the rafters over them, and what is on their outside covers those.
        let rising = |height: f64, tan: f64| {
            let at = |along: f64| DVec2::new(along, height + (back + along) * tan);
            (at(0.0), at(1000.0))
        };
        let cheek = |id, corner: DVec2, side| {
            let along = shape.uphill * (shape.opening - back);
            let mut wall = wall(id, corner, corner + along, side);
            wall.foot = Some(rising(0.0, steep));
            if own.is_some() {
                return wall;
            }
            let (from, to) = rising(shape.underside, flat);
            wall.line = vec![from, to];
            for (index, layer) in wall.layers.iter_mut().enumerate() {
                if is_outer(index) {
                    let (from, to) = rising(self.height, flat);
                    layer.line = vec![from, to];
                }
            }
            wall
        };
        let through = |runs_through| RunThrough {
            runs_through,
            butts: FRONT,
        };
        let opening = self.opening(shape)?;
        let opening = opening.map(|[width, height, sill]| {
            let position = half - width / 2.0;
            frato_wall::Opening::window(WINDOW, FRONT, position, width, height, sill)
        });
        let mut walls = vec![
            front,
            cheek(LEFT, corners[0], Side::Left),
            cheek(RIGHT, corners[1], Side::Right),
        ];
        if let Some(own) = own {
            let mut framing = own.framing().map_err(refusal)?;
            // The valley boards and the gable over the header begin where the cheeks end.
            let is_behind = |role: Role| role == Role::ValleyBoard || role.is_back();
            framing.members.retain(|m| !is_behind(m.role));
            let under = Underside::under(&own.whole, &framing, shape.rafter.height);
            for wall in &mut walls {
                let is_level = wall.id != FRONT || self.kind == DormerKind::Hip;
                let lines = under.lines(wall, is_level);
                lines
                    .ok_or_else(|| refusal(RoofError::Unsolved))?
                    .give(wall);
                if !is_level && self.overhang < outer + shape.rafter.width {
                    let length = wall.length();
                    let outer = wall.layers.iter_mut().enumerate();
                    for (_, layer) in outer.filter(|(index, _)| is_outer(*index)) {
                        let own = if layer.line.is_empty() {
                            &wall.line
                        } else {
                            &layer.line
                        };
                        layer.line = under_the_verge(own, length, back);
                    }
                }
            }
        }
        Ok(WallPlan {
            language,
            set: WallSet {
                walls,
                openings: opening.into_iter().collect(),
                run_through: vec![through(LEFT), through(RIGHT)],
                ..WallSet::default()
            },
            under: Vec::new(),
            under_floor: Vec::new(),
            lifts: Vec::new(),
            densities: Densities::default(),
        })
    }
}

/// The upper edge of a layer on the outside of the front, where the verge rafter stands before it. What runs round the
/// corners, `back` beyond the ends of the wall, falls with the rafter from the purlin on. Without this the little step up beside
/// the purlin would keep a narrow board level there.
fn under_the_verge(line: &[DVec2], length: f64, back: f64) -> Vec<DVec2> {
    let edge: Vec<Piece> = pieces(line).filter(|(from, to)| to.x > from.x).collect();
    let height = |u: f64| {
        let mut over = edge.iter().filter(|p| p.0.x <= u && u <= p.1.x);
        over.next().map(|piece| at(piece, u))
    };
    let (left, right) = (height(TOUCH - back), height(length + back - TOUCH));
    let (Some(first), Some(last), Some(left), Some(right)) =
        (line.first(), line.last(), left, right)
    else {
        return line.to_vec();
    };
    let level =
        |from: f64, to: f64, height: f64| (DVec2::new(from, height), DVec2::new(to, height));
    let beyond = [
        level(first.x, -back, left),
        level(length + back, last.x, right),
    ];
    let edge = beyond
        .into_iter()
        .fold(edge.clone(), |edge, piece| lowered(&edge, piece));
    let mut line: Vec<DVec2> = edge.iter().flat_map(|(from, to)| [*from, *to]).collect();
    line.dedup_by(|a, b| a.distance(*b) < 1e-6);
    line
}

fn refusal(error: RoofError) -> Message {
    Message::new(error.to_string(), error.german())
}

/// A dormer where it stands on its roof.
pub(crate) struct Placed<'a> {
    pub plan: &'a DormerPlan,
    pub shape: DormerShape,
    /// Its own roof if it has a ridge, and what one sees of that.
    own: Option<(DormerRoof, Roof)>,
}

impl<'a> Placed<'a> {
    fn on(plan: &'a DormerPlan, home: &RoofPlan, roof: &Roof) -> frato_roof::Result<Self> {
        let dormer = plan.in_roof(&home.layers);
        let shape = dormer_shape(roof, &home.rules, &dormer)?;
        let own = dormer_roof(roof, &home.rules, &dormer)?;
        let own = own.map(|own| own.seen().map(|seen| (own, seen)));
        Ok(Self {
            plan,
            shape,
            own: own.transpose()?,
        })
    }

    fn walls(&self, language: Language) -> Result<WallPlan, Message> {
        let own = self.own.as_ref().map(|(own, _)| own);
        self.plan.walls(&self.shape, own, language)
    }

    /// Width and height of the opening for the window in its front, if it has one.
    pub fn window(&self) -> Option<[f64; 2]> {
        let opening = self.plan.opening(&self.shape).ok().flatten();
        opening.map(|[width, height, _]| [width, height])
    }

    /// The corners of the sill of that window, those on the outside of the front first, and its width and height.
    pub fn window_place(&self) -> Option<([DVec3; 4], [f64; 2])> {
        let [width, height, sill] = self.plan.opening(&self.shape).ok().flatten()?;
        let [inner, studs, outer] = depths(&self.plan.layers);
        let shape = &self.shape;
        let corner = |aside: f64, up: f64| {
            let level = shape.right * aside + shape.uphill * up;
            shape.foot + level.extend(sill)
        };
        let (half, back) = (width / 2.0, studs + inner);
        let corners = [
            corner(-half, -outer),
            corner(half, -outer),
            corner(half, back),
            corner(-half, back),
        ];
        Some((corners, [width, height]))
    }

    pub fn areas(&self) -> Areas {
        let (plan, shape) = (self.plan, &self.shape);
        let window = plan.opening(shape).ok().flatten();
        let window = window.map_or(0.0, |[width, height, _]| width * height);
        let below = plan.width * shape.depth;
        let front = plan.width * plan.height - window;
        let (taken, roof, gable) = match &self.own {
            None => {
                let level = plan.width * (shape.depth + plan.overhang);
                (below, level / plan.pitch.cos(), 0.0)
            }
            // Behind the cheeks a triangle up to the tip, and the same over the front of a gable.
            Some((_, seen)) => {
                let tip = plan.width * (shape.top - shape.depth) / 2.0;
                let rise = plan.width / 2.0 * plan.pitch.tan();
                let is_gable = plan.kind == DormerKind::Gable;
                let gable = if is_gable {
                    plan.width * rise / 2.0
                } else {
                    0.0
                };
                let own = seen.surfaces.iter().map(|surface| surface.area());
                (below + tip, own.sum(), gable)
            }
        };
        Areas {
            taken: taken / shape.slope.cos(),
            roof,
            cheeks: plan.height * shape.depth,
            front: front + gable,
        }
    }

    /// Visible slopes separately, not the combined area printed for this dormer.
    pub fn roof_surfaces(&self) -> Vec<Value> {
        let row = |pitch: f64, area: f64| json!({"dormer": self.plan.id, "pitch": pitch, "area_m2": area / 1.0e6});
        match &self.own {
            Some((_, seen)) => seen
                .surfaces
                .iter()
                .map(|surface| row(surface.pitch, surface.area()))
                .collect(),
            None => vec![row(self.plan.pitch, self.areas().roof)],
        }
    }

    /// How many surfaces its roof has.
    pub fn surfaces(&self) -> usize {
        self.own.as_ref().map_or(1, |(_, seen)| seen.surfaces.len())
    }

    /// The lines of its roof with their number and their length in all, as for the roof itself.
    pub fn lines(&self) -> Vec<(LineKind, usize, f64)> {
        let (plan, shape) = (self.plan, &self.shape);
        let beside = 2.0 * shape.depth / shape.slope.cos();
        let mut out = match &self.own {
            None => {
                let sides = 2.0 * (shape.depth + plan.overhang) / plan.pitch.cos();
                vec![
                    (LineKind::Eaves, 1, plan.width),
                    (LineKind::Verge, 2, sides),
                    (LineKind::Break, 1, plan.width),
                ]
            }
            Some((_, seen)) => {
                use LineKind::{Eaves, Hip, Ridge, Valley, Verge};
                let kinds = [Eaves, Verge, Ridge, Hip, Valley].into_iter();
                let sums = kinds.map(|kind| {
                    let lines = seen.lines.iter().filter(|line| line.kind == kind);
                    (kind, lines.count(), seen.total_length(kind))
                });
                sums.filter(|(_, count, _)| *count > 0).collect()
            }
        };
        out.push((LineKind::Wall, 3, plan.width + beside));
        out
    }

    /// The corners of each surface of its roof.
    pub fn outlines(&self) -> Vec<Vec<DVec3>> {
        if let Some((_, seen)) = &self.own {
            let surfaces = seen.surfaces.iter();
            return surfaces.map(|surface| surface.polygon.clone()).collect();
        }
        let (plan, shape) = (self.plan, &self.shape);
        let corner = |aside: f64, up: f64| {
            let level = shape.right * aside + shape.uphill * up;
            shape.foot + level.extend(plan.height + up * plan.pitch.tan())
        };
        let half = plan.width / 2.0;
        vec![vec![
            corner(-half, -plan.overhang),
            corner(half, -plan.overhang),
            corner(half, shape.depth),
            corner(-half, shape.depth),
        ]]
    }
}

/// The face of an element that looks most in a direction.
fn face_towards(element: &Element, direction: DVec3) -> Face {
    let (y, z) = (element.frame.y(), element.frame.z());
    let faces = [
        (Face::YMin, -y),
        (Face::YMax, y),
        (Face::ZMin, -z),
        (Face::ZMax, z),
    ];
    let best = faces.into_iter().max_by(|(_, a), (_, b)| {
        let (a, b) = (a.dot(direction), b.dot(direction));
        a.total_cmp(&b)
    });
    best.map_or(Face::ZMax, |(face, _)| face)
}

/// A dormer with what follows from its values and its place.
pub(crate) struct BuiltDormer<'a> {
    pub plan: &'a DormerPlan,
    pub rafter: Section,
    walls: WallPlan,
}

impl BuiltDormer<'_> {
    /// All its walls, as one plan.
    pub fn set(&self) -> &WallSet {
        &self.walls.set
    }

    pub fn front(&self) -> Option<&Wall> {
        self.walls.wall(FRONT.0)
    }

    /// One of both, which are built alike.
    pub fn cheek(&self) -> Option<&Wall> {
        self.walls.wall(LEFT.0)
    }
}

impl RoofPlan {
    /// Gives the dormers without a pitch of their own the usual one again after the roof under them got another pitch, and says
    /// which ones keep theirs.
    pub(crate) fn let_dormers_follow(&mut self, before: &Self) -> Option<Message> {
        if self.dormers.is_empty() {
            return None;
        }
        let (old, new) = (before.roof().ok()?, self.roof().ok()?);
        let mut stay = Vec::new();
        for dormer in &mut self.dormers {
            let pitch = |roof| surface_at(roof, dormer.place).map(|surface| surface.pitch);
            let (Some(from), Some(to)) = (pitch(&old), pitch(&new)) else {
                continue;
            };
            if (from - to).abs() < SAME_PITCH {
                continue;
            }
            let is_usual = (dormer.pitch - usual_pitch(dormer.kind, from)).abs() < SAME_PITCH;
            if dormer.own_pitch.unwrap_or(!is_usual) {
                stay.push((dormer.id, dormer.pitch.to_degrees()));
            } else {
                dormer.pitch = usual_pitch(dormer.kind, to);
                dormer.own_pitch = Some(false);
            }
        }
        let list = |language: Language| {
            let one = |(id, pitch): &(u32, f64)| {
                let pitch = number(*pitch, 1, language);
                format!("{} {id} ({pitch}°)", t("dormer", "Gaube").get(language))
            };
            stay.iter().map(one).collect::<Vec<_>>().join(", ")
        };
        (!stay.is_empty()).then(|| {
            Message::new(
                format!(
                    "Dormers with a pitch of their own keep it: {}",
                    list(Language::English)
                ),
                format!(
                    "Gauben mit eigener Neigung behalten sie: {}",
                    list(Language::German)
                ),
            )
        })
    }

    pub(crate) fn has(&self, gap: Gap) -> bool {
        match gap {
            Gap::Opening(id) => self.openings.iter().any(|opening| opening.id == id),
            Gap::Dormer(id) => self.dormers.iter().any(|dormer| dormer.id == id),
        }
    }

    /// The dormers as `frato-roof` knows them.
    pub(crate) fn dormers_in_roof(&self) -> Vec<Dormer> {
        let dormers = self.dormers.iter();
        dormers.map(|own| own.in_roof(&self.layers)).collect()
    }

    /// How high the front of a dormer has to be at least for its rafters and walls, if it is too low for them.
    fn least_height(&self, dormer: &DormerPlan, roof: &Roof) -> Option<i32> {
        let stands = |height: f64| {
            let plan = DormerPlan {
                height,
                window: None,
                ..dormer.clone()
            };
            let placed = Placed::on(&plan, self, roof).ok()?;
            placed.walls(self.language).ok()?.build().ok()
        };
        if stands(dormer.height).is_some() || stands(f64::from(HIGHEST)).is_none() {
            return None;
        }
        let (mut low, mut least) = (dormer.height as i32, HIGHEST);
        while least - low > 1 {
            let middle = low.midpoint(least);
            if stands(f64::from(middle)).is_some() {
                least = middle;
            } else {
                low = middle;
            }
        }
        Some(least)
    }

    /// The refusal of a front that is too low.
    pub(crate) fn too_low(&self, id: u32, roof: &Roof) -> Option<Message> {
        let dormer = self.dormers.iter().find(|dormer| dormer.id == id)?;
        let (height, least) = (dormer.height, self.least_height(dormer, roof)?);
        Some(Message::new(
            format!(
                "The front of dormer {id} is too low with {height:.0} mm. For its rafters, the cheeks and their plates it has to be at least {least} mm high."
            ),
            format!(
                "Die Front von Gaube {id} ist mit {height:.0} mm zu niedrig. Für ihre Sparren, die Wangen und deren Rähme muss sie mindestens {least} mm hoch sein."
            ),
        ))
    }

    /// Each dormer with its place.
    pub(crate) fn placed<'a>(&'a self, roof: &Roof) -> impl Iterator<Item = Placed<'a>> {
        let dormers = self.dormers.iter();
        dormers.filter_map(|dormer| Placed::on(dormer, self, roof).ok())
    }

    /// Its dormers as they are built.
    pub(crate) fn built_dormers(&self) -> Vec<BuiltDormer<'_>> {
        if self.dormers.is_empty() {
            return Vec::new();
        }
        let Ok(roof) = self.roof() else {
            return Vec::new();
        };
        let built = self.placed(&roof).filter_map(|dormer| {
            Some(BuiltDormer {
                plan: dormer.plan,
                rafter: dormer.shape.rafter,
                walls: dormer.walls(self.language).ok()?,
            })
        });
        built.collect()
    }

    /// The walls of its dormers, with what the keys of their parts begin with.
    pub(crate) fn cladding(&self) -> Vec<(String, WallPlan)> {
        let dormers = self.built_dormers().into_iter();
        let walls = dormers.map(|dormer| (self.dormer_key(dormer.plan), dormer.walls));
        walls.collect()
    }

    /// What the keys of all parts of its walls begin with.
    pub(crate) fn dormer_key(&self, dormer: &DormerPlan) -> String {
        format!("r{}/d{}/", self.number, dormer.id)
    }

    /// Adds the walls of all dormers to the timbers of the roof, which are the first ones of `built`, and
    /// notches the rafters of shed dormers over their fronts.
    pub(crate) fn build_dormers(
        &self,
        roof: &Roof,
        framing: &frato_roof::Framing,
        built: &mut Built,
    ) -> Result<(), Message> {
        for placed in self.placed(roof) {
            let (dormer, shape) = (placed.plan, placed.shape);
            let id = dormer.id;
            let prefix = self.dormer_key(dormer);
            let walls = placed.walls(self.language).map_err(|mut error| {
                if let Some(least) = self.least_height(dormer, roof) {
                    error.en += &format!(" The front has to be at least {least} mm high.");
                    error.de += &format!(" Die Front muss mindestens {least} mm hoch sein.");
                }
                error
            })?;
            let mut walls = walls.build().map_err(|error| {
                let refused = Message::new(
                    format!(
                        "The front or the cheeks of dormer {id} cannot be built like this. {}",
                        error.en
                    ),
                    format!(
                        "Front oder Wangen von Gaube {id} lassen sich so nicht bauen. {}",
                        error.de
                    ),
                );
                self.too_low(id, roof).unwrap_or(refused)
            })?;
            for part in &mut walls.parts {
                part.element.attributes.group = self.title(self.language);
                part.element.attributes.subgroup =
                    format!("{} {id}", t("Dormer", "Gaube").get(self.language));
            }
            let is_plate = |key: &str| {
                key.starts_with(&format!("w{}/", FRONT.0)) && key.ends_with("/top-plate1")
            };
            let plate = walls.parts.iter().position(|part| is_plate(&part.key));
            let mut seats = Vec::new();
            if let Some((place, plate)) =
                plate.and_then(|place| Some((place, &walls.parts.get(place)?.element)))
            {
                let purlin = ElementId((built.parts.len() + place) as u64);
                let seat = face_towards(plate, DVec3::Z);
                let heel = face_towards(plate, (-shape.uphill).extend(0.0));
                let half = dormer.width / 2.0 - depths(&dormer.layers)[1];
                for (index, member) in framing.members.iter().enumerate() {
                    let is_own = matches!(member.key.what,
                        What::Opening(Gap::Dormer(own), OpeningPart::Rafter(_)) if own == id);
                    let middle = member.axis(frato_roof::End::Start) - shape.foot;
                    let aside = middle.truncate().dot(shape.right).abs();
                    let Some(rafter) = built.parts.get(index) else {
                        continue;
                    };
                    // Those over the cheeks do not reach the front, unless they are wider than the studs.
                    if is_own && aside - member.section.width / 2.0 < half - TOUCH {
                        seats.push(BuiltJoint {
                            key: format!("{}/birdsmouth", rafter.key),
                            params: JointParams::Birdsmouth(Birdsmouth {
                                rafter: ElementId(index as u64),
                                purlin,
                                seat,
                                heel,
                                max_depth: None,
                            }),
                        });
                    }
                }
            }
            for part in &mut walls.parts {
                part.key.insert_str(0, &prefix);
            }
            for joint in &mut walls.joints {
                joint.key.insert_str(0, &prefix);
            }
            // Nobody carries them one by one, and their numbers are those of other walls.
            walls.elements.clear();
            built.append(walls);
            built.joints.extend(seats);
            if dormer.window.is_some() && dormer.opening(&shape)?.is_none() {
                built.notes.push(Message::new(
                    format!("There is no room for a window in the front of dormer {id}."),
                    format!("In der Front von Gaube {id} ist kein Platz für ein Fenster."),
                ));
            }
        }
        Ok(())
    }

    /// The dormers as they are stored, with their place on the roof and what follows from their values.
    pub(crate) fn dormer_views(&self, roof: &Roof) -> Vec<Value> {
        let views = self.placed(roof).map(|placed| {
            let (dormer, shape) = (placed.plan, &placed.shape);
            let mut view = json!(dormer);
            if let Some(view) = view.as_object_mut() {
                if let Some(place) = self.place_of(roof, &dormer.front()) {
                    view.insert("side".into(), json!(self.side_id(place.side)));
                    view.insert("position".into(), json!(place.position));
                    view.insert("up".into(), json!(place.up));
                }
                let areas = placed.areas();
                view.insert("kind".into(), json!(dormer.kind));
                view.insert("side_overhang".into(), json!(dormer.overhang_at_sides()));
                view.insert("tip".into(), json!(shape.top));
                view.insert("depth".into(), json!(shape.depth));
                view.insert("foot".into(), json!(shape.foot.z));
                view.insert("roof_m2".into(), json!(areas.roof / 1.0e6));
                view.insert("cheeks_m2".into(), json!(areas.cheeks / 1.0e6));
                view.insert("front_m2".into(), json!(areas.front / 1.0e6));
                let layers = wall_layers::write(&dormer.layers, self.language);
                view.insert("build_up".into(), json!(layers));
                let window = dormer.opening(shape).ok().flatten();
                let window = window.map(|[width, height, sill]| {
                    json!({ "width": width, "height": height, "sill": sill })
                });
                view.insert("window".into(), json!(window));
            }
            view
        });
        views.collect()
    }
}

/// The middle of the front that is given, by itself or by its ends.
fn middle(args: &Args) -> Option<DVec3> {
    match (args.vector("from"), args.vector("to")) {
        (Some(from), Some(to)) => Some(from.midpoint(to)),
        _ => args.vector("at"),
    }
}

/// The dormer with everything that is given, and the rest as it was or as is usual. A new one has a higher number than
/// `named`, the highest one on kept plans.
fn dormer(
    plan: &RoofPlan,
    known: Option<&DormerPlan>,
    named: u32,
    args: &Args,
) -> Result<(DormerPlan, Option<f64>), CommandError> {
    let roof = plan.roof().map_err(CommandError::Refused)?;
    let mut next = known.cloned().unwrap_or_else(|| {
        let present = plan.dormers.iter().map(|dormer| dormer.id);
        DormerPlan::new(next_number(present.chain([named])))
    });
    let set = |name: &str, value: &mut f64| *value = args.number(name).unwrap_or(*value);
    if let (Some(from), Some(to)) = (args.vector("from"), args.vector("to")) {
        let surface = surface_at(&roof, from.midpoint(to).truncate()).ok_or_else(nowhere)?;
        next.width = (to - from).truncate().perp_dot(surface.uphill).abs();
    } else if args.given("from") || args.given("to") {
        let name = if args.given("from") { "to" } else { "from" };
        return Err(bad(
            name,
            "give both ends of the front",
            "Es fehlt das andere Ende der Front",
        ));
    }
    set("width", &mut next.width);
    set("height", &mut next.height);
    set("overhang", &mut next.overhang);
    let kinds = [
        ("shed", DormerKind::Shed),
        ("gable", DormerKind::Gable),
        ("hip", DormerKind::Hip),
    ];
    let kind = args.choice("kind");
    let kind = kinds.iter().find(|(key, _)| Some(*key) == kind);
    let is_other = kind.is_some_and(|(_, kind)| *kind != next.kind);
    next.kind = kind.map_or(next.kind, |(_, kind)| *kind);
    if args.given("side_overhang") && next.kind == DormerKind::Shed {
        return Err(bad(
            "side_overhang",
            "a shed dormer ends with its cheeks; only a gable or a hipped roof reaches over them",
            "Eine Schleppgaube endet mit ihren Wangen; nur ein Sattel- oder Walmdach steht darüber",
        ));
    }
    next.side_overhang = args.number("side_overhang").or(next.side_overhang);
    if let Some(text) = args.text("layers").filter(|text| !text.trim().is_empty()) {
        let old = std::mem::replace(&mut next.layers, wall_layers::read(text)?);
        if next
            .layers
            .iter()
            .any(|layer| layer.role == LayerRole::Solid)
        {
            return Err(bad(
                "layers",
                "A dormer cannot have solid courses",
                "Massive Schichten sind bei Gauben nicht möglich",
            ));
        }
        wall_layers::carry_fixings(&old, &mut next.layers);
        if !next
            .layers
            .iter()
            .any(|layer| layer.role == LayerRole::Framing)
        {
            return Err(bad(
                "layers",
                "a dormer needs a layer of studs",
                "Eine Gaube braucht eine Schicht aus Ständern",
            ));
        }
    }
    let sizes = ["window_width", "window_height", "sill"];
    let is_sized = sizes.iter().any(|name| args.given(name));
    match args.flag("window") {
        Some(false) => next.window = None,
        Some(true) => next.window = Some(next.window.unwrap_or_default()),
        None if is_sized => next.window = Some(next.window.unwrap_or_default()),
        None => {}
    }
    if let Some(window) = &mut next.window {
        window.width = args.number("window_width").or(window.width);
        window.height = args.number("window_height").or(window.height);
        window.sill = args.number("sill").or(window.sill);
    }
    next.rafter = OwnSection {
        width: args.number("rafter_width").or(next.rafter.width),
        height: args.number("rafter_height").or(next.rafter.height),
    };
    next.double = args.flag("double").unwrap_or(next.double);

    let given = args.number("pitch");
    // With another roof the pitch is another one too.
    let is_usual = known.is_none() || is_other;
    let mut kept_up = None;
    let is_on_side = ["side", "position", "up"]
        .iter()
        .any(|name| args.given(name));
    if let Some(middle) = middle(args) {
        next.place = middle.truncate();
    } else if is_on_side {
        let present = known.and_then(|known| plan.place_of(&roof, &known.front()));
        let side = chosen_side(plan, args)?;
        let side = side.or(present.map(|place| place.side)).ok_or_else(|| {
            bad(
                "side",
                "say on which side of the roof",
                "Es fehlt, auf welcher Seite des Daches",
            )
        })?;
        let rise = Rise::over(plan, &roof, side).ok_or_else(|| {
            bad(
                "side",
                "no roof surface rises from this side",
                "Von dieser Seite steigt keine Dachfläche auf",
            )
        })?;
        // The station belongs to one eaves line, the distance up the slope travels with the dormer.
        let same_side = present.filter(|place| place.side == side);
        let front = next.front();
        let position = args.number("position").or(same_side.map(|p| p.position));
        let position = position.unwrap_or((rise.length - next.width) / 2.0);
        let up = args.number("up").or(present.map(|p| p.up));
        // Without a word about it the dormer lies in the middle of the slope.
        let up = up.unwrap_or_else(|| {
            let steep = rise.lowest_pitch();
            let kept = (!is_usual).then_some(next.pitch);
            let pitch = given.or(kept);
            let pitch = pitch.unwrap_or(usual_pitch(next.kind, steep));
            // One that is too steep is refused for that, not for its place.
            let highest = match next.kind {
                DormerKind::Shed => steep - LEAST_BEND,
                DormerKind::Gable | DormerKind::Hip => 75.0 * PI / 180.0,
            };
            let pitch = pitch.min(highest);
            let length = DormerPlan {
                pitch,
                ..next.clone()
            }
            .reach(steep);
            rise.halfway(&Opening { length, ..front }).max(0.0)
        });
        if !args.given("up") && same_side.is_none() && present.is_some() {
            kept_up = Some(up);
        }
        next.place = rise.checked_middle(&roof, &front, position, up).ok_or_else(|| {
            let side = plan.side_id(side);
            let length = rise.length_up();
            let id = next.id;
            with_distance(CommandError::Refused(Message::new(
                format!("At these distances, dormer {id} does not lie on roof side {side}. The slope is at most {length:.0} mm long."),
                format!("Bei diesen Abständen liegt Gaube {id} nicht auf Dachseite {side}. Die Dachschräge ist höchstens {length:.0} mm lang."),
            )), kept_up)
        })?;
    } else if known.is_none() {
        return Err(bad(
            "from",
            "say where the dormer goes: both ends of its front, the middle of that, or a side",
            "Es fehlt der Ort der Gaube: beide Enden der Front, deren Mitte oder eine Seite",
        ));
    }
    let surface = surface_at(&roof, next.place);
    match (given, surface) {
        (Some(pitch), _) => (next.pitch, next.own_pitch) = (pitch, Some(true)),
        (None, Some(surface)) if is_usual => {
            next.pitch = usual_pitch(next.kind, surface.pitch);
            next.own_pitch = Some(false);
        }
        _ => {}
    }
    Ok((next, kept_up))
}

fn with_distance(mut error: CommandError, kept: Option<f64>) -> CommandError {
    if let (CommandError::Refused(why), Some(up)) = (&mut error, kept) {
        why.en += &format!(
            " The distance up the slope from the eaves was kept at {up:.0} mm. Give a different distance with `up`."
        );
        why.de += &format!(
            " Der Abstand von der Traufe in der Dachschräge blieb bei {up:.0} mm. Mit „traufabstand“ einen anderen Abstand angeben."
        );
    }
    error
}

impl Session {
    pub(crate) fn roof_dormer(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let number = args.count("dormer");
        let number = number.map(|number| u32::try_from(number).unwrap_or(u32::MAX));
        let removes = args.flag("remove") == Some(true);
        if removes && number.is_none() {
            return Err(bad(
                "dormer",
                "say which dormer goes",
                "Es fehlt, welche Gaube entfernt werden soll",
            ));
        }
        let title = Message::new("Dormer", "Gaube");
        self.edit_plans(title, |plans| {
            let home = roof_with(plans, args, (number.map(Gap::Dormer), middle(args)))?;
            let named = plans.named.highest("dormer");
            let mut done = number.unwrap_or_default();
            change_roofs(plans, |plan| {
                if plan.number != home {
                    return Ok(());
                }
                crate::roof_rules::set_trimmer(&mut plan.rules, args);
                if removes {
                    plan.dormers.retain(|dormer| Some(dormer.id) != number);
                    return Ok(());
                }
                let place = plan.dormers.iter().position(|d| Some(d.id) == number);
                let known = place.and_then(|place| plan.dormers.get(place));
                let (next, kept_up) = dormer(plan, known, named, args)?;
                done = next.id;
                match place.and_then(|place| plan.dormers.get_mut(place)) {
                    Some(slot) => *slot = next,
                    None => plan.dormers.push(next),
                }
                // Without timbers nothing else would say that it does not fit.
                has_room(plan, Gap::Dormer(done)).map_err(|why| with_distance(why, kept_up))
            })?;
            Ok(json!({ "dormer": done, "roof": home }))
        })
    }
}
