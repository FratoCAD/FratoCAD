//! Walls that meet at other angles than a square one, with values derived by hand.

use super::*;

/// Three walls around a room that is above them, all with the body below: along X, then turned by `turns` to
/// the left, one after the other. They are 4000, 3000 and 4000 long.
fn chain(turns: &[f64], layers: &[Layer]) -> Vec<Wall> {
    let mut walls = Vec::new();
    let (mut from, mut heading) = (DVec2::ZERO, 0.0_f64);
    let mut turns = turns.iter();
    for (id, length) in [4000.0, 3000.0, 4000.0].into_iter().enumerate() {
        let to = from + DVec2::from_angle(heading.to_radians()) * length;
        let id = WallId(u32::try_from(id).unwrap() + 1);
        let layers = layers.to_vec();
        walls.push(Wall::new(id, from, to, 2500.0, Side::Right, layers));
        from = to;
        match turns.next() {
            Some(turn) => heading += turn,
            None => break,
        }
    }
    walls
}

fn set(walls: Vec<Wall>) -> WallSet {
    WallSet {
        walls,
        ..WallSet::default()
    }
}

/// What a member or a sheet fills in plan: its place along the wall and across it, less its bevels.
fn plan_of(set: &WallSet, wall: WallId, lo: DVec3, hi: DVec3, bevels: &[Bevel]) -> Vec<DVec2> {
    let wall = set.walls.iter().find(|w| w.id == wall).unwrap();
    let geo = crate::place::WallGeo::new(wall).unwrap();
    let corners = [(lo.x, lo.y), (hi.x, lo.y), (hi.x, hi.y), (lo.x, hi.y)];
    let mut shape: Vec<DVec2> = corners.map(|(u, t)| DVec2::new(u, t)).to_vec();
    for bevel in bevels {
        let [near, far] = bevel.line;
        let way = (far - near).normalize();
        let out = if bevel.at_start {
            way.perp()
        } else {
            -way.perp()
        };
        shape = crate::edge::clip(&shape, near, out);
        // The plane in the world is the same one.
        for point in [near, far] {
            let there = geo.world(DVec3::new(point.x, point.y, 700.0));
            assert!(bevel.plane.signed_distance(there).abs() < 1e-6);
        }
        assert!(bevel.plane.normal().dot(geo.d) * if bevel.at_start { -1.0 } else { 1.0 } > 0.0);
    }
    let world = shape.iter().map(|p| geo.world(DVec3::new(p.x, p.y, 0.0)));
    let mut world: Vec<DVec2> = world.map(|p| p.truncate()).collect();
    if crate::edge::area(&world) < 0.0 {
        world.reverse();
    }
    world
}

type Part = (String, Vec<DVec2>, (f64, f64));

/// Key, plan and heights of every part.
fn parts(set: &WallSet, out: &WallOutput) -> Vec<Part> {
    let members = out.members.iter().map(|m| {
        let plan = plan_of(set, m.wall, m.wall_min, m.wall_max, &m.bevels);
        (m.key.clone(), plan, (m.wall_min.z, m.wall_max.z))
    });
    let sheets = out.panels.iter().map(|p| {
        let plan = plan_of(set, p.wall, p.wall_min, p.wall_max, &p.bevels);
        (p.key.clone(), plan, (p.wall_min.z, p.wall_max.z))
    });
    members.chain(sheets).collect()
}

fn assert_apart(case: &str, parts: &[Part]) {
    for (index, (key, plan, heights)) in parts.iter().enumerate() {
        for (other, there, at) in parts.iter().skip(index + 1) {
            let is_apart = heights.0 >= at.1 - 1e-6 || at.0 >= heights.1 - 1e-6;
            let common = common_area(plan, there);
            assert!(
                is_apart || common < 1e-3,
                "{case}: {key} and {other}, {common}"
            );
        }
    }
}

