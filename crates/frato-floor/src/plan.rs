//! What a floor is made from: outline, openings, rules and layers, and whether they can be used.

use frato_geom::{DVec2, Region};
use frato_wall::{ElementLimits, Layer, LayerRole, MAX_JOINTS, SHORTEST_ELEMENT};
use serde::{Deserialize, Serialize};

use crate::area::nexts;
use crate::error::{FloorError, Measure, Result};

/// The longest floor, in both directions.
pub const MAX_EXTENT: f64 = 100_000.0;
pub const MAX_SIDES: usize = 200;
pub const MAX_OPENINGS: usize = 100;
/// More walls under and on one floor than this are refused.
pub const MAX_WALLS: usize = 500;
pub const MAX_LAYERS: usize = 8;
pub const MAX_GIRDERS: usize = 100;
/// More timbers and sheets than this are refused.
pub const MAX_PARTS: usize = 10_000;
/// Allow only round-off when a 300 mm piece is turned into the floor's axes.
pub(crate) const MIN_GIRDER: f64 = 300.0 - 1e-6;
/// The shortest side of an outline.
const MIN_SIDE: f64 = 1.0;
const MAX_COORDINATE: f64 = 1.0e7;
/// Directions that differ by less than this are the same (sine of the angle).
pub(crate) const STRAIGHT: f64 = 1.0e-6;

/// A rectangular section: `width` lies level, `height` stands on it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub width: f64,
    pub height: f64,
}

/// Where the joists stand, from middle to middle.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Spacing {
    /// Always `distance`, counted from one place; the last gap is smaller.
    Grid { distance: f64, from: GridStart },
    /// Equal gaps, as wide as possible up to `largest`, between the joists at the edges.
    Even { largest: f64 },
}

/// Where the grid of joists begins. The first edge is the left one, looking along the joists.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GridStart {
    First,
    Last,
    /// A joist stands in the line through this point, whether it is there or left out.
    Line(DVec2),
}

/// Which joists are two timbers side by side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Double {
    pub joists: bool,
    /// Those along the edges of the floor.
    pub edges: bool,
    /// Those beside openings.
    pub trimmers: bool,
    pub headers: bool,
    /// Those on and beside walls that run along them.
    pub walls: bool,
}

/// The joist that a wall gets which runs along the joists, whether it carries the floor or stands on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlongWalls {
    None,
    /// One in the middle of the wall.
    #[default]
    On,
    /// One on each side of its studs ("Streichbalken").
    Beside,
}

/// Where short timbers stand between the joists, to keep them upright.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Blocking {
    /// At the ends of the joists.
    pub ends: bool,
    /// Over the walls that cross the joists.
    pub walls: bool,
    /// In rows, no further apart than this.
    pub rows: Option<f64>,
    /// `None`: as wide as the joists.
    pub width: Option<f64>,
}

/// How the pieces of a joist meet over a wall.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PieceJoint {
    /// Blunt, in the middle of the wall.
    #[default]
    Butt,
    /// Side by side: every second piece stands aside by its width and both run past the wall.
    Beside,
    /// In one line, with a splice.
    Splice,
}

/// The splice of two pieces in one line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lap {
    /// Half of the height each.
    #[default]
    Level,
    /// Half of the width each.
    Upright,
    Slanted,
}

/// What pieces side by side usually run past each other.
const OVERLAP: f64 = 300.0;
const LEAST_OVERLAP: f64 = 100.0;
const MOST_OVERLAP: f64 = 3000.0;

fn is_usual<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde hands over a reference"
)]
fn is_usual_overlap(value: &f64) -> bool {
    *value == OVERLAP
}

