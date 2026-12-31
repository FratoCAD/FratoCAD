//! The signs of a ground plan: doors, windows, stairs and closed walls.

use std::f64::consts::{FRAC_PI_2, PI};

use frato_drawing::{Drawn, DrawnKind, Figures, Language, Note};
use frato_geom::{Areas, DVec2, DVec3};
use frato_roof::OpeningKind as InRoof;
use frato_stair::{Form, Role as StairRole, StairOutput};
use frato_wall::{Opening, OpeningKind};
use frato_window::{Body, Hand, Role};

use super::{Lie, without_spikes};
use crate::checks::num;
use crate::closed::Body as WallBody;
use crate::roof_plan::RoofPlan;
use crate::stair_plan::StairPlan;
use crate::wall_lines::Slab;
use crate::window_plan::WindowPlan;

/// Between the two strokes of a break, in mm of the building.
const BREAK: f64 = 80.0;
/// So far before the wall the arrow of a sliding leaf lies.
const IN_ROOM: f64 = 120.0;

/// A length as it stands on the sheet.
pub(crate) fn length(value: f64, german: bool) -> String {
    let text = num(value, 1, german);
    let whole = text.strip_suffix(",0").or(text.strip_suffix(".0"));
    whole.map(str::to_owned).unwrap_or(text)
}

/// The language of the words on a plan.
pub(crate) fn language_of(german: bool) -> Language {
    if german {
        Language::German
    } else {
        Language::English
    }
}

/// The size of an opening, and the height of the sill of a window. That of a window down to the floor is left out for a
/// permit.
pub(super) fn size_of(
    opening: &Opening,
    figures: Figures,
    german: bool,
    for_permit: bool,
) -> Vec<String> {
    let num = |value: f64| figures.length(value, language_of(german));
    let mut lines = vec![format!("{} / {}", num(opening.width), num(opening.height))];
    if opening.kind == OpeningKind::Window && !for_permit || opening.sill > 0.5 {
        let word = if german { "BRH" } else { "sill" };
        lines.push(format!("{word} {}", num(opening.sill)));
    }
    lines
}

/// A window in a roof or in the front of a dormer.
pub(super) struct HighWindow {
    /// Seen from above, its lower or outer edge first.
    pub(super) ring: [DVec2; 4],
    /// The height of its lower and of its upper edge.
    pub(super) reach: (f64, f64),
    pub(super) size: [f64; 2],
    /// What the text beside it is called.
    pub(super) key: String,
}

impl HighWindow {
    pub(super) fn middle(&self) -> DVec2 {
        self.ring.iter().sum::<DVec2>() / 4.0
    }

    pub(super) fn half_way(&self) -> f64 {
        f64::midpoint(self.reach.0, self.reach.1)
    }

    /// All windows of a roof and its dormers.
    pub(super) fn of(plan: &RoofPlan) -> Vec<Self> {
        let Ok(whole) = plan.whole() else {
            return Vec::new();
        };
        let windows = plan.openings.iter();
        let windows = windows.filter(|own| own.kind == InRoof::Window);
        let windows = windows.filter_map(|own| {
            let corners = own.corners(&whole)?;
            Some(Self {
                ring: corners.map(|at| at.truncate()),
                reach: (corners[0].z, corners[2].z),
                size: [own.width, own.length],
                key: format!("roof-window-{}", own.id),
            })
        });
        let dormers = plan.placed(&whole).filter_map(|dormer| {
            let (corners, size) = dormer.window_place()?;
            Some(Self {
                ring: corners.map(|at| at.truncate()),
                reach: (corners[0].z, corners[0].z + size[1]),
                size,
                key: format!("dormer-{}", dormer.plan.id),
            })
        });
        windows.chain(dormers).collect()
    }
}

/// What is left of a line outside of these walls.
pub(super) fn outside(from: DVec2, to: DVec2, slabs: &[Slab]) -> Vec<(DVec2, DVec2)> {
    let way = to - from;
    let covered = slabs.iter().filter_map(|slab| slab.stretch_of(from, way));
    let mut covered: Vec<(f64, f64)> = covered.collect();
    covered.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut left = Vec::new();
    let mut at = 0.0;
    for (enters, leaves) in covered.into_iter().chain([(1.0, 1.0)]) {
        let enters = enters.min(1.0);
        if enters > at + 1e-6 {
            left.push((from + way * at, from + way * enters));
        }
        at = at.max(leaves);
    }
    left
}