// A board 100 long and 10 high from depth 0 to 40, cut by a plane that is at 50 where it begins and at 130 where
// it ends. It leaves the board at a depth of 25: (50 + 100) / 2 * 25 + 100 * 15 = 3375, times 10.
#[test]
fn a_slanting_plane_can_leave_a_part_at_its_end() {
    let shape = [(0.0, 0.0), (100.0, 0.0), (100.0, 10.0), (0.0, 10.0)].map(DVec2::from);
    let bevel = Bevel {
        at_start: false,
        plane: frato_geom::Plane::new(DVec3::ZERO, DVec3::X).unwrap(),
        line: [DVec2::new(50.0, 0.0), DVec2::new(130.0, 40.0)],
    };
    let left = crate::oblique::volume(&shape, (0.0, 40.0), &[bevel]);
    assert!((left - 33_750.0).abs() < 1e-6, "{left}");
}

// A hexagon with sides of 3000 whose points are rounded to whole millimetres turns by 59.999 and 60.001 degrees in
// turn. All its corners are halved: every plate is 160 tan 30 longer than the inner face at both ends.
#[test]
fn a_hexagon_with_rounded_points_has_six_corners_alike() {
    let points = [
        (3000, 0),
        (1500, 2598),
        (-1500, 2598),
        (-3000, 0),
        (-1500, -2598),
        (1500, -2598),
    ];
    let points = points.map(|(x, y)| DVec2::new(f64::from(x), f64::from(y)));
    let walls = (0..6).map(|n| {
        let (from, to) = (points[n], points[(n + 1) % 6]);
        let id = WallId(u32::try_from(n).unwrap() + 1);
        Wall::new(
            id,
            from,
            to,
            2500.0,
            Side::Right,
            vec![Layer::framing(160.0)],
        )
    });
    let out = build(&set(walls.collect())).unwrap();
    let expected = 3000.0 + 2.0 * 160.0 * (std::f64::consts::PI / 6.0).tan();
    for wall in 1..=6 {
        let length = member(&out, &format!("w{wall}/l0/bottom-plate0")).length;
        assert!(
            (length - expected).abs() < 0.2,
            "wall {wall}: {length}, not {expected}"
        );
    }
}

