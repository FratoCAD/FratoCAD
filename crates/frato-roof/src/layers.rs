//! What lies on, between and below the rafters: boards, sheets, battens. Specification:
//! `docs/specs/roof.md`, section 8. Rows and joints are laid by `frato-floor`, as on a floor.

mod loft;

use std::collections::HashMap;

use frato_floor::SheetRules;
use frato_floor::laying::{
    Bearing, Bound, Field, Lines, Rows, again, backed, every, from_edge, middles, without,
};
use frato_geom::{DVec2, DVec3, Frame, Plane, Region};
use frato_wall::{Layer, LayerRole, PanelRules, StartEdge, row_joints};
pub(crate) use loft::Loft;
use serde::{Deserialize, Serialize};

use crate::bearing::{LONGEST_END, loose_ends};
use crate::division::{Cell, cells};
use crate::error::{Measure, Note, Result, RoofError};
use crate::faces::{Beside, Face, Solid, Taken, faces, slope_of, solids};
use crate::framing::{Around, Connection, End, Framing, Key, Member, Slope};
use crate::meeting::{Abutment, Over, Slant, edges_of, flat, taken};
use crate::openings::{Hole, holes};
use crate::plan::RoofPlan;
use crate::roof::{Roof, inside};
use crate::rules::{FramingRules, Section};
use crate::stick::{clip, polygon_area};

/// Layers above the rafters, and as many between and below them.
pub const MAX_LAYERS: usize = 8;
/// More boards, sheets and battens than this are refused.
pub const MAX_PARTS: usize = 10_000;
/// Of the ends of boards on a timber beside the cheek of a dormer.
const LEAST_SEAT: f64 = 20.0;
/// More walls that end at the roof than this are refused.
const MAX_WALLS: usize = 500;
/// Distances of rafters that differ by less are the same.
const SAME: f64 = 1.0;
/// No shorter piece of a batten is left over at a joint.
const SHORTEST_PIECE: f64 = 300.0;
/// A piece of an edge of a surface that is shorter gets no batten of its own along it.
const SHORTEST_EDGE: f64 = 100.0;
/// Along an edge that climbs less than this along the eaves (sine) no battens end: a ridge, a header.
const LEVEL: f64 = 0.03;
/// An edge that leaves the way of the rafters by less than this (sine) runs with them.
const WITH_RAFTERS: f64 = 1.0e-3;
/// Battens along an edge go on beyond its ends by this much where there is room: what lies on them may end further out.
const PAST: f64 = 50.0;
/// Battens along an edge begin this much behind it, so that rounding leaves them whole.
const BEHIND: f64 = 0.01;
/// A gap over the whole of a line: the batten beside it does for this rafter too.
const ALL: [f64; 2] = [f64::NEG_INFINITY, f64::INFINITY];
/// What such battens are called.
pub(crate) const EDGE: &str = "edge";
/// A plane that takes less than this from a sheet, in millimetres, does not cut it.
const GRAZED: f64 = 0.05;
/// A sheet cut on the slant needs a side of more than this, in square millimetres.
const LEAST_SIDE: f64 = 400.0;
/// Ends of battens that slant by less than the first are square, and by more than the second cut square.
const SLANTS: std::ops::Range<f64> = 0.05..1_000.0;

/// A finished level in world coordinates, or the underside of the ties before lining.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ceiling {
    Collar,
    #[serde(untagged)]
    Level(f64),
}

/// The layers of a roof and how they are laid.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RoofLayers {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ceiling: Option<Ceiling>,
    /// From the rafters upwards.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub above: Vec<Layer>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub between: Vec<Layer>,
    /// From the rafters downwards.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub below: Vec<Layer>,
    pub gauge: Gauge,
    pub battens: Battens,
    pub boards: Boards,
    pub sheets: SheetRules,
    /// From every side of the outline to the inner face of the wall there: so far the layers below reach.
    pub inside: Vec<f64>,
    /// Walls in the house that run up to the roof, seen from above: the layers below end at them too.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub walls: Vec<[DVec2; 4]>,
}

/// Where the battens for the tiles lie, measured on the slope to their upper edges.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gauge {
    /// The greatest one. Without it that of common concrete tiles for the pitch.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub greatest: Option<f64>,
    /// From the eaves to the first batten.
    pub first: f64,
    /// From the last one to the ridge.
    pub last: f64,
}

impl Default for Gauge {
    fn default() -> Self {
        Self {
            greatest: None,
            first: 350.0,
            last: 40.0,
        }
    }
}

impl Gauge {
    /// The greatest gauge for a pitch.
    pub fn at(&self, pitch: f64) -> f64 {
        let usual = match pitch.to_degrees() {
            degrees if degrees < 21.999 => 320.0,
            degrees if degrees < 30.001 => 335.0,
            _ => 345.0,
        };
        self.greatest.unwrap_or(usual)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Battens {
    /// Without it 50 up to a thickness of 30, and 60 above.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    /// The same for counter battens.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counter_width: Option<f64>,
    /// The longest piece.
    pub length: f64,
    /// Of battens below the rafters, from middle to middle.
    pub spacing: f64,
}

impl Default for Battens {
    fn default() -> Self {
        Self {
            width: None,
            counter_width: None,
            length: 5000.0,
            spacing: 500.0,
        }
    }
}

impl Battens {
    fn width_of(&self, thickness: f64, is_across: bool) -> f64 {
        let given = if is_across {
            self.width
        } else {
            self.counter_width
        };
        given.unwrap_or(if thickness <= 30.0 { 50.0 } else { 60.0 })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Boards {
    pub width: f64,
    pub length: f64,
}

impl Default for Boards {
    fn default() -> Self {
        let rules = PanelRules::boards();
        Self {
            width: rules.sheet_width,
            length: rules.sheet_length,
        }
    }
}

/// A layer of [`RoofLayers`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LayerPlace {
    Above(usize),
    Between(usize),
    Below(usize),
}

/// The surface on which a layer lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LaidOn {
    Ceiling,
    Side(Slope),
    /// The number of a dormer, and which surface of its roof it is, from 0.
    Dormer(u32, usize),
}

impl LaidOn {
    /// The slope of the roof itself.
    pub fn slope(self) -> Option<Slope> {
        match self {
            Self::Side(slope) => Some(slope),
            Self::Ceiling | Self::Dormer(..) => None,
        }
    }
}

/// A board or a sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerSheet {
    /// What it is, for example `a0/r3c1`. Unique on its surface.
    pub key: String,
    pub on: LaidOn,
    pub layer: LayerPlace,
    /// The sheet grows from the outline along Z, which points out of the roof.
    pub frame: Frame,
    pub outline: Region,
    pub thickness: f64,
    /// By its place in the list that [`crate::elements`] gives.
    pub element: Option<usize>,
    /// Planes in the world on which it is cut on the slant; the side a normal points to goes.
    pub cuts: Vec<Plane>,
}

/// A batten with square ends, and the cuts at a hip or a valley.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerBatten {
    pub key: String,
    pub on: LaidOn,
    pub layer: LayerPlace,
    /// X runs along it, Z out of the roof. The origin is the corner from which the section grows.
    pub frame: Frame,
    pub section: Section,
    pub length: f64,
    /// Planes in the world; the side a normal points to goes.
    pub cuts: Vec<(End, Plane)>,
    /// By its place in the list that [`crate::elements`] gives.
    pub element: Option<usize>,
}

impl Member {
    /// Only for shadows, not a bearing or a joint. A loose piece can
    /// extend beyond the original end and shift along the slope.
    pub fn purlin_remnant(&self, frame: Frame, section: Section, length: f64) -> Option<Member> {
        let at = self.frame.point_to_local(frame.origin());
        let reach = self.section.height.max(self.section.width);
        (at.x < self.length
            && at.x + length > 0.
            && at.y.abs().max(at.z.abs()) <= reach
            && frame.x().distance(self.frame.x()) < 1e-8
            && frame.z().distance(self.frame.z()) < 1e-8
            && (section.width == self.section.width || section.height == self.section.height))
            .then(|| Member {
                frame,
                section,
                length,
                ..self.clone()
            })
    }
}

/// Lengths and offsets of battens that differ by less are the same.
const EXACT: f64 = 0.001;

/// A batten as it lies in the drawing, or one piece of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BattenPiece {
    pub frame: Frame,
    pub section: Section,
    pub length: f64,
}

/// How far a side is off its old place after its size changed by `change`, which may hold a face or the centre.
fn offset(at: f64, change: f64) -> f64 {
    let held = [0., change / 2., change].map(|by| (at - by).abs());
    held.into_iter().fold(f64::INFINITY, f64::min)
}

impl BattenPiece {
    fn half(&self) -> DVec3 {
        DVec3::new(self.length, self.section.width, self.section.height) / 2.
    }

    pub fn middle(&self) -> DVec3 {
        self.frame.point_to_world(self.half())
    }

