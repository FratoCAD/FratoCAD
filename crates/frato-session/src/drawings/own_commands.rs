//! The commands that put dimensions, angles, diameters and heights on a plan by hand and change them.

use std::collections::BTreeSet;
use std::sync::Arc;

use frato_command::{CommandError, Message, Outcome};
use frato_drawing::{
    LineFrom, Moves, OwnShows, OwnWay, SeenEdge, Sheet, SheetView, Station, Thing, ThingKind, Unit,
    ValueText, Writing,
};
use frato_geom::{Aabb, DVec2, DVec3};
use frato_timber::{Element, ElementId};
use serde_json::json;

use super::anchor::{Anchor, Away, Hole, On, Scene};
use super::commands::{find, old_key, unknown_key};
use super::kept::Kept;
use super::of_part::{refuse_in_picture, refuse_on_part};
use super::on_side::Sight;
use super::on_wall::{Fit, OnWall};
use super::own::copying::with_members;
use super::own::placing::move_drawn;
use super::own::{
    Angle, Between, Dimension, Kind, Level, MOST_OWN, Own, Point, Round, STEPS, beside, id_in,
    own_key, whole_in,
};
use super::picture::Page;
use super::stored::{Drawing, FARTHEST};
use super::views::{named_view, need_shown};
use super::words::{OnSheet, said_counted, said_shortened, written};
use crate::commands::refused;
use crate::params::{Args, bad, need};
use crate::session::Session;
use crate::tied::{MAX_POINTS, Measured, ON_PART, Place, SAME_PLACE, beyond_ends};

/// A click finds the edge or the middle of a circle as far as this from it, on the paper.
const NEAR_ROUND: f64 = 3.0;
/// A point of the model that is this close to the middle or the edge of a circle, or to a corner, is meant to be it.
const ON_ROUND: f64 = 0.5;
/// So far beside the picture of a view a point of it can lie, on the paper.
const BESIDE_VIEW: f64 = 10.0;
/// And a place of a dimension line.
const NEAR_PLACE: f64 = 3.0;
/// A place of a dimension line is that of a part if both are as close as this.
const SAME_EDGE: f64 = 0.5;
/// An answer tells this many points on what they hang.
const MOST_SAID: usize = 8;
/// Edges cross if they part by more than this, as the sine of the angle.
const LEAST_TURN: f64 = 0.01;
/// Points that lie closer than this on the paper in one direction have the same place in it.
const NO_SIZE: f64 = 1e-3;
/// An arc is not smaller than this, on the paper.
const LEAST_ARC: f64 = 3.0;

/// About the room of a height with its triangle on the paper, how much wider each letter around the value makes it, and
/// its distance to a dimension line.
const LEVEL_WIDE: f64 = 12.0;
const LEVEL_HIGH: f64 = 3.0;
const LEVEL_LETTER: f64 = 1.7;
const LEVEL_AIR: f64 = 1.5;
/// Nothing is moved closer to the edge of the paper than this by itself.
const PAPER_EDGE: f64 = 10.0;

/// A point of the world on the paper.
pub(super) fn on_paper(view: &SheetView, point: DVec3) -> DVec2 {
    view.see(point)
}

/// Whether a point lies so far beside the picture of a view that it does not belong to it.
pub(super) fn is_beside(view: &SheetView, point: DVec3) -> bool {
    let at = on_paper(view, point);
    let slack = DVec2::splat(BESIDE_VIEW);
    at.cmplt(view.low - slack).any() || at.cmpgt(view.high + slack).any()
}

/// A point of the paper in the world, on the plane through its origin.
fn in_world(view: &SheetView, place: DVec2) -> DVec3 {
    view.point(place)
}

/// In thousandths of a millimetre, and not farther than something can stand.
pub(super) fn small(value: f64) -> f64 {
    (value.clamp(-FARTHEST, FARTHEST) * 1000.0).round() / 1000.0
}

pub(super) fn small_way(way: DVec2) -> [f64; 2] {
    [small(way.x), small(way.y)]
}

/// The place of the triangle of a height, moved outward past the dimension lines of the program that it would lie on. It
/// stays where it is if there is no room for that beside the view.
fn past_the_chains(
    sheet: &Sheet,
    view: &SheetView,
    (from, tip): (DVec2, DVec2),
    text: &ValueText,
) -> DVec2 {
    let side = if tip.x < from.x { -1.0 } else { 1.0 };
    let more = text.before.chars().count() + text.after.chars().count();
    let more = f64::from(u32::try_from(more).unwrap_or(u32::MAX));
    let size = DVec2::new(LEVEL_WIDE + more * LEVEL_LETTER, LEVEL_HIGH);
    let span = |tip: DVec2| {
        let far = tip + DVec2::new(side * size.x, size.y);
        (tip.min(far), tip.max(far))
    };
    let is_on = |thing: &Thing, tip: DVec2| {
        let (low, high) = span(tip);
        low.cmplt(thing.high).all() && high.cmpgt(thing.low).all()
    };
    let shown = || sheet.things.iter().filter(|thing| !thing.is_hidden);
    let is_chain = |thing: &&Thing| {
        use ThingKind::{Chain, Height, Length, Overall, Value};
        matches!(thing.kind, Chain(_) | Value | Length | Overall | Height)
    };
    let mut at = tip;
    // Each step leaves one of them behind.
    for _ in 0..sheet.things.len() {
        let Some(chain) = shown().filter(is_chain).find(|thing| is_on(thing, at)) else {
            break;
        };
        at.x = if side < 0.0 {
            chain.low.x
        } else {
            chain.high.x
        } + side * LEVEL_AIR;
    }
    let (low, high) = span(at);
    let is_on_paper = low.x >= PAPER_EDGE && high.x <= sheet.size.x - PAPER_EDGE;
    let is_in_other = |own: &SheetView| {
        own.key != view.key && low.cmplt(own.high).all() && high.cmpgt(own.low).all()
    };
    let is_room = is_on_paper && !sheet.views.iter().any(is_in_other);
    if is_room { at } else { tip }
}

/// The way to the last point of a line inside a box that one meets from the front, and what the box is widened by.
fn front_of(own: &Aabb, wider: DVec3, at: DVec3, toward: DVec3) -> Option<f64> {
    let (low, high) = (own.min - wider, own.max + wider);
    let mut span = (f64::MIN, f64::MAX);
    for axis in 0..3 {
        let one = |of: DVec3| of.to_array().into_iter().nth(axis);
        let (at, way, low, high) = (one(at)?, one(toward)?, one(low)?, one(high)?);
        if way.abs() < 1e-9 {
            if at < low || at > high {
                return None;
            }
            continue;
        }
        let (a, b) = ((low - at) / way, (high - at) / way);
        span = (span.0.max(a.min(b)), span.1.min(a.max(b)));
    }
    (span.0 <= span.1 && span.1 < f64::MAX).then_some(span.1)
}

/// A part under a point of a view.
struct Under {
    id: ElementId,
    /// 0 if the point is on the part, 1 if it is close to it, 2 if it lies beyond the end of a beam.
    grade: u8,
    /// How far it is from the nearest corner of the part, as it is seen.
    from_corner: f64,
    /// The same for its nearest edge.
    from_edge: f64,
    /// How near the part is there to the one who looks.
    front: f64,
    /// The point on the part, in its frame.
    place: DVec3,
}

fn corners(own: &Aabb) -> [DVec3; 8] {
    std::array::from_fn(|at| {
        let one = |bit: usize, low: f64, high: f64| if at & bit == 0 { low } else { high };
        DVec3::new(
            one(1, own.min.x, own.max.x),
            one(2, own.min.y, own.max.y),
            one(4, own.min.z, own.max.z),
        )
    })
}

fn under(id: ElementId, element: &Element, point: DVec3, toward: DVec3) -> Option<Under> {
    let own = element.own_bounds()?;
    let frame = &element.frame;
    let (at, way) = (frame.point_to_local(point), frame.vector_to_local(toward));
    let near = DVec3::splat(ON_PART);
    let grades = [
        Some(DVec3::splat(0.1)),
        Some(near),
        beyond_ends(element).map(|far| near + DVec3::X * far),
    ];
    let mut grades = (0..).zip(grades);
    let (grade, along) =
        grades.find_map(|(grade, wider)| Some((grade, front_of(&own, wider?, at, way)?)))?;
    let place = at + way * along;
    let aside = |corner: &DVec3| (*corner - place).reject_from_normalized(way).length();
    let from_corner = corners(&own).iter().map(aside).fold(f64::MAX, f64::min);
    let edges = corners(&own).into_iter().flat_map(|from| {
        // Each edge begins at its lower end.
        let ends = [DVec3::X, DVec3::Y, DVec3::Z].map(|axis| from + axis * (own.max - own.min));
        let is_in = |to: &DVec3| to.cmple(own.max + 1e-6).all();
        ends.into_iter().filter(is_in).map(move |to| (from, to))
    });
    let off_edge = |(from, to): (DVec3, DVec3)| {
        let [from, to] = [from, to].map(|at| (at - place).reject_from_normalized(way));
        let along = to - from;
        let share = -from.dot(along) / along.length_squared().max(1e-12);
        (from + along * share.clamp(0.0, 1.0)).length()
    };
    let from_edge = edges.map(off_edge).fold(f64::MAX, f64::min);
    let front = frame.point_to_world(place).dot(toward);
    Some(Under {
        id,
        grade,
        from_corner,
        from_edge,
        front,
        place,
    })
}