// Two walls of 160 with a corner of 135 degrees in the room, which is a turn of 45. It is halved: with tan
// 22.5 = 0.414214 the outer faces are 160 * 0.414214 = 66.2742 longer than the inner ones. Plates: a blank
// of 4066.2742 that is cut to 4000 at the inner face; volume (4000 + 4066.2742) / 2 * 160 * 60. The last stud
// has its 60 at the inner face and 126.2742 at the outer one: (60 + 126.2742) / 2 * 160 * 2320. The next
// stud is where it always was, at 3750.
#[test]
fn a_corner_of_135_degrees_is_halved() {
    let more = 160.0 * (std::f64::consts::PI / 8.0).tan();
    assert!((more - 66.2742).abs() < 1e-4);
    let set = set(chain(&[45.0], &[Layer::framing(160.0)]));
    let out = build(&set).unwrap();
    for (wall, plate, stud, end) in [
        (1, [0.0, 4000.0 + more], [3940.0, 4000.0 + more], "end"),
        (2, [-more, 3000.0], [-more, 60.0], "start"),
    ] {
        for (row, (h0, h1)) in [
            ("bottom-plate0", (0.0, 60.0)),
            ("top-plate1", (2380.0, 2440.0)),
            ("top-plate2", (2440.0, 2500.0)),
        ] {
            let key = format!("w{wall}/l0/{row}");
            assert_extent(&out, &key, [plate[0], plate[1], h0, h1]);
            let plate = member(&out, &key);
            assert!(close(plate.length, plate.wall_max.x - plate.wall_min.x));
            let mean = plate.length - more / 2.0;
            assert!((plate.volume() - mean * 160.0 * 60.0).abs() < 1.0, "{key}");
        }
        let key = format!("w{wall}/l0/end-stud-{end}");
        assert_extent(&out, &key, [stud[0], stud[1], 60.0, 2380.0]);
        let stud = member(&out, &key);
        assert!(close(stud.section.width, 60.0 + more) && close(stud.section.height, 160.0));
        let expected = (60.0 + more / 2.0) * 160.0 * 2320.0;
        assert!((stud.volume() - expected).abs() < 1.0, "{key}");
        // 22.5 degrees between the cut and the plane square to the wall.
        let [bevel] = stud.bevels.as_slice() else {
            panic!("{key}: {:?}", stud.bevels);
        };
        let along = set.walls[wall - 1].end - set.walls[wall - 1].start;
        let cos = bevel.plane.normal().truncate().dot(along.normalize()).abs();
        assert!((cos - (std::f64::consts::PI / 8.0).cos()).abs() < 1e-9);
    }
    assert_extent(&out, "w1/l0/stud6", [3720.0, 3780.0, 60.0, 2380.0]);

    // If wall 2 is said to run through, it does. Its framing goes out to the outer face of wall 1: at its
    // own inner face (160 - 0) / sin 45 = 226.2742 beyond the corner, at the outer one 66.2742. Wall 1 ends at
    // the inner face of wall 2, at the corner itself inside and 160 before it outside. Its stud would
    // become 220 wide, so it stands before the tip and a timber of its own fills that.
    let mut said = set.clone();
    said.run_through.push(RunThrough {
        runs_through: W2,
        butts: W1,
    });
    let out = build(&said).unwrap();
    let inner = 160.0 * 2.0_f64.sqrt();
    assert_extent(&out, "w2/l0/bottom-plate0", [-inner, 3000.0, 0.0, 60.0]);
    assert_extent(&out, "w1/l0/bottom-plate0", [0.0, 4000.0, 0.0, 60.0]);
    assert_extent(&out, "w1/l0/end-stud-end", [3780.0, 3840.0, 60.0, 2380.0]);
    assert_extent(&out, "w1/l0/tip-end", [3840.0, 4000.0, 60.0, 2380.0]);
    let tip = member(&out, "w1/l0/tip-end").volume();
    assert!((tip - 160.0 * 160.0 / 2.0 * 2320.0).abs() < 1.0);

    // Rules of the corner. A halved one belongs to both walls: each gets a second stud 40 beside the first, and
    // no nailing base. Where wall 2 runs through, a flat one that reaches 30 into the room would lie from
    // -130 to 30, in the last stud from -66.2742 to -6.2742, so it lies against that, 60 deep.
    let with_rules = |mut set: WallSet, studs, gap| {
        let rules = CornerRules {
            studs,
            gap,
            base: Backing::Flat,
            reach: 30.0,
            ..CornerRules::default()
        };
        for wall in &mut set.walls {
            wall.details.corner = Some(rules);
        }
        build(&set).unwrap()
    };
    let out = with_rules(set.clone(), 2, 40.0);
    assert_extent(&out, "w1/l0/end-stud-end2", [3840.0, 3900.0, 60.0, 2380.0]);
    assert_extent(&out, "w2/l0/end-stud-start2", [100.0, 160.0, 60.0, 2380.0]);
    let out = with_rules(set, 1, 0.0);
    assert_eq!(count(&out, MemberRole::CornerStud), 0);
    let out = with_rules(said, 1, 0.0);
    let base = [60.0 - more, 220.0 - more, 60.0, 2380.0];
    assert_extent(&out, "w2/l0/corner-stud-start", base);
    let base = member(&out, "w2/l0/corner-stud-start");
    assert!(close(base.wall_max.y, 60.0));
}

/// Where the only bevel of a member cuts it: at the depth where its layer begins, and at that where it ends.
fn assert_cut(out: &WallOutput, key: &str, expected: [f64; 2]) {
    let bevels = &member(out, key).bevels;
    let [bevel] = bevels.as_slice() else {
        panic!("{key}: {bevels:?}");
    };
    let [near, far] = bevel.line.map(|point| point.x);
    let apart = (near - expected[0]).abs().max((far - expected[1]).abs());
    assert!(apart < 1e-3, "{key}: {near} and {far}");
}

