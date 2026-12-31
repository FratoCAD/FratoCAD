//! Roofs in elements, against joints, parts and weights worked out by hand.

// The lints let tests do this; these helpers stand beside them.
#![allow(clippy::indexing_slicing, clippy::panic, clippy::unwrap_used)]

mod houses;
mod timbers;

use frato_geom::{DVec2, DVec3, Frame};
use frato_roof::{
    Around, CollarTies, Connection, Covering, Division, Dormer, DormerKind, ElementJoint, End,
    Framing, FramingRules, Gap, Joint, LaidOn, LayerBatten, LayerPlace, Note, Obstacle, Opening,
    OpeningKind, OwnSection, RidgeTimber, Role, Roof, RoofElement, RoofLayers, RoofPlan, Section,
    Wanted, WayOut, Weights, What, cover, divide, elements, frame_around, free_places, solve,
    way_out,
};
use frato_wall::{ElementLimits, Layer, LayerRole, RaftersAtJoint};
use houses::{eaves, gable, hipped, plan, rad, rectangle};
use timbers::{clashes, gaps, keys, layer_faults, wood};

struct Divided {
    roof: Roof,
    framing: Framing,
    covering: Covering,
    joints: Vec<Joint>,
    elements: Vec<RoofElement>,
    notes: Vec<Note>,
}

fn divided(
    plan: &RoofPlan,
    rules: &FramingRules,
    layers: &RoofLayers,
    around: Around,
    division: &Division,
) -> Divided {
    let roof = solve(plan).unwrap();
    let weights = Weights {
        layers,
        density: &|_| 420.0,
    };
    let found = divide(&roof, plan, rules, &around, division, &weights).unwrap();
    let around = Around {
        joints: Some(&found.joints),
        ..around
    };
    let framing = frame_around(&roof, rules, &around).unwrap();
    let covering = cover(&roof, plan, &framing, rules, layers, &around).unwrap();
    let parts = (&framing, &covering);
    let (elements, more, _) = elements(&roof, parts, Some(&found), division.limits, &weights);
    let notes = found.notes.into_iter().chain(more).collect();
    Divided {
        roof,
        framing,
        covering,
        joints: found.joints,
        elements,
        notes,
    }
}

/// Boards 24, membrane 1, counter battens 30, battens 30. Counter battens are wider than a rafter, so that two at a joint
/// need care, and every second row of battens in one piece has a joint after 2000.
fn tiles() -> RoofLayers {
    let layer = |role, thickness| Layer::new("", thickness, "", role);
    let mut layers = RoofLayers {
        above: vec![
            layer(LayerRole::Boards, 24.0),
            layer(LayerRole::Membrane, 1.0),
            layer(LayerRole::BattensVertical, 30.0),
            layer(LayerRole::BattensHorizontal, 30.0),
        ],
        ..RoofLayers::default()
    };
    layers.battens.counter_width = Some(100.0);
    layers.battens.length = 4000.0;
    layers
}

/// 10 000 by 8000, 30 degrees, overhang 500, verge 400: 10 800 along the eaves, with rafters at 40 and every
/// 10 720 / 14 from there.
fn gable_house() -> RoofPlan {
    let sides = [
        eaves(2500.0, 30.0, 500.0),
        gable(400.0),
        eaves(2500.0, 30.0, 500.0),
        gable(400.0),
    ];
    plan(&rectangle(10_000.0, 8000.0), &sides)
}

fn usual(rafters: RaftersAtJoint) -> Division {
    Division {
        limits: Some(ElementLimits::default()),
        rafters,
        ..Division::default()
    }
}

#[track_caller]
fn all_close(found: &[f64], expected: &[f64], what: &str) {
    let is_close = |(a, b): (&f64, &f64)| (a - b).abs() < 0.01;
    assert!(
        found.len() == expected.len() && found.iter().zip(expected).all(is_close),
        "{what}: {found:.1?} instead of {expected:.1?}"
    );
}

/// The widths and the numbers of rafters of all elements of a side.
fn of_side(all: &Divided, side: usize) -> (Vec<f64>, Vec<usize>) {
    let own = all.elements.iter().filter(|own| own.slope == (side, 0));
    own.map(|own| (own.to - own.from, own.members.len()))
        .unzip()
}

