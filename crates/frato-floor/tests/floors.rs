//! Whole floors against values derived by hand. The joists are 80 x 240 in a grid of 625 mm unless a
//! case says otherwise, and they run along Y, so X counts across them.

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::{BTreeMap, BTreeSet};

use frato_floor::{
    AlongWalls, Battens, Blocking, Division, Double, End, Face, Floor, FloorError, FloorOutput,
    Girder, GirderPlace, GridStart, JoistRules, Lap, Measure, Member, Note, Opening, OpeningKind,
    PieceJoint, Posts, Role, Section, SheetRules, Spacing, Support, build, build_sloping,
};
use frato_geom::{DVec2, DVec3};
use frato_wall::{Layer, LayerRole};

fn floor(corners: &[(f64, f64)]) -> Floor {
    Floor {
        corners: corners.iter().map(|(x, y)| DVec2::new(*x, *y)).collect(),
        sides: (1..=corners.len() as u32).collect(),
        along: DVec2::Y,
        level: 2500.0,
        openings: Vec::new(),
        walls: Vec::new(),
        girders: Vec::new(),
        foot: 0.0,
        rules: JoistRules::default(),
        above: vec![Layer::panel("", 22.0, "OSB/3")],
        below: Vec::new(),
        between: Vec::new(),
        sheets: SheetRules::default(),
        battens: Battens::default(),
        division: Division::default(),
    }
}

/// A wall with studs `width` deep and 15 of cladding on both sides.
fn wall(id: u32, from: (f64, f64), to: (f64, f64), width: f64) -> Support {
    Support {
        id,
        from: from.into(),
        to: to.into(),
        width,
        left: width / 2.0 + 15.0,
        right: width / 2.0 + 15.0,
        on_top: false,
    }
}

/// A girder 160 wide with posts of 160 x 160 no further apart than 3000.
fn girder(id: u32, from: (f64, f64), to: (f64, f64), height: f64, place: GirderPlace) -> Girder {
    let section = |height| Section {
        width: 160.0,
        height,
    };
    Girder {
        id,
        from: from.into(),
        to: to.into(),
        section: section(height),
        place,
        posts: Some(Posts {
            section: section(160.0),
            spacing: 3000.0,
            foot: None,
        }),
    }
}

/// The rectangle on four walls with studs of 160, and with two walls inside with studs of 100: number 5
/// at x = 3000 runs with the joists, number 6 at y = 2000 across them.
fn on_walls() -> Floor {
    Floor {
        walls: vec![
            wall(1, (0.0, 80.0), (8000.0, 80.0), 160.0),
            wall(2, (7920.0, 0.0), (7920.0, 5000.0), 160.0),
            wall(3, (8000.0, 4920.0), (0.0, 4920.0), 160.0),
            wall(4, (80.0, 5000.0), (80.0, 0.0), 160.0),
            wall(5, (3000.0, 0.0), (3000.0, 5000.0), 100.0),
            wall(6, (0.0, 2000.0), (8000.0, 2000.0), 100.0),
        ],
        ..rectangle()
    }
}

fn rectangle() -> Floor {
    floor(&[(0.0, 0.0), (8000.0, 0.0), (8000.0, 5000.0), (0.0, 5000.0)])
}

fn l_shape() -> Floor {
    floor(&[
        (0.0, 0.0),
        (10_000.0, 0.0),
        (10_000.0, 5000.0),
        (4000.0, 5000.0),
        (4000.0, 8000.0),
        (0.0, 8000.0),
    ])
}

/// `x` and `y` are from, to.
fn hole(id: u32, x: [f64; 2], y: [f64; 2], clear: f64) -> Opening {
    Opening {
        id,
        kind: OpeningKind::Other,
        middle: DVec2::new((x[0] + x[1]) / 2.0, (y[0] + y[1]) / 2.0),
        along: DVec2::Y,
        length: y[1] - y[0],
        width: x[1] - x[0],
        clear,
    }
}

/// Along the middle of a timber, between its cuts.
fn middle_length(member: &Member) -> f64 {
    let ends = member.cuts.iter().map(|cut| {
        let beside = member.section.width / 2.0 - cut.point.y;
        let at = cut.point.x - cut.normal.y * beside / cut.normal.x;
        match cut.end {
            End::Start => at,
            End::End => member.length - at,
        }
    });
    member.length - ends.sum::<f64>()
}

/// From where to where a timber lies in plan, without its cuts.
fn place(member: &Member) -> ([f64; 2], [f64; 2]) {
    let corners = [(0.0, 0.0), (member.length, member.section.width)];
    let [a, b] = corners.map(|(x, y)| member.frame.point_to_world(DVec3::new(x, y, 0.0)));
    ([a.x.min(b.x), a.x.max(b.x)], [a.y.min(b.y), a.y.max(b.y)])
}

fn named<'a>(output: &'a FloorOutput, key: &str) -> &'a Member {
    let mut members = output.members.iter();
    members
        .find(|m| m.key == key)
        .unwrap_or_else(|| panic!("{key} is not there"))
}

fn has(output: &FloorOutput, key: &str) -> bool {
    output.members.iter().any(|member| member.key == key)
}

/// Every joint of the sheets that runs with the joists lies on timbers, all along.
fn assert_joints_lie_on_joists(name: &str, floor: &Floor, output: &FloorOutput) {
    let is_edge = |x: f64| {
        let corners = floor
            .corners
            .iter()
            .any(|corner| (corner.x - x).abs() < 0.1);
        let openings = floor.openings.iter().any(|opening| {
            ((opening.middle.x - x).abs() - opening.width / 2.0 - opening.clear).abs() < 0.1
        });
        corners || openings
    };
    // From where to where a timber lies under a line along the joists.
    let under = |member: &Member, x: f64| -> Option<[f64; 2]> {
        let (way, side) = (member.frame.x(), member.frame.y());
        let ([from, to], along) = place(member);
        if way.x.abs() < 1e-6 || way.y.abs() < 1e-6 {
            return (from < x + 0.1 && x - 0.1 < to).then_some(along);
        }
        let origin = member.frame.origin();
        let at = (x - origin.x) / way.x;
        let near = origin.y + way.y * at;
        let far = near + member.section.width / way.x.abs() * side.y.signum();
        (0.0..=member.length)
            .contains(&at)
            .then_some([near.min(far), near.max(far)])
    };
    for panel in &output.panels {
        let corners = panel.outline.outer();
        for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            let ends = [a, b].map(|p| panel.frame.point_to_world(p.extend(0.0)));
            let x = ends[0].x;
            if (x - ends[1].x).abs() > 0.1 || is_edge(x) {
                continue;
            }
            let (from, to) = (ends[0].y.min(ends[1].y), ends[0].y.max(ends[1].y));
            let mut at = from;
            while at < to - 0.1 {
                let under = output.members.iter().filter_map(|member| under(member, x));
                let under = under.filter(|along| along[0] < at + 0.1);
                let next = under.map(|along| along[1]).fold(at, f64::max);
                assert!(
                    next > at,
                    "{name}: {} has a joint in the air at {x}, {at}",
                    panel.key
                );
                at = next;
            }
        }
    }
}

/// Timbers, metres of timber along their middles, square metres of sheets, sheets.
struct Sums {
    timbers: usize,
    metres: f64,
    area: f64,
    sheets: usize,
}

#[test]
fn counts_lengths_and_areas_are_those_of_a_carpenter() {
    let mut stairs = rectangle();
    stairs.openings = vec![hole(1, [3000.0, 4000.0], [1000.0, 4000.0], 0.0)];
    let slanted = floor(&[(0.0, 0.0), (6000.0, 0.0), (6000.0, 4000.0), (0.0, 5000.0)]);
    let narrow = floor(&[
        (0.0, 0.0),
        (4000.0, 0.0),
        (4000.0, 3000.0),
        (120.0, 3000.0),
        (120.0, 5000.0),
        (0.0, 5000.0),
    ]);
    let mut double = rectangle();
    double.rules.double = Double {
        joists: true,
        edges: true,
        ..Double::default()
    };
    let mut even = rectangle();
    even.rules.spacing = Spacing::Even { largest: 700.0 };
    even.sheets.joints_on_joists = false;
    let cases = [
        // Joists at 625, 1250 ... 7500 are 12, with the two at the edges 14 of 5 m. Four rows of
        // sheets; joints at 2500, 5000, 7500 or 625, 3125, 5625: four sheets in each row.
        (
            "rectangle",
            rectangle(),
            Sums {
                timbers: 14,
                metres: 70.0,
                area: 40.0,
                sheets: 16,
            },
        ),
        // The wing of 4 m x 8 m has joists at 625 ... 3750, that is 6 of 8 m, and one of 8 m at each
        // edge, for the one at 4000 runs on into the other part. That one has joists at
        // 4375 ... 9375, 9 of 5 m, and one of 5 m at its edge: 64 + 50 m. Rows of 1250: four over
        // the full width of 10 m with joints at 2500, 5000, 7500 or 625, 3125, 5625, 8125, that is
        // 4 + 5 + 4 + 5 sheets, and up to 8 m three more over 4 m: 2500 or 625, 3125, so 2 + 3 + 2.
        (
            "L shape",
            l_shape(),
            Sums {
                timbers: 18,
                metres: 114.0,
                area: 62.0,
                sheets: 25,
            },
        ),
        // Trimmers at 2920 and 4000 besides the 14; the joists at 3125 and 3750 are cut to 2 x 2
        // tails of 1000 - 80 and 5000 - 4080 mm; two headers of 1 m: 12 x 5 + 2 x 5 + 4 x 0.92 + 2.
        // The opening takes 3 m2. Rows 0 to 1250 and 3750 to 5000 are whole with a notch: 4 sheets
        // each. The row from 1250 has joints at 625 and, from 4000 on, at 5625 (3125 is in the
        // hole): 0-625, 625-3000, 4000-5625, 5625-8000. The row from 2500: 0-2500, 2500-3000,
        // 4000-5000, 5000-7500, 7500-8000.
        (
            "stairs",
            stairs,
            Sums {
                timbers: 20,
                metres: 75.68,
                area: 37.0,
                sheets: 17,
            },
        ),
        // Beside 4 m x 3 m there is a wing 120 wide and 5 m long. Both its edges want a joist of 80:
        // there is room for one of 5 m. With 6 at 625 ... 3750 and the edge at 4000: 5 + 7 x 3 m.
        // Rows: 2 + 3 + 2 sheets, the third with a tongue into the wing, and one in the wing.
        (
            "narrow wing",
            narrow,
            Sums {
                timbers: 8,
                metres: 26.0,
                area: 12.24,
                sheets: 8,
            },
        ),
        // The far edge falls from 5000 to 4000 over 6000 mm, so a joist at x is 5000 - x / 6 long in
        // its middle: nine at 625 ... 5625 are 45 - 28.125 / 6 = 40.3125 m, those at 40 and 5960
        // together 10 - 1 = 9 m. All run through to that edge. In the 10 gaps between them, 6000 - 11 x 80
        // = 5120 mm in all, lie noggings along it, 5120 / cos = 5190.62 mm. The area is 6 x 4.5. Rows end at 1250, 2500, 3750, 5000; the last
        // one is floor up to where the edge is at 3750, over the full width of 6 m: joints at 2500
        // and 5000 or 625, 3125, 5625, so 3 + 4 + 3 + 4 sheets.
        (
            "slanted edge",
            slanted,
            Sums {
                timbers: 21,
                metres: 54.50312,
                area: 27.0,
                sheets: 14,
            },
        ),
        // 12 double joists and two double edges, one of which is clear of the last joist: from 7580
        // to 7840 mm. 28 x 5 m.
        (
            "double",
            double,
            Sums {
                timbers: 28,
                metres: 140.0,
                area: 40.0,
                sheets: 16,
            },
        ),
        // Between the middles of the edges, 40 and 7960, there are 7920 mm: 12 gaps of 660.
        // So 13 joists.
        (
            "even",
            even,
            Sums {
                timbers: 13,
                metres: 65.0,
                area: 40.0,
                sheets: 16,
            },
        ),
    ];
    for (name, floor, sums) in cases {
        let output = build(&floor).unwrap();
        let metres = output.members.iter().map(middle_length).sum::<f64>() / 1000.0;
        let area = output.panels.iter().map(|p| p.outline.area()).sum::<f64>() / 1.0e6;
        assert_eq!(output.members.len(), sums.timbers, "{name}");
        assert!((metres - sums.metres).abs() < 1e-3, "{name}: {metres} m");
        assert!((area - sums.area).abs() < 1e-4, "{name}: {area} m2");
        assert!((output.area / 1.0e6 - sums.area).abs() < 1e-4, "{name}");
        assert_eq!(output.panels.len(), sums.sheets, "{name}");
        // The joists stand on 2500 and are 240 high, the sheet is 22 thick.
        assert_eq!(output.top, 2762.0, "{name}");
        let is_on_top = |p: &frato_floor::Panel| p.frame.origin().z == 2740.0;
        assert!(output.panels.iter().all(is_on_top), "{name}");
        if floor.sheets.joints_on_joists {
            assert_joints_lie_on_joists(name, &floor, &output);
        }
        // No two joints of neighbouring rows meet.
        let joints = |row: usize| -> BTreeSet<i64> {
            let of_row = output.panels.iter();
            let of_row = of_row.filter(|p| p.key.starts_with(&format!("a0/r{row}c")));
            let ends = of_row.map(|p| {
                let far = p.outline.outer().iter().map(|corner| corner.x);
                (p.frame.origin().x + far.fold(0.0, f64::max)) as i64
            });
            let is_joint = |x: &i64| floor.corners.iter().all(|c| c.x as i64 != *x) && *x != 3000;
            ends.filter(is_joint).collect()
        };
        for row in 0..3 {
            assert!(
                joints(row).is_disjoint(&joints(row + 1)),
                "{name}, row {row}"
            );
        }
    }
}