// Wall 2 comes from the room at 45 degrees and ends at the inner face of wall 1 at (3000, 0). Its body lies on the
// side of the sharp angle, so for every millimetre of depth it is one longer: 2000 * root 2 where it begins and
// 160 more at the far side. That is at 3000 - 160 * root 2 = 2773.7258, and two studs stand flush behind it.
#[test]
fn a_wall_that_arrives_at_an_angle_is_cut_along_the_face() {
    let set = set(vec![
        framing_wall(W1, (0.0, 0.0), (6000.0, 0.0), Side::Right),
        framing_wall(W2, (5000.0, 2000.0), (3000.0, 0.0), Side::Right),
    ]);
    let out = build(&set).unwrap();
    let (length, side) = (2000.0 * 2.0_f64.sqrt(), 160.0 * 2.0_f64.sqrt());
    assert_cut(&out, "w2/l0/bottom-plate0", [length, length + 160.0]);
    assert_extent(
        &out,
        "w1/l0/junction-stud2-a",
        [2970.0 - side, 3030.0 - side, 60.0, 2380.0],
    );
    assert_extent(
        &out,
        "w1/l0/junction-stud2-b",
        [2970.0, 3030.0, 60.0, 2380.0],
    );
    assert_apart("tee", &parts(&set, &out));

    // With a gable rising 1 in 2 and a window. Only the first 120 of the 160
    // contain studs. At depth t the extra strip under the falling slope has
    // area 2500 t - t²/4, so its mean area is 2500 × 60 - 120²/12.
    let mut gable = set;
    let wall = &mut gable.walls[1];
    wall.framing.stud_depth = Some(120.0);
    wall.line = line(&[
        (0.0, 2500.0),
        (length / 2.0, 2500.0 + length / 4.0),
        (length, 2500.0),
    ]);
    let window = Opening::window(OpeningId(1), W2, 800.0, 1000.0, 1200.0, 800.0);
    gable.openings.push(window);
    let out = build(&gable).unwrap();
    let sums = out.sums_of(W2).unwrap();
    let net = length * 2500.0 + length * length / 8.0 - 1000.0 * 1200.0;
    let extra = 2500.0 * 60.0 - 120.0 * 120.0 / 12.0;
    assert!((sums.net_area - net).abs() < 0.01);
    assert!((sums.framing_volume.unwrap() - (net + extra) * 120.0).abs() < 1.0);
}

// Walls with other sheets inside, 10 and 30, and 20 outside. The framings meet framing to framing, so the plane of
// a layer goes from the corner of the lines where both begin to that where both end. A line at depth t of one
// wall meets that at depth s of the other (s - t * cos 45) / sin 45 beyond the corner: for wall 1 32.4264 from 10
// to 30 and 98.7006 from 170 to 190, for wall 2 -15.8579 and 50.4163.
#[test]
fn a_halved_corner_joins_framing_to_framing() {
    let layers = |inner| {
        let sheet = |thickness| Layer::panel("Sheet", thickness, "OSB");
        vec![sheet(inner), Layer::framing(160.0), sheet(20.0)]
    };
    let mut set = set(chain(&[45.0], &layers(10.0)));
    set.walls[1].layers = layers(30.0);
    let out = build(&set).unwrap();
    assert_cut(&out, "w1/l1/bottom-plate0", [4032.4264, 4098.7006]);
    assert_cut(&out, "w2/l1/bottom-plate0", [15.8579, -50.4163]);
    assert_apart("two build-ups", &parts(&set, &out));
}

