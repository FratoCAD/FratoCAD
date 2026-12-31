//! On which part a section, a detail or a piece of a view hangs, so that it goes along with the wood it shows.

use frato_drawing::{PlanInput, SheetView};
use frato_geom::{Aabb, DVec2, DVec3, Frame};
use frato_timber::{ElementId, Model};

use super::seen::Seen;
use super::shown::Cut;
use super::stored::source_of;
use crate::doc::Doc;
use crate::tied::Place;

/// So many places in each direction are looked at to find the parts in a rectangle.
const LOOKS: u32 = 9;
/// A cut goes through a part if this much of it lies on each side.
const THROUGH: f64 = 0.01;

/// The place of a point in the plane of a view.
pub(super) fn flat(view: &SheetView, point: DVec3) -> DVec2 {
    DVec2::new(point.dot(view.right), point.dot(view.up))
}

/// The direction from the picture to the viewer.
pub(super) fn toward(view: &SheetView) -> DVec3 {
    view.right.cross(view.up)
}

/// A rectangle in a view, from its lower left to its upper right corner as one sees them.
#[derive(Debug, Clone, Copy)]
pub(super) struct Rectangle {
    pub low: DVec2,
    pub high: DVec2,
}

impl Rectangle {
    pub fn around(view: &SheetView, a: DVec3, b: DVec3) -> Self {
        let (a, b) = (flat(view, a), flat(view, b));
        Self {
            low: a.min(b),
            high: a.max(b),
        }
    }

    pub fn size(&self) -> DVec2 {
        self.high - self.low
    }

    fn middle(&self) -> DVec2 {
        self.low.midpoint(self.high)
    }

    fn has(&self, at: DVec2) -> bool {
        at.cmpge(self.low).all() && at.cmple(self.high).all()
    }
}

/// The box of a part as it stands in the world.
struct Body<'a> {
    id: ElementId,
    frame: &'a Frame,
    own: Aabb,
}

fn body(id: ElementId, model: &Model) -> Option<Body<'_>> {
    let element = model.element(id)?;
    let own = element.own_bounds()?;
    let frame = &element.frame;
    Some(Body { id, frame, own })
}

impl Body<'_> {
    fn middle(&self) -> DVec3 {
        self.frame.point_to_world(self.own.centre())
    }

    fn corners(&self) -> [DVec3; 8] {
        [0_u8, 1, 2, 3, 4, 5, 6, 7].map(|number| {
            let end = |bit: u8, low: f64, high: f64| if number & bit == 0 { low } else { high };
            let (min, max) = (self.own.min, self.own.max);
            self.frame.point_to_world(DVec3::new(
                end(1, min.x, max.x),
                end(2, min.y, max.y),
                end(4, min.z, max.z),
            ))
        })
    }

    fn is_cut(&self, at: DVec3, normal: DVec3) -> bool {
        let sides = self.corners().map(|corner| (corner - at).dot(normal));
        let low = sides.into_iter().fold(f64::MAX, f64::min);
        let high = sides.into_iter().fold(f64::MIN, f64::max);
        low < -THROUGH && high > THROUGH
    }

    /// How far it is from a point.
    fn distance(&self, at: DVec3) -> f64 {
        let own = self.frame.point_to_local(at);
        own.distance(own.clamp(self.own.min, self.own.max))
    }

    /// How far it is from a point as one looks through that point.
    fn distance_in(&self, view: &SheetView, at: DVec2) -> f64 {
        let corners = self.corners().map(|corner| flat(view, corner));
        // The outline of a box is a hull of its corners, and each side of that is an edge or lies between two.
        let mut least = f64::MAX;
        let mut is_in = true;
        for (number, a) in corners.iter().enumerate() {
            for b in corners.iter().skip(number + 1) {
                let along = *b - *a;
                if along.length_squared() < 1e-12 {
                    continue;
                }
                let sides = corners.map(|corner| along.perp_dot(corner - *a));
                let slack = 1e-6 * along.length();
                let is_left = sides.iter().all(|side| *side >= -slack);
                let is_right = sides.iter().all(|side| *side <= slack);
                if !(is_left || is_right) {
                    continue;
                }
                let own = along.perp_dot(at - *a);
                is_in &= (!is_left || own >= -slack) && (!is_right || own <= slack);
                let share = ((at - *a).dot(along) / along.length_squared()).clamp(0.0, 1.0);
                least = least.min(at.distance(*a + along * share));
            }
        }
        if is_in { 0.0 } else { least }
    }

    /// A point of the world on this part.
    fn place(&self, at: DVec3, model: &Model) -> Option<Place> {
        Place::on(self.id, self.frame.point_to_local(at), model)
    }

    /// The point that is seen at this place of a view, in the middle of the part as one looks through it.
    fn seen_at(&self, view: &SheetView, at: DVec2) -> DVec3 {
        let toward = toward(view);
        view.right * at.x + view.up * at.y + toward * self.middle().dot(toward)
    }
}

