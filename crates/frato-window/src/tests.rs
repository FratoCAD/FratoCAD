//! Expected values are worked out by hand; the way is in `docs/specs/window.md`, section 6, or beside them.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use frato_geom::DVec3;

use crate::*;

const NEAR: f64 = 0.01;

fn host(layers: &[(f64, LayerIs)], width: f64, height: f64) -> Host {
    let layer = |(thickness, is): &(f64, LayerIs)| HostLayer {
        thickness: *thickness,
        is: *is,
    };
    Host {
        layers: layers.iter().map(layer).collect(),
        width,
        height,
    }
}

/// Sheet, studs, sheet and counter battens: the studs lie from 15 to 175, the face at 230.
fn outer_wall(width: f64, height: f64) -> Host {
    use LayerIs::{Battens, Sheet, Studs};
    let layers = [
        (15.0, Sheet),
        (160.0, Studs),
        (15.0, Sheet),
        (40.0, Battens),
    ];
    host(&layers, width, height)
}

/// The window that fills the opening of the host with the gaps of the rules.
fn fitted(unit: Unit, rules: &Installation, host: &Host) -> (Unit, Output) {
    let [width, height] = frame_for(&unit, rules, host).unwrap();
    let unit = Unit {
        width,
        height,
        ..unit
    };
    let output = build(&unit, rules, host).unwrap();
    (unit, output)
}

/// The box around a part before its cut, in the frame of the opening.
fn span(member: &Member) -> (DVec3, DVec3) {
    let corners: Vec<DVec3> = match &member.body {
        Body::Timber {
            length,
            width,
            height,
            ..
        } => vec![DVec3::ZERO, DVec3::new(*length, *width, *height)],
        Body::Board { outline, thickness } => {
            let points = outline.outer().iter();
            points
                .flat_map(|p| [p.extend(0.0), p.extend(*thickness)])
                .collect()
        }
    };
    let points = corners.iter().map(|p| member.frame.point_to_world(*p));
    points.fold(
        (DVec3::INFINITY, DVec3::NEG_INFINITY),
        |(low, high), point| (low.min(point), high.max(point)),
    )
}

/// Checks the boxes of the named parts.
#[track_caller]
fn expect(output: &Output, wanted: &[(&str, [f64; 3], [f64; 3])]) {
    for (key, low, high) in wanted {
        let member = output.members.iter().find(|member| member.key == *key);
        let Some(member) = member else {
            panic!("no {key}");
        };
        let is = span(member);
        let (low, high) = (DVec3::from(*low), DVec3::from(*high));
        let is_right = is.0.abs_diff_eq(low, NEAR) && is.1.abs_diff_eq(high, NEAR);
        assert!(is_right, "{key} is {is:?}");
    }
}

/// All four ends of every layer: left and right, bottom, top.
#[track_caller]
fn expect_ends(output: &Output, wanted: &[[f64; 3]]) {
    assert_eq!(output.ends.len(), wanted.len());
    for (index, (is, [side, bottom, top])) in output.ends.iter().zip(wanted).enumerate() {
        let pairs = [
            (is.left, side),
            (is.right, side),
            (is.bottom, bottom),
            (is.top, top),
        ];
        let is_right = pairs.iter().all(|(a, b)| (a - **b).abs() < NEAR);
        assert!(is_right, "layer {index} is {is:?}");
    }
}

fn keys(output: &Output) -> Vec<&str> {
    output.members.iter().map(|m| m.key.as_str()).collect()
}