// Wall 2 turns back over the body of wall 1 at 25 degrees and begins at the outer face of that: at depth t it is
// (160 + t * cos 25) / sin 25 away from the corner, 721.7 where it has its whole depth and its first stud. An
// element that ended at 320 would have no room for a stud, so the joint goes to the first free line of the grid.
#[test]
fn an_element_does_not_end_in_a_tip() {
    let mut set = set(chain(&[-155.0], &[Layer::framing(160.0)]));
    set.walls[1].joints = vec![WallJoint {
        id: 1,
        position: 320.0,
    }];
    let out = build(&set).unwrap();
    let (sin, cos) = 25.0_f64.to_radians().sin_cos();
    let first = 160.0 * (1.0 + cos) / sin;
    let stud = [first, first + 60.0, 60.0, 2380.0];
    assert_extent(&out, "w2/l0/end-stud-start", stud);
    let places: Vec<f64> = out.segments.iter().map(|segment| segment.to).collect();
    assert_eq!(places, [1250.0, 3000.0]);
    let moved = SegmentNote::NoRoom {
        wall: W2,
        joint: 1,
        from: 320.0,
        to: Some(1250.0),
    };
    assert_eq!(out.notes, [moved]);
}

// Nothing fills a place twice, whatever the angle and whoever runs through, and with layers that fill their
// place whole there is no gap: the walls together fill in plan what lies between the line of their inner
// faces and that of their outer ones. That line is longer at every corner by 2 * tan(turn / 2) for each
// millimetre of depth, so over a depth T it is T * (length + T * tan(turn / 2)); a corner where the bodies
// overlap counts negative. At a corner that is shared it is so in every layer: the second one, sheets or lying
// battens, goes from 12.5 to 52.5, which gives 40 * (length + (12.5 + 52.5) * tan(turn / 2)). A bay turns out
// by 45 degrees, goes along and turns back in.
#[test]
fn layers_meet_at_any_angle_without_a_gap() {
    let sheet = |thickness| Layer::panel("Sheet", thickness, "OSB");
    let batten = |thickness, role| Layer::new("Battens", thickness, "C24", role);
    let framing = Layer::framing(160.0);
    let whole = vec![
        sheet(12.5),
        sheet(40.0),
        framing.clone(),
        sheet(15.0),
        sheet(50.0),
    ];
    let open = vec![
        sheet(12.5),
        batten(40.0, LayerRole::BattensHorizontal),
        framing,
        sheet(15.0),
        batten(30.0, LayerRole::BattensVertical),
        sheet(20.0),
    ];
    let mut cases: Vec<Vec<f64>> = vec![vec![45.0, 45.0], vec![-45.0, 45.0], vec![-60.0, 90.0]];
    for turn in [
        0.2, 1.0, 4.9, 6.0, 10.0, 25.0, 45.0, 59.0, 61.0, 75.0, 90.0, 110.0, 135.0,
    ] {
        cases.extend([vec![turn], vec![-turn]]);
    }
    for (turns, said) in cases
        .iter()
        .flat_map(|turns| [(turns, false), (turns, true)])
    {
        for layers in [&whole, &open] {
            let case = format!("{turns:?} {said} {}", layers.len());
            let mut set = set(chain(turns, layers));
            for (one, other) in set.walls.iter().zip(set.walls.iter().skip(1)) {
                if said {
                    set.run_through.push(RunThrough {
                        runs_through: other.id,
                        butts: one.id,
                    });
                }
            }
            // The second wall comes in two elements then.
            if said && let Some(second) = set.walls.get_mut(1) {
                let position = 1250.0;
                second.joints.push(WallJoint { id: 1, position });
            }
            let out = build(&set).unwrap();
            assert_eq!(out.junctions.len(), turns.len(), "{case}");
            assert_eq!(out.segments.len(), if said { 2 } else { 0 }, "{case}");
            let parts = parts(&set, &out);
            assert_apart(&case, &parts);
            // Up to a turn of 60 degrees two walls share the corner, or up to 30 if somebody said which one runs
            // through. Then the plates of both reach equally far beyond it.
            let is_shared = |turn: &f64| turn.abs() <= if said { 30.0 } else { 60.0 };
            if let [turn] = turns.as_slice() {
                let first = member(&out, "w1/l2/bottom-plate0").wall_max.x - 4000.0;
                let second = -member(&out, "w2/l2/bottom-plate0").wall_min.x;
                assert_eq!((first - second).abs() < 1e-6, is_shared(turn), "{case}");
            }
            // What the lowest of these parts fill together.
            let filled = |own: &str| -> f64 {
                let own = parts.iter().filter(|(key, ..)| key.contains(own));
                let own: Vec<&Part> = own.collect();
                let foot = own.iter().map(|(_, _, heights)| heights.0);
                let foot = foot.fold(f64::MAX, f64::min) + 1e-6;
                let lowest = own.iter().filter(|(_, _, heights)| heights.0 < foot);
                lowest.map(|(_, plan, _)| crate::edge::area(plan)).sum()
            };
            let length: f64 = set.walls.iter().map(Wall::length).sum();
            let bend: f64 = turns.iter().map(|t| (t.to_radians() / 2.0).tan()).sum();
            // A layer whose end is askew by less than half a millimetre is sawn square where it is shortest, in both walls.
            let square = |layer: &Layer| -> f64 {
                let tangents = turns.iter().map(|t| (t.abs().to_radians() / 2.0).tan());
                let askew = tangents.map(|tangent| layer.thickness * tangent);
                let small = askew.filter(|askew| *askew < 0.5);
                small.map(|askew| layer.thickness * askew).sum()
            };
            let mut expected = Vec::new();
            if turns.iter().all(is_shared) {
                let all = 40.0 * (length + (12.5 + 52.5) * bend);
                expected.push(("/l1/", all - square(&layers[1])));
            }
            if layers == &whole {
                let less: f64 = layers.iter().map(square).sum();
                expected.push(("", 277.5 * (length + 277.5 * bend) - less));
            }
            for (own, expected) in expected {
                let filled = filled(own);
                let apart = (filled - expected).abs();
                assert!(apart < 1.0, "{case} {own}: {filled} not {expected}");
            }
        }
    }
}