/// A dimension with its points on the paper.
struct Laid {
    points: Vec<DVec2>,
    edge: Option<[DVec2; 2]>,
}

impl Laid {
    fn of(own: &Dimension, view: &SheetView, scene: Scene<'_>) -> Result<Self, Away> {
        let points = own.points_now(scene)?;
        let edge = own.edge_now(scene)?;
        Ok(Self {
            points: points.iter().map(|(_, at)| on_paper(view, *at)).collect(),
            edge: edge.map(|edge| edge.map(|at| on_paper(view, at))),
        })
    }

    /// What its line is told from if not from an edge of the picture.
    fn first(&self) -> Option<DVec2> {
        let edge = self.edge.map(|[from, _]| from);
        edge.or_else(|| self.points.first().copied())
    }

    /// Where its line is if it goes through a place: from where, and how far from there.
    fn line_at(&self, view: &SheetView, way: OwnWay, to: DVec2) -> Option<(LineFrom, f64)> {
        let [_, out] = way.ways(self.edge)?;
        let to = to.dot(out);
        let (low, high) = (view.low.dot(out), view.high.dot(out));
        let is_beside = matches!(way, OwnWay::Level | OwnWay::Upright);
        Some(if is_beside && to < low {
            (LineFrom::Low, to - low)
        } else if is_beside && to > high {
            (LineFrom::High, to - high)
        } else {
            (LineFrom::First, to - self.first()?.dot(out))
        })
    }

    /// The middle of its line.
    fn line_middle(&self, own: &Dimension, view: &SheetView) -> Option<DVec2> {
        let [_, out] = own.way.ways(self.edge)?;
        let from = match own.from {
            LineFrom::First => self.first()?,
            LineFrom::Low => view.low,
            LineFrom::High => view.high,
        };
        let middle = self.points.first()?.midpoint(*self.points.last()?);
        Some(middle + out * (from.dot(out) + own.off - middle.dot(out)))
    }
}

/// Along which way it is measured if nobody says: a line over or under the points measures level, one beside them
/// upright. Only if it lies between them their own shape decides.
fn way_to(points: &[DVec2], to: DVec2) -> OwnWay {
    let first = points.first().copied().unwrap_or_default();
    let all = points.iter();
    let (low, high) = all.fold((first, first), |(low, high), at| {
        (low.min(*at), high.max(*at))
    });
    let size = high - low;
    let beyond = (low - to).max(to - high).max(DVec2::ZERO);
    let is_level = if size.min_element() < NO_SIZE {
        // There is only one way that measures anything.
        size.x >= size.y
    } else if beyond == DVec2::ZERO {
        size.x >= size.y
    } else {
        beyond.y >= beyond.x
    };
    if is_level {
        OwnWay::Level
    } else {
        OwnWay::Upright
    }
}

fn way_of(args: &Args) -> Option<OwnWay> {
    Some(match args.choice("along")? {
        "upright" => OwnWay::Upright,
        "straight" => OwnWay::Straight,
        "square" => OwnWay::Square,
        _ => OwnWay::Level,
    })
}

fn shows_of(args: &Args) -> Option<OwnShows> {
    Some(match args.choice("show")? {
        "running" => OwnShows::Running,
        "both" => OwnShows::Both,
        _ => OwnShows::Each,
    })
}

/// Changes how lengths are written as the command says.
pub(super) fn take_writing(args: &Args, own: &mut Writing) -> Result<(), CommandError> {
    if let Some(step) = args.number("round") {
        let step = Some(step).filter(|step| *step != 0.0);
        if step.is_some_and(|step| !STEPS.contains(&step)) {
            return Err(bad(
                "round",
                "must be 0.1, 0.5, 1, 5 or 10 mm, or 0 for as usual",
                "muss 0,1, 0,5, 1, 5 oder 10 mm sein, oder 0 für wie üblich",
            ));
        }
        own.step = step;
    }
    if let Some(unit) = args.choice("unit") {
        own.unit = match unit {
            "mm" => Some(Unit::Millimetres),
            "cm" => Some(Unit::Centimetres),
            "m" => Some(Unit::Metres),
            _ => None,
        };
    }
    Ok(())
}

fn take_text(args: &Args, own: &mut ValueText) -> Result<(), CommandError> {
    if let Some(before) = args.text("before") {
        own.before = beside(before);
    }
    if let Some(after) = args.text("after") {
        own.after = beside(after);
    }
    take_writing(args, &mut own.writing)
}

fn text_of(args: &Args) -> Result<ValueText, CommandError> {
    let mut own = ValueText::default();
    take_text(args, &mut own)?;
    Ok(own)
}

/// Why something cannot be measured just now.
fn away(why: Away) -> CommandError {
    match why {
        Away::Cut { element, joint } => refused(
            format!(
                "The corner cut by joint #{joint} on #{element} is gone or hidden. If it is visible, pick it again."
            ),
            format!(
                "Die Ecke der Verbindung #{joint} an #{element} fehlt oder ist verdeckt. Ist sie sichtbar, setze den Punkt neu."
            ),
        ),
        Away::Part => refused(
            "A part that it measures is no longer there.",
            "Ein Teil, das es misst, gibt es nicht mehr.",
        ),
        Away::Piece => refused(
            "The hole or the edge that it measures is no longer there.",
            "Die Bohrung oder Kante, die es misst, gibt es nicht mehr.",
        ),
        Away::Unseen => refused(
            "The hole or the edge that it measures cannot be seen in this view.",
            "Die Bohrung oder Kante, die es misst, ist in dieser Ansicht nicht zu sehen.",
        ),
        Away::Wall(lost) => CommandError::Refused(lost.said(None)),
        Away::North => refused(
            "Nothing says here where north is.",
            "Hier sagt nichts, wo Norden ist.",
        ),
        Away::Newer => newer(),
    }
}

/// That a plan takes no more things, or none so large.
pub(super) fn full() -> CommandError {
    refused(
        format!("This plan takes nothing more put there by hand; {MOST_OWN} things are the most."),
        format!("Dieser Plan nimmt nichts mehr von Hand auf; höchstens {MOST_OWN} Dinge gehen."),
    )
}

fn newer() -> CommandError {
    refused(
        "This was put there by a newer version of FratoCAD, which can change it.",
        "Das stammt aus einer neueren Version von FratoCAD, nur die kann es ändern.",
    )
}

fn too_few() -> CommandError {
    refused(
        "There is nothing to measure: at least two points in different places along the direction are needed.",
        "Es gibt nichts zu messen: Nötig sind mindestens zwei Punkte an verschiedenen Stellen entlang der Richtung.",
    )
}

/// Whether there are two places along the way.
fn has_length(points: &[DVec2], along: DVec2, scale: f64) -> bool {
    let along = points.iter().map(|at| at.dot(along) * scale);
    let (low, high) = along.fold((f64::MAX, f64::MIN), |(low, high), at| {
        (low.min(at), high.max(at))
    });
    high - low >= SAME_PLACE
}

impl Session {
    /// The view a command is about: the one that is named, or the only one.
    pub(super) fn view_of(page: &Page, args: &Args) -> Result<SheetView, CommandError> {
        if let Some(name) = args.text("view") {
            let view = need_shown(page, &named_view(page, name)?)?;
            refuse_in_picture(page, &view)?;
            return Ok(view);
        }
        let views = &page.sheet.views;
        let only = views.first().filter(|_| views.len() == 1);
        only.cloned().ok_or_else(|| {
            let views = views.iter();
            let list = views.map(|view| format!("{} ({})", view.key, view.name));
            let list = list.collect::<Vec<_>>().join(", ");
            bad(
                "view",
                format!("say which view is meant; there are {list}"),
                format!("Welche Ansicht ist gemeint; es gibt {list}"),
            )
        })
    }