    /// The piece that a saw parted from the end of this one, among those sorted by the world X of their origins.
    /// None when two come into question. The blanks overlap at a bevel and stand apart after a saw gap: by up to
    /// one section depth along the axis, never across it. One size may be another since, up to `largest`.
    pub fn sawn_off<T: Copy>(&self, sorted: &[(T, Self)], largest: f64) -> Option<(T, Self)> {
        let end = self.frame.origin() + self.frame.x() * self.length;
        for reach in [EXACT, self.section.height + EXACT] {
            // A changed size moves the corner too, in whatever direction the house lies.
            let slack = reach + self.section.width + self.section.height + largest;
            let from = sorted.partition_point(|(_, p)| p.frame.origin().x < end.x - slack);
            let near = sorted.iter().skip(from);
            let near = near.take_while(|(_, p)| p.frame.origin().x <= end.x + slack);
            let mut fits = near.filter(|(_, next)| {
                let at = self.frame.point_to_local(next.frame.origin());
                let dw = self.section.width - next.section.width;
                let dh = self.section.height - next.section.height;
                // Each one starts further on, so that following them has an end.
                at.x > EXACT
                    && (at.x - self.length).abs() < reach
                    && dw.abs().min(dh.abs()) < EXACT
                    && offset(at.y, dw) < EXACT
                    && offset(at.z, dh) < EXACT
                    && self.frame.x().distance(next.frame.x()) < 1e-8
                    && self.frame.z().distance(next.frame.z()) < 1e-8
            });
            if let Some(next) = fits.next() {
                return fits.next().is_none().then_some(*next);
            }
        }
        None
    }
}

/// All roof layers compete for a loose batten, even for an order for just one roof.
#[derive(Default)]
pub struct BattenCourses<'a> {
    rows: Vec<BattenCourse<'a>>,
}

struct BattenCourse<'a> {
    roof: u32,
    row: &'a LayerBatten,
    face: &'a Roof,
    taken: usize,
}

impl<'a> BattenCourses<'a> {
    pub fn include(&mut self, roof: u32, rows: &'a [LayerBatten], face: &'a Roof) {
        self.rows.extend(rows.iter().map(|row| BattenCourse {
            roof,
            row,
            face,
            taken: 0,
        }));
    }

    /// The nearest row in the same plane and direction, and whether the
    /// piece lies beside it. Coincident copies share identical ends evenly.
    pub fn assign(
        &mut self,
        piece: BattenPiece,
        named: impl Fn(u32, LayerPlace) -> bool,
    ) -> Option<(u32, &'a LayerBatten, bool)> {
        let (frame, size, half) = (piece.frame, piece.section, piece.half());
        let middle = piece.middle();
        let fits = self.rows.iter_mut().filter_map(|course| {
            let row = course.row;
            let at = row.frame.point_to_local(middle) - half;
            if at.x >= row.length - EXACT
                || at.x + piece.length <= EXACT
                || row.frame.x().cross(frame.x()).length() > 1e-8
                || row.frame.z().distance(frame.z()) > 1e-8
            {
                return None;
            }
            let dw = row.section.width - size.width;
            let dh = row.section.height - size.height;
            if offset(at.z, dh) > EXACT
                || ((dw.abs() > EXACT || dh.abs() > EXACT) && !named(course.roof, row.layer))
            {
                return None;
            }
            let gap = offset(at.y, dw);
            let gap = if gap < EXACT { 0. } else { gap };
            // Where the program laid it, the row itself says how far it goes. Beside it the surface does: even a
            // few centimetres beyond the verge is another roof.
            let on_row = gap <= 0. && (0. ..=row.length).contains(&(at.x + half.x));
            let here = on_row
                || course.face.surfaces.iter().any(|surface| {
                    let slope = row.on.slope();
                    slope.is_none_or(|slope| slope_of(surface) == slope) && surface.carries(middle)
                });
            here.then_some((course, gap))
        });
        let (course, gap) =
            fits.min_by(|(a, x), (b, y)| x.total_cmp(y).then_with(|| a.taken.cmp(&b.taken)))?;
        course.taken += 1;
        Some((course.roof, course.row, gap > EXACT))
    }
}

/// The room of a layer on a surface or in one element of it: one between the rafters, that makes no parts or whose
/// battens have something between them. Between the rafters it is as large as it is, but with ends square to the slope.
/// The timbers in it are not taken away.
#[derive(Debug, Clone, PartialEq)]
pub struct Filling {
    pub on: LaidOn,
    pub layer: LayerPlace,
    /// X and Y lie in its underside, Z points out of the roof.
    pub frame: Frame,
    pub outlines: Vec<Region>,
    pub thickness: f64,
    /// In square millimetres. Of one between the rafters what these and other timbers that go all through it leave.
    pub free: f64,
    /// By its place in the list that [`crate::elements`] gives.
    pub element: Option<usize>,
    /// Planes in the world on which it is cut on the slant; the side a normal points to goes.
    pub cuts: Vec<Plane>,
}

/// What a layer needs on one surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerSum {
    pub on: LaidOn,
    pub layer: LayerPlace,
    /// Square millimetres. Between the rafters with these.
    pub area: f64,
    /// Of battens, in millimetres.
    pub length: f64,
}

/// The rows of battens on one surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BattenRows {
    pub on: LaidOn,
    pub pitch: f64,
    pub gauge: f64,
    pub count: usize,
}

/// The parts of all layers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Covering {
    pub sheets: Vec<LayerSheet>,
    pub battens: Vec<LayerBatten>,
    /// Two close lines that take one counter batten; not a missing support.
    pub shared: Vec<LaidOn>,
    /// Additional edge rows that the moved framing cannot carry.
    pub unheld_edges: Vec<LaidOn>,
    /// Between the rafters.
    pub fillings: Vec<Filling>,
    /// Above and below them, of layers without parts and between battens.
    pub spread: Vec<Filling>,
    pub sums: Vec<LayerSum>,
    pub rows: Vec<BattenRows>,
    pub notes: Vec<Note>,
}

impl LayerSheet {
    /// Cuts it on the planes that go through it. False if nothing is left of it.
    fn cut(&mut self, planes: &[Plane]) -> bool {
        let heights = [0.0, self.thickness];
        let mut sides = heights.map(|_| self.outline.outer().to_vec());
        for plane in planes {
            let corners = self.outline.outer().iter();
            let corners = corners.flat_map(|corner| heights.map(|height| corner.extend(height)));
            let beyond = corners.map(|corner| {
                let corner = self.frame.point_to_world(corner);
                plane.signed_distance(corner)
            });
            if beyond.fold(f64::MIN, f64::max) < GRAZED {
                continue;
            }
            let (origin, normal) = (
                self.frame.point_to_local(plane.origin()),
                self.frame.vector_to_local(plane.normal()),
            );
            let steep = normal.truncate().length_squared();
            if steep < GRAZED {
                continue;
            }
            for (side, height) in sides.iter_mut().zip(heights) {
                let back = normal.z * (height - origin.z) / steep;
                let from = origin.truncate() - normal.truncate() * back;
                *side = clip(side, from, normal.truncate());
            }
            self.cuts.push(*plane);
        }
        self.cuts.is_empty() || sides.iter().any(|side| polygon_area(side) > LEAST_SIDE)
    }
}

impl RoofLayers {
    /// From where to where each layer between the rafters lies, seen from their upper edge; none for one that
    /// finds no room. The rafters of a dormer may be lower than what is to lie between them.
    fn heights_between(&self, rafters: f64) -> impl Iterator<Item = Option<(f64, f64)>> {
        self.between.iter().scan(-rafters, |low, layer| {
            let from = *low;
            *low = (from + layer.thickness).min(0.0);
            Some((*low - from > 0.01).then_some((from, *low)))
        })
    }

    /// The same with as much between the rafters as fits there. What finds no room is the last.
    pub(crate) fn fitting(&self, rafters: f64) -> Self {
        let mut next = self.clone();
        let room = self.heights_between(rafters).map_while(|heights| heights);
        let room: Vec<(f64, f64)> = room.collect();
        next.between.truncate(room.len());
        for (layer, (low, high)) in next.between.iter_mut().zip(room) {
            layer.thickness = high - low;
        }
        next
    }

    /// How much timber the ends of boards and battens need beside the cheek of a dormer: as much as a counter batten is
    /// wide, or a seat for the ends of the boards. 0 if there is nothing that ends there.
    pub fn beside_cheeks(&self) -> f64 {
        let is = |role: LayerRole| move |layer: &&Layer| layer.role == role;
        let mut layers = self.above.iter();
        if let Some(counter) = layers.find(is(LayerRole::BattensVertical)) {
            return self.battens.width_of(counter.thickness, false);
        }
        let is_part = |layer: &Layer| layer.role != LayerRole::Membrane;
        if self.above.iter().any(is_part) {
            LEAST_SEAT
        } else {
            0.0
        }
    }

    /// How thick the layers below the rafters are, all together.
    pub fn depth_below(&self) -> f64 {
        self.below.iter().map(|layer| layer.thickness).sum()
    }