/// The parts of a plan that something can hang on: those with a number of their own that are not just around it.
fn bodies<'a>(
    input: &'a PlanInput,
    key: Option<&'a str>,
    model: &'a Model,
) -> impl Iterator<Item = Body<'a>> {
    let mut views = input.views.iter();
    let view = views.find(|view| Some(view.id.as_str()) == key);
    let parts = input.parts.iter().filter(|part| !part.around);
    let parts = parts.filter(move |part| view.is_none_or(|view| !view.without.contains(&part.id)));
    parts.filter_map(|part| body(ElementId(part.id), model))
}

/// The nearest of some parts, and of those that a cut goes through if there are any.
fn nearest<'a>(
    bodies: impl Iterator<Item = Body<'a>>,
    cut: Option<(DVec3, DVec3)>,
    off: impl Fn(&Body<'a>) -> f64,
) -> Option<Body<'a>> {
    let all = bodies.map(|body| {
        let is_missed = cut.is_some_and(|(at, normal)| !body.is_cut(at, normal));
        (is_missed, off(&body), body)
    });
    let nearest = all.min_by(|a, b| {
        let by_place = a.0.cmp(&b.0).then(a.1.total_cmp(&b.1));
        by_place.then(a.2.id.cmp(&b.2.id))
    });
    nearest.map(|(_, _, body)| body)
}

/// The nearest eligible part to a point in space, or the point itself if there is none.
pub(super) fn hold(
    bodies: impl Iterator<Item = ElementId>,
    at: DVec3,
    normal: Option<DVec3>,
    model: &Model,
) -> Place {
    let bodies = bodies.filter_map(|id| body(id, model));
    let cut = normal.map(|normal| (at, normal));
    nearest(bodies, cut, |body| body.distance(at))
        .and_then(|body| body.place(at, model))
        .unwrap_or_else(|| Place::free(at))
}

/// From where a view sees its largest part.
pub(super) fn seen_from(seen: &Seen, view: &SheetView, model: &Model) -> Option<Cut> {
    let (source, key) = source_of(&view.key);
    let size = |body: &Body<'_>| (body.own.max - body.own.min).length();
    let all = bodies(seen.input_of(source)?, Some(key), model);
    let largest = all.max_by(|a, b| size(a).total_cmp(&size(b)).then(b.id.cmp(&a.id)))?;
    let place = largest.place(largest.middle(), model)?;
    Some(Cut::on(place, toward(view), model))
}

/// The point on what is left of the model that takes the place of one whose part is gone.
pub(super) fn hold_anew(at: DVec3, normal: Option<DVec3>, model: &Model) -> Place {
    let all = model.elements().map(|(id, _)| id);
    hold(all, at, normal, model)
}

/// The point that a section hangs on which nobody drew in a view. `input` is what it shows.
pub(super) fn hold_section(input: &PlanInput, at: DVec3, normal: DVec3, model: &Model) -> Place {
    let all = bodies(input, None, model).map(|body| body.id);
    hold(all, at, Some(normal), model)
}

/// The point that a section hangs on which somebody drew in a view: on the part that is seen there if the cut goes
/// through it, else on the nearest one it goes through, else on the nearest.
pub(super) fn hold_cut(
    seen: &Seen,
    view: &SheetView,
    (at, normal): (DVec3, DVec3),
    doc: &Doc,
) -> Place {
    let model = &doc.model;
    let place = flat(view, at);
    let on_paper = view.on_paper(place - flat(view, view.origin));
    let shown = seen.part_at(view, on_paper);
    let shown = shown.and_then(|id| body(ElementId(id), model));
    let shown = shown.filter(|body| body.is_cut(at, normal));
    let (source, key) = source_of(&view.key);
    let input = seen.input_of(source);
    let near = || {
        let bodies = bodies(input?, Some(key), model);
        nearest(bodies, Some((at, normal)), |body| {
            body.distance_in(view, place)
        })
    };
    let Some(body) = shown.or_else(near) else {
        return Place::free(at);
    };
    // Only along the cut it may go to the middle of the part.
    let is_square = toward(view).dot(normal).abs() < 1e-6;
    let at = if is_square {
        body.seen_at(view, place)
    } else {
        at
    };
    body.place(at, model).unwrap_or_else(|| Place::free(at))
}

