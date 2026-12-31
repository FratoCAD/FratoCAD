//! The parts of a stair with winding steps: treads and risers that follow the front edges, strings sawn to the
//! outline that the steps ask for, and a post in every inner corner.

use frato_geom::{DVec2, DVec3, Frame, GeomError};

use crate::build::{Built, Parts, Place};
use crate::edge::Edge;
use crate::error::{Result, StairError};
use crate::output::{Body, Role, SeatKind};
use crate::plan::{Hand, Rules};
use crate::rail::{Base, End, OVER, Span, check, top_of};
use crate::room::Stretch;
use crate::steps::Steps;
use crate::winding::{Flank, Front, Leg, Track, Winding};

/// A string shorter than this between two posts is left out.
const SHORT: f64 = 20.0;
/// The steps do not get to the strings.
const MISSING: GeomError = GeomError::DegenerateProfile;
/// Parts that share no more than this, in mm³, only touch each other. The check of the model counts more as an
/// overlap.
const TOUCH: f64 = 1.0;
/// A riser may stand so little behind the front of the next one.
const HAIR: f64 = 0.05;
/// The end of a riser that is sawn shorter has to be let in this share of the usual depth.
const HOLD: f64 = 1.0 / 3.0;
/// Wood thinner than this holds nothing. As much is left at least behind the housings of a string.
const LEAST: f64 = 5.0;
/// A piece of the way or a wedge smaller than this in plan, in mm², is left out.
const SPECK: f64 = 1.0;

/// A string: one straight board of one side in one flight.
pub(crate) struct Piece {
    /// Which flight, from 0.
    flight: usize,
    is_inner: bool,
    leg: Leg,
    /// Its ends along the face that is turned to the steps.
    from: f64,
    to: f64,
    /// Seen from the side: places along the face and heights over the lower floor.
    outline: Vec<DVec2>,
    /// The slope of its longest edges.
    pitch: f64,
}

impl Piece {
    /// Outline and origin in a frame whose X runs with the slope: the outline from its lowest corner on, and
    /// that corner seen from the side.
    fn laid(&self) -> (Vec<DVec2>, DVec2) {
        let way = DVec2::from_angle(self.pitch);
        let seen = |point: &DVec2| DVec2::new(point.dot(way), point.dot(way.perp()));
        let turned: Vec<DVec2> = self.outline.iter().map(seen).collect();
        let low = turned.iter().copied().reduce(DVec2::min);
        let low = low.unwrap_or_default();
        let outline = turned.iter().map(|point| *point - low).collect();
        (outline, way * low.x + way.perp() * low.y)
    }

    /// The width of the board it is sawn from.
    pub fn width(&self) -> f64 {
        let (outline, _) = self.laid();
        outline.iter().map(|point| point.y).fold(0.0, f64::max)
    }

    /// Its corners in plan.
    fn plan(&self, rules: &Rules) -> [DVec2; 4] {
        let side = if self.is_inner { 1.0 } else { -1.0 };
        let across = self.leg.way.perp() * (side * rules.string_thickness);
        let [from, to] = [self.from, self.to].map(|at| self.leg.place(at));
        [from, to, to + across, from + across]
    }
}

/// The strings of both sides. `None`: the steps do not get to them.
pub(crate) fn strings(winding: &Winding, steps: &Steps) -> Option<Vec<Piece>> {
    let mut pieces = Vec::new();
    for is_inner in [true, false] {
        let sides = Sides::of(winding, steps, is_inner)?;
        let (upper, lower) = (&sides.upper, &sides.lower);
        for (flight, (leg, [from, to])) in sides.reaches(winding)?.into_iter().enumerate() {
            if to - from < SHORT {
                continue;
            }
            let outline = outline([from, to], leg.high, upper, lower);
            let rise = upper.height(to.min(leg.high)) - upper.height(from);
            pieces.push(Piece {
                flight,
                is_inner,
                leg,
                from,
                to,
                outline,
                pitch: DVec2::new(to.min(leg.high) - from, rise).to_angle(),
            });
        }
    }
    Some(pieces)
}

fn sideways(front: Front, is_inner: bool) -> DVec2 {
    if is_inner {
        front.inwards
    } else {
        -front.inwards
    }
}

