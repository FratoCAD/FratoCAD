//! Details that were drawn once and fitted into other walls.

use super::*;

/// Name, direction of the length, and the box in the coordinates of the place.
type Timber = (&'static str, Direction, [f64; 3], [f64; 3]);

const UP: Direction = Direction::Up;
const ALONG: Direction = Direction::Along;

fn drawn_at(lines: &Lines, first: u32, of_other: bool, timbers: &[Timber]) -> Vec<DrawnPart> {
    let parts = timbers.iter().zip(first..);
    let parts = parts.map(|((name, runs, low, high), id)| DrawnPart {
        name: (*name).to_owned(),
        of_other,
        ..DrawnPart::found(
            id,
            lines,
            Span {
                low: *low,
                high: *high,
            },
            *runs,
            false,
        )
        .unwrap()
    });
    parts.collect()
}

/// A wall 4000 long with a window of 1200 x 1200 at 1400, 900 above the floor.
fn sample() -> WallSet {
    let wall = framing_wall(W1, (0.0, 0.0), (4000.0, 0.0), Side::Left);
    let window = Opening::window(OpeningId(1), W1, 1400.0, 1200.0, 1200.0, 900.0);
    one(wall, vec![window])
}

fn window_of(timbers: &[Timber]) -> Drawn {
    let lines = opening_spot(&sample(), OpeningId(1)).unwrap().lines;
    Drawn {
        parts: drawn_at(&lines, 1, false, timbers),
        lines,
        ..Drawn::default()
    }
}

fn with_window(wall: &mut Wall, drawn: Drawn) {
    wall.details.window = Some(OpeningRules::default());
    wall.details.drawn.insert(Situation::Window, drawn);
}

/// The boxes of the drawn timbers by name: along the wall, across it and up.
fn boxes(out: &WallOutput) -> Vec<(&str, [f64; 6])> {
    let own = out.members.iter().filter(|m| !m.name.is_empty());
    let own = own.map(|m| {
        let (a, z) = (m.wall_min, m.wall_max);
        (m.name.as_str(), [a.x, z.x, a.y, z.y, a.z, z.z])
    });
    own.collect()
}

fn box_of(out: &WallOutput, name: &str) -> [f64; 6] {
    let all = boxes(out);
    let own = all.iter().find(|(own, _)| *own == name);
    own.unwrap_or_else(|| panic!("no {name} in {all:?}")).1
}

// The window of the sample, seen from the room: a board of 24 that lines the left edge from the sill to the
// lintel, a stud 40 beside that edge from plate to plate, a lintel over the board and the edges that
// reaches 40 past both, at the face of the room, and a mullion in the middle.
//
// The other window is 900 x 1400, 800 above the floor, in a wall of 5000 x 2800 with studs 200 deep. Its
// plates end at 60 and begin at 2800 - 2 * 60 = 2680, the lintel lies on 800 + 1400 = 2200. From 1000 to 1900:
//
// - board 24 thick at the left edge, 200 deep, 800 to 2200, though it was drawn half a millimetre short of the lintel;
// - stud 60 wide, 40 beside the edge, 200 deep, 60 to 2680;
// - lintel from 40 before the one edge to 40 behind the other, 60 x 160 as it was, at 0 to 60;
// - mullion 60 wide around the middle at 1450.
//
// In a wall whose body is on the other side one sees it the other way round from the room: left is at 1900.
#[test]
fn a_drawn_window_fits_into_another_wall() {
    let drawn = window_of(&[
        ("board", UP, [0.0, 0.0, 900.0], [24.0, 160.0, 2099.5]),
        ("stud", UP, [-100.0, 0.0, 60.0], [-40.0, 160.0, 2380.0]),
        (
            "lintel",
            ALONG,
            [-40.0, 0.0, 2100.0],
            [1240.0, 60.0, 2260.0],
        ),
        ("mullion", UP, [570.0, 0.0, 900.0], [630.0, 160.0, 2100.0]),
    ]);
    for (side, board, stud) in [
        (Side::Left, [1000.0, 1024.0], [900.0, 960.0]),
        (Side::Right, [1876.0, 1900.0], [1940.0, 2000.0]),
    ] {
        let mut wall = framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), side);
        wall.height = 2800.0;
        wall.layers = vec![Layer::framing(200.0)];
        with_window(&mut wall, drawn.clone());
        let window = Opening::window(OpeningId(1), W1, 1000.0, 900.0, 1400.0, 800.0);
        let set = one(wall, vec![window]);
        let out = build(&set).unwrap();
        let expected = [
            ("board", [board[0], board[1], 0.0, 200.0, 800.0, 2200.0]),
            ("stud", [stud[0], stud[1], 0.0, 200.0, 60.0, 2680.0]),
            ("lintel", [960.0, 1940.0, 0.0, 60.0, 2200.0, 2360.0]),
            ("mullion", [1420.0, 1480.0, 0.0, 200.0, 800.0, 2200.0]),
        ];
        for (name, expected) in expected {
            assert_eq!(box_of(&out, name), expected, "{side:?} {name}");
        }
        assert_nothing_overlaps(&set, &out);
        // Nothing that the rules would put there is left but the short studs of the grid at 1250, over the
        // lintel and down from the sill.
        for role in [
            MemberRole::King,
            MemberRole::Jack,
            MemberRole::Lintel,
            MemberRole::Sill,
        ] {
            assert_eq!(count(&out, role), 0, "{role:?}");
        }
        assert_extent(&out, "w1/l0/o1/above2", [1220.0, 1280.0, 2360.0, 2680.0]);
        assert_extent(&out, "w1/l0/o1/below2", [1220.0, 1280.0, 60.0, 800.0]);
    }
}

