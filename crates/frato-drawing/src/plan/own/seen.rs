//! What of the parts can be measured in a view because it is drawn there: circles and straight edges. Each says what it
//! belongs to, so that a dimension can hang on that very thing and not on a place near by.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use frato_geom::{DVec2, DVec3, Shape};

use super::super::fasteners::PlanFastener;
use super::super::picture::{End, Picture, Placed};
use super::super::{Dimensions, Look, PlanInput, PlanView, SeenPlan, keys};
use crate::row::{Blank, Feature};

/// Something round that is seen as a circle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Round {
    pub middle: DVec3,
    pub diameter: f64,
    /// [`PlanPart::id`](crate::PlanPart::id) of the part it belongs to.
    pub part: u64,
    /// Its place among [`PlanPart::features`](crate::PlanPart::features). None if the timber itself is round.
    pub feature: Option<usize>,
    /// Its own bolt or screw is drawn over it. The middle is that of the bolt, but the circle itself is not seen.
    pub is_covered: bool,
}

/// A straight edge of a part, in the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeenEdge {
    pub part: u64,
    pub ends: [DVec3; 2],
}

/// What of the parts is at a place of a view, seen or hidden.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Near {
    /// Those that can lie over it.
    pub parts: Vec<u64>,
    /// The edges that pass it.
    pub edges: Vec<SeenEdge>,
}

/// The same for several places of one view.
#[derive(Debug, Clone, PartialEq)]
pub struct NearPlaces {
    /// Where right and up in the view go in the world.
    pub right: DVec3,
    pub up: DVec3,
    /// Parts are cut in this view. The edges that such a cut has are not among the others.
    pub is_cut: bool,
    pub places: Vec<Near>,
}

/// What lies at a place of a dimension line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Station {
    /// The outermost of the part on one side.
    End,
    Middle,
    /// A hole, by its place among [`PlanPart::features`](crate::PlanPart::features).
    Hole(usize),
}

/// What is seen of the round things in a view, found out when somebody asks.
pub(in crate::plan) type Rounds = OnceLock<Vec<Round>>;

/// A drawn line lies on a circle or on an edge if it is not farther from it than this, in mm.
const ON_LINE: f64 = 0.3;
/// A piece of an edge that is shorter tells no direction.
const LEAST_PIECE: f64 = 1.0;
/// Two edges run alike if they part by less than this, as the sine of the angle.
const ALIKE: f64 = 1e-3;

fn off_line(at: DVec2, [from, to]: [DVec2; 2]) -> f64 {
    match (to - from).try_normalize() {
        Some(way) => way.perp_dot(at - from).abs(),
        None => at.distance(from),
    }
}

