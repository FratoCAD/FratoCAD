//! Reckons where the fasteners of all sheets sit, from the rules of their layers or their own. The rows
//! themselves come from `frato_wall::fasten`; here the timbers behind each sheet are found. Specification:
//! `docs/specs/sheathing-fasteners.md`, sections 4 and 5.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use frato_geom::{Convex, Cut, DVec2, DVec3, Frame, Region, Shape};
use frato_timber::{ElementId, Kind, Part, Section};
use frato_wall::{
    Beyond, Fixing, FixingKind, FixingRow, RowPlace, SiteFixing, Stands, Support, fasten,
};

use crate::constructions::Construction;
use crate::doc::Doc;
use crate::layer_slots::LayerAt;
use crate::recipe::Recipe;
use crate::storey_lap;
use crate::wall_lines::hull;

/// Most fasteners in a drawing.
pub(crate) const MAX_FASTENERS: u32 = 2_000_000;
/// Cosine of 1 degree: up to there a sheet lies flat on a timber.
const FLAT: f64 = 0.999_847;
/// Sine of 1 degree: up to there a side of a timber runs along it.
const ALONG: f64 = 0.017_452;
/// Sine of 15 degrees: a side that leans no more towards the axis of its timber makes it thinner, a steeper one ends it.
const TAPER: f64 = 0.258_819;
/// Up to this share along the fastener a side of a timber runs beside it and does not end the wood.
const UPRIGHT: f64 = 1e-6;
/// A timber farther from the sheet does not touch it.
const TOUCHES: f64 = 0.5;

/// Fasteners of one sheet in one line, equally spaced, with one at each end. In world coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct SheathingRow {
    /// Such as `fixing/e12/edge-1`, `fixing/e12/edge-1/row-2` or `fixing/e12/e31`; further pieces of a row
    /// end with `/2`, `/3`. It stays when the wall, the spacing or the size changes.
    pub key: String,
    pub sheet: ElementId,
    /// On the face of the sheet away from the timbers.
    pub from: DVec3,
    /// The same as `from` for a single one.
    pub to: DVec3,
    pub is_edge: bool,
    /// Lies only on timbers that are not in the element of the sheet: of the next one, a hip rafter, or an upper top plate
    /// that is put on when the walls stand.
    pub is_on_site: bool,
    pub kind: FixingKind,
    pub diameter: f64,
    pub length: f64,
    pub crown: Option<f64>,
    /// As fitted; 0 for a single one.
    pub spacing: f64,
    /// The largest one that the rule allows here, as typed.
    pub preset: f64,
    pub count: u32,
}

/// The fasteners of one sheet and what there is to say about them.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SheetFixing {
    /// The construction and the layer that it is in.
    pub layer: Option<(u64, LayerAt)>,
    /// The rule is that of the sheet alone.
    pub is_own: bool,
    pub rule: Fixing,
    /// The key of the wall, floor or roof element that it is in.
    pub element: Option<String>,
    pub rows: Vec<SheathingRow>,
    /// Lengths of the edges that nothing holds.
    pub free: Vec<f64>,
    /// Timbers with too little room beside a row.
    pub tight: Vec<ElementId>,
    pub other_distance: usize,
    pub one_row: usize,
    /// The fastener reaches too little into the timber, in the workshop or on the site.
    pub short: Vec<Short>,
    pub too_long: Vec<TooLong>,
    pub crossing: Vec<Crossing>,
    /// Nothing at all lies behind the sheet.
    pub is_bare: bool,
}

/// What is left of a fastener below the sheet and the layers between, and how much it should be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Short {
    pub depth: f64,
    pub needed: f64,
}

/// A timber that fasteners come out behind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TooLong {
    pub timber: ElementId,
    /// So much wood they find there.
    pub wood: f64,
    /// So deep they reach.
    pub depth: f64,
}

/// A timber whose two slopes hold a sheet each, where the fasteners of both can hit each other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Crossing {
    pub timber: ElementId,
    /// So deep behind the sheet their axes meet.
    pub meets: f64,
    /// So deep they reach.
    pub depth: f64,
}

impl SheetFixing {
    pub fn count(&self) -> u32 {
        self.rows.iter().map(|row| row.count).sum()
    }

    pub fn on_site(&self) -> u32 {
        let on_site = self.rows.iter().filter(|row| row.is_on_site);
        on_site.map(|row| row.count).sum()
    }

    /// Those on the site that keep the spacing of the edges although the rule has one for the site.
    pub fn on_site_as_edges(&self) -> u32 {
        let is_other = |site: &SiteFixing| site.spacing != self.rule.edge;
        if !self.rule.site.as_ref().is_some_and(is_other) {
            return 0;
        }
        let kept = self.rows.iter();
        let kept = kept.filter(|row| row.is_on_site && row.is_edge && row.preset == self.rule.edge);
        kept.map(|row| row.count).sum()
    }
}