    /// What a point of a view hangs on. The middle of a circle comes first, then a corner of a part, two edges of
    /// different parts that cross there, and the edge of a circle. All other points hang on the part that is seen there.
    /// On a ground plan what lies in a wall hangs on that wall, unless it is a corner or an edge of a timber that is cut
    /// there: a corner of the wall, a jamb and the like come before that, and one of its faces before a mere edge.
    /// Seen from the side it is the same with sills and heads, the feet and tops of walls and the faces of floors and roofs:
    /// one that is something in both directions comes before the corner of a timber, and one that only gives the height or
    /// the place along the wall before its edge. A mere place on a wall comes last.
    /// Only what is drawn in the view counts.
    pub(super) fn tied_in(
        &self,
        page: &Page,
        view: &SheetView,
        point: DVec3,
    ) -> Result<Anchor, CommandError> {
        self.tied_point(page, view, point, true)
    }

    fn tied_point(
        &self,
        page: &Page,
        view: &SheetView,
        point: DVec3,
        own: bool,
    ) -> Result<Anchor, CommandError> {
        let at = on_paper(view, point);
        if is_beside(view, point) {
            let name = &view.name;
            return Err(refused(
                format!(
                    "A point does not lie in the view “{name}”. All points of a dimension belong to one view."
                ),
                format!(
                    "Ein Punkt liegt nicht in der Ansicht „{name}“. Alle Punkte eines Maßes gehören in eine Ansicht."
                ),
            ));
        }
        let model = &self.history.state().model;
        let scene = page.seen.scene(&view.key, model);
        let flat = |place: DVec3| on_paper(view, place).distance(at) * view.scale;
        let rounds = scene.plan.rounds(scene.view);
        let mut middles = rounds.iter().filter(|own| flat(own.middle) <= ON_ROUND);
        if let Some(hole) = middles.find_map(|own| Hole::of(own, None, scene)) {
            return Ok(On::Hole { hole }.into());
        }
        let on_wall = scene.origins.walls.as_ref();
        let on_wall = on_wall.and_then(|walls| walls.at(point));
        let tied = |wall: OnWall| Ok(On::Wall { wall }.into());
        // Inside a wall only a timber that is cut there counts, and only its corners and edges.
        if let Some((fit, wall)) = on_wall {
            let cut = self.cut_at(page, view, point);
            let on_corner = |own: &&(Place, f64, f64)| own.1 <= ON_ROUND;
            let on_edge = |own: &&(Place, f64, f64)| own.2 <= ON_ROUND;
            let timber = match fit {
                Fit::Corner => None,
                Fit::Line => cut.as_ref().filter(on_corner),
                Fit::Inside => cut.as_ref().filter(on_edge),
            };
            return match timber {
                Some((place, ..)) => Ok(place.clone().into()),
                None => tied(wall),
            };
        }
        let side = scene.origins.sides.as_ref().and_then(|sides| {
            let sight = Sight::of((view.right, view.up), scene.plan.input(), scene.view)?;
            sides.at(point, &sight)
        });
        let of_side = |least: Fit| {
            let own = side.as_ref().filter(|(fit, _)| *fit <= least);
            own.map(|(_, side)| {
                let side = Box::new(side.clone());
                Anchor::from(On::Side { side })
            })
        };
        if let Some(corner) = of_side(Fit::Corner) {
            return Ok(corner);
        }
        if own && let Some(cut) = scene.cut_at(point, view.right.cross(view.up)) {
            return Ok(On::Cut { cut: Box::new(cut) }.into());
        }
        let (place, from_corner) = self.on_part(page, view, point)?;
        if from_corner <= ON_ROUND {
            return Ok(place.into());
        }
        if let Some(crossing) = self.crossing_at(page, view, point) {
            return Ok(crossing);
        }
        if let Some(line) = of_side(Fit::Line) {
            return Ok(line);
        }
        let rim =
            |own: &&frato_drawing::Round| (flat(own.middle) - own.diameter / 2.0).abs() <= ON_ROUND;
        // As deep as the middle of the hole.
        let toward = view.right.cross(view.up);
        let drawn = rounds.iter().filter(|own| !own.is_covered);
        let mut rims = drawn.filter(rim).filter_map(|own| {
            let rim = point + toward * (own.middle - point).dot(toward);
            Hole::of(own, Some(rim), scene)
        });
        Ok(match rims.next() {
            Some(hole) => On::Hole { hole }.into(),
            None if place.part().is_some() => place.into(),
            None => of_side(Fit::Inside).unwrap_or_else(|| place.into()),
        })
    }

    /// Two edges of different parts that cross at a point of a view, those that lie least alike.
    fn crossing_at(&self, page: &Page, view: &SheetView, point: DVec3) -> Option<Anchor> {
        let model = &self.history.state().model;
        let (plan, key) = page.seen.plan_of(&view.key);
        let edges = plan.edges_at(key, point);
        let way = |edge: &SeenEdge| {
            let [from, to] = edge.ends.map(|end| on_paper(view, end));
            (to - from).normalize_or_zero()
        };
        let mut best: Option<(f64, [SeenEdge; 2])> = None;
        for (at, one) in edges.iter().enumerate() {
            for other in edges.iter().skip(at + 1) {
                let turn = way(one).perp_dot(way(other)).abs();
                let is_better = best.as_ref().is_none_or(|(known, _)| turn > known + 1e-6);
                if one.part != other.part && turn > LEAST_TURN && is_better {
                    best = Some((turn, [*one, *other]));
                }
            }
        }
        let on = |part: u64, at: DVec3| {
            let id = ElementId(part);
            let place = model.element(id)?.frame.point_to_local(at);
            Some(Kept::from(Place::on(id, place, model)?))
        };
        let [one, other] = best?.1.map(|edge| {
            let [from, to] = edge.ends.map(|end| on(edge.part, end));
            Some([from?, to?])
        });
        let crossing = Box::new([one?, other?]);
        Some(On::Crossing { crossing }.into())
    }

    /// A point of a view on the part that is seen there, and how far it is from the nearest corner of that. Of several
    /// parts whose edges meet there it is the one with a corner close by, and among equal ones the one in front.
    fn on_part(
        &self,
        page: &Page,
        view: &SheetView,
        point: DVec3,
    ) -> Result<(Place, f64), CommandError> {
        let all = self.all_under(page, view, point);
        let free = (Place::free(point), f64::MAX);
        if all.is_empty() {
            return Ok(free);
        }
        // On an edge one sees now the one part and now the other.
        let model = &self.history.state().model;
        let at = on_paper(view, point);
        let mut seen = BTreeSet::new();
        for (x, y) in [-1.0, 0.0, 1.0]
            .into_iter()
            .flat_map(|x| [-1.0, 0.0, 1.0].map(|y| (x, y)))
        {
            let beside = at + DVec2::new(x, y) / view.scale;
            seen.extend(page.seen.part_at(view, beside));
        }
        let by_place = |a: &&Under, b: &&Under| {
            let tenths = |own: &Under| (own.from_corner * 10.0).round();
            let by_corner = a.grade.cmp(&b.grade).then(tenths(a).total_cmp(&tenths(b)));
            by_corner
                .then(b.front.total_cmp(&a.front))
                .then(a.id.cmp(&b.id))
        };
        let in_front = |a: &&Under, b: &&Under| {
            let by_depth = a.grade.cmp(&b.grade).then(b.front.total_cmp(&a.front));
            by_depth.then(a.id.cmp(&b.id))
        };
        let visible = all.iter().filter(|own| seen.contains(&own.id.0));
        let own = visible
            .min_by(by_place)
            .or_else(|| all.iter().min_by(in_front));
        let place = own.and_then(|own| {
            let place = Place::on(own.id, own.place, model)?;
            Some((place, own.from_corner))
        });
        Ok(place.unwrap_or(free))
    }

    /// The parts under a point of a view that are shown in it.
    fn all_under(&self, page: &Page, view: &SheetView, point: DVec3) -> Vec<Under> {
        let model = &self.history.state().model;
        let toward = view.right.cross(view.up);
        let (plan, key) = page.seen.plan_of(&view.key);
        let input = plan.input();
        let left_out = input.views.iter().filter(|view| view.id == key);
        let left_out: BTreeSet<u64> = left_out
            .flat_map(|view| view.without.iter().copied())
            .collect();
        let parts = input.parts.iter().map(|part| part.id);
        let parts: BTreeSet<u64> = parts
            .filter(|id| *id != 0 && !left_out.contains(id))
            .collect();
        let parts = parts.into_iter().map(ElementId);
        let all = parts.filter_map(|id| under(id, model.element(id)?, point, toward));
        all.collect()
    }