/// One side of the stair: the face of its strings that is turned to the steps, and what runs along it, unrolled.
struct Sides {
    is_inner: bool,
    track: Track,
    /// Through the front edges.
    fronts: Edge,
    /// The edges of the strings.
    upper: Edge,
    lower: Edge,
}

impl Sides {
    /// An askew step lies further on or further back where it is let in deepest; the edges leave room for both.
    fn of(winding: &Winding, steps: &Steps, is_inner: bool) -> Option<Self> {
        let rules = &winding.rules;
        let flank = winding.flank(is_inner);
        let hits = |front: Front| {
            let way = sideways(front, is_inner);
            let (leg, place) = flank.end(front.at, way)?;
            let leg = flank.face.legs.get(leg)?;
            Some([flank.face.hit(front.at, way)?, leg.beside(place)])
        };
        let mut noses = Vec::new();
        let mut heels = Vec::new();
        for (step, front) in (0_u32..).zip(&winding.fronts) {
            let under = f64::from(step) * steps.rise;
            let [face, end] = hits(*front)?;
            noses.push(DVec2::new(face.min(end), under + steps.rise));
            // The foot of the riser that stands behind the tread below. The first one gets as far down as if
            // there was one.
            let [face, end] = hits(front.moved(rules.behind()))?;
            heels.push(DVec2::new(face.max(end), under - rules.tread_thickness));
        }
        Some(Self {
            is_inner,
            track: flank.face,
            fronts: Edge::beside(&noses, 0.0)?,
            upper: Edge::beside(&noses, rules.margin_above)?,
            lower: Edge::beside(&heels, -rules.margin_below)?,
        })
    }

    /// From where to where there is a string in each flight.
    fn reaches(&self, winding: &Winding) -> Option<Vec<(Leg, [f64; 2])>> {
        let rules = &winding.rules;
        let end = winding.last()?.moved(rules.behind());
        let end = self.track.hit(end.at, sideways(end, self.is_inner))?;
        // They end at the posts. Without one an outer string goes on behind the next one, which ends at it.
        let [before, behind] = if winding.has_posts(self.is_inner) {
            let beside = rules.beside_corner(self.is_inner);
            [beside, -beside]
        } else {
            [0.0, rules.string_thickness]
        };
        let legs = self.track.legs.iter().enumerate();
        let reaches = legs.map(|(flight, leg)| {
            let from = if flight == 0 {
                -rules.margin_above
            } else {
                leg.low + before
            };
            let is_last = flight + 1 == self.track.legs.len();
            let to = if is_last { end } else { leg.high + behind };
            (*leg, [from, to])
        });
        Some(reaches.collect())
    }
}

/// The railings of both sides.
pub(crate) fn spans(winding: &Winding, steps: &Steps, place: &Place) -> Result<Vec<Span>> {
    let rules = &winding.rules;
    let mut spans = Vec::new();
    for (is_inner, side) in [(true, winding.hand), (false, winding.hand.other())] {
        if !rules.has_railing(side) {
            continue;
        }
        let sides = Sides::of(winding, steps, is_inner).ok_or(StairError::Unsolved)?;
        let reaches = sides.reaches(winding).ok_or(StairError::Unsolved)?;
        let count = reaches.len();
        let out = if is_inner { 0.5 } else { -0.5 } * rules.string_thickness;
        for (number, (leg, [from, to])) in (1..).zip(reaches) {
            let axis = leg.place(0.0) + leg.way.perp() * out;
            spans.push(Span {
                key: format!("flight{number}/{}", side.name()),
                side,
                ends: [
                    if number == 1 {
                        End::Foot
                    } else {
                        End::Post(corner(number - 1, is_inner))
                    },
                    if number == count {
                        End::Head
                    } else {
                        End::Post(corner(number, is_inner))
                    },
                ],
                zero: place.seen(axis, 0.0, winding.hand),
                along: place.direction(leg.way, winding.hand),
                from,
                to,
                fronts: sides.fronts.clone(),
                base: Base::Edge(sides.upper.clone()),
            });
        }
    }
    spans.retain(|span| span.is_needed(rules));
    check(&spans, rules)?;
    Ok(spans)
}