/// The fasteners of all sheets of a drawing.
#[derive(Debug, Default)]
pub(crate) struct Fastening {
    pub sheets: BTreeMap<ElementId, SheetFixing>,
    /// Sheets that none are reckoned for, and why.
    pub beyond: BTreeMap<ElementId, Beyond>,
}

/// A flat side of a timber, in world coordinates.
struct Side {
    /// It looks out of the timber.
    normal: DVec3,
    /// None of the four that the timber had before.
    is_sawn: bool,
    corners: Vec<DVec3>,
}

impl Side {
    fn area(&self) -> f64 {
        let Some((first, rest)) = self.corners.split_first() else {
            return 0.0;
        };
        let turns = rest.iter().zip(rest.iter().skip(1));
        let turns = turns.map(|(a, b)| (*a - *first).cross(*b - *first));
        turns.sum::<DVec3>().length() / 2.0
    }
}

/// A timber that a sheet can lie on, in world coordinates.
struct Timber {
    id: ElementId,
    /// All around it, its end cuts and what is sawn off along it taken away.
    sides: Vec<Side>,
    along: DVec3,
}

impl Timber {
    /// `None` for what has no flat sides: a round timber, a sheet, a body of another program.
    fn of(id: ElementId, frame: Frame, part: &Part) -> Option<Self> {
        let Shape::Block { frame: at, size } = &part.blank else {
            return None;
        };
        if !matches!(
            part.kind,
            Kind::Beam {
                section: Section::Rect { .. },
                ..
            }
        ) {
            return None;
        }
        let low = at.origin();
        let mut body = Convex::block(low.min(low + *size), low.max(low + *size))?;
        for cut in &part.cuts {
            if let Cut::Trim(plane) = &cut.cut {
                body = body.behind(plane)?;
            }
        }
        let sides = body.faces().map(|(normal, corners)| Side {
            normal: frame.vector_to_world(normal),
            is_sawn: normal.y.abs() < FLAT && normal.z.abs() < FLAT,
            corners: corners.iter().map(|at| frame.point_to_world(*at)).collect(),
        });
        Some(Self {
            id,
            sides: sides.collect(),
            along: frame.x(),
        })
    }

    /// Whether a side runs along the timber and is no end of it.
    fn is_long(&self, side: &Side) -> bool {
        side.normal.dot(self.along).abs() <= ALONG
    }

    /// Whether it lies in one line with another one of the same section, as the piece that was cut off it.
    fn goes_on(&self, other: &Self) -> bool {
        let mut sides = self.sides.iter().filter(|side| self.is_long(side));
        self.along.dot(other.along).abs() >= FLAT
            && sides.all(|own| {
                own.corners.first().is_some_and(|at| {
                    let mut others = other.sides.iter();
                    others.any(|side| {
                        let first = side.corners.first();
                        side.normal.dot(own.normal) >= FLAT
                            && first.is_some_and(|to| (*at - *to).dot(side.normal).abs() <= TOUCHES)
                    })
                })
            })
    }

    /// The side that a sheet lies flat on whose outer face looks this way: one of the four of the timber, or what is
    /// sawn along it, as the two slopes of a backed hip rafter. An arris holds nothing.
    fn side_to(&self, sheet: DVec3) -> Option<&Side> {
        let flat = self
            .sides
            .iter()
            .filter(|side| side.normal.dot(sheet) >= FLAT && self.is_long(side));
        flat.max_by(|a, b| a.area().total_cmp(&b.area()))
    }

    /// Without its ends: behind them the next timber goes on, as at a ridge. The side that the sheet lies on counts as
    /// level. Nowhere is it deeper than its farthest corner.
    fn solid(&self, flat: &Side, near: f64, sheet: &Seen) -> Solid {
        let mut planes = vec![(DVec3::NEG_Z, -near)];
        let mut far = near;
        for side in &self.sides {
            let corners = side.corners.iter().map(|at| sheet.sees(*at));
            far = corners.map(|at| at.z).fold(far, f64::max);
            let out = sheet.sees_way(side.normal);
            let is_taper = out.z > 0.0 && side.normal.dot(self.along).abs() <= TAPER;
            if std::ptr::eq(side, flat) || !(is_taper || self.is_long(side)) {
                continue;
            }
            if let Some(at) = side.corners.first() {
                planes.push((out, out.dot(sheet.sees(*at))));
            }
        }
        planes.push((DVec3::Z, far));
        Solid(planes)
    }

    /// As wood on one side of a sheet with something between.
    fn wood(&self, sheet: &Seen) -> Option<Wood> {
        let flat = self.side_to(sheet.out())?;
        let corners = self.sides.iter().flat_map(|side| &side.corners);
        let corners: Vec<DVec3> = corners.map(|at| sheet.sees(*at)).collect();
        let near = corners.iter().map(|at| at.z).fold(f64::INFINITY, f64::min);
        (near >= -TOUCHES).then(|| Wood {
            id: self.id,
            outline: hull(corners.iter().map(|at| at.truncate()).collect()),
            solid: self.solid(flat, near, sheet),
        })
    }