/// What the layer of joists is made of. The defaults are usual ones and no proof of strength.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct JoistRules {
    pub joist: Section,
    pub spacing: Spacing,
    /// A joist along every side of the outline that runs with the joists.
    pub edges: bool,
    pub double: Double,
    /// `None`: as wide as the joists.
    pub header_width: Option<f64>,
    /// A joist that would stand nearer to one with a place of its own moves away by this much.
    pub min_clear: f64,
    /// Joists shorter than this are left out.
    pub shortest: f64,
    pub along_walls: AlongWalls,
    /// A joist longer than this is made of pieces that meet over walls.
    pub longest: f64,
    /// The joists are in pieces over every wall that they cross.
    pub split: bool,
    /// How these pieces meet.
    #[serde(skip_serializing_if = "is_usual")]
    pub joint: PieceJoint,
    /// So far pieces side by side run past each other, unless the wall is wider.
    #[serde(skip_serializing_if = "is_usual_overlap")]
    pub overlap: f64,
    /// What a splice looks like.
    #[serde(skip_serializing_if = "is_usual")]
    pub lap: Lap,
    /// The width of a timber across the ends of the joists.
    pub rim: Option<f64>,
    pub blocking: Blocking,
}

impl JoistRules {
    /// How long a splice is: twice what it halves.
    pub(crate) fn lap_length(&self) -> f64 {
        2.0 * match self.lap {
            Lap::Upright => self.joist.width,
            Lap::Level | Lap::Slanted => self.joist.height,
        }
    }

    /// How many timbers lie side by side along an edge.
    pub(crate) fn edge_count(&self) -> u32 {
        if self.double.edges { 2 } else { 1 }
    }
}

impl Default for JoistRules {
    fn default() -> Self {
        Self {
            joist: Section {
                width: 80.0,
                height: 240.0,
            },
            spacing: Spacing::Grid {
                distance: 625.0,
                from: GridStart::First,
            },
            edges: true,
            double: Double::default(),
            header_width: None,
            min_clear: 50.0,
            shortest: 300.0,
            along_walls: AlongWalls::On,
            longest: 13_000.0,
            split: false,
            joint: PieceJoint::default(),
            overlap: OVERLAP,
            lap: Lap::default(),
            rim: None,
            blocking: Blocking::default(),
        }
    }
}

/// How battens are laid.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Battens {
    pub width: f64,
    /// From middle to middle.
    pub spacing: f64,
}

impl Default for Battens {
    fn default() -> Self {
        Self {
            width: 60.0,
            spacing: 500.0,
        }
    }
}

/// How sheets are laid.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SheetRules {
    pub length: f64,
    pub width: f64,
    /// The long side runs with the joists instead of across them.
    pub along_joists: bool,
    /// The joints of every second row move by this much.
    pub row_offset: f64,
    /// No strip narrower than this is left over at an edge.
    pub smallest_strip: f64,
    /// Joints that run with the joists lie on joists.
    pub joints_on_joists: bool,
}

impl Default for SheetRules {
    fn default() -> Self {
        Self {
            length: 2500.0,
            width: 1250.0,
            along_joists: false,
            row_offset: 625.0,
            smallest_strip: 100.0,
            joints_on_joists: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpeningKind {
    Stairs,
    Chimney,
    Other,
}

/// A rectangle that the floor leaves free.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Opening {
    /// Chosen by the caller and stable over edits; part of the keys.
    pub id: u32,
    pub kind: OpeningKind,
    pub middle: DVec2,
    /// The direction of `length`, which runs with the joists or square to them.
    pub along: DVec2,
    pub length: f64,
    pub width: f64,
    /// Timbers and sheets stay away from the rectangle by this much, on every side.
    pub clear: f64,
}

/// A straight wall that carries the floor or stands on it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Support {
    /// The number of the wall, stable over edits; part of the keys.
    pub id: u32,
    /// The middle of its studs, from end to end.
    pub from: DVec2,
    pub to: DVec2,
    /// The depth of its studs.
    pub width: f64,
    /// From the middle of the studs to the faces of the wall, on the left and on the right of the line.
    pub left: f64,
    pub right: f64,
    /// It stands on the floor and does not carry it.
    #[serde(default)]
    pub on_top: bool,
}

/// How the joists and a girder lie to each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GirderPlace {
    /// The joists lie on it.
    #[default]
    Under,
    /// It lies between them, level at the top, and they hang in it.
    Flush,
}

/// The posts under a girder: at every end that no wall carries, and evenly between.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Posts {
    /// `width` runs with the girder, `height` across it.
    pub section: Section,
    /// No further apart than this, from middle to middle.
    pub spacing: f64,
    /// The height at which they stand. `None`: that of the floor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foot: Option<f64>,
}