/// What the joints with a post are called.
fn corner(number: usize, is_inner: bool) -> String {
    if is_inner {
        format!("turn{number}")
    } else {
        format!("turn{number}/outer")
    }
}

/// A string seen from the side: plumb at its ends, level on the floor, and level beyond the corner of the
/// stair.
fn outline(ends: [f64; 2], corner: f64, upper: &Edge, lower: &Edge) -> Vec<DVec2> {
    let [from, to] = ends;
    let place = |edge: &Edge, at: f64| DVec2::new(at, edge.height(at.min(corner)));
    let line = |edge: &Edge| {
        let bends = edge.bends().chain([corner]);
        let mut places: Vec<f64> = bends.filter(|at| *at > from && *at < to).collect();
        places.sort_by(f64::total_cmp);
        let all = std::iter::once(from).chain(places).chain([to]);
        all.map(|at| place(edge, at)).collect::<Vec<_>>()
    };
    let mut points = Vec::new();
    let mut last: Option<DVec2> = None;
    for point in line(lower) {
        if let Some(last) = last.filter(|last| last.y < 0.0 && point.y > 0.0) {
            points.push(last.lerp(point, last.y / (last.y - point.y)));
        }
        points.push(point.with_y(point.y.max(0.0)));
        last = Some(point);
    }
    points.extend(line(upper).into_iter().rev());
    without_flat_corners(&points)
}

/// Leaves out corners at which an outline goes straight on.
fn without_flat_corners(points: &[DVec2]) -> Vec<DVec2> {
    let mut kept: Vec<DVec2> = Vec::new();
    for (index, point) in points.iter().enumerate() {
        let last = kept.last().or(points.last());
        let next = points.get(index + 1).or(points.first());
        let (Some(last), Some(next)) = (last, next) else {
            continue;
        };
        let (to, on) = (*point - *last, *next - *point);
        let is_flat = to.perp_dot(on).abs() < 1e-7 * (1.0 + to.length() * on.length());
        if !is_flat {
            kept.push(*point);
        }
    }
    kept
}

/// How much of an outline in plan lies in a convex one.
fn shared(outline: &[DVec2], convex: &[DVec2]) -> f64 {
    let middle = convex.iter().sum::<DVec2>() / convex.len().max(1) as f64;
    let nexts = convex.iter().cycle().skip(1);
    let mut rest: Vec<DVec3> = outline.iter().map(|point| point.extend(0.0)).collect();
    for (from, to) in convex.iter().zip(nexts) {
        let out = (*to - *from).normalize_or_zero().perp();
        let out = if out.dot(middle - *from) > 0.0 {
            -out
        } else {
            out
        };
        rest = before(&rest, *from, out);
    }
    area(&rest)
}

/// What lies before an upright plane through a place, `out` pointing away from what stays.
fn before(outline: &[DVec3], place: DVec2, out: DVec2) -> Vec<DVec3> {
    let beyond = |point: DVec3| (point.truncate() - place).dot(out);
    let mut kept = Vec::new();
    for (a, b) in outline.iter().zip(outline.iter().cycle().skip(1)) {
        let (at_a, at_b) = (beyond(*a), beyond(*b));
        if at_a <= 0.0 {
            kept.push(*a);
        }
        if (at_a <= 0.0) != (at_b <= 0.0) {
            kept.push(a.lerp(*b, at_a / (at_a - at_b)));
        }
    }
    kept
}

/// In plan.
fn area(outline: &[DVec3]) -> f64 {
    let nexts = outline.iter().cycle().skip(1);
    let pairs = outline.iter().zip(nexts);
    let twice = pairs.map(|(a, b)| a.truncate().perp_dot(b.truncate()));
    twice.sum::<f64>().abs() / 2.0
}

/// A part that steps may sit in: its place among the parts, its corners in plan, and the end of the
/// key of a joint with it.
struct Host {
    index: usize,
    plan: [DVec2; 4],
    key: String,
}

impl Host {
    /// Whether a place in plan lies in it.
    fn has(&self, place: DVec2) -> bool {
        let [a, b, _, d] = self.plan;
        [b - a, d - a].iter().all(|side| {
            let share = (place - a).dot(*side) / side.length_squared();
            (0.0..=1.0).contains(&share)
        })
    }