// Framings of 200 and 160 that go on in each other with a bend of 2 degrees: both end in the plane that halves it, at depth
// t by t * tan 1 further or less far. Going round the corner instead, the outer lines would meet 1146 beyond it. With 0.05
// degrees they are one line: the ends stay square, and are 200 and 160 * tan 0.025 shorter where they would lie in each other.
#[test]
fn a_slight_bend_is_halved_and_a_slighter_one_is_a_line() {
    let cases = [
        (2.0, [4000.0, 4003.4910], [0.0, -2.7930], 1),
        (-2.0, [4000.0, 3996.5090], [0.0, 2.7930], 1),
        (0.05, [4000.0; 2], [0.0; 2], 0),
        (-0.05, [3999.9127; 2], [0.0698; 2], 0),
    ];
    for (turn, first, second, junctions) in cases {
        let mut set = set(chain(&[turn], &[Layer::framing(200.0)]));
        set.walls[1].layers = vec![Layer::framing(160.0)];
        let out = build(&set).unwrap();
        assert_eq!(out.junctions.len(), junctions, "{turn}");
        if junctions > 0 {
            assert_cut(&out, "w1/l0/bottom-plate0", first);
            assert_cut(&out, "w2/l0/bottom-plate0", second);
        } else {
            let end = member(&out, "w1/l0/bottom-plate0").wall_max.x;
            let start = member(&out, "w2/l0/bottom-plate0").wall_min.x;
            assert!((end - first[0]).abs() < 1e-3, "{turn}: {end}");
            assert!((start - second[0]).abs() < 1e-3, "{turn}: {start}");
        }
        assert_apart(&format!("{turn}"), &parts(&set, &out));
    }
}

