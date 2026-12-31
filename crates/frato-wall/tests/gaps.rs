//! Whole rooms and walls without gaps: every layer goes round every corner, every edge of a sheet has wood behind it,
//! and no field is wider than the grid. The expected shapes come from the lines of the rooms alone.

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod cover;

use cover::{Piece, faults, moved_out, outline, places, rectangle, without};
use frato_geom::{DVec2, DVec3};
use frato_wall::{
    Backing, Bevel, CornerRules, Details, EdgeNote, Layer, LayerRole, LengthBy, Member, MemberRole,
    Opening, OpeningId, Panel, RunThrough, Side, TeeRules, Wall, WallId, WallOutput, WallSet,
    build,
};

const HEIGHT: f64 = 2500.0;

/// The lines of the inner faces, anticlockwise.
fn rooms() -> Vec<(&'static str, Vec<DVec2>)> {
    let around = |count: u32, radius: f64| {
        let corner = move |k: u32| {
            DVec2::from_angle(f64::from(k) * std::f64::consts::TAU / f64::from(count)) * radius
        };
        (0..count).map(corner).collect::<Vec<_>>()
    };
    let rounded = |points: Vec<DVec2>| points.into_iter().map(|p| (p * 10.0).round() / 10.0);
    let of = |points: &[(f64, f64)]| points.iter().copied().map(DVec2::from).collect::<Vec<_>>();
    // Corners of 60 and 75 degrees beside those of 120 and 105.
    let askew = |width: f64, side: f64, degrees: f64| {
        let up = DVec2::from_angle(degrees.to_radians()) * side;
        vec![DVec2::ZERO, DVec2::X * width, DVec2::X * width + up, up]
    };
    vec![
        (
            "rectangle",
            of(&[(0.0, 0.0), (6000.0, 0.0), (6000.0, 4000.0), (0.0, 4000.0)]),
        ),
        (
            "small",
            of(&[(0.0, 0.0), (1300.0, 0.0), (1300.0, 1100.0), (0.0, 1100.0)]),
        ),
        (
            "L",
            of(&[
                (0.0, 0.0),
                (8000.0, 0.0),
                (8000.0, 4000.0),
                (5000.0, 4000.0),
                (5000.0, 7000.0),
                (0.0, 7000.0),
            ]),
        ),
        (
            "U",
            of(&[
                (0.0, 0.0),
                (9000.0, 0.0),
                (9000.0, 6000.0),
                (6000.0, 6000.0),
                (6000.0, 2500.0),
                (3000.0, 2500.0),
                (3000.0, 6000.0),
                (0.0, 6000.0),
            ]),
        ),
        ("60 degrees", askew(6000.0, 4000.0, 60.0)),
        ("75 degrees", askew(5000.0, 3900.0, 75.0)),
        ("hexagon", around(6, 3000.0)),
        ("rounded hexagon", rounded(around(6, 3000.0)).collect()),
        ("octagon", around(8, 3100.0)),
        // Two corners of 150 degrees, two of 120 and two of 90.
        (
            "gable end",
            of(&[
                (0.0, 0.0),
                (6000.0, 0.0),
                (6000.0, 3000.0),
                (4000.0, 4154.7),
                (0.0, 4154.7),
            ]),
        ),
        // Inner corners of 225 and of 300 degrees.
        (
            "bay",
            of(&[
                (0.0, 0.0),
                (2000.0, 0.0),
                (3200.0, -1200.0),
                (5200.0, -1200.0),
                (6400.0, 0.0),
                (8400.0, 0.0),
                (8400.0, 5000.0),
                (0.0, 5000.0),
            ]),
        ),
        (
            "wedge",
            of(&[
                (0.0, 0.0),
                (8000.0, 0.0),
                (8000.0, 6000.0),
                (5732.1, 6000.0),
                (4000.0, 3000.0),
                (2267.9, 6000.0),
                (0.0, 6000.0),
            ]),
        ),
        (
            "odd",
            of(&[
                (0.0, 0.0),
                (4321.7, 0.0),
                (5003.3, 2817.9),
                (1111.1, 4444.4),
            ]),
        ),
    ]
}