// The corner of two walls of 160: the first one runs through to 6160. It has its end stud, and another one
// lying flat behind it at the room; the second one its end stud at 0. With studs of 200 the flat one stays
// where it was beside the end stud: 200 - 60 = 140 before the corner, 160 long, so 20 reach into the
// room. A strip of 100 x 1000 outside of the studs takes its room out of a sheet there.
#[test]
fn a_drawn_corner_fits_other_walls_at_either_end() {
    let corner = |depth: f64, is_turned: bool, end: (f64, f64)| {
        let ends = [((0.0, 0.0), (6000.0, 0.0)), ((6000.0, 0.0), end)];
        let mut walls = ends.map(|(from, to)| {
            let (from, to, side) = if is_turned {
                (to, from, Side::Left)
            } else {
                (from, to, Side::Right)
            };
            let mut wall = framing_wall(W1, from, to, side);
            wall.layers = vec![Layer::framing(depth)];
            wall
        });
        walls[1].id = W2;
        WallSet {
            walls: walls.to_vec(),
            ..WallSet::default()
        }
    };
    let square = (6000.0, 4000.0);
    let found = corner_spots(&corner(160.0, false, square)).unwrap();
    let [spots] = found.as_slice() else {
        panic!("{found:?}");
    };
    assert_eq!((spots.runs.wall, spots.butts.wall), (W1, W2));
    let of_first = [
        ("end", UP, [-160.0, 0.0, 60.0], [-100.0, 160.0, 2380.0]),
        ("flat", UP, [-100.0, 0.0, 60.0], [60.0, 60.0, 2380.0]),
    ];
    let of_second = [("second", UP, [0.0, 0.0, 60.0], [60.0, 160.0, 2380.0])];
    let mut parts = drawn_at(&spots.runs.lines, 1, false, &of_first);
    parts.extend(drawn_at(&spots.butts.lines, 5, true, &of_second));
    let drawn = Drawn {
        id: 0,
        lines: spots.runs.lines.clone(),
        other: Some(spots.butts.lines.clone()),
        parts,
    };
    let with = |mut set: WallSet| {
        set.walls[0].details.corner = Some(CornerRules::default());
        let details = &mut set.walls[0].details;
        details.drawn.insert(Situation::Corner, drawn.clone());
        set
    };
    for (is_turned, end, flat, second) in [
        (false, [6140.0, 6200.0], [5980.0, 6140.0], [0.0, 60.0]),
        (true, [-200.0, -140.0], [-140.0, 20.0], [3940.0, 4000.0]),
    ] {
        let set = with(corner(200.0, is_turned, square));
        let out = build(&set).unwrap();
        for (name, along, deep) in [
            ("end", end, 200.0),
            ("flat", flat, 60.0),
            ("second", second, 200.0),
        ] {
            let expected = [along[0], along[1], 0.0, deep, 60.0, 2380.0];
            assert_eq!(box_of(&out, name), expected, "{is_turned} {name}");
        }
        assert_nothing_overlaps(&set, &out);
        // The other end of each wall has the stud of the rules.
        assert_eq!(count(&out, MemberRole::EndStud), 2);
        assert_eq!(count(&out, MemberRole::CornerStud), 0);

        let strip = ("strip", UP, [100.0, 160.0, 500.0], [200.0, 175.0, 1500.0]);
        let strip = drawn_at(&spots.runs.lines, 9, false, &[strip]);
        let area = |strip: Vec<DrawnPart>| {
            let mut set = set.clone();
            let wall = &mut set.walls[0];
            wall.layers.push(Layer::panel("Sheathing", 15.0, "OSB"));
            let mut drawn = drawn.clone();
            drawn.parts.extend(strip);
            wall.details.drawn.insert(Situation::Corner, drawn);
            let out = build(&set).unwrap();
            let sheets = out.panels.iter().map(|panel| panel.outline.area());
            sheets.sum::<f64>()
        };
        assert!(close(area(vec![]) - area(strip), 100.0 * 1000.0));
    }

    // At another angle the rules build it, and that is said.
    let out = build(&with(corner(160.0, false, (7000.0, 4000.0)))).unwrap();
    assert!(boxes(&out).is_empty());
    assert_eq!(count(&out, MemberRole::CornerStud), 1);
    let note = DrawnNote::NotSquare {
        wall: W1,
        other: W2,
    };
    assert_eq!(out.drawn_notes, [note]);
}