/// What is drawn instead of the parts of walls and roofs.
#[derive(Default)]
pub(super) struct ClosedPlan {
    /// The walls where they are cut.
    pub(super) cut: Areas,
    /// Those that end below the cut, and those that begin over it.
    pub(super) below: Areas,
    over: Areas,
    /// The two faces of a wall under each window that is cut.
    sills: Vec<[DVec2; 2]>,
    /// The roofs over it, from above.
    pub(super) roof: Areas,
}

impl ClosedPlan {
    pub(super) fn add(&mut self, body: &WallBody<'_>, height: f64) {
        self.cut = self.cut.with(&body.cut_at(height));
        self.below = self.below.with(&body.below(height));
        self.over = self.over.with(&body.over(height));
        self.sills.extend(body.sills(height));
    }

    pub(super) fn draw(&self, signs: &mut Signs) {
        let round = |ring: Vec<DVec2>| {
            let first = ring.first().copied();
            ring.into_iter().chain(first)
        };
        // Where one of them ends at another, that is drawn already.
        for ring in self.below.without(&self.cut).rings() {
            signs.line(DrawnKind::Edge, round(ring));
        }
        for face in &self.sills {
            signs.line(DrawnKind::Edge, *face);
        }
        let over = self.over.without(&self.cut).rings().into_iter();
        let roof = self.roof.rings().into_iter().filter_map(without_spikes);
        for ring in over.chain(roof) {
            signs.line(DrawnKind::Dashed { width: 0.0 }, round(ring));
        }
    }
}

/// Everything that is drawn over the cut parts.
pub(super) struct Signs {
    /// The height of the cut.
    pub(super) level: f64,
    pub(super) german: bool,
    pub(super) figures: Figures,
    pub(super) drawn: Vec<Drawn>,
    pub(super) notes: Vec<Note>,
    /// Which of the texts belongs to a stair, and the way over that stair.
    pub(super) stairs: Vec<(usize, Vec<DVec2>)>,
    /// The outlines of what the texts belong to, in the world.
    pub(super) bodies: Vec<Vec<DVec3>>,
    /// Where dimension lines better do not run: the swing of doors and the stairs, on the sheet.
    pub(super) busy: Vec<(DVec2, DVec2)>,
}

impl Signs {
    pub(super) fn line(&mut self, kind: DrawnKind, points: impl IntoIterator<Item = DVec2>) {
        let points = points.into_iter().map(|at| at.extend(self.level));
        self.drawn.push(Drawn {
            kind,
            points: points.collect(),
        });
    }

    fn keep_off(&mut self, lie: Lie, points: impl Iterator<Item = DVec2>) {
        let (low, high) = points.fold((DVec2::MAX, DVec2::MIN), |(low, high), at| {
            let at = lie.flat(at);
            (low.min(at), high.max(at))
        });
        self.busy.push((low, high));
    }

    /// Something that texts belong to. Returns its place among the others.
    pub(super) fn body(&mut self, corners: impl IntoIterator<Item = DVec2>) -> usize {
        let corners = corners.into_iter().map(|at| at.extend(self.level));
        self.bodies.push(corners.collect());
        self.bodies.len() - 1
    }

    pub(super) fn place(&self, at: DVec2, out: DVec2) -> (DVec3, DVec3) {
        (at.extend(self.level), out.extend(0.0))
    }

