//! What a point of an elevation or an upright section hangs on where nothing is a part of its own: the sill or the head
//! of an opening, the foot or the top of a wall, a face of a floor or of a roof. Its height goes with that, and its place
//! on the plan with a wall as on a ground plan. If one of them is gone the point sleeps, and never takes what is there
//! instead.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use frato_command::Message;
use frato_drawing::PlanInput;
use frato_geom::{DVec2, DVec3};
use frato_roof::{Roof, Surface};
use frato_timber::ElementId;
use frato_wall::{Layer, LayerRole, Opening};
use serde::{Deserialize, Serialize};

use super::by_wall::ByWall;
use super::on_wall::{
    Along, Fit, Lost, MEANT, MOST_LAYERS, OnWall, Standing, Walls, is_zero, kind_of,
};
use crate::doc::Doc;
use crate::floor_plan::{FloorPlan, Surface as FloorFace};
use crate::named::Named;
use crate::recipe::Recipe;
use crate::roof_plan::RoofPlan;
use crate::tied::is_near;

mod reading;

pub(super) use reading::{is_damaged, read};

/// What runs along the way one looks is seen from its end, up to this sine of the angle.
const FROM_ITS_END: f64 = 0.02;
/// What stands no farther in front than this hides nothing, in mm.
const IN_FRONT: f64 = 1.0;
/// A kept level may overhang its visible support by this much, in mm. Never a picking tolerance.
const PAST_END: f64 = 1000.0;

/// A point of a house seen from the side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct OnSide {
    up: Up,
    along: Plan,
    /// What climbs, and a floor caught at the cut, must meet the section there, wherever `along` lies.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    at_cut: bool,
}

/// What gives its height.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "at", rename_all = "snake_case")]
enum Up {
    /// The lower edge of an opening.
    Sill {
        wall: u32,
        opening: u32,
    },
    Head {
        wall: u32,
        opening: u32,
    },
    /// The foot of a wall or of one of its layers.
    Foot {
        wall: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<OfLayer>,
        /// So far above it, where nothing of the wall is at that height.
        #[serde(default, skip_serializing_if = "is_zero")]
        by: f64,
    },
    /// Its upper edge, which climbs at a gable.
    Top {
        wall: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<OfLayer>,
    },
    /// A face of a floor. Without a layer it is that of the whole build-up.
    Floor {
        floor: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<OfLayer>,
        is_upper: bool,
    },
    /// The same of a roof, over the place on the plan or at an edge of the slope.
    Roof {
        #[serde(flatten)]
        slope: OfSlope,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<OfLayer>,
        is_upper: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        edge: Option<SlopeEnd>,
    },
}

/// A layer of a build-up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct OfLayer {
    /// Counted from the outside, at floors and roofs from above, from 1 on.
    place: usize,
    role: LayerRole,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    material: String,
}

/// A plane of a roof.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct OfSlope {
    roof: u32,
    side: u32,
    /// Above a bend, the first one being 1.
    #[serde(default, skip_serializing_if = "is_first")]
    part: usize,
}

fn is_first(part: &usize) -> bool {
    *part == 0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SlopeEnd {
    Eaves,
    /// Its highest line, as the ridge is.
    Ridge,
}

/// Where it is on the plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Plan {
    /// On something of a wall. One that is seen from its end gives the place by its faces.
    Wall(OnWall),
    /// Over the eaves or the ridge of a slope.
    Edge {
        #[serde(flatten)]
        slope: OfSlope,
        end: SlopeEnd,
    },
    /// On nothing. It goes along with the nearest wall.
    Near(ByWall),
    /// The same without any wall.
    Free([f64; 2]),
}

/// A layer with the heights of its faces above the upper side of the joists or rafters.
struct Course {
    layer: OfLayer,
    upper: f64,
    lower: f64,
}

/// The build-up of a floor or a roof from above. `depth` is that of its timbers.
fn courses(above: &[Layer], depth: f64, below: &[Layer]) -> Vec<Course> {
    let timbers = (LayerRole::Framing, String::new(), depth);
    let kind = |layer: &Layer| {
        let (role, material) = kind_of(layer);
        (role, material, layer.thickness)
    };
    let mut upper: f64 = above.iter().map(|layer| layer.thickness).sum();
    let all = above.iter().rev().map(kind).chain([timbers]);
    let all = all.chain(below.iter().map(kind));
    let all = (1..).zip(all).map(|(place, (role, material, thick))| {
        let own = Course {
            layer: OfLayer {
                place,
                role,
                material,
            },
            upper,
            lower: upper - thick,
        };
        upper -= thick;
        own
    });
    all.collect()
}

fn of_floor(plan: &FloorPlan) -> Vec<Course> {
    courses(&plan.above, plan.rules.joist.height, &plan.below)
}

fn of_roof(plan: &RoofPlan) -> Vec<Course> {
    let layers = &plan.layers;
    courses(&layers.above, plan.rules.rafter.height, &layers.below)
}

/// Which layer of a build-up it is: the one in its place, or else the only one of its kind.
fn found_again<'a>(all: impl Iterator<Item = &'a OfLayer> + Clone, own: &OfLayer) -> Option<usize> {
    all.clone().position(|other| other == own).or_else(|| {
        let mut same = all.enumerate().filter(|(_, other)| {
            let kind = (other.role, &other.material);
            kind == (own.role, &own.material)
        });
        let (only, _) = same.next()?;
        same.next().is_none().then_some(only)
    })
}

/// The height of a face. None if its layer is gone.
fn face_of(courses: &[Course], layer: Option<&OfLayer>, is_upper: bool) -> Option<f64> {
    let course = match layer {
        Some(layer) => {
            let all = courses.iter().map(|own| &own.layer);
            found_again(all, layer).and_then(|at| courses.get(at))
        }
        None if is_upper => courses.first(),
        None => courses.last(),
    };
    course.map(|own| if is_upper { own.upper } else { own.lower })
}

/// All faces, those of the whole first and then those of the timbers.
fn faces(courses: &[Course]) -> Vec<(usize, Option<OfLayer>, bool, f64)> {
    let whole = [true, false]
        .into_iter()
        .filter_map(|is_upper| Some((0, None, is_upper, face_of(courses, None, is_upper)?)));
    let layers = courses.iter().flat_map(|own| {
        let rank = 2 - usize::from(own.layer.role == LayerRole::Framing);
        [(true, own.upper), (false, own.lower)]
            .map(|(is_upper, at)| (rank, Some(own.layer.clone()), is_upper, at))
    });
    whole.chain(layers).collect()
}

/// The height of an edge given by points along a wall. Beyond them it goes on as it comes there.
fn on_line(line: &[DVec2], along: f64) -> Option<f64> {
    let pieces = || line.iter().zip(line.iter().skip(1));
    let at = |(from, to): (&DVec2, &DVec2)| {
        let long = to.x - from.x;
        if long.abs() < 1e-9 {
            from.y.max(to.y)
        } else {
            from.y + (to.y - from.y) * (along - from.x) / long
        }
    };
    let over = pieces().filter(|(from, to)| from.x <= along && along <= to.x);
    let own = over.map(at).reduce(f64::max).or_else(|| {
        let is_before = line.first().is_some_and(|first| along < first.x);
        let mut long = pieces().filter(|(from, to)| to.x - from.x > 1e-9);
        let end = if is_before {
            long.next()
        } else {
            long.next_back()
        };
        end.map(at)
    });
    own.or_else(|| line.first().map(|only| only.y))
}

impl Standing {
    fn along_of(&self, at: DVec2) -> f64 {
        (at - self.wall.start).dot(self.way)
    }

    /// The place of one of its layers in the list.
    fn index_of(&self, layer: &OfLayer) -> Option<usize> {
        let all: Vec<OfLayer> = self.layers().map(|(_, own)| own).collect();
        found_again(all.iter(), layer)
    }

