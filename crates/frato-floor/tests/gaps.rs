//! Whole floors without gaps, whatever their outline and however the joists run: every layer of sheets covers the floor
//! exactly once, no joint of sheets between two joists lies in the air, no field is wider than the grid, a timber lies
//! along every edge that is not square to the joists, every nogging is held at both of its ends, and every joist lies on
//! its walls or is said to need a hanger.

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

#[path = "../../frato-wall/tests/cover/mod.rs"]
mod cover;

use cover::{Piece, faults, moved_out, outline, places, rectangle, within, without};
use frato_floor::{
    Battens, Division, End, Floor, FloorOutput, Girder, GirderPlace, JoistRules, Member, Note,
    Opening, OpeningKind, PieceJoint, Role, Section, SheetRules, Support, build,
};
use frato_geom::{DVec2, DVec3};
use frato_wall::{Layer, LayerRole};

const JOIST: f64 = 80.0;
const GRID: f64 = 625.0;

fn floor(corners: &[DVec2], along: DVec2) -> Floor {
    Floor {
        corners: corners.to_vec(),
        sides: (1..=corners.len() as u32).collect(),
        along,
        level: 2500.0,
        openings: Vec::new(),
        walls: Vec::new(),
        girders: Vec::new(),
        foot: 0.0,
        rules: JoistRules::default(),
        above: vec![
            Layer::panel("", 22.0, "OSB/3"),
            Layer::panel("", 18.0, "OSB/3"),
        ],
        below: vec![
            Layer::new("", 24.0, "C24", LayerRole::BattensHorizontal),
            Layer::panel("", 12.5, "Gipsfaser"),
        ],
        between: Vec::new(),
        sheets: SheetRules::default(),
        battens: Battens::default(),
        division: Division::default(),
    }
}

/// Anticlockwise, in millimetres.
fn outlines() -> Vec<(&'static str, Vec<DVec2>)> {
    let of = |points: &[(f64, f64)]| points.iter().copied().map(DVec2::from).collect::<Vec<_>>();
    let hexagon =
        (0..6).map(|k| DVec2::from_angle(f64::from(k) * std::f64::consts::FRAC_PI_3) * 3400.0);
    // A bay of sides 260 long, in steps of 7.5 degrees.
    let bay = (0..=24).map(|k| {
        let angle = (7.5 * f64::from(k)).to_radians();
        DVec2::new(3000.0, 3000.0) + DVec2::from_angle(angle) * 2000.0
    });
    let bay = [(0.0, 0.0), (6500.0, 0.0), (6500.0, 3000.0)]
        .into_iter()
        .map(DVec2::from)
        .chain(bay)
        .chain([DVec2::new(0.0, 3000.0)]);
    vec![
        (
            "rectangle",
            of(&[(0.0, 0.0), (8000.0, 0.0), (8000.0, 5000.0), (0.0, 5000.0)]),
        ),
        (
            "L",
            of(&[
                (0.0, 0.0),
                (9300.0, 0.0),
                (9300.0, 4100.0),
                (5200.0, 4100.0),
                (5200.0, 7000.0),
                (0.0, 7000.0),
            ]),
        ),
        (
            "U",
            of(&[
                (0.0, 0.0),
                (9000.0, 0.0),
                (9000.0, 6000.0),
                (6100.0, 6000.0),
                (6100.0, 2500.0),
                (2900.0, 2500.0),
                (2900.0, 6000.0),
                (0.0, 6000.0),
            ]),
        ),
        (
            "trapezoid",
            of(&[
                (0.0, 0.0),
                (8000.0, 0.0),
                (6500.0, 4500.0),
                (1200.0, 4500.0),
            ]),
        ),
        (
            "skew",
            of(&[
                (0.0, 0.0),
                (7000.0, 0.0),
                (9000.0, 4200.0),
                (2000.0, 4200.0),
            ]),
        ),
        (
            "one askew end",
            of(&[(0.0, 0.0), (6000.0, 0.0), (6000.0, 4000.0), (0.0, 5000.0)]),
        ),
        (
            "triangle",
            of(&[(0.0, 0.0), (7000.0, 0.0), (3500.0, 5500.0)]),
        ),
        ("hexagon", hexagon.collect()),
        // The slanting piece lies between two joists.
        (
            "short slant",
            of(&[
                (0.0, 0.0),
                (8000.0, 0.0),
                (8000.0, 4800.0),
                (4300.0, 4800.0),
                (3800.0, 4500.0),
                (0.0, 4500.0),
            ]),
        ),
        // The end leaves no room for two timbers side by side.
        (
            "narrow end",
            of(&[
                (0.0, 0.0),
                (6000.0, 0.0),
                (3550.0, 5000.0),
                (3450.0, 5000.0),
            ]),
        ),
        (
            "narrow side",
            of(&[
                (0.0, 0.0),
                (5000.0, 0.0),
                (5000.0, 100.0),
                (3000.0, 3564.0),
                (0.0, 3564.0),
            ]),
        ),
        // Three of 275 in one line.
        (
            "short and steep",
            of(&[
                (0.0, 0.0),
                (4000.0, 0.0),
                (4135.0, 240.0),
                (4270.0, 480.0),
                (4405.0, 720.0),
                (4405.0, 4000.0),
                (0.0, 4000.0),
            ]),
        ),
        ("bay", bay.collect()),
        // The askew side turns into the straight one by 15 degrees, into the floor.
        (
            "slight bend",
            of(&[
                (-160.0, -160.0),
                (8160.0, -160.0),
                (8160.0, 3500.0),
                (4888.0, 3500.0),
                (4500.0, 4949.0),
                (4500.0, 7160.0),
                (-160.0, 7160.0),
            ]),
        ),
        // Two parts that hang together at a neck 120 wide.
        (
            "hourglass",
            of(&[
                (0.0, 0.0),
                (4000.0, 0.0),
                (2060.0, 2500.0),
                (4000.0, 5000.0),
                (0.0, 5000.0),
                (1940.0, 2500.0),
            ]),
        ),
    ]
}