// The window of the sample with single parts, each in a place where it does not go as it was drawn.
//
// - Two boards, 100 at the left and 100 at the right edge, are 200 together: in a window of 150 they
//   overlap, and both stay.
// - A sill from 100 behind the left edge to 100 before the right one has no length in a window of 150.
// - A lintel of 160 over a window that ends 100 below the plates at 2380.
// - A stud 40 beside the edge of a window that is 80 from the end of the wall would begin at -20: it gives
//   way to the end stud. A short one that carries something cannot.
// - A stud drawn down to the floor and up to the top: 1000 to 1060, plates cut there.
#[test]
fn what_does_not_fit_is_said_or_refused() {
    let left = ("left", UP, [0.0, 0.0, 900.0], [100.0, 160.0, 2100.0]);
    let right = ("right", UP, [1100.0, 0.0, 900.0], [1200.0, 160.0, 2100.0]);
    let sill = ("sill", ALONG, [100.0, 0.0, 840.0], [1100.0, 160.0, 900.0]);
    let lintel = ("lintel", ALONG, [0.0, 0.0, 2100.0], [1200.0, 60.0, 2260.0]);
    let stud = ("stud", UP, [-100.0, 0.0, 60.0], [-40.0, 160.0, 2380.0]);
    let short = ("short", UP, [-100.0, 0.0, 60.0], [-40.0, 160.0, 2100.0]);
    let through = ("through", UP, [-60.0, 0.0, 0.0], [0.0, 160.0, 2500.0]);
    let build_with = |timbers: &[Timber], position: f64, width: f64, height: f64| {
        let mut set = sample();
        with_window(&mut set.walls[0], window_of(timbers));
        let window = Opening::window(OpeningId(1), W1, position, width, height, 900.0);
        set.openings = vec![window];
        build(&set)
    };
    let no_room = |part: &str| WallError::DrawnDoesNotFit {
        wall: W1,
        opening: Some(OpeningId(1)),
        part: part.to_owned(),
    };

    let out = build_with(&[left, right], 1060.0, 150.0, 1200.0).unwrap();
    let note = DrawnNote::Overlap {
        wall: W1,
        opening: Some(OpeningId(1)),
        parts: ["left", "right"].map(str::to_owned),
    };
    assert_eq!(out.drawn_notes, [note]);
    assert_eq!(boxes(&out).len(), 2);

    let refused = build_with(&[sill], 1060.0, 150.0, 1200.0);
    assert_eq!(refused, Err(no_room("sill")));
    let refused = build_with(&[lintel], 1060.0, 1200.0, 1380.0);
    assert_eq!(refused, Err(no_room("lintel")));

    let out = build_with(&[stud], 80.0, 1200.0, 1200.0).unwrap();
    assert!(boxes(&out).is_empty());
    let refused = build_with(&[short], 80.0, 1200.0, 1200.0);
    let too_close = WallError::OpeningTooClose {
        opening: OpeningId(1),
        other: None,
    };
    assert_eq!(refused, Err(too_close));

    let out = build_with(&[through], 1060.0, 1200.0, 1200.0).unwrap();
    assert_eq!(
        box_of(&out, "through"),
        [1000.0, 1060.0, 0.0, 160.0, 0.0, 2500.0]
    );
    assert_extent(&out, "w1/l0/bottom-plate0", [0.0, 1000.0, 0.0, 60.0]);
    assert_extent(&out, "w1/l0/bottom-plate1", [1060.0, 4000.0, 0.0, 60.0]);
    assert_extent(&out, "w1/l0/top-plate1", [0.0, 1000.0, 2380.0, 2440.0]);
    assert_extent(&out, "w1/l0/top-plate2-1", [1060.0, 4000.0, 2440.0, 2500.0]);

    // On a slope every stud is cut to the piece of the plate that it stands on.
    let mut set = sample();
    with_window(&mut set.walls[0], window_of(&[through]));
    set.walls[0].foot = Some((DVec2::ZERO, DVec2::new(4000.0, 200.0)));
    set.openings = vec![Opening::window(
        OpeningId(1),
        W1,
        1060.0,
        1200.0,
        1000.0,
        900.0,
    )];
    let out = build(&set).unwrap();
    let mut plates = std::collections::BTreeSet::new();
    for stud in &out.members {
        for key in stud.cuts.iter().filter_map(|cut| cut.plate.as_ref()) {
            let plate = out.members.iter().find(|own| own.key == *key).unwrap();
            let is_below = plate.wall_min.x < stud.wall_max.x && plate.wall_max.x > stud.wall_min.x;
            assert!(is_below, "{} on {key}", stud.key);
            plates.insert(key.as_str());
        }
    }
    let both = ["w1/l0/bottom-plate0", "w1/l0/bottom-plate1"];
    assert_eq!(plates.into_iter().collect::<Vec<_>>(), both);
}

