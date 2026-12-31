//! Whole stairs against values derived by hand.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::float_cmp
)]

use frato_geom::{DVec2, DVec3, Region};
use frato_stair::{
    Body, Ceiling, Cut, Form, Goings, Hand, Limits, Measure, Member, Note, Position, Railing,
    Rises, Role, Rules, Seat, SeatKind, Side, Stair, StairError, StairOutput, Strings, Tight, Turn,
    Winders, Works, build, headroom, is_in_the_way, measures, needed_opening,
};

/// Up 2700 along X from the origin.
fn stair() -> Stair {
    Stair {
        start: DVec2::ZERO,
        along: DVec2::X,
        side: Side::Middle,
        bottom: 0.0,
        height: 2700.0,
        rises: Rises::Auto,
        goings: Goings::Auto,
        form: Form::Straight,
        rules: Rules::default(),
        limits: Limits::default(),
    }
}

/// With 15 rises of 180 and goings of 240 the pitch line is the long side of a triangle 3 : 4 : 5, so
/// that every place on the strings is a round number.
fn round() -> Stair {
    Stair {
        goings: Goings::Size(240.0),
        rises: Rises::Count(15),
        ..stair()
    }
}

fn close(value: f64, expected: f64, what: &str) {
    assert!(
        (value - expected).abs() < 1e-6,
        "{what}: {value} instead of {expected}"
    );
}

fn close_all(values: &[f64], expected: &[f64], what: &str) {
    assert_eq!(values.len(), expected.len(), "{what}");
    for (value, expected) in values.iter().zip(expected) {
        close(*value, *expected, what);
    }
}

fn named<'a>(output: &'a StairOutput, key: &str) -> &'a Member {
    let mut members = output.members.iter();
    members
        .find(|member| member.key == key)
        .unwrap_or_else(|| panic!("{key} is not there"))
}

/// Length, width and height of a timber, and its cuts.
fn timber(member: &Member) -> (DVec3, &[Cut]) {
    match &member.body {
        Body::Timber {
            length,
            width,
            height,
            cuts,
        } => (DVec3::new(*length, *width, *height), cuts),
        Body::Board { .. } => panic!("{} is a board", member.key),
    }
}

/// The lowest and the highest corner in the world.
fn bounds(member: &Member) -> [f64; 6] {
    let corners = [DVec3::ZERO, timber(member).0];
    let corners = corners.map(|corner| member.frame.point_to_world(corner));
    let (low, high) = (corners[0].min(corners[1]), corners[0].max(corners[1]));
    [low.x, low.y, low.z, high.x, high.y, high.z]
}

/// The step rule wants two rises and a going of 630 and looks for a rise of 180.
#[test]
fn steps_follow_from_the_height_and_what_is_fixed() {
    let limits = Limits::default();
    let cases = [
        // 2700 / 180 = 15, and 630 - 360 = 270 deep, 14 times.
        (stair(), 15, 180.0, 270.0, 3780.0),
        // 2750 / 180 = 15.3: a rise of 183.33 leaves 263.33.
        (
            Stair {
                height: 2750.0,
                ..stair()
            },
            15,
            2750.0 / 15.0,
            790.0 / 3.0,
            11_060.0 / 3.0,
        ),
        (
            Stair {
                rises: Rises::Count(18),
                ..stair()
            },
            18,
            150.0,
            330.0,
            5610.0,
        ),
        // 2700 / 170 = 15.9.
        (
            Stair {
                rises: Rises::Near(170.0),
                ..stair()
            },
            16,
            168.75,
            292.5,
            4387.5,
        ),
        // A going of 290 wants a rise of 170: 16 rises give a stride of 627.5, 15 of them 650.
        (
            Stair {
                goings: Goings::Size(290.0),
                ..stair()
            },
            16,
            168.75,
            290.0,
            4350.0,
        ),
        // 3000 long: 14 rises give 385.7 + 230.8 = 616.5, 13 give 415.4 + 250 = 665.4.
        (
            Stair {
                goings: Goings::Run(3000.0),
                ..stair()
            },
            14,
            2700.0 / 14.0,
            3000.0 / 13.0,
            3000.0,
        ),
        // 180 is too high here, so there is one step more.
        (
            Stair {
                limits: Limits {
                    most_rise: 170.0,
                    ..limits
                },
                ..stair()
            },
            16,
            168.75,
            292.5,
            4387.5,
        ),
        // The step rule would leave 90 to stand on; the least going counts.
        (
            Stair {
                rises: Rises::Count(10),
                ..stair()
            },
            10,
            270.0,
            230.0,
            2070.0,
        ),
        // With a landing there are two goings less than rises: 14 of 240.
        (
            Stair {
                height: 2880.0,
                goings: Goings::Run(3360.0),
                rises: Rises::Count(16),
                form: Form::Landing(Turn::default()),
                ..stair()
            },
            16,
            180.0,
            240.0,
            3360.0,
        ),
        // One step to a porch: two rises.
        (
            Stair {
                height: 300.0,
                ..stair()
            },
            2,
            150.0,
            330.0,
            330.0,
        ),
    ];
    for (stair, rises, rise, going, run) in cases {
        let is = measures(&stair).unwrap();
        assert_eq!(is.rises, rises, "{stair:?}");
        close_all(&[is.rise, is.going, is.run], &[rise, going, run], "steps");
        close(is.stride, 2.0 * rise + going, "stride");
    }
    // Of 15 rises the larger half leads to the landing.
    let odd = Stair {
        form: Form::Landing(Turn::default()),
        ..stair()
    };
    assert_eq!(measures(&odd).unwrap().first, Some(8));
}

/// Seen from the side, with the front edge of the first step at 0: the pitch rises 0.6 and runs 0.8, so
/// the front edge at (0, 180) lies 180 * 0.8 = 144 from the line through the start, and the upper edge of
/// the strings 40 more: 184. The foot of the second riser at (240 + 40 + 20, 180 - 45) lies
/// 300 * 0.6 + 45 * 0.8 = 216 below the front edge; with 40 on both sides the strings take 296, so 300.
/// They begin 40 in front of the first step and end behind the last riser at 14 * 240 + 40 + 20 = 3420.
#[test]
fn strings_reach_from_the_floor_to_the_last_riser() {
    let output = build(&round()).unwrap();
    let is = output.measures;
    close_all(
        &[is.string_width, is.outer_width, is.length],
        &[300.0, 1000.0, 3460.0],
        "sizes",
    );
    close(is.pitch, 0.6_f64.asin(), "pitch");
    // The upper edge is at height (184 + 0.6 x) / 0.8, the lower one at (184 - 300 + 0.6 x) / 0.8.
    let corners = [
        [-40.0, 0.0],
        [116.0 / 0.6, 0.0],
        [3420.0, 2420.0],
        [3420.0, 2795.0],
        [-40.0, 200.0],
    ];
    for (key, side) in [("flight1/left", 450.0), ("flight1/right", -500.0)] {
        let string = named(&output, key);
        // Along the pitch the foot lies at -40 * 0.8, the upper end at 3420 * 0.8 + 2795 * 0.6.
        let (size, cuts) = timber(string);
        close_all(&size.to_array(), &[4413.0 + 32.0, 50.0, 300.0], key);
        for corner in corners {
            let place = DVec3::new(corner[0], side, corner[1]);
            let local = string.frame.point_to_local(place);
            close(local.y, 0.0, "its right-hand face");
            // On two of the edges that the board and the cuts make, and inside of the others.
            let cuts = cuts.iter().map(|cut| (local - cut.point).dot(cut.normal));
            let board = [-local.z, local.z - size.z];
            let away: Vec<f64> = cuts.chain(board).collect();
            let touching = away.iter().filter(|away| away.abs() < 1e-6).count();
            assert_eq!(touching, 2, "{key} {corner:?} {away:?}");
            assert!(away.iter().all(|away| *away < 1e-6), "{key} {away:?}");
        }
        let highest = string
            .frame
            .point_to_local(DVec3::new(3420.0, side, 2795.0));
        close(highest.x, size.x, "the board ends at its corner");
    }
}

/// Treads are 240 + 40 deep and 45 thick, and lie with their upper side at 180, 360 ...; risers stand 40
/// behind the front edges, from the underside of the tread below to 10 above that of the tread they
/// carry. Both reach 15 into the strings: 900 / 2 + 15 = 465 to each side.
#[test]
fn treads_and_risers_stand_where_a_joiner_puts_them() {
    let output = build(&round()).unwrap();
    let cases = [
        ("tread1", [0.0, 135.0, 280.0, 180.0]),
        ("tread14", [3120.0, 2475.0, 3400.0, 2520.0]),
        ("riser1", [40.0, 0.0, 60.0, 145.0]),
        ("riser2", [280.0, 135.0, 300.0, 325.0]),
        ("riser15", [3400.0, 2475.0, 3420.0, 2665.0]),
        // From the last front edge at 14 * 240 to the end of the strings.
        ("exit", [3360.0, 2655.0, 3420.0, 2700.0]),
    ];
    for (key, [front, low, back, high]) in cases {
        let expected = [front, -465.0, low, back, 465.0, high];
        close_all(&bounds(named(&output, key)), &expected, key);
    }
    // Two strings, 14 treads and the exit tread, 15 risers.
    assert_eq!(output.members.len(), 2 + 15 + 15);
    // Every step sits in both strings, every riser in the tread above it.
    assert_eq!(output.seats.len(), 30 * 2 + 15);
    let named = |seat: &Seat| {
        let [host, guest] = [seat.host, seat.guest].map(|at| output.members[at].key.as_str());
        (seat.key.clone(), host, guest)
    };
    let seats: Vec<_> = output.seats.iter().map(named).collect();
    for (key, host, guest) in [
        ("tread3/left", "flight1/left", "tread3"),
        ("riser3/right", "flight1/right", "riser3"),
        ("riser3/groove", "tread3", "riser3"),
        ("riser15/groove", "exit", "riser15"),
    ] {
        assert!(seats.contains(&(key.to_owned(), host, guest)), "{key}");
    }
}