    /// Whether its upper or its lower edge is not level.
    fn climbs(&self, is_top: bool) -> bool {
        if !is_top {
            let foot = self.wall.foot;
            return foot.is_some_and(|(from, to)| (from.y - to.y).abs() > 1e-6);
        }
        // Under a roof the layers have lines of their own.
        let layers = self.wall.layers.iter().map(|layer| &layer.line);
        let mut lines = std::iter::once(&self.wall.line).chain(layers);
        lines.any(|line| {
            let mut pieces = line.iter().zip(line.iter().skip(1));
            pieces.any(|(from, to)| (from.y - to.y).abs() > 1e-6)
        })
    }

    /// The height of its lower edge in the world, or of that of a layer.
    fn foot(&self, along: f64, layer: Option<usize>) -> f64 {
        let own = self.wall.foot.map(|(from, to)| [from, to]);
        let own = own.and_then(|line| on_line(&line, along)).unwrap_or(0.0);
        self.wall.base + own + layer.map_or(0.0, |layer| self.wall.offsets(layer).0)
    }

    fn top(&self, along: f64, layer: Option<usize>) -> f64 {
        let line = match layer {
            Some(layer) => self.wall.line_of(layer),
            None => Some(self.wall.line.as_slice()),
        };
        let own = line.and_then(|line| on_line(line, along));
        let own = own.unwrap_or(self.wall.height);
        self.wall.base + own - layer.map_or(0.0, |layer| self.wall.offsets(layer).1)
    }

    fn layers(&self) -> impl Iterator<Item = (usize, OfLayer)> + '_ {
        let count = self.wall.layers.len();
        self.wall.layers.iter().enumerate().map(move |(at, layer)| {
            let (role, material) = kind_of(layer);
            let layer = OfLayer {
                place: count - at,
                role,
                material,
            };
            (at, layer)
        })
    }

    /// Its corners in plan, as it is built at the corners of the house.
    fn corners(&self) -> [DVec2; 4] {
        let thick = self.wall.thickness();
        let ends = |face: Option<&super::on_wall::Face>| {
            face.map_or([0.0, self.wall.length()], |face| [face.from, face.to])
        };
        let count = self.wall.layers.len();
        let [a, b] = ends(self.faces.first());
        // Each layer has its two faces in the list.
        let [d, c] = ends((2 * count).checked_sub(1).and_then(|at| self.faces.get(at)));
        [(a, 0.0), (b, 0.0), (c, thick), (d, thick)].map(|(along, depth)| self.world(along, depth))
    }
}

/// How somebody looks at a view from the side.
#[derive(Debug, Clone, Copy)]
pub(super) struct Sight {
    right: DVec2,
    /// Level, to the one who looks.
    toward: DVec2,
    /// Everything in front of this is taken away.
    cut: Option<f64>,
    /// Nothing behind this is shown.
    back: Option<f64>,
}

impl Sight {
    /// None for a view from above or aslant. `key` is what the input calls the view.
    pub fn of((right, up): (DVec3, DVec3), input: &PlanInput, key: &str) -> Option<Self> {
        if up.z < 1.0 - 1e-6 {
            return None;
        }
        let mut views = input.views.iter();
        let own = views.find(|own| own.id == key);
        let cut = own.and_then(|own| own.cut.as_ref());
        let toward = right.cross(up);
        let place = cut.map(|cut| cut.plane.origin().dot(toward));
        let back = place.and_then(|place| Some(place - cut?.depth?));
        Some(Self {
            right: right.truncate(),
            toward: toward.truncate(),
            cut: place,
            back,
        })
    }

    fn place(&self, right: f64, front: f64) -> DVec2 {
        self.right * right + self.toward * front
    }

    /// Whether what is so near ends there only because the view cuts it.
    fn is_cut(&self, front: f64) -> bool {
        self.cut.is_some_and(|cut| front >= cut - MEANT)
    }

    /// Where an area of the plan lies to the right.
    fn span(&self, corners: &[DVec2]) -> (f64, f64) {
        let all = corners.iter().map(|at| at.dot(self.right));
        all.fold((f64::MAX, f64::MIN), |(low, high), at| {
            (low.min(at), high.max(at))
        })
    }

    fn edge_span(&self, surface: &Surface, end: SlopeEnd) -> (f64, f64) {
        let line = line_at(surface, end);
        let places: Vec<_> = line.iter().map(|at| at.truncate()).collect();
        self.span(&places)
    }

    /// A cut can pass beyond the ridge and still show the far slope. Depth is checked on
    /// that slope, only the projected station on its edge. Some(true) means seen end on.
    fn edge_at(&self, surface: &Surface, end: SlopeEnd, right: f64) -> Option<bool> {
        let (low, high) = self.edge_span(surface, end);
        (low - MEANT..=high + MEANT)
            .contains(&right)
            .then_some(high - low < MEANT)
    }

    pub(super) fn eaves_end_on(&self, surface: &Surface) -> bool {
        let (low, high) = self.edge_span(surface, SlopeEnd::Eaves);
        high - low < MEANT
    }

    /// Where the view meets a slope at a station.
    pub(super) fn meets(&self, surface: &Surface, right: f64) -> Option<f64> {
        self.front(&plan_of(surface), right)
    }

    /// Where a support can begin or end, including edges clipped by the view.
    fn stations(&self, ring: &[DVec2]) -> Vec<f64> {
        let mut places = Vec::new();
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            places.push(a.dot(self.right));
            let depth = (*b - *a).dot(self.toward);
            if depth.abs() > 1e-6 {
                for plane in [self.cut, self.back].into_iter().flatten() {
                    let t = (plane - a.dot(self.toward)) / depth;
                    if (0.0..1.0).contains(&t) {
                        places.push(a.lerp(*b, t).dot(self.right));
                    }
                }
            }
        }
        places
    }

    /// How near an area of the plan is to the one who looks, at a place to the right and behind the cut. None if nothing
    /// of it is seen there.
    fn front(&self, corners: &[DVec2], right: f64) -> Option<f64> {
        let (low, high) = self.span(corners);
        if !(low - MEANT..=high + MEANT).contains(&right) {
            return None;
        }
        let right = right.clamp(low, high);
        // A re-entrant corner may leave a gap between the first and last crossing.
        if let Some(cut) = self.cut
            && crate::wall_outline::inside(corners, self.place(right, cut))
        {
            return Some(cut);
        }
        let nexts = corners.iter().cycle().skip(1);
        let met = corners.iter().zip(nexts).flat_map(|(from, to)| {
            let [a, b] = [from, to].map(|at| at.dot(self.right) - right);
            let [near, far] = [from, to].map(|at| at.dot(self.toward));
            if (a - b).abs() < 1e-6 {
                let is_there = a.abs() < 1e-6;
                if let Some(cut) = self.cut
                    && is_there
                    && (near.min(far)..=near.max(far)).contains(&cut)
                {
                    return [Some(cut), None];
                }
                return [is_there.then_some(near), is_there.then_some(far)];
            }
            let share = a / (a - b);
            let is_there = (-1e-9..=1.0 + 1e-9).contains(&share);
            [is_there.then_some(near + (far - near) * share), None]
        });
        let cut = self.cut.unwrap_or(f64::MAX);
        let front = met
            .flatten()
            .filter(|at| *at <= cut + MEANT)
            .reduce(f64::max)?;
        self.back
            .is_none_or(|back| front >= back - MEANT)
            .then_some(front.min(cut))
    }

    /// Looking through a stair opening one sees its far rim, not a cut through the floor.
    fn floor_front(&self, plan: &FloorPlan, right: f64) -> Option<f64> {
        let front = self.front(&plan.corners, right)?;
        if !self.is_cut(front) {
            return Some(front);
        }
        let at = self.place(right, front);
        for hole in &plan.openings {
            let along = hole.along.normalize_or(DVec2::X);
            let offset = at - hole.middle;
            let x = hole.length / 2.0 + hole.clear;
            let y = hole.width / 2.0 + hole.clear;
            if offset.dot(along).abs() < x - MEANT && offset.dot(along.perp()).abs() < y - MEANT {
                let mut clear = *hole;
                clear.length = 2.0 * x;
                clear.width = 2.0 * y;
                let rim = crate::floor_openings::corners_of(&clear);
                let reverse = Self {
                    toward: -self.toward,
                    cut: None,
                    back: None,
                    ..*self
                };
                let far = -reverse.front(&rim, right)?;
                return self
                    .back
                    .is_none_or(|back| far >= back - MEANT)
                    .then_some(far);
            }
        }
        Some(front)
    }
}