#[test]
fn sheets_on_sheets_lie_higher_and_have_their_joints_elsewhere() {
    let mut floor = rectangle();
    let second = [Layer::panel("", 18.0, "OSB/3")];
    floor.above.extend(second);
    let output = build(&floor).unwrap();
    assert_eq!(output.top, 2780.0);
    let begins = |layer: usize, z: f64| -> BTreeSet<[i64; 2]> {
        let own = output
            .panels
            .iter()
            .filter(|panel| panel.layer.index == layer);
        let origins = own.map(|panel| panel.frame.origin());
        let inside = origins.filter(|at| at.x > 1.0);
        let places = inside.map(|at| {
            assert_eq!(at.z, z);
            [at.x as i64, at.y as i64]
        });
        places.collect()
    };
    let (lower, upper) = (begins(0, 2740.0), begins(1, 2762.0));
    // Three in each of four rows.
    assert_eq!((lower.len(), upper.len()), (12, 12));
    assert!(lower.is_disjoint(&upper));
}

/// Boards are 160 wide, at most 5000 long, and lie across the joists: 5000 are 31 of them and a strip of 40. Rows
/// have their joints at 5000, or at 2500 and 7500.
#[test]
fn boards_lie_across_the_joists() {
    let mut floor = rectangle();
    floor.above = vec![Layer::new("", 24.0, "C24", LayerRole::Boards)];
    let output = build(&floor).unwrap();
    assert_joints_lie_on_joists("boards", &floor, &output);
    let origins = output.panels.iter().map(|board| board.frame.origin());
    let mut rows: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for at in origins {
        rows.entry(at.y as i64).or_default().push(at.x as i64);
    }
    assert_eq!(rows.len(), 32);
    for (row, (y, mut starts)) in rows.into_iter().enumerate() {
        starts.sort_unstable();
        assert_eq!(y, 160 * row as i64);
        let expected: &[i64] = if row % 2 == 0 {
            &[0, 5000]
        } else {
            &[0, 2500, 7500]
        };
        assert_eq!(starts, expected);
    }
    let area: f64 = output.panels.iter().map(|board| board.outline.area()).sum();
    assert!((area - 40.0e6).abs() < 1.0, "{area}");
}

#[test]
fn openings_get_trimmers_headers_and_tails() {
    let with = |openings: Vec<Opening>| Floor {
        openings,
        ..rectangle()
    };

    // A chimney 400 x 400 with 50 mm around it. The joist at 5625 would stand 5 mm beside the trimmer
    // at 5670 and moves 45 mm away; the one at 6250 lies in the other trimmer and is not needed.
    let output = build(&with(vec![hole(
        7,
        [5800.0, 6200.0],
        [2300.0, 2700.0],
        50.0,
    )]))
    .unwrap();
    let place_of = |key: &str| place(named(&output, key));
    assert_eq!(
        place_of("o7/trimmer-left"),
        ([5670.0, 5750.0], [0.0, 5000.0])
    );
    assert_eq!(
        place_of("o7/trimmer-right"),
        ([6250.0, 6330.0], [0.0, 5000.0])
    );
    assert_eq!(
        place_of("o7/header-start"),
        ([5750.0, 6250.0], [2170.0, 2250.0])
    );
    assert_eq!(
        place_of("o7/header-end"),
        ([5750.0, 6250.0], [2750.0, 2830.0])
    );
    assert_eq!(place_of("joist9"), ([5540.0, 5620.0], [0.0, 5000.0]));
    assert!(!has(&output, "joist10"));

    // Stairs in the corner need a trimmer and a header each. The joist at the edge ends there, and so
    // do those at 625 (tail) and 1250, which is moved from the trimmer at 1300 by 50 - 10 mm.
    let output = build(&with(vec![hole(1, [0.0, 1300.0], [0.0, 3000.0], 0.0)])).unwrap();
    let place_of = |key: &str| place(named(&output, key));
    assert_eq!(place_of("o1/header-end"), ([0.0, 1300.0], [3000.0, 3080.0]));
    assert_eq!(place_of("s4/joist"), ([0.0, 80.0], [3080.0, 5000.0]));
    assert_eq!(place_of("joist2"), ([1170.0, 1250.0], [3080.0, 5000.0]));
    assert_eq!(named(&output, "joist1").role, Role::Tail);
    let of_opening = output.members.iter().filter(|m| m.key.starts_with("o1/"));
    assert_eq!(of_opening.count(), 2);

    // The trimmer of the stairs would run through the chimney, which begins at 2500 and lies further
    // up: it moves to 2420 and serves both, the headers of the stairs reach it, and a short timber
    // closes the edge of the stairs.
    let two = vec![
        hole(1, [2700.0, 3700.0], [0.0, 2500.0], 0.0),
        hole(2, [2500.0, 2900.0], [3500.0, 3900.0], 0.0),
    ];
    let output = build(&with(two)).unwrap();
    let place_of = |key: &str| place(named(&output, key));
    assert_eq!(
        place_of("o1/trimmer-left"),
        ([2420.0, 2500.0], [0.0, 5000.0])
    );
    assert!(!has(&output, "o2/trimmer-left"));
    assert_eq!(
        place_of("o1/header-end"),
        ([2500.0, 3700.0], [2500.0, 2580.0])
    );
    assert_eq!(place_of("o1/side-left"), ([2620.0, 2700.0], [0.0, 2500.0]));

    // Double trimmers and headers lie side by side, away from the opening.
    let mut double = with(vec![hole(1, [3000.0, 4000.0], [1000.0, 4000.0], 0.0)]);
    double.rules.double = Double {
        trimmers: true,
        headers: true,
        ..Double::default()
    };
    double.rules.header_width = Some(100.0);
    let output = build(&double).unwrap();
    let place_of = |key: &str| place(named(&output, key));
    assert_eq!(place_of("o1/trimmer-leftb").0, [2840.0, 2920.0]);
    assert_eq!(place_of("o1/header-startb").1, [800.0, 900.0]);
    assert_eq!(place_of("joist5").1, [0.0, 800.0]);
    assert_eq!(place_of("joist5-1").1, [4200.0, 5000.0]);

    // Between a trimmer and an edge that are less than two joists apart one timber is enough.
    let output = build(&with(vec![hole(1, [100.0, 900.0], [1000.0, 2000.0], 0.0)])).unwrap();
    assert!(has(&output, "o1/trimmer-left") && !has(&output, "s4/joist"));

    // Tails of 200 mm are not worth the work: those at 2500 and 3125. The first row of sheets, which
    // would have a joint at 2500, has it on a timber that is there.
    let short = with(vec![hole(1, [2000.0, 3300.0], [280.0, 4000.0], 0.0)]);
    let output = build(&short).unwrap();
    assert_eq!(output.notes, [Note::ShortJoists(2)]);
    assert_joints_lie_on_joists("short tails", &short, &output);
}

#[test]
fn the_grid_begins_where_it_should() {
    // The first joist of the grid that is there, and where its middle lies.
    let cases = [
        (GridStart::First, "joist1", 625.0),
        (GridStart::Last, "joist1", 8000.0 - 625.0),
        (GridStart::Line(DVec2::new(2000.0, 99.0)), "joistm3", 125.0),
    ];
    for (from, key, middle) in cases {
        let mut floor = rectangle();
        floor.rules.spacing = Spacing::Grid {
            distance: 625.0,
            from,
        };
        let output = build(&floor).unwrap();
        let (x, _) = place(named(&output, key));
        // The one at 125 stands 5 mm beside the edge joist and moves by 45.
        let expected = if middle < 130.0 { 170.0 } else { middle };
        assert_eq!((x[0] + x[1]) / 2.0, expected, "{from:?}");
        assert_joints_lie_on_joists(key, &floor, &output);
    }
}

