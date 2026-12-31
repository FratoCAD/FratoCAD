//! What an elevation or a section gets dimensions at: heights from the ground to the ridge, and widths over the walls
//! and their openings or over the posts. Every place hangs on the house in the form that a clicked one has.

use std::collections::BTreeMap;

use frato_command::Message;
use frato_drawing::{HeightMark, PlanInput, SheetView};
use frato_geom::{DVec2, DVec3};
use frato_timber::ElementId;
use serde_json::{Value, json};

use super::super::anchor::{Anchor, On, Scene};
use super::super::on_side::{Sides, Sight};
use super::super::on_wall::{Along, Face, MEANT, Standing};
use super::{Stop, Wanted};
use crate::doc::Doc;
use crate::floor_plan::Surface;
use crate::permit::{Asked, NO_PAGE, Shared};
use crate::recipe::Recipe;
use crate::session::Session;
use crate::tied::Place;

/// Places closer than this are the same one, in mm.
pub(super) const SAME: f64 = 1.0;
/// What runs along the way one looks is seen from its end, up to this sine of the angle.
const FROM_ITS_END: f64 = 0.02;
/// Section dimensions use the wall faces only below 0.1° from square.
const SQUARE: f64 = 0.1_f64.to_radians();
/// A post stands plumb within one degree.
const PLUMB: f64 = 0.999_847;
/// Posts are looked for so far above the lowest place, as on the ground plan of a building of single timbers.
const CUT_OF_POSTS: f64 = 1000.0;
/// An opening is seen if it is seen so far from its jambs, and in its middle.
const INTO_OPENING: f64 = 5.0;

/// The names of the kinds of marks, as [`HeightMark::keys`] begin.
const STOREY: &str = "storey-";
const GROUND: &str = "ground";

/// An opening that one sees, or that the section goes through.
struct Seen {
    wall: u32,
    opening: u32,
    /// None if it stands on the foot of its wall.
    sill: Option<f64>,
    head: f64,
    /// Its place among the storeys from below.
    storey: usize,
    /// Its jambs along the view. None if it is only cut.
    jambs: Option<[Stop; 2]>,
}

impl Seen {
    fn heights(&self) -> impl Iterator<Item = f64> {
        self.sill.into_iter().chain([self.head])
    }

    fn is_among(&self, heights: &[f64]) -> bool {
        self.heights().all(|own| has(heights, own))
    }
}

/// Whether a place is one of these.
pub(super) fn has(all: &[f64], at: f64) -> bool {
    all.iter().any(|own| (own - at).abs() < SAME)
}

/// A view from the side with the house behind it.
pub(super) struct Facade<'a> {
    session: &'a Session,
    doc: &'a Doc,
    view: &'a SheetView,
    scene: Scene<'a>,
    input: &'a PlanInput,
    sides: &'a Sides,
    sight: Sight,
    right: DVec2,
    toward: DVec2,
    /// How near to the one who looks the section lies.
    cut: Option<f64>,
    marks: Vec<HeightMark>,
}

impl<'a> Facade<'a> {
    /// None if the view does not show a house from the side.
    pub fn of(session: &'a Session, view: &'a SheetView, scene: Scene<'a>) -> Option<Self> {
        let input = scene.plan.input();
        let sight = Sight::of((view.right, view.up), input, scene.view)?;
        let sides = scene.origins.sides.as_ref()?;
        let toward = view.right.cross(view.up).truncate();
        let own = input.views.iter().find(|own| own.id == scene.view)?;
        let plane = own.cut.as_ref().map(|cut| cut.plane.origin().truncate());
        let mut marks = own.heights.clone();
        if marks.is_empty() {
            // Only the sheets of a permit have marks. Another plan can show a part of the house.
            marks = marks_of_house(session, toward).unwrap_or_default();
            let [low, high] = [view.low, view.high].map(|at| view.point(at).z);
            marks.retain(|mark| (low - SAME..=high + SAME).contains(&mark.at));
        }
        marks.sort_by(|a, b| a.at.total_cmp(&b.at));
        Some(Self {
            session,
            doc: session.history.state(),
            view,
            scene,
            input,
            sides,
            sight,
            right: view.right.truncate(),
            toward,
            cut: plane.map(|at| at.dot(toward)),
            marks,
        })
    }