    /// Finished surface, including at a station omitted from the framing.
    pub fn finished(&self, rules: &FramingRules, framing: &Framing) -> Option<f64> {
        match self.ceiling? {
            Ceiling::Level(z) => Some(z),
            Ceiling::Collar => {
                let h = match rules.collar_ties?.height {
                    crate::TieHeight::Fixed(z) => z,
                    crate::TieHeight::Purlin => framing.tie_level?,
                };
                Some(h - self.depth_below())
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.ceiling.is_none()
            && self.above.is_empty()
            && self.between.is_empty()
            && self.below.is_empty()
    }

    pub(crate) fn check(&self, rules: &FramingRules) -> Result<()> {
        let all = [&self.above, &self.between, &self.below];
        if all.iter().any(|layers| layers.len() > MAX_LAYERS) {
            return Err(RoofError::TooManyLayers);
        }
        let mut each = all.iter().flat_map(|layers| layers.iter());
        let fills = |layer: &Layer| layer.role == LayerRole::Membrane;
        if each.any(|layer| {
            matches!(layer.role, LayerRole::Framing | LayerRole::Solid)
                || !layer.cross_slope.is_flat()
        }) || !self.between.iter().all(fills)
        {
            return Err(RoofError::LayerKind);
        }
        let range = |value: f64, low: f64, high: f64| (low..=high).contains(&value);
        let some = |value: Option<f64>, low, high| value.is_none_or(|v| range(v, low, high));
        let (gauge, battens, sheets) = (&self.gauge, &self.battens, &self.sheets);
        let mut each = all.iter().flat_map(|layers| layers.iter());
        let checks = [
            (
                each.all(|layer| range(layer.thickness, 0.1, 1000.0)),
                Measure::Layer,
            ),
            (
                some(gauge.greatest, 100.0, 2000.0)
                    && range(gauge.first, 20.0, 2000.0)
                    && range(gauge.last, 0.0, 2000.0),
                Measure::Gauge,
            ),
            (
                some(battens.width, 10.0, 300.0)
                    && some(battens.counter_width, 10.0, 300.0)
                    && range(battens.length, 1000.0, 20_000.0)
                    && range(battens.spacing, 100.0, 2000.0),
                Measure::Batten,
            ),
            (
                range(self.boards.width, 40.0, 1000.0)
                    && range(self.boards.length, 1000.0, 20_000.0),
                Measure::Board,
            ),
            (
                range(sheets.length, 100.0, 20_000.0)
                    && range(sheets.width, 100.0, 20_000.0)
                    && range(sheets.row_offset, 0.0, 20_000.0)
                    && range(sheets.smallest_strip, 0.0, 1000.0),
                Measure::Sheet,
            ),
            (
                self.inside.iter().all(|by| range(*by, 0.0, 2000.0))
                    && self.walls.len() <= MAX_WALLS
                    && self.walls.iter().flatten().all(|corner| corner.is_finite()),
                Measure::Inside,
            ),
        ];
        if let Some((_, measure)) = checks.into_iter().find(|(is_fine, _)| !is_fine) {
            return Err(RoofError::Measure(measure));
        }
        let between: f64 = self.between.iter().map(|layer| layer.thickness).sum();
        if between > rules.rafter.height + 0.01 {
            let by = between - rules.rafter.height;
            return Err(RoofError::LayersBetween { by });
        }
        Ok(())
    }
}

/// Lays the layers: those above the rafters on the surfaces that one sees, the others under the whole of
/// `roof`, which runs on under main roofs. `framing` are its timbers, and `plan` gives the walls; that does not
/// run on.
pub fn cover(
    roof: &Roof,
    plan: &RoofPlan,
    framing: &Framing,
    rules: &FramingRules,
    layers: &RoofLayers,
    around: &Around,
) -> Result<Covering> {
    cover_on(roof, plan, framing, rules, layers, around, &HashMap::new())
}

/// As [`cover`], but with the changes to the rafters made by hand. A missing rafter has
/// no pieces. Do not change the framing itself: the joints and the elements refer to its indices.
pub fn cover_on(
    roof: &Roof,
    plan: &RoofPlan,
    framing: &Framing,
    rules: &FramingRules,
    layers: &RoofLayers,
    around: &Around,
    changed: &HashMap<Key, Vec<Member>>,
) -> Result<Covering> {
    layers.check(rules)?;
    let mut loft = Loft::new(roof, layers, rules, framing)?;
    let (mut out, retained) = cover_into(
        roof,
        plan,
        (framing, changed),
        rules,
        layers,
        around,
        &mut loft,
    )?;
    if let Some(loft) = loft {
        loft.lay(
            (framing, changed),
            retained.as_ref().unwrap_or(framing),
            rules,
            layers,
            &mut out,
        )?;
    }
    Ok(out)
}

pub(crate) fn cover_into(
    roof: &Roof,
    plan: &RoofPlan,
    (framing, changed): (&Framing, &HashMap<Key, Vec<Member>>),
    rules: &FramingRules,
    layers: &RoofLayers,
    around: &Around,
    loft: &mut Option<Loft>,
) -> Result<(Covering, Option<Framing>)> {
    let mut out = Covering::default();
    if layers.is_empty() {
        return Ok((out, None));
    }
    around.abutments.iter().try_for_each(Abutment::check)?;
    let seen = roof.ending_at(around.abutments)?;
    let holes = holes(roof, rules, around.openings, around.dormers)?;
    let beside = beside(&seen, &holes, layers, rules, around)?;

    let cells = cells(roof, framing, around.joints);
    let original = framing;
    let retained = on_site(framing, changed)?;
    let framing = retained.as_ref().unwrap_or(framing);
    let has_inner = !(layers.between.is_empty() && layers.below.is_empty());
    let timbers = if has_inner {
        solids(framing, |_| true)
    } else {
        Vec::new()
    };
    // On a dormer the boards close the valley up to the tip.
    let is_mitred = around.abutments.iter().any(|main| main.at_opening);
    let mut widest = 0.0_f64;
    let mut lay = |on: LaidOn,
                   face: Face,
                   holes: Vec<&Hole>,
                   inner: Option<Inner>,
                   loft: &mut Option<Loft>| {
        let Inner {
            rafters,
            house,
            ends,
        } = inner.unwrap_or_default();
        let numbered = cells.iter().enumerate();
        let own = numbered.filter(|(_, cell)| on.slope() == Some(cell.slope));
        let mut cells: Vec<Option<(usize, &Cell)>> = own.map(Some).collect();
        if cells.is_empty() {
            cells.push(None);
        }
        let lines = face.lines(framing, &holes);
        let numbers = LineNumbers::of(|m| face.rafter_line(m), original, changed, &lines);
        let mut laying = Laying {
            on,
            cells,
            lines,
            numbers,
            holes,
            face,
            timbers: &timbers,
            rafters,
            layers,
            house,
            ends,
            is_mitred,
            bend: None,
            level: None,
            out: &mut out,
        };
        if inner.is_none() {
            widest = widest.max(laying.widest_gap());
            return laying.above();
        }
        if let Some(loft) = loft {
            loft.turn(&mut laying)?;
        }
        laying.between()?;
        laying.below()
    };
    for face in faces(&seen, &beside)? {
        // A dormer stands on the surface, and is no hole in it.
        let own = holes.iter().filter(|hole| {
            let surface = roof.surfaces.get(hole.surface);
            hole.dormer.is_none() && surface.is_some_and(|s| slope_of(s) == face.slope)
        });
        let own = own.collect();
        lay(LaidOn::Side(face.slope), face, own, None, loft)?;
    }
    // Where it ends at another roof no wall of its own is in the way.
    let mut inside = layers.inside.clone();
    for main in around.abutments {
        if let Some(by) = inside.get_mut(main.side) {
            *by = 0.0;
        }
    }
    let house = plan.running_on(around.abutments)?.house(&inside);
    let corners = &plan.outline.corners;
    let ends = around.abutments.iter().map(|main| main.end_inside(corners));
    let ends = ends.collect::<Result<Vec<Plane>>>()?;
    let whole = if has_inner {
        faces(roof, &Beside::default())?
    } else {
        Vec::new()
    };
    for face in whole {
        let own = holes.iter();
        let own = own.filter(|hole| face.surfaces.contains(&hole.surface));
        let own = own.collect();
        let inner = Inner {
            rafters: rules.rafter.height,
            house: Some(&house),
            ends: &ends,
        };
        lay(LaidOn::Side(face.slope), face, own, Some(inner), loft)?;
    }
    let mut own_roofs = Covering::default();
    for hole in &holes {
        let Some((dormer, shape)) = &hole.dormer else {
            continue;
        };
        let main = roof.surfaces.get(hole.surface);
        let main = main.ok_or(RoofError::Unsolved)?;
        if let Some(own) = dormer.side_roof(main, shape, rules)? {
            own_roofs.append(own.covering(
                dormer.id,
                layers,
                dormer.studs + dormer.lining,
                loft,
                changed,
            )?);
            continue;
        }
        let small = dormer.roof(shape);
        let on_roof = Beside {
            others: vec![(Slant::of(main), vec![flat(&main.polygon)])],
            ..Beside::default()
        };
        for (number, face) in faces(&small, &on_roof)?.into_iter().enumerate() {
            lay(
                LaidOn::Dormer(dormer.id, number),
                face,
                Vec::new(),
                None,
                loft,
            )?;
        }
        if !has_inner {
            continue;
        }
        let at_header = Beside {
            ends: vec![dormer.header(shape)?],
            ..Beside::default()
        };
        let room = dormer.room(shape);
        for (number, face) in faces(&small, &at_header)?.into_iter().enumerate() {
            let on = LaidOn::Dormer(dormer.id, number);
            let inner = Inner {
                rafters: shape.rafter.height,
                house: Some(&room),
                ends: &[],
            };
            lay(on, face, Vec::new(), Some(inner), loft)?;
        }
    }
    if !changed.is_empty() {
        check_seats(&mut out, layers, original, framing, changed);
    }
    out.append(own_roofs);
    let between: f64 = layers.between.iter().map(|layer| layer.thickness).sum();
    for (dormer, shape) in holes.iter().filter_map(|hole| hole.dormer.as_ref()) {
        if between > shape.rafter.height + 0.01 {
            let heights = layers.heights_between(shape.rafter.height);
            let left_out = layers.between.iter().zip(heights);
            let left_out = left_out.filter(|(_, heights)| heights.is_none());
            let name = |layer: &Layer| format!("{} {}", layer.name, layer.thickness);
            out.notes.push(Note::LowDormerRafters {
                dormer: dormer.id,
                height: shape.rafter.height,
                between,
                left_out: left_out.map(|(layer, _)| name(layer)).collect(),
            });
        }
    }
    // The roof of a dormer is looked at together with the one it stands on.
    if !is_mitred {
        out.notes.extend(loose_ends(framing, &out, layers));
    }
    for layer in &layers.above {
        let carries = if layer.thickness <= 30.0 {
            800.0
        } else {
            1000.0
        };
        let is_weak = layer.thickness <= 40.0 && widest > carries + SAME;
        if layer.role == LayerRole::BattensHorizontal && is_weak {
            out.notes.push(Note::WeakBattens {
                thickness: layer.thickness,
                carries,
                widest,
            });
        }
    }
    Ok((out, retained))
}

/// A blank can project into the field even when the plumb cut has taken
/// all the wood there. Test the seat of the pieces on the changed rows.
fn check_seats(
    out: &mut Covering,
    layers: &RoofLayers,
    original: &Framing,
    framing: &Framing,
    changed: &HashMap<Key, Vec<Member>>,
) {
    let shifted = changed.values().flatten().collect::<Vec<_>>();
    let former = original
        .members
        .iter()
        .filter(|m| changed.contains_key(&m.key));
    let supports = solids(framing, |m| m.role.carries_roof());
    out.battens.retain(|batten| {
        let LayerPlace::Above(index) = batten.layer else {
            return true;
        };
        let Some(layer) = layers.above.get(index) else {
            return true;
        };
        if layer.role != LayerRole::BattensVertical {
            return true;
        }
        let edge = batten
            .key
            .rsplit('/')
            .next()
            .is_some_and(|key| key.starts_with(EDGE));
        let frame = batten.frame;
        let width = batten.section.width;
        let beside = |m: &Member| {
            let at = frame.point_to_local(m.frame.origin()).y;
            let across = at + m.section.width * frame.y().dot(m.frame.y());
            m.frame.x().dot(frame.x()).abs() > 1.0 - 1e-9
                && m.frame.z().distance(frame.z()) < 1e-8
                && at.min(across) < width + LONGEST_END
                && at.max(across) > -LONGEST_END
        };
        // Do not reconsider unrelated edges of dormers or adjoining slopes.
        if edge {
            if !former.clone().any(beside) {
                return true;
            }
        } else if !shifted.iter().any(|m| beside(m)) {
            return true;
        }
        let top = -layers
            .above
            .iter()
            .take(index)
            .map(|l| l.thickness)
            .sum::<f64>();
        let along = [0.0, batten.length];
        let seat = [top - 0.01, top + 0.01];
        let held = supports
            .iter()
            .any(|timber| timber.under(&frame, along, [0.0, width], seat).is_some());
        if edge && !held {
            out.unheld_edges.push(batten.on);
        }
        if !held
            && let Some(sum) = out
                .sums
                .iter_mut()
                .find(|sum| sum.on == batten.on && sum.layer == batten.layer)
        {
            sum.length = (sum.length - batten.length).max(0.0);
        }
        held
    });
}

/// The layers need only the members and their plane cuts. The cuts move in the
/// member's frame, just as when the carpenter moves it by hand.
fn on_site(framing: &Framing, changed: &HashMap<Key, Vec<Member>>) -> Result<Option<Framing>> {
    if changed.is_empty() {
        return Ok(None);
    }
    let mut kept = Framing::default();
    let mut indices = Vec::with_capacity(framing.members.len());
    for member in &framing.members {
        let Some(pieces) = changed.get(&member.key) else {
            indices.push(Some(kept.members.len()));
            kept.members.push(member.clone());
            continue;
        };
        indices.push((!pieces.is_empty()).then_some(kept.members.len()));
        for piece in pieces {
            let mut own = member.clone();
            own.frame = piece.frame;
            own.length = piece.length;
            own.section = piece.section;
            kept.members.push(own);
        }
    }
    for cut in &framing.connections {
        let Connection::PlaneCut {
            member,
            plane,
            reason,
        } = *cut
        else {
            continue;
        };
        let Some(&Some(index)) = indices.get(member) else {
            continue;
        };
        let Some((was, now)) = framing.members.get(member).zip(kept.members.get(index)) else {
            continue;
        };
        let plane = if was.frame == now.frame {
            plane
        } else {
            let at = was.frame.point_to_local(plane.origin());
            let normal = was.frame.vector_to_local(plane.normal());
            Plane::new(
                now.frame.point_to_world(at),
                now.frame.vector_to_world(normal),
            )?
        };
        kept.connections.push(Connection::PlaneCut {
            member: index,
            plane,
            reason,
        });
    }
    Ok(Some(kept))
}

/// Lays the insulation between the studs of the gable over the header behind a dormer, and the lining on it. They are
/// `depth` thick and end in the plane of the face. `hips` go through the lining.
pub(crate) fn cover_back(
    (face, hips): (Face, &[Solid]),
    framing: &Framing,
    layers: &RoofLayers,
    depth: f64,
    cap: Option<f64>,
    out: &mut Covering,
) -> Result<()> {
    let mut laying = Laying {
        on: LaidOn::Side(face.slope),
        cells: vec![None],
        lines: face.lines(framing, &[]),
        numbers: LineNumbers::default(),
        holes: Vec::new(),
        face,
        timbers: hips,
        rafters: depth,
        layers,
        house: None,
        ends: &[],
        is_mitred: false,
        bend: cap
            .map(|z| Plane::new(DVec3::Z * z, DVec3::Z))
            .transpose()?,
        level: None,
        out,
    };
    laying.between()?;
    laying.below()
}

/// What ends the layers above the rafters, besides the lines of the roof itself: the roofs that it ends at, and
/// what stands on it, side roofs and dormers.
fn beside(
    seen: &Roof,
    holes: &[Hole],
    layers: &RoofLayers,
    rules: &FramingRules,
    around: &Around,
) -> Result<Beside> {
    let mut out = Beside::default();
    let mains = around.abutments.iter();
    out.others = mains
        .map(|a| (a.surface(), vec![a.outline.clone()]))
        .collect();
    let top: f64 = layers.above.iter().map(|layer| layer.thickness).sum();
    let beyond = |over: &Over| (over.surface, over.outline.clone());
    let (mut others, mut bodies) = (Vec::new(), Vec::new());
    let mut take = |index: usize,
                    over: &[Over],
                    held: &[Vec<DVec2>],
                    room: (f64, f64),
                    layer: Option<(f64, f64)>| {
        let surface = seen.surfaces.get(index);
        let outlines = surface.map(|surface| taken(surface, (over, held), room));
        let outlines = outlines.into_iter().flatten();
        out.taken.extend(outlines.map(|outline| Taken {
            surface: index,
            outline,
            layer,
        }));
    };
    for cover in around.covers {
        cover.check()?;
        for (index, surface) in seen.surfaces.iter().enumerate() {
            if cover.lies_on(surface) {
                take(index, &cover.over, &cover.held, (cover.rafters, top), None);
                others.extend(cover.over.iter().map(beyond));
            }
        }
    }
    for (dormer, shape) in holes.iter().filter_map(|hole| hole.dormer.as_ref()) {
        let mut surfaces = seen.surfaces.iter().enumerate();
        let own = surfaces.find(|(_, own)| inside(&own.polygon, dormer.place));
        if let Some((index, own)) = own {
            let small = dormer.standing(own, shape, rules, top)?;
            others.extend(small.over.iter().map(beyond));
            let Some(ridged) = small.ridged else {
                take(index, &small.over, &small.held, (0.0, top), None);
                continue;
            };
            // Every layer goes on under the overhang as far as it finds room: sheets in between the timbers, since the
            // surface has to be closed up to the valley, and battens up to them.
            bodies.extend(ridged.bodies.into_iter().map(|body| (index, body)));
            let mut high = 0.0;
            for layer in &layers.above {
                let low = high;
                high += layer.thickness;
                let on = Some((low, high));
                take(index, &[], &small.held, (0.0, 0.0), on);
                if matches!(
                    layer.role,
                    LayerRole::BattensHorizontal | LayerRole::BattensVertical
                ) {
                    take(index, &small.over, &[], (ridged.rafters, top), on);
                }
            }
        }
    }
    out.others.extend(others);
    out.bodies = bodies;
    Ok(out)
}

/// What the layers between and below the rafters need to know.
#[derive(Clone, Copy, Default)]
struct Inner<'a> {
    /// How high the rafters are.
    rafters: f64,
    /// The room within the walls; none where the surface ends there anyway.
    house: Option<&'a [DVec2]>,
    /// Planes that end them; what the normals point to goes.
    ends: &'a [Plane],
}

/// A row number belongs to the rafter line in the recipe, not to the
/// sorted position of the surviving timber. A second, displaced piece
/// gets a spare number beyond all the original lines.
#[derive(Default)]
struct LineNumbers {
    original: Vec<f64>,
    current: Vec<usize>,
    coincident: usize,
}

impl LineNumbers {
    fn of(
        station: impl Fn(&Member) -> Option<f64>,
        framing: &Framing,
        changed: &HashMap<Key, Vec<Member>>,
        lines: &Lines,
    ) -> Self {
        if changed.is_empty() {
            return Self::default();
        }
        let rows = framing
            .members
            .iter()
            .filter_map(|m| Some((station(m)?, m)));
        let mut rows: Vec<_> = rows.collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut original: Vec<f64> = Vec::new();
        let mut current = vec![None; lines.len()];
        let mut coincident = 0;
        for (middle, member) in rows {
            if original.last().is_none_or(|last| middle - *last >= SAME) {
                original.push(middle);
            }
            let number = original.len() - 1;
            let pieces = changed
                .get(&member.key)
                .map_or(std::slice::from_ref(member), Vec::as_slice);
            for (i, at) in pieces.iter().filter_map(&station).enumerate() {
                let index = lines.partition_point(|(x, _)| *x < at - SAME);
                if lines
                    .get(index)
                    .is_none_or(|(x, _)| (*x - at).abs() >= SAME)
                {
                    continue;
                }
                if let Some(slot) = current.get_mut(index)
                    && i == 0
                {
                    if slot.is_some_and(|n| n != number) {
                        coincident += 1;
                    }
                    if slot.is_none() || (at - middle).abs() < SAME {
                        *slot = Some(number);
                    }
                }
            }
        }
        let mut used = std::collections::BTreeSet::new();
        let current = current
            .into_iter()
            .enumerate()
            .map(|(i, n)| n.filter(|n| used.insert(*n)).unwrap_or(original.len() + i))
            .collect();
        Self {
            original,
            current,
            coincident,
        }
    }
}

struct Laying<'a> {
    on: LaidOn,
    /// The elements of the slope with their numbers, or none for a slope in one piece.
    cells: Vec<Option<(usize, &'a Cell)>>,
    face: Face,
    holes: Vec<&'a Hole>,
    /// The middles of the rafters.
    lines: Lines,
    numbers: LineNumbers,
    timbers: &'a [Solid],
    /// How high the rafters are.
    rafters: f64,
    layers: &'a RoofLayers,
    house: Option<&'a [DVec2]>,
    ends: &'a [Plane],
    /// Its sheets are cut on the slant at other surfaces, not square.
    is_mitred: bool,
    bend: Option<Plane>,
    level: Option<&'a Loft>,
    out: &'a mut Covering,
}

/// A layer on one slope.
struct Course<'a> {
    layer: &'a Layer,
    place: LayerPlace,
    /// Its underside, seen from the upper edge of the rafters.
    low: f64,
    /// Comes before the names of its parts.
    name: String,
    row_numbers: Vec<usize>,
    element: Option<usize>,
    /// Planes on which its sheets are cut on the slant.
    mitres: Vec<Plane>,
}