/// The build-ups that ship, one that has more on both sides, and one of studs alone.
fn build_ups() -> Vec<(&'static str, Vec<Layer>, Details)> {
    let sheet = |thickness| Layer::panel("", thickness, "OSB/3");
    let batten = |thickness, role| Layer::new("", thickness, "C24", role);
    let counter = || batten(40.0, LayerRole::BattensVertical);
    let backed = |base, reach, behind, by| Details {
        corner: Some(CornerRules {
            base,
            reach,
            ..CornerRules::default()
        }),
        inner_corner: Some(TeeRules {
            base: behind,
            reach: by,
            ..TeeRules::default()
        }),
        ..Details::default()
    };
    vec![
        ("studs", vec![Layer::framing(160.0)], Details::default()),
        (
            "outer",
            vec![sheet(15.0), Layer::framing(160.0), sheet(15.0), counter()],
            Details::default(),
        ),
        (
            "inner",
            vec![sheet(12.5), Layer::framing(100.0), sheet(12.5)],
            Details::default(),
        ),
        (
            "frame 160",
            vec![sheet(15.0), Layer::framing(160.0), sheet(15.0), counter()],
            backed(Backing::Flat, 40.0, Backing::Pair, 30.0),
        ),
        (
            "thick sheets",
            vec![sheet(18.0), Layer::framing(200.0), sheet(60.0), counter()],
            Details::default(),
        ),
        (
            "many layers",
            vec![
                sheet(12.5),
                batten(40.0, LayerRole::BattensHorizontal),
                sheet(15.0),
                Layer::framing(200.0),
                sheet(35.0),
                counter(),
                batten(30.0, LayerRole::BattensHorizontal),
            ],
            Details::default(),
        ),
    ]
}

/// The walls of a room with their bodies outside of it. With `turned` every second one is drawn from its other end.
fn walls(corners: &[DVec2], layers: &[Layer], details: &Details, turned: bool) -> Vec<Wall> {
    let nexts = corners.iter().zip(corners.iter().cycle().skip(1));
    let walls = (1..).zip(nexts).map(|(id, (from, to))| {
        let (from, to, side) = if turned && id % 2 == 0 {
            (*to, *from, Side::Left)
        } else {
            (*from, *to, Side::Right)
        };
        let mut wall = Wall::new(WallId(id), from, to, HEIGHT, side, layers.to_vec());
        wall.details = details.clone();
        wall
    });
    walls.collect()
}

/// The place in plan of a point `u` along a wall and `t` into it.
fn in_plan(wall: &Wall, u: f64, t: f64) -> DVec2 {
    let along = (wall.end - wall.start).normalize();
    let body = match wall.side {
        Side::Left => along.perp(),
        Side::Right => -along.perp(),
    };
    wall.start + along * u + body * t
}

/// What a part fills in plan: the box in the wall less what the bevels take.
fn plan_of(wall: &Wall, (low, high): (DVec3, DVec3), bevels: &[Bevel]) -> Piece {
    let whole = rectangle(low.truncate(), high.truncate());
    let far = 1.0e4;
    let left = bevels.iter().fold(vec![whole], |left, bevel| {
        let [near, end] = bevel.line;
        let way = (end - near).normalize() * far;
        let out = if bevel.at_start { -DVec2::X } else { DVec2::X } * far;
        let gone = vec![near - way, near + way, near + way + out, near - way + out];
        without(&left, &[outline(gone)])
    });
    let ring = left.into_iter().flatten().next().unwrap_or_default();
    outline(ring.iter().map(|p| in_plan(wall, p.x, p.y)).collect())
}

/// What lies at a height in each layer, seen from above.
struct Cut {
    parts: Vec<(usize, Option<MemberRole>, String, Piece)>,
}

impl Cut {
    fn new(set: &WallSet, out: &WallOutput, height: f64) -> Self {
        let wall = |id: WallId| set.walls.iter().find(|wall| wall.id == id).unwrap();
        let is_here = |low: DVec3, high: DVec3| low.z < height && height < high.z;
        let member = |m: &Member| {
            let piece = plan_of(wall(m.wall), (m.wall_min, m.wall_max), &m.bevels);
            (m.layer, Some(m.role), m.key.clone(), piece)
        };
        let panel = |p: &Panel| {
            let piece = plan_of(wall(p.wall), (p.wall_min, p.wall_max), &p.bevels);
            (p.layer, None, p.key.clone(), piece)
        };
        let members = out
            .members
            .iter()
            .filter(|m| is_here(m.wall_min, m.wall_max));
        let panels = out
            .panels
            .iter()
            .filter(|p| is_here(p.wall_min, p.wall_max));
        Self {
            parts: members.map(member).chain(panels.map(panel)).collect(),
        }
    }