    fn backs_return(&self, doc: &Doc, sheet: &frato_timber::Element) -> bool {
        let group = &sheet.attributes.group;
        let normal = sheet.frame.z();
        if self.along.z.abs() < FLAT
            || normal.z.abs() > ALONG
            || group.is_empty()
            || sheet.attributes.subgroup.is_empty()
        {
            return false;
        }
        let Some(stud) = doc.model.element(self.id) else {
            return false;
        };
        let own = &stud.attributes.group;
        if own.is_empty() || own == group || stud.attributes.subgroup.is_empty() {
            return false;
        }
        doc.model.elements().any(|(_, other)| {
            let Kind::Panel { outline, thickness } = &other.kind else {
                return false;
            };
            let face = other.frame.z();
            other.attributes.group == *own
                && face.z.abs() <= ALONG
                && normal.dot(face).abs() <= ALONG
                && self
                    .against(&other.frame, *thickness, 0.0)
                    .is_some_and(|side| is_near(outline, &side.support.outline))
        })
    }

    /// As it lies on one of the faces of a sheet: below its lower one or, else, above its upper one.
    fn against(&self, frame: &Frame, thickness: f64, between: f64) -> Option<Touching> {
        let touches = |is_below: bool| {
            let sheet = Seen {
                frame,
                thickness,
                between,
                is_below,
            };
            let flat = self.side_to(sheet.out())?;
            let near = self.sides.iter().flat_map(|side| &side.corners);
            let near = near
                .map(|at| sheet.sees(*at).z)
                .fold(f64::INFINITY, f64::min);
            (near.abs() <= TOUCHES).then_some((sheet, flat, near))
        };
        let (sheet, flat, near) = touches(true).or_else(|| touches(false))?;
        // Only this side: the timber is longer than it behind a cut that leans, and the other slope of a backed hip rafter
        // lies under the next sheet.
        let outline = flat.corners.iter();
        let outline = hull(outline.map(|at| sheet.sees(*at).truncate()).collect());
        // Between two places there is never less wood than at one of them, so the corners tell the least.
        let solid = self.solid(flat, near, &sheet);
        let depths = outline.iter().map(|at| solid.at(*at));
        let depths = depths.map(|own| own.map_or(0.0, |(from, to)| to - from));
        let along = frame.vector_to_local(self.along);
        Some(Touching {
            id: self.id,
            is_below: sheet.is_below,
            is_slope: flat.is_sawn,
            depth: depths.fold(f64::INFINITY, f64::min),
            support: Support {
                outline,
                along: DVec2::new(along.x, along.y).normalize_or_zero(),
                stands: Stands::Here,
            },
        })
    }
}

/// How one side of a sheet sees what lies there.
struct Seen<'a> {
    frame: &'a Frame,
    thickness: f64,
    between: f64,
    is_below: bool,
}

impl Seen<'_> {
    /// The way out of the timbers there, through the sheet.
    fn out(&self) -> DVec3 {
        if self.is_below {
            self.frame.z()
        } else {
            -self.frame.z()
        }
    }

    /// A place in the plane of the sheet, and how deep it lies behind the sheet and what is between.
    fn sees(&self, at: DVec3) -> DVec3 {
        let local = self.frame.point_to_local(at);
        let away = if self.is_below {
            -local.z
        } else {
            local.z - self.thickness
        };
        local.truncate().extend(away - self.between)
    }

    fn sees_way(&self, way: DVec3) -> DVec3 {
        let local = self.frame.vector_to_local(way);
        let deep = if self.is_below { -local.z } else { local.z };
        local.truncate().extend(deep)
    }
}

/// The planes along a timber that it lies behind, as a sheet sees them: the way out of the timber, and how far along it.
struct Solid(Vec<(DVec3, f64)>);

impl Solid {
    /// From where to where a fastener that is driven here finds wood.
    fn at(&self, place: DVec2) -> Option<(f64, f64)> {
        let (mut from, mut to) = (f64::NEG_INFINITY, f64::INFINITY);
        for (out, far) in &self.0 {
            let left = far - out.truncate().dot(place);
            if out.z.abs() < UPRIGHT {
                if left < -0.01 {
                    return None;
                }
            } else if out.z > 0.0 {
                to = to.min(left / out.z);
            } else {
                from = from.max(left / out.z);
            }
        }
        (to >= from).then_some((from, to))
    }
}

/// Wood behind a sheet, from where the fastener enters the first timber.
struct Wood {
    id: ElementId,
    /// In the plane of the sheet.
    outline: Vec<DVec2>,
    solid: Solid,
}