/// Something at the height of a point.
struct Found {
    off: f64,
    rank: usize,
    front: f64,
    up: Up,
    wall: Option<u32>,
    /// Where it was found on the plan.
    at: DVec2,
    /// What gives the place there as well.
    along: Option<Plan>,
}

/// The things of a house that points of elevations and sections hang on. They are looked at when a point asks for them.
#[derive(Debug)]
pub(super) struct Sides {
    doc: Arc<Doc>,
    /// The parts of the plan. A closed surface has no number: then it is the house as a whole, and there are none here.
    parts: Option<Vec<u64>>,
    /// The kinds and numbers of what these belong to.
    shown: OnceLock<BTreeSet<(&'static str, u32)>>,
    walls: OnceLock<Walls>,
    roofs: OnceLock<BTreeMap<u32, Roof>>,
}

impl Sides {
    /// Those that a plan of these parts shows.
    pub fn of(doc: Arc<Doc>, input: &PlanInput) -> Self {
        let parts: Vec<u64> = input.parts.iter().map(|part| part.id).collect();
        Self {
            parts: (!parts.contains(&0)).then_some(parts),
            ..Self::all(doc)
        }
    }

    /// Check whether named features still exist, without first drawing any view.
    pub(super) fn all(doc: Arc<Doc>) -> Self {
        Self {
            doc,
            parts: None,
            shown: OnceLock::new(),
            walls: OnceLock::new(),
            roofs: OnceLock::new(),
        }
    }

    fn is_shown(&self, kind: &'static str, number: u32) -> bool {
        self.parts.as_ref().is_none_or(|parts| {
            let shown = self.shown.get_or_init(|| {
                let units = self.doc.constructions.units();
                let own = parts.iter().filter_map(|part| units.get(&ElementId(*part)));
                own.copied().collect()
            });
            shown.contains(&(kind, number))
        })
    }

    pub fn walls(&self) -> &Walls {
        self.walls
            .get_or_init(|| Walls::among(|id| self.is_shown("wall", id.0), 0.0, &self.doc))
    }

    fn floors(&self) -> impl Iterator<Item = &FloorPlan> {
        let all = self.doc.constructions.iter();
        all.filter_map(|own| match &own.recipe {
            Recipe::Floor(plan) => Some(plan.as_ref()),
            _ => None,
        })
    }

    fn roof_plans(&self) -> impl Iterator<Item = &RoofPlan> {
        let all = self.doc.constructions.iter();
        all.filter_map(|own| match &own.recipe {
            Recipe::Roof(plan) => Some(plan.as_ref()),
            _ => None,
        })
    }

    fn roofs(&self) -> &BTreeMap<u32, Roof> {
        self.roofs.get_or_init(|| {
            let plans = self.roof_plans();
            let own = plans.filter_map(|plan| Some((plan.number, plan.roof().ok()?)));
            own.collect()
        })
    }

    fn slope(&self, of: OfSlope) -> Result<(&RoofPlan, &Surface), Lost> {
        let mut plans = self.roof_plans();
        let plan = plans.find(|plan| plan.number == of.roof);
        let plan = plan.ok_or(Lost::Roof(of.roof))?;
        let mut surfaces = self
            .roofs()
            .get(&of.roof)
            .into_iter()
            .flat_map(|own| &own.surfaces);
        let own = surfaces.find(|own| {
            let mut sides = own.sides.iter();
            own.band == of.part && sides.any(|side| plan.side_id(*side) == of.side)
        });
        let own = own.ok_or(Lost::RoofSide {
            roof: of.roof,
            side: of.side,
        })?;
        Ok((plan, own))
    }

    /// The jambs of the openings that one sees in a view, from the sill to the head.
    pub fn jambs(&self, sight: &Sight) -> Vec<[[DVec3; 2]; 2]> {
        let mut all = Vec::new();
        for own in &self.walls().own {
            for opening in &own.openings {
                let ends = [opening.position, opening.position + opening.width];
                let foot = own.wall.base + opening.sill;
                let middle = foot + opening.height / 2.0;
                let face = self.facing(own, sight);
                let along = f64::midpoint(ends[0], ends[1]);
                let right = own.world(along, face).dot(sight.right);
                // From its end there is nothing to see of it.
                if own.way.dot(sight.right).abs() < FROM_ITS_END {
                    continue;
                }
                let Some(front) = sight.front(&own.corners(), right) else {
                    continue;
                };
                if self.is_hidden(sight, right, middle, front) {
                    continue;
                }
                all.push(ends.map(|along| {
                    let at = own.world(along, face);
                    [foot, foot + opening.height].map(|z| at.extend(z))
                }));
            }
        }
        all
    }

    /// The depth of the face of a wall that one looks at.
    fn facing(&self, own: &Standing, sight: &Sight) -> f64 {
        if own.into.dot(sight.toward) > 0.0 {
            own.wall.thickness()
        } else {
            0.0
        }
    }

    /// Whether a wall stands before a place that is so near. What is level with its upper edge is not seen either.
    pub(super) fn is_hidden(&self, sight: &Sight, right: f64, z: f64, front: f64) -> bool {
        self.walls().own.iter().any(|own| {
            let before = sight.front(&own.corners(), right);
            before.is_some_and(|before| {
                let along = own.along_of(sight.place(right, before));
                let (foot, top) = (own.foot(along, None), own.top(along, None));
                before > front + IN_FRONT && foot + 1.0 < z && z <= top + MEANT
            })
        })
    }

    fn opening(&self, wall: u32, opening: u32) -> Result<(&Standing, &Opening), Lost> {
        let own = self.walls().get(wall)?;
        let hole = own
            .openings
            .iter()
            .find(|o| o.id.0 == opening)
            .ok_or(Lost::Opening { wall, opening })?;
        Ok((own, hole))
    }

    /// A witness can start at the house corner. It is the opening itself, not the
    /// corner, that must still show. Seen end-on it must be cut within the jambs.
    fn opening_front(&self, own: &Standing, opening: &Opening, sight: &Sight) -> Option<f64> {
        let start = opening.position;
        let end = start + opening.width;
        let sill = own.wall.base + opening.sill;
        let head = sill + opening.height;
        let wall = own.corners();
        let visible = |right: f64| {
            let front = sight.front(&wall, right)?;
            let along = own.along_of(sight.place(right, front));
            if !(start - MEANT..=end + MEANT).contains(&along) {
                return None;
            }
            [sill.midpoint(head), head, (sill + 2.0).min(head)]
                .into_iter()
                .any(|z| !self.is_hidden(sight, right, z, front))
                .then_some(front)
        };
        let thick = own.wall.thickness();
        let face = if own.way.dot(sight.right).abs() < FROM_ITS_END {
            thick / 2.0
        } else {
            self.facing(own, sight)
        };
        let centre = own.world(start.midpoint(end), face).dot(sight.right);
        if let Some(front) = visible(centre) {
            return Some(front);
        }
        let jambs = [
            own.world(start, 0.0),
            own.world(end, 0.0),
            own.world(end, thick),
            own.world(start, thick),
        ];
        let mut places = sight.stations(&jambs);
        self.beside_screens(sight, &mut places);
        places.into_iter().find_map(visible)
    }