/// The joists are 80 wide and stand every 625: 14 over the rectangle with those at the edges.
#[test]
fn walls_carry_joists_and_get_joists() {
    let with = |change: &dyn Fn(&mut Floor)| {
        let mut floor = on_walls();
        change(&mut floor);
        build(&floor).unwrap()
    };
    let count = |output: &FloorOutput| output.members.len();

    // One in the middle of wall 5. The joist at 3125 would stand 45 beside it and moves by 5; the sheets
    // still meet at 3125 and are as many as without walls. Walls at the edge get none, for the joist at the edge lies on them. Between the walls at 80, 2000 and 4920
    // there are 1950 - 160 and 4840 - 2050.
    let output = with(&|_| {});
    assert_eq!(count(&output), 15);
    let on_wall = named(&output, "w5/joist");
    assert_eq!(on_wall.role, Role::OnWall);
    assert_eq!(place(on_wall), ([2960.0, 3040.0], [0.0, 5000.0]));
    assert_eq!(place(named(&output, "joist5")).0, [3090.0, 3170.0]);
    assert_eq!((output.span, output.panels.len()), (Some(2790.0), 16));
    assert!(output.notes.is_empty());

    // Where the wall across ends inside of those at the edge, the joists there still lie on a wall.
    let output = with(&|floor| (floor.walls[5].from.x, floor.walls[5].to.x) = (160.0, 7840.0));
    assert_eq!(output.span, Some(2790.0));

    // Beside its studs, from 2950 to 3050. The joist at 3125 would lie in the right one, but from that to the
    // one at 3750 the field would be 660 wide: it moves aside until 50 are free.
    let output = with(&|floor| floor.rules.along_walls = AlongWalls::Beside);
    assert_eq!(count(&output), 16);
    assert_eq!(place(named(&output, "w5/joist-left")).0, [2870.0, 2950.0]);
    assert_eq!(place(named(&output, "w5/joist-right")).0, [3050.0, 3130.0]);
    assert_eq!(place(named(&output, "joist5")).0, [3180.0, 3260.0]);
    let output = with(&|floor| floor.rules.along_walls = AlongWalls::None);
    assert_eq!(count(&output), 14);

    // Walls that stand on the floor get a joist, here a double one in place of that at 5000, but carry
    // nothing.
    let output = with(&|floor| {
        floor.walls = vec![
            wall(7, (5000.0, 0.0), (5000.0, 5000.0), 100.0),
            wall(8, (0.0, 1000.0), (8000.0, 1000.0), 100.0),
        ];
        for wall in &mut floor.walls {
            wall.on_top = true;
        }
        floor.rules.double.walls = true;
        floor.rules.split = true;
    });
    assert_eq!(count(&output), 15);
    assert_eq!(place(named(&output, "w7/joistb")).0, [5000.0, 5080.0]);
    assert_eq!(output.span, None);

    // In pieces over wall 6, because they are to be or because 5000 are too long. If 3000 behind it are
    // still too long, or if there is no wall, a note says how many.
    for (split, longest, pieces, note) in [
        (true, 13_000.0, 2, None),
        (false, 3500.0, 2, None),
        (false, 2500.0, 2, Some(Note::LongJoists(15))),
        (false, 5000.0, 1, None),
    ] {
        let output = with(&|floor| {
            floor.rules.split = split;
            floor.rules.longest = longest;
        });
        assert_eq!(count(&output), 15 * pieces, "{longest}");
        if pieces == 2 {
            assert_eq!(place(named(&output, "joist1")).1, [0.0, 2000.0]);
            assert_eq!(place(named(&output, "joist1+1")).1, [2000.0, 5000.0]);
        }
        assert_eq!(output.notes, Vec::from_iter(note), "{longest}");
    }
    let output = with(&|floor| {
        floor.rules.longest = 4000.0;
        floor.walls.clear();
    });
    assert_eq!(
        (count(&output), &output.notes[..]),
        (14, &[Note::LongJoists(14)][..])
    );
}

#[test]
fn blocking_fills_the_gaps_and_a_rim_closes_the_ends() {
    let blocks = |output: &FloorOutput| {
        let blocks = output.members.iter().filter(|m| m.role == Role::Block);
        let lengths: Vec<f64> = blocks.map(|block| block.length).collect();
        (lengths.len(), lengths.iter().sum::<f64>())
    };
    // 14 joists leave 13 gaps, together 8000 - 14 x 80 = 6880 long. There are two ends, one wall that
    // crosses the joists inside, and two rows, for 5000 in fields of at most 1700 are three.
    let mut walled = on_walls();
    walled.rules.along_walls = AlongWalls::None;
    walled.rules.blocking = Blocking {
        ends: true,
        walls: true,
        rows: Some(1700.0),
        width: Some(60.0),
    };
    let output = build(&walled).unwrap();
    assert_eq!(blocks(&output), (5 * 13, 5.0 * 6880.0));
    let at = |key: &str| place(named(&output, key));
    assert_eq!(at("s1/block-s4.joist"), ([80.0, 585.0], [0.0, 60.0]));
    assert_eq!(at("w6/block-joist1"), ([665.0, 1210.0], [1970.0, 2030.0]));
    assert!(at("s3/block-joist1").1 == [4940.0, 5000.0] && has(&output, "row2/block-joist1"));

    // Of the 13 gaps in the middle one is the opening for the stairs. Its trimmers stand in place of the
    // joists at 3125 and 3750.
    let mut stairs = rectangle();
    stairs.openings = vec![hole(1, [3000.0, 4000.0], [1000.0, 4000.0], 0.0)];
    stairs.rules.blocking.rows = Some(2500.0);
    assert_eq!(blocks(&build(&stairs).unwrap()).0, 12);
    // Over a wall under one of its headers it is that header which is in the way.
    stairs.walls = vec![wall(1, (0.0, 960.0), (8000.0, 960.0), 100.0)];
    stairs.rules.blocking.rows = None;
    stairs.rules.blocking.walls = true;
    assert_eq!(blocks(&build(&stairs).unwrap()).0, 12);

    // Behind a rim of 60 the joists are 120 shorter. The rim goes through from edge to edge. An opening
    // at the edge ends at it, and only the sheets go on: 40 - 2 square metres.
    let mut rimmed = rectangle();
    rimmed.rules.rim = Some(60.0);
    rimmed.openings = vec![hole(1, [3000.0, 4000.0], [0.0, 2000.0], 0.0)];
    let output = build(&rimmed).unwrap();
    let at = |key: &str| place(named(&output, key));
    assert_eq!(at("joist1").1, [60.0, 4940.0]);
    assert_eq!(at("s2/joist"), ([7920.0, 8000.0], [60.0, 4940.0]));
    assert_eq!(at("s1/rim"), ([0.0, 8000.0], [0.0, 60.0]));
    assert_eq!(at("s3/rim"), ([0.0, 8000.0], [4940.0, 5000.0]));
    assert!(!has(&output, "o1/header-start") && has(&output, "o1/header-end"));
    let sheets: f64 = output.panels.iter().map(|p| p.outline.area()).sum();
    assert!((sheets / 1.0e6 - 38.0).abs() < 1e-6 && output.area == sheets);

    // The far edge falls by 1 in 6. Upright the rim takes 60 / cos = 60.828 there, so the joist in the
    // middle at 625 is 5000 - 625 / 6 - 60 - 60.828 long. The rim follows the edge, 6082.763 long in the
    // middle, cut plumb along the joists at both ends.
    let mut slanted = floor(&[(0.0, 0.0), (6000.0, 0.0), (6000.0, 4000.0), (0.0, 5000.0)]);
    slanted.rules.rim = Some(60.0);
    let output = build(&slanted).unwrap();
    let near = |key: &str, length: f64| {
        let own = middle_length(named(&output, key));
        assert!((own - length).abs() < 1e-3, "{key}: {own}");
    };
    near("joist1", 4775.0057);
    near("s3/rim", 6082.7625);
    assert_eq!(named(&output, "s3/rim").cuts.len(), 2);
}

/// The same grid serves floors and roof linings. Two 60 wide edge battens and a
/// 20 gap need 140; with one more at 110 the field must be 220 long.
#[test]
fn battens_keep_the_last_place_with_twenty_clear() {
    use frato_floor::laying::{every, middles};

    for (turn, away) in [(0.0_f64, 0.0), (23.0, 80_000.0), (-37.0, 80_000.0)] {
        let dir = DVec2::from_angle(turn.to_radians());
        let project = |at: f64| dir.dot(DVec2::new(away, -away) + dir * at);
        for (short, keep) in [(0.0, true), (0.01, true), (0.1, false)] {
            for (length, count) in [(140.0, 2), (220.0, 3)] {
                let (low, high) = (project(0.0), project(length - short));
                let rows = middles(low, high, 60.0, every(low, high, 110.0));
                assert_eq!(
                    rows.len(),
                    if keep { count } else { count - 1 },
                    "{turn} {length} {short}: {rows:?}"
                );
            }
        }
    }
}

/// Wall 5 divides the floor into two rooms. Between the faces of the walls they are 175 to 2935 and 3065 to
/// 7825 wide, together 7520, and 175 to 4825 long.
#[test]
fn layers_below_end_at_the_walls() {
    let battens = Layer::new("", 30.0, "C24", LayerRole::BattensHorizontal);
    let mut floor = on_walls();
    floor.walls.pop();
    floor.below = vec![battens, Layer::panel("", 12.5, "Gipsfaser")];
    let output = build(&floor).unwrap();
    // The first batten at the wall, then nine at 500 to 4500, the last one 30 from the other wall.
    let own =
        |role: Role| -> Vec<&Member> { output.members.iter().filter(|m| m.role == role).collect() };
    let lengths: f64 = own(Role::Batten).iter().map(|batten| batten.length).sum();
    assert_eq!(own(Role::Batten).len(), 2 * 11);
    assert!((lengths - 11.0 * 7520.0).abs() < 1e-6, "{lengths}");
    let (x, y) = place(named(&output, "u0/m1/batten1"));
    assert_eq!((x, y), ([175.0, 2935.0], [645.0, 705.0]));
    assert!(
        own(Role::Batten)
            .iter()
            .all(|b| b.frame.origin().z == 2470.0)
    );
    // Sheets lie across the battens in rows of 1250 over the width, three and four of them, with joints
    // at 2500 or, 625 further, on the battens at 500 and 3000: 2 + 3 + 2 and 2 + 3 + 2 + 3 sheets.
    let below: Vec<_> = output.panels.iter().filter(|p| p.layer.is_below).collect();
    let area: f64 = below.iter().map(|panel| panel.outline.area()).sum();
    assert_eq!(below.len(), 7 + 10);
    assert!((area - 7520.0 * 4650.0).abs() < 1.0, "{area}");
    assert!(below.iter().all(|p| p.frame.origin().z == 2457.5));
    let first = below.iter().find(|p| p.key == "u1/m2/r1c1").unwrap();
    assert_eq!(first.frame.origin(), DVec3::new(4315.0, 675.0, 2457.5));

    // Battens along the joists lie under them, and at both walls: at 625 to 2500 between those of the
    // first room. In the second the joist at 3125 is too near to the first one at 3095, from which it is 655 to
    // that at 3750: its batten stands aside. With those at 3750 to 7500 there are eight.
    floor.below = vec![Layer::new("", 24.0, "C24", LayerRole::BattensVertical)];
    let output = build(&floor).unwrap();
    let along = output
        .members
        .iter()
        .filter(|m| m.role == Role::CounterBatten);
    let middles = |room: &str| -> Vec<f64> {
        let own = along.clone().filter(|m| m.key.starts_with(room));
        own.map(|batten| place(batten).0[0] + 30.0).collect()
    };
    assert_eq!(
        middles("u0/m1"),
        [205.0, 625.0, 1250.0, 1875.0, 2500.0, 2905.0]
    );
    assert_eq!(middles("u0/m2").len(), 2 + 8);
}