impl Wood {
    fn at(&self, place: DVec2) -> Option<(f64, f64)> {
        let is_there = is_within(&self.outline, place);
        is_there.then(|| self.solid.at(place)).flatten()
    }
}

/// Whether a place lies in a convex outline that runs counter-clockwise.
fn is_within(outline: &[DVec2], place: DVec2) -> bool {
    let mut sides = outline.iter().zip(outline.iter().cycle().skip(1));
    sides.all(|(a, b)| (*b - *a).normalize_or_zero().perp_dot(place - *a) >= -0.01)
}

fn places(row: &FixingRow) -> impl Iterator<Item = DVec2> {
    let (from, spacing) = (row.from, row.spacing);
    let step = (row.to - from).normalize_or_zero() * spacing;
    (0..row.count).map(move |on| from + step * f64::from(on))
}

/// A row on a slope that is sawn along a timber, in world coordinates.
struct OnSlope {
    sheet: ElementId,
    /// The first and the last of its places on the timber, on the outer face of the sheet.
    ends: [DVec3; 2],
    /// The way in which its fasteners are driven.
    way: DVec3,
    /// Through the sheet and what is between.
    through: f64,
    length: f64,
}

impl OnSlope {
    /// How far from their heads the axes of the fasteners of both rows meet, if they run beside each other along the timber
    /// and all are long enough for it.
    fn meets(&self, other: &Self, along: DVec3) -> Option<[f64; 2]> {
        let reach = |own: &Self| {
            let [a, b] = own.ends.map(|at| at.dot(along));
            (a.min(b), a.max(b))
        };
        let ((low, high), (other_low, other_high)) = (reach(self), reach(other));
        let turn = self.way.cross(other.way);
        if low > other_high || other_low > high || turn.length() < ALONG {
            return None;
        }
        let ([from, _], [to, _]) = (self.ends, other.ends);
        let far = |way: DVec3| (to - from).cross(way).dot(turn) / turn.length_squared();
        let (own, others) = (far(other.way), far(self.way));
        let is_met = own > 0.0 && others > 0.0 && own < self.length && others < other.length;
        is_met.then_some([own, others])
    }
}

/// The timbers behind which fasteners come out that reach so deep, with the wood that these find there: that of the timber
/// and of others right behind it.
fn come_out(rows: &[&FixingRow], mut wood: Vec<Wood>, depth: f64) -> Vec<(ElementId, f64)> {
    wood.sort_by_key(|own| own.id);
    let mut found: BTreeMap<ElementId, f64> = BTreeMap::new();
    for row in rows {
        for place in places(row) {
            let here = wood.iter();
            let here = here.filter_map(|own| Some((own.id, own.at(place)?)));
            let here: Vec<(ElementId, (f64, f64))> = here.collect();
            let Some((first, (_, far))) = here.iter().find(|own| own.1.0 <= TOUCHES) else {
                continue;
            };
            let mut reached = *far;
            let onwards = |reached: f64| {
                let next = here.iter().map(|own| own.1);
                let next = next.filter(|own| own.0 <= reached + TOUCHES && own.1 > reached + 0.01);
                next.map(|own| own.1).reduce(f64::max)
            };
            while let Some(far) = onwards(reached).filter(|_| reached < depth) {
                reached = far;
            }
            if depth > reached + 0.01 {
                let least = found.entry(*first).or_insert(reached);
                *least = least.min(reached);
            }
        }
    }
    found.into_iter().collect()
}

/// A timber at a sheet, in the plane of the sheet.
struct Touching {
    id: ElementId,
    is_below: bool,
    /// The sheet lies on what is sawn along it.
    is_slope: bool,
    /// The least wood that there is square to the sheet, but for the ends of the timber.
    depth: f64,
    support: Support,
}

impl Touching {
    /// The end stud of this wall runs beside the corner stud of the return,
    /// against it for the height the sheet covers.
    fn beside(&self, other: &Self, sheet: &Region) -> bool {
        let along = self.support.along;
        if along.dot(other.support.along).abs() < FLAT {
            return false;
        }
        let span = |points: &[DVec2], axis: DVec2| {
            points
                .iter()
                .map(|p| p.dot(axis))
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), at| {
                    (lo.min(at), hi.max(at))
                })
        };
        let covered = |support: &Support, axis| {
            let (lo, hi) = span(&support.outline, axis);
            let (start, end) = span(sheet.outer(), axis);
            (lo.max(start), hi.min(end))
        };
        let (lo, hi) = covered(&self.support, along.perp());
        let (left, right) = covered(&other.support, along.perp());
        let (bottom, top) = covered(&self.support, along);
        let (from, to) = covered(&other.support, along);
        // The same minimum bearing width as for a field row.
        right - left >= 20.0 - 1e-6
            && ((lo - right).abs() <= TOUCHES || (hi - left).abs() <= TOUCHES)
            && from <= bottom + TOUCHES
            && to >= top - TOUCHES
    }
}