/// What is found in each of these, all at the same time.
fn in_threads<T: Send, F: Send>(all: Vec<T>, find: impl Fn(T) -> Vec<F> + Sync) -> Vec<F> {
    std::thread::scope(|scope| {
        let find = &find;
        let threads: Vec<_> = all
            .into_iter()
            .map(|own| scope.spawn(move || find(own)))
            .collect();
        let found = threads.into_iter().flat_map(|own| own.join().unwrap());
        found.collect()
    })
}

/// Seen from above with the joists along `y`.
struct Plan {
    along: DVec2,
}

impl Plan {
    fn point(&self, p: DVec2) -> DVec2 {
        DVec2::new(p.dot(-self.along.perp()), p.dot(self.along))
    }

    fn ring(&self, ring: impl Iterator<Item = DVec2>) -> Piece {
        outline(ring.map(|p| self.point(p)).collect())
    }

    /// What a timber fills, less what is cut from its ends.
    fn timber(&self, member: &Member) -> Piece {
        let whole = rectangle(DVec2::ZERO, DVec2::new(member.length, member.section.width));
        let left = member.cuts.iter().fold(vec![whole], |left, cut| {
            let (point, normal) = (cut.point.truncate(), cut.normal.truncate());
            let (way, out) = (
                normal.perp().normalize() * 1.0e4,
                normal.normalize() * 1.0e4,
            );
            let gone = [
                point - way,
                point + way,
                point + way + out,
                point - way + out,
            ];
            without(&left, &[outline(gone.to_vec())])
        });
        let ring = left.into_iter().flatten().next().unwrap_or_default();
        self.ring(
            ring.iter()
                .map(|p| member.frame.point_to_world(p.extend(0.0)).truncate()),
        )
    }

    fn sheets(&self, output: &FloorOutput) -> Vec<((bool, usize), String, Piece)> {
        let sheets = output.panels.iter().map(|panel| {
            let world = |p: &DVec2| {
                panel
                    .frame
                    .point_to_world(DVec3::new(p.x, p.y, 0.0))
                    .truncate()
            };
            let outer = self.ring(panel.outline.outer().iter().map(world));
            let holes = panel.outline.holes().iter().map(|hole| {
                let mut hole = self.ring(hole.iter().map(world)).remove(0);
                hole.reverse();
                hole
            });
            let piece = outer.into_iter().chain(holes).collect();
            (
                (panel.layer.is_below, panel.layer.index),
                panel.key.clone(),
                piece,
            )
        });
        sheets.collect()
    }
}

/// The joints that run with the joists and have none under them. Between a girder and the edge no joist is shorter than
/// 300 over its whole width, which is up to 420 in its middle. A joist with a corner of the floor in its width ends square
/// there, up to 60 before the edge.
fn bare_joints(sheets: &[(String, Piece)], wood: &[Piece], girders: &[Piece]) -> Vec<String> {
    let grown: Vec<Vec<DVec2>> = sheets
        .iter()
        .map(|sheet| moved_out(&sheet.1[0], &vec![1.0; sheet.1[0].len()]))
        .collect();
    let mut bare = Vec::new();
    for (index, one) in grown.iter().enumerate() {
        for (number, other) in grown.iter().enumerate().skip(index + 1) {
            let [a, b] = [one, other].map(|ring| places(&[outline(ring.clone())])[0]);
            if a[0] > b[2] || b[0] > a[2] || a[1] > b[3] || b[1] > a[3] {
                continue;
            }
            let joint = within(&[outline(one.clone())], &[outline(other.clone())]);
            let upright = joint.into_iter().filter(|piece| {
                let [x0, y0, x1, y1] = places(std::slice::from_ref(piece))[0];
                y1 - y0 > 20.0 && x1 - x0 < 5.0
            });
            let left = without(&upright.collect::<Vec<_>>(), wood);
            // What only meets the next row, or the strip beside the middle of a joint that lies at an edge.
            let long: Vec<[f64; 4]> = places(&left)
                .into_iter()
                .filter(|[x0, y0, _, y1]| {
                    let is_beside = places(girders).into_iter().any(|own| {
                        let is_over = own[0] - 1.0 < *x0 && *x0 < own[2] + 1.0;
                        let far = if *y0 > own[1] {
                            y1 - own[3]
                        } else {
                            own[1] - y0
                        };
                        is_over && far < 420.0
                    });
                    y1 - y0 > 60.0 && !is_beside
                })
                .collect();
            if !long.is_empty() {
                bare.push(format!(
                    "{} and {} over nothing at {long:?}",
                    sheets[index].0, sheets[number].0
                ));
            }
        }
    }
    bare
}