#[test]
fn a_gable_roof_by_hand() {
    let at = |number: f64| 40.0 + number * 10_720.0 / 14.0;
    let (tan, slope) = (rad(30.0).tan(), 4500.0 / rad(30.0).cos());
    let cases = [
        // 10 800 / 2550 makes five. Near 2160, 4320, 6480 and 8640 are these rafters.
        (RaftersAtJoint::Own, [3.0, 6.0, 8.0, 11.0], [4, 4, 3, 4, 4]),
        (
            RaftersAtJoint::Shared,
            [3.0, 6.0, 8.0, 11.0],
            [4, 3, 2, 3, 3],
        ),
        (
            RaftersAtJoint::Between,
            [2.5, 5.5, 8.5, 11.5],
            [3, 3, 3, 3, 3],
        ),
    ];
    for (rafters, joints, counts) in cases {
        let layers = tiles();
        let rules = FramingRules::default();
        let around = Around::default();
        let all = divided(&gable_house(), &rules, &layers, around, &usual(rafters));
        let name = format!("{rafters:?}");
        assert_eq!(all.notes, [], "{name}");
        // The house begins 400 behind the verge.
        let found: Vec<f64> = all.joints.iter().map(|joint| joint.at.x + 400.0).collect();
        let joints = joints.map(at);
        all_close(&found, &joints, &name);
        let mut ends = joints.to_vec();
        ends.insert(0, 0.0);
        ends.push(10_800.0);
        let widths: Vec<f64> = ends.windows(2).map(|pair| pair[1] - pair[0]).collect();
        for side in [0, 2] {
            let (found, rafters) = of_side(&all, side);
            // It looks the same from both sides.
            all_close(&found, &widths, &name);
            assert_eq!(rafters, counts, "{name}");
        }
        let names: Vec<&str> = all.elements.iter().map(|own| own.name.as_str()).collect();
        let names_of_both = ["", "e1", "e2", "e3", "e4", "", "e4", "e3", "e2", "e1"];
        assert_eq!(names, names_of_both, "{name}");

        // Every rafter has its counter batten, in two pieces as none is longer than 4000, and each of the sixteen
        // rows is one batten in every element. On the rafters at the verges there is no room for one so wide.
        let counters: usize = 2 * 2 * counts[1..4].iter().sum::<usize>();
        let of = |index| {
            let battens = all.covering.battens.iter();
            battens.filter(move |own| own.layer == LayerPlace::Above(index))
        };
        let is_inner =
            |own: &&LayerBatten| own.element.is_some_and(|own| !(own % 5).is_multiple_of(4));
        assert_eq!(
            (of(2).filter(is_inner).count(), of(3).count()),
            (counters, 2 * 5 * 16)
        );
        let rows: f64 = of(3).map(|own| own.length).sum();
        all_close(&[rows], &[2.0 * 16.0 * 10_800.0], &name);
        assert!(all.covering.rows.iter().all(|rows| rows.count == 16));
        let boards = all.covering.sheets.iter().map(|own| own.outline.area());
        let boards: f64 = boards.sum();
        assert!((boards - 2.0 * 10_800.0 * slope).abs() < 2.0, "{boards}");

        // The second one. The rafters count as what they are cut from, and the foil of 1 counts too, up to where its upper
        // face meets that of the other side.
        let count = counts[1] as f64;
        let counter = count * (slope + 25.0 * tan) * 100.0 * 30.0;
        let volume = count * (slope + 200.0 * tan) * 80.0 * 200.0
            + widths[1] * (slope * 24.0 + (slope + 25.0 * tan) * 1.0)
            + counter
            + 16.0 * widths[1] * 50.0 * 30.0;
        all_close(&[all.elements[1].weight], &[volume * 420.0e-9], &name);
    }
}

#[test]
fn a_hipped_roof_by_hand() {
    // 11 000 by 9000 with its overhangs, the ridge from 4500 to 6500, rafters every 750 beside it and three
    // gaps in it. No joint lies at its ends or under the point of a hipped end.
    let plan = hipped(&rectangle(10_000.0, 8000.0), 45.0, 500.0);
    let rules = FramingRules::default();
    let layers = tiles();
    let division = usual(RaftersAtJoint::Own);
    let all = divided(&plan, &rules, &layers, Around::default(), &division);
    assert_eq!(all.notes, []);
    let joints = [1500.0, 3750.0, 4500.0 + 2000.0 / 3.0, 7250.0, 9500.0];
    let long = [
        1500.0,
        2250.0,
        joints[2] - 3750.0,
        7250.0 - joints[2],
        2250.0,
        1500.0,
    ];
    let mut back = long;
    back.reverse();
    all_close(&of_side(&all, 0).0, &long, "in front");
    all_close(&of_side(&all, 2).0, &back, "behind");
    let short = [1500.0, 2250.0, 1500.0, 2250.0, 1500.0];
    all_close(&of_side(&all, 1).0, &short, "at the end");
    // Far away, where the numbers are less exact, it is divided alike.
    let far = DVec2::new(123_456.789, -98_765.432_1);
    let mut moved = plan;
    moved.outline.corners.iter_mut().for_each(|own| *own += far);
    let there = divided(&moved, &rules, &layers, Around::default(), &division);
    for (own, other) in all.joints.iter().zip(&there.joints) {
        assert_eq!(own.name, other.name);
        assert!((own.at + far).distance(other.at) < 0.01);
    }
}

fn window(x: f64, y: f64) -> Opening {
    Opening {
        id: 1,
        kind: OpeningKind::Window,
        middle: DVec2::new(x, y),
        width: 780.0,
        length: 1180.0,
        clear: 10.0,
        u_value: None,
    }
}

/// A slope of the gable roof weighs 535 kg in rafters, 566 in boards, 99 in counter battens and 109 in battens: a rafter with
/// its counter batten 42.3, and 0.0625 for each millimetre of the rest. In three elements the best are 5, 4 and 5 gaps
/// wide, and the outer ones weigh 0.0625 x 3868.6 + 6 x 42.3 = 495 kg with the rafter that a joint adds, 474 with half of it.
#[test]
fn a_roof_is_divided_by_all_that_it_weighs() {
    let division = Division {
        limits: Some(ElementLimits {
            widest: 0.0,
            heaviest: 480.0,
            ..ElementLimits::default()
        }),
        ..Division::default()
    };
    let (rules, layers) = (FramingRules::default(), tiles());
    let all = divided(
        &gable_house(),
        &rules,
        &layers,
        Around::default(),
        &division,
    );
    assert_eq!((all.elements.len(), all.notes.as_slice()), (8, &[][..]));
    let most = all.elements.iter().map(|own| own.weight);
    let most = most.fold(0.0, f64::max);
    assert!((400.0..480.0).contains(&most), "{most}");
}