/// Whether the boxes around both meet.
fn is_near(outline: &Region, timber: &[DVec2]) -> bool {
    let around = |points: &[DVec2]| {
        let start = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        points
            .iter()
            .fold(start, |(low, high), at| (low.min(*at), high.max(*at)))
    };
    let (low, high) = around(outline.outer());
    let (own_low, own_high) = around(timber);
    own_low.cmple(high).all() && own_high.cmpge(low).all()
}

/// The sheets, timbers and elements of one wall, floor or roof system.
struct Parts<'a> {
    construction: &'a Construction,
    /// The timbers that are no layer of their own, by the number of the wall, floor or roof: rafters, joists.
    plain: HashMap<u32, Vec<(&'a str, ElementId)>>,
    by_layer: HashMap<LayerAt, Vec<(&'a str, ElementId)>>,
    /// By the key of a part, only where the construction is divided.
    elements: HashMap<&'a str, &'a str>,
}

impl<'a> Parts<'a> {
    fn of(construction: &'a Construction) -> Self {
        let recipe = &construction.recipe;
        let mut parts = Self {
            construction,
            plain: HashMap::new(),
            by_layer: HashMap::new(),
            elements: HashMap::new(),
        };
        for (key, id) in construction.part_keys() {
            if let Some(at) = recipe.layer_at(key) {
                parts.by_layer.entry(at).or_default().push((key, id));
            } else if let Some(unit) = recipe.unit_of(key) {
                parts.plain.entry(unit).or_default().push((key, id));
            }
        }
        for element in construction.elements.iter().filter(|own| !own.is_whole) {
            let keys = element.parts.iter();
            parts
                .elements
                .extend(keys.map(|key| (key.as_str(), element.key.as_str())));
        }
        parts
    }

    /// The timbers behind a layer, with their keys, and the thickness of what lies between.
    fn behind(&self, at: LayerAt) -> (Vec<(&'a str, ElementId)>, f64) {
        let recipe = &self.construction.recipe;
        let Some(behind) = recipe.behind(at) else {
            return (Vec::new(), 0.0);
        };
        let layers = self.by_layer.iter();
        let own = layers.filter(|(layer, _)| layer.unit == at.unit);
        let own = own.flat_map(|(_, parts)| parts);
        let plain = self.plain.get(&at.unit).into_iter().flatten();
        let timbers = own
            .chain(plain)
            .filter(|(key, _)| recipe.is_behind(key, at, behind));
        (timbers.copied().collect(), behind.between)
    }
}

/// The framing of the walls onto which others lap, by the number of the one that does.
fn beyond(doc: &Doc) -> HashMap<u32, Vec<ElementId>> {
    let mut walls = doc
        .constructions
        .iter()
        .filter_map(|own| match &own.recipe {
            Recipe::Walls(plan) => Some(&plan.set.walls),
            _ => None,
        });
    if !walls.any(|walls| walls.iter().any(|wall| wall.storey_lap.lap > 0.0)) {
        return HashMap::new();
    }
    let mut framing: HashMap<u32, Vec<ElementId>> = HashMap::new();
    for construction in doc.constructions.iter() {
        for (key, id) in construction.part_keys() {
            let at = construction.recipe.layer_at(key);
            if let Some(at) = at.filter(|at| construction.recipe.is_framing(*at)) {
                framing.entry(at.unit).or_default().push(id);
            }
        }
    }
    let mut beyond: HashMap<u32, Vec<ElementId>> = HashMap::new();
    for (on, next) in storey_lap::carriers(&doc.constructions.plans()) {
        let framing = framing.get(&next.0).into_iter().flatten();
        beyond.entry(on.0).or_default().extend(framing);
    }
    beyond
}

/// Fasteners on the chosen sheets, including plain sheets after a mirror or dissolution.
#[derive(Default)]
pub(crate) struct FastenerCounts {
    pub total: i64,
    pub site: i64,
}

impl FastenerCounts {
    pub fn of(doc: &Doc, sheets: &BTreeSet<ElementId>) -> Self {
        let mut counts = Self::default();
        for (id, sheet) in &Fastening::of(doc).sheets {
            if sheets.contains(id) {
                counts.total += i64::from(sheet.count());
                counts.site += i64::from(sheet.on_site());
            }
        }
        counts
    }

    /// Plain parts have no site rows. Only recount after the change if there were any.
    pub fn before(doc: &Doc, sheets: &BTreeSet<ElementId>) -> Option<Self> {
        if !doc
            .constructions
            .owners()
            .keys()
            .any(|id| sheets.contains(id))
        {
            return None;
        }
        let counts = Self::of(doc, sheets);
        (counts.site > 0).then_some(counts)
    }
}

/// What a sheet needs beside its rule.
struct Place<'a> {
    layer: Option<(u64, LayerAt)>,
    /// The element that it is in.
    element: Option<&'a str>,
    /// The elements that its timbers are in, if the construction is divided.
    elements: Option<&'a HashMap<ElementId, &'a str>>,
    /// The upper top plates of a divided wall that have joints of their own.
    on_top: &'a [ElementId],
    /// The studs and plates of the wall over or under it, if the sheet laps onto them.
    beyond: &'a [ElementId],
    between: f64,
}

struct Work<'a> {
    doc: &'a Doc,
    timbers: HashMap<ElementId, Timber>,
    /// Those that no wall, floor or roof made, in id order.
    free: Vec<ElementId>,
    /// By the number of a wall whose inner sheets lap over the joint with another one: the framing of that.
    beyond: HashMap<u32, Vec<ElementId>>,
    /// By the timber that they are on.
    slopes: BTreeMap<ElementId, Vec<OnSlope>>,
    total: u32,
    done: Fastening,
}