    fn layer(&self, layer: usize) -> Vec<(String, Piece)> {
        let own = self.parts.iter().filter(|part| part.0 == layer);
        own.map(|(_, _, key, piece)| (key.clone(), piece.clone()))
            .collect()
    }
}

/// The edges of the sheets on the framing under which there is no wood 30 deep, at a height where nothing but studs
/// stands. `framing` is the layer and what it fills.
fn bare_edges(set: &WallSet, out: &WallOutput, (framing, ring): (usize, &[Piece])) -> Vec<String> {
    let height = HEIGHT / 2.0;
    let wood: Vec<Piece> = Cut::new(set, out, height)
        .layer(framing)
        .into_iter()
        .map(|p| p.1)
        .collect();
    let mut bare = Vec::new();
    for wall in &set.walls {
        let from: f64 = wall.layers.iter().take(framing).map(|l| l.thickness).sum();
        let to = from + wall.layers[framing].thickness;
        for panel in out.panels.iter().filter(|p| p.wall == wall.id) {
            // Just behind the face of the framing on which it lies.
            let (depth, face) = if panel.layer + 1 == framing {
                (from + 0.5, from)
            } else if panel.layer == framing + 1 {
                (to - 0.5, to)
            } else {
                continue;
            };
            let at = |start: bool| {
                let bevels = panel.bevels.iter().filter(|bevel| bevel.at_start == start);
                let mut places = bevels.map(|bevel| {
                    let [near, far] = bevel.line;
                    near.x + (far.x - near.x) * (face - near.y) / (far.y - near.y)
                });
                let square = if start {
                    panel.wall_min.x
                } else {
                    panel.wall_max.x
                };
                places.next().unwrap_or(square)
            };
            for (edge, inwards) in [(at(true), 1.0), (at(false), -1.0)] {
                let strip = |from: f64| {
                    let corners = [
                        (from, -0.2),
                        (from + 29.9, -0.2),
                        (from + 29.9, 0.2),
                        (from, 0.2),
                    ];
                    outline(
                        corners
                            .map(|(u, t)| in_plan(wall, edge + inwards * u, depth + t))
                            .to_vec(),
                    )
                };
                // At a corner it reaches beyond the framing, over what lies on the other wall.
                let mut from = 0.05;
                while from < 200.0 && !without(&[strip(from)], ring).is_empty() {
                    from += 0.1;
                }
                // Its very edge may stand out over the timber.
                let mut left = without(&[strip(from)], &wood);
                for further in 1..=10 {
                    if !left.is_empty() {
                        left = without(&[strip(from + f64::from(further))], &wood);
                    }
                }
                if !left.is_empty() {
                    bare.push(format!("{} at {edge:.1}: {:?}", panel.key, places(&left)));
                }
            }
        }
    }
    bare
}

/// The widest field between the middles of upright timbers of one layer of a wall at a height.
fn widest_field(out: &WallOutput, wall: WallId, layer: usize, height: f64) -> f64 {
    let own = out.members_of(wall).filter(|m| {
        let is_here = m.wall_min.z < height && height < m.wall_max.z;
        m.layer == layer && is_here && m.role.is_vertical()
    });
    // A stud at a slanting end is wider than the others; it holds the sheets with its square part as well.
    let mut middles: Vec<f64> = own
        .map(|m| match m.bevels.as_slice() {
            [bevel] if bevel.at_start => m.wall_max.x - 30.0,
            [_] => m.wall_min.x + 30.0,
            _ => f64::midpoint(m.wall_min.x, m.wall_max.x),
        })
        .collect();
    middles.sort_by(f64::total_cmp);
    let fields = middles.iter().zip(middles.iter().skip(1));
    fields.map(|(a, b)| b - a).fold(0.0, f64::max)
}