/// 2400 wide at the studs, with 40 on its cheeks. With a ridge its roof reaches 300 over them, and its layers further.
fn dormer(kind: DormerKind, place: DVec2, pitch: f64) -> Dormer {
    Dormer {
        id: 1,
        kind,
        place,
        width: 2400.0,
        front: 1200.0,
        pitch: rad(pitch),
        overhang: 300.0,
        side_overhang: 300.0,
        studs: 120.0,
        lining: 20.0,
        cladding: 40.0,
        rafter: OwnSection::default(),
        double_trimmers: false,
        layers: 85.0,
        strip: 0.0,
        lined: false,
    }
}

/// Where a joint in the middle of one rafter has room beside a window and a dormer, from the verge. The window hangs in the
/// rafter at 3868.6. The dormer is 2400 wide around 6400 and has 40 of cladding on its cheeks, or a roof with a ridge that
/// reaches 300 over them and ends square to 30 degrees, with 85 of layers.
#[test]
fn no_joint_goes_through_what_is_beside_an_opening() {
    let roof = solve(&gable_house()).unwrap();
    let rules = FramingRules::default();
    let rafter = 40.0 + 5.0 * 10_720.0 / 14.0;
    let cheek = 6400.0 + 1200.0;
    let cases = [
        (DormerKind::Shed, 5.0, rafter + 40.0, "window"),
        (DormerKind::Shed, 5.0, cheek + 40.0, "shed dormer"),
        (
            DormerKind::Gable,
            30.0,
            cheek + 300.0 + 42.5,
            "gabled dormer",
        ),
        (DormerKind::Hip, 30.0, cheek + 300.0 + 42.5, "hipped dormer"),
    ];
    for (kind, pitch, beside, name) in cases {
        let place = DVec2::new(6000.0, 500.0);
        let dormers = [dormer(kind, place, pitch)];
        let openings = [window(3000.0, 6500.0)];
        let around = timbers::around(&openings, &dormers);
        for (more, is_free) in [(35.0, false), (45.0, true)] {
            let place = beside + more - 400.0;
            let kind = Wanted {
                side: 0,
                rafters: RaftersAtJoint::Shared,
                both: true,
            };
            let free = free_places(&roof, &rules, &around, kind, Some(place));
            assert_eq!(
                !free.unwrap().is_empty(),
                is_free,
                "{more} beside the {name}"
            );
        }
    }
}

/// 20 800 along the eaves, with rafters at 40 and every *d* = 20 720 / 26 from there. The dormer around 10 400 takes 8560 to
/// 12 240. No rafter of the grid is right beside it, so the joints are 80 further out, at 8480 and 12 320. The 3840 between
/// them stay too wide, on this side only.
///
/// The other side has eight joints near every 2311.1, at the rafters 3, 6, 9, 12, 14, 17, 20 and 23. The one with the
/// dormer takes over all of them that it has room for. As full as they may be, all gaps there are three wide, and the last
/// two elements share the rest. Beside the dormer there would be 6, 8 and 18, 21, 24 by itself, and 9 does as well as 8.
///
/// Where the limit is hardly wider than a gap, every one of the 76 gaps in 60 800 is an element.
#[test]
fn what_stays_too_wide_does_not_spoil_the_rest() {
    let roof = |length: f64, width: f64, pitch: f64| {
        let side = || eaves(2500.0, pitch, 500.0);
        let sides = [side(), gable(400.0), side(), gable(400.0)];
        plan(&rectangle(length, width), &sides)
    };
    let wide = Dormer {
        width: 3600.0,
        ..dormer(DormerKind::Shed, DVec2::new(10_000.0, 900.0), 15.0)
    };
    let rafter = |number: u32, gap: f64| 40.0 + f64::from(number) * gap;
    let few = |numbers: &[u32]| -> Vec<f64> {
        let own = numbers.iter();
        own.map(|number| rafter(*number, 20_720.0 / 26.0)).collect()
    };
    let beside = |before: &[u32], after: &[u32]| [few(before), vec![8480.0, 12_320.0], few(after)];
    let many: Vec<f64> = (1..76).map(|own| rafter(own, 60_720.0 / 76.0)).collect();
    let long = || roof(20_000.0, 9000.0, 42.0);
    let cases = [
        (
            "even",
            long(),
            Some(wide),
            2550.0,
            [
                beside(&[3, 6, 9], &[17, 20, 23]).concat(),
                few(&[3, 6, 9, 12, 14, 17, 20, 23]),
            ],
        ),
        (
            "full",
            long(),
            Some(wide),
            2550.0,
            [
                beside(&[3, 6, 9], &[18, 21, 24]).concat(),
                few(&[3, 6, 9, 12, 15, 18, 21, 24]),
            ],
        ),
        (
            "many",
            roof(60_000.0, 8000.0, 30.0),
            None,
            1000.0,
            [many.clone(), many],
        ),
    ];
    for (name, plan, dormer, widest, [front, back]) in cases {
        let limits = ElementLimits {
            widest,
            is_full: name == "full",
            ..ElementLimits::default()
        };
        let division = Division {
            limits: Some(limits),
            ..Division::default()
        };
        let dormers: Vec<Dormer> = dormer.into_iter().collect();
        let around = timbers::around(&[], &dormers);
        let (rules, layers) = (FramingRules::default(), RoofLayers::default());
        let all = divided(&plan, &rules, &layers, around, &division);
        all_close(&joints_on(&all, 0), &front, name);
        all_close(&joints_on(&all, 2), &back, name);
        let large = all.notes.iter().map(|note| match note {
            Note::ElementTooLarge { width, in_way, .. } => (width.round(), in_way.clone()),
            other => panic!("{name}: {other:?}"),
        });
        let dormer = Obstacle::Gap {
            gap: Gap::Dormer(1),
            side: 0,
        };
        let expected = dormers.iter().map(|_| (3840.0, vec![dormer]));
        assert_eq!(
            large.collect::<Vec<_>>(),
            expected.collect::<Vec<_>>(),
            "{name}"
        );
    }
}