impl<'a> Course<'a> {
    /// `name`: of the layer, and of the room below the rafters.
    fn new(
        (layer, place, low): (&'a Layer, LayerPlace, f64),
        cell: Option<(usize, &Cell)>,
        (name, room): (String, String),
    ) -> Self {
        let step = |(_, cell): (usize, &Cell)| match cell.name.as_str() {
            "" => String::new(),
            name => format!("{name}/"),
        };
        Self {
            layer,
            place,
            low,
            name: format!("{name}/{}{room}", cell.map(step).unwrap_or_default()),
            row_numbers: Vec::new(),
            element: cell.map(|(number, _)| number),
            mitres: Vec::new(),
        }
    }
}

impl<'a> Laying<'a> {
    fn field(&self, heights: (f64, f64), is_mitred: bool) -> Field {
        let holes = self.holes.iter().map(|hole| self.face.hole(hole, heights));
        let holes: Vec<Vec<DVec2>> = holes.collect();
        self.face.field(heights, is_mitred).without(&holes)
    }

    /// Within the walls.
    fn indoors(&self, heights: (f64, f64)) -> Field {
        if let Some(level) = self.level {
            return level.field(heights.1 + self.rafters);
        }
        let mut field = self.field(heights, false);
        if let Some(bend) = self.bend {
            field = field.without(&[self.face.before(&bend, heights.1)]);
        }
        self.within_house(field, heights)
    }