// The window of the sample lies from 1400 to 2600 along the wall, 900 to 2100 up. A mullion of 60 in its middle, from
// 1970 to 2030, leaves two fields of 570. A transom of 60 at 1500 divides the left one into 600 below it and 540
// above. A board of 30 at the edge that ends below the lintel is in the gap around a window; a post that ends there
// is in its way.
//
// The sheets are cut around each field: those around the window in the left one reach 35 into it, 500 x 1130, those in
// the right one end at its edges, 570 x 1200, so they cover the mullion. A strip of 200 that somebody drew over it, from
// 1900 to 2100 and from 900 to 2100, takes only its own room from them besides: 1935 to 2030 over the whole height, and
// 35 x 35 above and below the left hole. A patch of 100 x 200 on the mullion takes 1950 to 2030, and they go on covering
// the mullion above and below it.
//
// A post from 1550 to 1650 leaves a strip of 150 at the left edge. No window fits into that, but it stays open: the
// sheets leave out 150 and 950. An opening of 440 has only 190 left on the other
// side, so no window fits at all, and both strips stay open.
#[test]
fn timbers_in_an_opening_make_fields_of_it() {
    let mullion = ("mullion", UP, [570.0, 0.0, 900.0], [630.0, 160.0, 2100.0]);
    let transom = ("transom", ALONG, [0.0, 0.0, 1500.0], [570.0, 160.0, 1560.0]);
    let board = ("board", UP, [0.0, 0.0, 900.0], [30.0, 160.0, 1700.0]);
    let post = ("post", UP, [570.0, 0.0, 900.0], [630.0, 160.0, 1700.0]);
    let early = ("early", UP, [150.0, 0.0, 900.0], [250.0, 160.0, 2100.0]);
    let strip = ("strip", UP, [500.0, 160.0, 900.0], [700.0, 175.0, 2100.0]);
    let patch = ("patch", UP, [550.0, 160.0, 1400.0], [650.0, 175.0, 1600.0]);
    let with = |timbers: &[Timber]| {
        let mut set = sample();
        let wall = &mut set.walls[0];
        wall.layers.push(Layer::panel("Sheathing", 15.0, "OSB"));
        with_window(wall, window_of(timbers));
        set
    };
    let whole = [1400.0, 900.0, 1200.0, 1200.0];
    let left = [1400.0, 900.0, 570.0, 1200.0];
    let right = [2030.0, 900.0, 570.0, 1200.0];
    let below = [1400.0, 900.0, 570.0, 600.0];
    let above = [1400.0, 1560.0, 570.0, 540.0];
    let beside = [1650.0, 900.0, 950.0, 1200.0];
    let narrow = [1400.0, 900.0, 150.0, 1200.0];
    let cases = [
        (
            vec![mullion],
            vec![left, right],
            vec![],
            vec!["mullion"],
            None,
        ),
        (
            vec![transom, mullion],
            vec![below, above, right],
            vec![],
            vec!["mullion", "transom"],
            None,
        ),
        (vec![early], vec![beside], vec![narrow], vec!["early"], None),
        (vec![board], vec![whole], vec![], vec![], None),
        (vec![post], vec![whole], vec![], vec![], Some("post")),
    ];
    for (timbers, expected, narrow, between, in_way) in cases {
        let fields = opening_fields(&with(&timbers), OpeningId(1)).unwrap();
        let sizes = |fields: &[Field]| -> Vec<[f64; 4]> {
            let sizes = fields
                .iter()
                .map(|f| [f.position, f.sill, f.width, f.height]);
            sizes.collect()
        };
        assert_eq!(sizes(&fields.all), expected);
        assert_eq!(sizes(&fields.narrow), narrow);
        assert_eq!(fields.between, between);
        assert_eq!(fields.in_way.as_deref(), in_way);
    }

    let around = Reach {
        start: 35.0,
        end: 35.0,
        bottom: 35.0,
        top: 35.0,
    };
    let both = 500.0 * 1130.0 + 570.0 * 1200.0;
    let none = Reach::default();
    for (timbers, width, reach, open) in [
        (&[mullion] as &[Timber], 1200.0, around, both),
        (
            &[mullion, strip],
            1200.0,
            around,
            both + 95.0 * 1200.0 + 2.0 * 35.0 * 35.0,
        ),
        (&[mullion, patch], 1200.0, around, both + 80.0 * 200.0),
        (&[early], 1200.0, none, (150.0 + 950.0) * 1200.0),
        (&[early], 440.0, none, (150.0 + 190.0) * 1200.0),
    ] {
        let mut set = with(timbers);
        set.openings[0].width = width;
        set.openings[0].reaches = vec![none, reach];
        set.openings[0].further = vec![vec![none; 2]];
        let out = build(&set).unwrap();
        let sheets = out.sums_of(W1).unwrap().layers[1].panel_area;
        assert!(close(sheets, 4000.0 * 2500.0 - open), "{sheets}");
    }
}