/// Where a line across the joists runs in a piece.
fn crossing(piece: &Piece, y: f64) -> Vec<[f64; 2]> {
    let sides = piece
        .iter()
        .flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1)));
    let sides = sides.filter(|(a, b)| (a.y > y) != (b.y > y));
    let mut xs: Vec<f64> = sides
        .map(|(a, b)| a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y))
        .collect();
    xs.sort_by(f64::total_cmp);
    let (pairs, _) = xs.as_chunks::<2>();
    pairs.to_vec()
}

/// The clear fields between timbers that are wider than the grid leaves, for so long that a joist could lie there:
/// the shortest one is 300 long.
fn wide_fields(floor: &Piece, holes: &[Piece], wood: &[Piece]) -> Vec<String> {
    let ys = floor[0].iter().map(|p| p.y);
    let (low, high) = ys.fold((f64::MAX, f64::MIN), |(low, high), y| {
        (low.min(y), high.max(y))
    });
    let mut wide = Vec::new();
    let mut before: Vec<([f64; 2], u32)> = Vec::new();
    for step in 0..((high - low) / 50.0) as u32 {
        let y = low + 0.37 + 50.0 * f64::from(step);
        let mut taken: Vec<[f64; 2]> = wood
            .iter()
            .chain(holes)
            .flat_map(|piece| crossing(piece, y))
            .collect();
        taken.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut here = Vec::new();
        for [from, to] in crossing(floor, y) {
            let mut at = from;
            for [near, far] in taken.iter().copied().chain([[to, to]]) {
                if near.min(to) - at > GRID - JOIST + 1.5 {
                    here.push([at, near.min(to)]);
                }
                at = at.max(far);
            }
        }
        let run = |own: &[f64; 2]| {
            let last = before
                .iter()
                .find(|(other, _)| other[0] < own[1] && own[0] < other[1]);
            (*own, last.map_or(1, |last| last.1 + 1))
        };
        let runs: Vec<([f64; 2], u32)> = here.iter().map(run).collect();
        for (own, _) in runs.iter().filter(|(_, length)| *length == 8) {
            wide.push(format!(
                "{:.1} free from {:.1} up to {y:.0}",
                own[1] - own[0],
                own[0]
            ));
        }
        before = runs;
    }
    wide
}

/// Walls with studs as deep as this along all sides, whose outer faces are the edge of the floor.
fn walls_under(floor: &mut Floor, depth: f64) {
    let corners = floor.corners.clone();
    let nexts = corners.iter().zip(corners.iter().cycle().skip(1));
    let walls = nexts.zip(1..).map(|((from, to), id)| {
        let inner = (*to - *from).normalize().perp() * depth / 2.0;
        Support {
            id,
            from: *from + inner,
            to: *to + inner,
            width: depth,
            left: depth / 2.0,
            right: depth / 2.0,
            on_top: false,
        }
    });
    floor.walls = walls.collect();
}

/// How much of every joist lies on the walls at each of its ends, along it and in the mean of its width, with the
/// place of its middle across the joists.
fn bearings(floor: &Floor, output: &FloorOutput) -> Vec<(f64, f64)> {
    let plan = Plan {
        along: floor.along.normalize(),
    };
    let studs = floor.walls.iter().map(|wall| {
        let aside = (wall.to - wall.from).normalize().perp() * wall.width / 2.0;
        let ring = [
            wall.from - aside,
            wall.to - aside,
            wall.to + aside,
            wall.from + aside,
        ];
        plan.ring(ring.into_iter())
    });
    let studs: Vec<Piece> = studs.collect();
    let first = floor.corners.iter().map(|c| plan.point(*c).x);
    let first = first.fold(f64::MAX, f64::min);
    let mut found = Vec::new();
    for member in &output.members {
        // Not those along askew edges.
        let runs_along = member.frame.x().truncate().dot(plan.along) > 0.999_999;
        if !runs_along || !matches!(member.role, Role::Joist | Role::Edge | Role::OnWall) {
            continue;
        }
        let width = member.section.width;
        let own = plan.timber(member);
        let middle = member.frame.point_to_world(DVec3::Y * width / 2.0);
        let middle = plan.point(middle.truncate());
        for end in [End::Start, End::End] {
            // From where it has its whole width, and 400 square to the wall along an askew edge.
            let cuts = member.cuts.iter().filter(|cut| cut.end == end);
            let tip = cuts.map(|cut| {
                let slope = (cut.normal.y / cut.normal.x).abs();
                400.0 * slope.hypot(1.0) + width * slope
            });
            let reach = tip.fold(400.0, f64::max);
            let [from, to] = match end {
                End::Start => [-1.0, reach],
                End::End => [member.length - reach, member.length + 1.0],
            };
            let part = rectangle(
                DVec2::new(middle.x - width, middle.y + from),
                DVec2::new(middle.x + width, middle.y + to),
            );
            let on = within(&within(std::slice::from_ref(&own), &[part]), &studs);
            let united = cover::united(&on);
            found.push((
                middle.x - first,
                united.iter().map(cover::area).sum::<f64>() / width,
            ));
        }
    }
    found
}

