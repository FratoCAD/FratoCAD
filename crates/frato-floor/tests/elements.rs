//! Floors that are taken apart into elements, against values derived by hand. The joists are 80 x 240 at
//! 625 mm and run along Y, so X counts across them; on them lie sheets of 22 mm. Timber weighs 420 kg a
//! cubic metre and sheets 600: a metre of joist 8.064 kg, a square metre of sheets 13.2 kg.

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use frato_floor::{
    AtJoint, Battens, Blocking, Division, ElementJoint, Floor, FloorError, FloorOutput, Girder,
    GirderPlace, JoistRules, Measure, Member, Note, Opening, OpeningKind, Role, Section,
    SheetRules, Support, build_with,
};
use frato_geom::{DVec2, DVec3};
use frato_wall::{ElementLimits, Layer, LayerRole};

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
        division: limited(ElementLimits::default()),
    }
}

fn rectangle(width: f64, length: f64) -> Floor {
    floor(&[(0.0, 0.0), (width, 0.0), (width, length), (0.0, length)])
}

fn limited(limits: ElementLimits) -> Division {
    Division {
        limits: Some(limits),
        ..Division::default()
    }
}

/// Joints that somebody put at these places, with the numbers 1, 2 ...
fn by_hand(places: &[f64]) -> Division {
    let joints = (1..).zip(places);
    let joint = |(id, x): (u32, &f64)| ElementJoint {
        id,
        at: DVec2::new(*x, 700.0),
    };
    Division {
        joints: joints.map(joint).collect(),
        ..Division::default()
    }
}

/// A wall across the joists, with studs of 100.
fn wall(id: u32, y: f64, to: f64) -> Support {
    Support {
        id,
        from: DVec2::new(0.0, y),
        to: DVec2::new(to, y),
        width: 100.0,
        left: 65.0,
        right: 65.0,
        on_top: false,
    }
}

fn girder(y: f64, x: [f64; 2]) -> Girder {
    Girder {
        id: 1,
        from: DVec2::new(x[0], y),
        to: DVec2::new(x[1], y),
        section: Section {
            width: 160.0,
            height: 240.0,
        },
        place: GirderPlace::Flush,
        posts: None,
    }
}

/// Stairs from 2600 to 3600: with their trimmers they take 2520 to 3680.
fn stairs() -> Opening {
    Opening {
        id: 1,
        kind: OpeningKind::Stairs,
        middle: DVec2::new(3100.0, 2500.0),
        along: DVec2::Y,
        length: 3000.0,
        width: 1000.0,
        clear: 0.0,
    }
}

fn worked_out(floor: &Floor) -> FloorOutput {
    build_with(floor, &|layer| layer.map_or(420.0, |_| 600.0)).unwrap()
}

/// From where to where a timber lies in plan.
fn place(member: &Member) -> ([f64; 2], [f64; 2]) {
    let corners = [(0.0, 0.0), (member.length, member.section.width)];
    let [a, b] = corners.map(|(x, y)| member.frame.point_to_world(DVec3::new(x, y, 0.0)));
    ([a.x.min(b.x), a.x.max(b.x)], [a.y.min(b.y), a.y.max(b.y)])
}

fn names(output: &FloorOutput) -> Vec<&str> {
    output
        .elements
        .iter()
        .map(|own| own.name.as_str())
        .collect()
}