// A rail of 60 that was drawn 100 above the bottom plate, at 160 to 220, is repeated up to 100 below the top
// plates at 2380. That is 2280 - 160 = 2120 from the lower side of the first to the upper side of the last
// one, 2060 from one to the other: every 600 at 160, 760, 1360, 1960 and the last one at 2220, or four at
// equal distances of 686.667.
#[test]
fn a_part_is_repeated_between_its_lines() {
    let rail = ("rail", ALONG, [-460.0, 0.0, 160.0], [-60.0, 60.0, 220.0]);
    for (by, expected) in [
        (
            Spacing::Every(600.0),
            vec![160.0, 760.0, 1360.0, 1960.0, 2220.0],
        ),
        (Spacing::Count(4), vec![160.0, 846.667, 1533.333, 2220.0]),
    ] {
        let mut drawn = window_of(&[rail]);
        drawn.parts[0].spread = Some(Spread {
            direction: UP,
            to: Line::PlatesUnder,
            by,
        });
        let mut set = sample();
        with_window(&mut set.walls[0], drawn);
        let out = build(&set).unwrap();
        let low = boxes(&out).into_iter().map(|(_, own)| own[4]);
        let low: Vec<f64> = low.map(|h| (h * 1000.0).round() / 1000.0).collect();
        assert_eq!(low, expected, "{by:?}");
    }
}