    /// How thick the wood is that a cut along a line leaves between its ends and the faces it runs towards.
    /// `None` if it does not run through the host.
    fn left_by(&self, [from, to]: [DVec2; 2]) -> Option<f64> {
        let [a, b, _, d] = self.plan;
        let length = from.distance(to);
        let way = (to - from).try_normalize()?;
        // Where the line comes in and goes out, and how steeply it meets those faces.
        let (mut first, mut last) = ((f64::MIN, 0.0), (f64::MAX, 0.0));
        for side in [b - a, d - a] {
            let across = side.try_normalize()?;
            let (at, steep) = ((from - a).dot(across), way.dot(across));
            let (low, high) = (-at, side.length() - at);
            if steep.abs() < 1e-9 {
                if low > 0.0 || high < 0.0 {
                    return None;
                }
                continue;
            }
            let (low, high) = (low / steep, high / steep);
            if low.min(high) > first.0 {
                first = (low.min(high), steep.abs());
            }
            if low.max(high) < last.0 {
                last = (low.max(high), steep.abs());
            }
        }
        let meets = first.0 < last.0 && first.0 < length && last.0 > 0.0;
        let before = (-first.0).max(0.0) * first.1;
        let behind = (last.0 - length).max(0.0) * last.1;
        meets.then_some(before.max(behind))
    }

    /// The wedge that a riser cuts off in front of it, in plan, if next to nothing holds it: not the wood beside
    /// the ends of the riser, nor that beside the treads under and over the wedge. The first riser stands on the
    /// floor.
    fn wedge(&self, riser: &Made, under: Option<&[DVec2]>, over: &[DVec2]) -> Option<Vec<DVec2>> {
        let [inner, outer, ..] = riser.plan.as_slice() else {
            return None;
        };
        self.left_by([*inner, *outer])
            .filter(|left| *left < LEAST)?;
        let plan = self.plan.map(|corner| corner.extend(0.0));
        let wedge = before(&plan, *inner, riser.front.onwards());
        let whole = area(&wedge);
        let wedge: Vec<DVec2> = wedge.iter().map(|corner| corner.truncate()).collect();
        let is_loose = |tread: &[DVec2]| whole - shared(tread, &wedge) < LEAST * LEAST;
        (whole > SPECK && is_loose(over) && under.is_none_or(is_loose)).then_some(wedge)
    }
}