    /// The edge of a hole in the floor where no wall stands on it. If one looks through it, it has a key: then there is a
    /// cross in it, and its size in the direction across the sheet and up the sheet.
    pub(super) fn hole(
        &mut self,
        lie: Lie,
        slabs: &[Slab],
        corners: [DVec2; 4],
        key: Option<String>,
    ) {
        let [a, b, c, d] = corners;
        let sides = [(a, b), (b, c), (c, d), (d, a)];
        let mut draw = |kind: DrawnKind, (from, to): (DVec2, DVec2)| {
            for (from, to) in outside(lie.flat(from), lie.flat(to), slabs) {
                self.line(kind, [from, to].map(|at| lie.world(at)));
            }
        };
        for side in sides {
            draw(DrawnKind::Edge, side);
        }
        let Some(key) = key else { return };
        for way in [(a, c), (b, d)] {
            draw(DrawnKind::Thin, way);
        }
        self.keep_off(lie, corners.into_iter());
        // As it lies on the sheet: two sides run across it and two up it.
        let run = |(from, to): (DVec2, DVec2)| (lie.flat(to) - lie.flat(from)).abs();
        let first = run((a, b));
        let (level, upright) = if first.x >= first.y {
            ([(a, b), (c, d)], [(b, c), (d, a)])
        } else {
            ([(b, c), (d, a)], [(a, b), (c, d)])
        };
        let long = |[(from, to), _]: [(DVec2, DVec2); 2]| from.distance(to);
        let size = [long(level), long(upright)];
        // By the upper side or the left one first, whichever is longer. Inside between the arms of the cross, where most
        // room is, else outside.
        let middle = a.midpoint(c);
        let of = |(from, to): (DVec2, DVec2)| from.midpoint(to);
        let mut level = level.map(of);
        level.sort_by(|one, other| lie.flat(*other).y.total_cmp(&lie.flat(*one).y));
        let mut upright = upright.map(of);
        upright.sort_by(|one, other| lie.flat(*one).x.total_cmp(&lie.flat(*other).x));
        let order = if size[0] >= size[1] - 0.5 {
            [level, upright]
        } else {
            [upright, level]
        };
        let mut places = Vec::new();
        for inwards in [1.0, -1.0] {
            for at in order.into_iter().flatten() {
                places.push(self.place(at, (middle - at).normalize_or_zero() * inwards));
            }
        }
        let body = self.body(corners);
        let language = language_of(self.german);
        let [width, length] = size.map(|size| self.figures.length(size, language));
        self.notes.push(Note {
            key,
            lines: vec![format!("{width} × {length}")],
            places,
            of: Some(body),
            ..Note::default()
        });
    }

    /// The leaves of a door, open by a right angle into the inside, and the way they swing.
    pub(super) fn door(&mut self, lie: Lie, window: &WindowPlan) {
        let (Ok(output), Ok(place)) = (window.output(), window.spot.frame()) else {
            return;
        };
        let leaves: Vec<&frato_window::Member> = output
            .members
            .iter()
            .filter(|member| matches!(member.role, Role::Leaf | Role::Casement))
            .collect();
        for (index, leaf) in leaves.iter().enumerate() {
            let Body::Board { outline, thickness } = &leaf.body else {
                continue;
            };
            let corners = outline.outer().iter().flat_map(|corner| {
                [0.0, *thickness].map(|z| leaf.frame.point_to_world(corner.extend(z)))
            });
            let (low, high) = corners.fold((DVec3::MAX, DVec3::MIN), |(low, high), at| {
                (low.min(at), high.max(at))
            });
            let is_left = match leaves.len() {
                1 => window.unit.hinge == Hand::Left,
                _ => index == 0,
            };
            // X goes to the right of a person inside and Y out of the house.
            let (hinge, tip) = if is_left {
                (low.x, high.x)
            } else {
                (high.x, low.x)
            };
            let (width, depth) = (high.x - low.x, high.y - low.y);
            let side = (tip - hinge).signum();
            let world = |x: f64, y: f64| place.point_to_world(DVec3::new(x, y, 0.0)).truncate();
            let inner = low.y;
            let leaf = [
                world(hinge, inner),
                world(hinge, inner - width),
                world(hinge + side * depth, inner - width),
                world(hinge + side * depth, inner),
                world(hinge, inner),
            ];
            self.line(DrawnKind::Edge, leaf);
            let swing: Vec<DVec2> = (0..=24)
                .map(|step| {
                    let angle = FRAC_PI_2 * f64::from(step) / 24.0;
                    world(
                        hinge + side * width * angle.sin(),
                        inner - width * angle.cos(),
                    )
                })
                .collect();
            self.keep_off(lie, leaf.into_iter().chain(swing.iter().copied()));
            self.line(DrawnKind::Thin, swing);
        }
    }

    /// The arrow the way that a leaf slides, in the room before the wall.
    pub(super) fn sliding(&mut self, lie: Lie, window: &WindowPlan) {
        let (Ok(output), Ok(place)) = (window.output(), window.spot.frame()) else {
            return;
        };
        for symbol in &output.symbols {
            let Some(tail) = symbol.first() else { continue };
            // The one of the front, laid down on the floor.
            let flat = symbol.iter().map(|at| {
                let at = DVec3::new(at.x, at.z - tail.z - IN_ROOM, 0.0);
                place.point_to_world(at).truncate()
            });
            let flat: Vec<DVec2> = flat.collect();
            self.keep_off(lie, flat.iter().copied());
            self.line(DrawnKind::Thin, flat);
        }
    }