// A joint drawn in a wall of 6000 with its joint at 3000: on the left a stud of 60, on the right one of 80 that
// is 20 away from the joint, in the wall outside a board from 100 left to 120 right of the joint. A block of 60 lies
// against the left stud, 1000 to 1300 up, and is in the element of this stud alone.
//
// In another wall the joint is wanted at 3125, a line of the grid. The left element ends with its stud at
// 3065 to 3125, the right one has its own from 3145 to 3225 and the plates begin at 3125 all the same. The
// board from 3025 to 3245 belongs to none of them. In a wall whose body is on the other side left is where u is
// larger, and the board goes from 3005 to 3225.
//
// The rules need 60 on each side, what is drawn 120: a window up to 2900 with a jack and a king up to 3020 would
// leave room at 3125 for the rules, but the board begins at 3005 there. The next line is 3750.
//
// Under an edge that rises from 2000 to 3500, 1 in 4, a board from 300 left of the joint on ends where the wall is lowest
// over the whole of it, at 2700: 2000 + 2700 / 4 = 2675. A post of 80 in the framing across the joint is cut to the slope as
// a stud is. The edge is at 2740 to 2760 over it, and the two plates of 60 are 120 * root 17 / 4 thick upright. With the
// ridge over the joint, 2750 high, the edge is at 2740 at both sides of the post, and that has two cuts.
#[test]
fn a_drawn_joint_is_shared_by_two_elements() {
    let with_joint = |side: Side, position: f64| {
        let mut wall = framing_wall(W1, (0.0, 0.0), (6000.0, 0.0), side);
        wall.joints = vec![WallJoint { id: 1, position }];
        wall
    };
    let lines = joint_spot(&one(with_joint(Side::Left, 3000.0), vec![]), W1, 3000.0);
    let lines = lines.unwrap().lines;
    let board = ("board", UP, [-100.0, 160.0, 0.0], [120.0, 180.0, 2500.0]);
    let parts = drawn_at(
        &lines,
        1,
        false,
        &[
            ("left", UP, [-60.0, 0.0, 60.0], [0.0, 160.0, 2380.0]),
            ("right", UP, [20.0, 0.0, 60.0], [100.0, 160.0, 2380.0]),
            ("block", UP, [-120.0, 0.0, 1000.0], [-60.0, 160.0, 1300.0]),
            board,
        ],
    );
    let drawn = Drawn {
        id: 0,
        lines,
        other: None,
        parts,
    };
    for (side, left, right, block, board) in [
        (
            Side::Left,
            (3065.0, 3125.0, 0),
            (3145.0, 3225.0, 1),
            (3005.0, 3065.0, 0),
            (3025.0, 3245.0),
        ),
        (
            Side::Right,
            (3125.0, 3185.0, 1),
            (3025.0, 3105.0, 0),
            (3185.0, 3245.0, 1),
            (3005.0, 3225.0),
        ),
    ] {
        let mut wall = with_joint(side, 3125.0);
        wall.details.joint = Some(JointRules {
            longest: 0.0,
            heaviest: 0.0,
            ..JointRules::default()
        });
        wall.details.drawn.insert(Situation::Joint, drawn.clone());
        let set = one(wall.clone(), vec![]);
        let out = build(&set).unwrap();
        for (name, (from, to, segment), (low, high)) in [
            ("left", left, (60.0, 2380.0)),
            ("right", right, (60.0, 2380.0)),
            ("block", block, (1000.0, 1300.0)),
        ] {
            let own = out.members.iter().filter(|m| m.name == name);
            let own: Vec<_> = own.map(|m| m.segment).collect();
            assert_eq!(own, [Some(segment)], "{side:?} {name}");
            let expected = [from, to, 0.0, 160.0, low, high];
            assert_eq!(box_of(&out, name), expected, "{side:?} {name}");
        }
        let loose = out.members.iter().filter(|m| m.segment.is_none());
        let loose: Vec<_> = loose
            .map(|m| (m.name.as_str(), m.wall_min.x, m.wall_max.x))
            .collect();
        assert_eq!(loose, [("board", board.0, board.1)], "{side:?}");
        assert_nothing_overlaps(&set, &out);
        // The other ends have the studs of the rules, and the plates meet at the joint.
        assert_eq!(count(&out, MemberRole::EndStud), 2);
        assert_extent(&out, "w1/l0/j1/bottom-plate0", [3125.0, 6000.0, 0.0, 60.0]);

        let window = Opening::window(OpeningId(1), W1, 1700.0, 1200.0, 1200.0, 900.0);
        let out = build(&one(wall, vec![window])).unwrap();
        assert_eq!(out.segments[1].from, 3750.0, "{side:?}");
    }

    let post = ("post", UP, [-40.0, 0.0, 60.0], [40.0, 160.0, 2380.0]);
    let board = ("board", UP, [-300.0, 160.0, 0.0], [120.0, 180.0, 2500.0]);
    let drawn = Drawn {
        parts: drawn_at(&drawn.lines, 1, false, &[post, board]),
        ..drawn
    };
    let plates = 120.0 * 17.0_f64.sqrt() / 4.0;
    for (edge, cuts, highest, middle) in [
        (vec![(0.0, 2000.0), (6000.0, 3500.0)], 1, 2760.0, 2750.0),
        (
            vec![(0.0, 2000.0), (3000.0, 2750.0), (6000.0, 2000.0)],
            2,
            2750.0,
            2745.0,
        ),
    ] {
        let mut wall = with_joint(Side::Left, 3000.0);
        wall.line = line(&edge);
        wall.details.joint = Some(JointRules {
            longest: 0.0,
            heaviest: 0.0,
            ..JointRules::default()
        });
        wall.details.drawn.insert(Situation::Joint, drawn.clone());
        let out = build(&one(wall, vec![])).unwrap();
        let expected = [2700.0, 3120.0, 160.0, 180.0, 0.0, 2675.0];
        assert_eq!(box_of(&out, "board"), expected);
        let post = out.members.iter().find(|m| m.name == "post").unwrap();
        // It ends at the plates of two elements, so none of them is named.
        let own: Vec<_> = post.cuts.iter().map(|cut| &cut.plate).collect();
        assert_eq!((post.segment, own), (None, vec![&None; cuts]));
        assert!(
            close(post.wall_max.z, highest - plates),
            "{cuts}: {:?}",
            post.wall_max
        );
        let volume = (middle - plates - 60.0) * 80.0 * 160.0;
        assert!(
            close(post.volume(), volume),
            "{cuts}: {} {volume}",
            post.volume()
        );
    }
}