#[test]
fn the_build_up_decides_which_boards_there_are_and_where_they_lie() {
    let rules = Installation::default();
    // The first worked example.
    let (unit, output) = fitted(Unit::default(), &rules, &outer_wall(1200.0, 1200.0));
    assert_eq!((unit.width, unit.height), (1170.0, 1155.0));
    expect_ends(
        &output,
        &[
            [5.0, 10.0, 5.0],
            [0.0; 3],
            [25.0, 0.0, 25.0],
            [25.0, 0.0, 25.0],
        ],
    );
    expect(
        &output,
        &[
            ("frame", [15.0, 97.0, 30.0], [1185.0, 175.0, 1185.0]),
            ("support1", [15.0, 97.0, 0.0], [115.0, 152.0, 30.0]),
            ("support2", [1085.0, 97.0, 0.0], [1185.0, 152.0, 30.0]),
            ("outside/wedge", [25.0, 175.0, 0.0], [1175.0, 230.0, 26.24]),
            ("outside/left", [25.0, 175.0, 28.44], [45.0, 230.0, 1155.0]),
            (
                "outside/right",
                [1155.0, 175.0, 28.44],
                [1175.0, 230.0, 1155.0],
            ),
            (
                "outside/top",
                [25.0, 175.0, 1155.0],
                [1175.0, 230.0, 1175.0],
            ),
            ("inside/sill", [-25.0, -40.0, 10.0], [1225.0, 97.0, 30.0]),
            ("inside/left", [5.0, 0.0, 30.0], [25.0, 97.0, 1175.0]),
            ("inside/right", [1175.0, 0.0, 30.0], [1195.0, 97.0, 1175.0]),
            ("inside/top", [5.0, 0.0, 1175.0], [1195.0, 97.0, 1195.0]),
        ],
    );
    let sill = output.members.iter().find(|m| m.key == "outside/sill");
    let sill = sill.unwrap();
    // Its upper edge at the back is level with the lower edge of the frame, 20 behind its outer face.
    let back = sill.frame.point_to_world(DVec3::new(0.0, 0.0, 2.0));
    assert!(back.abs_diff_eq(DVec3::new(25.0, 155.0, 30.0), NEAR));
    let Body::Board { outline, thickness } = &sill.body else {
        panic!("{:?}", sill.body);
    };
    assert_eq!(*thickness, 2.0);
    assert!((outline.area() - 1150.0 * 115.439).abs() < 1.0);
    // The upper edge at the facade is 40·tan 5° higher than that of the drip edge.
    let drip = sill.frame.point_to_world(DVec3::new(0.0, 115.439, 2.0));
    assert!(drip.abs_diff_eq(DVec3::new(25.0, 270.0, 19.94), NEAR));
    // The wedge and the side boards are cut along the sill: 55·tan 5° = 4.81 from end to end.
    for (key, on_plane) in [
        ("outside/wedge", DVec3::new(25.0, 230.0, 21.43)),
        ("outside/left", DVec3::new(45.0, 175.0, 33.25)),
    ] {
        let member = output.members.iter().find(|m| m.key == key).unwrap();
        let Body::Timber { cut: Some(cut), .. } = &member.body else {
            panic!("{key} has no cut");
        };
        let away = member.frame.point_to_local(on_plane) - cut.point;
        assert!(away.dot(cut.normal).abs() < NEAR, "{key}");
    }

    // The second one: the sheet covers the frame, and there is nothing inside.
    use LayerIs::{Battens, Other, Sheet, Studs};
    let simple = host(&[(160.0, Studs), (15.0, Sheet)], 1200.0, 1200.0);
    let (_, output) = fitted(Unit::default(), &rules, &simple);
    expect_ends(&output, &[[0.0; 3], [45.0, 24.93, 45.0]]);
    let mut wanted = vec!["frame", "sash1", "pane1", "handle", "support1", "support2"];
    assert_eq!(keys(&output)[..6], wanted);
    assert_eq!(keys(&output)[6..], ["outside/sill"]);
    expect(
        &output,
        &[("frame", [15.0, 82.0, 30.0], [1185.0, 160.0, 1185.0])],
    );
    // Bare studs get the window and nothing else.
    let bare = host(&[(160.0, Studs)], 1200.0, 1200.0);
    let (_, output) = fitted(Unit::default(), &rules, &bare);
    assert_eq!(keys(&output), wanted);

    // A lining on battens outside in the insulation: the frame stands on battens before the studs, from 175 to
    // 253, and the facade begins at 275.
    let front = Installation {
        place: Place::Front,
        ..Installation::default()
    };
    let layers = [
        (15.0, Sheet),
        (160.0, Studs),
        (100.0, Other),
        (40.0, Battens),
        (20.0, Sheet),
    ];
    let (_, output) = fitted(Unit::default(), &front, &host(&layers, 1200.0, 1200.0));
    expect_ends(
        &output,
        &[
            [5.0, 10.0, 5.0],
            [0.0; 3],
            [-60.0; 3],
            [25.0, 0.0, 25.0],
            [25.0, 0.0, 25.0],
        ],
    );
    expect(
        &output,
        &[
            ("frame", [15.0, 175.0, 30.0], [1185.0, 253.0, 1185.0]),
            ("support1", [15.0, 175.0, 0.0], [115.0, 230.0, 30.0]),
            (
                "surround/top",
                [-60.0, 175.0, 1200.0],
                [1260.0, 253.0, 1260.0],
            ),
            (
                "surround/bottom",
                [-60.0, 175.0, -60.0],
                [1260.0, 253.0, 0.0],
            ),
            ("surround/left", [-60.0, 175.0, 0.0], [0.0, 253.0, 1200.0]),
            (
                "surround/right",
                [1200.0, 175.0, 0.0],
                [1260.0, 253.0, 1200.0],
            ),
        ],
    );

    // A door has nothing below, and its boards stand on the floor: frame 885 - 30 by 2005 - 15.
    let door = Unit {
        kind: Kind::Door,
        ..Unit::default()
    };
    let (door, output) = fitted(door, &rules, &outer_wall(885.0, 2005.0));
    assert_eq!((door.width, door.height), (855.0, 1990.0));
    expect_ends(
        &output,
        &[
            [5.0, 0.0, 5.0],
            [0.0; 3],
            [25.0, 0.0, 25.0],
            [25.0, 0.0, 25.0],
        ],
    );
    wanted = vec![
        "frame",
        "leaf1",
        "handle",
        "outside/left",
        "outside/right",
        "outside/top",
        "inside/left",
        "inside/right",
        "inside/top",
    ];
    assert_eq!(keys(&output), wanted);
    expect(
        &output,
        &[
            ("outside/left", [25.0, 175.0, 0.0], [45.0, 230.0, 1960.0]),
            // 15 + 70 + 4 from both sides of the opening, 5 over the floor, 68 thick at the room side of 78.
            ("leaf1", [89.0, 97.0, 5.0], [796.0, 165.0, 1916.0]),
        ],
    );
    let leaf = output.members.iter().find(|m| m.key == "leaf1").unwrap();
    assert_eq!(leaf.frame.x(), DVec3::Z, "the grain of a door stands");
}