/// The joints on a side of a gable roof with a verge of 400, from there.
fn joints_on(all: &Divided, side: usize) -> Vec<f64> {
    let own = all.joints.iter();
    let own = own.filter(|joint| !joint.alone || joint.side == side);
    let mut own: Vec<f64> = own.map(|joint| joint.at.x + 400.0).collect();
    own.sort_by(f64::total_cmp);
    own
}

/// The gable roof with a window behind from 3000 to 3800. It cuts the rafter 4 at 3102.9 and hangs in 3 and 5, at 2337.1 and
/// 3868.6. In front the joints lay at 3, 6, 8 and 11 without a window. Behind none has room between 2297.1 and 3908.6, the
/// outer faces of these two, so the first one lies there, and the rafter 3 is the last one of its element. In front that is
/// as good, so all stay opposite each other and every rafter in its pair: 15 - 4 + 8 of them. With second rafters the
/// one at 3 stands inside and the one at 5 outside, up to 3988.6. Then a joint has room at 4068.6, which is nearer to 4320 than
/// the rafter 6, and as that stays there is one pair more.
///
/// A window in front from 4300 to 5100 cuts 6 at 4634.3 and hangs in 5 and 7, at 5400. With elements of 2000 it needs a joint
/// between 3440 and 3908.6 and the other one behind 3908.6. So each side has its own, but where the rafters stand in pairs
/// nothing has room between 2297.1 and 5440 on both.
///
/// Both windows in front take the same. The least that helps is to move the second one by 380 to the right, over 4674.3, so
/// that it hangs in 6 and 8 and a joint has room at 3908.6. The first one would have to go 740 to the left. If one is as
/// wide as both, only a wider limit helps.
#[test]
fn a_window_is_in_the_way_on_its_own_side_only() {
    let layers = tiles();
    let rafter = |number: f64| 40.0 + number * 10_720.0 / 14.0;
    let purlin = FramingRules::default();
    let none = FramingRules {
        ridge: RidgeTimber::None,
        ..FramingRules::default()
    };
    let ties = FramingRules {
        collar_ties: Some(CollarTies {
            section: Section {
                width: 80.0,
                height: 160.0,
            },
            height: frato_roof::TieHeight::Fixed(3800.0),
            layout: frato_roof::TieLayout::Legacy {},
        }),
        ..FramingRules::default()
    };
    let division = Division {
        limits: Some(ElementLimits::default()),
        ..Division::default()
    };
    let gap = |id: u32, side: usize| Obstacle::Gap {
        gap: Gap::Opening(id),
        side,
    };
    let second = |y: f64| Opening {
        id: 2,
        ..window(4300.0, y)
    };
    let limits = |widest: f64| ElementLimits {
        widest,
        heaviest: 0.0,
        ..ElementLimits::default()
    };
    let pairs = |all: &Framing| {
        let own = all.connections.iter();
        own.filter(|own| matches!(own, Connection::RidgePair { .. }))
            .count()
    };
    let double = FramingRules {
        double_trimmers: true,
        ..FramingRules::default()
    };
    let cases = [
        ("purlin", &purlin, rafter(6.0), 19),
        ("none", &none, rafter(6.0), 19),
        ("ties", &ties, rafter(6.0), 19),
        ("double", &double, rafter(5.0) + 200.0, 20),
    ];
    for (name, rules, second_joint, count) in cases {
        let joints = [rafter(3.0) - 40.0, second_joint, rafter(8.0), rafter(11.0)];
        let openings = [window(3000.0, 6500.0), second(1500.0)];
        let around = timbers::around(&openings[..1], &[]);
        let all = divided(&gable_house(), rules, &layers, around, &division);
        assert_eq!(all.notes, [], "{name}");
        for side in [0, 2] {
            all_close(&joints_on(&all, side), &joints, name);
        }
        assert_eq!(pairs(&all.framing), count, "{name}");
        let wood = wood(&all.framing, name);
        assert_eq!(clashes(&all.roof, &all.framing, &wood), [""; 0], "{name}");

        if name == "double" {
            continue;
        }
        let around = timbers::around(&openings, &[]);
        let narrow = Division {
            limits: Some(limits(2000.0)),
            ..Division::default()
        };
        let all = divided(&gable_house(), rules, &layers, around, &narrow);
        let large = all.notes.iter().map(|note| match note {
            Note::ElementTooLarge {
                width,
                in_way,
                is_tied: true,
                ..
            } => (width.round(), in_way.clone()),
            other => panic!("{name}: {other:?}"),
        });
        let large: Vec<_> = large.collect();
        let both = (3143.0, vec![gap(1, 2), gap(2, 0)]);
        if name == "purlin" {
            assert_eq!(large, []);
        } else {
            assert_eq!(large, [both.clone(), both], "{name}");
        }
    }

    let two = vec![window(3000.0, 1500.0), second(1500.0)];
    let one = vec![Opening {
        width: 2080.0,
        ..window(3650.0, 1500.0)
    }];
    let moved = WayOut::Move {
        opening: 2,
        side: 0,
        by: 380.0,
        joint: rafter(5.0) + 40.0 - 400.0,
    };
    let wider = WayOut::Limits {
        widest: Some(3150.0),
        heaviest: None,
    };
    for (openings, expected) in [(two, moved), (one, wider)] {
        let around = timbers::around(&openings, &[]);
        let division = Division {
            limits: Some(limits(2000.0)),
            ..Division::default()
        };
        let all = divided(&gable_house(), &purlin, &layers, around, &division);
        let [
            Note::ElementTooLarge {
                element, in_way, ..
            },
        ] = all.notes.as_slice()
        else {
            panic!("{:?}", all.notes);
        };
        assert_eq!(in_way.len(), openings.len());
        let own = &all.elements[element.unwrap()];
        all_close(
            &[own.from + 400.0, own.to + 400.0],
            &[rafter(3.0) - 40.0, rafter(7.0) + 40.0],
            "too large",
        );
        let weights = Weights {
            layers: &layers,
            density: &|_| 420.0,
        };
        let plan = gable_house();
        let way = way_out(
            (&all.roof, &plan),
            &purlin,
            &around,
            (&division, limits(2000.0)),
            &weights,
            own,
        );
        assert_eq!(format!("{:.1?}", way.unwrap()), format!("{expected:.1?}"));
    }
}