impl Work<'_> {
    fn sheet(&mut self, id: ElementId, rule: &Fixing, is_own: bool, own: &[ElementId], at: &Place) {
        let doc = self.doc;
        let Some(element) = doc.model.element(id) else {
            return;
        };
        let Kind::Panel { outline, thickness } = &element.kind else {
            return;
        };
        let (frame, thickness) = (element.frame, *thickness);
        let near = |id: &ElementId, between: f64| {
            let timber = self.timbers.get(id)?;
            let touching = timber.against(&frame, thickness, between)?;
            is_near(outline, &touching.support.outline).then_some(touching)
        };
        let mut touching: Vec<Touching> =
            own.iter().filter_map(|id| near(id, at.between)).collect();
        let below = touching.iter().filter(|own| own.is_below).count();
        let known = (!touching.is_empty()).then_some(below * 2 >= touching.len());
        let beyond = at.beyond.iter();
        touching.extend(beyond.filter_map(|id| near(id, at.between)));
        touching.extend(self.free.iter().filter_map(|id| near(id, at.between)));
        let below = touching.iter().filter(|own| own.is_below).count();
        let is_below = known.unwrap_or(below * 2 >= touching.len());
        touching.retain(|own| own.is_below == is_below);
        // Mirrored walls are plain parts. Leave a corner stud with its return
        // only if this wall still has its own end stud beside it.
        if at.layer.is_none() {
            let own = |id| {
                doc.model
                    .element(id)
                    .is_some_and(|stud| stud.attributes.group == element.attributes.group)
            };
            let redundant = touching.iter().filter(|side| {
                self.timbers
                    .get(&side.id)
                    .is_some_and(|stud| stud.backs_return(doc, element))
                    && touching
                        .iter()
                        .any(|other| own(other.id) && side.beside(other, outline))
            });
            let omit: HashSet<_> = redundant.map(|side| side.id).collect();
            touching.retain(|side| !omit.contains(&side.id));
        }
        touching.sort_by_key(|own| own.id);

        // What is in no element is put up by itself: hip and valley rafters, purlins and the girders that part a floor before
        // the elements come, an upper top plate and what lies across a joint when they stand. A timber that was drawn by hand
        // goes with the sheet, unless it is a piece cut off one of these.
        let pieces = touching.iter().filter_map(|own_piece| {
            let elements = at.elements.filter(|_| at.element.is_some())?;
            let piece = self.timbers.get(&own_piece.id)?;
            self.free.binary_search(&own_piece.id).ok()?;
            let mut before = own.iter().filter(|id| !elements.contains_key(id));
            let of = before.find(|id| self.timbers.get(id).is_some_and(|of| piece.goes_on(of)))?;
            Some((own_piece.id, *of))
        });
        let pieces: HashMap<ElementId, ElementId> = pieces.collect();
        let stands = |id: &ElementId| {
            let id = pieces.get(id).unwrap_or(id);
            let is_other = at.elements.is_some_and(|elements| match elements.get(id) {
                Some(element) => Some(*element) != at.element,
                None => at.element.is_some() && own.binary_search(id).is_ok(),
            });
            match is_other || at.beyond.contains(id) {
                true if at.element.is_some() && at.on_top.contains(id) => Stands::OnTop,
                true => Stands::There,
                false => Stands::Here,
            }
        };
        let supports = touching.iter().map(|own| Support {
            stands: stands(&own.id),
            ..own.support.clone()
        });
        let supports: Vec<Support> = supports.collect();
        let left = MAX_FASTENERS.saturating_sub(self.total);
        let fastened = match fasten(outline, &supports, rule) {
            Ok(fastened) if fastened.count() <= left => fastened,
            other => {
                let why = other.err().unwrap_or(Beyond::Places);
                self.done.beyond.insert(id, why);
                return;
            }
        };
        self.total += fastened.count();
        let outer = if is_below { thickness } else { 0.0 };
        let timber = |place: &usize| touching.get(*place).map(|own| own.id);
        let site = rule.on_site();
        let rows = fastened.rows.iter().map(|row| {
            let is_edge = matches!(row.place, RowPlace::Edge { .. });
            let world = |at: DVec2| frame.point_to_world(at.extend(outer));
            let rule = if row.is_on_site { &site } else { rule };
            SheathingRow {
                key: key(id, row.place, timber),
                sheet: id,
                from: world(row.from),
                to: world(row.to),
                is_edge,
                is_on_site: row.is_on_site,
                kind: rule.kind,
                diameter: rule.diameter,
                length: rule.length,
                crown: rule.crown,
                spacing: row.spacing,
                preset: row.preset,
                count: row.count,
            }
        });
        let rows: Vec<SheathingRow> = rows.collect();
        let way = if is_below { -frame.z() } else { frame.z() };
        for timber in touching.iter().filter(|own| own.is_slope) {
            let on = fastened.rows.iter().zip(&rows).filter_map(|(row, world)| {
                let inside = |at: &DVec2| is_within(&timber.support.outline, *at);
                let first = places(row).find(inside)?;
                let last = places(row).filter(inside).last()?;
                Some(OnSlope {
                    sheet: id,
                    ends: [first, last].map(|at| frame.point_to_world(at.extend(outer))),
                    way,
                    through: thickness + at.between,
                    length: world.length,
                })
            });
            self.slopes.entry(timber.id).or_default().extend(on);
        }
        let (mut short, mut too_long) = (Vec::new(), Vec::new());
        let (there, here): (Vec<&FixingRow>, Vec<&FixingRow>) =
            fastened.rows.iter().partition(|row| row.is_on_site);
        for (rule, rows) in [(rule, here), (&site, there)] {
            if rows.is_empty() {
                continue;
            }
            let depth = rule.length - thickness - at.between;
            let needed = rule.least_depth();
            if depth < needed - 0.01 {
                short.push(Short { depth, needed });
            }
            // Seldom, so that hardly any sheet needs a look at what lies behind its timbers.
            if touching.iter().any(|own| depth > own.depth + 0.01) {
                let sheet = Seen {
                    frame: &frame,
                    thickness,
                    between: at.between,
                    is_below,
                };
                let wood = self.timbers.values().filter_map(|own| own.wood(&sheet));
                let wood = wood.filter(|own| is_near(outline, &own.outline));
                let found = come_out(&rows, wood.collect(), depth).into_iter();
                too_long.extend(found.map(|(timber, wood)| TooLong {
                    timber,
                    wood,
                    depth,
                }));
            }
        }
        self.done.sheets.insert(
            id,
            SheetFixing {
                layer: at.layer,
                is_own,
                rule: rule.clone(),
                element: at.element.map(str::to_owned),
                rows,
                tight: fastened.tight.iter().filter_map(timber).collect(),
                free: fastened.free,
                other_distance: fastened.other_distance,
                one_row: fastened.one_row,
                short,
                too_long,
                crossing: Vec::new(),
                is_bare: touching.is_empty(),
            },
        );
    }
}