#[test]
fn typed_values_win_over_the_build_up() {
    let rules = Installation {
        support: Support {
            kind: SupportKind::Rail,
            ..Support::default()
        },
        outside: Outside {
            reveal: Board::Thick(0.0),
            sheets: Some(0.0),
            facade: Some(-10.0),
            wedge: Wanted::No,
            ..Outside::default()
        },
        inside: Inside {
            reveal: Board::Thick(12.5),
            sill: Board::Thick(0.0),
            ..Inside::default()
        },
        ..Installation::default()
    };
    let (_, output) = fitted(Unit::default(), &rules, &outer_wall(1200.0, 1200.0));
    // The outer sheet ends at the frame, the battens 10 beside it. Below both reach the sill:
    // 30 - 35·tan 5° - 2.01 and 30 - 75·tan 5° - 2.01.
    // Inside boards of 12.5 cover the frame by 10: 15 + 10 - 12.5. Without a sill they stand on the timber.
    expect_ends(
        &output,
        &[
            [12.5, 0.0, 12.5],
            [0.0; 3],
            [15.0, 24.93, 15.0],
            [5.0, 21.43, 5.0],
        ],
    );
    expect(
        &output,
        &[
            ("support1", [15.0, 97.0, 0.0], [1185.0, 152.0, 30.0]),
            ("inside/left", [12.5, 0.0, 0.0], [25.0, 97.0, 1175.0]),
        ],
    );
    let has = |key: &str| keys(&output).contains(&key);
    assert!(!has("outside/left") && !has("outside/wedge") && !has("inside/sill"));

    // A board of 30 finds no room in a gap of 15: it covers the frame by 15 instead of 10 and touches the stud.
    let mut thick = Installation::default();
    thick.inside.reveal = Board::Thick(30.0);
    let (_, output) = fitted(Unit::default(), &thick, &outer_wall(1200.0, 1200.0));
    expect(
        &output,
        &[
            ("inside/left", [0.0, 0.0, 30.0], [30.0, 97.0, 1170.0]),
            ("inside/top", [0.0, 0.0, 1170.0], [1200.0, 97.0, 1200.0]),
        ],
    );
}