/// What a rule changes, by the places of single parts: x and z from, x and z to.
#[test]
fn rules_change_the_parts() {
    type Change = fn(&mut Rules);
    let cases: [(&str, Change, &str, [f64; 4]); 6] = [
        // Without an exit tread the last riser reaches the upper floor.
        (
            "no exit tread",
            |rules| rules.exit_tread = false,
            "riser15",
            [3400.0, 2475.0, 3420.0, 2700.0],
        ),
        (
            "exit tread on the floor",
            |rules| rules.exit_rest = 100.0,
            "exit",
            [3360.0, 2655.0, 3520.0, 2700.0],
        ),
        // An open stair ends with the nosing of the upper floor.
        (
            "open",
            |rules| rules.risers = false,
            "exit",
            [3360.0, 2655.0, 3400.0, 2700.0],
        ),
        (
            "no groove",
            |rules| rules.groove = 0.0,
            "riser2",
            [280.0, 135.0, 300.0, 315.0],
        ),
        (
            "thick treads without nosing",
            |rules| (rules.tread_thickness, rules.nosing) = (60.0, 0.0),
            "tread1",
            [0.0, 120.0, 240.0, 180.0],
        ),
        (
            "thick treads without nosing",
            |rules| (rules.tread_thickness, rules.nosing) = (60.0, 0.0),
            "riser2",
            [240.0, 120.0, 260.0, 310.0],
        ),
    ];
    for (name, change, key, [front, low, back, high]) in cases {
        let mut stair = round();
        change(&mut stair.rules);
        let output = build(&stair).unwrap();
        let expected = [front, -465.0, low, back, 465.0, high];
        close_all(&bounds(named(&output, key)), &expected, name);
    }
    let count = |change: Change, start: &str| {
        let mut stair = round();
        change(&mut stair.rules);
        let output = build(&stair).unwrap();
        let members = output.members.iter();
        let members = members.filter(|member| member.key.starts_with(start));
        (members.count(), output.seats.len())
    };
    assert_eq!(count(|rules| rules.risers = false, "riser"), (0, 30));
    assert_eq!(
        count(|rules| rules.exit_tread = false, "exit"),
        (0, 58 + 14)
    );
    assert_eq!(count(|rules| rules.groove = 0.0, "riser"), (15, 60));

    // Boards of 280 leave 40 above and 280 - 216 - 40 = 24 below; the upper edge stays where it is.
    let string = |width: f64| {
        let mut stair = round();
        stair.rules.string_width = Some(width);
        build(&stair)
    };
    let output = string(280.0).unwrap();
    let left = named(&output, "flight1/left");
    let nose = left.frame.point_to_local(DVec3::new(0.0, 0.0, 180.0));
    close_all(
        &[timber(left).0.z, nose.z],
        &[280.0, 240.0],
        "narrow strings",
    );
    let needed = StairError::NarrowString { needed: 256.0 };
    assert_eq!(string(255.0).unwrap_err(), needed);
}

/// The stair runs along -Y, so its left is +X. The line touches it: to the left of the line it takes
/// 1000 on the left.
#[test]
fn the_line_is_an_edge_or_the_middle() {
    for (side, low, high) in [
        (Side::Left, 5000.0, 6000.0),
        (Side::Middle, 4500.0, 5500.0),
        (Side::Right, 4000.0, 5000.0),
    ] {
        let turned = Stair {
            start: DVec2::new(5000.0, 700.0),
            along: DVec2::new(0.0, -3.0),
            bottom: 2800.0,
            side,
            ..round()
        };
        let output = build(&turned).unwrap();
        let frame = output.frame;
        assert_eq!(frame.origin(), DVec3::new(5000.0, 700.0, 2800.0));
        assert_eq!((frame.x(), frame.y()), (DVec3::NEG_Y, DVec3::X));
        let left = named(&output, "flight1/left").frame.origin().x + 50.0;
        let right = named(&output, "flight1/right").frame.origin().x;
        close_all(&[right, left], &[low, high], "outer faces");
        let expected = [low + 35.0, 420.0, 2935.0, high - 35.0, 700.0, 2980.0];
        close_all(&bounds(named(&output, "tread1")), &expected, "first tread");
    }
}

/// Over the front edges the way lies at 180 + 0.75 x, up to 2700 at 3360. The underside of the floor is at
/// 2400, so 2000 are left where the way is not over 400: up to 220 / 0.75 = 293.33. The strings end at
/// 3420 and are 500 to each side.
#[test]
fn a_floor_leaves_headroom_where_it_is_open() {
    let rectangle = |x: [f64; 2], y: [f64; 2]| {
        [(x[0], y[0]), (x[1], y[0]), (x[1], y[1]), (x[0], y[1])].map(DVec2::from)
    };
    let floor = |outline: &[DVec2], opening: Option<[DVec2; 4]>| Ceiling {
        underside: 2400.0,
        top: 2700.0,
        outline: outline.to_vec(),
        openings: opening.into_iter().map(Vec::from).collect(),
    };
    let whole = rectangle([-1000.0, 6000.0], [-2000.0, 2000.0]);
    let begin = 220.0 / 0.75;
    let open =
        |from: f64, to: f64, half: f64| floor(&whole, Some(rectangle([from, to], [-half, half])));
    let point = [(-1000.0, -2000.0), (800.0, 0.0), (-1000.0, 2000.0)].map(DVec2::from);
    let way = build(&round()).unwrap().way;
    let cases = [
        ("closed", floor(&whole, None), Some(-300.0)),
        ("open as needed", open(begin, 3420.0, 500.0), Some(2000.0)),
        ("open too late", open(1000.0, 3420.0, 500.0), Some(1470.0)),
        (
            "closed again too early",
            open(begin, 3000.0, 500.0),
            Some(-300.0),
        ),
        ("too narrow", open(begin, 3420.0, 400.0), Some(-300.0)),
        (
            "ends over the stair",
            floor(&rectangle([-1000.0, 500.0], [-2000.0, 2000.0]), None),
            Some(1845.0),
        ),
        ("a corner over the stair", floor(&point, None), Some(1620.0)),
        (
            "beside the stair",
            floor(&rectangle([0.0, 3000.0], [450.0, 2000.0]), None),
            None,
        ),
        (
            "the floor it stands on",
            Ceiling {
                underside: -300.0,
                top: 0.0,
                ..floor(&whole, None)
            },
            None,
        ),
    ];
    for (name, ceiling, expected) in cases {
        match (headroom(&way, &ceiling), expected) {
            (Some(is), Some(expected)) => close(is, expected, name),
            (is, expected) => assert_eq!(is, expected, "{name}"),
        }
    }

    // Along the joists or square to them it is the same rectangle.
    for (along, from, to) in [
        (DVec2::X, [begin, -500.0], [3420.0, 500.0]),
        (DVec2::Y, [3420.0, -500.0], [begin, 500.0]),
    ] {
        let corners = needed_opening(&way, &[], 2400.0, 2000.0, along).unwrap();
        close_all(&corners[0].to_array(), &from, "one corner");
        close_all(&corners[1].to_array(), &to, "the other corner");
    }
    assert_eq!(needed_opening(&way, &[], 4800.0, 2000.0, DVec2::X), None);

    // Where steps get narrower the opening asked for is enough as well, and 100 less is not. The first one had
    // 1980 at the inner strings, where the way between the strings lay higher than the one with them.
    let open = |rules: Rules| Rules {
        risers: false,
        ..rules
    };
    let turned = |half: bool, gap: Option<f64>, position: Position| Winders {
        half,
        gap,
        position,
        ..Winders::default()
    };
    for winders in [
        turned(true, Some(100.0), Position::Start),
        turned(true, None, Position::Middle),
        turned(false, None, Position::End),
    ] {
        let stair = Stair {
            height: 3300.0,
            ..wound(winders)
        };
        let stair = Stair {
            rules: open(stair.rules),
            ..stair
        };
        let way = build(&stair).unwrap().way;
        let [from, to] = needed_opening(&way, &[], 3000.0, 2000.0, DVec2::X).unwrap();
        let left = |from: DVec2| {
            let floor = Ceiling {
                underside: 3000.0,
                top: 3300.0,
                outline: rectangle([-9000.0, 9000.0], [-9000.0, 9000.0]).to_vec(),
                openings: vec![rectangle([from.x, to.x], [from.y, to.y]).to_vec()],
            };
            // Nothing of the way may be left under the floor at all.
            headroom(&way, &floor).unwrap_or(f64::MAX)
        };
        assert!(left(from) > 2000.0 - 1e-6, "{winders:?}: {}", left(from));
        let less = from + (to - from).signum() * DVec2::new(0.0, 100.0);
        assert!(left(less) < 1999.0, "{winders:?}: {}", left(less));
    }
}