/// A beam that carries joists between the walls ("Unterzug").
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Girder {
    /// Chosen by the caller and stable over edits; part of the keys.
    pub id: u32,
    /// Its middle line. It ends at the walls that it would run into.
    pub from: DVec2,
    pub to: DVec2,
    pub section: Section,
    #[serde(default)]
    pub place: GirderPlace,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub posts: Option<Posts>,
}

/// The joists at a joint between two elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AtJoint {
    /// Each element has one, and the joint lies between them.
    #[default]
    Own,
    /// One in the middle of the joint, which belongs to the element before it.
    Shared,
}

/// A joint between two elements that somebody put there.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ElementJoint {
    /// Chosen by the caller and stable over edits; part of the keys.
    pub id: u32,
    /// It runs through this point, along the joists.
    pub at: DVec2,
}

/// How a floor is taken apart into elements that are built and carried one by one.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Division {
    /// Without them it is taken apart only at `joints`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limits: Option<ElementLimits>,
    pub joists: AtJoint,
    /// So far the layers on the joists of one element reach over the joint, onto the joist of the next.
    pub sheet_lap: f64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub joints: Vec<ElementJoint>,
}

impl Division {
    pub fn is_wanted(&self) -> bool {
        self.limits.is_some() || !self.joints.is_empty()
    }
}

/// A level floor.
#[derive(Debug, Clone, PartialEq)]
pub struct Floor {
    /// The edge of the layer of joists in plan, either way round. Side `k` runs from corner `k` to the next.
    pub corners: Vec<DVec2>,
    /// The number of each side, stable over edits; part of the keys.
    pub sides: Vec<u32>,
    /// The direction of the joists. The edges and the joists are counted from the left, looking this way.
    pub along: DVec2,
    /// The height of the underside of the joists.
    pub level: f64,
    pub openings: Vec<Opening>,
    pub walls: Vec<Support>,
    pub girders: Vec<Girder>,
    /// The height at which the posts of girders stand.
    pub foot: f64,
    pub rules: JoistRules,
    /// From the joists upwards.
    pub above: Vec<Layer>,
    /// From the joists downwards.
    pub below: Vec<Layer>,
    /// Between the joists, from their underside upwards. It makes no parts and only counts in the weight.
    pub between: Vec<Layer>,
    pub sheets: SheetRules,
    pub battens: Battens,
    pub division: Division,
}

impl Floor {
    pub(crate) fn header_width(&self) -> f64 {
        self.rules.header_width.unwrap_or(self.rules.joist.width)
    }

    pub(crate) fn check(&self) -> Result<()> {
        self.check_outline()?;
        self.check_rules()?;
        self.check_layers()?;
        self.check_walls()?;
        self.check_girders()?;
        self.check_openings()?;
        self.check_division()
    }

    fn check_division(&self) -> Result<()> {
        let division = &self.division;
        let limits = division.limits.unwrap_or_default();
        let or_any =
            |value: f64, low: f64, high: f64| value == 0.0 || (low..=high).contains(&value);
        let is_sized = or_any(limits.widest, SHORTEST_ELEMENT, MAX_EXTENT)
            && or_any(limits.longest, SHORTEST_ELEMENT, MAX_EXTENT)
            && or_any(limits.heaviest, 1.0, 1.0e6)
            && (0.0..=1000.0).contains(&division.sheet_lap);
        if !is_sized {
            return Err(FloorError::Measure(Measure::Element));
        }
        let joints = &division.joints;
        let is_sound = |(index, joint): (usize, &ElementJoint)| {
            let is_near = joint.at.is_finite() && joint.at.abs().max_element() <= MAX_COORDINATE;
            is_near && !joints.iter().skip(index + 1).any(|o| o.id == joint.id)
        };
        if joints.len() > MAX_JOINTS || !joints.iter().enumerate().all(is_sound) {
            return Err(FloorError::Joints);
        }
        Ok(())
    }

    pub(crate) fn block_width(&self) -> f64 {
        self.rules.blocking.width.unwrap_or(self.rules.joist.width)
    }