/// Every end that hangs touches the face it hangs at.
#[test]
fn tails_hang_in_headers_and_headers_in_trimmers() {
    let stairs = vec![hole(1, [3000.0, 4000.0], [1000.0, 4000.0], 0.0)];
    // As in the test of openings: both trimmers serve both openings, each has a short timber at its edge,
    // and the joist at 3125 is in three pieces. The header of the stairs holds two timbers and hangs at two
    // ends, each of the others holds three. From the left trimmer to that joist it would be 665, so the one at 2500
    // stands aside between the headers and behind the last one: three ends more.
    let two = vec![
        hole(1, [2700.0, 3700.0], [0.0, 2500.0], 0.0),
        hole(2, [2500.0, 2900.0], [3500.0, 3900.0], 0.0),
    ];
    // Two headers at two ends each with two tails each.
    for (openings, count) in [(stairs, 2 * 2 + 4), (two, 2 + 2 + 2 * (2 + 3) + 3)] {
        let output = build(&Floor {
            openings,
            ..rectangle()
        })
        .unwrap();
        assert_eq!(output.connections.len(), count);
        for hung in &output.connections {
            let (guest, host) = (&output.members[hung.guest], &output.members[hung.host]);
            let x = match hung.guest_end {
                End::Start => 0.0,
                End::End => guest.length,
            };
            let end = DVec3::new(x, guest.section.width / 2.0, 0.0);
            let there = host.frame.point_to_local(guest.frame.point_to_world(end));
            let face = match hung.host_face {
                Face::YMin => 0.0,
                Face::YMax => host.section.width,
            };
            assert!((there.y - face).abs() < 1e-6, "{} {}", guest.key, host.key);
            assert!((0.0..=host.length).contains(&there.x), "{}", guest.key);
        }
    }
}

// The outer walls, with a girder across the middle of the floor, at 2500. With their cladding the walls reach
// 175 into the floor, and the studs 160.
#[test]
fn girders_carry_joists_on_posts() {
    let with = |change: &dyn Fn(&mut Floor)| {
        let mut floor = on_walls();
        floor.walls.truncate(4);
        change(&mut floor);
        build(&floor).unwrap()
    };
    let across = |height, place| girder(1, (8000.0, 2500.0), (0.0, 2500.0), height, place);
    let posts = |output: &FloorOutput| -> Vec<f64> {
        let posts = output.members.iter().filter(|m| m.role == Role::Post);
        posts
            .map(|post| {
                let up = post.frame.x();
                assert!((up.z - 1.0).abs() < 1e-9 && post.frame.origin().z == 0.0);
                // `y` runs with the girder.
                let middle = post.frame.point_to_world(DVec3::new(0.0, 80.0, 80.0));
                assert!((middle.y - 2500.0).abs() < 1e-6);
                middle.x
            })
            .collect()
    };
    let near = |own: &[f64], expected: &[f64]| {
        let mut both = own.iter().zip(expected);
        assert!(
            own.len() == expected.len() && both.all(|(a, b)| (a - b).abs() < 1e-3),
            "{own:?} {expected:?}"
        );
    };

    // Under the joists it runs from wall to wall, 280 below them. A post stands at each wall, and 7490 between
    // their middles are three fields. The joists lie over it: 2420 - 160 are free on both sides.
    let output = with(&|floor| {
        floor.girders = vec![across(280.0, GirderPlace::Under)];
        floor.rules.blocking.walls = true;
        floor.below = vec![Layer::panel("", 12.5, "Gipsfaser")];
    });
    let beam = named(&output, "g1/beam");
    assert_eq!(place(beam), ([175.0, 7825.0], [2420.0, 2580.0]));
    assert_eq!(
        (beam.frame.origin().z, beam.section.height),
        (2220.0, 280.0)
    );
    near(&posts(&output), &[255.0, 2751.6667, 5248.3333, 7745.0]);
    assert_eq!(named(&output, "g1/post3").length, 2220.0);
    assert_eq!(output.span, Some(2260.0));
    assert_eq!(place(named(&output, "joist4")).1, [0.0, 5000.0]);
    assert!(has(&output, "g1/block-joist4"));
    assert!(output.connections.is_empty() && output.notes.is_empty());
    // Below it divides the ceiling into two rooms of 7650 x 2245.
    let below = output.panels.iter().filter(|p| p.layer.is_below);
    let area: f64 = below.map(|panel| panel.outline.area()).sum();
    assert!((area - 2.0 * 7650.0 * 2245.0).abs() < 1.0, "{area}");

    // As high as the joists and level with them it lies on the walls, and 8000 are three fields. All 14 joists
    // hang in it from both sides. The ceiling below leaves out the posts alone.
    let output = with(&|floor| {
        floor.girders = vec![across(240.0, GirderPlace::Flush)];
        floor.rules.blocking.walls = true;
        floor.below = vec![Layer::panel("", 12.5, "Gipsfaser")];
    });
    let beam = named(&output, "g1/beam");
    assert_eq!(place(beam), ([0.0, 8000.0], [2420.0, 2580.0]));
    assert_eq!(
        (beam.frame.origin().z, beam.section.height),
        (2500.0, 240.0)
    );
    near(&posts(&output), &[2666.6667, 5333.3333]);
    assert_eq!(output.span, Some(2260.0));
    for (key, y) in [("joist4", [0.0, 2420.0]), ("joist4+1", [2580.0, 5000.0])] {
        assert_eq!(place(named(&output, key)).1, y);
    }
    assert!(has(&output, "s2/joist+1") && !has(&output, "g1/block-joist4"));
    assert_eq!(output.connections.len(), 2 * 14);
    for hung in &output.connections {
        assert_eq!(output.members[hung.host].key, "g1/beam");
        let is_behind = output.members[hung.guest].key.ends_with("+1");
        let expected = if is_behind {
            (End::Start, Face::YMax)
        } else {
            (End::End, Face::YMin)
        };
        assert_eq!((hung.guest_end, hung.host_face), expected);
    }
    let below = output.panels.iter().filter(|p| p.layer.is_below);
    let area: f64 = below.map(|panel| panel.outline.area()).sum();
    let expected = 7650.0 * 4650.0 - 2.0 * 160.0 * 160.0;
    assert!((area - expected).abs() < 1.0, "{area}");

    // If it is higher it reaches 80 below the joists and ends at the walls. The joists at the edges, which it does
    // not reach any more, run through. Its pieces are 5400 long at most and meet on the third post.
    let output = with(&|floor| {
        floor.girders = vec![across(320.0, GirderPlace::Flush)];
        floor.rules.longest = 5400.0;
    });
    let beam = named(&output, "g1/beam");
    near(&place(beam).0, &[175.0, 5248.3333]);
    near(&place(named(&output, "g1/beam+1")).0, &[5248.3333, 7825.0]);
    assert_eq!(
        (beam.frame.origin().z, beam.section.height),
        (2420.0, 320.0)
    );
    assert_eq!(named(&output, "g1/post0").length, 2420.0);
    assert!(has(&output, "joist1+1") && !has(&output, "s2/joist+1"));
    assert_eq!(output.connections.len(), 2 * 12);

    // It may lie askew: from (1000, 1000) to (7000, 4000) it is at 1750 under the joist at 2500, which is cut
    // there. One that runs with the joists gets one on it, as a wall does.
    let output = with(&|floor| {
        let askew = girder(
            1,
            (1000.0, 1000.0),
            (7000.0, 4000.0),
            240.0,
            GirderPlace::Under,
        );
        floor.girders = vec![askew];
        floor.rules.split = true;
    });
    near(&place(named(&output, "joist4")).1, &[0.0, 1750.0]);
    let output = with(&|floor| {
        let along = girder(
            1,
            (4600.0, 0.0),
            (4600.0, 5000.0),
            240.0,
            GirderPlace::Under,
        );
        floor.girders = vec![along];
        floor.rules.along_walls = AlongWalls::None;
    });
    assert_eq!(place(named(&output, "g1/joist")).0, [4560.0, 4640.0]);

    // A wall inside, with a face at 2935 and one at 3065, parts a girder that lies under the joists.
    let output = with(&|floor| {
        floor.walls.push(on_walls().walls[4]);
        floor.girders = vec![across(280.0, GirderPlace::Under)];
    });
    assert_eq!(place(named(&output, "g1/beam")).0, [175.0, 2935.0]);
    assert_eq!(place(named(&output, "g1/beam.1")).0, [3065.0, 7825.0]);
    near(&posts(&output), &[255.0, 2855.0, 3145.0, 5445.0, 7745.0]);
    // One level with the joists lies on it, in the middle at 3000: only the 5000 behind it need a post. Drawn askew
    // by 40 it is laid square, at the middle of both ends.
    let output = with(&|floor| {
        floor.walls.push(on_walls().walls[4]);
        let mut level = across(240.0, GirderPlace::Flush);
        (level.from.y, level.to.y) = (2480.0, 2520.0);
        floor.girders = vec![level];
    });
    let beam = named(&output, "g1/beam");
    assert_eq!(place(beam), ([0.0, 8000.0], [2420.0, 2580.0]));
    near(&posts(&output), &[5500.0]);
    // Of the two parts beside a wall from 335 to 465 the one that would be 160 long is left out.
    let output = with(&|floor| {
        let mut wall = on_walls().walls[4];
        (wall.from.x, wall.to.x) = (wall.from.x - 2600.0, wall.to.x - 2600.0);
        floor.walls.push(wall);
        floor.girders = vec![across(280.0, GirderPlace::Under)];
    });
    let beams = output.members.iter().filter(|m| m.role == Role::Girder);
    let beams: Vec<_> = beams.map(|beam| place(beam).0).collect();
    assert_eq!(beams, [[465.0, 7825.0]]);

    // What the carpenter should know: ends on nothing, no bearing for a joint, and an opening above it.
    let output = with(&|floor| {
        let mut bare = across(280.0, GirderPlace::Under);
        bare.posts = None;
        floor.girders = vec![bare];
        floor.rules.longest = 7000.0;
        floor.openings = vec![hole(4, [3000.0, 4000.0], [1000.0, 4000.0], 0.0)];
    });
    let expected = [
        Note::GirderUnderOpening {
            girder: 1,
            opening: 4,
        },
        Note::GirderEnds { girder: 1, ends: 2 },
        Note::LongGirder(1),
    ];
    assert_eq!(output.notes, expected);
    assert!(posts(&output).is_empty());
}