/// The least bearing of the joists that nobody says need a hanger, and that of the others. What the note says is
/// right to the millimetre.
fn least_bearings(case: &str, floor: &Floor) -> (f64, f64) {
    let output = build(floor).unwrap_or_else(|error| panic!("{case}: {error}"));
    let said = output.notes.iter().find_map(|note| match note {
        Note::ShortBearings(short) => Some(short.clone()),
        _ => None,
    });
    let said = said.unwrap_or_default();
    let mut least = (f64::MAX, f64::MAX);
    for (at, on) in bearings(floor, &output) {
        // One in line with another has the same place.
        let own = said.iter().filter(|(place, _)| (place - at).abs() < 0.5);
        match own.map(|(_, value)| *value).reduce(f64::min) {
            Some(value) => {
                assert!(on > value - 1.0, "{case}: {on} at {at}, not {value}");
                least.1 = least.1.min(on);
            }
            None => least.0 = least.0.min(on),
        }
    }
    least
}

/// The ends of noggings that touch no other timber, though the floor goes on there.
fn loose_ends(
    plan: &Plan,
    floor: &Piece,
    output: &FloorOutput,
    wood: &[(String, Piece)],
) -> Vec<String> {
    let mut loose = Vec::new();
    let blocks = output.members.iter().filter(|m| m.role == Role::Block);
    for block in blocks {
        let axis = plan.point(block.frame.x().truncate());
        let own_shape = plan.timber(block);
        let others = wood.iter().filter(|(key, _)| *key != block.key);
        let others: Vec<Piece> = others.map(|(_, piece)| piece.clone()).collect();
        let ring = &own_shape[0];
        let edges = ring.iter().zip(ring.iter().cycle().skip(1));
        let ends = edges.filter_map(|(a, b)| {
            let out = -(*b - *a).normalize_or_zero().perp();
            // One beside it, as wide as a millimetre.
            let strip = outline(vec![*a, *a + out, *b + out, *b]);
            (out.dot(axis).abs() > 0.02).then(|| (out.dot(axis) > 0.0, a.distance(*b), strip))
        });
        let ends: Vec<(bool, f64, Piece)> = ends.collect();
        for is_far in [false, true] {
            let mut own = ends.iter().filter(|end| end.0 == is_far).peekable();
            // One that runs out in a point has none.
            if own.peek().is_none() {
                continue;
            }
            let is_held = own.any(|(_, length, strip)| {
                let strip = std::slice::from_ref(strip);
                let area = |pieces: &[Piece]| pieces.iter().map(cover::area).sum::<f64>();
                area(&within(strip, &others)) > 15.0
                    || area(&without(strip, std::slice::from_ref(floor))) > 0.9 * length
            });
            if !is_held {
                let place = places(std::slice::from_ref(&own_shape));
                loose.push(format!("{} is loose at an end, {place:?}", block.key));
            }
        }
    }
    loose
}

fn check(case: &str, floor: &Floor) -> Vec<String> {
    check_on(case, floor, &floor.corners)
}

/// The same for a floor that covers another outline than the one that was drawn.
fn check_on(case: &str, floor: &Floor, corners: &[DVec2]) -> Vec<String> {
    let output = build(floor).unwrap_or_else(|error| panic!("{case}: {error}"));
    check_parts(case, floor, corners, &output)
}