/// Every part lies in its element, no further out than `lap` at the end, there is a joist at both sides of each
/// element (`half` of one if they share it), the sheets cover the floor once, and the weights are those of the parts.
fn assert_sound(name: &str, floor: &Floor, output: &FloorOutput) {
    let half = match floor.division.joists {
        AtJoint::Own => 0.0,
        AtJoint::Shared => 40.0,
    };
    let lap = floor.division.sheet_lap;
    let mut weights = vec![0.0; output.elements.len()];
    let mut joists = vec![[f64::MAX, f64::MIN]; output.elements.len()];
    for member in &output.members {
        let Some(element) = member.element else {
            assert!(matches!(member.role, Role::Girder | Role::Post), "{name}");
            continue;
        };
        let (x, y) = place(member);
        let own = &output.elements[element];
        let is_inside = x[0] > own.from - half - 0.1
            && x[1] < own.to + half.max(if member.layer.is_some() { lap } else { 0.0 }) + 0.1
            && y[0] > own.low - 0.1
            && y[1] < own.high + 0.1;
        assert!(
            is_inside,
            "{name}: {} at {x:?} {y:?} in {own:?}",
            member.key
        );
        let density = member.layer.map_or(420.0e-9, |_| 600.0e-9);
        weights[element] += member.volume() * density;
        if matches!(member.role, Role::Joist | Role::Edge | Role::Trimmer) {
            let reach = &mut joists[element];
            *reach = [reach[0].min(x[0]), reach[1].max(x[1])];
        }
    }
    let mut area = 0.0;
    for panel in &output.panels {
        let own = panel.outline.area();
        weights[panel.element.unwrap()] += own * panel.thickness * 600.0e-9;
        area += if panel.layer.is_below { 0.0 } else { own };
    }
    assert!((area - output.area).abs() < 1.0, "{name}: {area}");
    for ((own, weight), joists) in output.elements.iter().zip(weights).zip(joists) {
        assert!(
            (own.weight - weight).abs() < 0.01,
            "{name}: {own:?} {weight}"
        );
        let is_carried =
            joists[0] < own.from + 625.0 * half / 40.0 + 0.1 && joists[1] > own.to - 0.1;
        assert!(is_carried, "{name}: {own:?} has joists at {joists:?}");
    }
}

/// `at` are the joints.
struct Case {
    name: &'static str,
    floor: Floor,
    at: Vec<f64>,
    notes: Vec<Note>,
}

#[test]
fn joints_lie_on_joists_and_keep_to_the_limits() {
    let all = ElementLimits::default();
    let any = ElementLimits {
        widest: 0.0,
        longest: 0.0,
        heaviest: 0.0,
        is_full: false,
    };
    let case = |name, division, openings: &[Opening], at: &[f64], notes| Case {
        name,
        floor: Floor {
            division,
            openings: openings.to_vec(),
            ..rectangle(8000.0, 5000.0)
        },
        at: at.to_vec(),
        notes,
    };
    let moved = |from, to| vec![Note::NoRoom { joint: 1, from, to }];
    let cases = [
        // 8000 / 2550 is more than three. Near 2000, 4000 and 6000 lie 1875, 3750 and 6250.
        case("even", limited(all), &[], &[1875.0, 3750.0, 6250.0], vec![]),
        // Two of 2500, and the last two share 3000: near 6500 lies 6250.
        case(
            "full",
            limited(ElementLimits {
                is_full: true,
                ..all
            }),
            &[],
            &[2500.0, 5000.0, 6250.0],
            vec![],
        ),
        // The joints would lie at 2500, 3125 or 3750 with a joist of 80 in the stairs or their trimmers.
        // So the second one goes to 4375.
        case(
            "stairs",
            limited(all),
            &[stairs()],
            &[1875.0, 4375.0, 6250.0],
            vec![],
        ),
        // Three elements: near 2667 and 5333 lie 2500 and 5625. The middle one has 6 joists and 3.125 x 5 m
        // of sheets: 6 x 40.32 + 206.25 = 448 kg. Of four the heaviest has 5 and 2.5 x 5 m: 366.6 kg.
        case(
            "weight",
            limited(ElementLimits {
                heaviest: 400.0,
                ..any
            }),
            &[],
            &[1875.0, 3750.0, 6250.0],
            vec![],
        ),
        // Exactly where it was put, also beside the grid; and one with a joint by limits behind it: 5400 to
        // 8000 is 2600, near its middle lies 6875 (175 away).
        case("by hand", by_hand(&[3000.0]), &[], &[3000.0], vec![]),
        case(
            "by hand and by limits",
            Division {
                limits: Some(ElementLimits {
                    widest: 5400.0,
                    ..any
                }),
                ..by_hand(&[2450.0])
            },
            &[],
            &[2450.0, 5000.0],
            vec![],
        ),
        // In the stairs there is no room, 4375 is the nearest free line. Outside there is none at all.
        case(
            "in the way",
            by_hand(&[3300.0]),
            &[stairs()],
            &[4375.0],
            moved(3300.0, Some(4375.0)),
        ),
        case(
            "outside",
            by_hand(&[9000.0]),
            &[],
            &[7500.0],
            moved(9000.0, Some(7500.0)),
        ),
    ];
    for Case {
        name,
        floor,
        at,
        notes,
    } in cases
    {
        let output = worked_out(&floor);
        let joints: Vec<f64> = output.elements.iter().skip(1).map(|own| own.from).collect();
        assert_eq!(joints, at, "{name}");
        assert_eq!(output.notes, notes, "{name}");
        assert_sound(name, &floor, &output);
    }
    // 4 joists of 5 m and 1.875 x 5 m of sheets: 161.28 + 123.75 kg.
    let weight = worked_out(&rectangle(8000.0, 5000.0)).elements[0].weight;
    assert!((weight - 285.03).abs() < 0.01, "{weight}");
}