/// Where two pieces of a girder meet over a wall behind a joist, the one with more of it carries, and it is known that it is
/// not the whole width. The joint lies at 5000 over the middle of the wall; the joist reaches from 4964 to 5044.
#[test]
fn the_larger_share_carries_a_joist() {
    let mut own = floor(&[(0.0, 0.0), (8000.0, 0.0), (8000.0, 5000.0), (0.0, 5000.0)]);
    own.walls = vec![wall(1, (5000.0, 0.0), (5000.0, 5000.0), 100.0)];
    let mut beam = girder(
        1,
        (0.0, 2500.0),
        (8000.0, 2500.0),
        240.0,
        GirderPlace::Flush,
    );
    beam.posts = None;
    own.girders = vec![beam];
    own.rules.longest = 6000.0;
    own.rules.along_walls = AlongWalls::None;
    own.rules.spacing = Spacing::Grid {
        distance: 625.0,
        from: GridStart::Line(DVec2::new(5004.0, 0.0)),
    };
    let output = build(&own).unwrap();
    let key = |n: usize| output.members[n].key.as_str();
    let halves = output.connections.iter().filter(|hung| !hung.is_whole);
    let hosts: Vec<&str> = halves.map(|hung| key(hung.host)).collect();
    assert_eq!(hosts, ["g1/beam+1"; 2]);
}

#[test]
fn a_floor_looks_the_same_from_everywhere() {
    let mut floor = l_shape();
    floor.openings = vec![hole(1, [6000.0, 7000.0], [0.0, 2000.0], 0.0)];
    floor.walls = vec![
        wall(1, (2000.0, 0.0), (2000.0, 8000.0), 100.0),
        wall(2, (0.0, 3000.0), (10_000.0, 3000.0), 100.0),
    ];
    floor.girders = vec![
        girder(
            1,
            (0.0, 4000.0),
            (10_000.0, 4000.0),
            240.0,
            GirderPlace::Flush,
        ),
        girder(
            2,
            (2500.0, 500.0),
            (7000.0, 2600.0),
            240.0,
            GirderPlace::Under,
        ),
    ];
    floor.rules.rim = Some(60.0);
    floor.rules.blocking.walls = true;
    floor.below = vec![
        Layer::new("", 30.0, "C24", LayerRole::BattensHorizontal),
        Layer::panel("", 12.5, "Gipsfaser"),
    ];
    let here = build(&floor).unwrap();
    let turn = DVec2::from_angle(0.7);
    let away = DVec2::new(-30_000.0, 12_345.6);
    let moved = |point: DVec2| away + turn.rotate(point);
    let mut there = floor.clone();
    there.corners = floor.corners.iter().map(|c| moved(*c)).collect();
    // Clockwise, with the numbers of the sides in their new order.
    there.corners.reverse();
    there.sides = vec![5, 4, 3, 2, 1, 6];
    there.along = turn.rotate(floor.along) * 3.0;
    there.openings[0].middle = moved(floor.openings[0].middle);
    // Given across the joists, and from the other end.
    there.openings[0].along = -turn.rotate(DVec2::X);
    there.openings[0].length = 1000.0;
    there.openings[0].width = 2000.0;
    for wall in &mut there.walls {
        (wall.from, wall.to) = (moved(wall.from), moved(wall.to));
    }
    for girder in &mut there.girders {
        (girder.from, girder.to) = (moved(girder.to), moved(girder.from));
    }
    let there = build(&there).unwrap();
    assert_eq!(here.members.len(), there.members.len());
    assert_eq!(here.panels.len(), there.panels.len());
    assert_eq!(here.connections, there.connections);
    for (a, b) in here.members.iter().zip(&there.members) {
        assert_eq!(a.key, b.key);
        assert!((a.length - b.length).abs() < 1e-6, "{}", a.key);
        let origin = moved(a.frame.origin().truncate());
        assert!(
            origin.distance(b.frame.origin().truncate()) < 1e-6,
            "{}",
            a.key
        );
    }
}

#[test]
fn what_cannot_be_built_is_refused() {
    let opening = |x: [f64; 2], y: [f64; 2]| {
        let opening = hole(1, x, y, 0.0);
        move |floor: &mut Floor| floor.openings = vec![opening]
    };
    let two = |x: [f64; 2]| {
        move |floor: &mut Floor| {
            floor.openings = vec![
                hole(1, [1000.0, 2000.0], [1000.0, 2000.0], 0.0),
                hole(2, x, [1000.0, 2000.0], 0.0),
            ];
        }
    };
    type Change<'a> = Box<dyn Fn(&mut Floor) + 'a>;
    let near = |needed| FloorError::OpeningNearEdge { opening: 1, needed };
    let close = FloorError::OpeningsTooClose {
        first: 1,
        second: 2,
    };
    let under = |line: [(f64, f64); 2], change: fn(&mut Girder)| -> Change {
        let mut own = girder(1, line[0], line[1], 240.0, GirderPlace::Flush);
        change(&mut own);
        Box::new(move |floor| floor.girders.push(own))
    };
    let whole = [(0.0, 2500.0), (8000.0, 2500.0)];
    let cases: Vec<(Change, FloorError)> = vec![
        (
            under([(0.0, 1000.0), (8000.0, 2500.0)], |_| {}),
            FloorError::GirderTurned(1),
        ),
        (
            under(whole, |girder| girder.section.height = 200.0),
            FloorError::GirderLow(1),
        ),
        (
            under(whole, |girder| girder.section.width = f64::NAN),
            FloorError::GirderSize(1),
        ),
        (
            under(whole, |girder| {
                girder.posts.as_mut().unwrap().foot = Some(2450.0);
            }),
            FloorError::PostsTooShort(1),
        ),
        (
            under([(9000.0, 2500.0), (12_000.0, 2500.0)], |_| {}),
            FloorError::GirderNowhere(1),
        ),
        (
            Box::new(|floor| {
                floor.girders = vec![girder(1, whole[0], whole[1], 240.0, GirderPlace::Flush); 2];
            }),
            FloorError::DuplicateGirder(1),
        ),
        // One across the other: under the joists, and where one that they hang in reaches below them.
        (
            Box::new(|floor| {
                floor.girders = vec![
                    girder(1, whole[0], whole[1], 280.0, GirderPlace::Flush),
                    girder(
                        2,
                        (4000.0, 0.0),
                        (4000.0, 5000.0),
                        240.0,
                        GirderPlace::Under,
                    ),
                ];
            }),
            FloorError::GirdersCross {
                first: 1,
                second: 2,
            },
        ),
        (
            Box::new(|floor| {
                floor.girders = vec![girder(1, whole[0], whole[1], 240.0, GirderPlace::Flush)];
                floor.openings = vec![hole(1, [3000.0, 4000.0], [1000.0, 2400.0], 0.0)];
            }),
            FloorError::GirderInOpening {
                girder: 1,
                opening: 1,
            },
        ),
        (Box::new(|f| f.level = f64::NAN), FloorError::NotFinite),
        (Box::new(|f| f.corners[0].x = 1.0e9), FloorError::TooLarge),
        (
            Box::new(|f| f.corners[1].x = 200_000.0),
            FloorError::TooLong,
        ),
        (Box::new(|f| f.corners.swap(0, 1)), FloorError::Crossing),
        (
            Box::new(|f| f.sides = vec![1]),
            FloorError::SideCount {
                corners: 4,
                sides: 1,
            },
        ),
        (Box::new(|f| f.along = DVec2::ZERO), FloorError::Direction),
        (
            Box::new(|f| f.rules.joist.height = f64::INFINITY),
            FloorError::Measure(Measure::Section),
        ),
        (
            Box::new(|f| {
                f.rules.spacing = Spacing::Grid {
                    distance: 80.0,
                    from: GridStart::First,
                };
            }),
            FloorError::Measure(Measure::Spacing),
        ),
        (
            Box::new(|f| f.sheets.width = 0.0),
            FloorError::Measure(Measure::Sheet),
        ),
        (
            Box::new(|f| f.above[0].role = LayerRole::Framing),
            FloorError::LayerKind,
        ),
        (
            Box::new(|f| {
                f.walls = vec![wall(3, (0.0, 0.0), (f64::NAN, 5.0), 100.0)];
            }),
            FloorError::Wall(3),
        ),
        (
            Box::new(|f| {
                f.walls = vec![wall(3, (0.0, 0.0), (900.0, 0.0), 100.0); 2];
            }),
            FloorError::Wall(3),
        ),
        // Two rims of 800 in a floor 1500 deep.
        (
            Box::new(|f| {
                (f.corners[2].y, f.corners[3].y) = (1500.0, 1500.0);
                f.rules.rim = Some(800.0);
            }),
            FloorError::Rim,
        ),
        (
            Box::new(|f| f.battens.spacing = 60.0),
            FloorError::Measure(Measure::Battens),
        ),
        // 100 m x 100 m in sheets of 100 x 100 would be a million.
        (
            Box::new(|f| {
                f.corners = [(0.0, 0.0), (1.0e5, 0.0), (1.0e5, 1.0e5), (0.0, 1.0e5)]
                    .map(|(x, y)| DVec2::new(x, y))
                    .to_vec();
                (f.sheets.width, f.sheets.length) = (100.0, 100.0);
            }),
            FloorError::TooManyParts,
        ),
        (
            Box::new(opening([7500.0, 8500.0], [1000.0, 2000.0])),
            FloorError::OpeningOutside(1),
        ),
        (
            Box::new(|f| {
                f.openings = vec![hole(1, [1000.0, 2000.0], [1000.0, 2000.0], 0.0)];
                f.openings[0].along = DVec2::ONE;
            }),
            FloorError::OpeningTurned(1),
        ),
        // 60 mm are too few for a trimmer of 80, at the side and at the end.
        (
            Box::new(opening([60.0, 1000.0], [1000.0, 2000.0])),
            near(80.0),
        ),
        (
            Box::new(opening([1000.0, 2000.0], [60.0, 2000.0])),
            near(80.0),
        ),
        (Box::new(two([1500.0, 2500.0])), close.clone()),
        (Box::new(two([2050.0, 3000.0])), close),
        (
            Box::new(|f| f.openings = vec![hole(1, [1000.0, 2000.0], [0.0, 1000.0], -5.0)]),
            FloorError::OpeningSize(1),
        ),
    ];
    for (index, (change, expected)) in cases.into_iter().enumerate() {
        let mut floor = rectangle();
        change(&mut floor);
        assert_eq!(bare(build(&floor).unwrap_err()), expected, "case {index}");
    }
}