/// The casement reaches from 15 + 70 + 4 = 89 to 1200 - 89 and up to 30 + 1155 - 74, its middle lies at 607.5. The
/// handle of 30 sits in the middle of the profile of 75, at the side to which the triangle of the turning casement
/// points.
#[test]
fn the_handle_is_opposite_the_hinges() {
    for (hinge, hinges, tip, handle) in [
        (Hand::Left, 89.0, 1111.0, 1111.0 - 37.5),
        (Hand::Right, 1111.0, 89.0, 89.0 + 37.5),
    ] {
        let unit = Unit {
            hinge,
            ..Unit::default()
        };
        let (_, output) = fitted(unit, &Installation::default(), &outer_wall(1200.0, 1200.0));
        let turns = [
            DVec3::new(hinges, 175.0, 104.0),
            DVec3::new(tip, 175.0, 607.5),
            DVec3::new(hinges, 175.0, 1111.0),
        ];
        assert_eq!(output.symbols[0], turns);
        let member = output.members.iter().find(|m| m.key == "handle").unwrap();
        let (low, high) = span(member);
        assert_eq!((low.x, high.x), (handle - 15.0, handle + 15.0));
    }
}

#[test]
fn a_shutter_box_lies_on_the_frame_or_before_the_lintel() {
    let with = |height: f64, depth: f64, place: BoxPlace| Installation {
        shutter: Some(Shutter {
            height,
            depth,
            place,
        }),
        ..Installation::default()
    };
    // On the frame it takes 200 of the opening. It is deeper than the frame, so the inner boards end below it.
    let rules = with(200.0, 150.0, BoxPlace::OverFrame);
    let (unit, output) = fitted(Unit::default(), &rules, &outer_wall(1200.0, 1400.0));
    assert_eq!(unit.height, 1155.0);
    expect(
        &output,
        &[
            ("box", [15.0, 25.0, 1185.0], [1185.0, 175.0, 1385.0]),
            ("inside/top", [5.0, 0.0, 1165.0], [1195.0, 97.0, 1185.0]),
            (
                "outside/top",
                [25.0, 175.0, 1155.0],
                [1175.0, 230.0, 1175.0],
            ),
        ],
    );
    // The layers end at the upper side of the boards: 1400 - 1185 and 1400 - 1175.
    expect_ends(
        &output,
        &[
            [5.0, 10.0, 215.0],
            [0.0; 3],
            [25.0, 0.0, 225.0],
            [25.0, 0.0, 225.0],
        ],
    );
    // Before the lintel it stands on the visible edge at 1155, and the layers in its depth end above it at 1255.
    let rules = with(100.0, 40.0, BoxPlace::BeforeLintel);
    let (unit, output) = fitted(Unit::default(), &rules, &outer_wall(1200.0, 1200.0));
    assert_eq!(unit.height, 1155.0);
    expect(
        &output,
        &[
            ("box", [25.0, 175.0, 1155.0], [1175.0, 215.0, 1255.0]),
            (
                "outside/top",
                [25.0, 215.0, 1155.0],
                [1175.0, 230.0, 1175.0],
            ),
        ],
    );
    assert!((output.ends[2].top + 55.0).abs() < NEAR);
    // Only 55 lie before the studs.
    let rules = with(100.0, 60.0, BoxPlace::BeforeLintel);
    let refused = frame_for(&Unit::default(), &rules, &outer_wall(1200.0, 1200.0));
    assert_eq!(refused, Err(WindowError::DeepBox { most: 55.0 }));
}