fn key(sheet: ElementId, place: RowPlace, timber: impl Fn(&usize) -> Option<ElementId>) -> String {
    let (mut key, piece) = match place {
        RowPlace::Edge {
            edge,
            is_second,
            piece,
        } => {
            let second = if is_second { "/row-2" } else { "" };
            (
                format!("fixing/e{}/edge-{}{second}", sheet.0, edge + 1),
                piece,
            )
        }
        RowPlace::Field { support, piece } => {
            let timber = timber(&support).map_or(0, |id| id.0);
            (format!("fixing/e{}/e{timber}", sheet.0), piece)
        }
    };
    if piece > 0 {
        key.push_str(&format!("/{}", piece + 1));
    }
    key
}

impl Fastening {
    pub fn of(doc: &Doc) -> Self {
        if doc.fixings.is_empty() && !doc.constructions.has_rules() {
            return Self::default();
        }
        let owned = doc.constructions.owners();
        let solved = doc.model.parts().into_iter();
        let timbers = solved.filter_map(|(id, part)| {
            let frame = doc.model.element(id)?.frame;
            Some((id, Timber::of(id, frame, &part.ok()?)?))
        });
        let timbers: HashMap<ElementId, Timber> = timbers.collect();
        let mut free: Vec<ElementId> = timbers.keys().copied().collect();
        free.retain(|id| !owned.contains_key(id));
        free.sort_unstable();
        let mut work = Work {
            doc,
            timbers,
            free,
            beyond: beyond(doc),
            slopes: BTreeMap::new(),
            total: 0,
            done: Self::default(),
        };
        for construction in doc.constructions.iter() {
            work.construction(construction);
        }
        // Whatever touches a sheet that is in no layer holds it, also the timbers of walls.
        let mut all: Vec<ElementId> = work.timbers.keys().copied().collect();
        all.sort_unstable();
        all.retain(|id| owned.contains_key(id));
        for (id, rule) in doc.fixings.iter() {
            if let Some(rule) = rule.filter(|_| !work.done.knows(id)) {
                let place = Place {
                    layer: None,
                    element: None,
                    elements: None,
                    on_top: &[],
                    beyond: &[],
                    between: 0.0,
                };
                work.sheet(id, rule, true, &all, &place);
            }
        }
        work.crossings();
        work.done
    }