    /// The timber at a point of a ground plan that is cut there, with how far the point is from its nearest corner and
    /// from its nearest edge.
    fn cut_at(&self, page: &Page, view: &SheetView, point: DVec3) -> Option<(Place, f64, f64)> {
        let model = &self.history.state().model;
        let level = page
            .seen
            .scene(&view.key, model)
            .origins
            .walls
            .as_ref()?
            .level();
        let all = self.all_under(page, view, point).into_iter();
        let cut = all.filter(|own| {
            let element = model.element(own.id);
            let heights = element.and_then(|own| Some((own.own_bounds()?, &own.frame)));
            own.grade < 2
                && heights.is_some_and(|(bounds, frame)| {
                    let ends = corners(&bounds).map(|at| frame.point_to_world(at).z);
                    ends.iter().any(|z| *z < level) && ends.iter().any(|z| *z > level)
                })
        });
        let near = cut.min_by(|a, b| {
            let tenths = |off: f64| (off * 10.0).round();
            let by_corner = tenths(a.from_corner).total_cmp(&tenths(b.from_corner));
            let by_edge = by_corner.then(tenths(a.from_edge).total_cmp(&tenths(b.from_edge)));
            by_edge.then(a.id.cmp(&b.id))
        })?;
        let place = Place::on(near.id, near.place, model)?;
        Some((place, near.from_corner, near.from_edge))
    }

    /// Keep the depth and the visible owner chosen by the view. A box alone cannot hold a measurement.
    fn measured_in(
        &self,
        page: &Page,
        view: &SheetView,
        point: DVec3,
    ) -> Result<Anchor, CommandError> {
        let anchor = self.tied_in(page, view, point)?;
        let doc = self.history.state();
        let owner = match &*anchor {
            On::Part(place) => place.part(),
            _ => None,
        };
        let held = measured_anchor(doc, view, anchor);
        let toward = view.right.cross(view.up);
        // A bevel or a hollow profile may have no material at the front
        // of the box. A click supplies the view plane, not the real depth.
        if held.is_free()
            && let Some(id) = owner
            && let Some(part) = doc.model.element(id)
            && part.has_free_length()
            && let Some(bounds) = part.own_bounds()
            && !doc.aids.on_grid_in(point, toward)
        {
            let centre = part.frame.point_to_world((bounds.min + bounds.max) / 2.);
            let middle = point + toward * (centre - point).dot(toward);
            let mut measured = Measured::new(&doc.model);
            for at in [point, middle] {
                if on_paper(view, at).distance(on_paper(view, point)) * view.scale <= SAME_EDGE {
                    let (place, _) = measured.pick(at, false, |other| other != id);
                    if place.part() == Some(id) {
                        return Ok(place.into());
                    }
                }
            }
        }
        Ok(held)
    }

    fn all_tied(
        &self,
        page: &Page,
        view: &SheetView,
        points: &[DVec3],
    ) -> Result<Vec<Anchor>, CommandError> {
        if points.len() > MAX_POINTS {
            return Err(bad(
                "points",
                format!("at most {MAX_POINTS} points"),
                format!("höchstens {MAX_POINTS} Punkte"),
            ));
        }
        let points = points.iter();
        points
            .map(|point| self.measured_in(page, view, *point))
            .collect()
    }

    /// Puts something new on a plan.
    fn put_new(
        &mut self,
        label: Message,
        old: &Arc<Drawing>,
        view: &str,
        kind: Kind,
    ) -> Result<Outcome, CommandError> {
        let mut next = self.to_put_on(old);
        let id = next.put_own(view, kind).ok_or_else(full)?;
        self.put_changed(label, old, next, &[id])
    }

    /// Puts a plan in the place of what it was, if all of these can be drawn on it, and says what they show now.
    pub(super) fn put_changed(
        &mut self,
        label: Message,
        old: &Arc<Drawing>,
        mut next: Drawing,
        ids: &[u64],
    ) -> Result<Outcome, CommandError> {
        if let Ok(before) = self.page_now(old) {
            self.let_hold(&mut next, &before);
        }
        let page = self.page_now(&Arc::new(next.clone()))?;
        let around = self.around(&page.seen);
        for own in next.own.iter().filter(|own| ids.contains(&own.id)) {
            let is_there = own.now(page.seen.scene(&own.view, around.model), &around);
            is_there.map_err(|why| match (&own.kind, why) {
                (Kind::Note(_), Away::Part | Away::Piece | Away::Unseen) => refused(
                    "What the note points at is not there or cannot be seen in this view. point=1 with to= lets it point at something else.",
                    "Worauf der Hinweis zeigt, gibt es nicht mehr, oder es ist in dieser Ansicht nicht zu sehen. Mit punkt=1 und bis= zeigt er auf etwas anderes.",
                ),
                (_, why) => away(why),
            })?;
        }
        if ids.iter().any(|id| page.sheet.outside.contains(id)) {
            return Err(refused(
                "This lies outside of the piece that the view shows.",
                "Das liegt außerhalb des Ausschnitts, den die Ansicht zeigt.",
            ));
        }
        if ids.iter().any(|id| page.sheet.resting.contains(id)) {
            return Err(refused(
                "This cannot be drawn there: its points give nothing to measure.",
                "Das lässt sich dort nicht zeichnen: Mit diesen Punkten gibt es nichts zu messen.",
            ));
        }
        let mut outcome = self.put_drawing(label, old, next)?;
        let keys: Vec<String> = ids.iter().map(|id| own_key(*id)).collect();
        let texts = keys.iter().map(|key| written(&page.sheet, key));
        let texts: Vec<Vec<String>> = texts.collect();
        let around = self.around(&page.seen);
        let on_sheet = OnSheet {
            drawing: &page.drawing,
            sheet: &page.sheet,
            seen: &page.seen,
            around: &around,
            numbers: &page.numbers,
        };
        let own = page.drawing.own.iter();
        let own = own.filter(|own| ids.contains(&own.id));
        // A notice says that only when it is new, and an answer always.
        for said in own.clone().filter_map(|own| said_shortened(own, &on_sheet)) {
            if !outcome.notes.iter().any(|note| note.de.contains(&said.de)) {
                outcome.notes.push(said);
            }
        }
        for own in own {
            let before = old.own.iter().find(|old| old.id == own.id);
            let said = said_counted(own, before, &on_sheet);
            let is_new = |said: &Message| !outcome.notes.contains(said);
            outcome.notes.extend(said.filter(is_new));
        }
        for own in page.drawing.own.iter().filter(|own| ids.contains(&own.id)) {
            let before = old.own.iter().find(|old| old.id == own.id);
            let is_same = before.is_some_and(|old| old.kind.places() == own.kind.places());
            let scene = page.seen.scene(&own.view, around.model);
            if !is_same {
                outcome.notes.extend(said_hangs(own, scene));
                if let Some(view) = page.sheet.views.iter().find(|view| view.key == own.view) {
                    outcome
                        .notes
                        .extend(grid_holds(self.history.state(), view, own));
                }
            }
        }
        let put = |plan: &Drawing| free_places(plan.own.iter().filter(|own| ids.contains(&own.id)));
        outcome
            .notes
            .extend(said_free(&put(old), &put(&page.drawing)));
        outcome.value = json!({ "drawing": old.id, "things": keys, "texts": texts });
        Ok(outcome)
    }

    pub(super) fn drawing_dimension(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        let page = self.page_now(&old)?;
        let view = Self::view_of(&page, args)?;
        let points = need(args.points("points"), "points")?;
        let through = on_paper(&view, need(args.vector("through"), "through")?);
        let places = self.all_tied(&page, &view, points)?;
        let on_sheet: Vec<DVec2> = points.iter().map(|at| on_paper(&view, *at)).collect();
        let points = (1..).zip(places);
        let mut own = Dimension {
            points: points
                .map(|(number, place)| Point { number, place })
                .collect(),
            edge: None,
            way: way_of(args).unwrap_or_else(|| way_to(&on_sheet, through)),
            from: LineFrom::First,
            off: 0.0,
            shows: shows_of(args).unwrap_or_default(),
            overall: args.choice("kind") == Some("overall"),
            text: text_of(args)?,
        };
        own.go_by_points();
        let scene = page.seen.scene(&view.key, &self.history.state().model);
        lay(&mut own, &view, scene, through)?;
        let label = Message::new("Dimension on the plan", "Maß im Plan");
        self.put_new(label, &old, &view.key, Kind::Dimension(own))
    }