/// A measure outside its limits is a `Measure` here, whatever it was; the numbers are told in the message.
fn bare(error: FloorError) -> FloorError {
    match error {
        FloorError::Outside { measure, .. } => FloorError::Measure(measure),
        other => other,
    }
}

#[test]
fn a_refused_measure_says_what_was_given_and_what_is_allowed() {
    // Sheets of 50 mm: 100 to 20000 mm are allowed.
    let mut floor = rectangle();
    floor.sheets.width = 50.0;
    assert_eq!(
        build(&floor).unwrap_err().german(),
        "Das Plattenmaß ist 50 mm; erlaubt ist von 100 bis 20000 mm."
    );
}

// A rectangle of 8000 x 4500 with studs of 100 around it. A side out of square by 100 costs the joists nothing. Behind a
// rim of 80 the 12 of the grid keep 20; the two at the edges lie along a wall. Between the walls all 14 have nothing,
// and with a rest of 60 none is short.
#[test]
fn joists_with_too_little_on_their_wall_are_named() {
    let grid = || (1..=12).map(|line| 625.0 * f64::from(line));
    let with = |ends: f64| {
        let all = [40.0].into_iter().chain(grid()).chain([7960.0]);
        all.map(|at| (at, ends)).collect::<Vec<_>>()
    };
    for (case, off, rim, from_edge, expected) in [
        ("out of square", 100.0, None, 50.0, Vec::new()),
        (
            "rim",
            0.0,
            Some(80.0),
            50.0,
            grid().map(|at| (at, 20.0)).collect(),
        ),
        ("between walls", 0.0, None, -65.0, with(0.0)),
        ("rest of 60", 0.0, None, 10.0, Vec::new()),
    ] {
        let far = 4500.0 + off;
        let mut floor = floor(&[(0.0, 0.0), (8000.0, 0.0), (8000.0, far), (0.0, 4500.0)]);
        floor.rules.rim = rim;
        let (low, high) = (from_edge, 8000.0 - from_edge);
        floor.walls = vec![
            wall(1, (0.0, low), (8000.0, low), 100.0),
            wall(2, (high, 0.0), (high, far), 100.0),
            wall(
                3,
                (0.0, 4500.0 - from_edge),
                (8000.0, far - from_edge),
                100.0,
            ),
            wall(4, (low, 0.0), (low, 4500.0), 100.0),
        ];
        let notes = build(&floor).unwrap().notes;
        let said = notes.iter().find_map(|note| match note {
            Note::ShortBearings(short) => Some(short.clone()),
            _ => None,
        });
        let said = said.unwrap_or_default();
        assert_eq!(said.len(), expected.len(), "{case}: {notes:?}");
        for ((at, on), (place, value)) in said.iter().zip(&expected) {
            assert!(
                (at - place).abs() < 0.1 && (on - value).abs() < 0.1,
                "{case}: {said:?}"
            );
        }
    }
}

fn short_bearings(floor: &Floor) -> Vec<(f64, f64)> {
    let notes = build(floor).unwrap().notes;
    let said = notes.into_iter().find_map(|note| match note {
        Note::ShortBearings(short) => Some(short),
        _ => None,
    });
    said.unwrap_or_default()
}

// 8000 x 4500 on a wall below and one above that ends in the middle: the joists beyond that have nothing there. If the
// upper wall runs through 1500 before the edge, all of them stand out over it, and that is meant so, also where a wall
// that runs with the joists comes up to the edge.
#[test]
fn a_joist_beside_the_end_of_a_wall_is_named_and_a_floor_that_stands_out_is_not() {
    let mut floor = floor(&[(0.0, 0.0), (8000.0, 0.0), (8000.0, 4500.0), (0.0, 4500.0)]);
    let below = wall(1, (0.0, 50.0), (8000.0, 50.0), 100.0);
    floor.walls = vec![below, wall(2, (0.0, 4450.0), (4000.0, 4450.0), 100.0)];
    let expected = [4375.0, 5000.0, 5625.0, 6250.0, 6875.0, 7500.0, 7960.0];
    assert_eq!(short_bearings(&floor), expected.map(|at| (at, 0.0)));

    floor.walls = vec![
        below,
        wall(2, (0.0, 3000.0), (8000.0, 3000.0), 100.0),
        wall(3, (50.0, 0.0), (50.0, 4500.0), 100.0),
    ];
    assert_eq!(short_bearings(&floor), []);

    // 8000 x 5000 on studs of 160. The front is set back by 1200 from x = 5000 on, and the joists there lie on that part and
    // on the back wall; those along X on the wall of the recess and on the right one.
    let mut house = rectangle();
    let back = wall(1, (8000.0, 4920.0), (0.0, 4920.0), 160.0);
    let left = wall(2, (80.0, 5000.0), (80.0, 0.0), 160.0);
    let front = wall(3, (0.0, 80.0), (5000.0, 80.0), 160.0);
    let right = wall(4, (7920.0, 1200.0), (7920.0, 5000.0), 160.0);
    let recess = [
        wall(5, (4920.0, 0.0), (4920.0, 1360.0), 160.0),
        wall(6, (4840.0, 1280.0), (8000.0, 1280.0), 160.0),
    ];
    house.walls = [&[back, left, front, right][..], &recess].concat();
    assert_eq!(short_bearings(&house), [], "set back");
    house.along = DVec2::X;
    assert_eq!(short_bearings(&house), [], "set back, along X");
    house.along = DVec2::Y;
    // All stand out over a front at 1200, a short wall lies at the edge.
    house.walls = vec![
        back,
        wall(3, (0.0, 1280.0), (8000.0, 1280.0), 160.0),
        wall(4, (0.0, 80.0), (1500.0, 80.0), 160.0),
    ];
    assert_eq!(short_bearings(&house), [], "a short wall at the edge");
    // The front is open up to 5000, with a girder under the joists there.
    house.walls = vec![back, left, wall(3, (5000.0, 80.0), (8000.0, 80.0), 160.0)];
    let under = |to: f64| girder(1, (0.0, 600.0), (to, 600.0), 240.0, GirderPlace::Under);
    house.girders = vec![under(5100.0)];
    assert_eq!(short_bearings(&house), [], "a girder in the open front");
    // Without walls nobody knows what the joists beyond a girder lie on.
    house.walls.clear();
    house.girders = vec![Girder {
        from: DVec2::new(0.0, 80.0),
        to: DVec2::new(4000.0, 80.0),
        ..under(0.0)
    }];
    assert_eq!(short_bearings(&house), [], "no walls");
}

// The side that leaves the straight one at (4500, y) goes from there by 388 to the right and down to 3500. The joist
// along the straight side, 80 wide, goes on beside it to the other end of the floor, whatever the angle.
#[test]
fn a_joist_runs_through_beside_a_slight_bend_into_the_floor() {
    for degrees in [62.0, 75.0, 80.0_f64] {
        for spacing in [625.0, 500.0] {
            let bend = 3500.0 + 388.0 * degrees.to_radians().tan();
            let mut floor = floor(&[
                (-160.0, -160.0),
                (8160.0, -160.0),
                (8160.0, 3500.0),
                (4888.0, 3500.0),
                (4500.0, bend),
                (4500.0, 7160.0),
                (-160.0, 7160.0),
            ]);
            floor.rules.spacing = Spacing::Grid {
                distance: spacing,
                from: GridStart::First,
            };
            let output = build(&floor).unwrap();
            let places = output.members.iter().map(place);
            let own =
                places.filter(|(x, _)| (x[0] - 4420.0).abs() < 0.1 && (x[1] - 4500.0).abs() < 0.1);
            let ys: Vec<[f64; 2]> = own.map(|(_, y)| y).collect();
            assert_eq!(ys, [[-160.0, 7160.0]], "{degrees} degrees, {spacing}");
        }
    }
}

// The right side leaves the joists by 10 degrees, and its wall runs with it, with the outer face of the studs 230 inside
// the edge. The joist at 6250 ends at the timber along the side and comes to the studs only 70 / sin 10 = 400 after that,
// at its right side, then it lies on them for 100 / sin 10 = 576.
#[test]
fn a_joist_that_meets_its_wall_at_a_flat_angle_lies_on_it() {
    let aside = 4500.0 * 10.0_f64.to_radians().tan();
    let mut floor = floor(&[
        (0.0, 0.0),
        (6000.0, 0.0),
        (6000.0 + aside, 4500.0),
        (0.0, 4500.0),
    ]);
    let inwards = 280.0 / 10.0_f64.to_radians().cos();
    floor.walls = vec![
        wall(1, (0.0, 50.0), (6000.0, 50.0), 100.0),
        wall(
            2,
            (6000.0 - inwards, 0.0),
            (6000.0 + aside - inwards, 4500.0),
            100.0,
        ),
        wall(3, (0.0, 4450.0), (6000.0 + aside, 4450.0), 100.0),
        wall(4, (50.0, 0.0), (50.0, 4500.0), 100.0),
    ];
    assert_eq!(short_bearings(&floor), []);
}

/// 14 000 x 9000 on walls with studs of 160, with a wall of 100 across the joists at y = 4500 and one along them at
/// x = 7000. No joist is longer than 6000.
fn in_pieces(joint: PieceJoint) -> Floor {
    let mut floor = floor(&[
        (0.0, 0.0),
        (14_000.0, 0.0),
        (14_000.0, 9000.0),
        (0.0, 9000.0),
    ]);
    floor.walls = vec![
        wall(1, (0.0, 80.0), (14_000.0, 80.0), 160.0),
        wall(2, (13_920.0, 0.0), (13_920.0, 9000.0), 160.0),
        wall(3, (14_000.0, 8920.0), (0.0, 8920.0), 160.0),
        wall(4, (80.0, 9000.0), (80.0, 0.0), 160.0),
        wall(5, (0.0, 4500.0), (14_000.0, 4500.0), 100.0),
        wall(6, (7000.0, 0.0), (7000.0, 9000.0), 100.0),
    ];
    floor.rules.longest = 6000.0;
    floor.rules.joint = joint;
    floor
}

/// The places of the joists in pieces: from where to where each piece lies along `y`, by its left side.
fn pieces(output: &FloorOutput, key: &str) -> Vec<(f64, [f64; 2])> {
    let keys = [key.to_owned(), format!("{key}+1"), format!("{key}+2")];
    let own = keys
        .iter()
        .filter_map(|key| output.members.iter().find(|m| m.key == *key));
    own.map(|member| {
        let ([left, _], along) = place(member);
        ((left * 10.0).round() / 10.0, along.map(f64::round))
    })
    .collect()
}