    /// The edge of a screen can be the first place that still shows a support.
    fn beside_screens(&self, sight: &Sight, places: &mut Vec<f64>) {
        for wall in &self.walls().own {
            let (low, high) = sight.span(&wall.corners());
            places.extend([low - MEANT - 1e-6, high + MEANT + 1e-6]);
        }
    }

    /// A different floor or roof in the gap makes a witness past the end ambiguous.
    fn sees_floor(&self, plan: &FloorPlan, sight: &Sight, right: f64) -> bool {
        self.is_shown("floor", plan.number)
            && sight.floor_front(plan, right).is_some_and(|front| {
                let base = plan.height_at(FloorFace::Joists, sight.place(right, front));
                faces(&of_floor(plan)).iter().any(|(_, _, _, face)| {
                    !self.is_hidden(sight, right, base + face * plan.factor(), front)
                })
            })
    }

    fn sees_roof(&self, plan: &RoofPlan, sight: &Sight, right: f64) -> bool {
        if !self.is_shown("roof", plan.number) {
            return false;
        }
        let Some(roof) = self.roofs().get(&plan.number) else {
            return false;
        };
        roof.surfaces.iter().any(|surface| {
            let Some(front) = sight.front(&plan_of(surface), right) else {
                return false;
            };
            let z = surface.height_at(sight.place(right, front));
            let cos = surface.pitch.cos().max(1e-3);
            faces(&of_roof(plan))
                .iter()
                .any(|(_, _, _, face)| !self.is_hidden(sight, right, z + face / cos, front))
        })
    }

    /// What somebody points at from the side. None if there is nothing but air.
    pub fn at(&self, point: DVec3, sight: &Sight) -> Option<(Fit, OnSide)> {
        let (right, z) = (point.truncate().dot(sight.right), point.z);
        let mut found = Vec::new();
        self.on_walls(right, z, sight, &mut found);
        self.on_floors(right, z, sight, &mut found);
        self.on_roofs(right, z, sight, &mut found);
        let steps = |off: f64| (off.abs() * 100.0).round();
        found.sort_by(|a, b| {
            let by_place = steps(a.off).total_cmp(&steps(b.off));
            let by_place = by_place.then(b.front.round().total_cmp(&a.front.round()));
            let is_other = |own: &Found| !matches!(own.up, Up::Sill { .. } | Up::Head { .. });
            let by_place = by_place.then(is_other(a).cmp(&is_other(b)));
            by_place.then(a.rank.cmp(&b.rank))
        });
        let mut all = found.into_iter();
        let best = all.find_map(|own| self.on_found(own, right, z, sight));
        best.or_else(|| {
            // Only its place along a wall can be something.
            let own = self.wall_at(right, z, sight)?;
            let (is_thing, _, along) = self.along(own, right, sight)?;
            let front = sight.front(&own.corners(), right)?;
            let foot = own.foot(own.along_of(sight.place(right, front)), None);
            let up = Up::Foot {
                wall: own.wall.id.0,
                layer: None,
                by: z - foot,
            };
            let fit = if is_thing { Fit::Line } else { Fit::Inside };
            self.if_there(fit, (up, along, front), right, z, sight)
        })
    }

    /// The point on one of those things.
    fn on_found(&self, own: Found, right: f64, z: f64, sight: &Sight) -> Option<(Fit, OnSide)> {
        let (is_thing, along) = if let Some(along) = own.along {
            (true, along)
        } else {
            let wall = match own.wall {
                Some(wall) => self.walls().get(wall).ok(),
                // What one sees there gives a place, and nothing else would be found by its height.
                None => self.wall_at(right, z, sight),
            };
            let place = wall.and_then(|wall| self.along(wall, right, sight));
            let is_own = own.wall.is_some();
            match place.filter(|(is_thing, ..)| *is_thing || is_own) {
                Some((is_thing, _, along)) => (is_thing, along),
                None => (false, self.beside(right, z, own.at, sight, wall)),
            }
        };
        let fit = if is_thing { Fit::Corner } else { Fit::Line };
        self.if_there(fit, (own.up, along, own.front), right, z, sight)
    }

    /// The point if it is found again where somebody pointed at.
    fn if_there(
        &self,
        fit: Fit,
        (up, along, front): (Up, Plan, f64),
        right: f64,
        z: f64,
        sight: &Sight,
    ) -> Option<(Fit, OnSide)> {
        let at_cut = up.at_cut(self, sight, front);
        let own = OnSide { up, along, at_cut };
        let now = own.caught(self, sight)?;
        let off = [now.truncate().dot(sight.right) - right, now.z - z];
        let is_there = off.iter().all(|off| off.abs() <= MEANT + 1e-6);
        is_there.then_some((fit, own))
    }

    fn on_walls(&self, right: f64, z: f64, sight: &Sight, found: &mut Vec<Found>) {
        for own in &self.walls().own {
            let Some(front) = sight.front(&own.corners(), right) else {
                continue;
            };
            let wall = own.wall.id.0;
            let at = sight.place(right, front);
            let along = own.along_of(at);
            let mut put = |rank: usize, height: f64, up: Up| {
                let off = height - z;
                if off.abs() <= MEANT {
                    found.push(Found {
                        off,
                        rank,
                        front,
                        up,
                        wall: Some(wall),
                        at,
                        along: None,
                    });
                }
            };
            // In front of an opening its own height is meant and not that of the wall. A door stands on the foot.
            for opening in &own.openings {
                let to = opening.position + opening.width;
                if !(opening.position - MEANT..=to + MEANT).contains(&along) {
                    continue;
                }
                let sill = own.wall.base + opening.sill;
                let id = opening.id.0;
                if opening.sill.abs() > MEANT {
                    put(0, sill, Up::Sill { wall, opening: id });
                }
                put(0, sill + opening.height, Up::Head { wall, opening: id });
            }
            let layers = own.layers().map(|(at, layer)| (3, Some(at), Some(layer)));
            for (rank, at, layer) in std::iter::once((0, None, None)).chain(layers) {
                let (foot, top) = (own.foot(along, at), own.top(along, at));
                let by = 0.0;
                let of = layer.clone();
                put(
                    rank + 3,
                    foot,
                    Up::Foot {
                        wall,
                        layer: of,
                        by,
                    },
                );
                put(rank + 3, top, Up::Top { wall, layer });
            }
        }
    }

    fn on_floors(&self, right: f64, z: f64, sight: &Sight, found: &mut Vec<Found>) {
        for plan in self.floors() {
            let floor = plan.number;
            if !self.is_shown("floor", floor) {
                continue;
            }
            let Some(front) = sight.floor_front(plan, right) else {
                continue;
            };
            let base = plan.height_at(FloorFace::Joists, sight.place(right, front));
            for (rank, layer, is_upper, height) in faces(&of_floor(plan)) {
                let off = base + height * plan.factor() - z;
                if off.abs() <= MEANT {
                    found.push(Found {
                        off,
                        rank,
                        front,
                        up: Up::Floor {
                            floor,
                            layer,
                            is_upper,
                        },
                        wall: None,
                        at: sight.place(right, front),
                        along: None,
                    });
                }
            }
        }
    }