    fn knows(&self, sheet: ElementId) -> bool {
        self.sheets.contains_key(&sheet) || self.beyond.contains_key(&sheet)
    }

    /// The rows of these sheets, or of all if none is named: by sheet, edges first.
    pub fn rows(&self, sheets: &[ElementId]) -> Arc<[SheathingRow]> {
        let wanted: HashSet<ElementId> = sheets.iter().copied().collect();
        let own = self.sheets.iter();
        let own = own.filter(|(id, _)| wanted.is_empty() || wanted.contains(id));
        own.flat_map(|(_, sheet)| sheet.rows.iter().cloned())
            .collect()
    }
}

impl Work<'_> {
    /// Tells the sheets on both slopes of a timber where their fasteners can hit each other.
    fn crossings(&mut self) {
        for (id, rows) in &self.slopes {
            let Some(along) = self.timbers.get(id).map(|own| own.along) else {
                continue;
            };
            for (at, own) in rows.iter().enumerate() {
                for other in rows.iter().skip(at + 1) {
                    let Some(far) = own.meets(other, along) else {
                        continue;
                    };
                    for (row, far) in [own, other].into_iter().zip(far) {
                        if let Some(sheet) = self.done.sheets.get_mut(&row.sheet) {
                            sheet.crossing.push(Crossing {
                                timber: *id,
                                meets: far - row.through,
                                depth: row.length - row.through,
                            });
                        }
                    }
                }
            }
        }
    }

    /// The sheets in the layers of a wall, floor or roof.
    fn construction(&mut self, construction: &Construction) {
        let doc = self.doc;
        let recipe = &construction.recipe;
        let mut layers = recipe.build_ups().into_iter().flat_map(|own| own.2);
        let is_ruled = layers.any(|layer| layer.fixing.is_some());
        let mut parts = construction.part_keys();
        if !is_ruled && !parts.any(|(_, id)| doc.fixings.get(id).is_some()) {
            return;
        }
        let parts = Parts::of(construction);
        let elements: HashMap<ElementId, &str> = parts
            .elements
            .iter()
            .filter_map(|(key, element)| Some((construction.part(key)?, *element)))
            .collect();
        let mut layers: Vec<&LayerAt> = parts.by_layer.keys().collect();
        layers.sort_unstable();
        let next = std::mem::take(&mut self.beyond);
        for at in layers {
            let Some(layer) = recipe.layer(*at) else {
                continue;
            };
            let sheets = parts.by_layer.get(at).into_iter().flatten();
            let mut sheets: Vec<(ElementId, &str, bool, &Fixing)> = sheets
                .filter_map(|(key, id)| {
                    let own = doc.fixings.get(*id);
                    let rule = own.unwrap_or(layer.fixing.as_ref())?;
                    Some((*id, *key, own.is_some(), rule))
                })
                .collect();
            if sheets.is_empty() {
                continue;
            }
            sheets.sort_unstable_by_key(|own| own.0);
            let (timbers, between) = parts.behind(*at);
            let on_top = timbers.iter().filter(|(key, _)| {
                let is_plate = key
                    .rsplit('/')
                    .next()
                    .is_some_and(|name| name.starts_with("top-plate"));
                is_plate && !parts.elements.contains_key(key)
            });
            let on_top: Vec<ElementId> = on_top.map(|(_, id)| *id).collect();
            let mut timbers: Vec<ElementId> = timbers.into_iter().map(|(_, id)| id).collect();
            timbers.sort_unstable();
            let is_inside = |own: &&Vec<ElementId>| !own.is_empty() && recipe.is_inside(*at);
            let next = next.get(&at.unit).filter(is_inside);
            for (id, key, is_own, rule) in sheets {
                let place = Place {
                    layer: Some((construction.id, *at)),
                    element: parts.elements.get(key).copied(),
                    elements: (!parts.elements.is_empty()).then_some(&elements),
                    on_top: &on_top,
                    beyond: next.map_or(&[], Vec::as_slice),
                    between,
                };
                self.sheet(id, rule, is_own, &timbers, &place);
            }
        }
        self.beyond = next;
    }
}