/// Lays all parts of a stair with winding steps. The risers that got no groove.
pub(crate) fn lay(
    parts: &mut Parts,
    winding: &Winding,
    steps: &Steps,
    place: &Place,
    spans: &[Span],
) -> Built<Vec<u32>> {
    let rules = winding.rules;
    let mut hosts = Vec::new();
    for piece in strings(winding, steps).ok_or(MISSING)? {
        hosts.push(string(parts, winding, &piece, place)?);
    }
    for is_inner in [true, false] {
        if winding.has_posts(is_inner) {
            hosts.extend(posts(parts, winding, steps, place, spans, is_inner)?);
        }
    }

    let sides = [true, false].map(|is_inner| winding.flank(is_inner));
    let mut treads = Vec::new();
    let nexts = winding.fronts.iter().skip(1);
    for (step, (front, next)) in (1_u32..).zip(winding.fronts.iter().zip(nexts)) {
        let height = f64::from(step) * steps.rise - rules.tread_thickness;
        let step = Step {
            key: format!("tread{step}"),
            role: Role::Tread,
            bottom: height,
            height: rules.tread_thickness,
        };
        let is_straight = front.is_square() && next.is_square() && front.inwards == next.inwards;
        let back = next.moved(rules.nosing);
        let made = if is_straight {
            let depth = (back.at - front.at).dot(front.onwards());
            step.timber(*front, depth, &sides)
        } else {
            step.board(*front, back, &sides)
        };
        let made = made.ok_or(MISSING)?;
        let plan = made.plan.clone();
        treads.push((made.add(parts, winding.hand, place, &hosts)?, plan));
    }
    if let Some(last) = winding.last().filter(|_| rules.exit_tread) {
        let depth = rules.behind() + rules.exit_rest;
        if depth >= 1.0 {
            let step = Step {
                key: "exit".to_owned(),
                role: Role::Exit,
                bottom: f64::from(steps.count) * steps.rise - rules.tread_thickness,
                height: rules.tread_thickness,
            };
            let made = step.timber(last, depth, &sides).ok_or(MISSING)?;
            let plan = made.plan.clone();
            treads.push((made.add(parts, winding.hand, place, &hosts)?, plan));
        }
    }
    let mut blunt = Vec::new();
    if !rules.risers {
        return Ok(blunt);
    }
    let mut above = treads.iter();
    let mut below: Option<&[DVec2]> = None;
    for (step, front) in (1_u32..).zip(&winding.fronts) {
        let tread = above.next();
        let under = f64::from(step - 1) * steps.rise;
        let bottom = if step == 1 {
            0.0
        } else {
            under - rules.tread_thickness
        };
        let top = under + steps.rise;
        let top = match tread {
            Some(_) => top - rules.tread_thickness + rules.groove,
            None => top,
        };
        let riser = Step {
            key: format!("riser{step}"),
            role: Role::Riser,
            bottom,
            height: top - bottom,
        };
        // Its ends are sawn square, and in the middle of its thickness it sits as deep as a tread.
        let thickness = rules.riser_thickness;
        let made = riser.timber(front.moved(rules.nosing + thickness / 2.0), 0.0, &sides);
        let mut made = made.ok_or(MISSING)?.thick(thickness);
        // In its groove it is as high as the foot of the next one.
        let next = winding.fronts.get(step as usize);
        if let Some(next) = next.filter(|_| rules.groove > 0.0)
            && !made.ends_before(next.moved(rules.nosing), &hosts, rules.housing * HOLD)
        {
            made.step.height -= rules.groove;
            blunt.push(step);
        }
        if let Some((_, over)) = tread {
            // Between the top of the tread below and the underside of the one above.
            let ends = [under, under + steps.rise - rules.tread_thickness];
            for host in &hosts {
                if let Some(wedge) = host.wedge(&made, below, over) {
                    let key = format!("{}/{}/wedge", made.step.key, host.key);
                    let middle = wedge.iter().sum::<DVec2>() / wedge.len() as f64;
                    let [low, high] = ends.map(|at| place.seen(middle, at, winding.hand));
                    let into = place.direction(-made.front.onwards(), winding.hand);
                    let face = made.plan.first().copied().unwrap_or(middle);
                    let face = place.seen(face, under, winding.hand);
                    let sides = [(face, into), (low, DVec3::Z), (high, DVec3::NEG_Z)];
                    parts.lose(key, host.index, sides);
                }
            }
        }
        below = tread.map(|(_, plan)| plan.as_slice());
        let guest = made.add(parts, winding.hand, place, &hosts)?;
        if let Some((host, _)) = tread.filter(|_| !blunt.contains(&step)) {
            parts.groove(*host, guest);
        }
    }
    Ok(blunt)
}

/// The posts in the corners of one side.
fn posts(
    parts: &mut Parts,
    winding: &Winding,
    steps: &Steps,
    place: &Place,
    spans: &[Span],
    is_inner: bool,
) -> Built<Vec<Host>> {
    let rules = &winding.rules;
    let sides = Sides::of(winding, steps, is_inner).ok_or(MISSING)?;
    let over = rules.post_above.unwrap_or(OVER);
    let mut hosts = Vec::new();
    let middles = winding.posts(is_inner).into_iter();
    for (number, (middle, leg)) in (1..).zip(middles.zip(&sides.track.legs)) {
        let key = corner(number, is_inner);
        let strings = leg.high + rules.beside_corner(is_inner);
        let top = sides.upper.height(strings) + over;
        let top = top_of(spans, &key, rules).map_or(top, |rail| rail.max(top));
        let half = rules.post / 2.0;
        let begin = place.seen(middle, 0.0, winding.hand) - (place.along + place.left) * half;
        let body = Body::Timber {
            length: top,
            width: rules.post,
            height: rules.post,
            cuts: Vec::new(),
        };
        let frame = Frame::new(begin, DVec3::Z, place.along)?;
        let (x, y) = (DVec2::X * half, DVec2::Y * half);
        hosts.push(Host {
            index: parts.add(format!("{key}/post"), Role::Post, frame, body),
            plan: [
                middle - x - y,
                middle + x - y,
                middle + x + y,
                middle - x + y,
            ],
            key,
        });
    }
    Ok(hosts)
}