    pub(super) fn drawing_angle(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        let page = self.page_now(&old)?;
        let view = Self::view_of(&page, args)?;
        let points = need(args.points("points"), "points")?;
        let against = args.choice("against");
        let between = match (points.len(), against) {
            (2, Some("plumb")) => Between::Plumb,
            (2, _) => Between::Level,
            (3, None) => Between::Points,
            (4, None) => Between::Edges,
            (3 | 4, Some(_)) => {
                return Err(bad(
                    "against",
                    "goes with two points, the ends of an edge",
                    "gehört zu zwei Punkten, den Enden einer Kante",
                ));
            }
            _ => {
                return Err(bad(
                    "points",
                    "an angle takes two points on an edge, three with the tip in the middle, or four on two edges",
                    "Ein Winkel braucht zwei Punkte auf einer Kante, drei mit dem Scheitel in der Mitte oder vier auf zwei Kanten",
                ));
            }
        };
        let through = need(args.vector("through"), "through")?;
        let mut own = Angle {
            between,
            points: self.all_tied(&page, &view, points)?,
            against: [false; 2],
            radius: 0.0,
            text: text_of(args)?,
        };
        aim(&mut own, &view, points, on_paper(&view, through))?;
        let label = Message::new("Angle on the plan", "Winkel im Plan");
        let tip = self.said_tip(&own);
        let mut outcome = self.put_new(label, &old, &view.key, Kind::Angle(own))?;
        outcome.notes.extend(tip);
        Ok(outcome)
    }

    /// That the tip of an angle goes along with one timber while its sides lie on others as well.
    fn said_tip(&self, own: &Angle) -> Option<Message> {
        let [a, tip, b] = own.points.as_slice() else {
            return None;
        };
        let (On::Part(place), sides) = (&**tip, [a, b]) else {
            return None;
        };
        let part = place.part()?;
        let mut others = sides.into_iter().flat_map(|own| own.parts());
        if others.all(|other| other == part) {
            return None;
        }
        let name = self.history.state().model.called(part);
        Some(Message::new(
            format!(
                "The tip of the angle goes along with {name}. An angle between two edges takes two points on each."
            ),
            format!(
                "Der Scheitel des Winkels geht mit {name} mit. Ein Winkel zwischen zwei Kanten braucht je zwei Punkte darauf."
            ),
        ))
    }

    /// Something round at a point of a view, and where its middle is on the paper.
    fn round_in(
        &self,
        page: &Page,
        view: &SheetView,
        point: DVec3,
    ) -> Result<(Anchor, DVec2), CommandError> {
        let at = on_paper(view, point);
        let scene = page.seen.scene(&view.key, &self.history.state().model);
        let rounds = scene.plan.rounds(scene.view).iter();
        let near = rounds.filter(|own| !own.is_covered).filter_map(|own| {
            let off = on_paper(view, own.middle).distance(at);
            let off = off.min((off - own.diameter / 2.0 / view.scale).abs());
            Some((off, own, Hole::of(own, None, scene)?))
        });
        let near = near.filter(|(off, ..)| *off <= NEAR_ROUND);
        let near = near.min_by(|a, b| a.0.total_cmp(&b.0));
        let (_, round, hole) = near.ok_or_else(|| {
            refused(
                "No hole and nothing round is seen as a circle there.",
                "Dort ist keine Bohrung und nichts Rundes als Kreis zu sehen.",
            )
        })?;
        Ok((On::Hole { hole }.into(), on_paper(view, round.middle)))
    }

    pub(super) fn drawing_diameter(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        let page = self.page_now(&old)?;
        let view = Self::view_of(&page, args)?;
        let point = need(args.vector("at"), "at")?;
        let through = on_paper(&view, need(args.vector("through"), "through")?);
        let (at, middle) = self.round_in(&page, &view, point)?;
        let own = Round {
            at,
            is_radius: args.choice("kind") == Some("radius"),
            place: small_way(through - middle),
            text: text_of(args)?,
        };
        let label = Message::new("Diameter on the plan", "Durchmesser im Plan");
        self.put_new(label, &old, &view.key, Kind::Round(own))
    }

    pub(super) fn drawing_level(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        if old.part_shown().is_some() {
            return Err(refused(
                "The sheet of a single part shows it by itself and not where it is in the building, so there are no heights on it. Take a dimension.",
                "Das Blatt eines einzelnen Teils zeigt es für sich und nicht, wo es im Gebäude ist. Höhenkoten gibt es darauf nicht; nimm ein Maß.",
            ));
        }
        let page = self.page_now(&old)?;
        let view = Self::view_of(&page, args)?;
        if view.up.z < 1.0 - 1e-6 {
            return Err(bad(
                "view",
                "heights are seen only from the side or in an upright section",
                "Höhen sieht man nur von der Seite oder in einem senkrechten Schnitt",
            ));
        }
        let point = need(args.vector("at"), "at")?;
        let through = on_paper(&view, need(args.vector("through"), "through")?);
        let text = text_of(args)?;
        let from = on_paper(&view, point);
        let through = past_the_chains(&page.sheet, &view, (from, through), &text);
        let own = Level {
            at: self.measured_in(&page, &view, point)?,
            place: small_way(through - from),
            text,
        };
        let label = Message::new("Height on the plan", "Höhenkote im Plan");
        self.put_new(label, &old, &view.key, Kind::Level(own))
    }

    // ---- places of a chain ----

    pub(super) fn drawing_chain(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        refuse_on_part(&old)?;
        let page = self.page_now(&old)?;
        let key = need(args.text("chain"), "chain")?.trim();
        let thing = find(&page.sheet, key).and_then(|at| page.sheet.things.get(at));
        let thing = thing.ok_or_else(|| unknown_key(key))?.clone();
        let (add, drop) = (
            args.points("add").unwrap_or_default(),
            args.points("drop").unwrap_or_default(),
        );
        if add.is_empty() && drop.is_empty() {
            return Err(bad(
                "add",
                "say which point is added, or with drop which place is taken out",
                "Welcher Punkt kommt dazu, oder mit „drop“: welche Stelle fällt weg",
            ));
        }
        if add.len().max(drop.len()) > MAX_POINTS {
            return Err(bad(
                "add",
                format!("at most {MAX_POINTS} points"),
                format!("höchstens {MAX_POINTS} Punkte"),
            ));
        }
        let label = Message::new("Change dimension chain", "Maßkette ändern");
        if let Some(id) = whole_in(&thing.key) {
            let next = self.own_with(&old, &page, id, add, drop)?;
            return self.put_changed(label, &old, next, &[id]);
        }
        if !matches!(thing.kind, ThingKind::Chain(_)) {
            return Err(bad(
                "chain",
                "this is no dimension chain; plancontents lists them",
                "Das ist keine Maßkette; „planinhalt“ zeigt sie",
            ));
        }
        let next = self.chain_with(&old, &page, &thing, add, drop)?;
        let added = |plan: &Drawing| {
            let own = plan.changes.values().flat_map(|own| &own.add);
            own.filter(|own| own.is_free()).cloned().collect::<Vec<_>>()
        };
        let said = said_free(&added(&old), &added(&next));
        let mut outcome = self.put_drawing(label, &old, next)?;
        outcome.notes.extend(said);
        Ok(outcome)
    }

    /// A dimension that somebody put there, with more or fewer points.
    fn own_with(
        &self,
        old: &Drawing,
        page: &Page,
        id: u64,
        add: &[DVec3],
        drop: &[DVec3],
    ) -> Result<Drawing, CommandError> {
        let mut next = old.clone();
        let view = own_view(page, old, id)?;
        let scene = page.seen.scene(&view.key, &self.history.state().model);
        let added = self.all_tied(page, &view, add)?;
        let Some(Own {
            kind: Kind::Dimension(own),
            ..
        }) = next.own_mut(id)
        else {
            return Err(bad(
                "chain",
                "this is no dimension chain; plancontents lists them",
                "Das ist keine Maßkette; „planinhalt“ zeigt sie",
            ));
        };
        let laid = Laid::of(own, &view, scene).map_err(away)?;
        let [way, _] = own.way.ways(laid.edge).ok_or_else(too_few)?;
        let mut gone = BTreeSet::new();
        for point in drop {
            let at = on_paper(&view, *point);
            let near = own.points.iter().filter_map(|own| {
                let own_at = on_paper(&view, own.place.now(scene).ok()?);
                let off = (own_at - at).dot(way).abs();
                Some((off, own_at.distance(at), own.number))
            });
            let near = near.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
            let near = near.filter(|near| near.0 <= NEAR_PLACE);
            let (_, _, number) = near.ok_or_else(no_place)?;
            own.points.retain(|own| own.number != number);
            gone.insert(number);
        }
        let mut is_full = own.points.len() + added.len() > MAX_POINTS;
        for place in added {
            match own.next_number() {
                Some(number) => own.points.push(Point { number, place }),
                None => is_full = true,
            }
        }
        if is_full {
            return Err(refused(
                format!("A chain has {MAX_POINTS} places at most."),
                format!("Eine Maßkette hat höchstens {MAX_POINTS} Stellen."),
            ));
        }
        if own.points.len() < 2 {
            return Err(too_few_left());
        }
        // The values beside a place that is gone are others now.
        next.changes.retain(|key, _| {
            let is_of = |piece: &str| piece.parse().is_ok_and(|own| gone.contains(&own));
            id_in(key) != Some(id) || !key.split('/').skip(2).any(is_of)
        });
        Ok(next)
    }