fn check_parts(case: &str, floor: &Floor, corners: &[DVec2], output: &FloorOutput) -> Vec<String> {
    let plan = Plan {
        along: floor.along.normalize(),
    };
    let whole = plan.ring(corners.iter().copied());
    let holes = floor.openings.iter().map(|opening| {
        let half = DVec2::new(opening.width, opening.length) / 2.0;
        let middle = plan.point(opening.middle);
        let clear = DVec2::splat(opening.clear);
        rectangle(middle - half - clear, middle + half + clear)
    });
    let holes: Vec<Piece> = holes.collect();
    let wanted = without(std::slice::from_ref(&whole), &holes);
    let mut found = Vec::new();
    let sheets = plan.sheets(output);
    for layer in [(false, 0), (false, 1), (true, 1)] {
        let own = sheets.iter().filter(|sheet| sheet.0 == layer);
        let own: Vec<(String, Piece)> = own
            .map(|sheet| (sheet.1.clone(), sheet.2.clone()))
            .collect();
        found.extend(
            faults(&own, &wanted)
                .into_iter()
                .map(|fault| format!("layer {layer:?}: {fault}")),
        );
    }
    let timbers = output
        .members
        .iter()
        .filter(|m| !matches!(m.role, Role::Batten | Role::CounterBatten));
    let timbers: Vec<(String, Piece)> = timbers.map(|m| (m.key.clone(), plan.timber(m))).collect();
    let wood: Vec<Piece> = timbers.iter().map(|timber| timber.1.clone()).collect();
    // No timber lies in another one, in an opening or beside the floor.
    let twice = faults(&timbers, &wanted)
        .into_iter()
        .filter(|fault| !fault.starts_with("gaps"));
    found.extend(twice);
    // Nor by a hair, which the kernel finds: at so many ends rounding makes less than this.
    let area = |pieces: &[Piece]| pieces.iter().map(cover::area).sum::<f64>();
    let shared = area(&wood) - area(&cover::united(&wood));
    if shared > 10.0 {
        found.push(format!("timbers share {shared:.1} mm²"));
    }
    let first: Vec<(String, Piece)> = sheets
        .iter()
        .filter(|s| s.0 == (false, 0))
        .map(|s| (s.1.clone(), s.2.clone()))
        .collect();
    let girders = output.members.iter().filter(|m| m.role == Role::Girder);
    let girders: Vec<Piece> = girders.map(|m| plan.timber(m)).collect();
    found.extend(bare_joints(&first, &wood, &girders));
    let short = output.members.iter().filter(|m| m.role == Role::Block);
    let short: Vec<&String> = short.map(|m| &m.key).collect();
    let long = timbers.iter().filter(|(key, _)| !short.contains(&key));
    let long: Vec<Piece> = long.map(|timber| timber.1.clone()).collect();
    found.extend(wide_fields(&whole, &holes, &long));
    found.extend(loose_ends(&plan, &whole, output, &timbers));
    // The strip along each side in which a timber has to lie.
    let corners = &whole[0];
    let nexts = corners.iter().zip(corners.iter().cycle().skip(1));
    let by = nexts.map(|(a, b)| {
        let is_level = (a.y - b.y).abs() < 0.01;
        match floor.rules.rim {
            Some(rim) if (a.x - b.x).abs() > 0.01 => 0.5 - rim,
            _ if is_level => 0.0,
            _ => 0.5 - JOIST,
        }
    });
    let behind = outline(moved_out(corners, &by.collect::<Vec<_>>()));
    // A little larger, so that no rounding joins what lies beside them.
    let grown = wood
        .iter()
        .map(|own| outline(moved_out(&own[0], &vec![0.05; own[0].len()])));
    let grown: Vec<Piece> = grown.collect();
    let bare = without(&without(std::slice::from_ref(&whole), &[behind]), &grown);
    let mut bare = without(&bare, &holes);
    // Between joists that are less than 100 apart, which is a little more beside a slanting timber, and in a tip the
    // sheet needs none.
    bare.retain(|piece| {
        let [x0, _, x1, _] = places(std::slice::from_ref(piece))[0];
        x1 - x0 >= 120.0 && cover::area(piece) > 100.0 * JOIST / 2.0
    });
    if !bare.is_empty() {
        found.push(format!("no timber along the edge at {:?}", places(&bare)));
    }
    found
        .into_iter()
        .map(|fault| format!("{case}: {fault}"))
        .collect()
}

#[test]
fn floors_have_no_gaps_whatever_their_outline() {
    let found = in_threads(outlines(), |(name, corners)| {
        let mut found = Vec::new();
        for degrees in [90.0, 0.0, 60.0, 107.0_f64] {
            for rules in ["usual", "rim", "double", "double edges", "ends"] {
                // Two rims of 60 fill its neck.
                if (name, rules) == ("hourglass", "rim") {
                    continue;
                }
                let mut floor = floor(&corners, DVec2::from_angle(degrees.to_radians()));
                match rules {
                    "rim" => floor.rules.rim = Some(60.0),
                    "double" => floor.rules.double.joists = true,
                    "double edges" => floor.rules.double.edges = true,
                    "ends" => floor.rules.blocking.ends = true,
                    _ => {}
                }
                found.extend(check(&format!("{name}, {degrees}, {rules}"), &floor));
            }
        }
        found
    });
    let shown: Vec<&String> = found.iter().take(60).collect();
    assert!(found.is_empty(), "{} faults: {shown:#?}", found.len());
}