// A layer that lies from `a` to `b` behind the inner faces fills in plan what is between the lines of the room moved out
// by `a` and by `b`: one ring, whatever the corners, without a hole and with nothing in it twice. It is looked at where
// the layer is whole: the framing in its plates, sheets at three heights, level battens at the foot. Upright battens
// leave air between them and only must not leave their ring.
#[test]
fn every_layer_of_a_room_is_one_ring() {
    let mut count = 0;
    let mut found: Vec<String> = Vec::new();
    // Every room and every layers in each way, but not all three together.
    let ways = ["as drawn", "turned", "said"];
    for (first, (room, corners)) in rooms().into_iter().enumerate() {
        for (second, (name, layers, details)) in build_ups().into_iter().enumerate() {
            let way = ways[(first + second) % 3];
            let case = format!("{room}, {name}, {way}");
            let mut set = WallSet {
                walls: walls(&corners, &layers, &details, way == "turned"),
                ..WallSet::default()
            };
            if way == "said" {
                // Each wall runs through where the next one begins, also the last one at the first.
                let ids = 1..=set.walls.len() as u32;
                let next = |id: u32| WallId(id % set.walls.len() as u32 + 1);
                let said = ids.map(|id| RunThrough {
                    runs_through: next(id),
                    butts: WallId(id),
                });
                set.run_through = said.collect();
            }
            count += 1;
            let out = build(&set).unwrap_or_else(|error| panic!("{case}: {error}"));
            let mut depth = 0.0;
            for (index, layer) in layers.iter().enumerate() {
                let ring = |by: f64| moved_out(&corners, &vec![by; corners.len()]);
                let (inner, outer) = (ring(depth), ring(depth + layer.thickness));
                depth += layer.thickness;
                let ring = without(&[outline(outer)], &[outline(inner)]);
                let heights = match layer.role {
                    LayerRole::Framing => vec![30.0, 2410.0, 2470.0],
                    LayerRole::Panel => vec![30.0, 1250.0, 2470.0],
                    _ => vec![30.0],
                };
                for height in heights {
                    let own = Cut::new(&set, &out, height).layer(index);
                    let mut faults = faults(&own, &ring);
                    if layer.role == LayerRole::BattensVertical {
                        faults.retain(|fault| !fault.starts_with("gaps"));
                    }
                    let faults = faults.into_iter();
                    found.extend(faults.map(|f| format!("{case}: layer {index} at {height}: {f}")));
                }
                let is_upright =
                    matches!(layer.role, LayerRole::Framing | LayerRole::BattensVertical);
                for wall in set.walls.iter().filter(|_| is_upright) {
                    let widest = widest_field(&out, wall.id, index, HEIGHT / 2.0);
                    if widest > 625.01 {
                        found.push(format!(
                            "{case}: layer {index} of {:?}: field of {widest:.1}",
                            wall.id
                        ));
                    }
                }
            }
            let framing = layers
                .iter()
                .position(|l| l.role == LayerRole::Framing)
                .unwrap();
            let within: f64 = layers.iter().take(framing).map(|l| l.thickness).sum();
            let ring = [within, within + layers[framing].thickness];
            let [inner, outer] =
                ring.map(|by| outline(moved_out(&corners, &vec![by; corners.len()])));
            let ring = without(&[outer], &[inner]);
            let bare = bare_edges(&set, &out, (framing, &ring)).into_iter();
            found.extend(bare.map(|bare| format!("{case}: bare edge of {bare}")));
            // So there is nothing to be said about one, but in front of the soft boards of 60 of the other wall.
            let is_soft =
                |note: &&EdgeNote| matches!(note, EdgeNote::Overhang { by, .. } if *by > 59.0);
            let soft = out.edge_notes.iter().filter(is_soft).count();
            // At each corner of a rectangle one sheet does, of the wall that runs through.
            let is_right = match (room, name) {
                ("rectangle", "thick sheets") => soft == 4,
                (_, "thick sheets") => true,
                _ => soft == 0,
            };
            if !is_right {
                found.push(format!("{case}: {soft} sheets stand over soft boards"));
            }
            let notes = out.edge_notes.iter().filter(|note| !is_soft(note));
            found.extend(notes.map(|note| format!("{case}: {note:?}")));
        }
    }
    let shown: Vec<&String> = found.iter().take(40).collect();
    assert!(
        found.is_empty(),
        "{} faults in {count} rooms: {shown:#?}",
        found.len()
    );
    assert_eq!(count, 13 * 6);
}