    fn patches(&self, field: Field, height: f64) -> [Field; 2] {
        match self.level {
            Some(level) => level.patches(field, height + self.rafters),
            None => [field, Field::default()],
        }
    }

    fn bevels(&self, field: &Field, high: f64) -> Vec<Plane> {
        if let Some(level) = self.level {
            return level.cuts(field, high);
        }
        self.bend.into_iter().collect()
    }

    fn within_house(&self, mut field: Field, heights: (f64, f64)) -> Field {
        for height in [heights.0, heights.1] {
            let walls = self.layers.walls.iter();
            let walls = walls.map(|wall| self.face.seen(wall, height));
            let ends = self.ends.iter().map(|end| self.face.before(end, height));
            let gone: Vec<Vec<DVec2>> = walls.chain(ends).collect();
            if let Some(house) = self.house {
                field = field.within(&[self.face.seen(house, height)]);
            }
            field = field.without(&gone);
        }
        field
    }

    /// The largest distance between two rafters next to each other.
    fn widest_gap(&self) -> f64 {
        let nexts = self.lines.iter().skip(1);
        let gaps = self.lines.iter().zip(nexts).map(|((a, _), (b, _))| b - a);
        gaps.fold(0.0, f64::max)
    }

    fn sum(&mut self, place: LayerPlace, area: f64, length: f64) {
        self.out.sums.push(LayerSum {
            on: self.on,
            layer: place,
            area,
            length,
        });
    }

    fn rafters(&self) -> Bearing {
        Bearing {
            is_across: false,
            lines: self.lines.clone(),
            breaks: Vec::new(),
        }
    }

    /// Where an element begins and ends in the plane of the slope.
    fn ends(&self, cell: &Cell) -> [f64; 2] {
        let origin = self.face.frame.x().dot(self.face.frame.origin());
        cell.x.map(|at| at - origin)
    }

    /// What of a layer between two heights belongs to an element. `over`: so far the battens on rafters that two
    /// elements share reach over their middles, at its beginning and at its end.
    fn part(
        &self,
        whole: &Field,
        cell: Option<(usize, &Cell)>,
        heights: (f64, f64),
        over: [f64; 2],
    ) -> Field {
        let Some((_, cell)) = cell else {
            return whole.clone();
        };
        let [from, to] = self.ends(cell);
        let more = |is_shared: bool, over: f64| if is_shared { over } else { 0.0 };
        let from = from + more(cell.is_shared[0], over[0]);
        let to = to + more(cell.is_shared[1], over[1]);
        let (low, high) = (whole.low - DVec2::ONE, whole.high + DVec2::ONE);
        let (from, to) = (from.clamp(low.x, high.x), to.clamp(low.x, high.x));
        let strip = [(from, low.y), (to, low.y), (to, high.y), (from, high.y)];
        let mut part = whole.within(&[strip.map(DVec2::from).to_vec()]);
        part.low.x = whole.low.x.max(from);
        part.high.x = whole.high.x.min(to);
        if cell.parts.is_empty() {
            return part;
        }
        let height = f64::midpoint(heights.0, heights.1);
        let parts = cell.parts.iter();
        let parts = parts.map(|outline| self.face.seen(outline, height));
        let parts: Vec<Vec<DVec2>> = parts.collect();
        part.only(|room| {
            let shares = parts.iter().map(|part| {
                let own = room.within(std::slice::from_ref(part));
                own.area()
            });
            let shares = shares.enumerate();
            let most = shares.reduce(|best, own| if own.1 > best.1 { own } else { best });
            most.is_some_and(|(index, _)| index == cell.part)
        })
    }

    /// The middles of battens on the rafters of an element, and the number of the first. They do not reach over its
    /// joints, but for one on a rafter that lies in the middle of a joint.
    fn on_rafters(&self, cell: Option<(usize, &Cell)>, width: f64) -> (usize, Lines) {
        let Some((_, cell)) = cell else {
            return (0, self.lines.clone());
        };
        let [from, to] = self.ends(cell);
        let before = self.lines.iter();
        let before = before.take_while(|(line, _)| *line <= from + SAME).count();
        let own = self.lines.iter().skip(before);
        let own = own.take_while(|(line, _)| *line <= to + SAME);
        let own = own.map(|(line, gaps)| {
            let mut middle = *line;
            if !(cell.is_shared[1] && (line - to).abs() < SAME) {
                middle = middle.min(to - width / 2.0);
            }
            (middle.max(from + width / 2.0), gaps.clone())
        });
        (before, own.collect())
    }

    /// The same for the battens of a layer in a field. Where two rafters stand closer than a batten is wide and both
    /// would get one, one does for both: between their middles, or as near to that as an opening beside them lets it
    /// pass. The layers on it have their joints there.
    fn share_battens(
        &mut self,
        field: &Field,
        cell: Option<(usize, &Cell)>,
        course: &mut Course,
    ) -> Result<Lines> {
        let width = self.batten_width(course.layer.thickness, false);
        let (before, mut lines) = self.on_rafters(cell, width);
        let (start, end) = cell.map_or((0, self.numbers.original.len()), |(_, cell)| {
            let [from, to] = self.ends(cell);
            let before = |x: f64| self.numbers.original.partition_point(|at| *at <= x + SAME);
            (before(from), before(to))
        });
        course.row_numbers = self
            .numbers
            .current
            .iter()
            .skip(before)
            .take(lines.len())
            .enumerate()
            .map(|(i, &n)| {
                if (start..end).contains(&n) {
                    n - start
                } else {
                    end - start + i
                }
            })
            .collect();
        let above = matches!(course.place, LayerPlace::Above(_));
        if above && before == 0 {
            self.out
                .shared
                .extend(std::iter::repeat_n(self.on, self.numbers.coincident));
        }
        let end = cell.and_then(|(_, cell)| cell.is_shared[1].then(|| self.ends(cell)[1]));
        let mut last = 0;
        for next in 1..lines.len() {
            let (Some(a), Some(b)) = (lines.get(last), lines.get(next)) else {
                break;
            };
            let beside = if b.0 - a.0 < width - SAME {
                laid(field, b, width)?
            } else {
                Vec::new()
            };
            if longest(&common(&laid(field, a, width)?, &beside)) < SAME {
                if b.1.first() != Some(&ALL) {
                    last = next;
                }
                continue;
            }
            if above {
                self.out.shared.push(self.on);
            }
            // Bare is only what has no timber below either.
            let gaps = common(&a.1, &b.1);
            let places = if end.is_some_and(|end| (b.0 - end).abs() < SAME) {
                vec![b.0]
            } else {
                between(field, (a.0, b.0), width)
            };
            let mut best = (0.0, (b.0, gaps.clone()));
            for place in places {
                let line = (place, gaps.clone());
                let parts = laid(field, &line, width)?;
                let length: f64 = parts.iter().map(|[from, to]| to - from).sum();
                if length > best.0 + SAME {
                    best = (length, line);
                }
            }
            let none = (best.1.0, vec![ALL]);
            for (index, line) in [(last, best.1), (next, none)] {
                if let Some(own) = lines.get_mut(index) {
                    own.clone_from(&line);
                }
                if let Some(own) = self.lines.get_mut(before + index) {
                    *own = line;
                }
            }
        }
        Ok(lines)
    }