// Openings and girders level with the joists that come up to an askew edge, from as near as they may be to where they
// leave the noggings alone.
#[test]
fn openings_and_girders_beside_askew_edges_leave_no_gaps() {
    let names = [
        "trapezoid",
        "skew",
        "one askew end",
        "triangle",
        "short slant",
        "bay",
    ];
    let mut outlines = outlines();
    outlines.retain(|own| names.contains(&own.0));
    let found = in_threads(outlines, |(name, corners)| {
        let mut found = Vec::new();
        let mut count = 0;
        for degrees in [90.0, 0.0, 60.0_f64] {
            let base = floor(&corners, DVec2::from_angle(degrees.to_radians()));
            let ring = Plan { along: base.along }.ring(corners.iter().copied());
            let sides = ring[0].iter().zip(ring[0].iter().cycle().skip(1));
            for (side, (from, to)) in sides.enumerate() {
                let way = *to - *from;
                if way.x.abs() < 400.0 || way.y.abs() < 20.0 {
                    continue;
                }
                for step in 0..STEPS {
                    let at = from.lerp(*to, 0.2 + 0.6 * f64::from(step) / f64::from(STEPS - 1));
                    let deep = 90.0 + 40.0 * f64::from(step % 6);
                    for kind in ["opening", "girder", "both"] {
                        let mut own = base.clone();
                        // The floor lies above a side that runs to the right.
                        put_beside(&mut own, kind, at, way, way.x.signum() * deep);
                        // Where there is no room for them the program says so.
                        let Ok(output) = build(&own) else { continue };
                        count += 1;
                        let case = format!("{name}, {degrees}, {kind} {step} at side {side}");
                        found.extend(check_parts(&case, &own, &corners, &output));
                    }
                }
            }
        }
        assert!(count >= 30, "{name}: only {count} floors");
        found
    });
    let shown: Vec<&String> = found.iter().take(60).collect();
    assert!(found.is_empty(), "{} faults: {shown:#?}", found.len());
}

// Joists in pieces over two walls inside, the second one askew. A field may be two joists wider, where one piece goes to the
// left and the next one to the right. Two pieces side by side lie together for the whole overlap, and none is longer
// than it may be unless the program says so.
#[test]
fn joists_in_pieces_leave_no_gaps_whatever_the_outline() {
    let found = in_threads(outlines(), |(name, corners)| {
        let mut found = Vec::new();
        for (step, degrees) in [90.0, 0.0, 60.0, 107.0_f64].into_iter().enumerate() {
            let mut floor = floor(&corners, DVec2::from_angle(degrees.to_radians()));
            let ring = Plan { along: floor.along }.ring(corners.iter().copied());
            let [x0, y0, x1, y1] = places(&[ring])[0];
            let world = |x: f64, y: f64| -floor.along.perp() * x + floor.along * y;
            for (id, share, skew) in [(101, 0.35, 0.0), (102, 0.7, 0.12 * step as f64)] {
                let y = y0 + (y1 - y0) * share;
                floor.walls.push(Support {
                    id,
                    from: world(x0 - 500.0, y),
                    to: world(x1 + 500.0, y + (x1 - x0) * skew),
                    width: 100.0,
                    left: 65.0,
                    right: 65.0,
                    on_top: false,
                });
            }
            floor.rules.split = true;
            for joint in [PieceJoint::Beside, PieceJoint::Splice] {
                floor.rules.joint = joint;
                let case = format!("{name}, {degrees}, {joint:?}");
                let output = build(&floor).unwrap_or_else(|error| panic!("{case}: {error}"));
                let faults = check_parts(&case, &floor, &corners, &output);
                // The ceiling ends at the walls.
                let faults = faults.into_iter();
                let faults = faults.filter(|fault| !fault.contains("layer (true"));
                found.extend(faults.filter(|fault| {
                    let free = fault.split_once(" free from");
                    let wide =
                        free.and_then(|(own, _)| own.rsplit(' ').next()?.parse::<f64>().ok());
                    wide.is_none_or(|wide| wide > GRID + JOIST + 1.5)
                }));
                found.extend(short_overlaps(&case, &output));
            }
        }
        found
    });
    let shown: Vec<&String> = found.iter().take(60).collect();
    assert!(found.is_empty(), "{} faults: {shown:#?}", found.len());
}

/// Two pieces of one joist that lie side by side for less than 300.
fn short_overlaps(case: &str, output: &FloorOutput) -> Vec<String> {
    let by_key = |key: &str| output.members.iter().find(|m| m.key == key);
    let short = output.members.iter().filter_map(|member| {
        let (base, number) = match member.key.split_once('+') {
            Some((base, number)) => (base, number.parse::<u32>().ok()?),
            None => (member.key.as_str(), 0),
        };
        let next = by_key(&format!("{base}+{}", number + 1))?;
        let from = member.frame.point_to_local(next.frame.origin());
        // In one line, or apart from each other.
        (from.y.abs() > 1.0 && from.x > member.length - 299.9 && from.x < member.length)
            .then(|| format!("{case}: {} and the next overlap too little", member.key))
    });
    short.collect()
}

/// How many places along each side.
const STEPS: u32 = 8;