    /// A dimension line of the program with more or fewer places.
    fn chain_with(
        &self,
        old: &Drawing,
        page: &Page,
        thing: &Thing,
        add: &[DVec3],
        drop: &[DVec3],
    ) -> Result<Drawing, CommandError> {
        let view = page.sheet.views.iter().find(|view| {
            let inside = thing.key.strip_prefix(view.key.as_str());
            inside.is_some_and(|rest| rest.starts_with('/'))
        });
        let view = view.ok_or_else(|| unknown_key(&thing.key))?;
        let scene = page.seen.scene(&view.key, &self.history.state().model);
        let is_up = thing.moves == Moves::Right;
        let (across, along) = if is_up {
            (DVec2::X, DVec2::Y)
        } else {
            (DVec2::Y, DVec2::X)
        };
        let way = in_world(view, view.low + along) - in_world(view, view.low);
        let way = way.normalize_or_zero();
        // How far a place is from another one along this line, in the model.
        let off = |own: &Anchor, at: DVec3| {
            let own = own.now(scene).ok();
            own.map_or(f64::MAX, |own| (own - at).dot(way).abs())
        };
        let mut places: Vec<DVec3> = (thing.points.iter())
            .map(|at| in_world(view, *at))
            .collect();
        let key = old_key(old, thing);
        let change = key.and_then(|key| old.changes.get(key));
        let mut change = change.cloned().unwrap_or_default();
        for point in drop {
            let near = places.iter().enumerate().map(|(index, at)| {
                let off = (*at - *point).dot(way).abs();
                (off, index, *at)
            });
            let near = near.min_by(|a, b| a.0.total_cmp(&b.0));
            let near = near.filter(|near| near.0 <= NEAR_PLACE * view.scale);
            let (_, index, at) = near.ok_or_else(no_place)?;
            places.remove(index);
            let count = change.add.len();
            change.add.retain(|own| off(own, at) >= SAME_EDGE);
            if change.add.len() < count {
                continue;
            }
            // On the line in the one way, where somebody pointed in the other.
            let click = on_paper(view, *point);
            let at = along * on_paper(view, at).dot(along) + across * click.dot(across);
            let at = in_world(view, at);
            let station = self.station_at(page, view, is_up, at);
            change
                .drop
                .push(measured_anchor(self.history.state(), view, station));
        }
        let dropped = change.drop.iter().filter_map(|own| own.now(scene).ok());
        let known: Vec<DVec3> = places.iter().copied().chain(dropped).collect();
        let is_of_axes = goes_by_axes(page, view, is_up, &known);
        for point in add {
            // Its circle on the plan lies on the line of the chain, which may be outside of the view.
            let comes_back = change
                .drop
                .iter()
                .position(|own| off(own, *point) < SAME_EDGE);
            if let Some(index) = comes_back {
                let at = change.drop.remove(index).now(scene).unwrap_or(*point);
                change.drop.retain(|own| off(own, at) >= SAME_EDGE);
                places.push(at);
                continue;
            }
            let place = self.tied_point(page, view, *point, false)?;
            let axis = is_of_axes.then(|| axis_of(&place, scene, way)).flatten();
            let is_station = !scene.plan.stations(scene.view, is_up, *point).is_empty();
            let (point, place) = axis.unwrap_or((*point, place));
            // What was taken out comes back as it was. Who points beside every place means the one close by.
            let reach = if is_station {
                SAME_EDGE
            } else {
                NEAR_PLACE * view.scale
            };
            let known = change.drop.iter().enumerate();
            let known = known.map(|(index, own)| (off(own, point), index));
            let known = known.min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, index)) = known.filter(|(off, _)| *off < reach) {
                let own = change.drop.remove(index);
                let at = own.now(scene).unwrap_or(point);
                change.drop.retain(|own| off(own, at) >= SAME_EDGE);
                places.push(at);
                continue;
            }
            let is_there = |at: &DVec3| (*at - point).dot(way).abs() < SAME_EDGE;
            if places.iter().any(is_there) {
                return Err(refused(
                    "The chain has this place already.",
                    "Diese Stelle hat die Maßkette schon.",
                ));
            }
            change
                .add
                .push(measured_anchor(self.history.state(), view, place));
            places.push(point);
        }
        if places.len() < 2 {
            return Err(too_few_left());
        }
        if change.add.len().max(change.drop.len()) > MAX_POINTS {
            return Err(refused(
                format!("At most {MAX_POINTS} places of a chain can be changed."),
                format!("Höchstens {MAX_POINTS} Stellen einer Maßkette lassen sich ändern."),
            ));
        }
        let mut next = old.clone();
        next.change((&[], thing), key, |own| *own = change);
        Ok(next)
    }

    /// What a place of a dimension line hangs on: of the parts that give it, or of their holes, the one nearest to where
    /// somebody pointed.
    fn station_at(&self, page: &Page, view: &SheetView, is_up: bool, point: DVec3) -> Anchor {
        let scene = page.seen.scene(&view.key, &self.history.state().model);
        let way = if is_up { view.up } else { view.right };
        let aside = |at: DVec3| (at - point).reject_from_normalized(way).length();
        let stations = scene.plan.stations(scene.view, is_up, point);
        let near = stations.into_iter().filter_map(|(part, station)| {
            let id = ElementId(part);
            let element = scene.model.element(id)?;
            if let Station::Hole(feature) = station {
                let mut rounds = scene.plan.rounds(scene.view).iter();
                let own = rounds.find(|own| own.part == part && own.feature == Some(feature));
                if let Some(own) = own {
                    let hole = Hole::of(own, None, scene)?;
                    return Some((aside(own.middle), On::Hole { hole }.into()));
                }
            }
            let own = element.own_bounds()?;
            let middle = (own.min + own.max) / 2.0;
            let places = corners(&own).into_iter().chain([middle]);
            let places = places.filter(|place| {
                let world = element.frame.point_to_world(*place);
                (world - point).dot(way).abs() < SAME_EDGE
            });
            let place = places.min_by(|a, b| {
                let [a, b] = [a, b].map(|place| aside(element.frame.point_to_world(*place)));
                a.total_cmp(&b)
            });
            // A joint may have given the part another end than its box has.
            let place = place.unwrap_or_else(|| {
                let world = element.frame.point_to_world(middle);
                let world = world + way * (point - world).dot(way);
                element.frame.point_to_local(world)
            });
            let far = aside(element.frame.point_to_world(place));
            Some((far, Place::on(id, place, scene.model)?.into()))
        });
        // On a ground plan it is the walls and their openings that give the places.
        let walls = scene.origins.walls.as_ref();
        if let Some(wall) = walls.and_then(|walls| walls.station(point, way)) {
            return On::Wall { wall }.into();
        }
        let near: Option<(f64, Anchor)> = near.min_by(|a, b| a.0.total_cmp(&b.0));
        near.map_or_else(
            || {
                let own = self.tied_point(page, view, point, false);
                own.unwrap_or_else(|_| Place::free(point).into())
            },
            |(_, own)| own,
        )
    }

    // ---- values ----

    pub(super) fn drawing_set(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        if args.text("value").is_some() {
            return Err(refused(
                "The number is always that of the model and cannot be written over. A text can stand beside it: before=ca. or after=(check on site). round=5 rounds it.",
                "Die Zahl ist immer die des Modells und lässt sich nicht überschreiben. Daneben kann ein Text stehen: before=ca. oder after=„am Bau prüfen“. Mit round=5 wird sie gerundet.",
            ));
        }
        let old = self.drawing_of(args)?;
        let page = self.page_now(&old)?;
        let mut ids = BTreeSet::new();
        for key in &with_members(&old, need(args.keys("things"), "things")?)? {
            // The thing itself also while it sleeps, or one of its values.
            let is_there = |id: &u64| {
                let is_known = old.own.iter().any(|own| own.id == *id);
                is_known && (whole_in(key).is_some() || find(&page.sheet, key).is_some())
            };
            if let Some(id) = id_in(key).filter(is_there) {
                ids.insert(id);
                continue;
            }
            find(&page.sheet, key).ok_or_else(|| unknown_key(key))?;
            return Err(bad(
                "things",
                format!(
                    "“{key}” is drawn by the program; round and unit for all of them are set with plansetup"
                ),
                format!(
                    "„{key}“ zeichnet das Programm; Rundung und Einheit für alle stellt „planeinstellen“ ein"
                ),
            ));
        }
        let mut next = Drawing::clone(&old);
        for id in &ids {
            let mut own = old.own.iter();
            if let Some(own) = own.find(|own| own.id == *id) {
                if own.kind.drawn().is_some() {
                    self.set_drawn(&mut next, &page, *id, args)?;
                    continue;
                }
                own.kind.check_names(args)?;
            }
            let view = own_view(&page, &old, *id)?;
            let moved = match (args.count("point"), args.vector("to")) {
                (Some(which), Some(to)) => Some((which, self.measured_in(&page, &view, to)?, to)),
                (None, None) => None,
                _ => {
                    return Err(bad(
                        "point",
                        "say with point and to which point goes where",
                        "Mit „point“ und „to“ angeben, welcher Punkt wohin kommt",
                    ));
                }
            };
            let mut moved = moved;
            if let Some((which, place, to)) = &mut moved
                && *which == 1
                && matches!(next.own_mut(*id).map(|own| &own.kind), Some(Kind::Round(_)))
            {
                *place = self.round_in(&page, &view, *to)?.0;
            }
            let scene = page.seen.scene(&view.key, &self.history.state().model);
            let Some(own) = next.own_mut(*id) else {
                continue;
            };
            if let Some((which, place, _)) = moved {
                move_point(&mut own.kind, which, place, scene)?;
            }
            set_values(&mut own.kind, args, &view, scene)?;
        }
        if next == *old {
            return Err(refused(
                "Nothing changes by that.",
                "Damit ändert sich nichts.",
            ));
        }
        let ids: Vec<u64> = ids.into_iter().collect();
        let label = Message::new("Values on the plan", "Werte im Plan");
        self.put_changed(label, &old, next, &ids)
    }

    pub(super) fn drawing_remove(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let old = self.drawing_of(args)?;
        let mut next = Drawing::clone(&old);
        for key in &with_members(&old, need(args.keys("things"), "things")?)? {
            let gone = whole_in(key).is_some_and(|id| next.remove_own(id));
            if gone {
                continue;
            }
            let page = self.page_now(&old)?;
            find(&page.sheet, key).ok_or_else(|| unknown_key(key))?;
            if let Some(whole) = id_in(key).map(own_key) {
                return Err(bad(
                    "things",
                    format!(
                        "“{key}” is a value of “{whole}”; removeinplan takes that off as a whole, hideinplan hides the value alone"
                    ),
                    format!(
                        "„{key}“ ist eine Zahl von „{whole}“; „implanentfernen“ nimmt das ganze Maß weg, „implanausblenden“ blendet nur die Zahl aus"
                    ),
                ));
            }
            return Err(bad(
                "things",
                format!("“{key}” is drawn by the program; hideinplan hides it"),
                format!("„{key}“ zeichnet das Programm; „implanausblenden“ blendet es aus"),
            ));
        }
        let label = Message::new("Take off the plan", "Vom Plan nehmen");
        self.put_drawing(label, &old, next)
    }

    /// Moves something that somebody put there, as far as it can go along. False if it stays where it is.
    pub(super) fn move_own(&self, next: &mut Drawing, page: &Page, id: u64, by: DVec2) -> bool {
        let mut own = next.own.iter();
        if own.any(|own| own.id == id && own.kind.drawn().is_some()) {
            return move_drawn(next, page, id, by);
        }
        let Ok(view) = own_view(page, next, id) else {
            return false;
        };
        let scene = page.seen.scene(&view.key, &self.history.state().model);
        let Some(own) = next.own_mut(id) else {
            return false;
        };
        let old = own.kind.clone();
        match &mut own.kind {
            Kind::Dimension(own) => {
                let laid = Laid::of(own, &view, scene).ok();
                let ways = laid.and_then(|laid| own.way.ways(laid.edge));
                let out = ways.map_or(DVec2::ZERO, |[_, out]| out);
                own.off = small(own.off + by.dot(out));
            }
            Kind::Angle(own) => {
                let Some((tip, middle)) = middle_of(own, &view, scene) else {
                    return false;
                };
                let to = tip + middle * own.radius + by;
                own.radius = small((to - tip).dot(middle).max(LEAST_ARC));
            }
            Kind::Round(Round { place, .. }) | Kind::Level(Level { place, .. }) => {
                *place = small_way(DVec2::from_array(*place) + by);
            }
            _ => {}
        }
        own.kind != old
    }
}