// Walls of three build-ups around one room: what all layers together fill at the foot is one ring as well, between the
// line of the room and that of the outer faces.
#[test]
fn walls_of_several_kinds_close_a_room() {
    let kinds = build_ups();
    let kinds: Vec<&Vec<Layer>> = [1, 2, 4].iter().map(|kind| &kinds[*kind].1).collect();
    for (room, corners) in rooms() {
        for first in 0..kinds.len() {
            let mut walls = walls(&corners, &[], &Details::default(), false);
            for (index, wall) in walls.iter_mut().enumerate() {
                let layers = kinds[(first + index) % kinds.len()].iter().cloned();
                // Upright battens would leave air.
                wall.layers = layers
                    .filter(|l| l.role != LayerRole::BattensVertical)
                    .collect();
            }
            let set = WallSet {
                walls,
                ..WallSet::default()
            };
            let out = build(&set).unwrap_or_else(|error| panic!("{room} {first}: {error}"));
            let by: Vec<f64> = set.walls.iter().map(Wall::thickness).collect();
            let ring = without(
                &[outline(moved_out(&corners, &by))],
                &[outline(corners.clone())],
            );
            let parts = Cut::new(&set, &out, 30.0).parts.into_iter();
            let parts: Vec<(String, Piece)> = parts.map(|part| (part.2, part.3)).collect();
            assert_eq!(
                faults(&parts, &ring),
                Vec::<String>::new(),
                "{room} {first}"
            );
        }
    }
}

/// The joints of the sheets on both faces of the framing behind which no wood lies, seen square to the wall. Across a slot
/// narrower than `slot` a sheet needs nothing.
fn bare_joints(set: &WallSet, out: &WallOutput, layers: &[Layer], slot: f64) -> Vec<String> {
    let framing = layers
        .iter()
        .position(|l| l.role == LayerRole::Framing)
        .unwrap();
    let from: f64 = layers.iter().take(framing).map(|l| l.thickness).sum();
    let faces = [
        (framing.checked_sub(1), from),
        (Some(framing + 1), from + layers[framing].thickness),
    ];
    let mut bare = Vec::new();
    for (layer, face) in faces {
        let touches = |m: &&Member| {
            m.layer == framing && m.wall_min.y < face + 0.01 && m.wall_max.y > face - 0.01
        };
        let wood: Vec<Piece> = out
            .members
            .iter()
            .filter(touches)
            .map(|m| outline(m.shape.clone()))
            .collect();
        let wall = &set.walls[0];
        let along = (wall.end - wall.start).normalize().extend(0.0);
        let sheets = out.panels.iter().filter(|p| Some(p.layer) == layer);
        let sheets: Vec<(&Panel, Piece)> = sheets
            .map(|panel| {
                let ring = |ring: &[DVec2]| -> Vec<DVec2> {
                    let there = ring
                        .iter()
                        .map(|p| panel.frame.point_to_world(p.extend(0.0)));
                    there
                        .map(|p| DVec2::new((p - wall.start.extend(0.0)).dot(along), p.z))
                        .collect()
                };
                let outer = ring(panel.outline.outer());
                (panel, outline(outer))
            })
            .collect();
        // A sheet grown by a millimetre meets its neighbours in the joint between them.
        for (index, (one, sheet)) in sheets.iter().enumerate() {
            let around = moved_out(&sheet[0], &vec![1.0; sheet[0].len()]);
            for (other, there) in sheets.iter().skip(index + 1) {
                let apart = (one.wall_min - other.wall_max).max(other.wall_min - one.wall_max);
                if apart.x > 2.0 || apart.z > 2.0 {
                    continue;
                }
                let there = moved_out(&there[0], &vec![1.0; there[0].len()]);
                let joint = cover::within(&[outline(around.clone())], &[outline(there)]);
                let left = without(&joint, &wood);
                let long = places(&left)
                    .into_iter()
                    .filter(|[x0, y0, x1, y1]| x1 - x0 > slot || y1 - y0 > 20.0);
                let long: Vec<[f64; 4]> = long.collect();
                if !long.is_empty() {
                    let (one, other) = (&one.key, &other.key);
                    bare.push(format!("{one} and {other} over nothing at {long:?}"));
                }
            }
        }
    }
    bare
}