fn string(parts: &mut Parts, winding: &Winding, piece: &Piece, place: &Place) -> Built<Host> {
    let rules = &winding.rules;
    let is_left = piece.is_inner == (winding.hand == Hand::Left);
    let (outline, low) = piece.laid();
    // The board grows from its left-hand face to the right.
    let side = if piece.is_inner { 1.0 } else { -1.0 };
    let out = piece.leg.way.perp() * side;
    let left = if is_left { rules.string_thickness } else { 0.0 };
    let face = piece.leg.place(low.x) + out * left;
    let way = place.direction(piece.leg.way, winding.hand);
    let slope = DVec2::from_angle(piece.pitch);
    let frame = Frame::new(
        place.seen(face, low.y, winding.hand),
        way * slope.x + DVec3::Z * slope.y,
        DVec3::Z * slope.x - way * slope.y,
    )?;
    let (role, side) = if is_left {
        (Role::LeftString, "left")
    } else {
        (Role::RightString, "right")
    };
    let body = Body::Board {
        outline,
        thickness: rules.string_thickness,
    };
    let number = piece.flight + 1;
    let index = parts.add(format!("flight{number}/{side}"), role, frame, body);
    // A step in the corner sits in the strings of two flights.
    let key = if number == 1 {
        side.to_owned()
    } else {
        format!("{side}{number}")
    };
    Ok(Host {
        index,
        plan: piece.plan(rules),
        key,
    })
}

/// A tread or a riser that is to be made.
struct Step {
    key: String,
    role: Role,
    bottom: f64,
    height: f64,
}

/// The same with its shape in plan.
struct Made {
    step: Step,
    front: Front,
    /// Its corners.
    plan: Vec<DVec2>,
    is_board: bool,
}

impl Step {
    /// With square ends, both ends housed.
    fn timber(self, front: Front, depth: f64, sides: &[Flank; 2]) -> Option<Made> {
        let [inner, outer] = sides;
        let (_, inner) = inner.end(front.at, front.inwards)?;
        let (_, outer) = outer.end(front.at, -front.inwards)?;
        let deep = front.onwards() * depth;
        Some(Made {
            step: self,
            front,
            plan: vec![inner, outer, outer + deep, inner + deep],
            is_board: false,
        })
    }

    /// Between two lines, with the corners of the strings on its way.
    fn board(self, front: Front, back: Front, sides: &[Flank; 2]) -> Option<Made> {
        let [inner, outer] = sides;
        let stretch = |flank: &Flank, is_inner: bool| {
            let (first, from) = flank.end(front.at, sideways(front, is_inner))?;
            let (last, to) = flank.end(back.at, sideways(back, is_inner))?;
            let legs = flank.deep.legs.iter().take(last).skip(first);
            let corners = legs.map(|leg| leg.place(leg.high));
            let corners = corners.filter(|at| at.distance(from).min(at.distance(to)) > 1e-6);
            let places = std::iter::once(from).chain(corners).chain([to]);
            Some(places.collect::<Vec<_>>())
        };
        let mut plan = stretch(outer, false)?;
        plan.extend(stretch(inner, true)?.into_iter().rev());
        Some(Made {
            step: self,
            front,
            plan,
            is_board: true,
        })
    }
}

impl Made {
    /// A line becomes a board, half of it to each side.
    fn thick(mut self, thickness: f64) -> Self {
        let half = self.front.onwards() * (thickness / 2.0);
        if let [a, b, c, d] = self.plan.as_mut_slice() {
            (*a, *b, *c, *d) = (*a - half, *b - half, *c + half, *d + half);
        }
        self
    }