pub(super) fn measured_anchor(doc: &crate::doc::Doc, view: &SheetView, anchor: Anchor) -> Anchor {
    if let On::Part(place) = &*anchor
        && let Some(id) = place.part()
        && let Some(at) = place.now(&doc.model)
    {
        let grid = doc.aids.on_grid_in(at, view.right.cross(view.up));
        let (place, _) = Measured::new(&doc.model).pick(at, grid, |other| other != id);
        return place.into();
    }
    anchor
}

/// On what the points of something hang, in their order, if one of them goes by a sill, a floor or the like.
fn said_hangs(own: &Own, scene: Scene<'_>) -> Option<Message> {
    let points = own.kind.places();
    let way = match &own.kind {
        Kind::Dimension(own) => own.way,
        _ => OwnWay::Upright,
    };
    let is_side = |place: &&Anchor| matches!(&***place, On::Side { .. } | On::Cut { .. });
    points.iter().find(|place| is_side(place))?;
    let more = points.len() > MOST_SAID;
    let said = points
        .iter()
        .take(MOST_SAID)
        .map(|place| place.said(way, scene));
    let said: Vec<Message> = said.collect();
    let list = |of: fn(&Message) -> &str| {
        let all = (1..)
            .zip(&said)
            .map(|(at, own)| format!("{at} {}", of(own)));
        let all = all.collect::<Vec<_>>().join("; ");
        if more { format!("{all}; …") } else { all }
    };
    let (en, de) = (list(|own| &own.en), list(|own| &own.de));
    Some(if let [only] = said.as_slice() {
        Message::new(
            format!("The point hangs on: {}.", only.en),
            format!("Der Punkt hängt an: {}.", only.de),
        )
    } else {
        Message::new(
            format!("The points hang on: {en}."),
            format!("Die Punkte hängen an: {de}."),
        )
    })
}

pub(super) fn grid_holds(doc: &crate::doc::Doc, view: &SheetView, own: &Own) -> Option<Message> {
    if matches!(own.kind, Kind::Note(_)) {
        return None;
    }
    let places = own.kind.places();
    let answers = places.iter().enumerate().filter_map(|(i, anchor)| {
        let On::Part(place) = &***anchor else {
            return None;
        };
        let at = place.now(&doc.model)?;
        if !doc.aids.on_grid_in(at, view.right.cross(view.up)) {
            return None;
        }
        let number = i + 1;
        Some(match place.part() {
            Some(id) => {
                let name = doc.model.called(id);
                (format!("{number}: {name}"), format!("{number}: {name}"))
            }
            None => (format!("{number}: free"), format!("{number}: frei")),
        })
    });
    let (en, de): (Vec<_>, Vec<_>) = answers.unzip();
    (!en.is_empty()).then(|| {
        Message::new(
            format!("Points on the grid ({}): {}.", own.key(), en.join("; ")),
            format!("Punkte auf dem Raster ({}): {}.", own.key(), de.join("; ")),
        )
    })
}

/// The points of these things that hang on nothing.
fn free_places<'a>(all: impl Iterator<Item = &'a Own>) -> Vec<Anchor> {
    let places = all.flat_map(|own| own.kind.places());
    places.filter(|own| own.is_free()).cloned().collect()
}

/// That there are points now that hang on nothing, where there were none like that before.
fn said_free(old: &[Anchor], next: &[Anchor]) -> Option<Message> {
    let mut new = next.iter().filter(|own| !old.contains(own));
    new.next()?;
    Some(if new.next().is_none() {
        Message::new(
            "The point hangs on no timber and stays where it is when the model changes.",
            "Der Punkt hängt an keinem Holz und bleibt stehen, wenn sich das Modell ändert.",
        )
    } else {
        Message::new(
            "Some points hang on no timber and stay where they are when the model changes.",
            "Mehrere Punkte hängen an keinem Holz und bleiben stehen, wenn sich das Modell ändert.",
        )
    })
}

fn no_place() -> CommandError {
    bad(
        "drop",
        "there is no place of this chain near that point",
        "An diesem Punkt hat die Maßkette keine Stelle",
    )
}