    fn check_outline(&self) -> Result<()> {
        let count = self.corners.len();
        if count < 3 {
            return Err(FloorError::TooFewCorners);
        }
        if count > MAX_SIDES {
            return Err(FloorError::TooManySides(count));
        }
        if self.sides.len() != count {
            return Err(FloorError::SideCount {
                corners: count,
                sides: self.sides.len(),
            });
        }
        let values = self.corners.iter().flat_map(|corner| [corner.x, corner.y]);
        for value in values.chain([self.level]) {
            if !value.is_finite() {
                return Err(FloorError::NotFinite);
            }
            if value.abs() > MAX_COORDINATE {
                return Err(FloorError::TooLarge);
            }
        }
        if !self.along.is_finite() || self.along.length() < 1e-9 {
            return Err(FloorError::Direction);
        }
        for ((from, to), side) in nexts(&self.corners).zip(&self.sides) {
            let length = from.distance(to);
            if length < MIN_SIDE {
                return Err(FloorError::ShortSide {
                    side: *side,
                    length,
                });
            }
        }
        // Near the origin, where a small difference is not lost.
        let origin = self.corners.first().copied().unwrap_or_default();
        let near = self.corners.iter().map(|corner| *corner - origin).collect();
        Region::new(near, Vec::new()).map_err(|_| FloorError::Crossing)?;
        Ok(())
    }

    fn check_rules(&self) -> Result<()> {
        let rules = &self.rules;
        let range = |value: f64, low: f64, high: f64| (low..=high).contains(&value);
        let sizes = [
            rules.joist.width,
            rules.joist.height,
            self.header_width(),
            self.block_width(),
            rules.rim.unwrap_or(rules.joist.width),
        ];
        let pieces = if rules.double.joists { 2.0 } else { 1.0 };
        let least = pieces * rules.joist.width + 10.0;
        let (distance, least) = match rules.spacing {
            // An equal gap may be little more than half of the largest.
            Spacing::Even { largest } => (largest, 2.0 * least),
            Spacing::Grid { distance, from } => {
                if let GridStart::Line(point) = from
                    && !(point.is_finite() && point.abs().max_element() <= MAX_COORDINATE)
                {
                    return Err(FloorError::Measure(Measure::GridLine));
                }
                (distance, least)
            }
        };
        let sheets = &self.sheets;
        // The first value of a group that lies outside, with its limits.
        let bad = |values: &[f64], low: f64, high: f64| {
            let value = values
                .iter()
                .copied()
                .find(|value| !range(*value, low, high));
            value.map(|value| (value, low, high))
        };
        let rows = rules
            .blocking
            .rows
            .and_then(|rows| bad(&[rows], 200.0, MAX_EXTENT));
        let battens = bad(&[self.battens.width], 10.0, 1000.0).or_else(|| {
            let (width, spacing) = (self.battens.width, self.battens.spacing);
            bad(&[spacing], width + 10.0, 5000.0)
        });
        let checks = [
            (bad(&sizes, 10.0, 1000.0), Measure::Section),
            (bad(&[distance], least, 5000.0), Measure::Spacing),
            (bad(&[rules.min_clear], 0.0, 1000.0), Measure::MinClear),
            (bad(&[rules.shortest], 0.0, 5000.0), Measure::Shortest),
            (bad(&[rules.longest], 1000.0, MAX_EXTENT), Measure::Longest),
            // A piece between two joints keeps a third of its length for itself.
            (
                bad(
                    &[rules.overlap],
                    LEAST_OVERLAP,
                    (rules.longest / 3.0).floor().min(MOST_OVERLAP),
                ),
                Measure::Overlap,
            ),
            (rows, Measure::Rows),
            (battens, Measure::Battens),
            (
                bad(&[sheets.length, sheets.width], 100.0, 20_000.0),
                Measure::Sheet,
            ),
            (bad(&[sheets.row_offset], 0.0, 20_000.0), Measure::RowOffset),
            (bad(&[sheets.smallest_strip], 0.0, 1000.0), Measure::Strip),
        ];
        match checks
            .into_iter()
            .find_map(|(found, measure)| Some((found?, measure)))
        {
            Some(((value, low, high), measure)) => Err(FloorError::Outside {
                measure,
                value,
                low,
                high,
            }),
            None => Ok(()),
        }
    }