/// Whether a piece of a line passes a place.
fn passes([from, to]: [DVec2; 2], at: DVec2, reach: f64) -> bool {
    let way = to - from;
    let square = way.length_squared();
    let share = if square > 0.0 {
        ((at - from).dot(way) / square).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (from + way * share).distance(at) <= reach
}

/// Whether a drawn line runs along a circle for more than one piece.
fn is_on_circle(line: &[DVec2], middle: DVec2, radius: f64) -> bool {
    line.windows(3).any(|three| {
        let mut off = three.iter().map(|at| (at.distance(middle) - radius).abs());
        off.all(|off| off <= ON_LINE)
    })
}

/// The lines of a view that show edges, with the number of the part among all. What is hidden does not count.
fn drawn_lines(picture: &Picture) -> impl Iterator<Item = (Option<usize>, &[DVec2])> {
    let strokes = picture.strokes.iter().filter(|stroke| !stroke.hidden);
    let strokes = strokes.map(|stroke| (picture.owner_index(stroke), stroke.points.as_slice()));
    let cuts = picture.cuts.iter();
    let cuts = cuts.flat_map(|cut| cut.lines.iter().map(|line| (cut.index, line.as_slice())));
    strokes.chain(cuts)
}

/// All that is round along the view: holes, round timbers from their end, and round pieces that were taken away. With
/// the number of the hole among those of the part.
fn round_things(placed: &crate::PlanPart, toward: Option<DVec3>) -> Vec<(Round, Option<usize>)> {
    let (part, frame) = (placed.id, &placed.frame);
    let round = |feature: Option<usize>, middle: DVec3, way: DVec3, diameter: f64| {
        let is_along =
            toward.is_none_or(|toward| frame.vector_to_world(way).dot(toward).abs() > 1.0 - 1e-6);
        is_along.then(|| Round {
            middle: frame.point_to_world(middle),
            diameter,
            part,
            feature,
            is_covered: false,
        })
    };
    let mut found = Vec::new();
    if let Blank::Round { diameter, .. } = placed.blank {
        let middle = DVec3::new(0.0, diameter / 2.0, diameter / 2.0);
        found.extend(round(None, middle, DVec3::X, diameter).map(|own| (own, None)));
    }
    let mut number = 0;
    for (index, feature) in placed.features.iter().enumerate() {
        match feature {
            Feature::Bore {
                point,
                direction,
                diameter,
                ..
            } => {
                number += 1;
                let own = round(Some(index), *point, *direction, *diameter);
                found.extend(own.map(|own| (own, Some(number))));
            }
            Feature::Hole {
                from, to, diameter, ..
            } => {
                number += 1;
                let way = (*to - *from).normalize_or(DVec3::X);
                let own = round(Some(index), *from, way, *diameter);
                found.extend(own.map(|own| (own, Some(number))));
            }
            Feature::Removed(Shape::Cylinder {
                frame: own, radius, ..
            }) => {
                let own = round(Some(index), own.origin(), own.z(), 2.0 * radius);
                found.extend(own.map(|own| (own, None)));
            }
            _ => {}
        }
    }
    found
}

impl crate::PlanPart {
    /// A named circle without laying out a plan. Without a direction, check only
    /// that the feature still exists, not whether it faces the viewer.
    pub fn circle(&self, feature: Option<usize>, toward: Option<DVec3>) -> Option<Round> {
        round_things(self, toward)
            .into_iter()
            .map(|(own, _)| own)
            .find(|own| own.feature == feature)
    }
}

/// Whether a fastener that is seen from its end in a view sits in this hole.
fn sits_in(own: &PlanFastener, round: &Round, picture: &Picture) -> bool {
    let is_drawn = |part: usize| picture.seen.iter().any(|seen| seen.index == part);
    let middle = picture.viewer.flat(round.middle);
    let ends = own.ends.map(|end| picture.viewer.flat(end));
    own.part.is_some_and(is_drawn)
        && own.wood.iter().any(|wood| wood.part == round.part)
        && ends.iter().all(|end| end.distance(middle) <= ON_LINE)
}

/// What is round and drawn in a view, that with a rim of its own first and what lies in front first. Holes that only
/// their own fastener covers come last.
fn rounds_of<'a>(
    parts: &[Placed],
    fasteners: impl Iterator<Item = &'a PlanFastener> + Clone,
    picture: &Picture,
) -> Vec<Round> {
    struct Curve<'a> {
        owner: Option<usize>,
        low: DVec2,
        high: DVec2,
        line: &'a [DVec2],
    }
    let curves = drawn_lines(picture).filter(|(_, line)| line.len() > 2);
    let curves = curves.map(|(owner, line)| {
        let all = line.iter();
        let (low, high) = all.fold((DVec2::MAX, DVec2::MIN), |(low, high), at| {
            (low.min(*at), high.max(*at))
        });
        Curve {
            owner,
            low,
            high,
            line,
        }
    });
    let curves: Vec<Curve<'_>> = curves.collect();
    let viewer = &picture.viewer;
    let mut found: Vec<(u8, f64, Round)> = Vec::new();
    for (index, placed) in parts.iter().enumerate() {
        for (own, hole) in round_things(&placed.part, Some(viewer.toward)) {
            let see = viewer.see(own.middle);
            let (middle, radius) = (see.truncate(), own.diameter / 2.0);
            let (low, high) = (middle - radius - 1.0, middle + radius + 1.0);
            let on_it = curves.iter().filter(|curve| {
                let is_near = curve.high.cmpge(low).all() && curve.low.cmple(high).all();
                is_near && is_on_circle(curve.line, middle, radius)
            });
            // Of two rims in one place only one is drawn.
            let rim = on_it
                .map(|curve| u8::from(curve.owner != Some(index)))
                .min();
            let has_cross = hole.is_some_and(|hole| picture.has_bore(index, hole));
            let is_covered = || {
                let mut fasteners = fasteners.clone();
                hole.is_some() && fasteners.any(|bolt| sits_in(bolt, &own, picture))
            };
            if let Some(grade) = rim.or(has_cross.then_some(2)) {
                found.push((grade, -see.z, own));
            } else if is_covered() {
                let is_covered = true;
                found.push((3, -see.z, Round { is_covered, ..own }));
            }
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    found.into_iter().map(|(.., own)| own).collect()
}

/// The straight edges of the parts that are drawn through a place, those in front first.
fn edges_through(parts: &[Placed], picture: &Picture, at: DVec2, reach: f64) -> Vec<SeenEdge> {
    let mut found: Vec<(f64, SeenEdge)> = Vec::new();
    for (owner, line) in drawn_lines(picture) {
        let Some(placed) = owner.and_then(|owner| parts.get(owner)) else {
            continue;
        };
        let pieces = line
            .windows(2)
            .filter_map(|own| <[DVec2; 2]>::try_from(own).ok());
        for piece in pieces.filter(|own| passes(*own, at, reach)) {
            let Some(way) = (piece[1] - piece[0]).try_normalize() else {
                continue;
            };
            if piece[0].distance(piece[1]) < LEAST_PIECE {
                continue;
            }
            for ends in placed.straight_edges() {
                let flat = ends.map(|end| picture.viewer.flat(end));
                let own = (flat[1] - flat[0]).try_normalize();
                let is_alike = own.is_some_and(|own| own.perp_dot(way).abs() < ALIKE);
                if !is_alike || !passes(flat, at, reach) {
                    continue;
                }
                let near = ends.map(|end| picture.viewer.see(end).z);
                let part = placed.part.id;
                found.push((-near[0].max(near[1]), SeenEdge { part, ends }));
            }
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut edges: Vec<SeenEdge> = Vec::new();
    for (_, own) in found {
        if own.part != 0 && !edges.contains(&own) {
            edges.push(own);
        }
    }
    edges
}

impl PlanInput {
    /// What of the parts is at each of these places in a view, also what is hidden there. That takes much less time than to
    /// find out what is seen. None if there is no such view.
    pub fn near(&self, view: &str, places: &[DVec3]) -> Option<NearPlaces> {
        let view = keys(self).iter().position(|key| key == view)?;
        let view = self.views.get(view)?;
        let viewer = view.direction.viewer()?;
        let mut found: Vec<(DVec2, Near)> = places
            .iter()
            .map(|at| (viewer.flat(*at), Near::default()))
            .collect();
        let shown = self.parts.iter();
        for part in shown.filter(|part| !view.without.contains(&part.id)) {
            let to_world = |at: &DVec3| part.frame.point_to_world(*at);
            let corners = part.mesh.positions.iter();
            let corners = corners.map(|at| viewer.flat(to_world(at)));
            let (low, high) = corners.fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |ends, at| {
                (ends.0.min(at), ends.1.max(at))
            });
            let (low, high) = (low - LEAST_PIECE, high + LEAST_PIECE);
            let is_in = |at: &DVec2| !(at.cmplt(low).any() || at.cmpgt(high).any());
            let mut inside = found.iter_mut().filter(|own| is_in(&own.0)).peekable();
            if inside.peek().is_none() {
                continue;
            }
            let pieces = part.mesh.edges.iter().flat_map(|line| line.windows(2));
            let pieces = pieces.filter_map(|piece| <[DVec3; 2]>::try_from(piece).ok());
            let pieces = pieces.map(|piece| {
                let ends = piece.map(|end| to_world(&end));
                (ends, ends.map(|end| viewer.flat(end)))
            });
            let pieces: Vec<([DVec3; 2], [DVec2; 2])> = pieces.collect();
            for (at, near) in inside {
                near.parts.push(part.id);
                let own = pieces.iter().filter(|own| passes(own.1, *at, LEAST_PIECE));
                near.edges.extend(own.map(|own| SeenEdge {
                    part: part.id,
                    ends: own.0,
                }));
            }
        }
        Some(NearPlaces {
            right: viewer.right,
            up: viewer.up,
            is_cut: view.cut.is_some() || !view.bounds.is_empty(),
            places: found.into_iter().map(|own| own.1).collect(),
        })
    }

    /// Only these views, bare of all that is written there, and only these parts.
    pub fn only(&self, views: &BTreeSet<String>, parts: &BTreeSet<u64>) -> Self {
        let own = self.views.iter().zip(keys(self));
        let own = own.filter(|(_, key)| views.contains(key));
        let views = own.map(|(view, id)| PlanView {
            id,
            cut: view.cut,
            bounds: view.bounds.clone(),
            closed: view.closed.clone(),
            flush: view.flush,
            faces: view.faces.clone(),
            solid_timber: view.solid_timber,
            clip: view.clip,
            without: view.without.clone(),
            dimensions: Dimensions::None,
            ..PlanView::new(view.direction)
        });
        let parts = self.parts.iter().filter(|part| parts.contains(&part.id));
        Self {
            views: views.collect(),
            parts: parts.cloned().collect(),
            figures: self.figures,
            without_list: true,
            ..Self::default()
        }
    }
}

impl SeenPlan {
    fn look(&self, view: &str) -> Option<&Look> {
        let keys = keys(&self.input);
        let mut looks = self.looks.iter();
        looks.find(|look| keys.get(look.view).is_some_and(|key| key == view))
    }

    /// What is round and drawn in the view with this key, what is seen best first, and at the end what only its own bolt
    /// covers.
    pub fn rounds(&self, view: &str) -> &[Round] {
        let look = self.look(view);
        look.map_or(&[], |look| {
            look.rounds.get_or_init(|| {
                let fasteners = self.input.fasteners.items.iter().map(AsRef::as_ref);
                rounds_of(&self.parts, fasteners, &look.picture)
            })
        })
    }

    /// The straight edges that are drawn in a view through the place where a point is seen, those in front first.
    pub fn edges_at(&self, view: &str, point: DVec3) -> Vec<SeenEdge> {
        let look = self.look(view);
        look.map_or_else(Vec::new, |look| {
            let at = look.picture.viewer.flat(point);
            edges_through(&self.parts, &look.picture, at, ON_LINE)
        })
    }

    /// The pieces of all lines that are drawn in a view and pass the place where a point is seen, also of what is no part, as
    /// the outline of a closed wall. Their ends go to the right and up from the point. Of an edge that is hidden in part it is
    /// what is left to see. With each goes whether it belongs to a part of the model.
    pub fn lines_at(&self, view: &str, point: DVec3) -> Vec<(bool, [DVec2; 2])> {
        let Some(look) = self.look(view) else {
            return Vec::new();
        };
        let at = look.picture.viewer.flat(point);
        let pieces = drawn_lines(&look.picture).flat_map(|(owner, line)| {
            let part = owner.and_then(|owner| self.parts.get(owner));
            let is_of_part = part.is_some_and(|placed| placed.part.id != 0);
            line.windows(2).map(move |piece| (is_of_part, piece))
        });
        let pieces = pieces.filter_map(|(is_of_part, piece)| {
            let piece = <[DVec2; 2]>::try_from(piece).ok()?;
            let is_here = passes(piece, at, LEAST_PIECE);
            is_here.then(|| (is_of_part, piece.map(|end| end - at)))
        });
        pieces.collect()
    }

    /// A surviving endpoint of the given part, not just somewhere along a line
    /// which is visible elsewhere. Coincident edges at the back do not count.
    pub fn sees_corner(&self, view: &str, part: u64, point: DVec3) -> bool {
        let Some(look) = self.look(view) else {
            return false;
        };
        let Some(view) = self.input.views.get(look.view) else {
            return false;
        };
        let viewer = &look.picture.viewer;
        let inside = |p: DVec3| {
            view.bounds
                .iter()
                .chain(view.cut.iter().map(|cut| &cut.plane))
                .all(|plane| plane.signed_distance(p) <= 0.01)
        };
        if !inside(point)
            || look
                .picture
                .surface
                .hides_corner(point, &mut crate::hidden::Budget::new())
                .unwrap_or(true)
        {
            return false;
        }
        let at = viewer.flat(point);
        let lines = edges_through(&self.parts, &look.picture, at, 0.01);
        let mut found = false;
        for edge in lines.iter().filter(|edge| edge.part == part) {
            for end in edge.ends {
                if inside(end) && viewer.flat(end).distance(at) <= 0.01 {
                    if (end - point).dot(viewer.toward) > 0.01 {
                        return false;
                    }
                    found |= end.distance(point) <= 0.01;
                }
            }
        }
        found
    }

    /// Whether any of a straight edge is drawn in a view.
    pub fn is_edge_seen(&self, view: &str, ends: [DVec3; 2]) -> bool {
        let Some(look) = self.look(view) else {
            return false;
        };
        let edge = ends.map(|end| look.picture.viewer.flat(end));
        let lines = drawn_lines(&look.picture).map(|(_, line)| line);
        overlaps(edge, lines, |point| point)
    }

    /// The place on the first of two straight lines where the second one crosses it, as it is seen in a view. None if they
    /// run the same way.
    pub fn crossing(&self, view: &str, lines: [[DVec3; 2]; 2]) -> Option<DVec3> {
        let viewer = &self.look(view)?.picture.viewer;
        crossing(lines, |at| viewer.flat(at))
    }

    /// The parts that begin, end or have their middle at a place along a view, or a hole there: to the right, or up.
    pub fn stations(&self, view: &str, is_up: bool, point: DVec3) -> Vec<(u64, Station)> {
        let Some(picture) = self.look(view).map(|look| &look.picture) else {
            return Vec::new();
        };
        let at = picture.viewer.flat(point);
        let owners = picture.owners_at(is_up, if is_up { at.y } else { at.x });
        let own = owners.into_iter().filter_map(|owner| {
            let station = match owner.end {
                End::Low | End::High | End::Corner(_) => Station::End,
                End::Middle => Station::Middle,
                End::Bore(hole) => {
                    let mut parts = self.parts.iter();
                    let placed = parts.find(|placed| placed.part.id == owner.part)?;
                    let features = placed.part.features.iter().enumerate();
                    let mut holes = features.filter(|(_, own)| {
                        matches!(own, Feature::Bore { .. } | Feature::Hole { .. })
                    });
                    Station::Hole(holes.nth(hole.number.checked_sub(1)?)?.0)
                }
            };
            Some((owner.part, station))
        });
        own.collect()
    }
}

impl crate::Direction {
    /// The same intersection as on the plan, without its picture.
    pub fn crossing(self, lines: [[DVec3; 2]; 2]) -> Option<DVec3> {
        let viewer = self.viewer()?;
        crossing(lines, |at| viewer.flat(at))
    }
}

fn crossing(lines: [[DVec3; 2]; 2], flat: impl Fn(DVec3) -> DVec2) -> Option<DVec3> {
    let [a, b] = lines.map(|line| line.map(&flat));
    let (way, other) = (a[1] - a[0], (b[1] - b[0]).try_normalize()?);
    let turn = way.try_normalize()?.perp_dot(other);
    if turn.abs() < ALIKE {
        return None;
    }
    let share = (b[0] - a[0]).perp_dot(other) / way.perp_dot(other);
    let [from, to] = lines[0];
    Some(from + (to - from) * share)
}

/// Use the same line and overlap tolerances on a drawn edge and on a part
/// being checked before any picture has been made.
fn overlaps<'a, T: Copy + 'a>(
    edge: [DVec2; 2],
    mut lines: impl Iterator<Item = &'a [T]>,
    flat: impl Fn(T) -> DVec2,
) -> bool {
    let Some(way) = (edge[1] - edge[0]).try_normalize() else {
        return false;
    };
    let along = edge.map(|end| end.dot(way));
    lines.any(|line| {
        line.windows(2).any(|piece| {
            let [a, b] = piece else { return false };
            let piece = [flat(*a), flat(*b)];
            let is_on = piece.iter().all(|at| off_line(*at, edge) <= ON_LINE);
            let [a, b] = piece.map(|at| at.dot(way));
            is_on && a.max(b).min(along[1]) - a.min(b).max(along[0]) >= LEAST_PIECE
        })
    })
}

impl crate::PlanPart {
    /// Whether a straight edge still lies on the measured line in the view.
    /// This does not decide what other parts cover it.
    pub fn has_edge(&self, direction: crate::Direction, ends: [DVec3; 2]) -> bool {
        let Some(viewer) = direction.viewer() else {
            return false;
        };
        let edge = ends.map(|end| viewer.flat(end));
        overlaps(edge, self.mesh.edges.iter().map(Vec::as_slice), |point| {
            viewer.flat(self.frame.point_to_world(point))
        })
    }
}