    fn on_roofs(&self, right: f64, z: f64, sight: &Sight, found: &mut Vec<Found>) {
        for plan in self.roof_plans() {
            if !self.is_shown("roof", plan.number) {
                continue;
            }
            let faces = faces(&of_roof(plan));
            let Some(roof) = self.roofs().get(&plan.number) else {
                continue;
            };
            for surface in &roof.surfaces {
                let slope = OfSlope {
                    roof: plan.number,
                    side: surface.sides.first().map_or(0, |side| plan.side_id(*side)),
                    part: surface.band,
                };
                let Some(front) = sight.front(&plan_of(surface), right) else {
                    continue;
                };
                let at = sight.place(right, front);
                let ends = [SlopeEnd::Ridge, SlopeEnd::Eaves].map(|end| {
                    let is_place = sight.edge_at(surface, end, right)?;
                    let own = height_of(surface, end)?;
                    let along = is_place.then_some(Plan::Edge { slope, end });
                    Some((0, own, Some(end), along))
                });
                let over = (4, surface.height_at(at), None, None);
                let cos = surface.pitch.cos().max(1e-3);
                for (more, own, edge, along) in ends.into_iter().flatten().chain([over]) {
                    for (rank, layer, is_upper, face) in &faces {
                        let height = match edge {
                            Some(SlopeEnd::Ridge) => ridge_height(roof, surface, *face),
                            _ => None,
                        };
                        let off = height.unwrap_or(own + face / cos) - z;
                        if off.abs() > MEANT {
                            continue;
                        }
                        found.push(Found {
                            off,
                            rank: rank + more,
                            front,
                            up: Up::Roof {
                                slope,
                                layer: layer.clone(),
                                is_upper: *is_upper,
                                edge,
                            },
                            wall: None,
                            at,
                            along: along.clone(),
                        });
                    }
                }
            }
        }
    }

    /// The wall that one sees at a place.
    fn wall_at(&self, right: f64, z: f64, sight: &Sight) -> Option<&Standing> {
        let own = self.walls().own.iter().filter_map(|own| {
            let front = sight.front(&own.corners(), right)?;
            let along = own.along_of(sight.place(right, front));
            let is_there = own.foot(along, None) - MEANT <= z && z <= own.top(along, None) + MEANT;
            is_there.then_some((front, own))
        });
        own.max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, own)| own)
    }

    /// What of a wall lies so far to the right, whether that is a thing and no mere distance, and where it is.
    fn along(&self, own: &Standing, right: f64, sight: &Sight) -> Option<(bool, DVec2, Plan)> {
        let thick = own.wall.thickness();
        let outer = (2 * own.wall.layers.len()).checked_sub(1);
        let of_face = |at: Option<usize>| at.and_then(|at| own.faces.get(at));
        let whole = [of_face(Some(0)), of_face(outer)];
        let stops = own.stops().flat_map(|(stop, along)| {
            let rank = usize::from(matches!(stop, Along::Middle { .. }));
            let faces = whole.into_iter().flatten();
            faces.map(move |face| (rank, stop, along, face))
        });
        let count = 2 * own.wall.layers.len();
        let ends = own.faces.iter().take(count).flat_map(|face| {
            [(Along::First, face.from), (Along::Last, face.to)]
                .map(|(stop, along)| (2 + face.rank, stop, along, face))
        });
        let near = stops.chain(ends).filter_map(|(rank, stop, along, face)| {
            let at = own.world(along, face.depth);
            let off = (at.dot(sight.right) - right).abs();
            (off <= MEANT).then_some((off, rank, at.dot(sight.toward), stop, at, face))
        });
        let near = near.min_by(|a, b| {
            let steps = |off: f64| (off * 100.0).round();
            let by_place = steps(a.0).total_cmp(&steps(b.0)).then(a.1.cmp(&b.1));
            by_place.then(b.2.total_cmp(&a.2))
        });
        if let Some((.., stop, at, face)) = near {
            return Some((true, at, Plan::Wall(own.on(stop, face.across.clone()))));
        }
        let turn = own.way.dot(sight.right);
        if turn.abs() < FROM_ITS_END {
            let depth = (right - own.wall.start.dot(sight.right)) / own.into.dot(sight.right);
            let is_first = own.way.dot(sight.toward) < 0.0;
            let (stop, along) = if is_first {
                (Along::First, 0.0)
            } else {
                (Along::Last, own.wall.length())
            };
            let is_in = (-MEANT..=thick + MEANT).contains(&depth);
            let on = || own.on(stop, own.face_at(depth));
            return is_in.then(|| (false, own.world(along, depth), Plan::Wall(on())));
        }
        let depth = self.facing(own, sight);
        let along = (right - own.world(0.0, depth).dot(sight.right)) / turn;
        let face = if depth > 0.0 { whole[1] } else { whole[0] }?;
        let on = || own.on(own.end_at(along), face.across.clone());
        own.reaches(along)
            .then(|| (false, own.world(along, depth), Plan::Wall(on())))
    }

    /// Keep a clicked wall or the wall of an opening. Otherwise prefer a wall
    /// spanning the station, nearest in depth if several stand at the same height.
    fn beside(
        &self,
        right: f64,
        z: f64,
        at: DVec2,
        sight: &Sight,
        wall: Option<&Standing>,
    ) -> Plan {
        let near = wall.or_else(|| {
            self.walls()
                .own
                .iter()
                .map(|own| {
                    let (low, high) = sight.span(&own.corners());
                    let aside = (low - right).max(right - high).max(0.0);
                    let (foot, top) = (own.wall.base, own.wall.base + own.wall.highest());
                    let height = (foot - z).max(z - top).max(0.0);
                    let front = sight.front(&own.corners(), right);
                    let depth = front.map_or(f64::MAX, |f| (f - at.dot(sight.toward)).abs());
                    (front.is_none(), aside + height, depth, own)
                })
                .min_by(|a, b| {
                    a.0.cmp(&b.0)
                        .then(a.1.total_cmp(&b.1))
                        .then(a.2.total_cmp(&b.2))
                })
                .map(|(_, _, _, own)| own)
        });
        near.map_or(Plan::Free(at.to_array()), |own| {
            Plan::Near(ByWall::at_wall(&own.wall, at))
        })
    }

    /// How a floor or a roof is called.
    fn called(&self, kind: &str, id: u32) -> (String, String) {
        let name = match kind {
            "floor" => self
                .floors()
                .find(|own| own.number == id)
                .map(|own| &own.name),
            _ => self
                .roof_plans()
                .find(|own| own.number == id)
                .map(|own| &own.name),
        };
        let name = name.map_or("", |name| name.trim());
        let german = if kind == "floor" { "Decke" } else { "Dach" };
        if name.is_empty() {
            (format!("{kind} {id}"), format!("{german} {id}"))
        } else {
            (format!("{kind} “{name}”"), format!("{german} „{name}“"))
        }
    }
}

fn plan_of(surface: &Surface) -> Vec<DVec2> {
    surface.polygon.iter().map(|at| at.truncate()).collect()
}

/// The same finished ridge as on the permit, also when the point names
/// just one layer. A slope ending in a hip or a break may have no ridge.
fn ridge_height(roof: &Roof, surface: &Surface, face: f64) -> Option<f64> {
    let index = roof
        .surfaces
        .iter()
        .position(|own| std::ptr::eq(own, surface))?;
    roof.lines
        .iter()
        .filter(|line| {
            matches!(
                line.kind,
                frato_roof::LineKind::Ridge | frato_roof::LineKind::TopEdge
            ) && (line.surface == index || line.other == Some(index))
        })
        .filter_map(|line| crate::roof_plan::line_height(roof, line, face))
        .reduce(f64::max)
}

/// The corners of a slope on its lowest or its highest line.
fn line_at(surface: &Surface, end: SlopeEnd) -> Vec<DVec3> {
    let Some(height) = height_of(surface, end) else {
        return Vec::new();
    };
    let corners = surface.polygon.iter();
    let own = corners.filter(|at| (at.z - height).abs() <= MEANT);
    own.copied().collect()
}

fn height_of(surface: &Surface, end: SlopeEnd) -> Option<f64> {
    let heights = surface.polygon.iter().map(|at| at.z);
    match end {
        SlopeEnd::Eaves => heights.reduce(f64::min),
        SlopeEnd::Ridge => heights.reduce(f64::max),
    }
}

impl OfLayer {
    fn is_sound(&self) -> bool {
        (1..=MOST_LAYERS).contains(&self.place)
    }