/// 16 rises of 180 with goings of 240, eight of them up to a landing at 1440. Its front edge is at 7 * 240 =
/// 1680, and the last riser and with it the strings end at 1740, where the posts begin: 100 thick, 475 to
/// each side of the middle of a flight. The upper edge of the strings lies at 230 + 0.75 x: at 1535 where
/// the first flight ends, and at 1440 + 200 where the second one begins, 40 before its first step. Posts
/// stand out 50 over that.
#[test]
fn a_landing_joins_two_flights() {
    let turned = |hand: Hand, half: bool| Stair {
        height: 2880.0,
        rises: Rises::Count(16),
        form: Form::Landing(Turn {
            hand,
            half,
            ..Turn::default()
        }),
        ..round()
    };
    // Those that lie along Y in a quarter turn to the left: x, y and z from, x, y and z to.
    let quarter = [
        (
            "landing1/post/inner",
            [1740.0, 425.0, 0.0, 1840.0, 525.0, 1690.0],
        ),
        (
            "landing1/post/flight1",
            [1740.0, -525.0, 0.0, 1840.0, -425.0, 1585.0],
        ),
        (
            "landing1/post/corner",
            [2690.0, -525.0, 0.0, 2790.0, -425.0, 1395.0],
        ),
        (
            "landing1/post/flight2",
            [2690.0, 425.0, 0.0, 2790.0, 525.0, 1690.0],
        ),
        // Under the board, 15 deep in both posts.
        (
            "landing1/beam/flight1",
            [1760.0, -440.0, 1235.0, 1820.0, 440.0, 1395.0],
        ),
        (
            "landing1/beam/outer2",
            [2710.0, -440.0, 1235.0, 2770.0, 440.0, 1395.0],
        ),
        ("riser8", [1720.0, -465.0, 1215.0, 1740.0, 465.0, 1405.0]),
        // The middle of the second flight is 475 behind that of the inner post, its first step 40 after it.
        ("riser9", [1800.0, 605.0, 1395.0, 2730.0, 625.0, 1585.0]),
        ("tread9", [1800.0, 565.0, 1575.0, 2730.0, 845.0, 1620.0]),
        ("exit", [1800.0, 2245.0, 2835.0, 2730.0, 2305.0, 2880.0]),
    ];
    let half = [
        (
            "landing1/post/inner",
            [1740.0, 425.0, 0.0, 1840.0, 525.0, 1585.0],
        ),
        (
            "landing1/post/inner2",
            [1740.0, 625.0, 0.0, 1840.0, 725.0, 1690.0],
        ),
        (
            "landing1/post/corner2",
            [2690.0, 1575.0, 0.0, 2790.0, 1675.0, 1395.0],
        ),
        (
            "landing1/beam/back",
            [2710.0, -440.0, 1235.0, 2770.0, 1590.0, 1395.0],
        ),
        (
            "landing1/beam/eye",
            [1760.0, 510.0, 1235.0, 1820.0, 640.0, 1395.0],
        ),
        // 150 between the flights, so that their middles are 1150 apart.
        ("tread9", [1420.0, 685.0, 1575.0, 1700.0, 1615.0, 1620.0]),
        ("exit", [-40.0, 685.0, 2835.0, 20.0, 1615.0, 2880.0]),
    ];
    type Parts<'a> = &'a [(&'a str, [f64; 6])];
    // The board without the posts, its lowest and highest corner, and the size of the whole.
    type Case<'a> = (bool, Parts<'a>, f64, [f64; 4], [f64; 2]);
    let cases: [Case<'_>; 2] = [
        (
            false,
            &quarter,
            1050.0 * 1050.0 + 900.0 * (60.0 + 80.0),
            [1680.0, -525.0, 2790.0, 605.0],
            [2830.0, 2830.0],
        ),
        (
            true,
            &half,
            1050.0 * 2200.0 + 900.0 * (60.0 + 80.0),
            [1660.0, -525.0, 2790.0, 1675.0],
            [2830.0, 2200.0],
        ),
    ];
    for (is_half, parts, area, around, [length, breadth]) in cases {
        for (hand, side) in [(Hand::Left, 1.0), (Hand::Right, -1.0)] {
            let output = build(&turned(hand, is_half)).unwrap();
            // To the right everything lies on the other side of the first flight.
            let mirrored = |[x, y, z, to_x, to_y, to_z]: [f64; 6]| match hand {
                Hand::Left => [x, y, z, to_x, to_y, to_z],
                Hand::Right => [x, -to_y, z, to_x, -y, to_z],
            };
            for (key, expected) in parts {
                let name = format!("{key}, {is_half}, {hand:?}");
                close_all(&bounds(named(&output, key)), &mirrored(*expected), &name);
            }
            let board = named(&output, "landing1/board");
            let Body::Board { outline, thickness } = &board.body else {
                panic!("{board:?}");
            };
            close(*thickness, 45.0, "board");
            let nexts = outline.iter().cycle().skip(1);
            let twice = outline.iter().zip(nexts).map(|(a, b)| a.perp_dot(*b));
            close(twice.sum::<f64>().abs() / 2.0, area, "area of the board");
            let corners = outline.iter();
            let corners = corners.map(|c| board.frame.point_to_world(c.extend(0.0)));
            let corners: Vec<DVec3> = corners.collect();
            let low = corners.iter().copied().reduce(DVec3::min).unwrap();
            let high = corners.iter().copied().reduce(DVec3::max).unwrap();
            let [x, y, to_x, to_y] = around;
            let expected = mirrored([x, y, 1395.0, to_x, to_y, 1395.0]);
            let is = [low.x, low.y, low.z, high.x, high.y, high.z];
            close_all(&is, &expected, "the board");

            let is = output.measures;
            let sizes = [is.run, is.outer_width, is.length, is.breadth];
            close_all(&sizes, &[3360.0, 1050.0, length, breadth], "sizes");
            // The floor begins where the last riser ends.
            let (end, on) = if is_half {
                (DVec3::new(-40.0, 1150.0 * side, 2880.0), DVec3::NEG_X)
            } else {
                (DVec3::new(2265.0, 2305.0 * side, 2880.0), DVec3::Y * side)
            };
            assert!(
                output.exit.origin().distance(end) < 1e-6,
                "{:?}",
                output.exit
            );
            assert!(output.exit.x().distance(on) < 1e-9, "{:?}", output.exit);
        }
    }

    // After five rises the posts begin at 4 * 240 + 60 = 1020, and the landing ends at 2070. The second flight
    // of eleven goes back from 980 by 10 * 240 + 60, beyond the first step.
    let mut early = turned(Hand::Left, true);
    early.form = Form::Landing(Turn {
        half: true,
        first: Some(5),
        ..Turn::default()
    });
    close(measures(&early).unwrap().length, 2070.0 + 1480.0, "length");

    // What sits in what: the last riser of the first flight in the board, the posts that go through it.
    let output = build(&turned(Hand::Left, false)).unwrap();
    let board = output
        .members
        .iter()
        .position(|m| m.key == "landing1/board");
    let in_board = output.seats.iter().filter(|seat| Some(seat.host) == board);
    let mut in_board: Vec<&str> = in_board.map(|seat| seat.key.as_str()).collect();
    in_board.sort_unstable();
    let expected = [
        "landing1/board/flight1",
        "landing1/board/flight2",
        "landing1/board/inner",
        "riser8/groove",
    ];
    assert_eq!(in_board, expected);

    // A floor of 300 leaves 2000 over the way up to 580, which is 400 / 0.75 behind the first step. From there
    // on everything has to be open, around the landing up to the end of the second flight.
    let begin = 400.0 / 0.75;
    for (hand, is_half, from, to) in [
        (Hand::Left, false, [begin, -525.0], [2790.0, 2305.0]),
        (Hand::Right, false, [begin, -2305.0], [2790.0, 525.0]),
        // The last front edge of a half turn lies at 1700 - 1680 = 20, and its strings end 60 further on.
        (Hand::Left, true, [-40.0, -525.0], [2790.0, 1675.0]),
        (Hand::Right, true, [-40.0, -1675.0], [2790.0, 525.0]),
    ] {
        let way = build(&turned(hand, is_half)).unwrap().way;
        let corners = needed_opening(&way, &[], 2580.0, 2000.0, DVec2::X).unwrap();
        close_all(&corners[0].to_array(), &from, "one corner");
        close_all(&corners[1].to_array(), &to, "the other corner");
    }
    // Where the landing may lie under the floor, only the second flight has to be open: 3440 - 2000 is as
    // high as the landing, and the flight begins 180 over it.
    let corners = needed_opening(&output.way, &[], 3440.0, 2000.0, DVec2::X).unwrap();
    close_all(&corners[0].to_array(), &[1765.0, 565.0], "one corner");
    let under = |outline: [[f64; 2]; 4]| Ceiling {
        underside: 3000.0,
        top: 3300.0,
        outline: outline.map(DVec2::from).to_vec(),
        openings: Vec::new(),
    };
    let landing = under([
        [1900.0, -400.0],
        [2600.0, -400.0],
        [2600.0, 400.0],
        [1900.0, 400.0],
    ]);
    close(
        headroom(&output.way, &landing).unwrap(),
        1560.0,
        "over the landing",
    );
}

/// The corners of a board in the world.
fn corners(member: &Member) -> Vec<DVec3> {
    match &member.body {
        Body::Board { outline, .. } => {
            let corners = outline.iter();
            let corners = corners.map(|c| member.frame.point_to_world(c.extend(0.0)));
            corners.collect()
        }
        Body::Timber { .. } => panic!("{} is no board", member.key),
    }
}

fn has_corner(member: &Member, at: DVec3) {
    let corners = corners(member);
    let is_there = corners.iter().any(|corner| corner.distance(at) < 1e-6);
    assert!(is_there, "{} has no {at}: {corners:?}", member.key);
}

fn wound(winders: Winders) -> Stair {
    Stair {
        form: Form::Winding(winders),
        ..stair()
    }
}

/// 14 goings of 270 make 3780. The walking line turns with a radius of 450, 706.86 long. With the first flight as
/// long as the last one, 1536.57, it runs under 45 degrees at 7 * 270, and the eighth front edge
/// goes through the inner corner.
///
/// The inner strings are 706.86 shorter, half of it on either side. 100 of 270 are to be kept at the
/// corner, so 170/270 are lost there, evenly less until nothing is lost `end` = 706.86 * 270 / 170 away
/// from it, which is 1122.65 and a little more than four steps. A place that is t away on the walking line
/// lies t - 170/270 * (t - t² / (2 * end)) away at the inner strings.
#[test]
fn winding_steps_get_narrower_towards_the_corner() {
    let arc = 450.0 * std::f64::consts::FRAC_PI_2;
    let first = (3780.0 - arc) / 2.0;
    let output = build(&wound(Winders {
        position: Position::At(first),
        ..Winders::default()
    }))
    .unwrap();
    let end = arc * 270.0 / 170.0;
    let inner = |steps: f64| {
        let t = steps * 270.0;
        let near = t.min(end);
        t - 170.0 / 270.0 * (near - near * near / (2.0 * end))
    };
    // The housings are 15 deep, so the front edges are a little longer than from string to string. That of the
    // fourth step is the first askew one.
    close(bounds(named(&output, "tread2"))[3], 580.0, "tread2");
    for step in 4..=6 {
        let at = f64::from(step - 1) * 270.0;
        let inside = first - inner(f64::from(8 - step));
        let slope = (inside - at) / 450.0;
        let tread = named(&output, &format!("tread{step}"));
        let under = f64::from(step) * 180.0 - 45.0;
        has_corner(tread, DVec3::new(inside + 15.0 * slope, 465.0, under));
        has_corner(tread, DVec3::new(at - 465.0 * slope, -465.0, under));
    }
    // Risers stand from under the tread below to 10 in the one above.
    let Body::Timber { height, .. } = named(&output, "riser8").body else {
        panic!("a riser is no board");
    };
    close(height, 180.0 + 10.0, "riser8");
    // From the corner of the housings of the inner strings to that of the outer ones.
    let eighth = named(&output, "tread8");
    has_corner(eighth, DVec3::new(first - 15.0, 465.0, 1395.0));
    has_corner(eighth, DVec3::new(first + 915.0, -465.0, 1395.0));
    // The second flight ends as far from the inner corner as the first one begins, its strings 60 behind.
    let end = DVec3::new(first + 450.0, 450.0 + first + 60.0, 2700.0);
    let exit = output.exit;
    assert!(exit.origin().distance(end) < 1e-6, "{exit:?}");
    assert!(exit.x().distance(DVec3::Y) < 1e-12, "{exit:?}");
    let is = output.measures;
    close(is.inner.unwrap(), inner(1.0), "the narrowest step");
    close_all(
        &[is.run, is.outer_width, is.length, is.breadth],
        &[3780.0, 1000.0, 40.0 + first + 950.0, 950.0 + first + 60.0],
        "sizes",
    );
    assert_eq!(output.notes, []);

    // By itself a step lies evenly around the corner, its edges 135 from the middle of the quarter circle. They
    // end at the post, which stands out 25 into the stair, both `at` from the corner. So the step is 110.2 deep at
    // the strings and 89.7 beside the post.
    let is = build(&wound(Winders::default())).unwrap().measures;
    let depth = 2.0 * inner(0.5);
    close(is.inner.unwrap(), depth, "evenly around the corner");
    let (x, y) = (std::f64::consts::FRAC_PI_4 - 135.0 / 450.0).sin_cos();
    let at = depth / 2.0 - 25.0 * (450.0 * x + depth / 2.0) / (450.0 * y);
    close(
        is.clear.unwrap(),
        (at + 25.0) * std::f64::consts::SQRT_2,
        "beside the post",
    );
    // Where no step is narrower beside the post, there is no such number: in the half turn the first step is the
    // narrowest, 85.9 between two strings, and the narrowest one at a post has 94.9.
    for (half, width) in [(true, 1000.0), (false, 800.0)] {
        let mut stair = wound(Winders {
            half,
            position: Position::Start,
            ..Winders::default()
        });
        (stair.height, stair.rules.width) = (2400.0, width);
        assert_eq!(build(&stair).unwrap().measures.clear, None, "{width}");
    }

    // Where steps are straight the edges of the strings rise 2 in 3, the upper one 40 over the front edges
    // and the lower one 40 under the feet of the risers, square to that. The lower string goes on behind the
    // upper one, level from the corner on.
    let plumb = 40.0 * 13.0_f64.sqrt() / 3.0;
    let outer = named(&output, "flight1/right");
    has_corner(outer, DVec3::new(-40.0, -450.0, 0.0));
    let front = 180.0 - 40.0 * 2.0 / 3.0 + plumb;
    has_corner(outer, DVec3::new(-40.0, -450.0, front));
    // The first foot is at (330, 135).
    let floor = 330.0 - (135.0 - plumb) * 1.5;
    has_corner(outer, DVec3::new(floor, -450.0, 0.0));
    let last = named(&output, "flight2/right");
    let above = 2700.0 + 60.0 * 2.0 / 3.0 + plumb;
    has_corner(last, DVec3::new(first + 900.0, end.y, above));
    let highest = |member: &Member, along: fn(DVec3) -> f64, at: f64| {
        let corners = corners(member).into_iter();
        let there = corners.filter(|corner| (along(*corner) - at).abs() < 1e-6);
        there.map(|corner| corner.z).fold(f64::MIN, f64::max)
    };
    let behind = highest(outer, |corner| corner.x, first + 950.0);
    close(
        highest(outer, |corner| corner.x, first + 900.0),
        behind,
        "level",
    );
    close(highest(last, |corner| corner.y, -450.0), behind, "corner");
    // The inner strings end at the post: 100 thick around the crossing of their middles.
    let post = bounds(named(&output, "turn1/post"));
    let sides = [first - 75.0, 425.0, 0.0, first + 25.0, 525.0];
    close_all(&post[..5], &sides, "post");
    let upper = named(&output, "flight2/left");
    let beside = highest(upper, |corner| corner.y, 525.0);
    close(post[5], beside + 50.0, "top of the post");

    // A small thing over the eighth front edge, where the walking line crosses it at 1440.
    let diagonal = 450.0 * std::f64::consts::FRAC_1_SQRT_2;
    let at = DVec2::new(first + diagonal, 450.0 - diagonal);
    let around = [(-2.0, -2.0), (2.0, -2.0), (2.0, 2.0), (-2.0, 2.0)];
    let lamp = Ceiling {
        underside: 3000.0,
        top: 3100.0,
        outline: around.map(|(x, y)| at + DVec2::new(x, y)).to_vec(),
        openings: Vec::new(),
    };
    let room = headroom(&output.way, &lamp).unwrap();
    assert!((room - 1560.0).abs() < 5.0, "{room}");

    // By itself a quarter turn lies where no front edge runs into the corner: in the middle of the seventh step.
    let middle = measures(&wound(Winders::default())).unwrap();
    let first = 6.5 * 270.0 - arc / 2.0;
    close(middle.length, 40.0 + first + 950.0, "length");
    close(middle.inner.unwrap(), 2.0 * inner(0.5), "the middle step");
    // Under 2400 the way is free up to 400, which is 220 * 1.5 behind the first front edge. From there on all has
    // to be open, up to the outer strings and the end of the second flight.
    let way = build(&wound(Winders::default())).unwrap().way;
    let open = needed_opening(&way, &[], 2400.0, 2000.0, DVec2::X).unwrap();
    let last = 3780.0 - arc - first + 60.0;
    close_all(&open[0].to_array(), &[330.0, -500.0], "one corner");
    let far = [first + 950.0, 450.0 + last];
    close_all(&open[1].to_array(), &far, "the other corner");
    // Beside the inner corner nobody walks.
    let at = DVec2::new(first - 20.0, 470.0);
    let outline = around.map(|(x, y)| at + DVec2::new(x, y)).to_vec();
    assert_eq!(headroom(&way, &Ceiling { outline, ..lamp }), None);
}

/// Whatever way it turns: every step sits in a string or a post at both ends, the other hand gives the same
/// mirrored, and a half turn is as wide as two flights and what is between them.
#[test]
fn winding_steps_are_held_on_both_sides() {
    let arc = 450.0 * std::f64::consts::FRAC_PI_2;
    let places = [
        Position::Start,
        Position::Middle,
        Position::End,
        Position::At(700.0),
    ];
    for (position, half) in places.into_iter().flat_map(|p| [(p, false), (p, true)]) {
        let of = |hand: Hand| {
            build(&wound(Winders {
                hand,
                half,
                position,
                gap: None,
            }))
            .unwrap()
        };
        let (left, right) = (of(Hand::Left), of(Hand::Right));
        let name = format!("{position:?}, {half}");
        let steps = left.members.iter().enumerate();
        let steps = steps
            .filter(|(_, member)| matches!(member.role, Role::Tread | Role::Riser | Role::Exit));
        for (index, step) in steps {
            let hosts = left.seats.iter().filter(|seat| seat.guest == index);
            let hosts: Vec<Role> = hosts.map(|seat| left.members[seat.host].role).collect();
            assert!(hosts.contains(&Role::RightString), "{name}, {}", step.key);
            let is_inside = |role: &Role| matches!(role, Role::LeftString | Role::Post);
            assert!(hosts.iter().any(is_inside), "{name}, {}", step.key);
        }
        assert_eq!(left.members.len(), right.members.len(), "{name}");
        for (one, other) in left.members.iter().zip(&right.members) {
            let swapped = one.key.replace("left", "inner").replace("right", "left");
            assert_eq!(swapped.replace("inner", "right"), other.key, "{name}");
            let middle = |member: &Member| {
                let (corner, far) = match &member.body {
                    Body::Timber { .. } => (DVec3::ZERO, timber(member).0),
                    Body::Board { outline, thickness } => {
                        let all = || outline.iter().copied();
                        let low = all().reduce(DVec2::min).unwrap();
                        let high = all().reduce(DVec2::max).unwrap();
                        (low.extend(0.0), high.extend(*thickness))
                    }
                };
                member.frame.point_to_world((corner + far) / 2.0)
            };
            let (one, other) = (middle(one), middle(other) * DVec3::new(1.0, -1.0, 1.0));
            assert!(one.distance(other) < 1e-6, "{name}: {one} {other}");
        }
        // Both ends of the stair have what the arcs, and the 250 between two corners, leave.
        let straight = if half {
            3780.0 - 2.0 * arc - 250.0
        } else {
            3780.0 - arc
        };
        let first = match position {
            Position::Start => 270.0,
            Position::Middle if half => straight / 2.0,
            Position::Middle => 6.5 * 270.0 - arc / 2.0,
            Position::End => straight - 270.0,
            Position::At(first) => first,
        };
        let last = straight - first + 60.0;
        let sizes = if half {
            [first + 950.0 + (last - first).max(40.0), 2150.0]
        } else {
            [first + 950.0 + 40.0, 950.0 + last]
        };
        let is = [left.measures.length, left.measures.breadth];
        close_all(&is, &sizes, &name);
    }
}

/// Whether the edges of all strings of winding steps only rise, and the ends of the steps lie in the strings as
/// far as these go: under the upper edge, over the lower one and not right through.
fn strings_hold(output: &StairOutput) -> Result<(), String> {
    for seat in &output.seats {
        let [host, guest] = [seat.host, seat.guest].map(|index| &output.members[index]);
        let is_left = host.role == Role::LeftString;
        let (true, Body::Board { outline, thickness }) =
            (is_left || host.role == Role::RightString, &host.body)
        else {
            continue;
        };
        let way = host.frame.x().with_z(0.0).normalize();
        let sides = || outline.iter().zip(outline.iter().cycle().skip(1));
        for (a, b) in sides() {
            let [a, b] = [a, b].map(|corner| host.frame.point_to_world(corner.extend(0.0)));
            if (b - a).dot(way) * (b.z - a.z) < -1e-6 {
                return Err(format!("{} goes down", host.key));
            }
        }
        let corners: Vec<DVec3> = match &guest.body {
            Body::Board { outline, thickness } => [0.0, *thickness]
                .into_iter()
                .flat_map(|z| outline.iter().map(move |corner| corner.extend(z)))
                .collect(),
            Body::Timber { .. } => {
                let far = |i: u32| [1, 2, 4].map(|bit| f64::from(u8::from(i & bit > 0)));
                let size = timber(guest).0;
                (0..8).map(|i| DVec3::from_array(far(i)) * size).collect()
            }
        };
        let along = |at: DVec3| host.frame.point_to_world(at).dot(way);
        let ends = outline.iter().map(|corner| along(corner.extend(0.0)));
        let low = ends.clone().fold(f64::MAX, f64::min);
        let high = ends.fold(f64::MIN, f64::max);
        // A hair inside, for what stands on the floor.
        let middle = corners.iter().sum::<DVec3>() / corners.len() as f64;
        for corner in corners {
            let at = guest.frame.point_to_world(corner.lerp(middle, 1e-5));
            let at = host.frame.point_to_local(at);
            // A board grows from its left-hand face to the right.
            let depth = if is_left { *thickness - at.z } else { at.z };
            if depth < 0.0 || along(at) < low || along(at) > high {
                continue;
            }
            let crossed = sides().filter(|(a, b)| {
                (a.y > at.y) != (b.y > at.y)
                    && at.x < a.x + (at.y - a.y) / (b.y - a.y) * (b.x - a.x)
            });
            if crossed.count() % 2 == 0 || depth > *thickness {
                return Err(format!("{} sticks out", seat.key));
            }
        }
    }
    Ok(())
}

/// Whether two risers one after the other stand clear of each other in plan: there is a line along a side of one
/// of them that has them on different sides.
fn stand_apart(one: &Member, other: &Member) -> bool {
    let plan = |member: &Member| {
        let size = timber(member).0;
        let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        corners.map(|(x, y)| {
            let corner = DVec3::new(size.x * x, size.y * y, 0.0);
            member.frame.point_to_world(corner).truncate()
        })
    };
    let (one, other) = (plan(one), plan(other));
    let sides = [&one, &other].map(|plan| [plan[1] - plan[0], plan[3] - plan[0]]);
    sides.into_iter().flatten().any(|side| {
        let side = side.normalize();
        let reach = |plan: &[DVec2; 4]| {
            let along = plan.map(|corner| corner.dot(side));
            along
                .into_iter()
                .fold((f64::MAX, f64::MIN), |(low, high), at| {
                    (low.min(at), high.max(at))
                })
        };
        let (one, other) = (reach(&one), reach(&other));
        one.1.min(other.1) - one.0.max(other.0) < 0.1
    })
}

/// Where the steps get very narrow in a corner, their edges come close to each other, and a riser can stand
/// before the one below it. It ends before the next one or under it.
#[test]
fn narrow_corners_leave_strings_that_hold_the_steps() {
    let mut built = 0;
    let turns = [(false, 150.0), (true, 100.0), (true, 150.0), (true, 400.0)];
    let sizes = [(600.0, 200.0), (900.0, 270.0), (1200.0, 330.0)];
    for (half, gap) in turns {
        for position in [Position::Start, Position::End, Position::At(300.0)] {
            for (width, going) in sizes {
                for least_inner in [0.0, 230.0] {
                    for (margin, riser_thickness) in [(40.0, 30.0), (5.0, 20.0), (800.0, 20.0)] {
                        let rules = Rules {
                            width,
                            riser_thickness,
                            margin_above: margin,
                            margin_below: margin,
                            ..Rules::default()
                        };
                        let stair = Stair {
                            goings: Goings::Size(going),
                            rules,
                            limits: Limits {
                                least_inner,
                                ..Limits::default()
                            },
                            ..wound(Winders {
                                half,
                                position,
                                gap: Some(gap),
                                ..Winders::default()
                            })
                        };
                        let Ok(output) = build(&stair) else {
                            continue;
                        };
                        built += 1;
                        for member in &output.members {
                            if let Body::Board { outline, .. } = &member.body {
                                let shape = Region::new(outline.clone(), Vec::new());
                                assert!(shape.is_ok(), "{} of {stair:?}: {shape:?}", member.key);
                            }
                        }
                        let held = strings_hold(&output);
                        assert!(held.is_ok(), "{held:?} of {stair:?}");
                        let risers = output.members.iter().filter(|m| m.role == Role::Riser);
                        let risers: Vec<&Member> = risers.collect();
                        for pair in risers.windows(2) {
                            let top = pair[0].frame.origin().z + timber(pair[0]).0.z;
                            let is_under = top < pair[1].frame.origin().z + 1e-6;
                            let is_apart = is_under || stand_apart(pair[0], pair[1]);
                            assert!(is_apart, "{} of {stair:?}", pair[0].key);
                        }
                    }
                }
            }
        }
    }
    assert!(built > 120, "{built}");
}

/// A riser that crosses a corner of a post or a string cuts a wedge off in front of it, as high as the room
/// between two treads, 180 - 45 = 135, and the treads take the hold from it above and below.
///
/// All places are seen from the inner corner, the stair on the side of y < 0. With `least_inner` 0 the share v = 1 is
/// lost. The quarter of the walking line is 2h = r * pi / 2 long, r half the width. A front edge that is t before the
/// middle of the quarter ends at the inner strings at x = -s, s = t² / 4h.
///
/// Post: the third front edge, at 540, is where the quarter begins, so t = h and s = h / 4. It leans by h / 4 over r,
/// the slope is pi / 16. The front of the riser is 40 behind it, 40.7637 along x. The corner of the post is at
/// (-75, -25), where the riser is a = 75 + 40.7637 - (r - 25) * pi / 16 behind it; the other leg is b = a * 16 / pi.
/// The treads and the middle of the riser end at y = 15, its front corner 10 * sin = 1.93 before that, so that b = 38.07
/// is cut off whole.
/// - 1160 wide: a = 6.7898, b = 34.5800, and a * b / 2 * 135 = 15848.4.
/// - 1120 wide: a = 10.7168, b = 54.5800. 3.2 of wood are left beside the riser and 21 mm² beside the treads, which
///   holds nothing: 39482.2.
/// - 1100 wide: b = 64.58 would leave 5.2 and 59 mm². The wedge stays.
///
/// String: 800 wide, the fourth front edge 12 before the middle of the quarter, so 0.03 less than 45 degrees around the corner,
/// at (274.2314, -291.1994), and s = 144 / 400 pi = 0.1146. Square to it is (0.727856, 0.685730). The front of the riser, 40
/// further, meets the outer strings at (800, -790.935) and (808.541, -800), and their corner is at (800, -800):
/// 9.0653 * 8.5407 / 2 * 135 = 5226.1.
#[test]
fn no_wedge_is_left_loose_beside_a_riser() {
    let quarter = 400.0 * std::f64::consts::FRAC_PI_4;
    let askew = 3.0 * 270.0 - quarter + 12.0;
    let post = (540.0, DVec2::new(-75.0, -25.0));
    let string = (askew, DVec2::new(800.0, -800.0));
    for (width, (before, corner), expected) in [
        (1160.0, post, Some(("riser3/turn1/wedge", 15848.376))),
        (1120.0, post, Some(("riser3/turn1/wedge", 39482.208))),
        (1100.0, post, None),
        (800.0, string, Some(("riser4/right2/wedge", 5226.1))),
    ] {
        let output = build(&Stair {
            rules: Rules {
                width,
                ..Rules::default()
            },
            limits: Limits {
                least_inner: 0.0,
                ..Limits::default()
            },
            ..wound(Winders {
                position: Position::At(before),
                ..Winders::default()
            })
        })
        .unwrap();
        let corner = corner + DVec2::new(before, width / 2.0);
        let found = output.loose.iter().map(|wedge| {
            let frame = output.members[wedge.host].frame;
            let [riser, low, high] = wedge
                .sides
                .map(|(at, into)| (frame.point_to_world(at), frame.vector_to_world(into)));
            let [a, b] = [DVec2::X, DVec2::Y].map(|way| {
                let into = riser.1.truncate();
                (riser.0.truncate() - corner).dot(into) / way.dot(into)
            });
            close(low.1.z - high.1.z, 2.0, "upwards and downwards");
            (wedge.key.as_str(), a * b / 2.0 * (high.0.z - low.0.z))
        });
        let found: Vec<_> = found.collect();
        assert_eq!(found.len(), usize::from(expected.is_some()), "{found:?}");
        for ((key, volume), (expected, by_hand)) in found.into_iter().zip(expected) {
            assert_eq!(key, expected);
            assert!((volume - by_hand).abs() < 0.1, "{key}: {volume}");
        }
    }
}

/// Treads lie on cut strings, and risers stand on the treads: with a nosing of 40 and risers of 20 a tread is
/// 300 deep, and its back is 60 behind the next front edge. The strings are sawn along the undersides at
/// 135, 315 and so on and plumb at 60, 300 and so on, 144 deep square to the pitch. With 150 below that they
/// are 300 wide in full centimetres, 375 upright. They begin at 60 and end 60 behind the last riser, at
/// 3420 + 60, under the exit tread at 2655.
#[test]
fn treads_lie_on_cut_strings() {
    let cut = |stair: Stair| Stair {
        rules: Rules {
            strings: Strings::Cut,
            ..stair.rules
        },
        ..stair
    };
    let output = build(&cut(round())).unwrap();
    for (key, expected) in [
        ("tread1", [0.0, -450.0, 135.0, 300.0, 450.0, 180.0]),
        ("riser1", [40.0, -450.0, 0.0, 60.0, 450.0, 145.0]),
        ("riser2", [280.0, -450.0, 180.0, 300.0, 450.0, 325.0]),
        ("exit", [3360.0, -450.0, 2655.0, 3480.0, 450.0, 2700.0]),
    ] {
        close_all(&bounds(named(&output, key)), &expected, key);
    }
    let sizes = output.measures;
    let sizes = [sizes.length, sizes.outer_width, sizes.string_width];
    close_all(&sizes, &[3480.0, 900.0, 300.0], "sizes");
    // Along the pitch from (60, 0) at 48 to (3480, 2655) at 4377. The strings are 40 in from the ends of the
    // treads.
    for (key, right) in [("flight1/left", 360.0), ("flight1/right", -410.0)] {
        let string = named(&output, key);
        let (size, cuts) = timber(string);
        close_all(&size.to_array(), &[4329.0, 50.0, 300.0], key);
        close(string.frame.origin().y, right, key);
        let cuts = cuts.iter().map(|cut| {
            let at = string.frame.point_to_world(cut.point);
            let away = string.frame.vector_to_world(cut.normal);
            (cut.key, at.dot(away), away.round())
        });
        let expected = [
            ("front", -60.0, DVec3::NEG_X),
            ("floor", 0.0, DVec3::NEG_Z),
            ("level", 2655.0, DVec3::Z),
            ("top", 3480.0, DVec3::X),
        ];
        for ((name, at, away), expected) in cuts.zip(expected) {
            assert_eq!((name, away), (expected.0, expected.2), "{key}");
            close(at, expected.1, name);
        }
    }
    let on = |key: &str| {
        let seats = output.seats.iter();
        let seats = seats.filter(|seat| output.members[seat.guest].key == key);
        seats
            .map(|seat| (seat.key.clone(), seat.kind))
            .collect::<Vec<_>>()
    };
    let lies = |side: &str| (format!("tread2/{side}"), SeatKind::Lying);
    assert_eq!(on("tread2"), [lies("left"), lies("right")]);
    assert_eq!(
        on("riser2"),
        [("riser2/groove".to_owned(), SeatKind::Housed)]
    );
    assert_eq!(on("exit"), []);

    // Without an exit tread the strings end at the last riser, under the tread before it at 2475.
    let mut open = cut(round());
    open.rules.exit_tread = false;
    let output = build(&open).unwrap();
    close(timber(named(&output, "flight1/left")).0.x, 4173.0, "length");

    // The posts of a landing stand under the board, their outer faces under the ends of the treads. The board
    // begins over the last riser at 1680 and the posts at 1740. The first riser of the second flight stands
    // on the board, its back flush with it: at 450 in a quarter turn, at 1740 in a half turn, where the flight
    // begins 60 before that and 150 beside the first one.
    let landing = |half: bool| Stair {
        height: 2880.0,
        rises: Rises::Count(16),
        form: Form::Landing(Turn {
            half,
            ..Turn::default()
        }),
        ..cut(round())
    };
    let quarter = [
        (
            "landing1/post/inner",
            [1740.0, 350.0, 0.0, 1840.0, 450.0, 1395.0],
        ),
        (
            "landing1/post/corner",
            [2540.0, -450.0, 0.0, 2640.0, -350.0, 1395.0],
        ),
        ("riser8", [1720.0, -450.0, 1260.0, 1740.0, 450.0, 1405.0]),
        ("riser9", [1740.0, 430.0, 1440.0, 2640.0, 450.0, 1585.0]),
        ("tread9", [1740.0, 390.0, 1575.0, 2640.0, 690.0, 1620.0]),
        ("exit", [1740.0, 2070.0, 2835.0, 2640.0, 2190.0, 2880.0]),
    ];
    let half = [
        (
            "landing1/post/inner2",
            [1740.0, 600.0, 0.0, 1840.0, 700.0, 1395.0],
        ),
        ("riser9", [1740.0, 600.0, 1440.0, 1760.0, 1500.0, 1585.0]),
        ("tread9", [1500.0, 600.0, 1575.0, 1800.0, 1500.0, 1620.0]),
        ("exit", [0.0, 600.0, 2835.0, 120.0, 1500.0, 2880.0]),
    ];
    let cases = [
        (false, &quarter[..], 960.0 * 900.0, [2640.0, 2640.0]),
        (true, &half, 900.0 * 1950.0 + 60.0 * 900.0, [2640.0, 1950.0]),
    ];
    for (is_half, parts, area, sizes) in cases {
        let output = build(&landing(is_half)).unwrap();
        for (key, expected) in parts {
            close_all(&bounds(named(&output, key)), expected, key);
        }
        let Body::Board { outline, .. } = &named(&output, "landing1/board").body else {
            panic!("no board");
        };
        let nexts = outline.iter().cycle().skip(1);
        let twice = outline.iter().zip(nexts).map(|(a, b)| a.perp_dot(*b));
        close(twice.sum::<f64>().abs() / 2.0, area, "area of the board");
        let is = [output.measures.length, output.measures.breadth];
        close_all(&is, &sizes, "sizes");
    }

    // The posts stand under the treads, so nothing has to be left between the flights.
    let mut near = landing(true);
    near.form = Form::Landing(Turn {
        half: true,
        gap: Some(0.0),
        ..Turn::default()
    });
    close(measures(&near).unwrap().breadth, 1800.0, "breadth");

    type Rule = fn(&mut Rules);
    let cases: [(Rule, StairError); 4] = [
        // 144 for the steps and 20 that have to stay.
        (
            |rules| rules.string_width = Some(163.0),
            StairError::NarrowString { needed: 164.0 },
        ),
        (
            |rules| rules.rest = 19.0,
            StairError::Measure(Measure::Rest),
        ),
        // A string of 50 that is 51 in does not end at a post of 100.
        (
            |rules| rules.overhang = 51.0,
            StairError::Measure(Measure::Overhang),
        ),
        (
            |rules| rules.post = 426.0,
            StairError::Measure(Measure::Post),
        ),
    ];
    for (change, expected) in cases {
        let mut stair = landing(false);
        change(&mut stair.rules);
        assert_eq!(bare(build(&stair).unwrap_err()), expected);
    }
}

/// The handrails of the 3-4-5 stair lie on z = 1080 + 0.75 x, 900 over the front edges. Being 40 thick they are 50 high
/// upright, so their undersides lie on 1030 + 0.75 x.
fn railed(form: Form, strings: Strings, railing: Railing) -> StairOutput {
    let mut stair = Stair { form, ..round() };
    if matches!(form, Form::Landing(_)) {
        (stair.height, stair.rises) = (2880.0, Rises::Count(16));
    }
    (stair.rules.strings, stair.rules.railing) = (strings, railing);
    build(&stair).unwrap()
}

fn count(output: &StairOutput, role: Role) -> usize {
    let members = output.members.iter();
    members.filter(|member| member.role == role).count()
}

/// Posts 100 thick stand in line with the strings, 25 over at each side, in front of them and behind them.
#[test]
fn a_railing_goes_from_post_to_post() {
    // Closed strings go from -40 to 3420. Their upper edge is 50 over the front edges, on 230 + 0.75 x.
    let output = railed(Form::Straight, Strings::Closed, Railing::Both);
    let foot = bounds(named(&output, "foot/left"));
    let top = 1080.0 - 30.0 + 50.0;
    close_all(&foot, &[-140.0, 425.0, 0.0, -40.0, 525.0, top], "foot");
    let head = bounds(named(&output, "head/right"));
    let top = 1080.0 + 0.75 * 3420.0 + 50.0;
    let place = [3420.0, -525.0, 2700.0, 3520.0, -425.0, top];
    close_all(&head, &place, "head");
    // Sawn from its lower corner in front, (-40, 1000), to the upper one behind, (3420, 3645).
    let rail = named(&output, "rail/flight1/left");
    let (size, cuts) = timber(rail);
    let length = 0.8 * 3460.0 + 0.6 * 2645.0;
    close_all(&size.to_array(), &[length, 60.0, 40.0], "handrail");
    let ends: Vec<DVec3> = cuts
        .iter()
        .map(|cut| rail.frame.point_to_world(cut.point))
        .collect();
    assert!(ends[0].distance(DVec3::new(-40.0, 445.0, 1000.0)) < 1e-6);
    assert!(ends[1].distance(DVec3::new(3420.0, 445.0, 3645.0)) < 1e-6);
    // 3460 hold 23 balusters with 24 times 115.4 between them, one less would need 121.4. Each is 800 long in its
    // middle.
    assert_eq!(count(&output, Role::Baluster), 2 * 23);
    let each = (3460.0 + 30.0) / 24.0;
    let third = named(&output, "baluster/flight1/right/3");
    let begin = -40.0 - 30.0 + 3.0 * each;
    let low = 230.0 + 0.75 * begin;
    let long = 800.0 + 0.75 * 30.0;
    let place = [begin, -490.0, low, begin + 30.0, -460.0, low + long];
    close_all(&bounds(third), &place, "baluster");
    let (size, cuts) = timber(third);
    close(size.x, long, "length of a baluster");
    for (cut, (key, side)) in cuts.iter().zip([("foot", -1.0), ("head", 1.0)]) {
        let normal = third.frame.vector_to_world(cut.normal);
        assert_eq!(cut.key, key);
        assert!(normal.distance(DVec3::new(-0.6, 0.0, 0.8) * side) < 1e-9);
    }
    let middle = third.frame.point_to_world(cuts[0].point);
    close(middle.z, low + 0.75 * 15.0, "foot of the baluster");
    let is = output.measures;
    let sizes = [is.length, is.outer_width, is.breadth];
    close_all(&sizes, &[3460.0 + 200.0, 1050.0, 1050.0], "sizes");

    // On one side only: seen from below to the left of a line, the stair keeps its string there.
    let mut one = Stair {
        side: Side::Left,
        ..round()
    };
    one.rules.railing = Railing::Left;
    let output = build(&one).unwrap();
    close(output.flights[0].origin().y, 500.0, "beside the line");
    close(output.measures.outer_width, 1025.0, "width");
    assert_eq!(count(&output, Role::Handrail), 1);
    one.rules.railing = Railing::Right;
    close(
        build(&one).unwrap().flights[0].origin().y,
        525.0,
        "beside the line",
    );

    // On cut strings the posts stand under the ends of the treads, in front of the first one and behind the exit
    // tread at 3480. That wants 23 balusters of 30, with 2790 / 24 = 116.25 between them. At equal distances some
    // would stand over a front edge, so they move a little: 112.5 to 120. The last one stands at the end of its tread.
    let output = railed(Form::Straight, Strings::Cut, Railing::Left);
    let foot = bounds(named(&output, "foot/left"));
    close_all(&foot, &[-100.0, 350.0, 0.0, 0.0, 450.0, 1130.0], "foot");
    close(bounds(named(&output, "head/left"))[0], 3480.0, "head");
    assert_eq!(count(&output, Role::Baluster), 23);
    for (number, middle, under) in [(1, 135.0, 180.0), (4, 585.0, 540.0), (23, 3345.0, 2520.0)] {
        let baluster = named(&output, &format!("baluster/flight1/left/{number}"));
        let top = 1030.0 + 0.75 * (middle + 15.0);
        let place = [middle - 15.0, 385.0, under, middle + 15.0, 415.0, top];
        close_all(&bounds(baluster), &place, "on a tread");
        assert_eq!(timber(baluster).1.len(), 1);
    }
    // Without the exit tread the strings end at 3420, and behind 3360 there is nothing to stand on: 22 every
    // 3450 / 23 = 150 end at 3300, 120 before the post. The 85 of a narrow exit tread are too little for one of
    // 100. Of those 16 keep the rule and are uneven, so there is one more, and no other.
    for (has_exit, nosing, thick, balusters) in [(false, 40.0, 30.0, 22), (true, 5.0, 100.0, 17)] {
        let mut stair = round();
        (stair.rules.strings, stair.rules.railing) = (Strings::Cut, Railing::Left);
        (stair.rules.exit_tread, stair.rules.nosing) = (has_exit, nosing);
        (stair.rules.rail_width, stair.rules.baluster) = (100.0, thick);
        assert_eq!(count(&build(&stair).unwrap(), Role::Baluster), balusters);
    }
}

/// The landing lies at 1440, a handrail over it at 2340. The one of the first flight ends at 1740 on 2385, that
/// of the second begins 40 before its first front edge, on 1440 + 1050.
#[test]
fn a_railing_goes_around_landings_and_corners() {
    let turn = |half: bool, gap: f64| {
        Form::Landing(Turn {
            half,
            gap: Some(gap),
            ..Turn::default()
        })
    };
    let output = railed(turn(false, 0.0), Strings::Closed, Railing::Both);
    let top = |output: &StairOutput, name: &str| {
        bounds(named(output, &format!("landing1/post/{name}")))[5]
    };
    let tops = ["inner", "flight1", "corner", "flight2"].map(|name| top(&output, name));
    close_all(&tops, &[2540.0, 2435.0, 2390.0, 2540.0], "posts");
    let level = bounds(named(&output, "rail/landing1/outer1"));
    let place = [1840.0, -505.0, 2300.0, 2690.0, -445.0, 2340.0];
    close_all(&level, &place, "around the landing");
    // 850 between the posts hold five, square at both ends.
    let fifth = named(&output, "baluster/landing1/outer2/5");
    close(timber(fifth).0.x, 860.0, "on the landing");
    assert!(timber(fifth).1.is_empty());
    // The strings of the second flight reach from 40 before its first front edge to 1740: 12 balusters. Their upper
    // edge is 50 over the front edges.
    let first = bounds(named(&output, "baluster/flight2/left/1"));
    let begin = -40.0 - 30.0 + (1780.0 + 30.0) / 13.0;
    let foot = 1440.0 + 180.0 + 50.0 + 0.75 * begin;
    close(first[2], foot, "on the second flight");
    let sides = |output: &StairOutput| -> Vec<String> {
        let rails = output
            .members
            .iter()
            .filter_map(|m| m.key.strip_prefix("rail/"));
        rails.map(str::to_owned).collect()
    };
    let left = ["flight1/left", "flight2/left"];
    let outer = ["landing1/outer1", "landing1/outer2"];
    let right = ["flight1/right", "flight2/right"];
    assert_eq!(sides(&output), [left, right, outer].concat());
    // The posts of the second flight end 100 behind its strings, those of the first one stand before it.
    let is = output.measures;
    let far = 1740.0 + 1050.0;
    let high = 525.0 + 40.0 + 1740.0 + 100.0;
    close_all(
        &[is.length, is.breadth],
        &[140.0 + far, 525.0 + high],
        "sizes",
    );

    // The post in the outer corner, from 2690 to 2790 and from -525 to -425, goes through a floor on 2000. It stands on
    // the lower floor, which is not in its way.
    let open = |low: [f64; 2], high: [f64; 2]| {
        let [[x, y], [far, last]] = [low, high];
        [[x, y], [far, y], [far, last], [x, last]].map(DVec2::from)
    };
    let floor = |underside: f64, beside: f64| Ceiling {
        underside,
        top: underside + 262.0,
        outline: open([-3000.0; 2], [6000.0; 2]).to_vec(),
        openings: vec![
            open([-1000.0; 2], [2680.0, 5000.0]).to_vec(),
            open([2600.0, beside], [3000.0, 5000.0]).to_vec(),
        ],
    };
    assert!(is_in_the_way(&output.railing, &floor(2000.0, -430.0)));
    assert!(!is_in_the_way(&output.railing, &floor(2000.0, -525.0)));
    let lower = Ceiling {
        openings: Vec::new(),
        ..floor(-262.0, 0.0)
    };
    assert!(!is_in_the_way(&output.railing, &lower));

    // Between posts 100 apart there is nothing, between those 350 apart a handrail and two balusters.
    let output = railed(turn(true, 150.0), Strings::Closed, Railing::Left);
    assert_eq!(sides(&output), left);
    let output = railed(turn(true, 400.0), Strings::Closed, Railing::Left);
    assert_eq!(sides(&output), [&left[..], &["landing1/eye"]].concat());
    assert!(
        output
            .members
            .iter()
            .all(|m| m.key != "baluster/landing1/eye/3")
    );
    close(top(&output, "inner2"), 2540.0, "the upper post at the eye");
    // The other side is as without a railing.
    close(top(&output, "corner"), 1395.0, "corner");
    let output = railed(turn(true, 150.0), Strings::Closed, Railing::Right);
    let around = ["landing1/outer1", "landing1/outer2", "landing1/back"];
    assert_eq!(sides(&output), [&right[..], &around].concat());

    // With cut strings the posts of the landing go up through it, and through the first step behind it.
    let output = railed(turn(false, 0.0), Strings::Cut, Railing::Left);
    let through: Vec<&str> = output
        .seats
        .iter()
        .filter(|seat| output.members[seat.guest].key == "landing1/post/inner")
        .map(|seat| seat.key.as_str())
        .collect();
    assert_eq!(
        through,
        ["landing1/board/inner", "tread9/inner", "riser9/inner"]
    );
    // Up to the post at 1740 stand 11 balusters with 1410 / 12 = 117.5 between them, more or less 2.5: the last one at
    // 1607.5 on the seventh tread. The post ends 60 behind the first front edge of the second flight, and up to 1800
    // there are 11 again, the first 120 behind it.
    let last = bounds(named(&output, "baluster/flight1/left/11"));
    close_all(&[last[0], last[2]], &[1592.5, 1260.0], "before the landing");
    let first = bounds(named(&output, "baluster/flight2/left/1"));
    let beyond = first[1] - output.flights[1].origin().y;
    close_all(
        &[beyond, first[2]],
        &[60.0 + 120.0, 1620.0],
        "behind the post",
    );

    // Winding steps: straight from post to post, 900 over the front edges where it comes nearest to them. In the
    // corner outside there is a post now, at which the strings end.
    let mut stair = wound(Winders::default());
    stair.rules.railing = Railing::Both;
    let output = build(&stair).unwrap();
    let first = 6.5 * 270.0 - 225.0 * std::f64::consts::FRAC_PI_2;
    let post = bounds(named(&output, "turn1/outer/post"));
    let place = [first + 875.0, -525.0, 0.0, first + 975.0, -425.0];
    close_all(&post[..5], &place, "outer post");
    let string = corners(named(&output, "flight1/right"));
    let end = string
        .iter()
        .map(|corner| corner.x)
        .fold(f64::MIN, f64::max);
    close(end, first + 875.0, "outer string");
    assert!(
        output
            .seats
            .iter()
            .any(|seat| seat.key == "tread7/turn1/outer")
    );
    for key in [
        "flight1/left",
        "flight1/right",
        "flight2/left",
        "flight2/right",
    ] {
        let rail = named(&output, &format!("rail/{key}"));
        let string = corners(named(&output, key));
        let way = rail.frame.x();
        let from = rail.frame.point_to_world(DVec3::Z * 40.0);
        let flat = way.with_z(0.0);
        // The upper edge of the strings runs beside the front edges, so over its corners the handrail has at least 900
        // less the 40 of the margin on their upright: 40 / cos.
        let along = |place: DVec3| (place - from).dot(flat) / flat.length_squared();
        let over = |place: DVec3| from.z + way.z * along(place) - place.z;
        let least = string
            .iter()
            .map(|corner| over(*corner))
            .fold(f64::MAX, f64::min);
        assert!(least > 700.0 && least < 860.0, "{key}: {least}");
        // Every baluster stands on the string. Where its edge bends under one, that is up to 5 longer to be sawn.
        let top = |at: f64| {
            let nexts = string.iter().cycle().skip(1);
            let pieces = string.iter().zip(nexts);
            let pieces = pieces.map(|(a, b)| (along(*a), along(*b), a.z, b.z));
            let there = pieces.filter(|(a, b, ..)| a != b && (a - at) * (b - at) <= 0.0);
            let heights = there.map(|(a, b, low, high)| low + (high - low) * (at - a) / (b - a));
            heights.fold(f64::MIN, f64::max)
        };
        let is_it = |member: &&Member| member.key.starts_with(&format!("baluster/{key}/"));
        let balusters: Vec<&Member> = output.members.iter().filter(is_it).collect();
        assert!(balusters.len() > 3, "{key}");
        for baluster in balusters {
            let foot = baluster.frame.point_to_world(timber(baluster).1[0].point);
            let gap = foot.z - top(along(foot));
            assert!(gap > -1e-6 && gap < 5.0, "{}: {gap}", baluster.key);
        }
    }
    let is = output.measures;
    let last = 3780.0 - 450.0 * std::f64::consts::FRAC_PI_2 - first + 60.0;
    let sizes = [140.0 + first + 975.0, 525.0 + 450.0 + last + 100.0];
    close_all(&[is.length, is.breadth], &sizes, "sizes");
    // The posts in the corner stand 50 over the higher of the two handrails that end at them.
    for (post, side) in [("turn1/post", "left"), ("turn1/outer/post", "right")] {
        let [low, high] = [1, 2].map(|flight| {
            let rail = named(&output, &format!("rail/flight{flight}/{side}"));
            let ends = timber(rail).1.iter();
            let ends = ends.map(|cut| rail.frame.point_to_world(cut.point).z);
            let ends: Vec<f64> = ends.collect();
            let plumb = 40.0 / rail.frame.x().with_z(0.0).length();
            [ends[0] + plumb, ends[1]]
        });
        let top = low[1].max(high[0]) + 50.0;
        close(bounds(named(&output, post))[5], top, post);
    }
    // Outside there is one only for a railing on that side.
    for (railing, is_there) in [(Railing::Left, false), (Railing::Right, true)] {
        let mut one = stair.clone();
        one.rules.railing = railing;
        let output = build(&one).unwrap();
        let mut members = output.members.iter();
        let has_one = members.any(|member| member.key == "turn1/outer/post");
        assert_eq!(has_one, is_there, "{railing:?}");
    }
    // The first handrail inside begins 40 before the first front edge, where steps are still straight. It ends at the
    // post, 75 before the corner, between the sixth and the seventh front edge. At the strings these lie 196.0 and
    // 55.1 before the corner, and 15 deeper, where they end, a little more. On the walking line they are at 1350, still
    // straight ahead, and at 1620, on the quarter circle.
    let rail = named(&output, "rail/flight1/left");
    let ends = timber(rail).1.iter();
    let ends = ends.map(|cut| rail.frame.point_to_world(cut.point));
    let ends: Vec<DVec3> = ends.collect();
    let plumb = 40.0 / rail.frame.x().with_z(0.0).length();
    close(ends[0].z, 1080.0 - 40.0 * 180.0 / 270.0 - plumb, "foot");
    let share = 170.0 / 270.0;
    let whole = 450.0 * std::f64::consts::FRAC_PI_2;
    let inner = |t: f64| t - share * (t - t * t * share / (2.0 * whole));
    let turned = (1620.0 - first) / 450.0;
    let circle = DVec2::new(first, 450.0) + DVec2::new(turned.sin(), -turned.cos()) * 450.0;
    let deep = |walk: DVec2, before: f64| {
        let face = DVec2::new(first - inner(before), 450.0);
        walk.lerp(face, (465.0 - walk.y) / (450.0 - walk.y)).x
    };
    let [sixth, seventh] = [deep(DVec2::new(1350.0, 0.0), 405.0), deep(circle, 135.0)];
    let share = (first - 75.0 - sixth) / (seventh - sixth);
    close(ends[1].z, 900.0 + 1080.0 + 180.0 * share, "top");
}

#[test]
fn what_misses_a_limit_is_noted_and_what_cannot_be_built_refused() {
    let notes = |stair: Stair| build(&stair).unwrap().notes;
    assert_eq!(notes(stair()), []);
    // 2700 / 13 = 207.7 and 2 * 207.7 + 200 = 615.4.
    let steep = Stair {
        rises: Rises::Count(13),
        goings: Goings::Size(200.0),
        ..stair()
    };
    let rise = Note::Rise {
        rise: 2700.0 / 13.0,
        least: 140.0,
        most: 200.0,
    };
    let going = Note::Going {
        going: 200.0,
        least: 230.0,
    };
    assert_eq!(notes(steep), [rise, going]);
    let mut flat = Stair {
        rises: Rises::Count(15),
        goings: Goings::Size(300.0),
        ..stair()
    };
    flat.rules.width = 700.0;
    let stride = Note::Stride {
        stride: 660.0,
        least: 590.0,
        most: 650.0,
    };
    let width = Note::Width {
        width: 700.0,
        least: 800.0,
    };
    assert_eq!(notes(flat), [stride, width]);
    // 3600 / 180 = 20 rises in one flight, or 12 and 8.
    let high = |form: Form| Stair {
        height: 3600.0,
        form,
        ..stair()
    };
    let flight = Note::Flight {
        rises: 20,
        most: 18,
    };
    assert_eq!(notes(high(Form::Straight)), [flight]);
    let landing = |first: u32, gap: f64| {
        Form::Landing(Turn {
            half: true,
            first: Some(first),
            gap: Some(gap),
            ..Turn::default()
        })
    };
    assert_eq!(notes(high(landing(12, 50.0))), []);
    type Rule = fn(&mut Rules);
    let same: Rule = |_| {};
    let cases: [(Form, Rule, StairError); 5] = [
        (landing(1, 50.0), same, StairError::First { most: 18 }),
        (landing(19, 50.0), same, StairError::First { most: 18 }),
        // The posts at the inner strings are 100 thick, the strings 50.
        (landing(10, 49.0), same, StairError::Measure(Measure::Gap)),
        (
            landing(10, 50.0),
            |rules| rules.post = 49.0,
            StairError::Measure(Measure::Post),
        ),
        // Two beams of 71 would meet in a post of 100 when each sits 15 deep.
        (
            landing(10, 50.0),
            |rules| rules.beam_width = 71.0,
            StairError::Measure(Measure::Beam),
        ),
    ];
    for (form, change, expected) in cases {
        let mut stair = high(form);
        change(&mut stair.rules);
        assert_eq!(bare(build(&stair).unwrap_err()), expected);
    }
    let low = Stair {
        height: 500.0,
        ..high(landing(2, 50.0))
    };
    assert_eq!(build(&low).unwrap_err(), StairError::FewForLanding);

    // Winding steps. If 240 of 270 were to stay at the inner strings, only 30/270 of 3780 could get lost along
    // them, less than the arc of 706.86. So all steps lose the same.
    let mut wide = wound(Winders::default());
    wide.limits.least_inner = 240.0;
    let half_arc = 225.0 * std::f64::consts::FRAC_PI_2;
    match notes(wide.clone())[..] {
        [Note::Inner { going, least, .. }] => {
            close(
                going,
                270.0 * (1.0 - 2.0 * half_arc / 3780.0),
                "inner going",
            );
            close(least, 240.0, "limit");
        }
        ref notes => panic!("{notes:?}"),
    }
    // Of the inner strings 50 have to be left beside the post, which takes 75: 85 with the 40 before the first
    // front edge, and 65 with the 60 behind the last one.
    let at = |position: Position| Winders {
        position,
        ..Winders::default()
    };
    match build(&wound(at(Position::At(84.0)))).unwrap_err() {
        StairError::WindingPlace { least, most } => {
            close(least, 85.0, "least");
            close(most, 3780.0 - 2.0 * half_arc - 65.0, "most");
        }
        error => panic!("{error:?}"),
    }
    let short = Stair {
        height: 900.0,
        goings: Goings::Run(800.0),
        ..wound(Winders::default())
    };
    match build(&short).unwrap_err() {
        StairError::ShortForWinding { needed } => {
            close(needed, 2.0 * half_arc + 150.0, "needed");
        }
        error => panic!("{error:?}"),
    }
    let mut cut = wound(Winders::default());
    cut.rules.strings = Strings::Cut;
    assert_eq!(build(&cut).unwrap_err(), StairError::CutWinding);
    // Between two posts of 100 there has to be a string.
    let near = wound(Winders {
        half: true,
        gap: Some(99.0),
        ..Winders::default()
    });
    assert_eq!(
        bare(build(&near).unwrap_err()),
        StairError::Measure(Measure::Gap)
    );
    // Where nosing and riser have no room, the refusal says where, and one value that is enough by itself.
    let deep = |nosing: f64, riser_thickness: f64| Rules {
        nosing,
        riser_thickness,
        ..Rules::default()
    };
    let bare_steps = Rules {
        risers: false,
        ..deep(130.0, 20.0)
    };
    let before = Position::At(120.0);
    let cases = [
        (false, before, None, deep(100.0, 40.0), Tight::First, 120.0),
        (true, before, None, deep(100.0, 40.0), Tight::First, 120.0),
        (false, before, None, bare_steps, Tight::First, 120.0),
        // The first flight is 300 long and has room for the 250.
        (
            true,
            Position::At(300.0),
            None,
            deep(150.0, 100.0),
            Tight::Gap,
            150.0,
        ),
        (
            true,
            Position::Middle,
            Some(100.0),
            deep(90.0, 20.0),
            Tight::Gap,
            100.0,
        ),
    ];
    for (half, position, gap, rules, tight, long) in cases {
        let behind = rules.nosing
            + if rules.risers {
                rules.riser_thickness
            } else {
                0.0
            };
        let mut winders = Winders {
            half,
            position,
            gap,
            ..Winders::default()
        };
        let mut stair = wound(winders);
        stair.height = if tight == Tight::Gap { 2740.0 } else { 2700.0 };
        stair.rules = rules;
        let error = build(&stair).unwrap_err();
        let StairError::NoRoom {
            place,
            length,
            behind: taken,
            has_riser,
            works,
        } = error
        else {
            panic!("{error:?}");
        };
        assert_eq!(
            (place, length, taken, has_riser),
            (tight, long, behind, stair.rules.risers)
        );
        match works.unwrap() {
            Works::First(first) => winders.position = Position::At(first),
            Works::Gap(gap) => winders.gap = Some(gap),
            Works::Nosing(nosing) => stair.rules.nosing = nosing,
        }
        stair.form = Form::Winding(winders);
        assert!(build(&stair).is_ok(), "{works:?} for {stair:?}");
    }
    let narrow = |height: f64, change: Rule, gap: f64| {
        let mut stair = wound(Winders {
            half: true,
            gap: Some(gap),
            ..Winders::default()
        });
        stair.height = height;
        change(&mut stair.rules);
        build(&stair)
    };
    // A riser whose foot passes by the short string between the flights ends in the post: 80 behind the front
    // edge across the middle, 625 from the middle of the flight, where the housings end at 620.
    let thin: Rule = |rules| {
        rules.string_thickness = 45.0;
        rules.housing = 20.0;
        rules.nosing = 60.0;
    };
    assert!(narrow(2680.0, thin, 100.0).is_ok());
    // Here the ninth riser would stand in the tenth one within its groove. In the lower stair the end of the sixth
    // one would only just touch the string, 0.4 deep at the rear.
    let mut low = wound(Winders {
        half: true,
        position: Position::Start,
        gap: Some(100.0),
        ..Winders::default()
    });
    low.height = 2510.0;
    let usual = narrow(2700.0, |_| {}, 100.0).unwrap();
    for (output, riser) in [(usual, 9), (build(&low).unwrap(), 6)] {
        let blunt = Note::Blunt {
            risers: vec![riser],
            lower: 10.0,
        };
        assert!(output.notes.contains(&blunt), "{:?}", output.notes);
        let rise = output.measures.rise;
        close(
            timber(named(&output, &format!("riser{riser}"))).0.z,
            rise,
            "no groove",
        );
    }

    type Change = fn(&mut Stair);
    let cases: [(Change, StairError); 16] = [
        (|s| s.bottom = f64::NAN, StairError::NotFinite),
        (|s| s.start.x = 1e9, StairError::TooLarge),
        (|s| s.along = DVec2::ZERO, StairError::Direction),
        (|s| s.rises = Rises::Count(1), StairError::Count(1)),
        (|s| s.rises = Rises::Count(0), StairError::Count(0)),
        (|s| s.rises = Rises::Near(20.0), StairError::Count(101)),
        (|s| s.height = 0.0, StairError::Measure(Measure::Height)),
        (
            |s| s.height = f64::NAN,
            StairError::Measure(Measure::Height),
        ),
        (
            |s| s.rises = Rises::Near(-180.0),
            StairError::Measure(Measure::Rise),
        ),
        (
            |s| s.goings = Goings::Run(f64::INFINITY),
            StairError::Measure(Measure::Run),
        ),
        (
            |s| s.rules.width = f64::NAN,
            StairError::Measure(Measure::Width),
        ),
        // Strings have to keep some wood behind the housings, and treads above the grooves.
        (
            |s| s.rules.housing = 46.0,
            StairError::Measure(Measure::Housing),
        ),
        (
            |s| s.rules.groove = 41.0,
            StairError::Measure(Measure::Groove),
        ),
        (
            |s| s.limits.least_rise = 210.0,
            StairError::Measure(Measure::Limits),
        ),
        // Between treads of 45 at a rise of 54 nothing is left.
        (
            |s| s.rises = Rises::Count(50),
            StairError::LowRise { rise: 54.0 },
        ),
        (
            |s| s.goings = Goings::Run(630.0),
            StairError::ShortGoing {
                going: 45.0,
                least: 50.0,
            },
        ),
    ];
    for (change, expected) in cases {
        let mut stair = Stair {
            rises: Rises::Count(15),
            ..stair()
        };
        change(&mut stair);
        assert_eq!(bare(build(&stair).unwrap_err()), expected);
        assert_eq!(bare(measures(&stair).unwrap_err()), expected);
    }
    // What a railing cannot be made of, and one that would lie in the strings.
    let of_railing: [(Change, StairError); 6] = [
        (
            |s| s.rules.baluster = 5.0,
            StairError::Measure(Measure::Railing),
        ),
        (
            |s| s.rules.rail_width = 101.0,
            StairError::Measure(Measure::Railing),
        ),
        (|s| s.rules.post = 40.0, StairError::Measure(Measure::Post)),
        (
            |s| (s.rules.rail_height, s.rules.margin_above) = (250.0, 200.0),
            StairError::LowRail,
        ),
        // It takes 125 upright, and the strings stand 50 over the front edges: 25 are left.
        (
            |s| (s.rules.rail_height, s.rules.rail_thickness) = (200.0, 100.0),
            StairError::LowRail,
        ),
        // 212.5 upright: 37.5 are left over the front edges.
        (
            |s| {
                s.rules.strings = Strings::Cut;
                (s.rules.rail_height, s.rules.rail_thickness) = (250.0, 170.0);
            },
            StairError::LowRail,
        ),
    ];
    for (change, expected) in of_railing {
        let mut stair = round();
        change(&mut stair);
        assert!(build(&stair).is_ok(), "{expected}");
        stair.rules.railing = Railing::Both;
        assert_eq!(bare(build(&stair).unwrap_err()), expected);
        assert_eq!(bare(measures(&stair).unwrap_err()), expected);
    }
}

/// A measure outside its limits is a `Measure` here, whatever it was; the numbers are told in the message.
fn bare(error: StairError) -> StairError {
    match error {
        StairError::Outside { measure, .. } => StairError::Measure(measure),
        other => other,
    }
}

#[test]
fn a_refused_measure_says_what_was_given_and_what_is_allowed() {
    // The wood that stays under the steps is 19 mm, 20 to 2000 mm are allowed.
    let mut stair = stair();
    stair.rules.rest = 19.0;
    let error = build(&stair).unwrap_err();
    assert_eq!(
        error.german(),
        "Das Holz, das unter den Stufen von der Wange bleibt, ist 19 mm; erlaubt ist von 20 bis 2000 mm."
    );
}