/// The rafter under the right cheek of a dormer stands at 7637.1, 60 before the rafter 10, which gives way. In a roof of
/// pairs the next one stays at 8462.9, and as 825.7 is more than 800 the one that gave way comes back in the middle, at
/// 8050. So the middle between the rafters 10 and 11, 8080, is no place for a joint between two, and 8260 is.
#[test]
fn a_rafter_that_moved_aside_is_in_the_way_where_it_stands() {
    let rules = FramingRules {
        ridge: RidgeTimber::None,
        ..FramingRules::default()
    };
    let place = 7637.1 - 1120.0 - 400.0;
    let dormers = [dormer(DormerKind::Shed, DVec2::new(place, 500.0), 5.0)];
    let around = timbers::around(&[], &dormers);
    let roof = solve(&gable_house()).unwrap();
    let wanted = Wanted {
        side: 0,
        rafters: RaftersAtJoint::Between,
        both: false,
    };
    for (at, is_free) in [(8080.0, false), (8260.0, true)] {
        let free = free_places(&roof, &rules, &around, wanted, Some(at - 400.0)).unwrap();
        assert_eq!(!free.is_empty(), is_free, "{at}");
    }
}

/// Joints that somebody put on the gable roof, measured from the verge.
#[test]
fn joints_by_hand() {
    let rules = FramingRules::default();
    let layers = RoofLayers::default();
    let rafter = |number: f64| 40.0 + number * 10_720.0 / 14.0;
    let cases = [
        // Beside a rafter there is room, and all stay. One that is in the way goes.
        ("beside", RaftersAtJoint::Own, 3400.0, vec![], 3400.0, 17),
        (
            "near",
            RaftersAtJoint::Own,
            rafter(4.0) + 60.0,
            vec![],
            rafter(4.0) + 60.0,
            16,
        ),
        (
            "shared",
            RaftersAtJoint::Shared,
            rafter(4.0),
            vec![],
            rafter(4.0),
            15,
        ),
        // None may lie in a rafter if that is to stay. The middle of the next gap is nearer than that of the last.
        (
            "between",
            RaftersAtJoint::Between,
            rafter(4.0) + 10.0,
            vec![],
            rafter(4.5),
            15,
        ),
        // The window is in the other slope. From 3000 to 3800 it cuts the fourth rafter and hangs in the third
        // and the fifth. The joint stays, and lies on its side only, but not where the rafters stand in pairs.
        (
            "window",
            RaftersAtJoint::Own,
            3400.0,
            vec![window(3000.0, 6500.0)],
            3400.0,
            17,
        ),
        (
            "window and pairs",
            RaftersAtJoint::Own,
            3400.0,
            vec![window(3000.0, 6500.0)],
            rafter(6.0),
            16,
        ),
        // No element is that narrow.
        ("verge", RaftersAtJoint::Own, 250.0, vec![], rafter(1.0), 16),
        ("alone", RaftersAtJoint::Own, 3400.0, vec![], 3400.0, 17),
    ];
    for (name, kind, wanted, openings, expected, rafters) in cases {
        let around = Around {
            openings: &openings,
            ..Around::default()
        };
        let division = Division {
            // The roof itself has another way.
            rafters: if kind == RaftersAtJoint::Own {
                RaftersAtJoint::Shared
            } else {
                RaftersAtJoint::Own
            },
            joints: vec![ElementJoint {
                id: 7,
                side: 0,
                at: DVec2::new(wanted - 400.0, 0.0),
                rafters: Some(kind),
                alone: name == "alone",
            }],
            ..Division::default()
        };
        let rules = FramingRules {
            ridge: if name == "window and pairs" {
                RidgeTimber::None
            } else {
                rules.ridge
            },
            ..rules.clone()
        };
        let all = divided(&gable_house(), &rules, &layers, around, &division);
        all_close(&[all.joints[0].at.x + 400.0], &[expected], name);
        let laid = all.framing.members.iter();
        let laid = laid.filter(|own| own.surface == 0 && matches!(own.key.what, What::Rafter(_)));
        assert_eq!(laid.count(), rafters, "{name}");
        if name == "alone" {
            // The other side keeps its fifteen.
            let own = all.framing.members.iter();
            assert_eq!(
                own.filter(|own| own.surface == 1 && own.role == Role::Rafter)
                    .count(),
                15
            );
        }
        let is_there = (expected - wanted).abs() < 0.01;
        let moved = Note::JointMoved {
            joint: 7,
            side: 0,
            from: wanted - 400.0,
            to: Some(expected - 400.0),
        };
        let on_one_side = Note::JointOnOneSide {
            joint: 7,
            side: 0,
            in_way: vec![Obstacle::Gap {
                gap: Gap::Opening(1),
                side: 2,
            }],
        };
        let count = if ["window", "alone"].contains(&name) {
            3
        } else {
            4
        };
        match all.notes.as_slice() {
            [] => assert!(is_there && name != "window", "{name}"),
            [note] if name == "window" => assert_eq!(*note, on_one_side),
            [note] => assert_eq!(format!("{note}"), format!("{moved}"), "{name}"),
            more => panic!("{name}: {more:?}"),
        }
        assert_eq!(all.elements.len(), count, "{name}");
    }
}