    /// `timbers` is what the timbers are called there.
    fn said(&self, timbers: [&str; 2], from: [&str; 2]) -> [String; 2] {
        if self.role == LayerRole::Framing {
            return [
                format!(" of the {}", timbers[0]),
                format!(" der {}", timbers[1]),
            ];
        }
        let place = self.place;
        [
            format!(" of layer {place} counted from {}", from[0]),
            format!(" der {place}. Schicht von {}", from[1]),
        ]
    }
}

impl Up {
    fn at_cut(&self, sides: &Sides, sight: &Sight, front: f64) -> bool {
        sight.is_cut(front) && (matches!(self, Self::Floor { .. }) || self.climbs(sides))
    }

    /// Whether its height depends on how deep in the view it is.
    fn climbs(&self, sides: &Sides) -> bool {
        let of_wall = |wall: u32, is_top: bool| {
            let own = sides.walls().get(wall);
            own.is_ok_and(|own| own.climbs(is_top))
        };
        match self {
            Self::Foot { wall, .. } => of_wall(*wall, false),
            Self::Top { wall, .. } => of_wall(*wall, true),
            Self::Roof {
                slope, edge: None, ..
            } => {
                let own = sides.slope(*slope);
                own.is_ok_and(|(_, surface)| surface.pitch.abs() > 1e-6)
            }
            _ => false,
        }
    }

    /// The one test for a real, visible point, whether new or kept.
    fn seen_height(
        &self,
        sides: &Sides,
        right: f64,
        sight: &Sight,
        at_cut: bool,
    ) -> Result<(f64, f64), Lost> {
        let unseen = |is_roof, id| Lost::Unseen {
            is_roof,
            id,
            at_cut,
        };
        let (front, lost) = match self {
            Self::Sill { wall, .. }
            | Self::Head { wall, .. }
            | Self::Foot { wall, .. }
            | Self::Top { wall, .. } => {
                let own = sides.walls().get(*wall)?;
                (sight.front(&own.corners(), right), unseen(false, *wall))
            }
            Self::Floor { floor, .. } => {
                let plan = sides
                    .floors()
                    .find(|plan| plan.number == *floor && sides.is_shown("floor", *floor));
                (
                    plan.and_then(|plan| sight.floor_front(plan, right)),
                    Lost::Floor(*floor),
                )
            }
            Self::Roof { slope, edge, .. } => {
                let (_, surface) = sides.slope(*slope)?;
                let lost = unseen(true, slope.roof);
                if !sides.is_shown("roof", slope.roof)
                    || edge.is_some_and(|end| sight.edge_at(surface, end, right).is_none())
                {
                    return Err(lost);
                }
                (sight.front(&plan_of(surface), right), lost)
            }
        };
        let front = front
            .filter(|front| !at_cut || sight.is_cut(*front))
            .ok_or(lost)?;
        let z = self.height(sides, sight.place(right, front))?;
        if sides.is_hidden(sight, right, z, front) {
            return Err(lost);
        }
        Ok((z, front))
    }

    /// Possible ends of this support, including the limits of the cut and screening walls.
    fn stations(&self, sides: &Sides, sight: &Sight) -> Option<Vec<f64>> {
        let mut places = match self {
            Up::Floor { floor, .. } => {
                sight.stations(&sides.floors().find(|p| p.number == *floor)?.corners)
            }
            Up::Roof { slope, edge, .. } => {
                let surface = sides.slope(*slope).ok()?.1;
                let mut stations = sight.stations(&plan_of(surface));
                if let Some(end) = edge {
                    let line = line_at(surface, *end);
                    stations.extend(line.iter().map(|at| at.truncate().dot(sight.right)));
                }
                stations
            }
            Up::Foot { wall, .. }
            | Up::Top { wall, .. }
            | Up::Head { wall, .. }
            | Up::Sill { wall, .. } => {
                let own = sides.walls().get(*wall).ok()?;
                let mut stations = sight.stations(&own.corners());
                if self.climbs(sides) {
                    let face = sides.facing(own, sight);
                    let ends = [0.0, own.wall.length()].into_iter();
                    let places = ends.chain(own.wall.line.iter().map(|at| at.x));
                    stations.extend(places.map(|along| own.world(along, face).dot(sight.right)));
                }
                stations
            }
        };
        sides.beside_screens(sight, &mut places);
        Some(places)
    }

    /// A kept point and the preferred station of a new chain follow the same rule.
    fn witness(
        &self,
        sides: &Sides,
        sight: &Sight,
        right: f64,
        at_cut: bool,
    ) -> Result<(f64, f64), Lost> {
        if let Self::Head { wall, opening } | Self::Sill { wall, opening } = *self {
            let (own, hole) = sides.opening(wall, opening)?;
            let front = sides
                .opening_front(own, hole, sight)
                .ok_or(Lost::HiddenOpening { wall, opening })?;
            let sill = own.wall.base + hole.sill;
            return Ok((
                if matches!(self, Self::Head { .. }) {
                    sill + hole.height
                } else {
                    sill
                },
                front,
            ));
        }
        self.seen_height(sides, right, sight, at_cut)
            .or_else(|lost| {
                self.past_end(sides, sight, right, at_cut)
                    .or_else(|| self.same_eaves(sides, sight, right, at_cut))
                    .ok_or(lost)
            })
    }

    /// More overhang takes the eaves behind the house under the wall top. The level still
    /// shows where another slope of the same roof has its eaves at the same height.
    fn same_eaves(
        &self,
        sides: &Sides,
        sight: &Sight,
        right: f64,
        at_cut: bool,
    ) -> Option<(f64, f64)> {
        let Self::Roof {
            slope,
            layer,
            is_upper,
            edge: edge @ Some(SlopeEnd::Eaves),
        } = self
        else {
            return None;
        };
        let z = self.height(sides, DVec2::ZERO).ok()?;
        let (plan, _) = sides.slope(*slope).ok()?;
        let roof = sides.roofs().get(&slope.roof)?;
        roof.surfaces.iter().find_map(|surface| {
            let other = Self::Roof {
                slope: OfSlope {
                    roof: slope.roof,
                    side: plan.side_id(*surface.sides.first()?),
                    part: surface.band,
                },
                layer: layer.clone(),
                is_upper: *is_upper,
                edge: *edge,
            };
            let seen = other.seen_height(sides, right, sight, at_cut).ok();
            let (height, front) = seen.or_else(|| other.past_end(sides, sight, right, at_cut))?;
            ((height - z).abs() <= 0.01).then_some((z, front))
        })
    }

    /// The end of a ridge moves by half the change in house depth. A level already
    /// dimensioned there keeps its station, but only the original support can give its height.
    fn past_end(
        &self,
        sides: &Sides,
        sight: &Sight,
        right: f64,
        at_cut: bool,
    ) -> Option<(f64, f64)> {
        if self.climbs(sides) {
            return None;
        }
        let mut over_own_roof = false;
        match self {
            Self::Floor { floor, .. } => {
                let plan = sides.floors().find(|p| p.number == *floor)?;
                // Neither a stair opening nor a screen counts as a receding end.
                if sight.front(&plan.corners, right).is_some()
                    || sides
                        .floors()
                        .any(|p| p.number != *floor && sides.sees_floor(p, sight, right))
                {
                    return None;
                }
            }
            Self::Roof { slope, edge, .. } => {
                let (plan, surface) = sides.slope(*slope).ok()?;
                if sight.front(&plan_of(surface), right).is_some()
                    && edge.is_none_or(|end| sight.edge_at(surface, end, right).is_some())
                {
                    return None;
                }
                if sides
                    .roof_plans()
                    .any(|p| p.number != slope.roof && sides.sees_roof(p, sight, right))
                {
                    return None;
                }
                over_own_roof = sides.sees_roof(plan, sight, right);
            }
            Self::Foot { wall, .. } | Self::Top { wall, .. } => {
                let own = sides.walls().get(*wall).ok()?;
                if sight.front(&own.corners(), right).is_some() {
                    return None;
                }
            }
            Self::Sill { .. } | Self::Head { .. } => return None,
        }
        self.stations(sides, sight)?
            .into_iter()
            .filter(|place| over_own_roof || (place - right).abs() <= PAST_END + 1e-6)
            .find_map(|place| self.seen_height(sides, place, sight, at_cut).ok())
    }