// A partition of 100 comes from the room and ends exactly at the bend, 30 deep in the wall beyond it, or 120 before it. The
// two walls still end in the plane that halves the bend, at depth t by t * tan(turn / 2) further, whatever comes first in
// the list. Every line of the partition goes up to the wall in front of it.
#[test]
fn a_partition_that_ends_at_a_bend_leaves_it_closed() {
    let framing = |thickness: f64| vec![Layer::framing(thickness)];
    let bend = DVec2::new(4000.0, 0.0);
    let mut cases = Vec::new();
    for turn in [-4.9, -2.0, 0.0, 2.0, 4.9, 6.0, 20.0, 45.0] {
        // Nearer than 20 degrees to the second wall a partition would lie on it.
        let ways = [30.0, 60.0, 90.0, 120.0, 150.0];
        for way in ways.into_iter().filter(|way| way - turn > 25.0) {
            for thickness in [190.0, 331.5] {
                for side in [Side::Left, Side::Right] {
                    for end in [(0.0, 0.0), (50.0, -30.0), (-120.0, 0.0)] {
                        // From 5 degrees on the first two of three ends at one point make the corner, and that is told.
                        let orders = [[0, 1, 2], [1, 0, 2], [2, 0, 1]].into_iter();
                        let is_first = |order: &[usize; 3]| order[0] == 2;
                        for order in orders.filter(|o| turn < 5.0 || !is_first(o) || end.0 != 0.0) {
                            cases.push((turn, way, thickness, side, end, order));
                        }
                    }
                }
            }
        }
    }
    let mut faults = Vec::new();
    for case @ (turn, way, thickness, side, end, order) in cases {
        let along = DVec2::from_angle(f64::to_radians(way));
        let end = bend + DVec2::from(end);
        let mut walls = chain(&[turn], &framing(thickness));
        let start = end + along * 1500.0;
        walls.push(Wall::new(
            WallId(3),
            start,
            end,
            2500.0,
            side,
            framing(100.0),
        ));
        let set = set(order.map(|index| walls[index].clone()).to_vec());
        let out = build(&set).unwrap();

        // How far a plate reaches at a depth, at its end or its start.
        let reach = |key: &str, t: f64, at_start: bool| {
            let plate = member(&out, key);
            let bevels = plate.bevels.iter().filter(|b| b.at_start == at_start);
            let cuts = bevels.map(|b| {
                let [near, far] = b.line;
                near.x + (far.x - near.x) * (t - near.y) / (far.y - near.y)
            });
            if at_start {
                cuts.fold(plate.wall_min.x, f64::max)
            } else {
                cuts.fold(plate.wall_max.x, f64::min)
            }
        };
        let half = f64::to_radians(turn / 2.0).tan();
        for t in [0.0, thickness] {
            let one = reach("w1/l0/bottom-plate0", t, false) - 4000.0;
            let two = -reach("w2/l0/bottom-plate0", t, true);
            if (one - t * half).abs().max((two - t * half).abs()) > 1e-3 {
                faults.push(format!("{case:?}: {one} and {two} at {t}"));
            }
        }
        // What stands before the partition: the room ends at the base lines of the two walls.
        let second = DVec2::from_angle(f64::to_radians(turn)).perp();
        let body = if side == Side::Right {
            along.perp()
        } else {
            -along.perp()
        };
        // A layer is sawn in one plane. Over the bend itself it cannot lie on both sides: with feet a and b long on them a
        // b / (a + b) * sin(turn) stay open, on a slanting foot at most a quarter of its length. Everywhere else nothing.
        let foot = |heading: f64| 100.0 / f64::to_radians(way - heading).sin();
        let at_bend = (bend - end).dot(body);
        let most = if at_bend > 1e-6 && at_bend < 100.0 - 1e-6 {
            foot(0.0).max(foot(turn)) / 4.0 * f64::to_radians(turn).sin().abs()
        } else {
            0.0
        };
        let mut least = f64::MAX;
        for step in 0..=20 {
            let t = f64::from(step) * 5.0;
            let tip = start + body * t - along * reach("w3/l0/bottom-plate0", t, false);
            let to_first = tip.y;
            let to_second = (tip - bend).dot(second);
            let before = if turn < 0.0 {
                to_first.max(to_second)
            } else {
                to_first.min(to_second)
            };
            least = least.min(before);
            if before < -1e-3 || before > most + 1e-3 {
                faults.push(format!("{case:?}: {before} open at {t}"));
            }
        }
        // Between the 21 places the tip of an outer corner may be missed by 2.5.
        if least > 2.5 * f64::to_radians(turn).sin().abs() + 1e-3 {
            faults.push(format!("{case:?}: touches nothing, {least}"));
        }
        let parts = parts(&set, &out);
        for (index, (key, plan, heights)) in parts.iter().enumerate() {
            for (other, there, at) in parts.iter().skip(index + 1) {
                let is_level = heights.0 < at.1 - 1e-6 && at.0 < heights.1 - 1e-6;
                let common = if is_level {
                    common_area(plan, there)
                } else {
                    0.0
                };
                if common > 1.0 {
                    faults.push(format!("{case:?}: {key} and {other}, {common}"));
                }
            }
        }
    }
    let count = faults.len();
    faults.truncate(12);
    assert!(faults.is_empty(), "{count}: {faults:#?}");
}