    /// Makes a riser so much shorter at its inner end that nothing of it lies behind a line. It stays as it is,
    /// and the answer is no, if a corner of its end would not lie `hold` deep in wood then.
    fn ends_before(&mut self, line: Front, hosts: &[Host], hold: f64) -> bool {
        let [inner, .., back] = self.plan.as_mut_slice() else {
            return true;
        };
        let onwards = line.onwards();
        let beyond = [*inner, *back].map(|corner| (corner - line.at).dot(onwards));
        let beyond = beyond.into_iter().fold(0.0, f64::max);
        if beyond <= HAIR {
            return true;
        }
        let nearer = self.front.inwards.dot(onwards);
        if nearer < 1e-9 {
            return false;
        }
        let by = self.front.inwards * (beyond / nearer);
        let ends = [*inner - by, *back - by];
        // Faces lie along the axes of the plan, and the riser came past those on its side.
        let [x, y] = [DVec2::X, DVec2::Y].map(|axis| {
            let back = -self.front.inwards.dot(axis);
            if back.abs() < 1e-9 {
                DVec2::ZERO
            } else {
                axis * hold.copysign(back)
            }
        });
        let is_in_wood = |corner: DVec2| {
            let mut places = [corner, corner + x, corner + y].into_iter();
            places.all(|place| hosts.iter().any(|host| host.has(place)))
        };
        if !ends.into_iter().all(is_in_wood) {
            return false;
        }
        [*inner, *back] = ends;
        true
    }

    fn add(self, parts: &mut Parts, hand: Hand, place: &Place, hosts: &[Host]) -> Built<usize> {
        // X runs from the left to the right, Y the way up.
        let right = match hand {
            Hand::Left => -self.front.inwards,
            Hand::Right => self.front.inwards,
        };
        let onwards = self.front.onwards();
        let seen = |point: &DVec2| DVec2::new(point.dot(right), point.dot(onwards));
        let outline: Vec<DVec2> = self.plan.iter().map(seen).collect();
        let first = outline.first().copied().unwrap_or_default();
        let low = outline.iter().copied().fold(first, DVec2::min);
        let high = outline.iter().copied().fold(first, DVec2::max);
        let size = high - low;
        let frame = Frame::new(
            place.seen(right * low.x + onwards * low.y, self.step.bottom, hand),
            place.direction(right, hand),
            place.direction(onwards, hand),
        )?;
        let body = if self.is_board {
            Body::Board {
                outline: outline.iter().map(|point| *point - low).collect(),
                thickness: self.step.height,
            }
        } else {
            Body::Timber {
                length: size.x,
                width: size.y,
                height: self.step.height,
                cuts: Vec::new(),
            }
        };
        let guest = parts.add(self.step.key.clone(), self.step.role, frame, body);
        for host in hosts {
            if shared(&self.plan, &host.plan) * self.step.height > TOUCH {
                let key = format!("{}/{}", self.step.key, host.key);
                parts.seat(key, host.index, guest, SeatKind::Housed);
            }
        }
        Ok(guest)
    }
}