/// Puts a girder level with the joists through the point of an edge that runs this way, but so far inside, or an opening
/// of 1000 x 1200 whose nearest corner is as far inside, or both.
fn put_beside(floor: &mut Floor, kind: &str, at: DVec2, way: DVec2, deep: f64) {
    let across = -floor.along.perp();
    let along = floor.along;
    let world = |x: f64, y: f64| across * x + along * y;
    if kind != "girder" {
        let slope = (500.0 * way.y / way.x).abs();
        floor.openings.push(Opening {
            id: 1,
            kind: OpeningKind::Other,
            middle: world(at.x, at.y + deep + deep.signum() * (slope + 600.0)),
            along,
            length: 1200.0,
            width: 1000.0,
            clear: 0.0,
        });
    }
    if kind != "opening" {
        let xs = floor.corners.iter().map(|corner| corner.dot(across));
        let (low, high) = xs.fold((f64::MAX, f64::MIN), |(low, high), x| {
            (low.min(x), high.max(x))
        });
        floor.girders.push(Girder {
            id: 1,
            from: world(low, at.y + deep),
            to: world(high, at.y + deep),
            section: Section {
                width: 80.0,
                height: 240.0,
            },
            place: GirderPlace::Flush,
            posts: None,
        });
    }
}

// Four sides of 3164 meet at a neck 120 wide. The timbers of two sides, 101 square to the neck, leave a little of it, and
// the one of the third side its corner, but then the fourth finds no room.
#[test]
fn a_side_without_room_for_its_timber_is_named() {
    let outlines = outlines();
    let of = |name: &str| {
        let own = outlines.iter().find(|own| own.0 == name).unwrap();
        let notes = build(&floor(&own.1, DVec2::Y)).unwrap().notes;
        notes.into_iter().find_map(|note| match note {
            Note::NarrowSides(sides) => {
                Some(sides.iter().map(|own| (own.0, own.1.round())).collect())
            }
            _ => None,
        })
    };
    let expected: Vec<(u32, f64)> = vec![(6, 3164.0)];
    assert_eq!(of("hourglass"), Some(expected));
    // The mitre of two timbers that meet before the end of 100 leaves both as long as their sides.
    assert_eq!(of("narrow end"), None);
}

// Joists that run at any angle, in steps of 5 degrees: hardly any of them ends square, and joints near the edges lie on
// short ones.
#[test]
fn joints_have_joists_under_them_at_any_angle() {
    let mut found = Vec::new();
    let outlines = outlines();
    for (name, corners) in outlines
        .iter()
        .filter(|own| ["rectangle", "trapezoid"].contains(&own.0))
    {
        for step in 0..36 {
            let degrees = 5.0 * f64::from(step);
            let mut floor = floor(corners, DVec2::from_angle(degrees.to_radians()));
            floor.rules.rim = (step % 2 == 1).then_some(80.0);
            found.extend(check(&format!("{name}, {degrees}"), &floor));
        }
    }
    let shown: Vec<&String> = found.iter().take(40).collect();
    assert!(found.is_empty(), "{} faults: {shown:#?}", found.len());
}

// Widths in steps of 10 through a whole field of the grid, so that the last joist comes as near to the edge joist as it
// can, and openings that take the place of joists in steps of 35.
#[test]
fn no_width_and_no_opening_makes_a_field_wider_than_the_grid() {
    let mut found = Vec::new();
    let rectangle = |width: f64| {
        let corners = [(0.0, 0.0), (width, 0.0), (width, 4000.0), (0.0, 4000.0)];
        floor(&corners.map(DVec2::from), DVec2::Y)
    };
    for step in 0..63 {
        let width = 5650.0 + 10.0 * f64::from(step);
        found.extend(check(&format!("{width} wide"), &rectangle(width)));
    }
    for step in 0..36 {
        let at = 1500.0 + 35.0 * f64::from(step);
        let mut floor = rectangle(6000.0);
        floor.openings.push(Opening {
            id: 1,
            kind: OpeningKind::Other,
            middle: DVec2::new(at, 2000.0),
            along: DVec2::Y,
            length: 2000.0,
            width: 1000.0,
            clear: 0.0,
        });
        found.extend(check(&format!("opening at {at}"), &floor));
    }
    let shown: Vec<&String> = found.iter().take(40).collect();
    assert!(found.is_empty(), "{} faults: {shown:#?}", found.len());
}

/// The corners with every side that is at most 5 off made straight: both of its ends go to the middle between them.
fn squared(corners: &[DVec2; 4], along: DVec2) -> Vec<DVec2> {
    let across = -along.perp();
    let mut own = corners.map(|c| DVec2::new(c.dot(across), c.dot(along)));
    for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
        let way = (own[b] - own[a]).abs();
        if way.y <= 5.0 {
            let middle = f64::midpoint(own[a].y, own[b].y);
            (own[a].y, own[b].y) = (middle, middle);
        }
        if way.x <= 5.0 {
            let middle = f64::midpoint(own[a].x, own[b].x);
            (own[a].x, own[b].x) = (middle, middle);
        }
    }
    own.map(|c| across * c.x + along * c.y).to_vec()
}