    fn height(&self, sides: &Sides, at: DVec2) -> Result<f64, Lost> {
        let opening_in = |wall: u32, opening: u32| {
            let (own, found) = sides.opening(wall, opening)?;
            Ok((own.wall.base + found.sill, found.height))
        };
        let index = |own: &Standing, layer: &Option<OfLayer>| {
            let Some(layer) = layer else {
                return Ok(None);
            };
            let lost = Lost::Layer {
                wall: own.wall.id.0,
                place: layer.place,
                is_framing: layer.role == LayerRole::Framing,
            };
            own.index_of(layer).map(Some).ok_or(lost)
        };
        let is_framing = |layer: &Option<OfLayer>| {
            let mut own = layer.iter();
            own.any(|own| own.role == LayerRole::Framing)
        };
        match self {
            Self::Sill { wall, opening } => opening_in(*wall, *opening).map(|(sill, _)| sill),
            Self::Head { wall, opening } => {
                opening_in(*wall, *opening).map(|(sill, height)| sill + height)
            }
            Self::Foot { wall, layer, by } => {
                let own = sides.walls().get(*wall)?;
                Ok(own.foot(own.along_of(at), index(own, layer)?) + by)
            }
            Self::Top { wall, layer } => {
                let own = sides.walls().get(*wall)?;
                Ok(own.top(own.along_of(at), index(own, layer)?))
            }
            Self::Floor {
                floor,
                layer,
                is_upper,
            } => {
                let plan = sides.floors().find(|plan| plan.number == *floor);
                let plan = plan.ok_or(Lost::Floor(*floor))?;
                let face = face_of(&of_floor(plan), layer.as_ref(), *is_upper);
                let face = face.ok_or(Lost::FloorLayer {
                    floor: *floor,
                    place: layer.as_ref().map_or(1, |layer| layer.place),
                    is_framing: is_framing(layer),
                })?;
                Ok(plan.height_at(FloorFace::Joists, at) + face * plan.factor())
            }
            Self::Roof {
                slope,
                layer,
                is_upper,
                edge,
            } => {
                let (plan, surface) = sides.slope(*slope)?;
                let face = face_of(&of_roof(plan), layer.as_ref(), *is_upper);
                let face = face.ok_or(Lost::RoofLayer {
                    roof: slope.roof,
                    place: layer.as_ref().map_or(1, |layer| layer.place),
                    is_framing: is_framing(layer),
                })?;
                if *edge == Some(SlopeEnd::Ridge)
                    && let Some(roof) = sides.roofs().get(&slope.roof)
                    && let Some(height) = ridge_height(roof, surface, face)
                {
                    return Ok(height);
                }
                let own = edge.and_then(|end| height_of(surface, end));
                let own = own.unwrap_or_else(|| surface.height_at(at));
                Ok(own + face / surface.pitch.cos().max(1e-3))
            }
        }
    }

    fn said(&self, sides: &Sides) -> Message {
        let wall_called = |wall: u32| Lost::called(wall, Some(sides.walls()));
        let of_wall = |wall: u32, layer: &Option<OfLayer>, [en, de]: [&str; 2]| {
            let (wall_en, wall_de) = wall_called(wall);
            let own = layer.as_ref();
            let own = own.map(|own| own.said(["studs", "Ständer"], ["the outside", "außen"]));
            let [layer_en, layer_de] = own.unwrap_or_default();
            Message::new(
                format!("{en}{layer_en} of {wall_en}"),
                format!("{de}{layer_de} der {wall_de}"),
            )
        };
        let face = |is_upper: bool| {
            if is_upper {
                ["upper face", "Oberseite"]
            } else {
                ["underside", "Unterseite"]
            }
        };
        match self {
            Self::Sill { wall, opening } => {
                let (en, de) = wall_called(*wall);
                Message::new(
                    format!("sill of opening {opening} in {en}"),
                    format!("Brüstung der Öffnung {opening} in der {de}"),
                )
            }
            Self::Head { wall, opening } => {
                let (en, de) = wall_called(*wall);
                Message::new(
                    format!("head of opening {opening} in {en}"),
                    format!("Sturz der Öffnung {opening} in der {de}"),
                )
            }
            Self::Foot { wall, by, .. } if *by != 0.0 => {
                let (en, de) = wall_called(*wall);
                let by = by.round();
                Message::new(
                    format!("{by} mm above the foot of {en}"),
                    format!("{by} mm über dem Fuß der {de}"),
                )
            }
            Self::Foot { wall, layer, .. } => of_wall(*wall, layer, ["foot", "Fuß"]),
            Self::Top { wall, layer } => of_wall(*wall, layer, ["top", "Oberkante"]),
            Self::Floor {
                floor,
                layer,
                is_upper,
            } => {
                let (floor_en, floor_de) = sides.called("floor", *floor);
                let own = layer.as_ref();
                let own = own.map(|own| own.said(["joists", "Balken"], ["above", "oben"]));
                let ([en, de], [layer_en, layer_de]) = (face(*is_upper), own.unwrap_or_default());
                Message::new(
                    format!("{en}{layer_en} of {floor_en}"),
                    format!("{de}{layer_de} der {floor_de}"),
                )
            }
            Self::Roof {
                slope,
                layer,
                is_upper,
                edge,
            } => {
                let (roof_en, roof_de) = sides.called("roof", slope.roof);
                let own = layer.as_ref();
                let own = own.map(|own| own.said(["rafters", "Sparren"], ["above", "oben"]));
                let ([en, de], [layer_en, layer_de]) = (face(*is_upper), own.unwrap_or_default());
                let [edge_en, edge_de] = edge.map_or(["", ""], |end| slope.end_said(end, sides));
                Message::new(
                    format!("{en}{layer_en}{edge_en}, {roof_en}"),
                    format!("{de}{layer_de}{edge_de}, {roof_de}"),
                )
            }
        }
    }
}

impl OfSlope {
    fn end_said(self, end: SlopeEnd, sides: &Sides) -> [&'static str; 2] {
        let above = Self {
            part: self.part.saturating_add(1),
            ..self
        };
        let is_bend = match end {
            SlopeEnd::Eaves => self.part > 0,
            SlopeEnd::Ridge => sides.slope(above).is_ok(),
        };
        match end {
            _ if is_bend => [" at the bend", " am Knick"],
            SlopeEnd::Eaves => [" at the eaves", " an der Traufe"],
            SlopeEnd::Ridge => [" at the ridge", " am First"],
        }
    }
}

impl OnSide {
    /// Two free stations picked square across one slope measure the thickness.
    /// Keeping both plan positions would measure a diagonal after a resize.
    pub(super) fn across_roof(
        &mut self,
        from: &Self,
        house: &[Sides; 2],
        sight: DVec3,
    ) -> Option<()> {
        let face = |point: &Self| match point.up {
            Up::Roof {
                slope, edge: None, ..
            } if matches!(point.along, Plan::Free(_) | Plan::Near(_)) => Some(slope),
            _ => None,
        };
        let slope = face(from)?;
        if face(self)? != slope {
            return None;
        }
        let [before, after] = house;
        let normal = |sides: &Sides| {
            let n = sides.slope(slope).ok()?.1.normal();
            (n.dot(sight).abs() < 1e-8).then_some(n)
        };
        let old = self.now(before, None).ok()? - from.now(before, None).ok()?;
        let old = old - sight * sight.dot(old);
        if old.length() < 1e-6 || old.cross(normal(before)?).length() > 1e-6 {
            return None;
        }
        let start = from.now(after, None).ok()?;
        let end = self.now(after, None).ok()?;
        let n = normal(after)?;
        let foot = start + n * n.dot(end - start) + sight * sight.dot(end - start);
        if foot.distance(end) > 1e-6 {
            self.along = match &self.along {
                Plan::Free(_) => Plan::Free(foot.truncate().to_array()),
                Plan::Near(by) => {
                    let wall = after.walls().get(by.numbers().0).ok()?;
                    Plan::Near(ByWall::at_wall(&wall.wall, foot.truncate()))
                }
                _ => return None,
            };
        }
        Some(())
    }