// 625 fits 22 times between the edges, and one lies on wall 6: 25 joists. Each half goes 4500 to the middle of wall 5 and
// 150 further. The second piece lies 80 to the right, and 80 to the left where the joist on wall 6 is in the way.
// The three that lie on a wall all along stay on it.
#[test]
fn joists_in_pieces_lie_side_by_side_over_the_wall() {
    let output = build(&in_pieces(PieceJoint::Beside)).unwrap();
    let joists = output.members.iter().filter(|m| m.section.height == 240.0);
    let lengths: Vec<f64> = joists.map(|m| m.length.round()).collect();
    assert_eq!(lengths.len(), 50);
    assert_eq!(lengths.iter().filter(|own| **own == 4650.0).count(), 44);
    let edges: Vec<&Member> = output
        .members
        .iter()
        .filter(|m| m.role == Role::Edge)
        .collect();
    let (near, far) = ([0.0, 4650.0], [4350.0, 9000.0]);
    let mut edges: Vec<_> = edges.iter().map(|m| place(m)).collect();
    edges.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
    assert_eq!(
        edges,
        [
            ([0.0, 80.0], [0.0, 4500.0]),
            ([0.0, 80.0], [4500.0, 9000.0]),
            ([13_920.0, 14_000.0], [0.0, 4500.0]),
            ([13_920.0, 14_000.0], [4500.0, 9000.0]),
        ]
    );
    // The grid counts from the left edge: joist 11 would lie at 6875 and moves aside by 5 for the one on the wall.
    for (key, left, right) in [
        ("joist1", 585.0, 665.0),
        ("joist10", 6210.0, 6290.0),
        ("joist11", 6830.0, 6750.0),
        ("joist12", 7460.0, 7540.0),
        ("joist22", 13_710.0, 13_790.0),
    ] {
        assert_eq!(pieces(&output, key), [(left, near), (right, far)], "{key}");
    }
    assert_eq!(
        pieces(&output, "w6/joist"),
        [(6960.0, [0.0, 4500.0]), (6960.0, [4500.0, 9000.0])]
    );
    assert_eq!(output.notes, [Note::Butted(vec![40.0, 7000.0, 13_960.0])]);
    assert!(output.splices.is_empty());

    // Without the walls along the edges those joists go aside as well, to where the floor is.
    let mut floor = in_pieces(PieceJoint::Beside);
    floor.walls.retain(|wall| ![2, 4].contains(&wall.id));
    let output = build(&floor).unwrap();
    let edges = output.members.iter().filter(|m| m.role == Role::Edge);
    let mut lefts: Vec<f64> = edges.map(|m| place(m).0[0].round()).collect();
    lefts.sort_by(f64::total_cmp);
    assert_eq!(lefts, [0.0, 80.0, 13_840.0, 13_920.0]);
    assert_eq!(output.notes, [Note::Butted(vec![7000.0])]);
}

// A wall 500 deep is 200 deeper than the overlap. Three walls across make pieces of 3000: the third one lies in line with the first.
// Both of a double joist go aside together, by 160.
#[test]
fn an_overlap_covers_the_wall_and_the_third_piece_lies_in_line_with_the_first() {
    let mut floor = in_pieces(PieceJoint::Beside);
    floor.walls[4].width = 500.0;
    let output = build(&floor).unwrap();
    assert_eq!(
        pieces(&output, "joist1"),
        [(585.0, [0.0, 4750.0]), (665.0, [4250.0, 9000.0])]
    );

    let mut floor = in_pieces(PieceJoint::Beside);
    floor.walls.truncate(4);
    floor.walls.extend([
        wall(5, (0.0, 3000.0), (14_000.0, 3000.0), 100.0),
        wall(6, (0.0, 6000.0), (14_000.0, 6000.0), 100.0),
    ]);
    floor.rules.longest = 4000.0;
    // A wall that runs askew by 1 in 14 has the pieces meet blunt; the other one still has them side by side.
    let mut askew = floor.clone();
    askew.walls[4].to.y = 4000.0;
    let output = build(&askew).unwrap();
    let [one, two, three] = pieces(&output, "joist1")[..] else {
        panic!("not three pieces");
    };
    // At 625 it is 3000 + 45.
    assert_eq!(one, (585.0, [0.0, 3045.0]));
    assert_eq!(two, (585.0, [3045.0, 6150.0]));
    assert_eq!(three, (665.0, [5850.0, 9000.0]));
    let three = [[0.0, 3150.0], [2850.0, 6150.0], [5850.0, 9000.0]];
    let output = build(&floor).unwrap();
    let lefts = [585.0, 665.0, 585.0];
    let wanted: Vec<_> = lefts.into_iter().zip(three).collect();
    assert_eq!(pieces(&output, "joist1"), wanted);
    assert_eq!(output.notes, [Note::Butted(vec![40.0, 13_960.0])]);

    floor.rules.double.joists = true;
    let output = build(&floor).unwrap();
    for (key, lefts) in [
        ("joist1", [545.0, 705.0, 545.0]),
        ("joist1b", [625.0, 785.0, 625.0]),
    ] {
        let wanted: Vec<_> = lefts.into_iter().zip(three).collect();
        assert_eq!(pieces(&output, key), wanted, "{key}");
    }
}

// The opening from 4700 to 7000 begins behind the wall: its header lies from 4620, so that nothing may run past the wall
// between the trimmers. Their second pieces hold the headers and stay, and the first ones go aside, away from the opening.
#[test]
fn trimmers_in_pieces_stay_at_their_opening() {
    let mut floor = in_pieces(PieceJoint::Beside);
    floor.openings = vec![hole(1, [3000.0, 4000.0], [4700.0, 7000.0], 0.0)];
    let output = build(&floor).unwrap();
    let headers = output.members.iter().filter(|m| m.role == Role::Header);
    let headers: Vec<_> = headers.map(place).collect();
    assert!(
        headers.contains(&([3000.0, 4000.0], [4620.0, 4700.0])),
        "{headers:?}"
    );
    let trimmers = output.members.iter().filter(|m| m.role == Role::Trimmer);
    let trimmers: Vec<_> = trimmers.map(place).collect();
    let (near, far) = ([0.0, 4650.0], [4350.0, 9000.0]);
    assert_eq!(
        trimmers,
        [
            ([2840.0, 2920.0], near),
            ([2920.0, 3000.0], far),
            ([4080.0, 4160.0], near),
            ([4000.0, 4080.0], far),
        ]
    );
    assert_eq!(output.notes, [Note::Butted(vec![40.0, 7000.0, 13_960.0])]);
}

// The girder between the joists from 6420 to 6580 ends at 5050. The joist at 5000 hangs in it with 4960 to 5040, and to the
// right it would hang there with 10 of its 80: it goes to the left. The one before it goes to the right as everywhere.
#[test]
fn a_piece_that_hangs_in_a_girder_stays_in_front_of_it() {
    let mut floor = in_pieces(PieceJoint::Beside);
    let (from, to) = ((1000.0, 6500.0), (5050.0, 6500.0));
    floor.girders = vec![girder(1, from, to, 240.0, GirderPlace::Flush)];
    let output = build(&floor).unwrap();
    let hung = output.members.iter().map(place);
    let hung = hung.filter(|(_, along)| along.map(f64::round) == [4350.0, 6420.0]);
    let mut lefts: Vec<f64> = hung.map(|([left, _], _)| left.round()).collect();
    lefts.sort_by(f64::total_cmp);
    assert_eq!(
        lefts,
        [1290.0, 1915.0, 2540.0, 3165.0, 3790.0, 4415.0, 4880.0]
    );
}

// Along the joists there are 24 or 25 battens, 60 wide, in the stretch before and behind each wall: at 30 and 13 970 along
// the edges, on the 22 joists of the grid and on the one over wall 6. Each lies on one joist from one wall to the next.
#[test]
fn battens_lie_on_the_joists_of_their_stretch() {
    let mut one = in_pieces(PieceJoint::Beside);
    one.above = vec![
        Layer::new("", 30.0, "C24", LayerRole::BattensVertical),
        Layer::panel("", 22.0, "OSB/3"),
    ];
    let mut two = one.clone();
    two.walls.truncate(4);
    two.walls.extend([
        wall(5, (0.0, 3000.0), (14_000.0, 3000.0), 100.0),
        wall(6, (0.0, 6000.0), (14_000.0, 6000.0), 100.0),
    ]);
    two.rules.longest = 4000.0;
    // Without walls along the edges their second pieces stand aside, and the battens with them.
    let mut aside = one.clone();
    aside.walls.retain(|wall| ![2, 4].contains(&wall.id));
    let near = [30.0, 625.0, 1250.0];
    let far = [30.0, 705.0, 1330.0];
    let moved = [120.0, 705.0, 1330.0];
    let whole = [(0.0, 4500.0, near), (4500.0, 9000.0, far)];
    let thirds = [
        (0.0, 3000.0, near),
        (3000.0, 6000.0, far),
        (6000.0, 9000.0, near),
    ];
    let halves = [(0.0, 4500.0, near), (4500.0, 9000.0, moved)];
    for (floor, count, stretches) in [
        (one, 25, &whole[..]),
        (two, 24, &thirds),
        (aside, 25, &halves),
    ] {
        let output = build(&floor).unwrap();
        let (battens, others): (Vec<&Member>, Vec<&Member>) = output
            .members
            .iter()
            .partition(|m| m.role == Role::CounterBatten);
        let places: Vec<_> = battens.iter().map(|m| place(m)).collect();
        assert_eq!(battens.len(), count * stretches.len(), "{places:?}");
        for (from, to, firsts) in stretches {
            let own = battens.iter().map(|m| place(m));
            let own = own.filter(|(_, y)| y.map(f64::round) == [*from, *to]);
            let mut middles: Vec<f64> = own.map(|(x, _)| (x[0] + 30.0).round()).collect();
            middles.sort_by(f64::total_cmp);
            assert_eq!(middles.len(), count, "{from}");
            assert_eq!(middles[..3], *firsts, "{from}");
        }
        for batten in battens {
            let (x, y) = place(batten);
            let is_under = |own: &&Member| {
                let (own_x, own_y) = place(own);
                let covers = |a: [f64; 2], b: [f64; 2]| a[0] < b[0] + 0.01 && a[1] > b[1] - 0.01;
                covers(own_x, x) && covers(own_y, y)
            };
            assert!(others.iter().any(is_under), "{} {x:?} {y:?}", batten.key);
        }
    }
}