// A floor of 8000 x 16 000 ends over the wall in its middle, because an element may be 12 000 long; one of
// 10 000 at the girder that hangs between its joists. A wall that carries only half of it does not help.
#[test]
fn a_floor_ends_over_what_carries_all_of_it() {
    let with = |length: f64, walls: Vec<Support>, girders: Vec<Girder>| Floor {
        walls,
        girders,
        ..rectangle(4000.0, length)
    };
    let rows = |walls: &[u32], girders: &[u32]| Note::Rows {
        walls: walls.to_vec(),
        girders: girders.to_vec(),
    };
    let too_large = |element, weight| Note::TooLarge {
        element: Some(element),
        width: if element == 0 { 1875.0 } else { 2125.0 },
        length: 16_000.0,
        weight,
        has_room: false,
    };
    let blocked = |mut floor: Floor| {
        floor.rules.blocking = Blocking {
            walls: true,
            ..Blocking::default()
        };
        floor.rules.rim = Some(60.0);
        floor.below = vec![
            Layer {
                role: LayerRole::BattensHorizontal,
                ..Layer::panel("", 30.0, "C24")
            },
            Layer::panel("", 12.5, "Gips"),
        ];
        floor
    };
    let mut in_pieces = with(8000.0, vec![wall(7, 3000.0, 4000.0)], vec![]);
    in_pieces.rules.split = true;
    // 4 joists of 16 m and 1.875 x 16 m of sheets: 516.096 + 396 kg. The other one has 5 joists and is
    // 2.125 m wide: 645.12 + 448.8. Its last 4 joists do not reach the wall.
    let long = vec![
        too_large(0, 912.096),
        too_large(1, 1093.92),
        Note::LongJoists(4),
    ];
    let wide = with(16_000.0, vec![wall(6, 8000.0, 4000.0)], vec![]);
    let cases = [
        (
            "wall",
            wide.clone(),
            &["", "e1", "w6-", "w6-e1"][..],
            8000.0,
            vec![rows(&[6], &[])],
        ),
        (
            "wall, everything",
            blocked(wide),
            &["", "e1", "w6-", "w6-e1"],
            8000.0,
            vec![rows(&[6], &[])],
        ),
        (
            "half a wall",
            with(16_000.0, vec![wall(6, 8000.0, 2000.0)], vec![]),
            &["", "e1"],
            16_000.0,
            long,
        ),
        (
            "in pieces",
            in_pieces,
            &["", "e1", "w7-", "w7-e1"],
            3000.0,
            vec![rows(&[7], &[])],
        ),
        (
            "girder",
            with(10_000.0, vec![], vec![girder(5000.0, [0.0, 4000.0])]),
            &["", "e1", "g1-", "g1-e1"],
            5000.0,
            vec![Note::GirderEnds { girder: 1, ends: 2 }, rows(&[], &[1])],
        ),
    ];
    for (name, floor, elements, high, notes) in cases {
        let output = worked_out(&floor);
        assert_eq!(names(&output), elements, "{name}");
        assert_eq!(output.elements[0].high, high, "{name}");
        for note in &notes {
            let is_said = output.notes.iter().any(|own| match (own, note) {
                (
                    Note::TooLarge {
                        element,
                        width,
                        length,
                        weight,
                        has_room: false,
                    },
                    Note::TooLarge {
                        element: e,
                        width: w,
                        length: l,
                        weight: kg,
                        ..
                    },
                ) => {
                    let near = |a: &f64, b: &f64| (a - b).abs() < 0.01;
                    element == e && near(width, w) && near(length, l) && near(weight, kg)
                }
                _ => own == note,
            });
            assert!(is_said, "{name}: {note:?} is not among {:?}", output.notes);
        }
        assert_eq!(
            output.notes.len(),
            notes.len(),
            "{name}: {:?}",
            output.notes
        );
        assert_sound(name, &floor, &output);
        let mut keys: Vec<&String> = output.members.iter().map(|own| &own.key).collect();
        keys.extend(output.panels.iter().map(|own| &own.key));
        let count = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), count, "{name}: two parts have one key");
    }
}