/// What no joint can help against is said: a chimney in every field leaves no room for one, and nothing makes a
/// slope shorter.
#[test]
fn elements_that_stay_too_large_are_named() {
    let division = Division {
        limits: Some(ElementLimits {
            widest: 2000.0,
            longest: 5000.0,
            heaviest: 100.0,
            is_full: false,
        }),
        ..Division::default()
    };
    let rules = FramingRules::default();
    let layers = tiles();
    // It takes the rafters from the third to the twelfth.
    let wide = Opening {
        width: 6000.0,
        ..window(5000.0, 1500.0)
    };
    let around = Around {
        openings: &[wide],
        ..Around::default()
    };
    let all = divided(&gable_house(), &rules, &layers, around, &division);
    let is_large = |own: &RoofElement| own.weight > 102.0 || own.to - own.from > 2000.0;
    let expected: Vec<usize> = (0..all.elements.len())
        .filter(|index| is_large(&all.elements[*index]))
        .collect();
    let large = all.notes.iter().filter_map(|note| match note {
        Note::ElementTooLarge { element, .. } => *element,
        _ => None,
    });
    assert_eq!(large.collect::<Vec<_>>(), expected);
    let widest = all.elements.iter().map(|own| own.to - own.from);
    assert!(widest.fold(0.0, f64::max) > 6000.0);
    let long = all.notes.iter().filter_map(|note| match note {
        Note::SlopeTooLong { side, length, .. } => Some((*side, length.round())),
        _ => None,
    });
    assert_eq!(long.collect::<Vec<_>>(), [(0, 5196.0), (2, 5196.0)]);
}

/// Boards, a membrane, battens both ways and a sheet above, two layers of insulation, battens and a sheet below.
fn many_layers() -> RoofLayers {
    let layer = |role, thickness| Layer::new("", thickness, "", role);
    let mut layers = tiles();
    layers.above.push(layer(LayerRole::Panel, 20.0));
    layers.between = vec![layer(LayerRole::Membrane, 160.0)];
    layers.below = vec![
        layer(LayerRole::Panel, 15.0),
        layer(LayerRole::BattensVertical, 40.0),
        layer(LayerRole::BattensHorizontal, 30.0),
        layer(LayerRole::Panel, 12.5),
    ];
    // Few boards, as each one is compared with all that is around it.
    layers.boards.width = 1000.0;
    layers.inside = vec![150.0; 100];
    layers
}

/// From where to where something reaches along the eaves of a side, from its left end.
fn reach(roof: &Roof, plan: &RoofPlan, side: usize, points: &[DVec3]) -> (f64, f64) {
    let own = roof
        .surfaces
        .iter()
        .find(|own| own.sides[0] == side)
        .unwrap();
    let eaves = -own.uphill.perp();
    let rings = std::iter::once(&plan.outline).chain(&plan.courtyards);
    let corners: Vec<[DVec2; 2]> = rings
        .flat_map(|ring| {
            let nexts = ring.corners.iter().cycle().skip(1);
            ring.corners.iter().zip(nexts).map(|(a, b)| [*a, *b])
        })
        .collect();
    let [a, b] = corners[side].map(|corner| eaves.dot(corner));
    let along = points
        .iter()
        .map(|point| eaves.dot(point.truncate()) - a.min(b));
    along.fold((f64::MAX, f64::MIN), |(low, high), at| {
        (low.min(at), high.max(at))
    })
}