    /// The line of travel of a stair, its steps in words, and for one that goes on over the cut the break and
    /// the steps behind it.
    /// `level` is the height at which it is cut.
    pub(super) fn stair(
        &mut self,
        lie: Lie,
        (id, stair, output): (u64, &StairPlan, &StairOutput),
        (level, over): (f64, bool),
    ) {
        let steps = treads(output);
        let way = travel(stair, output, &steps);
        let half = stair.rules.width / 2.0 + stair.rules.string_thickness;
        let corners = steps.iter().flat_map(|step| step.outline.iter().copied());
        self.keep_off(lie, corners);
        if over {
            for step in steps.iter().filter(|step| step.is_over(level)) {
                let ring = step.outline.iter().chain(step.outline.first());
                self.line(DrawnKind::Dashed { width: 0.0 }, ring.copied());
            }
        }
        // The break lies where the way has the height of the cut.
        let over_cut = steps.iter().position(|step| step.is_over(level));
        let last_below =
            over_cut.and_then(|at| Some((steps.get(at.checked_sub(1)?)?, steps.get(at)?)));
        if let Some((below, above)) = last_below {
            let along = (above.middle - below.middle).normalize_or(DVec2::X);
            let middle = below.middle.midpoint(above.middle);
            let slant = DVec2::from_angle(0.45).rotate(along.perp());
            let reach = slant * (half + 60.0) / slant.dot(along.perp());
            for shift in [-0.5, 0.5] {
                let at = middle + along * BREAK * shift;
                self.line(DrawnKind::Thin, [at - reach, at + reach]);
            }
        }
        let measures = &output.measures;
        let num = |value: f64| self.figures.length(value, language_of(self.german));
        let words = format!(
            "{} × {} / {}",
            measures.rises,
            num(measures.rise),
            num(measures.going)
        );
        let mut places = Vec::new();
        for (from, to) in way.iter().zip(way.iter().skip(1)) {
            let out = (*to - *from).normalize_or(DVec2::X).perp();
            let middle = from.midpoint(*to);
            places.push(self.place(middle + out * half, out));
            places.push(self.place(middle - out * half, -out));
        }
        self.stairs.push((self.notes.len(), way.clone()));
        self.notes.push(Note {
            key: format!("stair-{id}"),
            lines: vec![words],
            places,
            ..Note::default()
        });
        self.line(DrawnKind::Way, way);
    }
}

/// A step of a stair in plan.
pub(crate) struct Step {
    pub middle: DVec2,
    pub outline: Vec<DVec2>,
    /// From its lower to its upper side.
    low: f64,
    height: f64,
}

impl Step {
    /// One that the cut meets is shown from above like those below it.
    fn is_over(&self, level: f64) -> bool {
        self.low >= level
    }
}

/// Whether one walks on a part of a stair.
pub(super) fn is_step(role: StairRole) -> bool {
    matches!(
        role,
        StairRole::Tread | StairRole::Exit | StairRole::Landing
    )
}

/// The steps and landings from the lowest up.
pub(crate) fn treads(output: &StairOutput) -> Vec<Step> {
    let steps = output.members.iter().filter(|member| is_step(member.role));
    let mut steps: Vec<Step> = steps
        .map(|member| {
            let (outline, top) = match &member.body {
                frato_stair::Body::Board { outline, thickness } => (outline.clone(), *thickness),
                frato_stair::Body::Timber {
                    length,
                    width,
                    height,
                    ..
                } => {
                    let corners = [(0.0, 0.0), (*length, 0.0), (*length, *width), (0.0, *width)];
                    (corners.map(|(x, y)| DVec2::new(x, y)).to_vec(), *height)
                }
            };
            let world = |z: f64| {
                let corners = outline.iter();
                corners.map(move |corner| member.frame.point_to_world(corner.extend(z)))
            };
            let heights = world(0.0).chain(world(top)).map(|at| at.z);
            let (low, height) = heights.fold((f64::MAX, f64::MIN), |(low, high), at| {
                (low.min(at), high.max(at))
            });
            let outline: Vec<DVec2> = world(0.0).map(DVec3::truncate).collect();
            let middle = outline.iter().sum::<DVec2>() / outline.len().max(1) as f64;
            Step {
                middle,
                outline,
                low,
                height,
            }
        })
        .collect();
    steps.sort_by(|a, b| a.height.total_cmp(&b.height));
    steps
}