    /// Where a point lies on a line that measures upwards or to the right, in mm of the building.
    pub fn along(&self, point: DVec3, is_up: bool) -> f64 {
        if is_up {
            point.z
        } else {
            point.truncate().dot(self.right)
        }
    }

    fn right_of(&self, at: DVec2) -> f64 {
        at.dot(self.right)
    }

    /// A place in the form of a file, if it is where it is meant to be. That form is the only one that other modules can
    /// write.
    fn hung(&self, up: &Value, along: &Value, meant: (Option<f64>, Option<f64>)) -> Option<Anchor> {
        let side = json!({ "side": { "up": up, "along": along } });
        let mut own: Anchor = serde_json::from_value(side).ok()?;
        let On::Side { side } = &mut *own else {
            return None;
        };
        if let Some(height) = meant.1 {
            **side = side.measured(self.sides, &self.sight, height)?;
            return Some(own);
        }
        let now = side.caught(self.sides, &self.sight)?;
        ((meant.0? - self.along(now, false)).abs() <= MEANT + 1e-6).then_some(own)
    }

    fn walls(&self) -> impl Iterator<Item = &'a Standing> {
        self.sides.walls().own.iter()
    }

    /// The inner and the outer face of a wall.
    fn faces(own: &Standing) -> [Option<&Face>; 2] {
        let outer = (2 * own.wall.layers.len()).checked_sub(1);
        [own.faces.first(), outer.and_then(|at| own.faces.get(at))]
    }

    /// How near the ends of a wall are, the farthest first.
    fn reach(&self, own: &Standing) -> (f64, f64) {
        let faces = Self::faces(own).into_iter().flatten();
        let ends = faces.flat_map(|face| [face.from, face.to].map(|at| own.world(at, face.depth)));
        let ends = ends.map(|at| at.dot(self.toward));
        ends.fold((f64::MAX, f64::MIN), |(low, high), at| {
            (low.min(at), high.max(at))
        })
    }

    /// Whether the section leaves something of a wall.
    fn is_left(&self, own: &Standing) -> bool {
        self.cut.is_none_or(|cut| self.reach(own).0 < cut - MEANT)
    }

    fn is_cut(&self, own: &Standing) -> bool {
        let (back, front) = self.reach(own);
        self.cut
            .is_some_and(|cut| back < cut - MEANT && cut + MEANT < front)
    }

    fn is_from_its_end(&self, own: &Standing) -> bool {
        own.way.dot(self.right).abs() < FROM_ITS_END
    }

    /// The storey that a wall stands in, by the height of its finished floor.
    fn storey_of(&self, own: &Standing) -> usize {
        let storeys = self.storeys();
        let far = |at: &f64| (at - own.wall.base).abs();
        let near = storeys.iter().enumerate();
        let near = near.min_by(|a, b| far(a.1).total_cmp(&far(b.1)));
        near.map_or(0, |(at, _)| at)
    }

    /// The finished floors, or the feet of the walls without any.
    fn storeys(&self) -> Vec<f64> {
        let is_storey = |mark: &&HeightMark| mark.keys.iter().any(|key| key.starts_with(STOREY));
        let mut all: Vec<f64> = self
            .marks
            .iter()
            .filter(is_storey)
            .map(|own| own.at)
            .collect();
        if all.is_empty() {
            all = self.walls().map(|own| own.wall.base).collect();
            all.sort_by(f64::total_cmp);
            all.dedup_by(|a, b| (*a - *b).abs() < SAME);
        }
        all
    }

    /// Roof openings have no dimension anchors. Count only those facing the viewer and in the picture.
    pub fn roof_windows(&self) -> usize {
        let visible = |uphill: DVec2, at: DVec3| {
            let paper = self.view.see(at);
            let front = at.truncate().dot(self.toward);
            uphill.dot(self.toward) < -1e-6
                && self.cut.is_none_or(|cut| front <= cut + MEANT)
                && paper.cmpge(self.view.low).all()
                && paper.cmple(self.view.high).all()
                && !self
                    .sides
                    .is_hidden(&self.sight, self.along(at, false), at.z, front)
        };
        let mut count = 0;
        for own in self.doc.constructions.iter() {
            let Recipe::Roof(plan) = &own.recipe else {
                continue;
            };
            if plan.dormers.is_empty() && plan.openings.is_empty() {
                continue;
            }
            let Ok(roof) = plan.roof() else {
                continue;
            };
            for dormer in plan.placed(&roof) {
                if let Some(([a, b, ..], [_, height])) = dormer.window_place()
                    && visible(
                        dormer.shape.uphill,
                        a.midpoint(b) + DVec3::Z * (height / 2.0),
                    )
                {
                    count += 1;
                }
            }
            for window in &plan.openings {
                if window.kind == frato_roof::OpeningKind::Window
                    && let Some(slope) = crate::roof_openings::surface_at(&roof, window.middle)
                    && visible(
                        slope.uphill,
                        window.middle.extend(slope.height_at(window.middle)),
                    )
                {
                    count += 1;
                }
            }
        }
        count
    }

    /// The openings that one sees whole, and those that the section goes through. Walls hide what is behind them.
    fn openings(&self) -> Vec<Seen> {
        let mut all = Vec::new();
        for own in self.walls().filter(|own| self.is_left(own)) {
            let storey = self.storey_of(own);
            let thick = own.wall.thickness();
            let is_ending = self.is_from_its_end(own);
            let is_outer = own.into.dot(self.toward) > 0.0;
            let depth = match (is_ending, is_outer) {
                (true, _) => thick / 2.0,
                (false, true) => thick,
                (false, false) => 0.0,
            };
            for opening in &own.openings {
                let ends = [opening.position, opening.position + opening.width];
                let (wall, id) = (own.wall.id.0, opening.id.0);
                let sill = own.wall.base + opening.sill;
                let head = sill + opening.height;
                let is_seen_at = |along: f64| {
                    let at = own.world(along, depth).extend(head);
                    let found = self.sides.at(at, &self.sight);
                    let found = found.and_then(|(_, side)| serde_json::to_value(side).ok());
                    let head = json!({ "at": "head", "wall": wall, "opening": id });
                    found.is_some_and(|side| side.get("up") == Some(&head))
                };
                let middle = f64::midpoint(ends[0], ends[1]);
                let into = INTO_OPENING.min(opening.width / 4.0);
                let places = [ends[0] + into, middle, ends[1] - into];
                // Probe inside both jambs and across the opening, not just at the head. Extra
                // quarter points catch narrow screens between a jamb and the centre.
                let dz = INTO_OPENING.min(opening.height / 4.0);
                let covered = |along| {
                    let at = own.world(along, depth);
                    [sill + dz, sill.midpoint(head), head - dz]
                        .into_iter()
                        .any(|z| {
                            self.sides.is_hidden(
                                &self.sight,
                                self.right_of(at),
                                z,
                                at.dot(self.toward),
                            )
                        })
                };
                let quarters = [ends[0].midpoint(middle), ends[1].midpoint(middle)];
                if !is_seen_at(middle)
                    || (!is_ending
                        && (!places.into_iter().all(is_seen_at)
                            || places.into_iter().chain(quarters).any(covered)))
                {
                    continue;
                }
                let jambs = (!is_ending).then(|| {
                    let jambs = [Along::Near { opening: id }, Along::Far { opening: id }];
                    let [near, far] = jambs;
                    let near = self.jamb(own, (near, ends[0], depth), is_outer)?;
                    Some([near, self.jamb(own, (far, ends[1], depth), is_outer)?])
                });
                all.push(Seen {
                    wall,
                    opening: id,
                    sill: (opening.sill.abs() > MEANT).then_some(sill),
                    head,
                    storey,
                    jambs: jambs.flatten(),
                });
            }
        }
        all
    }

    fn jamb(
        &self,
        own: &Standing,
        (stop, along, depth): (Along, f64, f64),
        is_outer: bool,
    ) -> Option<Stop> {
        let [inner, outer] = Self::faces(own);
        let face = if is_outer { outer } else { inner }?;
        let right = self.right_of(own.world(along, depth));
        self.on_plan(own, (stop, face), right)
    }

    /// A place along the view on a wall, at the foot of the lowest wall that is there, so that the line from it to the
    /// dimension runs over nothing.
    fn on_plan(&self, own: &Standing, (stop, face): (Along, &Face), right: f64) -> Option<Stop> {
        let along = serde_json::to_value(own.on(stop, face.across.clone())).ok()?;
        let along = json!({ "wall": along });
        let mut feet: Vec<&Standing> = self.walls().filter(|own| self.is_left(own)).collect();
        feet.sort_by(|a, b| {
            let is_other = |wall: &Standing| wall.wall.id != own.wall.id;
            let by_height = a.wall.base.total_cmp(&b.wall.base);
            by_height.then(is_other(a).cmp(&is_other(b)))
        });
        let place = feet.into_iter().find_map(|foot| {
            let up = json!({ "at": "foot", "wall": foot.wall.id.0 });
            self.hung(&up, &along, (Some(right), None))
        });
        Some(Stop {
            at: right,
            place: place?,
        })
    }

    /// The outermost places of the walls to the left and to the right. Of several the nearest one.
    fn ends(&self, is_there: impl Fn(&Standing) -> bool) -> Option<[Stop; 2]> {
        let mut all = Vec::new();
        for own in self.walls().filter(|own| is_there(own)) {
            for face in Self::faces(own).into_iter().flatten() {
                for (stop, along) in [(Along::First, face.from), (Along::Last, face.to)] {
                    let at = own.world(along, face.depth);
                    all.push((self.right_of(at), at.dot(self.toward), own, stop, face));
                }
            }
        }
        let steps = |at: f64| (at * 100.0).round();
        all.sort_by(|a, b| {
            let by_place = steps(a.0).total_cmp(&steps(b.0));
            by_place.then(b.1.total_cmp(&a.1))
        });
        let mut firsts = all.iter();
        let first = firsts.find_map(|own| self.on_plan(own.2, (own.3, own.4), own.0))?;
        // From the right the nearest one comes last of those in one place.
        let right = all.last()?.0;
        let mut lasts = all.iter().filter(|own| steps(own.0) == steps(right));
        let last = lasts.find_map(|own| self.on_plan(own.2, (own.3, own.4), own.0))?;
        Some([first, last])
    }

    // ---- heights ----

    /// The preferred station of a height: the left corner of the house.
    fn left(&self) -> Option<(f64, Value)> {
        let [first, _] = self.ends(|own| self.is_left(own))?;
        let own = serde_json::to_value(&first.place).ok()?;
        Some((first.at, own.get("side")?.get("along")?.clone()))
    }

    /// The place at a mark. None if nothing of the house gives this height.
    fn at_mark(&self, mark: &HeightMark, left: Option<&(f64, Value)>) -> Option<Stop> {
        let hung = |up: &Value| self.hung(up, &left?.1, (None, Some(mark.at)));
        let is_of = |kind: &str| mark.keys.iter().any(|key| key.starts_with(kind));
        let floors = || {
            let all = self.doc.constructions.iter();
            let floors = all.filter_map(|own| match &own.recipe {
                Recipe::Floor(plan) => Some(plan),
                _ => None,
            });
            let mut near = floors.filter(|plan| {
                (plan.lowest(Surface::Top) - mark.at).abs() <= MEANT
                    && (!is_of("floor-") || mark.keys.contains(&format!("floor-{}", plan.number)))
            });
            near.find_map(|plan| {
                let up = json!({ "at": "floor", "floor": plan.number, "is_upper": true });
                if left.is_some() {
                    return hung(&up);
                }
                let corner = plan
                    .corners
                    .iter()
                    .min_by(|a, b| self.right_of(**a).total_cmp(&self.right_of(**b)))?;
                self.hung(
                    &up,
                    &json!({"free":corner.to_array()}),
                    (None, Some(mark.at)),
                )
            })
        };
        let walls = |end: &str| {
            let mut all = self.walls();
            all.find_map(|own| hung(&json!({ "at": end, "wall": own.wall.id.0 })))
        };
        // Beside a wall it stays as far over the foot of that as it is.
        let beside = || {
            let mut all = self.walls();
            all.find_map(|own| {
                let by = mark.at - own.wall.base;
                hung(&json!({ "at": "foot", "wall": own.wall.id.0, "by": by }))
            })
        };
        let place = if is_of("eaves-") || is_of("ridge-") {
            let end = if is_of("eaves-") { "eaves" } else { "ridge" };
            self.at_roof(mark, end, left)
        } else if is_of("floor-") {
            floors()
        } else if is_of("bottom") || is_of("top") {
            self.on_timber(mark.at)
        } else {
            floors()
                .or_else(|| walls("foot"))
                .or_else(|| walls("top"))
                .or_else(|| (is_of(GROUND) || is_of("zero")).then(beside).flatten())
        }?;
        Some(Stop { at: mark.at, place })
    }

    /// The upper face of a roof at its lower or its upper edge.
    fn at_roof(&self, mark: &HeightMark, end: &str, left: Option<&(f64, Value)>) -> Option<Anchor> {
        let plans = self.doc.constructions.iter();
        let mut plans = plans.filter_map(|own| match &own.recipe {
            Recipe::Roof(plan) => Some(plan),
            _ => None,
        });
        plans.find_map(|plan| {
            let key = format!("{end}-{}", plan.number);
            let whole = mark.keys.contains(&key);
            let prefix = format!("{key}-side-");
            if !whole && !mark.keys.iter().any(|key| key.starts_with(&prefix)) {
                return None;
            }
            let roof = plan.roof().ok()?;
            roof.surfaces
                .iter()
                .filter_map(|surface| {
                    let side = plan.side_id(*surface.sides.first()?);
                    if !whole && !mark.keys.contains(&format!("{prefix}{side}")) {
                        return None;
                    }
                    let (roof, band) = (plan.number, surface.band);
                    let up = json!({ "at": "roof", "roof": roof, "side": side, "part": band,
                    "is_upper": true, "edge": end });
                    // Without walls it hangs on the edge itself.
                    let edge = || {
                        let edge = json!({ "roof": roof, "side": side, "part": band, "end": end });
                        json!({ "edge": edge })
                    };
                    let along = left.map_or_else(edge, |(_, along)| along.clone());
                    let own = self.hung(&up, &along, (None, Some(mark.at)))?;
                    let On::Side { side } = &*own else {
                        return None;
                    };
                    let right = self.right_of(side.position(self.sides).ok()?);
                    // A hip seen end-on may be farther left but is gone as soon as
                    // that side becomes a gable. Prefer the eaves running past the corner.
                    let end_on = end == "eaves" && self.sight.eaves_end_on(surface);
                    let distance = match left {
                        Some((at, _)) if end == "eaves" => (right - at).abs(),
                        _ => right,
                    };
                    // Of two equal eaves the nearer one is the one in view.
                    let front = match end {
                        "eaves" => self.sight.meets(surface, right).unwrap_or(f64::MIN),
                        _ => 0.0,
                    };
                    Some((end_on, distance, front, own))
                })
                .min_by(|a, b| {
                    let by_place = a.0.cmp(&b.0).then(a.1.total_cmp(&b.1));
                    by_place.then(b.2.total_cmp(&a.2))
                })
                .map(|(.., own)| own)
        })
    }

    /// The place of a timber or panel that is so high, as far to the left as there is one.
    fn on_timber(&self, height: f64) -> Option<Anchor> {
        let mut best: Option<(f64, u64, DVec3)> = None;
        for part in self.input.parts.iter().filter(|part| part.id != 0) {
            for at in &part.mesh.positions {
                let at = part.frame.point_to_world(*at);
                let right = self.along(at, false);
                let is_better = best.is_none_or(|(known, ..)| right < known - MEANT);
                if (at.z - height).abs() <= MEANT / 10.0 && is_better {
                    best = Some((right, part.id, at));
                }
            }
        }
        let (_, id, at) = best?;
        self.on_part(ElementId(id), at)
    }

    fn on_part(&self, id: ElementId, at: DVec3) -> Option<Anchor> {
        let place = self.scene.model.element(id)?.frame.point_to_local(at);
        let anchor = Place::on(id, place, self.scene.model)?.into();
        Some(super::super::own_commands::measured_anchor(
            self.doc, self.view, anchor,
        ))
    }

    /// The chain of heights with the usual openings, and one farther inside with those that differ from them. `there` are
    /// the heights that chains of the view have already. Besides, how many heights are in neither.
    pub fn heights(&self, there: &[f64]) -> (Vec<Wanted>, usize, Vec<String>) {
        let left = self.left();
        let left = left.as_ref();
        let is_house = self.walls().next().is_some();
        let only_ground = |mark: &HeightMark| mark.keys.iter().all(|key| key == GROUND);
        let marks = self.marks.iter();
        // Nothing carries the ground beside a building without walls.
        let marks = marks.filter(|mark| is_house || !only_ground(mark));
        let mut missing = Vec::new();
        let mut main = Vec::new();
        for mark in marks {
            if let Some(stop) = self.at_mark(mark, left) {
                main.push(stop);
            } else if !has(there, mark.at) {
                missing.push(mark.text.clone());
            }
        }
        let openings = self.openings();
        let storeys = self.storeys();
        let heights = |all: &[Stop]| all.iter().map(|own| own.at).collect::<Vec<f64>>();
        let mut left_over: Vec<&Seen> = openings.iter().collect();
        let mut further = Vec::new();
        for is_first in [true, false] {
            let known = heights(&main);
            left_over.retain(|own| !own.is_among(&known));
            for (index, floor) in storeys.iter().enumerate() {
                let own = left_over.iter().filter(|own| own.storey == index);
                let own: Vec<&Seen> = own.copied().collect();
                let Some(usual) = usual(&own, &known, there) else {
                    continue;
                };
                let chain = if is_first { &mut main } else { &mut further };
                if !is_first {
                    let mut marks = self.marks.iter();
                    let floor = marks.find(|mark| (mark.at - floor).abs() < SAME);
                    chain.extend(floor.and_then(|mark| self.at_mark(mark, left)));
                }
                chain.extend(self.of_opening(usual, left.map(|(_, along)| along)));
            }
        }
        let mut known = heights(&main);
        known.extend(heights(&further));
        let mut rest: Vec<f64> = Vec::new();
        for own in left_over.iter().flat_map(|own| own.heights()) {
            if !has(&known, own) && !has(&rest, own) {
                rest.push(own);
            }
        }
        let chains = [
            (further, 1, Message::new("further heights", "weitere Höhen")),
            (main, 0, Message::new("heights", "Höhen")),
        ];
        let chains = chains.map(|(stops, rank, what)| Wanted::new(true, rank, what, stops));
        (chains.into_iter().flatten().collect(), rest.len(), missing)
    }

    /// The sill and the head of an opening.
    fn of_opening(&self, own: &Seen, left: Option<&Value>) -> Vec<Stop> {
        let ends = [("sill", own.sill), ("head", Some(own.head))];
        let stops = ends.into_iter().filter_map(|(end, at)| {
            let up = json!({ "at": end, "wall": own.wall, "opening": own.opening });
            let at = at?;
            let place = self.hung(&up, left?, (None, Some(at)))?;
            Some(Stop { at, place })
        });
        stops.collect()
    }

    // ---- widths ----

    /// The chains below the view, from the inner one to the one over the whole, and which walls a section cuts
    /// aslant, which have no place in them.
    pub fn widths(&self, notes: &mut Vec<Message>) -> (Vec<Wanted>, Vec<String>) {
        let whole = Message::new("the whole width", "Gesamtbreite");
        if self.walls().next().is_none() {
            let (axes, ends) = self.posts(notes);
            let what = Message::new("the axes of the posts", "Achsen der Pfosten");
            let chains = [
                Wanted::new(false, 0, what, axes),
                Wanted::new(false, 1, whole, ends),
            ];
            return (chains.into_iter().flatten().collect(), Vec::new());
        }
        let is_section = self.cut.is_some();
        let square = |own: &Standing| own.way.dot(self.right).abs() < SQUARE.sin();
        let is_there = |own: &Standing| {
            if is_section {
                self.is_cut(own) && square(own)
            } else {
                true
            }
        };
        let is_askew = |own: &&Standing| self.is_cut(own) && !square(own);
        let askew = self
            .walls()
            .filter(is_askew)
            .map(|own| own.wall.id.0.to_string())
            .collect();
        let mut by_storey: Vec<Vec<Stop>> = self.storeys().iter().map(|_| Vec::new()).collect();
        if is_section {
            for own in self.walls().filter(|own| is_there(own)) {
                let [inner, outer] = Self::faces(own).map(|face| {
                    let face = face?;
                    let right = self.right_of(own.world(face.from, face.depth));
                    self.on_plan(own, (Along::First, face), right)
                });
                if let (Some(a), Some(b), Some(storey)) =
                    (inner, outer, by_storey.get_mut(self.storey_of(own)))
                {
                    storey.extend([a, b]);
                }
            }
        } else {
            for own in self.openings() {
                if let Some(storey) = by_storey.get_mut(own.storey) {
                    storey.extend(own.jambs.into_iter().flatten());
                }
            }
        }
        // In a section only complete pairs of cut faces can give the ends of the whole.
        let ends = if is_section {
            let faces = by_storey.iter().flatten();
            let first = faces.clone().min_by(|a, b| a.at.total_cmp(&b.at));
            let last = faces.max_by(|a, b| a.at.total_cmp(&b.at));
            first.zip(last).map(|(a, b)| [a.clone(), b.clone()])
        } else {
            self.ends(is_there)
        };
        let Some(ends) = ends else {
            return (Vec::new(), askew);
        };
        let mut chains: Vec<Wanted> = Vec::new();
        for (floor, mut stops) in self.storeys().iter().zip(by_storey) {
            let known = |pair: &[Stop]| {
                let [a, b] = pair else {
                    return false;
                };
                let matches =
                    |c: &Stop, d: &Stop| (a.at - c.at).abs() < SAME && (b.at - d.at).abs() < SAME;
                let same = |c: &Stop, d: &Stop| matches(c, d) || matches(d, c);
                same(&ends[0], &ends[1])
                    || chains.iter().any(|chain| {
                        chain
                            .stops
                            .windows(2)
                            .any(|s| matches!(s,[c,d] if same(c,d)))
                    })
            };
            if stops.chunks(2).all(known) {
                continue;
            }
            // A section measures what it cuts in this storey, an elevation goes from corner to corner.
            if !is_section {
                stops.extend(ends.iter().cloned());
            }
            let words = if is_section {
                ["the walls", "Wände"]
            } else {
                ["the openings", "Öffnungen"]
            };
            let what = if chains.is_empty() {
                Message::new(words[0], words[1])
            } else {
                let mut marks = self.marks.iter();
                let mark = marks.find(|mark| (mark.at - floor).abs() < SAME);
                let name = mark.map_or_else(|| format!("{floor:.0}"), |mark| mark.text.clone());
                Message::new(
                    format!("{} at {name}", words[0]),
                    format!("{} auf {name}", words[1]),
                )
            };
            let rank = chains.len() * 2;
            chains.extend(Wanted::new(false, rank, what, stops));
        }
        // The whole says nothing new beside a chain that has only its ends.
        let is_said = is_section
            && chains.iter().any(|own| {
                own.stops.len() == 2 && ends.iter().all(|end| has(&own.places(), end.at))
            });
        if !is_said {
            chains.extend(Wanted::new(false, 1, whole, ends.into()));
        }
        (chains, askew)
    }

    /// The axes of the posts that stand behind the cut, and their outermost faces.
    fn posts(&self, notes: &mut Vec<Message>) -> (Vec<Stop>, Vec<Stop>) {
        let model = self.scene.model;
        let view = self
            .input
            .views
            .iter()
            .find(|view| view.id == self.scene.view);
        let visible = self
            .input
            .parts
            .iter()
            .filter(|part| part.id != 0 && view.is_none_or(|view| !view.without.contains(&part.id)))
            .filter_map(|part| {
                let id = ElementId(part.id);
                Some((id, model.element(id)?))
            });
        let posts = visible
            .clone()
            .filter(|(_, own)| own.section().is_some() && own.frame.x().z.abs() >= PLUMB);
        let heights = visible.filter_map(|(_, own)| own.bounds().map(|b| b.min.z));
        let level = heights.fold(f64::MAX, f64::min) + CUT_OF_POSTS;
        let (mut axes, mut faces): (Vec<Stop>, Vec<Stop>) = (Vec::new(), Vec::new());
        for (id, own) in posts {
            let Some(around) = own.bounds() else {
                continue;
            };
            if !(around.min.z < level && level < around.max.z) {
                continue;
            }
            let section =
                crate::permit::section_at(self.session, id, own, level, self.right, self.toward);
            let section = match section {
                Ok(Some(section)) => section,
                Ok(None) => continue,
                Err(note) => {
                    notes.push(note);
                    return (Vec::new(), Vec::new());
                }
            };
            if self.cut.is_some_and(|cut| section.axis.y > cut + MEANT) {
                continue;
            }
            let world = |at: DVec2| (self.right * at.x + self.toward * at.y).extend(level);
            let put = |all: &mut Vec<Stop>, at: DVec3| {
                // The section has already identified this timber. Picking again
                // would solve its joints again and could lose an axis inside a notch.
                let local = own.frame.point_to_local(at);
                if let Some(place) = Place::on(id, local, model) {
                    all.push(Stop {
                        at: self.along(at, false),
                        place: place.into(),
                    });
                }
            };
            put(&mut axes, world(section.axis));
            put(&mut faces, world(section.left));
            put(&mut faces, world(section.right));
        }
        faces.sort_by(|a, b| a.at.total_cmp(&b.at));
        let ends = [faces.first(), faces.last()].into_iter().flatten();
        let ends = ends.cloned().collect();
        (axes, ends)
    }

    /// How far from the edge of its picture the building goes in the direction of a chain, on the paper.
    pub fn on_paper(&self, stops: &[f64], is_up: bool) -> [f64; 2] {
        let places = stops.iter().map(|at| {
            let point = if is_up {
                DVec3::new(self.view.origin.x, self.view.origin.y, *at)
            } else {
                (self.right * *at).extend(self.view.origin.z)
            };
            let at = self.view.see(point);
            if is_up { at.y } else { at.x }
        });
        let (low, high) = places.fold((f64::MAX, f64::MIN), |(low, high), at| {
            (low.min(at), high.max(at))
        });
        [low, high]
    }
}