fn around_a_block(frame: Frame, size: DVec3) -> Vec<DVec3> {
    let corner = |k: u8| {
        let far = DVec3::new(f64::from(k & 1), f64::from(k >> 1 & 1), f64::from(k >> 2));
        frame.point_to_world(far * size)
    };
    (0..8).map(corner).collect()
}

/// Every part is in one element and ends at its joints, nothing is in the same place twice, and together they
/// cover what the roof in one piece does.
#[test]
fn elements_fit_together() {
    let no = || (Vec::<Opening>::new(), Vec::<Dormer>::new());
    // Every other one of the odd houses: their timbers are checked in `framing.rs`, all of them.
    let odd = houses::odd().into_iter().step_by(2);
    let houses = houses::framed().into_iter().chain(odd);
    let mut cases: Vec<_> = houses
        .map(|(name, plan, rules)| (name, plan, rules, no()))
        .collect();
    let steep = {
        let side = || eaves(2500.0, 45.0, 500.0);
        plan(
            &rectangle(10_000.0, 8000.0),
            &[side(), gable(300.0), side(), gable(300.0)],
        )
    };
    let shed = Dormer {
        double_trimmers: true,
        ..dormer(DormerKind::Shed, DVec2::new(6500.0, 1000.0), 15.0)
    };
    let double = FramingRules {
        double_headers: true,
        double_trimmers: true,
        ..FramingRules::default()
    };
    let window = || window(2700.0, 6300.0);
    let mut more = |name, rules, dormer| {
        let beside = (vec![window()], vec![dormer]);
        cases.push((name, steep.clone(), rules, beside));
    };
    more("window and dormer", FramingRules::default(), shed);
    more("all double", double, shed);
    for (name, kind) in [("gabled", DormerKind::Gable), ("hipped", DormerKind::Hip)] {
        let own = dormer(kind, DVec2::new(6500.0, 1000.0), 45.0);
        more(name, FramingRules::default(), own);
        more(name, FramingRules::default(), own);
    }
    let kinds = [
        RaftersAtJoint::Own,
        RaftersAtJoint::Shared,
        RaftersAtJoint::Between,
    ];
    let check = |index: usize| {
        let (name, plan, rules, (openings, dormers)) = &cases[index];
        let kind = kinds[index % 3];
        let name = format!("{name}, {kind:?}");
        let division = Division {
            limits: Some(ElementLimits {
                widest: 2000.0,
                heaviest: 0.0,
                is_full: index.is_multiple_of(2),
                ..ElementLimits::default()
            }),
            rafters: kind,
            ..Division::default()
        };
        let layers = many_layers();
        let around = timbers::around(openings, dormers);
        let all = divided(plan, rules, &layers, around, &division);
        let (roof, framing, covering) = (&all.roof, &all.framing, &all.covering);
        let mut faults = Vec::new();
        if keys(framing).len() != framing.members.len() {
            faults.push("two timbers have one key".to_owned());
        }

        // The timbers.
        let mut owners = vec![0; framing.members.len()];
        for own in all.elements.iter().filter(|own| own.members.is_empty()) {
            faults.push(format!("no timbers in {own:?}"));
        }
        let elements = all.elements.iter();
        elements
            .flat_map(|own| &own.members)
            .for_each(|index| owners[*index] += 1);
        for (member, owners) in framing.members.iter().zip(&owners) {
            let is_before = matches!(
                member.role,
                Role::WallPlate
                    | Role::MiddlePurlin
                    | Role::RidgePurlin
                    | Role::RidgeBoard
                    | Role::HipRafter
                    | Role::RidgeHipRafter
                    | Role::ValleyRafter
                    | Role::CollarTie
                    | Role::ValleyBoard
                    | Role::DormerRafter
            );
            let is_before = is_before || member.key.dormer.is_some();
            if *owners != u32::from(!is_before) && !all.elements.is_empty() {
                faults.push(format!("{owners} elements have a {:?}", member.role));
            }
        }

        // What crosses a joint: a rafter in its middle and what lies on that, or nothing.
        let mut parts: Vec<(usize, Vec<DVec3>, f64)> = Vec::new();
        for (index, own) in all.elements.iter().enumerate() {
            for member in own.members.iter().map(|index| &framing.members[*index]) {
                let size = DVec3::new(member.length, member.section.width, member.section.height);
                let points = around_a_block(member.frame, size);
                parts.push((index, points, member.section.width / 2.0));
            }
        }
        let is_on_slope = |on: LaidOn| matches!(on, LaidOn::Side(_)) && !all.elements.is_empty();
        for sheet in covering.sheets.iter().filter(|own| is_on_slope(own.on)) {
            let points = sheet.outline.outer().iter();
            let points = points.map(|at| sheet.frame.point_to_world(at.extend(0.0)));
            match sheet.element {
                Some(index) => parts.push((index, points.collect(), 0.0)),
                None => faults.push(format!("{} is in no element", sheet.key)),
            }
        }
        for filling in covering.fillings.iter().filter(|own| is_on_slope(own.on)) {
            let points = filling.outlines.iter().flat_map(|own| own.outer());
            let points = points.map(|at| filling.frame.point_to_world(at.extend(0.0)));
            match filling.element {
                Some(index) => parts.push((index, points.collect(), 0.0)),
                // A sliver of a slope without a rafter has no element.
                None if all
                    .elements
                    .iter()
                    .all(|e| Some(e.slope) != filling.on.slope()) => {}
                None => faults.push(format!("{:?} is in no element", filling.layer)),
            }
        }
        for batten in covering.battens.iter().filter(|own| is_on_slope(own.on)) {
            // Its corners after the cuts at both ends: along a hip these are slanting ones at a joint.
            let (width, height) = (batten.section.width, batten.section.height);
            let edges = [(0.0, 0.0), (width, 0.0), (width, height), (0.0, height)];
            let points = edges.into_iter().flat_map(|(y, z)| {
                let (from, x) = (
                    batten.frame.point_to_world(DVec3::new(0.0, y, z)),
                    batten.frame.x(),
                );
                let ends =
                    batten
                        .cuts
                        .iter()
                        .fold([0.0, batten.length], |[low, high], (end, cut)| {
                            let at = -cut.signed_distance(from) / cut.normal().dot(x);
                            match end {
                                End::Start => [at.max(low), high],
                                End::End => [low, at.min(high)],
                            }
                        });
                // Nothing is left of an edge that lies beyond a cut as a whole.
                let ends = Some(ends).filter(|[low, high]| low < high);
                ends.into_iter().flatten().map(move |at| from + x * at)
            });
            let points = points.collect();
            let is_up = batten.frame.x().z.abs() > 1e-6;
            match batten.element {
                Some(index) => parts.push((index, points, if is_up { 50.0 } else { 0.0 })),
                None => faults.push(format!("{} is in no element", batten.key)),
            }
        }
        for (index, points, over) in &parts {
            let own = &all.elements[*index];
            let over = if kind == RaftersAtJoint::Shared {
                *over
            } else {
                0.0
            };
            let (low, high) = reach(roof, plan, own.slope.0, points);
            // Two parts of the slope may lie between the same joints.
            let mut nexts = all.elements.iter().skip(index + 1);
            let next = nexts.find(|next| next.slope != own.slope || next.joint != own.joint);
            let next = next.filter(|next| next.slope == own.slope);
            let is_over = next.is_some_and(|next| high > next.from + over + 0.1);
            if is_over || own.joint.is_some() && low < own.from - 0.1 {
                faults.push(format!("{low:.1} to {high:.1} in {own:?}"));
            }
        }

        // The same as in one piece, but for the smallest corners below the rafters.
        let whole = Around {
            joints: None,
            ..around
        };
        let plain = frame_around(roof, rules, &whole).unwrap();
        let plain = cover(roof, plan, &plain, rules, &layers, &whole).unwrap();
        for (own, before) in covering.sums.iter().zip(&plain.sums) {
            let is_same = own.on == before.on && own.layer == before.layer;
            // A room of less than 0.1 square metres gets nothing, and a joint may leave some such.
            let own_elements = all.elements.iter();
            let own_elements = own_elements.filter(|e| Some(e.slope) == own.on.slope());
            let less = match own.layer {
                LayerPlace::Below(_) => 0.2e6 * own_elements.count() as f64,
                _ => 0.0,
            };
            if !is_same || (own.area - before.area).abs() > less + 100.0 {
                faults.push(format!("{own:?} instead of {before:?}"));
            }
            let filled = |all: &Covering| -> f64 {
                let fillings = all.fillings.iter();
                let fillings = fillings.filter(|one| (one.on, one.layer) == (own.on, own.layer));
                let outlines = fillings.flat_map(|one| &one.outlines);
                outlines.map(|one| one.area()).sum()
            };
            let (here, there) = (filled(covering), filled(&plain));
            let is_room = matches!(own.layer, LayerPlace::Between(_));
            if (here - there).abs() > 100.0 || is_room && here < own.area - 100.0 {
                faults.push(format!("{here} instead of {there} is filled of {own:?}"));
            }
        }

        // Joints between two rafters leave all timbers as they were.
        let wood = if kind == RaftersAtJoint::Between {
            Vec::new()
        } else {
            wood(framing, &name)
        };
        if !wood.is_empty() {
            faults.extend(clashes(roof, framing, &wood));
            let is_told = |note: &Note| matches!(note, Note::InnerCorner { .. });
            if openings.is_empty() && dormers.is_empty() && !framing.notes.iter().any(is_told) {
                faults.extend(gaps(roof, framing, &wood));
            }
        }
        // The boards and the sheets next to the rafters.
        let is_next = |layer| [LayerPlace::Above(0), LayerPlace::Below(0)].contains(&layer);
        let mut sheets = covering.clone();
        sheets.sums.retain(|sum| is_next(sum.layer));
        sheets.sheets.retain(|sheet| is_next(sheet.layer));
        faults.extend(layer_faults(&[(&sheets, framing, &wood)]));
        let faults = faults.into_iter().take(10);
        faults
            .map(|fault| format!("{name}: {fault}"))
            .collect::<Vec<_>>()
    };
    // The large ones take some seconds each.
    let faults = std::thread::scope(|scope| {
        let check = &check;
        let count = cases.len();
        let several = |first: usize| {
            scope.spawn(move || {
                let own = (first..count).step_by(4);
                own.flat_map(check).collect::<Vec<_>>()
            })
        };
        let all: Vec<_> = (0..4).map(several).collect();
        let all = all.into_iter().map(|one| one.join().unwrap());
        all.flatten().collect::<Vec<_>>()
    });
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}