/// The point that something drawn in a view holds on: on the part that is seen there, else on the nearest one. Nothing is
/// seen in the hole of a part, so a part with one there is taken only if there is no other.
pub(super) fn hold_drawn(seen: &Seen, view: &SheetView, at: DVec2, doc: &Doc) -> Place {
    let model = &doc.model;
    let on_paper = view.on_paper(at - flat(view, view.origin));
    let shown = seen.part_at(view, on_paper);
    let shown = shown.and_then(|id| body(ElementId(id), model));
    let near = || {
        let (source, key) = source_of(&view.key);
        let bodies = bodies(seen.input_of(source)?, Some(key), model);
        nearest(bodies, None, |body| match body.distance_in(view, at) {
            off if off > 0.0 => off,
            _ => f64::MAX,
        })
    };
    let place = shown
        .or_else(near)
        .and_then(|body| body.place(body.seen_at(view, at), model));
    place.unwrap_or_else(|| Place::free(view.right * at.x + view.up * at.y))
}

/// What is seen at a place of a view, that place and the part.
fn parts_in(seen: &Seen, view: &SheetView, own: &Rectangle) -> Vec<(DVec2, u64)> {
    let origin = flat(view, view.origin);
    let steps = 0..LOOKS;
    let places = steps
        .clone()
        .flat_map(|x| steps.clone().map(move |y| (x, y)));
    let mut found: Vec<(DVec2, u64)> = places
        .filter_map(|(x, y)| {
            let share = DVec2::new(f64::from(x), f64::from(y)) + 0.5;
            let at = own.low + own.size() * share / f64::from(LOOKS);
            let id = seen.part_at(view, view.on_paper(at - origin))?;
            Some((at, id))
        })
        .collect();
    let off = |at: DVec2| at.distance_squared(own.middle());
    found.sort_by(|a, b| off(a.0).total_cmp(&off(b.0)));
    found
}

/// The point that a piece of a view hangs on. For a detail it is the end of a part that lies in it, the nearest to its
/// middle, because a detail shows how a part ends; for a mere piece of the view it is on the longest part. Without a
/// part in it, it hangs on the nearest one of the view.
pub(super) fn hold_piece(
    seen: &Seen,
    view: &SheetView,
    own: &Rectangle,
    is_detail: bool,
    doc: &Doc,
) -> Place {
    let model = &doc.model;
    let parts = parts_in(seen, view, own);
    let mut ends: Vec<(f64, Place)> = Vec::new();
    let mut longest: Option<(f64, DVec2, u64)> = None;
    for (at, id) in &parts {
        let Some(body) = body(ElementId(*id), model) else {
            continue;
        };
        let bounds = body.own;
        let length = bounds.max.x - bounds.min.x;
        if longest.is_none_or(|(most, ..)| length > most) {
            longest = Some((length, *at, *id));
        }
        for x in [bounds.min.x, bounds.max.x] {
            let end = bounds.centre().with_x(x);
            let shown = flat(view, body.frame.point_to_world(end));
            if own.has(shown) {
                let place = Place::on(body.id, end, model);
                ends.extend(place.map(|place| (shown.distance(own.middle()), place)));
            }
        }
    }
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    let end = ends.into_iter().next().map(|(_, place)| place);
    let first = parts.first().map(|(at, id)| (*at, *id));
    let other = if is_detail {
        first
    } else {
        longest.map(|(_, at, id)| (at, id))
    };
    let other = other.and_then(|(at, id)| Some((at, body(ElementId(id), model)?)));
    let near = || {
        let (source, key) = source_of(&view.key);
        let bodies = bodies(seen.input_of(source)?, Some(key), model);
        let middle = own.middle();
        let body = nearest(bodies, None, |body| body.distance_in(view, middle))?;
        Some((middle, body))
    };
    let on_part = || {
        let (at, body) = other.or_else(near)?;
        body.place(body.seen_at(view, at), model)
    };
    end.filter(|_| is_detail)
        .or_else(on_part)
        .unwrap_or_else(|| {
            let middle = own.middle();
            Place::free(view.right * middle.x + view.up * middle.y)
        })
}