// At the bend of two walls a third one of 100 comes from the room, 50 to each side of the corner, and ends 2000 away from
// it. Its far face meets wall 1 there; its near face meets the line of wall 2, that has risen by 50 * tan of the turn. A wall
// that goes through between the two stops both of them at its faces, from 3920 to 4080.
#[test]
fn a_third_wall_at_a_bend_keeps_clear_of_both() {
    let third = |from: (f64, f64), to: (f64, f64), thickness: f64| {
        let layers = vec![Layer::framing(thickness)];
        let (from, to) = (DVec2::from(from), DVec2::from(to));
        Wall::new(WallId(3), from, to, 2500.0, Side::Right, layers)
    };
    // Drawn from its other face the base line ends 50 * sin 45 = 35.4 before wall 2, which still stands in the way.
    // With a framing of 120 behind battens of 50 wall 1 slants 350 beyond the bend at 6 degrees, and wall 2 stays in the way.
    let deeper = [Layer::panel("Sheet", 50.0, "OSB"), Layer::framing(120.0)];
    let usual = [Layer::framing(160.0)];
    for (turn, near, layers) in [
        (2.0, 1998.2540, &usual[..]),
        (45.0, 1950.0, &usual),
        (6.0, 1994.7448, &deeper),
    ] {
        let mut set = set(chain(&[turn], &usual));
        set.walls[1].layers = layers.to_vec();
        let mut own = third((3950.0, 2000.0), (3950.0, 0.0), 100.0);
        own.side = Side::Left;
        set.walls.push(own);
        let out = build(&set).unwrap();
        assert_cut(&out, "w3/l0/bottom-plate0", [2000.0, near]);
        assert_apart(
            &format!("inner corner of {turn} from the left"),
            &parts(&set, &out),
        );
    }
    for (turn, near) in [(2.0, 1998.2540), (45.0, 1950.0)] {
        let mut set = set(chain(&[turn], &[Layer::framing(160.0)]));
        set.walls
            .push(third((4050.0, 2000.0), (4050.0, 0.0), 100.0));
        let out = build(&set).unwrap();
        assert_cut(&out, "w3/l0/bottom-plate0", [near, 2000.0]);
        assert_apart(&format!("inner corner of {turn}"), &parts(&set, &out));
    }
    for turn in [2.0, -2.0] {
        let mut set = set(chain(&[turn], &[Layer::framing(160.0)]));
        set.walls
            .push(third((4080.0, 2000.0), (4080.0, -2000.0), 160.0));
        let out = build(&set).unwrap();
        let end = member(&out, "w1/l0/bottom-plate0").wall_max.x;
        assert!(close(end, 3920.0), "{turn}: {end}");
        assert_apart(&format!("through at {turn}"), &parts(&set, &out));
    }
}