/// The way up a stair with winding steps: its walking line, which runs through the middle and turns in quarter
/// circles.
fn winding_way(stair: &StairPlan, output: &StairOutput) -> Option<Vec<DVec2>> {
    let Form::Winding(winders) = stair.form else {
        return None;
    };
    let foot = output.flights.first()?;
    let (start, along) = (foot.origin().truncate(), foot.x().truncate());
    let end = output.exit.origin().truncate();
    let radius = stair.rules.width / 2.0;
    // To which side it turns.
    let aside = along.perp() * (end - start).dot(along.perp()).signum();
    let far = (end - start).dot(aside);
    let deep = (end - start).dot(along);
    let arc = |centre: DVec2, from: f64| {
        (0..=8).map(move |step| {
            let angle = from + FRAC_PI_2 * f64::from(step) / 8.0;
            centre + (along * angle.sin() - aside * angle.cos()) * radius
        })
    };
    // How far the first flight runs straight on.
    let first = if winders.half {
        let turns = PI * radius + (far - 2.0 * radius);
        (output.measures.run - turns + deep) / 2.0
    } else {
        deep - radius
    };
    let mut way = vec![start];
    let centre = start + along * first + aside * radius;
    way.extend(arc(centre, 0.0));
    if winders.half {
        way.extend(arc(centre + aside * (far - 2.0 * radius), FRAC_PI_2));
    }
    way.push(end);
    way.dedup_by(|a, b| a.distance(*b) < 1.0);
    Some(way)
}

/// The way up in plan: along the middle of straight flights and over the middle of a landing.
fn travel(stair: &StairPlan, output: &StairOutput, steps: &[Step]) -> Vec<DVec2> {
    if let Some(way) = winding_way(stair, output) {
        return way;
    }
    let mut way: Vec<DVec2> = Vec::new();
    way.extend(
        output
            .flights
            .first()
            .map(|flight| flight.origin().truncate()),
    );
    // The middle of a wide landing lies beside the flights; the way turns square there.
    let landing = output
        .members
        .iter()
        .filter(|member| member.role == StairRole::Landing)
        .count();
    if let ([first, second], 1..) = (output.flights.as_slice(), landing) {
        let (a, b) = (first.origin().truncate(), second.origin().truncate());
        let (up, on) = (first.x().truncate(), second.x().truncate());
        let turn = up.perp_dot(on);
        if turn.abs() > 0.1 {
            way.push(a + up * ((b - a).perp_dot(on) / turn));
        } else if up.dot(on) < 0.0 {
            // Over to the flight that comes back: along the middle of the landing.
            let board = steps.iter().min_by(|x, y| {
                let off = |step: &Step| step.middle.distance(b);
                let is_wide = |step: &Step| step.outline.len() < 3;
                is_wide(x).cmp(&is_wide(y)).then(off(x).total_cmp(&off(y)))
            });
            let deep = output
                .way
                .get(1)
                .map(|stretch| {
                    let places = stretch.walk.iter().map(|at| (at.truncate() - a).dot(up));
                    let ends = places.fold((f64::MAX, f64::MIN), |(low, high), at| {
                        (low.min(at), high.max(at))
                    });
                    f64::midpoint(ends.0, ends.1)
                })
                .or(board.map(|step| (step.middle - a).dot(up)));
            if let Some(deep) = deep {
                way.push(a + up * deep);
                way.push(b + up * (deep - (b - a).dot(up)));
            }
        }
    }
    way.push(output.exit.origin().truncate());
    // Points on a straight line are none.
    let mut plain: Vec<DVec2> = Vec::new();
    for at in way {
        if plain.last().is_some_and(|last| last.distance(at) < 1.0) {
            continue;
        }
        if let [.., before, last] = plain.as_slice() {
            let (a, b) = ((*last - *before).normalize(), (at - *last).normalize());
            if a.dot(b) > 1.0 - 1e-6 {
                plain.pop();
            }
        }
        plain.push(at);
    }
    plain
}