const SIZES: [(f64, f64); 3] = [(3100.0, 2400.0), (10_000.0, 4500.0), (4700.0, 6100.0)];

// A rectangle whose points were rounded is one: no edge timber, no nogging, and joists that end square on the whole
// wall. Were it askew it would get other timbers at every other angle.
#[test]
fn a_rectangle_with_rounded_points_stays_one() {
    let mut found = Vec::new();
    for (width, length) in SIZES {
        let corners = [(0.0, 0.0), (width, 0.0), (width, length), (0.0, length)];
        for degrees in (1..90).step_by(4) {
            let turn = DVec2::from_angle(f64::from(degrees).to_radians());
            let step = [1.0, 0.1, 0.001][degrees as usize % 3];
            for step in [step, 1.0] {
                let round = |c: (f64, f64)| (turn.rotate(DVec2::from(c)) / step).round() * step;
                let corners = corners.map(round);
                // As the program takes it, from the points.
                let along = (corners[3] - corners[0]).normalize();
                let mut floor = floor(&corners, along);
                let case = format!("{width} x {length}, {degrees}, {step}");
                found.extend(check_on(&case, &floor, &squared(&corners, along)));
                walls_under(&mut floor, 100.0);
                let output = build(&floor).unwrap();
                let odd = output.members.iter();
                let odd = odd.filter(|m| m.role == Role::Block || !m.cuts.is_empty());
                let odd: Vec<&String> = odd.map(|m| &m.key).collect();
                let (least, _) = least_bearings(&case, &floor);
                if !odd.is_empty() || !output.notes.is_empty() || least < 97.0 {
                    found.push(format!("{case}: {odd:?}, {:?}, {least}", output.notes));
                }
            }
        }
    }
    let shown: Vec<&String> = found.iter().take(40).collect();
    assert!(found.is_empty(), "{} faults: {shown:#?}", found.len());
}

// A side that joists end at, out of square by 0 to 50: up to 5 it is straight, then the joists are cut and noggings lie
// between them. The joists stay where they are and keep all of the wall. The same for a side beside the joists.
#[test]
fn a_floor_out_of_square_changes_only_at_the_limit() {
    let mut found = Vec::new();
    for (width, length) in SIZES {
        let mut counts = Vec::new();
        let offs = || (0..=8).chain([15, 30, 50]);
        for off in offs() {
            let off = f64::from(off);
            let corners = [
                (0.0, 0.0),
                (width, 0.0),
                (width, length + off),
                (0.0, length),
            ];
            let corners = corners.map(DVec2::from);
            let mut own = floor(&corners, DVec2::Y);
            let case = format!("{width} x {length}, end {off}");
            found.extend(check_on(&case, &own, &squared(&corners, DVec2::Y)));
            walls_under(&mut own, 100.0);
            let output = build(&own).unwrap();
            let blocks = output.members.iter();
            let blocks = blocks.filter(|m| m.role == Role::Block).count();
            let joists = output.members.iter();
            let joists = joists.filter(|m| matches!(m.role, Role::Joist | Role::Edge));
            counts.push((joists.count(), blocks));
            let (least, _) = least_bearings(&case, &own);
            if least < 97.0 || !output.notes.is_empty() {
                found.push(format!("{case}: {least} on the wall, {:?}", output.notes));
            }
            let beside = [
                (0.0, 0.0),
                (width, 0.0),
                (width + off, length),
                (0.0, length),
            ];
            let beside = beside.map(DVec2::from);
            let own = floor(&beside, DVec2::Y);
            let case = format!("{width} x {length}, beside {off}");
            found.extend(check_on(&case, &own, &squared(&beside, DVec2::Y)));
        }
        let joists = counts[0].0;
        let expected = offs().map(|off| (joists, if off > 5 { joists - 1 } else { 0 }));
        assert_eq!(counts, expected.collect::<Vec<_>>(), "{width} x {length}");
    }
    let shown: Vec<&String> = found.iter().take(40).collect();
    assert!(found.is_empty(), "{} faults: {shown:#?}", found.len());
}

// Studs of 100 and 160 whose outer faces are the edge of the floor. Where joists run through to the edge they keep the
// whole wall, also under a slanting cut. Beside a steep side they end at the timber along it, 80 wide, and what is
// left of studs of 100 is 20, along the joist 20 / sin of the angle.
#[test]
fn joists_lie_on_their_walls_or_need_a_hanger() {
    let mut least = (f64::MAX, f64::MAX);
    let mut count = 0;
    for (name, corners) in outlines() {
        for depth in [100.0, 160.0] {
            for step in 0..12 {
                let degrees = 15.0 * f64::from(step);
                let mut floor = floor(&corners, DVec2::from_angle(degrees.to_radians()));
                walls_under(&mut floor, depth);
                let case = format!("{name}, {degrees}, studs {depth}");
                let own = least_bearings(&case, &floor);
                least = (least.0.min(own.0), least.1.min(own.1));
                count += 1;
            }
        }
    }
    assert!(least.0 >= 39.5, "{least:?} in {count} floors");
}