    fn check_layers(&self) -> Result<()> {
        for layers in [&self.above, &self.below] {
            if layers.len() > MAX_LAYERS {
                return Err(FloorError::TooManyLayers);
            }
            for layer in layers {
                if matches!(layer.role, LayerRole::Framing | LayerRole::Solid)
                    || !layer.cross_slope.is_flat()
                {
                    return Err(FloorError::LayerKind);
                }
                if !(layer.thickness > 0.0 && layer.thickness <= 1000.0) {
                    return Err(FloorError::Measure(Measure::Layer));
                }
            }
        }
        Ok(())
    }

    fn check_walls(&self) -> Result<()> {
        if self.walls.len() > MAX_WALLS {
            return Err(FloorError::TooManyWalls);
        }
        for (index, wall) in self.walls.iter().enumerate() {
            let near =
                |point: DVec2| point.is_finite() && point.abs().max_element() <= MAX_COORDINATE;
            let sizes = [wall.width, wall.left, wall.right];
            let is_sound = near(wall.from)
                && near(wall.to)
                && wall.from.distance(wall.to) >= MIN_SIDE
                && sizes.iter().all(|size| (1.0..=5000.0).contains(size))
                && !self
                    .walls
                    .iter()
                    .skip(index + 1)
                    .any(|other| other.id == wall.id);
            if !is_sound {
                return Err(FloorError::Wall(wall.id));
            }
        }
        Ok(())
    }

    fn check_girders(&self) -> Result<()> {
        if self.girders.len() > MAX_GIRDERS {
            return Err(FloorError::TooManyGirders);
        }
        let is_foot = |foot: f64| foot.abs() <= MAX_COORDINATE;
        if !is_foot(self.foot) {
            return Err(FloorError::TooLarge);
        }
        for (index, girder) in self.girders.iter().enumerate() {
            let id = girder.id;
            if self.girders.iter().skip(index + 1).any(|g| g.id == id) {
                return Err(FloorError::DuplicateGirder(id));
            }
            let is_near =
                |point: DVec2| point.is_finite() && point.abs().max_element() <= MAX_COORDINATE;
            let is_sized = |section: Section| {
                let sizes = [section.width, section.height];
                sizes.iter().all(|size| (10.0..=2000.0).contains(size))
            };
            let is_sound = is_near(girder.from)
                && is_near(girder.to)
                && (MIN_GIRDER..=MAX_EXTENT).contains(&girder.from.distance(girder.to))
                && is_sized(girder.section)
                && girder.posts.is_none_or(|posts| {
                    is_sized(posts.section)
                        && (posts.section.width + 10.0..=MAX_EXTENT).contains(&posts.spacing)
                        && posts.foot.is_none_or(is_foot)
                });
            if !is_sound {
                return Err(FloorError::GirderSize(id));
            }
        }
        Ok(())
    }

    fn check_openings(&self) -> Result<()> {
        if self.openings.len() > MAX_OPENINGS {
            return Err(FloorError::TooManyOpenings);
        }
        let along = self.along.normalize_or(DVec2::Y);
        for (index, opening) in self.openings.iter().enumerate() {
            let id = opening.id;
            if self.openings.iter().skip(index + 1).any(|o| o.id == id) {
                return Err(FloorError::DuplicateOpening(id));
            }
            let sizes = [opening.length, opening.width];
            let is_sized = sizes.iter().all(|size| (1.0..=MAX_EXTENT).contains(size))
                && (0.0..=5000.0).contains(&opening.clear);
            if !is_sized || !opening.middle.is_finite() {
                return Err(FloorError::OpeningSize(id));
            }
            let turned = opening.along.normalize_or_zero();
            let is_straight = turned.dot(along).abs() < STRAIGHT;
            let is_square = turned.perp_dot(along).abs() < STRAIGHT;
            if turned.length() < 0.5 || !(is_straight || is_square) {
                return Err(FloorError::OpeningTurned(id));
            }
        }
        Ok(())
    }
}