// No field of studs or battens is wider than the grid of 625, at the foot and under the plates, over and under openings,
// for lengths in steps of 10 through a whole field of the grid and for doors and windows in steps of 35; and every joint
// of sheets has wood behind it. In an opening itself there is no field.
#[test]
fn no_field_is_wider_than_the_grid_and_no_joint_is_bare() {
    let mut found: Vec<String> = Vec::new();
    let mut check = |case: String, wall: Wall, openings: Vec<Opening>| {
        let layers = wall.layers.clone();
        let set = WallSet {
            walls: vec![wall],
            openings,
            ..WallSet::default()
        };
        // Too near to an end there is no room for the timbers, and that is refused.
        let Ok(out) = build(&set) else { return };
        for (index, layer) in layers.iter().enumerate() {
            let heights = match layer.role {
                LayerRole::Framing => vec![61.0, 2379.0],
                LayerRole::BattensVertical => vec![1.0, 2499.0],
                _ => continue,
            };
            for height in heights {
                let is_open = |o: &Opening| o.sill < height && height < o.sill + o.height;
                let widest = widest_field(&out, WallId(1), index, height);
                if widest > 625.01 && !set.openings.iter().any(is_open) {
                    found.push(format!(
                        "{case}: field of {widest:.1} in layer {index} at {height}"
                    ));
                }
            }
        }
        let bare = bare_joints(&set, &out, &layers, 49.0).into_iter();
        found.extend(bare.map(|bare| format!("{case}: {bare}")));
    };
    let kinds = build_ups();
    let wall = |kind: usize, length: f64| {
        let layers = kinds[kind].1.clone();
        Wall::new(
            WallId(1),
            DVec2::ZERO,
            DVec2::X * length,
            HEIGHT,
            Side::Right,
            layers,
        )
    };
    for step in 0..=63 {
        let length = 1250.0 + 10.0 * f64::from(step);
        check(format!("length {length}"), wall(1, length), vec![]);
    }
    let id = OpeningId(1);
    for kind in [1, 2] {
        for step in 0..36 {
            let at = 200.0 + 35.0 * f64::from(step);
            for (name, opening) in [
                ("door", Opening::door(id, WallId(1), at, 885.0, 2005.0)),
                (
                    "wide door",
                    Opening::door(id, WallId(1), at, 1510.0, 2005.0),
                ),
                (
                    "window",
                    Opening::window(id, WallId(1), at, 1200.0, 1100.0, 900.0),
                ),
            ] {
                check(
                    format!("{name} at {at} in {}", kinds[kind].0),
                    wall(kind, 5000.0),
                    vec![opening],
                );
            }
        }
    }
    let shown: Vec<&String> = found.iter().take(30).collect();
    assert!(found.is_empty(), "{} faults: {shown:#?}", found.len());
}