/// The opening whose heights say the most: first one that a chain has already, then the one that leaves the fewest
/// unsaid, then the one that comes first.
fn usual<'a>(all: &[&'a Seen], known: &[f64], there: &[f64]) -> Option<&'a Seen> {
    let mut best: Option<((bool, usize), &Seen)> = None;
    for own in all {
        let mut with = known.to_vec();
        with.extend(own.heights());
        let count = all.iter().filter(|own| own.is_among(&with)).count();
        let worth = (own.is_among(there), count);
        if best.is_none_or(|(known, _)| worth > known) {
            best = Some((worth, own));
        }
    }
    best.map(|(_, own)| own)
}

/// The heights beside the elevation of a permit that looks the same way, or most nearly so. A permit alone knows where
/// ±0.00 and the finished floors of the storeys are.
fn marks_of_house(session: &Session, toward: DVec2) -> Option<Vec<HeightMark>> {
    let asked = Asked {
        stage: crate::building::Stage::After,
        views: vec!["elevations".to_owned()],
        scale: 100.0,
        text: 2.0,
        ground: None,
        closed: true,
        metres: false,
        german: true,
        single: true,
        paper: None,
        orientation: None,
        rest: BTreeMap::new(),
    };
    let plan = session.with_engine(|engine| {
        engine.wait_for_parts();
        engine.plan().cloned()
    })??;
    let wanted = session.permit_plans(&asked).ok()?.wanted;
    // Nothing of the parts is needed but their being there.
    let shared = Shared::new(false);
    let mut best: Option<(f64, Vec<HeightMark>)> = None;
    for own in &wanted {
        let request = asked.request(own, NO_PAGE);
        let ask = request.permit?;
        let Ok((input, _)) =
            session.permit_input(&plan, &request, &ask, &shared, &mut Default::default())
        else {
            continue;
        };
        let view = input.views.into_iter().next()?;
        let near = view.direction.toward()?.truncate().dot(toward);
        if best.as_ref().is_none_or(|(known, _)| near > *known) {
            best = Some((near, view.heights));
        }
    }
    best.map(|(_, marks)| marks)
}