    /// Half of the width of battens on the rafters; nothing for any other layer.
    fn over(&self, layer: &Layer) -> f64 {
        match layer.role {
            LayerRole::BattensVertical => self.batten_width(layer.thickness, false) / 2.0,
            _ => 0.0,
        }
    }

    fn above(&mut self) -> Result<()> {
        let mut bearing = self.rafters();
        let (mut low, mut number) = (0.0, 0);
        for (index, layer) in self.layers.above.iter().enumerate() {
            let high = low + layer.thickness;
            let is_sheets = matches!(layer.role, LayerRole::Panel | LayerRole::Boards);
            let is_mitred = self.is_mitred && is_sheets;
            let whole = self.field((low, high), is_mitred);
            let place = LayerPlace::Above(index);
            if self.is_mitred {
                let wide = self.field((low, high), true);
                self.spread((layer, place), &wide, (low, high), &self.face.mitres())?;
            } else {
                self.spread((layer, place), &whole, (low, high), &[])?;
            }
            let mut length = 0.0;
            // Counted once for the slope, so that the rows of its elements meet.
            let rows = match layer.role {
                LayerRole::BattensHorizontal => across(&self.gauge(&whole, layer.thickness)),
                _ => Bearing::default(),
            };
            for cell in self.cells.clone() {
                let name = (format!("a{index}"), String::new());
                let mut course = Course::new((layer, place, low), cell, name);
                if is_mitred {
                    course.mitres = self.face.mitres();
                }
                let over = self.over(layer);
                let field = self.part(&whole, cell, (low, high), [over; 2]);
                match layer.role {
                    LayerRole::Panel | LayerRole::Boards => {
                        self.sheets(&field, &course, &bearing, number)?;
                    }
                    LayerRole::BattensHorizontal => {
                        length += self.battens(&field, &course, &rows.lines, true)?;
                    }
                    LayerRole::BattensVertical => {
                        let lines = self.share_battens(&field, cell, &mut course)?;
                        // Those along the edges end at a joint, or beside the one that lies in its middle.
                        let own = self.part(&whole, cell, (low, high), [over, 0.0]);
                        let fields = (&whole, &own, &field);
                        let (along, field) =
                            self.along_edges(fields, &course, &lines, 2.0 * over)?;
                        length += along + self.battens(&field, &course, &lines, false)?;
                    }
                    LayerRole::Solid | LayerRole::Framing | LayerRole::Membrane => {}
                }
            }
            if layer.role == LayerRole::BattensHorizontal {
                // A row that would be too short at the tip of a surface is not made.
                let places: Vec<f64> = rows.lines.iter().map(|(line, _)| *line).collect();
                let width = self.batten_width(layer.thickness, true);
                let mut laid = whole.strips(&places, width, true)?;
                laid.dedup_by_key(|strip| strip.number);
                if let Some(rows) = self.out.rows.last_mut() {
                    rows.count = laid.len();
                }
            }
            match layer.role {
                LayerRole::Panel | LayerRole::Boards => number += 1,
                LayerRole::BattensHorizontal => bearing = rows,
                LayerRole::BattensVertical => bearing = self.rafters(),
                LayerRole::Solid | LayerRole::Framing | LayerRole::Membrane => {}
            }
            self.sum(place, whole.area(), length);
            low = high;
        }
        Ok(())
    }

    fn between(&mut self) -> Result<()> {
        for (index, heights) in self.layers.heights_between(self.rafters).enumerate() {
            let Some((low, high)) = heights else {
                continue;
            };
            let place = LayerPlace::Between(index);
            let whole = self.indoors((low, high));
            let up = self.face.frame.z() * low;
            // It ends at upright faces, so in the middle of its height it is as long as it is on an average.
            let middle = f64::midpoint(low, high);
            let room = self.indoors((middle, middle));
            // Only the fold needs a longer blank. Keep the existing mean
            // length at plumb walls and shafts even when the fold is far away.
            let blank = self.bend.map(|bend| {
                let at = (middle, middle);
                let inside = self.within_house(self.field(at, false), at);
                inside.without(&[self.face.before(&bend, high)])
            });
            let through = self.timbers.iter().filter_map(|timber| {
                self.face.shadow(timber, (low, low + 1.0))?;
                self.face.shadow(timber, (high - 1.0, high))
            });
            let through: Vec<Vec<DVec2>> = through.collect();
            for cell in self.cells.clone() {
                let own = self.part(&room, cell, (middle, middle), [0.0; 2]);
                let blank = if let Some(blank) = &blank {
                    self.part(blank, cell, (middle, middle), [0.0; 2])
                } else if self.level.is_some() {
                    self.part(&whole, cell, (low, high), [0.0; 2])
                } else {
                    own.clone()
                };
                for (blank, own) in self
                    .patches(blank, high)
                    .into_iter()
                    .zip(self.patches(own, middle))
                {
                    let outlines = blank.regions()?;
                    if outlines.is_empty() {
                        continue;
                    }
                    self.out.fillings.push(Filling {
                        on: self.on,
                        layer: place,
                        frame: self.face.frame.moved(up)?,
                        outlines,
                        thickness: high - low,
                        free: own.without(&through).area(),
                        element: cell.map(|(number, _)| number),
                        cuts: self.bevels(&blank, high),
                    });
                }
            }
            let area = if self.bend.is_some() || self.level.is_some() {
                room.area()
            } else {
                whole.area()
            };
            self.sum(place, area, 0.0);
        }
        Ok(())
    }

    /// The rooms of a layer that makes no parts or has filled battens. They meet at the joints. `mitres` cut them on the
    /// slant.
    fn spread(
        &mut self,
        (layer, place): (&Layer, LayerPlace),
        whole: &Field,
        heights: (f64, f64),
        mitres: &[Plane],
    ) -> Result<()> {
        if layer.role != LayerRole::Membrane && !layer.has_filled_battens() {
            return Ok(());
        }
        let frame = &self.face.frame;
        let frame = frame.moved(frame.z() * heights.0)?;
        for cell in self.cells.clone() {
            let own = self.part(whole, cell, heights, [0.0; 2]);
            self.spread_in((layer, place), &own, frame, cell, mitres)?;
        }
        Ok(())
    }

    fn spread_in(
        &mut self,
        (layer, place): (&Layer, LayerPlace),
        own: &Field,
        frame: Frame,
        cell: Option<(usize, &Cell)>,
        mitres: &[Plane],
    ) -> Result<()> {
        for outline in own.regions()? {
            let mut room = LayerSheet {
                key: String::new(),
                on: self.on,
                layer: place,
                frame,
                outline,
                thickness: layer.thickness,
                element: cell.map(|(number, _)| number),
                cuts: Vec::new(),
            };
            if room.cut(mitres) {
                self.out.spread.push(Filling {
                    on: room.on,
                    layer: room.layer,
                    frame: room.frame,
                    free: room.outline.area(),
                    outlines: vec![room.outline],
                    thickness: room.thickness,
                    element: room.element,
                    cuts: room.cuts,
                });
            }
        }
        Ok(())
    }