#[test]
fn frame_and_opening_follow_from_each_other() {
    let unit = Unit::default();
    let rules = Installation::default();
    let wall = outer_wall(1200.0, 1200.0);
    assert_eq!(opening_for(&unit, &rules, &wall), Ok([1200.0, 1200.0]));

    // The frame is held: 1210 leaves 20 at each side, 1190 in the height 5 above.
    let gaps = gaps_for(&unit, &rules, &outer_wall(1210.0, 1190.0)).unwrap();
    assert_eq!((gaps.sides, gaps.top, gaps.bottom), (20.0, 5.0, None));
    let small = gaps_for(&unit, &rules, &outer_wall(1160.0, 1200.0));
    let needed = WindowError::SmallOpening {
        width: 1170.0,
        height: 1185.0,
    };
    assert_eq!(small, Err(needed));

    // A thicker facade needs more below the frame: 300·tan 5° + 2.01 + 5 = 33.25, in steps of 5.
    use LayerIs::{Battens, Studs};
    let thick = host(&[(160.0, Studs), (280.0, Battens)], 1200.0, 1200.0);
    assert_eq!(frame_for(&unit, &rules, &thick), Ok([1170.0, 1150.0]));
    let mut typed = rules.clone();
    typed.gaps.bottom = Some(30.0);
    let refused = frame_for(&unit, &typed, &thick);
    assert_eq!(refused, Err(WindowError::GapBelow { needed: 34.0 }));
}

fn bars(layout: BarLayout, width: f64) -> Option<Bars> {
    Some(Bars {
        layout,
        width,
        kind: BarKind::Glued,
    })
}

fn at(upright: &[f64]) -> BarLayout {
    BarLayout::At {
        upright: upright.to_vec(),
        level: Vec::new(),
    }
}

/// In the pane of 1170 × 1155.
const TIGHT: WindowError = WindowError::TightBars {
    width: 872.0,
    height: 857.0,
    least: 50.0,
};

#[test]
fn what_cannot_be_is_refused() {
    let wall = outer_wall(1200.0, 1200.0);
    let rules = Installation::default;
    let unit = Unit::default;
    let with = |change: fn(&mut Installation)| {
        let mut rules = Installation::default();
        change(&mut rules);
        rules
    };
    let of = |change: fn(&mut Unit)| {
        let mut unit = Unit::default();
        change(&mut unit);
        unit
    };
    let place = WindowError::Place {
        least: -55.0,
        most: 155.0,
    };
    let measure = |what, least, most| WindowError::Measure { what, least, most };
    let cases = [
        // The frame would stand 78 before the studs, but the wall ends after 55.
        (unit(), with(|r| r.place = Place::Front), place),
        (
            unit(),
            with(|r| r.gaps.sides = f64::NAN),
            WindowError::NotFinite,
        ),
        (
            unit(),
            with(|r| r.gaps.top = -1.0),
            measure(Measure::Gap, 0.0, 300.0),
        ),
        (
            unit(),
            with(|r| r.outside.sill = Board::Thick(1.0e9)),
            measure(Measure::Board, 0.0, 100.0),
        ),
        (
            unit(),
            with(|r| r.outside.slope = 1.5),
            measure(Measure::Slope, 0.0, 30_f64.to_radians()),
        ),
        (
            unit(),
            with(|r| r.support.length = 0.0),
            measure(Measure::Support, 20.0, 1000.0),
        ),
        (
            of(|u| u.leaves = 0),
            rules(),
            measure(Measure::Leaves, 1.0, 2.0),
        ),
        (
            of(|u| u.width = 1.0e9),
            rules(),
            measure(Measure::Frame, 200.0, 6000.0),
        ),
        (
            of(|u| u.depth = 0.0),
            rules(),
            measure(Measure::Depth, 40.0, 200.0),
        ),
        (
            of(|u| (u.opens, u.width) = (Opens::Slide, 300.0)),
            rules(),
            measure(Measure::SlidingFrame, 600.0, 6000.0),
        ),
        (
            of(|u| u.threshold = Some(500.0)),
            rules(),
            measure(Measure::Threshold, 10.0, 100.0),
        ),
        (
            of(|u| u.bars = bars(BarLayout::Panes([50, 50]), 25.0)),
            rules(),
            measure(Measure::Panes, 1.0, 12.0),
        ),
        (
            of(|u| u.bars = bars(BarLayout::Panes([2, 2]), 2000.0)),
            rules(),
            measure(Measure::BarWidth, 10.0, 100.0),
        ),
        // Eleven bars of 25 leave (872 - 275) / 12 = 49.75 between them.
        (
            of(|u| u.bars = bars(BarLayout::Panes([12, 1]), 25.0)),
            rules(),
            TIGHT,
        ),
        // One beside the pane, and two in one place.
        (of(|u| u.bars = bars(at(&[900.0]), 25.0)), rules(), TIGHT),
        (
            of(|u| u.bars = bars(at(&[300.0, 300.0]), 25.0)),
            rules(),
            TIGHT,
        ),
        (
            of(|u| u.bars = bars(at(&[f64::NAN]), 25.0)),
            rules(),
            WindowError::NotFinite,
        ),
    ];
    for (unit, rules, error) in cases {
        assert_eq!(build(&unit, &rules, &wall), Err(error));
    }

    // A frame is 200 to 6000 wide and high, and the gaps of 15, 15 and 30 come to it.
    let small = WindowError::SmallOpening {
        width: 230.0,
        height: 245.0,
    };
    let large = WindowError::LargeOpening {
        width: 6030.0,
        height: 6045.0,
        frame: 6000.0,
    };
    for (width, height, error) in [
        (229.0, 1200.0, &small),
        (7000.0, 1200.0, &large),
        (1200.0, 6046.0, &large),
    ] {
        let refused = frame_for(&unit(), &rules(), &outer_wall(width, height));
        assert_eq!(refused.as_ref(), Err(error), "{width} × {height}");
    }
    // An ordered frame of 1170 × 1155 with gaps of 300 at the sides and at the top, and 30 below.
    let ordered = of(|u| (u.width, u.height) = (1170.0, 1155.0));
    let loose = WindowError::LooseFrame {
        width: 1770.0,
        height: 1485.0,
        gap: 300.0,
    };
    let refused = gaps_for(&ordered, &rules(), &outer_wall(1771.0, 1200.0));
    assert_eq!(refused, Err(loose));

    let empty = host(&[], 1200.0, 1200.0);
    let refused = build(&unit(), &rules(), &empty);
    assert_eq!(refused, Err(WindowError::Host));
}