fn too_few_left() -> CommandError {
    refused(
        "A dimension needs two places. hideinplan hides the whole chain.",
        "Ein Maß braucht zwei Stellen. „implanausblenden“ blendet die ganze Kette aus.",
    )
}

/// The view in which something stands that somebody put there.
pub(super) fn own_view(page: &Page, drawing: &Drawing, id: u64) -> Result<SheetView, CommandError> {
    let own = drawing.own.iter().find(|own| own.id == id);
    let own = own.ok_or_else(|| unknown_key(&own_key(id)))?;
    let view = page.sheet.views.iter().find(|view| view.key == own.view);
    view.cloned().ok_or_else(|| {
        refused(
            "The view that this dimension stands in is not on the sheet now.",
            "Die Ansicht, in der dieses Maß steht, ist gerade nicht auf dem Blatt.",
        )
    })
}

/// Puts the line of a dimension where it goes through a place of the paper.
fn lay(
    own: &mut Dimension,
    view: &SheetView,
    scene: Scene<'_>,
    to: DVec2,
) -> Result<(), CommandError> {
    let laid = Laid::of(own, view, scene).map_err(away)?;
    let [along, _] = own.way.ways(laid.edge).ok_or_else(too_few)?;
    if !has_length(&laid.points, along, view.scale) {
        return Err(too_few());
    }
    let (from, off) = laid.line_at(view, own.way, to).ok_or_else(too_few)?;
    (own.from, own.off) = (from, small(off));
    Ok(())
}

/// Whether a dimension line measures the middles of timbers: most of its places between the ends are such.
fn goes_by_axes(page: &Page, view: &SheetView, is_up: bool, places: &[DVec3]) -> bool {
    let way = if is_up { view.up } else { view.right };
    let all = places.iter().map(|at| at.dot(way));
    let (low, high) = all.fold((f64::MAX, f64::MIN), |(low, high), at| {
        (low.min(at), high.max(at))
    });
    let between = places.iter().filter(|at| {
        let at = at.dot(way);
        at > low + SAME_EDGE && at < high - SAME_EDGE
    });
    let (plan, key) = page.seen.plan_of(&view.key);
    let (mut axes, mut others) = (0usize, 0usize);
    for at in between {
        let stations = plan.stations(key, is_up, *at);
        let is_axis = stations.iter().any(|own| own.1 == Station::Middle)
            && stations.iter().all(|own| own.1 != Station::End);
        *(if is_axis { &mut axes } else { &mut others }) += 1;
    }
    axes > others
}

/// The middle of the timber that a point hangs on, if that lies across the way of a dimension line.
fn axis_of(own: &Anchor, scene: Scene<'_>, way: DVec3) -> Option<(DVec3, Anchor)> {
    let On::Part(place) = &**own else {
        return None;
    };
    let id = place.part()?;
    let element = scene.model.element(id)?;
    element.section()?;
    if element.frame.x().dot(way).abs() > LEAST_TURN {
        return None;
    }
    let bounds = element.own_bounds()?;
    let middle = (bounds.min + bounds.max) / 2.0;
    let place = Place::on(id, middle, scene.model)?;
    Some((element.frame.point_to_world(middle), place.into()))
}

/// The tip of an angle and the way to the middle of its arc, on the paper.
fn middle_of(own: &Angle, view: &SheetView, scene: Scene<'_>) -> Option<(DVec2, DVec2)> {
    let points = own.points.iter().map(|place| place.now(scene).ok());
    let points = points.collect::<Option<Vec<DVec3>>>()?;
    let angle = frato_drawing::OwnAngle {
        legs: Angle::legs(own.between, &points)?,
        against: own.against,
        radius: own.radius,
        text: ValueText::default(),
    };
    let (tip, [a, b]) = angle.sides(|at| on_paper(view, at))?;
    let half = a.angle_to(b) / 2.0;
    Some((tip, a.rotate(DVec2::from_angle(half))))
}

/// Lets the arc of an angle go through a place of the paper, and takes that of the angles in which the place lies.
fn aim(own: &mut Angle, view: &SheetView, points: &[DVec3], to: DVec2) -> Result<(), CommandError> {
    let legs = Angle::legs(own.between, points);
    let corner = legs.and_then(|legs| legs.corner(|at| on_paper(view, at)));
    let (tip, [a, b]) = corner.ok_or_else(|| {
        refused(
            "There is no angle between these: they run the same way.",
            "Dazwischen ist kein Winkel: Beide laufen gleich.",
        )
    })?;
    let way = to - tip;
    if own.between != Between::Points {
        // How far one goes along each side to get there.
        let turn = a.perp_dot(b);
        own.against = [way.perp_dot(b) / turn < 0.0, a.perp_dot(way) / turn < 0.0];
    }
    own.radius = small(way.length().max(LEAST_ARC));
    Ok(())
}

/// Puts one of the points of a thing elsewhere. They are counted as they lie on the sheet: those that are measured, as far
/// as they are there, and then those that only say along which way.
fn move_point(
    kind: &mut Kind,
    which: usize,
    place: Anchor,
    scene: Scene<'_>,
) -> Result<(), CommandError> {
    let is_there = |own: &Anchor| !matches!(own.now(scene), Err(Away::Part | Away::Wall(_)));
    let all = match kind {
        Kind::Dimension(own) => {
            let points = own.points.iter().map(|point| &point.place);
            let points = points.filter(|own| is_there(own));
            points.chain(own.beside_points()).cloned().collect()
        }
        Kind::Angle(own) => own.points.clone(),
        Kind::Round(Round { at, .. }) | Kind::Level(Level { at, .. }) => vec![at.clone()],
        _ => Vec::new(),
    };
    let old = which.checked_sub(1).and_then(|at| all.get(at));
    let old = old.ok_or_else(|| {
        bad(
            "point",
            "it has no such point",
            "So viele Punkte hat es nicht",
        )
    })?;
    match kind {
        Kind::Dimension(own) => {
            // The way goes along if it goes by this point.
            let edge = own.edge.iter_mut().flatten();
            let points = own.points.iter_mut().map(|point| &mut point.place);
            for own in points.chain(edge).filter(|own| **own == *old) {
                *own = place.clone();
            }
        }
        Kind::Angle(own) => {
            let own = which.checked_sub(1).and_then(|at| own.points.get_mut(at));
            own.into_iter().for_each(|own| *own = place.clone());
        }
        Kind::Round(Round { at, .. }) | Kind::Level(Level { at, .. }) => *at = place,
        _ => {}
    }
    Ok(())
}

/// Changes the values that the command names.
fn set_values(
    kind: &mut Kind,
    args: &Args,
    view: &SheetView,
    scene: Scene<'_>,
) -> Result<(), CommandError> {
    let through = args.vector("through").map(|at| on_paper(view, at));
    let is_dimension = matches!(kind, Kind::Dimension(_));
    let mut names = ["show", "kind", "along"].into_iter();
    if let Some(name) = names.find(|name| args.given(name) && !is_dimension) {
        return Err(bad(
            name,
            "goes only with a dimension",
            "gehört nur zu einem Maß",
        ));
    }
    let mut names = ["round", "unit"].into_iter();
    if let (Some(name), Kind::Angle(_)) = (names.find(|name| args.given(name)), &*kind) {
        return Err(bad(
            name,
            "goes with lengths, and an angle is none",
            "gehört zu Längen, und ein Winkel ist keine",
        ));
    }
    if let Some(text) = kind.text_mut() {
        take_text(args, text)?;
    }
    match kind {
        Kind::Dimension(own) => {
            own.shows = shows_of(args).unwrap_or(own.shows);
            if let Some(measures) = args.choice("kind") {
                own.overall = measures == "overall";
            }
            let way = way_of(args).filter(|way| *way != own.way);
            let to = match (through, way) {
                (None, None) => return Ok(()),
                (Some(to), _) => to,
                // Turned over, its line goes on through where the middle of it was.
                (None, Some(_)) => {
                    let laid = Laid::of(own, view, scene).map_err(away)?;
                    laid.line_middle(own, view).ok_or_else(too_few)?
                }
            };
            if let Some(way) = way {
                own.way = way;
                own.go_by_points();
            }
            lay(own, view, scene, to)?;
        }
        Kind::Angle(own) => {
            if let Some(to) = through {
                let points = own.points.iter().map(|place| place.now(scene));
                let points = points.collect::<Result<Vec<DVec3>, Away>>();
                aim(own, view, &points.map_err(away)?, to)?;
            }
        }
        Kind::Round(Round { at, place, .. }) | Kind::Level(Level { at, place, .. }) => {
            if let Some(to) = through {
                let at = at.now(scene).map_err(away)?;
                *place = small_way(to - on_paper(view, at));
            }
        }
        _ => return Err(newer()),
    }
    Ok(())
}