// The recess of an L runs along x = 4000. A joint there has the joist of that edge as one of its two. A floor
// like a C with its arms to the right is in two pieces beyond x = 2500: arms of 2000 with 3000 between them.
#[test]
fn a_recess_is_no_place_beside_a_joint_but_at_it() {
    let shape = [
        (0.0, 0.0),
        (8000.0, 0.0),
        (8000.0, 5000.0),
        (4000.0, 5000.0),
        (4000.0, 8000.0),
        (0.0, 8000.0),
    ];
    let mut at_edge = floor(&shape);
    at_edge.division = by_hand(&[4000.0]);
    let output = worked_out(&at_edge);
    assert_eq!(output.notes, []);
    assert_sound("at the edge", &at_edge, &output);
    let left = output.members.iter().find(|own| own.key == "j1/joist-left");
    assert_eq!(place(left.unwrap()), ([3920.0, 4000.0], [0.0, 8000.0]));
    assert!(!output.members.iter().any(|own| own.key == "s4/joist"));

    // One of 80 on each side of 4050 would lie in the joist from 3920 to 4000: 3750 is the nearest line.
    let mut beside = floor(&shape);
    beside.division = by_hand(&[4050.0]);
    let output = worked_out(&beside);
    assert_eq!(output.elements[1].from, 3750.0);
    assert_sound("beside it", &beside, &output);

    let mut arms = floor(&[
        (0.0, 0.0),
        (5000.0, 0.0),
        (5000.0, 2000.0),
        (2500.0, 2000.0),
        (2500.0, 5000.0),
        (5000.0, 5000.0),
        (5000.0, 7000.0),
        (0.0, 7000.0),
    ]);
    arms.division = by_hand(&[2500.0]);
    let output = worked_out(&arms);
    assert_eq!(names(&output), ["", "j1", "j1.1"]);
    let lengths = output.elements.iter().map(|own| [own.low, own.high]);
    let lengths: Vec<[f64; 2]> = lengths.collect();
    assert_eq!(lengths, [[0.0, 7000.0], [0.0, 2000.0], [5000.0, 7000.0]]);
    assert_sound("arms", &arms, &output);
}