/// A frame of 3000 × 2200 and 78 deep. The opening in it is 3000 - 2 × 70 = 2860 wide. Two leaves share it and overlap by a
/// profile of 75: (2860 + 75) / 2 = 1467.5 each, less 4 of play all round. A leaf is (78 - 4) / 2 = 37 deep, the fixed one
/// outside. Over a threshold of 20 the leaves reach from 24 to 2200 - 74 = 2126.
#[test]
fn a_leaf_slides_behind_a_fixed_one() {
    let rules = Installation::default();
    let unit = |hinge| Unit {
        kind: Kind::Door,
        width: 3000.0,
        height: 2200.0,
        opens: Opens::Slide,
        hinge,
        ..Unit::default()
    };
    let frame = [[15.0, 97.0, 0.0], [3015.0, 175.0, 2200.0]];
    // Outside from 138 to 175, inside from 97 to 134. The pane is half as thick as its leaf.
    let (outside, inside) = ([138.0, 175.0], [97.0, 134.0]);
    for (hinge, faces, handle, tail, tip) in [
        // The middle of the left leaf is 15 + 74 + 1459.5 / 2 = 818.75, and a quarter of its width 364.875.
        (Hand::Left, [inside, outside], 89.0 + 37.5, 453.88, 1183.62),
        (
            Hand::Right,
            [outside, inside],
            2941.0 - 37.5,
            2576.12,
            1846.38,
        ),
    ] {
        let host = outer_wall(3030.0, 2215.0);
        let output = build(&unit(hinge), &rules, &host).unwrap();
        let [left, right] = faces;
        expect(
            &output,
            &[
                ("frame", frame[0], frame[1]),
                ("sash1", [89.0, left[0], 24.0], [1548.5, left[1], 2126.0]),
                (
                    "sash2",
                    [1481.5, right[0], 24.0],
                    [2941.0, right[1], 2126.0],
                ),
                (
                    "pane1",
                    [164.0, left[0] + 9.25, 99.0],
                    [1473.5, left[1] - 9.25, 2051.0],
                ),
                (
                    "pane2",
                    [1556.5, right[0] + 9.25, 99.0],
                    [2866.0, right[1] - 9.25, 2051.0],
                ),
            ],
        );
        let member = output.members.iter().find(|m| m.key == "handle").unwrap();
        let (low, high) = span(member);
        assert_eq!((low.x, high.x), (handle - 15.0, handle + 15.0));
        let [arrow] = output.symbols.as_slice() else {
            panic!("{:?}", output.symbols);
        };
        assert!((arrow[0].x - tail).abs() < NEAR, "{arrow:?}");
        assert!((arrow[1].x - tip).abs() < NEAR, "{arrow:?}");
    }
    // Lifted or not, it is the same picture. In a window there is a frame below, and three blocks carry it.
    let window = Unit {
        kind: Kind::Window,
        opens: Opens::LiftSlide,
        ..unit(Hand::Left)
    };
    let output = build(&window, &rules, &outer_wall(3030.0, 2245.0)).unwrap();
    expect(
        &output,
        &[("sash1", [89.0, 97.0, 104.0], [1548.5, 134.0, 2156.0])],
    );
    assert!(keys(&output).contains(&"support3"));
}