// Posts of 100 in an opening, by where they begin.
//
// - 300 and 800 of 1200 leave 300, 400 and 300. The detail is drawn on: the first post stands at 150 and the second one is
//   gone, so there are a strip of 150 and a field of 950. That goes on what was between the posts, also if only the first
//   field has a window: this one got too narrow.
// - 300 and 800 of 1500, and another detail with a post at 800, which has the number of the first one. The field behind it is
//   as it was, and the one before it begins as the first one did.
// - The same, but the other detail has its post at 150, and only the first field has a window. The strip of 150 is not what
//   became of that field, for the post is another one: the window has the only field there is.
// - 200 from the left and 300 from the right edge leave 800 of 1400 between them and nothing of 600, and a transom divides what
//   is behind the second one. Nothing goes on what was between them.
#[test]
fn a_field_goes_on_by_what_is_around_it() {
    let post = |name, along: f64| {
        (
            name,
            UP,
            [along, 0.0, 900.0],
            [along + 100.0, 160.0, 2100.0],
        )
    };
    let transom = (
        "transom",
        ALONG,
        [1000.0, 0.0, 1500.0],
        [1200.0, 160.0, 1600.0],
    );
    let two = vec![post("a", 300.0), post("b", 800.0)];
    let beside = vec![post("a", 200.0), post("b", 900.0)];
    let divided = [beside.clone(), vec![transom]].concat();
    let fields = |(id, width, timbers): (u64, f64, Vec<Timber>)| {
        let mut set = sample();
        let drawn = Drawn {
            id,
            ..window_of(&timbers)
        };
        with_window(&mut set.walls[0], drawn);
        set.openings[0].width = width;
        opening_fields(&set, OpeningId(1)).unwrap()
    };
    for (before, now, wanted, expected) in [
        (
            (1, 1200.0, two.clone()),
            (1, 1200.0, vec![post("a", 150.0)]),
            vec![0],
            vec![(1, 0)],
        ),
        (
            (1, 1500.0, two.clone()),
            (2, 1500.0, vec![post("c", 800.0)]),
            vec![0, 1, 2],
            vec![(0, 0), (2, 1)],
        ),
        (
            (1, 1500.0, two),
            (2, 1500.0, vec![post("c", 150.0)]),
            vec![0],
            vec![(0, 0)],
        ),
        (
            (1, 1400.0, beside),
            (1, 600.0, divided),
            vec![0, 1, 2],
            vec![(0, 0), (2, 1)],
        ),
    ] {
        let places = fields(before).followed(&fields(now), |field| wanted.contains(&field));
        assert_eq!(places.into_iter().collect::<Vec<_>>(), expected);
    }
}