// One joist from 2460 to 2540 for two elements; or two of them, and sheets that lie 40 further, in the middle of
// the joist from 2500 to 2580. Joists of the grid keep their names, whatever is between them.
#[test]
fn what_stands_at_a_joint_is_a_matter_of_choice() {
    let parts = |division| {
        let mut floor = rectangle(5000.0, 5000.0);
        floor.division = division;
        let output = worked_out(&floor);
        assert_sound("choice", &floor, &output);
        output
    };
    let edges = |output: &FloorOutput| -> Vec<(String, [f64; 2], usize)> {
        let own = output
            .members
            .iter()
            .filter(|own| own.key.starts_with("j1/"));
        own.map(|own| (own.key.clone(), place(own).0, own.element.unwrap()))
            .collect()
    };
    let shared = parts(Division {
        joists: AtJoint::Shared,
        ..by_hand(&[2500.0])
    });
    assert_eq!(
        edges(&shared),
        [("j1/joist".to_owned(), [2460.0, 2540.0], 0)]
    );
    let lapped = parts(Division {
        sheet_lap: 40.0,
        ..by_hand(&[2500.0])
    });
    let expected = [
        ("j1/joist-left".to_owned(), [2420.0, 2500.0], 0),
        ("j1/joist-right".to_owned(), [2500.0, 2580.0], 1),
    ];
    assert_eq!(edges(&lapped), expected);
    let sheets = lapped.panels.iter().map(|panel| {
        let corners = panel.outline.outer().iter();
        let x = corners.map(|corner| panel.frame.point_to_world(corner.extend(0.0)).x);
        (panel.element.unwrap(), x.fold(f64::MIN, f64::max))
    });
    let end = sheets.filter(|(element, _)| *element == 0);
    assert_eq!(end.map(|(_, x)| x).fold(f64::MIN, f64::max), 2540.0);
    let joists = lapped.members.iter().filter(|own| own.role == Role::Joist);
    let joists: Vec<&str> = joists.map(|own| own.key.as_str()).collect();
    assert_eq!(
        joists,
        ["joist1", "joist2", "joist3", "joist5", "joist6", "joist7"]
    );
}

/// The room between the joists: all of the floor without its openings, for every element by itself.
#[test]
fn every_element_has_its_room_between_the_joists() {
    let mut floor = rectangle(5000.0, 5000.0);
    floor.openings = vec![stairs()];
    floor.division = by_hand(&[2000.0]);
    let output = worked_out(&floor);
    let rooms = output.bays.iter().map(|own| {
        let area: f64 = own.outlines.iter().map(|outline| outline.area()).sum();
        (own.element, area.round())
    });
    let expected = [(Some(0), 10.0e6), (Some(1), 15.0e6 - 3.0e6)];
    assert_eq!(rooms.collect::<Vec<_>>(), expected);
}

#[test]
fn a_division_that_nobody_can_mean_is_refused() {
    let limits = |limits| limited(limits);
    let all = ElementLimits::default();
    let element = FloorError::Measure(Measure::Element);
    let cases = [
        (
            limits(ElementLimits {
                widest: 200.0,
                ..all
            }),
            element.clone(),
        ),
        (
            limits(ElementLimits {
                longest: f64::NAN,
                ..all
            }),
            element.clone(),
        ),
        (
            limits(ElementLimits {
                heaviest: -1.0,
                ..all
            }),
            element.clone(),
        ),
        (
            Division {
                sheet_lap: -1.0,
                ..Division::default()
            },
            element,
        ),
        (by_hand(&[f64::NAN]), FloorError::Joints),
        (by_hand(&[1000.0; 61]), FloorError::Joints),
    ];
    for (division, error) in cases {
        let mut floor = rectangle(8000.0, 5000.0);
        floor.division = division.clone();
        let found = build_with(&floor, &|_| 500.0);
        assert_eq!(found, Err(error), "{division:?}");
    }
}