/// The pane of a window of 1170 × 1155 is 1170 - 2 × 149 = 872 wide and 857 high and begins at 15 + 149 = 164 and
/// 30 + 149 = 179. With bars of 25 between them 2 × 3 panes are (872 - 25) / 2 = 423.5 and (857 - 50) / 3 = 269. The pane is
/// 28 thick, from 107 to 135 in a casement from 82 to 160.
#[test]
fn bars_leave_equal_panes_or_stand_where_somebody_wants_them() {
    let of = |layout, kind| Unit {
        bars: Some(Bars {
            layout,
            width: 25.0,
            kind,
        }),
        ..Unit::default()
    };
    let wall = outer_wall(1200.0, 1200.0);
    let rules = Installation::default();
    let build = |unit| fitted(unit, &rules, &wall).1;
    let count = |output: &Output, word: &str| {
        let keys = output.members.iter().map(|member| &member.key);
        keys.filter(|key| key.starts_with(word)).count()
    };

    let output = build(of(BarLayout::Panes([2, 3]), BarKind::Dividing));
    let counts = ["bar", "inner-bar", "pane"].map(|word| count(&output, word));
    // One upright bar, and two level ones in two pieces each.
    assert_eq!(counts, [5, 0, 6]);
    expect(
        &output,
        &[
            ("bar1-1", [587.5, 82.0, 179.0], [612.5, 160.0, 1036.0]),
            ("bar1-2", [164.0, 82.0, 448.0], [587.5, 160.0, 473.0]),
            ("bar1-5", [612.5, 82.0, 742.0], [1036.0, 160.0, 767.0]),
            ("pane1-1", [164.0, 107.0, 179.0], [587.5, 135.0, 448.0]),
            ("pane1-6", [612.5, 107.0, 767.0], [1036.0, 135.0, 1036.0]),
        ],
    );

    // Glued ones are on both faces of the one pane.
    let output = build(of(BarLayout::Panes([2, 3]), BarKind::Glued));
    let counts = ["bar", "inner-bar", "pane"].map(|word| count(&output, word));
    assert_eq!(counts, [5, 5, 1]);
    expect(
        &output,
        &[
            ("bar1-1", [587.5, 135.0, 179.0], [612.5, 145.0, 1036.0]),
            ("inner-bar1-1", [587.5, 97.0, 179.0], [612.5, 107.0, 1036.0]),
        ],
    );

    let places = BarLayout::At {
        upright: vec![300.0],
        level: vec![600.0],
    };
    let output = build(of(places, BarKind::Dividing));
    expect(
        &output,
        &[
            ("bar1-1", [451.5, 82.0, 179.0], [476.5, 160.0, 1036.0]),
            ("bar1-2", [164.0, 82.0, 766.5], [451.5, 160.0, 791.5]),
        ],
    );

    // Each leaf has them, and glass that does not open too. There the pane fills the frame.
    let two = Unit {
        leaves: 2,
        ..of(BarLayout::Panes([1, 2]), BarKind::Dividing)
    };
    assert_eq!(count(&build(two), "pane"), 4);
    let fixed = Unit {
        opens: Opens::Fixed,
        ..of(BarLayout::Panes([2, 1]), BarKind::Dividing)
    };
    expect(
        &build(fixed),
        &[("bar1-1", [587.5, 97.0, 100.0], [612.5, 175.0, 1115.0])],
    );
}