    pub(super) fn position(&self, sides: &Sides) -> Result<DVec2, Lost> {
        match &self.along {
            Plan::Wall(wall) => wall.now(sides.walls()).map(|at| at.truncate()),
            Plan::Edge { slope, end } => sides.slope(*slope).map(|(_, surface)| {
                let line = line_at(surface, *end);
                let count = line.len().max(1) as f64;
                line.iter().map(|at| at.truncate()).sum::<DVec2>() / count
            }),
            Plan::Near(by) => by.now(&sides.doc).ok_or(Lost::Wall(by.numbers().0)),
            Plan::Free(at) => Ok(DVec2::from_array(*at)),
        }
    }

    /// A pick and a width must meet their support, even after the station has been anchored.
    pub(super) fn caught(&self, sides: &Sides, sight: &Sight) -> Option<DVec3> {
        let at = self.position(sides).ok()?;
        let (z, _) = self
            .up
            .seen_height(sides, at.dot(sight.right), sight, self.at_cut)
            .ok()?;
        Some(at.extend(z))
    }

    /// Automatic chains start at the house corner whenever a kept witness could
    /// stay there. Only then try the closest visible station of the same support.
    pub(super) fn measured(&self, sides: &Sides, sight: &Sight, z: f64) -> Option<Self> {
        let left = self.position(sides).ok()?.dot(sight.right);
        let climbs = self.up.climbs(sides);
        // Half a millimetre in height can mean centimetres beyond a sloping wall.
        let fits = |height: f64| (height - z).abs() <= if climbs { 1e-6 } else { MEANT + 1e-6 };
        let place = |right: f64, front: f64| {
            let wall = match self.up {
                Up::Sill { wall, .. } | Up::Head { wall, .. } => sides.walls().get(wall).ok(),
                _ => None,
            };
            let along = if right == left && wall.is_none() {
                self.along.clone()
            } else {
                sides.beside(right, z, sight.place(right, front), sight, wall)
            };
            Self {
                up: self.up.clone(),
                along,
                at_cut: self.up.at_cut(sides, sight, front),
            }
        };
        if !climbs && !fits(self.up.height(sides, DVec2::ZERO).ok()?) {
            return None;
        }
        if let Ok((height, front)) = self.up.witness(sides, sight, left, false)
            && fits(height)
        {
            return Some(place(left, front));
        }
        if matches!(self.up, Up::Sill { .. } | Up::Head { .. }) {
            return None;
        }
        let mut places = self.up.stations(sides, sight)?;
        places.sort_by(|a, b| (a - left).abs().total_cmp(&(b - left).abs()));
        places.into_iter().find_map(|right| {
            let (height, front) = self.up.seen_height(sides, right, sight, false).ok()?;
            if !fits(height) {
                return None;
            }
            let mut own = place(right, front);
            if let Up::Roof {
                slope,
                edge: Some(end),
                ..
            } = self.up
            {
                let surface = sides.slope(slope).ok()?.1;
                if sight.edge_at(surface, end, right)? {
                    own.along = Plan::Edge { slope, end };
                }
            }
            Some(own)
        })
    }

    /// Where it is in the world, or what of it is missing.
    pub(super) fn now(&self, sides: &Sides, sight: Option<&Sight>) -> Result<DVec3, Lost> {
        let at = self.position(sides);
        // What gives the height says better what is gone than what gives the place.
        if at.is_err() {
            self.up.height(sides, DVec2::ZERO)?;
        }
        let at = at?;
        let height = match sight {
            Some(sight) => {
                self.up
                    .witness(sides, sight, at.dot(sight.right), self.at_cut)?
                    .0
            }
            None => self.up.height(sides, at)?,
        };
        Ok(at.extend(height))
    }

    /// What gives its height, in the words of an answer.
    pub(super) fn said_up(&self, sides: &Sides) -> Message {
        self.up.said(sides)
    }

    /// The same of its place on the plan.
    pub(super) fn said_along(&self, sides: &Sides) -> Message {
        match &self.along {
            Plan::Wall(wall) => wall.said(sides.walls()),
            Plan::Edge { slope, end } => {
                let (en, de) = sides.called("roof", slope.roof);
                let [edge_en, edge_de] = slope.end_said(*end, sides);
                Message::new(format!("{en}{edge_en}"), format!("{de}{edge_de}"))
            }
            Plan::Near(by) => {
                let (en, de) = Lost::called(by.numbers().0, Some(sides.walls()));
                Message::new(
                    format!("nothing there, it keeps its distance to {en}"),
                    format!("dort an nichts, Abstand zur {de} bleibt"),
                )
            }
            Plan::Free(_) => Message::new("nothing, it stays there", "nichts, er bleibt stehen"),
        }
    }

    /// Lets a place that is only beside a wall go on beside another one if its own was there `before` and is gone.
    pub fn let_go(&mut self, before: &Doc, doc: &Doc) {
        if let Plan::Near(by) = &self.along
            && by.now(doc).is_none()
            && let Some((at, next)) = by.anew(before, doc)
        {
            self.along = next.map_or(Plan::Free(at.to_array()), Plan::Near);
        }
    }

    /// Whether [`Self::let_go`] has something to do.
    pub fn is_loose(&self, doc: &Doc) -> bool {
        matches!(&self.along, Plan::Near(by) if by.now(doc).is_none())
    }

    /// The numbers that nothing else may get as long as it names them.
    pub fn say_numbers(&self, named: &mut Named) {
        let mut wall = |(wall, opening): (u32, Option<u32>)| {
            named.unit("wall", wall);
            opening
                .into_iter()
                .for_each(|own| named.unit("opening", own));
        };
        match &self.up {
            Up::Sill { wall: id, opening } | Up::Head { wall: id, opening } => {
                wall((*id, Some(*opening)));
            }
            Up::Foot { wall: id, .. } | Up::Top { wall: id, .. } => wall((*id, None)),
            Up::Floor { floor, .. } => named.unit("floor", *floor),
            Up::Roof { slope, .. } => named.unit("roof", slope.roof),
        }
        match &self.along {
            Plan::Wall(own) => {
                let (id, opening) = own.numbers();
                named.unit("wall", id);
                opening
                    .into_iter()
                    .for_each(|own| named.unit("opening", own));
            }
            Plan::Near(own) => named.unit("wall", own.numbers().0),
            Plan::Edge { slope, .. } => named.unit("roof", slope.roof),
            Plan::Free(_) => {}
        }
    }

    pub fn is_sound(&self) -> bool {
        let is_layer = |layer: &Option<OfLayer>| layer.as_ref().is_none_or(OfLayer::is_sound);
        let up = match &self.up {
            Up::Sill { .. } | Up::Head { .. } => true,
            Up::Foot { layer, by, .. } => is_layer(layer) && is_near(&[*by, 0.0, 0.0]),
            Up::Top { layer, .. } | Up::Floor { layer, .. } | Up::Roof { layer, .. } => {
                is_layer(layer)
            }
        };
        up && match &self.along {
            Plan::Wall(wall) => wall.is_sound(),
            Plan::Edge { .. } => true,
            Plan::Near(by) => by.is_sound(),
            Plan::Free([x, y]) => is_near(&[*x, *y, 0.0]),
        }
    }
}