// Gables under roofs of 15 to 60 degrees, from 3 to 14 m long, on a level foot, over a storey and on a level plate
// over it. The wall plates of 120 lie at both ends, the ridge purlin of 140 has its underside 188 below the rafters
// beside it, and these begin 168 above the plates. No sheet is narrower or lower than 100. Its joints have wood
// behind them, but for bays of up to 60 where a nogging would come into the sloping plates. The sheets of a layer
// are the wall: twice 120 by the height at the plates, 140 by that under the purlin, and between them two trapezes.
// Less than two tips of 10 by 100 at each end of a slope may be missing.
#[test]
fn no_sheet_under_a_gable_is_a_strip() {
    let mut found: Vec<String> = Vec::new();
    let sheet = |thickness| Layer::panel("", thickness, "OSB/3");
    let single = vec![sheet(15.0), Layer::framing(160.0), sheet(15.0)];
    let mut double = single.clone();
    double.insert(0, sheet(12.5));
    double.push(sheet(40.0));
    let lengths = || (0..=6).map(|step| 3000.0 + 1830.0 * f64::from(step));
    let pitches = (3..=12).map(|step| 5.0 * f64::from(step));
    let gables = pitches.flat_map(|pitch| lengths().map(move |length| (pitch, length)));
    // Seven lengths go through the three kinds, so each kind meets every pitch and, over three pitches, every length.
    for (index, (pitch, length)) in gables.enumerate() {
        let kinds = [
            (0.0, &single, false),
            (2600.0, &double, false),
            (2600.0, &single, true),
        ];
        {
            let (plate, layers, apart) = kinds[index % 3];
            let run = length / 2.0 - 70.0 - 120.0;
            let (low, high) = (
                plate + 168.0,
                plate + 168.0 + run * f64::tan(pitch.to_radians()),
            );
            let (first, last) = (length / 2.0 - 70.0, length / 2.0 + 70.0);
            let mut wall = Wall::new(
                WallId(1),
                DVec2::ZERO,
                DVec2::X * length,
                2600.0,
                Side::Right,
                layers.clone(),
            );
            wall.panels.length_by = LengthBy::Wall;
            wall.gable_apart = apart;
            let points = [
                (0.0, plate),
                (120.0, plate),
                (120.0, low),
                (first, high),
                (first, high - 188.0),
                (last, high - 188.0),
                (last, high),
                (length - 120.0, low),
                (length - 120.0, plate),
                (length, plate),
            ];
            wall.line = points.map(DVec2::from).to_vec();
            let area = 240.0 * plate + 140.0 * (high - 188.0) + run * (low + high);
            let set = WallSet {
                walls: vec![wall],
                ..WallSet::default()
            };
            let case = format!("{pitch} degrees, {length} long, over {plate}");
            let out = build(&set).unwrap_or_else(|error| panic!("{case}: {error}"));
            for sheet in &out.panels {
                let size = sheet.wall_max - sheet.wall_min;
                if size.x.min(size.z) < 99.99 {
                    found.push(format!(
                        "{case}: {} is {:.1} x {:.1}",
                        sheet.key, size.x, size.z
                    ));
                }
            }
            for (layer, _) in layers
                .iter()
                .enumerate()
                .filter(|(_, l)| l.role == LayerRole::Panel)
            {
                let sheets = out.panels.iter().filter(|p| p.layer == layer);
                let missing = area - sheets.map(|p| p.outline.area()).sum::<f64>();
                if !(-1.0..4000.0).contains(&missing) {
                    found.push(format!("{case}: {missing:.0} mm2 missing in layer {layer}"));
                }
            }
            let bare = bare_joints(&set, &out, layers, 60.0).into_iter();
            found.extend(bare.map(|bare| format!("{case}: {bare}")));
        }
    }
    let shown: Vec<&String> = found.iter().step_by(1 + found.len() / 40).collect();
    assert!(found.is_empty(), "{} faults: {shown:#?}", found.len());
}

// Counter battens of 60 in short walls, one flush at each end and at least 20 between two. In 540 the grid of 100 has
// 200, 300 and 400 and one that moves to 110, and 110 are left before the end: five fields of 480 / 5 = 96 do. In 575
// five of 515 / 5 = 103 stay below 105. A grid of 70 is closer than 60 + 20, so there the field of 110 is told. With
// 200 one that moves aside is enough.
#[test]
fn battens_without_room_beside_the_others_are_spread_evenly() {
    let cases: [(f64, f64, &[f64], Option<f64>); 4] = [
        (
            540.0,
            100.0,
            &[30.0, 126.0, 222.0, 318.0, 414.0, 510.0],
            None,
        ),
        (
            575.0,
            105.0,
            &[30.0, 133.0, 236.0, 339.0, 442.0, 545.0],
            None,
        ),
        (340.0, 70.0, &[30.0, 140.0, 210.0, 310.0], Some(110.0)),
        (660.0, 200.0, &[30.0, 200.0, 400.0, 550.0, 630.0], None),
    ];
    for (length, spacing, expected, wide) in cases {
        let layers = build_ups()[1].1.clone();
        let layer = layers
            .iter()
            .position(|own| own.role == LayerRole::BattensVertical);
        let mut wall = Wall::new(
            WallId(1),
            DVec2::ZERO,
            DVec2::X * length,
            HEIGHT,
            Side::Right,
            layers,
        );
        (wall.battens.width, wall.battens.vertical_spacing) = (60.0, spacing);
        let set = WallSet {
            walls: vec![wall],
            ..WallSet::default()
        };
        let out = build(&set).unwrap();
        let own = out.members.iter().filter(|m| Some(m.layer) == layer);
        let mut axes: Vec<f64> = own
            .map(|m| f64::midpoint(m.wall_min.x, m.wall_max.x))
            .collect();
        axes.sort_by(f64::total_cmp);
        let is_near = axes
            .iter()
            .zip(expected)
            .all(|(own, wanted)| (own - wanted).abs() < 0.01);
        assert!(
            is_near && axes.len() == expected.len(),
            "{length}: {axes:?}"
        );
        let said = out.edge_notes.iter().find_map(|note| match note {
            EdgeNote::WideField { width, .. } => Some(width.round()),
            _ => None,
        });
        assert_eq!(said, wide, "{length}");
    }
}