// A joint at 3000 in a wall of 6000 x 2500 with a sheet of 15 outside. Across it lie a strip of 200 x 1000 in the depth of
// the sheet and one of these: a post of 80 from the foot of the wall to under the top plates, a short one that ends 940 above
// the bottom plate, a stud of 80 between the plates, or a block of 200 x 50 that begins 10 under or 2 over the upper side
// of the bottom plate. The sheets of both elements leave out half of the strip each and nothing else, and the bottom plates what lies over
// them: 80 or 200 of 6000, and nothing for the stud. The block 2 over the plate is in its way on a slope, where that rises by
// 20 under it.
//
// On a slope of 1 in 10 all heights are the same upright, and plates of 60 square to it are 60 * root 1.01 thick upright. The
// strip is held by the plates at both ends, one below and two above, and gets so much shorter as these are thicker. One that
// goes up to the plates is cut to the slope, so the sheets end at its higher side, 200 / 10 = 20 above the lower one. The short
// post has a level top, reckoned from its lower side, which is 40 / 10 = 4 below its middle.
#[test]
fn what_lies_across_a_joint_has_its_room() {
    let strip = ("strip", UP, [-100.0, 160.0, 500.0], [100.0, 175.0, 1500.0]);
    let tall = ("strip", UP, [-100.0, 160.0, 500.0], [100.0, 175.0, 2380.0]);
    let post = ("post", UP, [-40.0, 0.0, 0.0], [40.0, 160.0, 2380.0]);
    let short = ("short", UP, [-40.0, 0.0, 0.0], [40.0, 160.0, 1000.0]);
    let stud = ("stud", UP, [-40.0, 0.0, 60.0], [40.0, 160.0, 2380.0]);
    let block = ("block", ALONG, [-100.0, 0.0, 50.0], [100.0, 160.0, 100.0]);
    let over = ("over", ALONG, [-100.0, 0.0, 62.0], [100.0, 160.0, 112.0]);
    let mut level = framing_wall(W1, (0.0, 0.0), (6000.0, 0.0), Side::Left);
    level.layers.push(Layer::panel("Sheathing", 15.0, "OSB"));
    level.joints = vec![WallJoint {
        id: 1,
        position: 3000.0,
    }];
    level.details.joint = Some(JointRules::default());
    let lines = joint_spot(&one(level.clone(), vec![]), W1, 3000.0)
        .unwrap()
        .lines;
    let mut sloping = level.clone();
    sloping.foot = Some((DVec2::ZERO, DVec2::new(6000.0, 600.0)));
    sloping.line = line(&[(0.0, 2500.0), (6000.0, 3100.0)]);
    for (name, wall, thick, lower) in [
        ("level", level, 60.0, 0.0),
        ("sloping", sloping, 60.0 * 1.01_f64.sqrt(), 4.0),
    ] {
        let is_level = lower == 0.0;
        let to_plates = 1880.0 + if is_level { 0.0 } else { 20.0 };
        for (strip, strip_height, own, wide, is_cut, height) in [
            (strip, 1000.0, post, 80.0, true, 2500.0 - 2.0 * thick),
            (strip, 1000.0, short, 80.0, true, thick + 940.0 - lower),
            (strip, 1000.0, stud, 80.0, false, 2500.0 - 3.0 * thick),
            (strip, 1000.0, block, 200.0, true, 50.0),
            (tall, to_plates, over, 200.0, !is_level, 50.0),
        ] {
            let strip_height = strip_height - 3.0 * (thick - 60.0);
            let taken = if is_cut { wide } else { 0.0 };
            let what = format!("{name}, {}", own.0);
            let mut wall = wall.clone();
            let parts = drawn_at(&lines, 1, false, &[strip, own]);
            let drawn = Drawn {
                lines: lines.clone(),
                parts,
                ..Drawn::default()
            };
            wall.details.drawn.insert(Situation::Joint, drawn);
            let out = build(&one(wall, vec![])).unwrap();
            for element in 0..2 {
                let sheets = out
                    .panels
                    .iter()
                    .filter(|p| p.layer == 1 && p.segment == Some(element));
                let area: f64 = sheets.map(|p| p.outline.area()).sum();
                assert!(
                    close(area, 3000.0 * 2500.0 - 100.0 * strip_height),
                    "{what}, {element}: {area}"
                );
            }
            let own = out.members.iter().find(|m| m.name == own.0).unwrap();
            assert!(
                close(own.volume(), wide * 160.0 * height),
                "{what}: {}",
                own.volume()
            );
            let plates = out
                .members
                .iter()
                .filter(|m| m.role == MemberRole::BottomPlate);
            let plates: f64 = plates.map(Member::volume).sum();
            assert!(
                close(plates, (6000.0 - taken) * thick * 160.0),
                "{what}: {plates}"
            );
            let framing: Vec<&Member> = out.members.iter().filter(|m| m.layer == 0).collect();
            for (index, one) in framing.iter().enumerate() {
                for other in &framing[index + 1..] {
                    let depth =
                        one.wall_max.y.min(other.wall_max.y) - one.wall_min.y.max(other.wall_min.y);
                    let both = common_area(&one.shape, &other.shape) * depth.max(0.0);
                    assert!(both < 1e-3, "{what}: {} in {}", one.key, other.key);
                }
            }
        }
    }
}