    fn below(&mut self) -> Result<()> {
        let mut bearings = vec![self.rafters(); self.cells.len()];
        let (mut high, mut number) = (-self.rafters, 0);
        for (index, layer) in self.layers.below.iter().enumerate() {
            let low = high - layer.thickness;
            let place = LayerPlace::Below(index);
            let timbers = self.timbers.iter();
            let shadows = timbers.filter_map(|timber| self.face.shadow(timber, (low, high)));
            let shadows: Vec<Vec<DVec2>> = shadows.collect();
            let whole = self.indoors((low, high)).without(&shadows);
            if layer.has_filled_battens() {
                self.spread(
                    (layer, place),
                    &whole,
                    (low, high),
                    &self.bevels(&whole, high),
                )?;
            }
            let (mut area, mut length) = (0.0, 0.0);
            for (cell, bearing) in self.cells.clone().into_iter().zip(&mut bearings) {
                let over = self.over(layer);
                let field = self.part(&whole, cell, (low, high), [over; 2]);
                let mut rows = Vec::new();
                let patches = self.patches(field, high);
                let rooms = patches.iter().enumerate().flat_map(|(index, patch)| {
                    patch.rooms().into_iter().map(move |room| (index, room))
                });
                for (room, (patch, field)) in (1..).zip(rooms) {
                    let name = (format!("u{index}"), format!("m{room}/"));
                    let mut course = Course::new((layer, place, low), cell, name);
                    course.mitres = self.bevels(&field, high);
                    area += field.area();
                    match layer.role {
                        LayerRole::Panel | LayerRole::Boards => {
                            self.sheets(&field, &course, bearing, number)?;
                        }
                        LayerRole::BattensHorizontal => {
                            // A cross row lies parallel to the bend: its
                            // full width must fit on the shorter, warm face.
                            let (mut from, mut to) = (field.low.y, field.high.y);
                            if self.level.is_some() || self.bend.is_some() {
                                let fields = self.patches(self.indoors((low, low)), low);
                                let Some(warm) = fields.into_iter().nth(patch).map(Field::fitted)
                                else {
                                    continue;
                                };
                                from = from.max(warm.low.y);
                                to = to.min(warm.high.y);
                            }
                            let width = self.batten_width(layer.thickness, true);
                            if (self.level.is_some() || self.bend.is_some()) && to - from < width {
                                continue;
                            }
                            let others = every(from, to, self.layers.battens.spacing);
                            let places = middles(from, to, width, others);
                            let lines = across(&places).lines;
                            length += self.battens(&field, &course, &lines, true)?;
                            rows.extend(places);
                        }
                        LayerRole::BattensVertical => {
                            let lines = self.share_battens(&field, cell, &mut course)?;
                            length += self.battens(&field, &course, &lines, false)?;
                        }
                        // Use the very rooms measured above: narrow strips left
                        // behind a purlin are not separate rooms to cover.
                        LayerRole::Membrane => {
                            let frame = &self.face.frame;
                            let frame = frame.moved(frame.z() * low)?;
                            self.spread_in((layer, place), &field, frame, cell, &course.mitres)?;
                        }
                        LayerRole::Solid | LayerRole::Framing => {}
                    }
                }
                match layer.role {
                    LayerRole::BattensHorizontal => {
                        rows.sort_by(f64::total_cmp);
                        *bearing = across(&rows);
                    }
                    LayerRole::BattensVertical => *bearing = self.rafters(),
                    _ => {}
                }
            }
            if matches!(layer.role, LayerRole::Panel | LayerRole::Boards) {
                number += 1;
            }
            if self.bend.is_some() || self.level.is_some() {
                let mid = f64::midpoint(low, high);
                area = self.indoors((mid, mid)).without(&shadows).area();
            }
            self.sum(place, area, length);
            high = low;
        }
        Ok(())
    }

    /// The middles of the battens for the tiles.
    fn gauge(&mut self, field: &Field, thickness: f64) -> Vec<f64> {
        let rules = self.layers.gauge;
        let greatest = rules.at(self.face.pitch);
        // Above a break the gauge goes on from the last batten below it.
        let first = match self.face.slope.1 {
            0 => rules.first,
            _ => greatest - rules.last,
        };
        let width = self.batten_width(thickness, true);
        let last = field.high.y - rules.last;
        if self.face.slope.1 == 0 && first < width && field.low.y + width <= last {
            let note = Note::FirstBatten { first, width };
            if !self.out.notes.contains(&note) {
                self.out.notes.push(note);
            }
        }
        let first = (field.low.y + first.max(width)).min(last);
        let gaps = ((last - first) / greatest - 1e-9).ceil();
        let gaps = gaps.clamp(0.0, MAX_PARTS as f64);
        let gauge = (last - first) / gaps.max(1.0);
        let rows = (0..=gaps as u32).map(|row| first + f64::from(row) * gauge - width / 2.0);
        let rows: Vec<f64> = rows.filter(|middle| *middle > field.low.y).collect();
        self.out.rows.push(BattenRows {
            on: self.on,
            pitch: self.face.pitch,
            gauge,
            count: rows.len(),
        });
        rows
    }

    fn batten_width(&self, thickness: f64, is_across: bool) -> f64 {
        self.layers.battens.width_of(thickness, is_across)
    }

    fn sheets(
        &mut self,
        field: &Field,
        course: &Course,
        bearing: &Bearing,
        number: usize,
    ) -> Result<()> {
        let (boards, sheets) = (&self.layers.boards, &self.layers.sheets);
        let rules = if course.layer.role == LayerRole::Boards {
            PanelRules {
                sheet_width: boards.width,
                sheet_length: boards.length,
                row_offset: boards.length / 2.0,
                ..PanelRules::boards()
            }
        } else {
            PanelRules {
                sheet_width: sheets.width,
                sheet_length: sheets.length,
                standing: sheets.along_joists,
                row_offset: sheets.row_offset,
                smallest_strip: sheets.smallest_strip,
                joints_on_studs: sheets.joints_on_joists
                    && (self.level.is_none() || !bearing.lines.is_empty()),
                ..PanelRules::default()
            }
        };
        let rows = Rows {
            rules: PanelRules {
                start_edge: from_edge(field, bearing),
                ..rules
            },
            length: 0.0,
            number,
        };
        let frame = &self.face.frame;
        for sheet in field.sheets(&rows, bearing)? {
            let at = frame.point_to_world(sheet.corner.extend(course.low));
            let mut next = LayerSheet {
                key: format!("{}{}", course.name, sheet.key),
                on: self.on,
                layer: course.place,
                frame: Frame::new(at, frame.x(), frame.y())?,
                outline: sheet.outline,
                thickness: course.layer.thickness,
                element: course.element,
                cuts: Vec::new(),
            };
            if next.cut(&course.mitres) {
                self.out.sheets.push(next);
            }
        }
        self.enough()
    }

    fn enough(&self) -> Result<()> {
        if self.out.sheets.len() + self.out.battens.len() > MAX_PARTS {
            return Err(RoofError::TooManyLayerParts);
        }
        Ok(())
    }

    /// Battens beside what stands on the surface, where battens across the slope would end too far beyond the last one on a
    /// rafter: along the cheeks of dormers and their valleys. Returns their length in all, and what they leave of the
    /// field to the ones on the rafters. The hips and valleys of the roof itself get none yet.
    fn along_edges(
        &mut self,
        (whole, own, field): (&Field, &Field, &Field),
        course: &Course,
        lines: &Lines,
        width: f64,
    ) -> Result<(f64, Field)> {
        let places: Vec<f64> = lines.iter().map(|(line, _)| *line).collect();
        let on_rafters = field.strips(&places, width, false)?;
        let (mut own, mut left) = (own.clone(), field.clone());
        let (mut sum, mut number) = (0.0, 0);
        for ring in whole.rings() {
            let is_hole = polygon_area(&ring) < 0.0;
            for (from, to) in edges_of(&straight(&ring)) {
                let length = from.distance(to);
                let along = (to - from).normalize_or_zero();
                if length < SHORTEST_EDGE || along.y.abs() < LEVEL {
                    continue;
                }
                let is_upright = along.x.abs() < WITH_RAFTERS;
                if !is_hole && !is_upright {
                    continue;
                }
                // Turned so that the edge runs up and the surface lies to its left.
                let turn = Turn { along };
                let edge = turn.seen(from).x - BEHIND;
                let (low, high) = (turn.seen(from).y, turn.seen(to).y);
                let mut open = vec![[low, high]];
                if is_upright {
                    for strip in &on_rafters {
                        let ends = [strip.low.square, strip.high.square];
                        let ends = ends.map(|end| end * along.y);
                        let sides = strip.sides.map(|side| edge - side * along.y);
                        let near = sides[0].min(sides[1]);
                        if (-SAME..=LONGEST_END).contains(&near) {
                            open = without(&open, [ends[0].min(ends[1]), ends[0].max(ends[1])]);
                        }
                    }
                }
                for [low, high] in open {
                    if high - low < SHORTEST_EDGE {
                        continue;
                    }
                    let (low, high) = (low - PAST, high + PAST);
                    // `more` all round.
                    let strip = |more: f64| -> Vec<DVec2> {
                        let (low, high) = (low - more, high + more);
                        let (side, edge) = (edge - width - more, edge + more);
                        let corners = [(side, low), (edge, low), (edge, high), (side, high)];
                        corners.map(DVec2::from).to_vec()
                    };
                    let rings = own.rings();
                    let turned = rings.iter().map(|ring| turn.all_seen(ring));
                    let room = Field::new(&turned.collect::<Vec<_>>());
                    let room = room.within(&[strip(0.0)]);
                    let line = vec![(edge - width / 2.0, Vec::new())];
                    let frame = turn.frame(&self.face.frame)?;
                    let laid = self.rows(&room, course, &line, (false, EDGE, number, frame))?;
                    if laid > 0.0 {
                        number += 1;
                        sum += laid;
                        // Two that meet at the tip of a dormer keep a little apart.
                        let taken = [strip(SAME).iter().map(|c| turn.back(*c)).collect()];
                        (own, left) = (own.without(&taken), left.without(&taken));
                    }
                }
            }
        }
        Ok((sum, left))
    }

    /// Battens with their middles on these lines, level or up the slope. Returns their length in all.
    fn battens(
        &mut self,
        field: &Field,
        course: &Course,
        lines: &Lines,
        is_across: bool,
    ) -> Result<f64> {
        let frame = self.face.frame;
        self.rows(field, course, lines, (is_across, "batten", 0, frame))
    }