// The upper edge rises by 900 over 14 000. The pieces behind the wall begin at 4350, and those at 13 085, 13 630 and 13 840
// end by 1.5, 31.4 and 44.9 further than 6000 from there, on their right side.
// With the wall at 5900 the first piece is 6050 long, but for the two at the edges, which stay blunt.
#[test]
fn joists_that_get_too_long_beside_each_other_are_counted() {
    let mut floor = in_pieces(PieceJoint::Beside);
    floor.corners[2].y = 10_400.0;
    floor.corners[3].y = 9500.0;
    floor.walls = vec![
        floor.walls[0],
        wall(3, (14_000.0, 10_320.0), (0.0, 9420.0), 160.0),
        floor.walls[4],
    ];
    let long = |floor: &Floor| {
        let notes = build(floor).unwrap().notes;
        let long = notes.iter().find_map(|note| match note {
            Note::LongJoists(count) => Some(*count),
            _ => None,
        });
        long.unwrap_or(0)
    };
    assert_eq!(long(&floor), 3);
    let mut floor = in_pieces(PieceJoint::Beside);
    floor.walls.truncate(4);
    floor
        .walls
        .push(wall(5, (0.0, 5900.0), (14_000.0, 5900.0), 100.0));
    assert_eq!(long(&floor), 22);
}

// On a wall of 60 each piece has 30, and the lap reaches over all of it. Joists 30 wide have an upright lap of 60, which
// does not cover a wall of 70.
#[test]
fn a_splice_over_the_whole_wall_is_no_short_bearing() {
    for (width, thick, lap, is_short) in [
        (80.0, 60.0, Lap::Level, false),
        (80.0, 60.0, Lap::Upright, false),
        (30.0, 70.0, Lap::Level, false),
        (30.0, 70.0, Lap::Upright, true),
    ] {
        let mut floor = in_pieces(PieceJoint::Splice);
        floor.walls[4].width = thick;
        floor.rules.joist.width = width;
        floor.rules.lap = lap;
        let notes = build(&floor).unwrap().notes;
        let short = notes.iter().any(|n| matches!(n, Note::ShortBearings(_)));
        assert_eq!(short, is_short, "{width} {lap:?}: {notes:?}");
    }
}

// Every joist but none at a header is spliced: 25, each piece still from joint to joint. Twice 240 lying, twice 80 upright.
#[test]
fn joists_in_pieces_are_spliced_in_one_line() {
    for (lap, length) in [
        (Lap::Level, 480.0),
        (Lap::Slanted, 480.0),
        (Lap::Upright, 160.0),
    ] {
        let mut floor = in_pieces(PieceJoint::Splice);
        floor.rules.lap = lap;
        let output = build(&floor).unwrap();
        assert_eq!(output.splices.len(), 25, "{lap:?}");
        for splice in &output.splices {
            let [a, b] = [splice.first, splice.second].map(|at| place(&output.members[at]));
            assert_eq!(a, (b.0, [0.0, 4500.0]));
            assert_eq!((b.1, splice.length), ([4500.0, 9000.0], length));
        }
        assert!(output.notes.is_empty());
    }
    // The header from 4620 to 4700 hangs in both trimmers where the upright lap ends, or in the lap.
    let mut floor = in_pieces(PieceJoint::Splice);
    floor.openings = vec![hole(1, [3000.0, 4000.0], [4700.0, 7000.0], 0.0)];
    let output = build(&floor).unwrap();
    assert_eq!(output.notes, [Note::Butted(vec![2960.0, 4040.0])]);
    // The steel of its hangers takes 42 beside it. The lying lap ends at 4740, the upright one at 4580, and the header is
    // 80 wide.
    for (lap, from, is_free) in [
        (Lap::Level, 4861.0, false),
        (Lap::Level, 4862.0, true),
        (Lap::Upright, 4701.0, false),
        (Lap::Upright, 4702.0, true),
    ] {
        let mut floor = in_pieces(PieceJoint::Splice);
        floor.rules.lap = lap;
        floor.openings = vec![hole(1, [3000.0, 4000.0], [from, 7000.0], 0.0)];
        let notes = build(&floor).unwrap().notes;
        assert_eq!(notes.is_empty(), is_free, "{lap:?} {from}: {notes:?}");
    }
    // A piece that hangs in a flush girder needs 80 for the hanger behind the lap. The girder is 160 wide.
    for (at, is_free) in [(4899.0, false), (4900.0, true)] {
        let mut floor = in_pieces(PieceJoint::Splice);
        floor.rules.split = true;
        let flush = GirderPlace::Flush;
        floor.girders = vec![girder(1, (0.0, at), (14_000.0, at), 240.0, flush)];
        let output = build(&floor).unwrap();
        assert_eq!(output.splices.len() == 25, is_free, "{at}");
        let is_named = |note: &Note| matches!(note, Note::Butted(_));
        assert_eq!(output.notes.iter().any(is_named), !is_free, "{at}");
    }

    // What is sawn longer than the joint counts: 4500 + 240 are more than 4700.
    let mut floor = in_pieces(PieceJoint::Splice);
    floor.rules.longest = 4700.0;
    assert!(matches!(
        build(&floor).unwrap().notes[..],
        [Note::LongJoists(25)]
    ));
    for overlap in [99.0, 2001.0, f64::NAN] {
        let mut floor = in_pieces(PieceJoint::Beside);
        floor.rules.overlap = overlap;
        let error = build(&floor).unwrap_err();
        assert_eq!(bare(error), FloorError::Measure(Measure::Overlap));
    }
}

/// Every part of a sloping floor is sawn square, so its upper and its lower face lie apart in plan by thickness x slope.
/// Over 4000 with joists of 240 and sheets of 22, down along X at 2 %: the top of the sheets is moved by 262 x 0.02 /
/// sqrt(1.0004) = 5.239, so they are (4000 - 5.239) x sqrt(1.0004) = 3995.560 long, 0.44 less than the joists allow.
/// `nearly` has a side that is made straight for the joists; the lower face of its sheets is the one that would pass it.
#[test]
fn no_layer_of_a_sloping_floor_stands_past_the_outline() {
    let square = [(0.0, 0.0), (4000.0, 0.0), (4000.0, 4000.0), (0.0, 4000.0)];
    let askew = [
        (0.0, 0.0),
        (5200.0, 60.0),
        (5090.0, 4130.0),
        (-85.0, 3980.0),
    ];
    let nearly = [(4.0, 0.0), (4000.0, 0.0), (4000.0, 4000.0), (0.0, 4000.0)];
    let bent = [
        (0.0, 0.0),
        (6000.0, 0.0),
        (6000.0, 5000.0),
        (2500.0, 5000.0),
        (2500.0, 3000.0),
        (0.0, 3000.0),
    ];
    let layered = |corners: &[(f64, f64)]| Floor {
        above: vec![
            Layer::panel("", 22.0, "OSB/3"),
            Layer::new("", 0.2, "PE", LayerRole::Membrane),
            Layer::new("", 30.0, "C24", LayerRole::BattensVertical),
            Layer::new("", 28.0, "C24", LayerRole::Boards),
        ],
        below: vec![
            Layer::new("", 30.0, "C24", LayerRole::BattensHorizontal),
            Layer::panel("", 12.5, "Gypsum"),
        ],
        ..floor(corners)
    };
    let turn = DVec2::from_angle(23.0_f64.to_radians());
    let shapes = [&square[..], &askew, &nearly, &bent];
    for (corners, percent, way) in shapes.into_iter().flat_map(|own| {
        let ways = [DVec2::X, -DVec2::X, DVec2::Y, DVec2::new(-0.6, 0.8)];
        [0.5, 2.0, 5.0]
            .into_iter()
            .flat_map(move |percent| ways.map(|way| (own, percent, way)))
    }) {
        for turn in [DVec2::X, turn] {
            let case = format!("{corners:?}, {percent} % along {way}, {turn}");
            let mut floor = layered(corners);
            for corner in &mut floor.corners {
                *corner = turn.rotate(*corner);
            }
            floor.along = turn.rotate(DVec2::Y);
            let rise = turn.rotate(way) * percent / 100.0;
            let output = build_sloping(&floor, &|_| 500.0, rise).unwrap();
            let panels = output.panels.iter().flat_map(|panel| {
                let faces = [0.0, panel.thickness];
                let ring = panel.outline.outer().iter();
                let points = ring.flat_map(move |at| faces.map(|up| at.extend(up)));
                points.map(|point| panel.frame.point_to_world(point))
            });
            let battens = output.members.iter().filter(|own| own.layer.is_some());
            let battens = battens.flat_map(|own| {
                let ends = [0.0, own.length].into_iter();
                let points = ends.flat_map(|x| [0.0, own.section.width].map(|y| (x, y)));
                let points = points
                    .flat_map(|(x, y)| [0.0, own.section.height].map(|z| DVec3::new(x, y, z)));
                points.map(|point| own.frame.point_to_world(point))
            });
            let rooms = output.rooms.iter().flat_map(|room| {
                let rings = room.outlines.iter().flat_map(|own| own.outer());
                rings.map(|at| {
                    output
                        .frame
                        .point_to_world(at.extend(room.up + room.thickness))
                })
            });
            // How far the furthest point stands past the line of a side, for points beside that side.
            let past = |point: DVec3| {
                let point = DVec2::new(turn.x, -turn.y).rotate(point.truncate());
                let nexts = corners.iter().cycle().skip(1);
                let sides = corners.iter().zip(nexts).filter_map(|(a, b)| {
                    let (a, b) = (DVec2::from(*a), DVec2::from(*b));
                    let along = (b - a).normalize();
                    let at = (point - a).dot(along);
                    let out = -(point - a).dot(along.perp());
                    (at > 20.0 && at < a.distance(b) - 20.0 && out < 40.0).then_some(out)
                });
                sides.fold(f64::MIN, f64::max)
            };
            let furthest = |points: Vec<DVec3>| {
                assert!(points.len() > 20, "{case}");
                points.into_iter().map(past).fold(f64::MIN, f64::max)
            };
            // Up to the line and not past it. A batten beside a side that is askew by less than 0.05 stays whole.
            let sheets = furthest(panels.chain(rooms).collect());
            assert!(sheets.abs() < 0.01, "{case}: {sheets}");
            let battens = furthest(battens.collect());
            assert!(battens.abs() < 0.06, "{case}: battens {battens}");
        }
    }

    let clockwise = [square[0], square[3], square[2], square[1]];
    for corners in [square, clockwise] {
        let output = build_sloping(&floor(&corners), &|_| 500.0, DVec2::X * -0.02).unwrap();
        let row = output.panels.iter().filter(|own| own.key.contains("/r0"));
        let widths = row.map(|own| {
            let outer = own.outline.outer().iter();
            outer.map(|at| at.x).fold(f64::MIN, f64::max)
        });
        let long: f64 = widths.sum();
        assert!((long - 3995.560).abs() < 0.01, "{corners:?}: {long}");
    }
}