/// The way over the front edges of the steps, flat piece by flat piece, with the strings; and what of the same
/// pieces lies between the strings. So no place has two heights, and an opening over all that lies too high
/// leaves nothing of the way under the floor.
pub(crate) fn way(winding: &Winding, steps: &Steps, place: &Place) -> Vec<Stretch> {
    let rules = &winding.rules;
    let half = rules.width / 2.0;
    let wide = half + rules.string_thickness;
    let outer = winding.track(-wide);
    let faces = [true, false].map(|is_inner| winding.flank(is_inner).face);
    let [inner_face, _] = &faces;
    let inner = winding.track(wide);
    let Some(last) = winding.last() else {
        return Vec::new();
    };
    let mut fronts = winding.fronts.clone();
    fronts.push(last.moved(rules.behind()));
    let height = |index: usize| {
        let whole = index.min(winding.fronts.len() - 1);
        let behind = if index > whole {
            rules.behind() / steps.going
        } else {
            0.0
        };
        (whole as f64 + 1.0 + behind) * steps.rise
    };
    let laid = |piece: Vec<DVec3>| {
        let seen = piece.into_iter();
        let seen = seen.map(|at| place.seen(at.truncate(), at.z, winding.hand));
        seen.collect::<Vec<_>>()
    };
    let mut way = Vec::new();
    // Where steps are straight one piece goes over all of them.
    let mut begin = 0;
    for index in 1..fronts.len() {
        let is_even = |a: usize, b: usize| match (fronts.get(a), fronts.get(b)) {
            (Some(a), Some(b)) => a.is_square() && a.inwards == b.inwards,
            _ => false,
        };
        if is_even(begin, index) && is_even(index, index + 1) {
            continue;
        }
        let ends = [begin, index].map(|index| (fronts.get(index), height(index)));
        begin = index;
        let [(Some(from), low), (Some(to), high)] = ends else {
            continue;
        };
        let (from, to) = ((*from, low), (*to, high));
        // Narrow steps can come to nothing within the inner string. They end at its face.
        let flat = flat_pieces(from, to, [&inner, &outer]);
        let flat = flat.or_else(|| flat_pieces(from, to, [inner_face, &outer]));
        for piece in flat.unwrap_or_default() {
            // Nobody walks behind the last front edge.
            let open = if index + 1 == fronts.len() {
                before(&piece, last.at, last.onwards())
            } else {
                piece.clone()
            };
            way.extend(between(&open, &faces).into_iter().map(|walk| Stretch {
                walk: laid(walk),
                whole: Vec::new(),
            }));
            way.push(Stretch {
                walk: Vec::new(),
                whole: laid(piece),
            });
        }
    }
    way
}

/// The parts of a flat piece that lie between the faces of the inner and the outer strings, each convex.
fn between(piece: &[DVec3], [inner, outer]: &[Track; 2]) -> Vec<Vec<DVec3>> {
    let outside = |piece: &[DVec3], leg: &Leg| before(piece, leg.from, -leg.way.perp());
    let inside = |piece: &[DVec3], leg: &Leg| before(piece, leg.from, leg.way.perp());
    let mut rest = piece.to_vec();
    for leg in &outer.legs {
        rest = outside(&rest, leg);
    }
    // What lies beside the first inner string, then of the rest what lies beside the next one.
    let mut parts = Vec::new();
    for leg in &inner.legs {
        parts.push(inside(&rest, leg));
        rest = outside(&rest, leg);
    }
    for part in &mut parts {
        part.dedup_by(|a, b| a.distance(*b) < 1e-3);
        while part.len() > 1
            && let (Some(first), Some(last)) = (part.first(), part.last())
            && first.distance(*last) < 1e-3
        {
            part.pop();
        }
    }
    parts.retain(|part| part.len() > 2 && area(part) > SPECK);
    parts
}

/// What rises between two front edges, as pieces that are flat. `None`: the edges cross each other before the inner side.
fn flat_pieces(
    from: (Front, f64),
    to: (Front, f64),
    [inner, outer]: [&Track; 2],
) -> Option<Vec<Vec<DVec3>>> {
    let ((from, low), (to, high)) = (from, to);
    let stretch = |track: &Track, is_inner: bool| {
        let begin = track.hit(from.at, sideways(from, is_inner))?;
        let end = track.hit(to.at, sideways(to, is_inner))?;
        if end <= begin {
            return None;
        }
        let places = track.stretch(begin, end).into_iter();
        let raised = places.map(|at| {
            let share = (at - begin) / (end - begin).max(1e-9);
            track.place(at).extend(low + (high - low) * share)
        });
        Some(raised.collect::<Vec<DVec3>>())
    };
    let (inner, outer) = (stretch(inner, true)?, stretch(outer, false)?);
    if from.inwards == to.inwards && inner.len() == 2 && outer.len() == 2 {
        let mut piece = outer;
        piece.extend(inner.into_iter().rev());
        return Some(vec![piece]);
    }
    // Everything is seen from the inner corner, or else from the inner end of the first edge.
    let eye = match inner.as_slice() {
        [_, corner, _] => *corner,
        [first, ..] => *first,
        [] => return None,
    };
    let mut around = vec![*inner.first()?];
    around.extend(outer);
    around.push(*inner.last()?);
    let pairs = around.iter().zip(around.iter().skip(1));
    let pieces = pairs.map(|(a, b)| vec![eye, *a, *b]);
    Some(pieces.filter(|piece| area(piece) > SPECK / 2.0).collect())
}