    /// The same in a frame in which the field and the lines are given. `word` is what they are called, with their numbers from
    /// `first` on.
    fn rows(
        &mut self,
        field: &Field,
        course: &Course,
        lines: &Lines,
        (is_across, word, first, frame): (bool, &str, usize, Frame),
    ) -> Result<f64> {
        let width = self.batten_width(course.layer.thickness, is_across);
        let longest = self.layers.battens.length;
        let mut sum = 0.0;
        // The number of a row, and how many pieces it has.
        let mut row = (0, 0);
        let places: Vec<f64> = lines.iter().map(|(line, _)| *line).collect();
        for strip in field.strips(&places, width, is_across)? {
            let low = Tip::of(&strip.low, [f64::min, f64::max]);
            let high = Tip::of(&strip.high, [f64::max, f64::min]);
            let mut parts = vec![[low.at, high.at]];
            let gaps = lines.get(strip.number).map(|(_, gaps)| gaps);
            for gap in gaps.into_iter().flatten() {
                parts = without(&parts, *gap);
            }
            // The joints of one row are not beside those of the next.
            let is_shifted = is_across && strip.number % 2 == 1;
            let shift = if is_shifted { longest / 2.0 } else { 0.0 };
            let supports = is_across.then(|| backed(&self.lines, strip.sides));
            if strip.number != row.0 {
                row = (strip.number, 0);
            }
            for [from, to] in parts {
                let rules = PanelRules {
                    sheet_length: longest,
                    standing: false,
                    start_edge: StartEdge::Grid(if is_across { field.low.x } else { from }),
                    smallest_strip: SHORTEST_PIECE,
                    ..PanelRules::default()
                };
                let mut ends = row_joints(&rules, 0.0, (from, to), shift, supports.as_deref());
                ends.insert(0, from);
                ends.push(to);
                for pair in ends.windows(2) {
                    let &[from, to] = pair else { continue };
                    let number = if word == EDGE {
                        first + strip.number
                    } else {
                        course
                            .row_numbers
                            .get(strip.number)
                            .copied()
                            .unwrap_or(strip.number)
                    };
                    let piece = Piece {
                        name: format!("{word}{number}{}", again(row.1)),
                        sides: strip.sides,
                        from,
                        to,
                        low: low.cuts(from, to),
                        high: high.cuts(from, to),
                    };
                    self.batten(course, &piece, (is_across, &frame))?;
                    sum += to - from;
                    row.1 += 1;
                }
            }
            self.enough()?;
        }
        Ok(sum)
    }

    fn batten(
        &mut self,
        course: &Course,
        piece: &Piece,
        (is_across, frame): (bool, &Frame),
    ) -> Result<()> {
        let [side, other] = piece.sides;
        let at = |along: f64, across: f64| {
            let place = if is_across {
                DVec2::new(along, across)
            } else {
                DVec2::new(across, along)
            };
            frame.point_to_world(place.extend(course.low))
        };
        let along = if is_across { frame.x() } else { frame.y() };
        // Seen along it with the outside up, it grows to the left.
        let origin = at(piece.from, if is_across { side } else { other });
        let ends = [
            (End::Start, piece.low, -along),
            (End::End, piece.high, along),
        ];
        let mut cuts = Vec::new();
        let ends = ends.into_iter();
        let ends = ends.flat_map(|(end, edges, outward)| edges.map(|edge| (end, edge, outward)));
        for (end, edge, outward) in ends {
            let Some([a, b]) = edge else { continue };
            let from = at(a, side);
            let normal: DVec3 = (at(b, other) - from).cross(frame.z());
            cuts.push((
                end,
                Plane::new(from, normal * normal.dot(outward).signum())?,
            ));
        }
        if self.level.is_some() || self.bend.is_some() {
            for plane in &course.mitres {
                let reaches = [piece.from, piece.to].into_iter().any(|x| {
                    [side, other]
                        .into_iter()
                        .any(|y| plane.signed_distance(at(x, y)) > GRAZED)
                });
                if reaches && plane.normal().dot(along).abs() > 1e-5 {
                    let end = if plane.normal().dot(along) > 0.0 {
                        End::End
                    } else {
                        End::Start
                    };
                    cuts.push((end, *plane));
                }
            }
        }
        self.out.battens.push(LayerBatten {
            key: format!("{}{}", course.name, piece.name),
            on: self.on,
            layer: course.place,
            frame: Frame::new(origin, along, frame.z().cross(along))?,
            section: Section {
                width: other - side,
                height: course.layer.thickness,
            },
            length: piece.to - piece.from,
            cuts,
            element: course.element,
        });
        Ok(())
    }
}

/// From where to where a batten on a line would be laid in a field.
fn laid(field: &Field, (middle, gaps): &(f64, Vec<[f64; 2]>), width: f64) -> Result<Vec<[f64; 2]>> {
    let strips = field.strips(&[*middle], width, false)?;
    let ends = strips.iter().map(|s| [s.low.square, s.high.square]);
    let mut parts: Vec<[f64; 2]> = ends.collect();
    for gap in gaps {
        parts = without(&parts, *gap);
    }
    Ok(parts)
}

/// What lies in one of the first stretches and in one of the others.
fn common(some: &[[f64; 2]], others: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let pairs = some.iter().flat_map(|a| others.iter().map(move |b| (a, b)));
    let both = pairs.map(|(a, b)| [a[0].max(b[0]), a[1].min(b[1])]);
    both.filter(|[from, to]| to > from).collect()
}

fn longest(parts: &[[f64; 2]]) -> f64 {
    let lengths = parts.iter().map(|[from, to]| to - from);
    lengths.fold(0.0, f64::max)
}

/// Where one batten may lie for two lines, the best first: in the middle, beside an edge of the field, on one of them.
fn between(field: &Field, (a, b): (f64, f64), width: f64) -> Vec<f64> {
    let middle = f64::midpoint(a, b);
    let away = width / 2.0 + BEHIND;
    let rings = field.rings();
    let edges = rings
        .iter()
        .flatten()
        .flat_map(|c| [c.x - away, c.x + away]);
    let mut places = vec![middle, a, b];
    places.extend(edges.filter(|place| (a..=b).contains(place)));
    places.sort_by(|p, q| (p - middle).abs().total_cmp(&(q - middle).abs()));
    places
}

/// The ring without the corners at which it goes straight on, so that an edge is one edge.
fn straight(ring: &[DVec2]) -> Vec<DVec2> {
    let mut left = ring.to_vec();
    let mut at = 0;
    while at < left.len() && left.len() > 3 {
        let around = [at + left.len() - 1, at, at + 1].map(|index| left.get(index % left.len()));
        let [Some(from), Some(corner), Some(to)] = around else {
            break;
        };
        let way = (*to - *from).normalize_or_zero();
        let is_between = (*corner - *from).dot(way) * (*to - *corner).dot(way) >= 0.0;
        if is_between && way.perp_dot(*corner - *from).abs() < SAME {
            left.remove(at);
        } else {
            at += 1;
        }
    }
    left
}

/// The plan of a surface turned so that this direction runs up.
#[derive(Clone, Copy)]
struct Turn {
    along: DVec2,
}

impl Turn {
    fn seen(&self, point: DVec2) -> DVec2 {
        DVec2::new(-self.along.perp().dot(point), self.along.dot(point))
    }

    fn all_seen(&self, ring: &[DVec2]) -> Vec<DVec2> {
        ring.iter().map(|point| self.seen(*point)).collect()
    }

    fn back(&self, point: DVec2) -> DVec2 {
        self.along * point.y - self.along.perp() * point.x
    }

    fn frame(&self, frame: &Frame) -> Result<Frame> {
        let way = |along: DVec2| frame.x() * along.x + frame.y() * along.y;
        let (x, y) = (way(-self.along.perp()), way(self.along));
        Ok(Frame::new(frame.origin(), x, y)?)
    }
}

/// A piece of a batten between two joints.
struct Piece {
    name: String,
    sides: [f64; 2],
    from: f64,
    to: f64,
    /// Where a slanting edge crosses both sides at the ends.
    low: Edges,
    high: Edges,
}

/// Where slanting edges cross both sides of a batten at one end: two if a corner of the surface points out there.
type Edges = [Option<[f64; 2]>; 2];

/// The end of a row of battens.
#[derive(Clone, Copy)]
struct Tip {
    at: f64,
    edges: Edges,
}

impl Tip {
    /// `further` is the one of two places that lies further out, `nearer` the other one.
    fn of(bound: &Bound, [further, nearer]: [fn(f64, f64) -> f64; 2]) -> Self {
        let slants = |edge: &[f64; 2]| SLANTS.contains(&(edge[0] - edge[1]).abs());
        let square = Self {
            at: bound.square,
            edges: [None; 2],
        };
        let Some(edge) = bound.edge.filter(slants) else {
            return square;
        };
        let Some(next) = bound.next else {
            return Self {
                at: further(edge[0], edge[1]),
                edges: [Some(edge), None],
            };
        };
        if !slants(&next) {
            return square;
        }
        // Each cuts on its side, up to where they cross.
        let [left, right] = [edge[0] - next[0], edge[1] - next[1]];
        let share = left / (left - right);
        let mut at = further(nearer(edge[0], next[0]), nearer(edge[1], next[1]));
        if (0.0..=1.0).contains(&share) {
            at = further(at, edge[0] + (edge[1] - edge[0]) * share);
        }
        Self {
            at,
            edges: [Some(edge), Some(next)],
        }
    }

    /// The cuts of the piece between these places. A long slant goes on beyond a joint near the end.
    fn cuts(&self, from: f64, to: f64) -> Edges {
        self.edges
            .map(|edge| edge.filter(|[a, b]| a.min(*b) < to - SAME && from + SAME < a.max(*b)))
    }
}

fn across(places: &[f64]) -> Bearing {
    Bearing {
        is_across: true,
        lines: places.iter().map(|place| (*place, Vec::new())).collect(),
        breaks: Vec::new(),
    }
}

impl From<frato_floor::FloorError> for RoofError {
    fn from(error: frato_floor::FloorError) -> Self {
        match error {
            frato_floor::FloorError::TooManyParts => Self::TooManyLayerParts,
            _ => Self::Unsolved,
        }
    }
}
