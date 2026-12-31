//! Fasteners where timbers cross: where they sit, how long they are, and where there is no room.

use std::f64::consts::FRAC_1_SQRT_2;

use super::*;
use crate::crossing::{Through, Unfastened, fasten, places};

/// A purlin 140 x 240 along X with its axis in y = 0, its top at z = 240.
fn purlin(model: &mut Model) -> ElementId {
    let along = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let purlin = spec([0.0, -70.0, 0.0], along.0, along.1, 140.0, 240.0, 3000.0);
    add(model, purlin)
}

/// A joist 80 x 200 along Y with its axis in x = 1040, from y = `from` on.
fn joist(model: &mut Model, from: f64, bottom: f64) -> ElementId {
    let along = ([0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]);
    let joist = spec(
        [1080.0, from, bottom],
        along.0,
        along.1,
        80.0,
        200.0,
        2000.0,
    );
    add(model, joist)
}

/// A post 140 x 140 from z = `foot` on, 3000 long, with its axis in y = 0.
fn post(model: &mut Model, x: f64, foot: f64) -> ElementId {
    let along = ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
    let post = spec(
        [x + 70.0, -70.0, foot],
        along.0,
        along.1,
        140.0,
        140.0,
        3000.0,
    );
    add(model, post)
}

/// An M12, which needs 2 washers of 4, a nut of 10.8 and 1.75 for a turn of thread: 20.55 in all.
fn m12() -> FastenerParts {
    FastenerParts::new(FastenerKind::Bolt, 12.0)
}

#[test]
fn one_bolt_goes_through_all_that_crosses_in_one_place() {
    let down = DVec3::NEG_Z;
    let on_a_purlin = |from: f64, bottom: f64| {
        let mut model = Model::new();
        purlin(&mut model);
        joist(&mut model, from, bottom);
        model
    };
    // A purlin that leans with a roof of 30 degrees, and a rafter 80 x 200 lying flat on it.
    let (s, c) = (0.5, 0.75_f64.sqrt());
    let leaning = || {
        let mut model = Model::new();
        let purlin = spec([0.0; 3], [1.0, 0.0, 0.0], [0.0, c, s], 140.0, 240.0, 3000.0);
        add(&mut model, purlin);
        let start = [1080.0, -240.0 * s - 500.0 * c, 240.0 * c - 500.0 * s];
        let rafter = spec(start, [0.0, c, s], [-1.0, 0.0, 0.0], 80.0, 200.0, 2000.0);
        add(&mut model, rafter);
        model
    };
    // A post between two ties of 60 x 200, which make one bolt through all three.
    let ties = || {
        let mut model = Model::new();
        post(&mut model, 0.0, 0.0);
        for y in [70.0, -130.0] {
            let along = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
            let tie = spec([-1500.0, y, 1000.0], along.0, along.1, 60.0, 200.0, 3000.0);
            add(&mut model, tie);
        }
        model
    };
    // Two timbers 100 x 100 that cross in one plane.
    let cross = || {
        let mut model = Model::new();
        let h = FRAC_1_SQRT_2;
        for (x, way) in [(0.0, h), (2000.0, -h)] {
            let one = spec(
                [x, 0.0, 0.0],
                [way, 0.0, h],
                [0.0, 1.0, 0.0],
                100.0,
                100.0,
                2800.0,
            );
            add(&mut model, one);
        }
        model
    };
    let square = Through::Square;
    let cases = [
        // 240 + 200 + 20.55.
        (
            "joist",
            on_a_purlin(-500.0, 240.0),
            square,
            Some((2, down, 480.0)),
        ),
        // Square to the leaning purlin it is the same.
        (
            "square",
            leaning(),
            square,
            Some((2, DVec3::new(0.0, s, -c), 480.0)),
        ),
        // Plumb it is 440 / cos 30 = 508.07, and each washer of 44 stands off by 22 tan 30 = 12.7: 554.0.
        ("plumb", leaning(), Through::Plumb, Some((2, down, 560.0))),
        // 60 + 140 + 60 + 20.55. Beside each other there is no plumb.
        (
            "ties",
            ties(),
            Through::Plumb,
            Some((3, DVec3::NEG_Y, 300.0)),
        ),
        // Both fill the same 100.
        ("cross", cross(), square, Some((2, DVec3::NEG_Y, 130.0))),
        // One that ends on the purlin before its middle, and one 10 above it.
        ("ends", on_a_purlin(30.0, 240.0), square, None),
        ("apart", on_a_purlin(-500.0, 250.0), square, None),
    ];
    for (name, model, through, expected) in cases {
        let ids: Vec<ElementId> = model.elements().map(|(id, _)| id).collect();
        let found = places(&model, &ids, through, 10).unwrap();
        assert_eq!(found.len(), usize::from(expected.is_some()), "{name}");
        let Some((timbers, direction, length)) = expected else {
            continue;
        };
        let set = fasten(&model, &found, &m12()).remove(0).unwrap();
        assert_eq!(set.fastener.elements.len(), timbers, "{name}");
        assert_eq!(set.length, length, "{name}");
        let axes = set.fastener.world_axes(&model).unwrap();
        assert!((axes.direction - direction).length() < 1e-9, "{name}");
        if name == "joist" {
            let top = DVec3::new(1040.0, 0.0, 440.0);
            assert!((axes.start - top).length() < 1e-6, "{:?}", axes.start);
        }
    }
}

#[test]
fn no_nut_is_set_into_another_timber_and_no_bolt_twice() {
    let mut model = Model::new();
    let ids = [purlin(&mut model), joist(&mut model, -500.0, 240.0)];
    // The nut and its washer of 44 are at x = 1018 to 1062, below the purlin. This post ends at 1015.
    post(&mut model, 945.0, -3000.0);
    let one = |model: &Model, parts: &FastenerParts| {
        let found = places(model, &ids, Through::Square, 10).unwrap();
        fasten(model, &found, parts).remove(0)
    };
    assert!(one(&model, &m12()).is_ok());
    let near = post(&mut model, 955.0, -3000.0);
    let no_space = Unfastened::NoSpace {
        timber: near,
        is_head: false,
    };
    assert_eq!(one(&model, &m12()), Err(no_space));
    let screw = one(&model, &FastenerParts::new(FastenerKind::Screw, 8.0)).unwrap();
    model
        .add_joint(JointParams::Fastener(Box::new(screw.fastener)))
        .unwrap();
    assert_eq!(one(&model, &m12()), Err(Unfastened::Fastened));
}

/// A joist from `from` on ends at a cut `at` on or before the purlin, which lies from -70 to 70. Its bolt stands in the middle of
/// what it has there, if that is a diameter to each side.
#[test]
fn a_timber_that_is_cut_off_gets_a_bolt_if_there_is_room() {
    let cases = [
        ("before the purlin", -500.0, Some(-200.0), None, Err(true)),
        ("10 on it", -500.0, Some(-60.0), None, Err(true)),
        ("23 on it", -500.0, Some(-47.0), None, Err(true)),
        ("24 on it", -500.0, Some(-46.0), None, Ok(-58.0)),
        ("half of it", -500.0, Some(0.0), None, Ok(-35.0)),
        ("beyond it", -500.0, Some(200.0), None, Ok(0.0)),
        // The purlin was sawn off lengthwise at y = -30.
        ("sawn purlin", -500.0, Some(0.0), Some(-30.0), Ok(-15.0)),
        // Its axis is drawn to y = -10, and a cut ends it, or not.
        ("drawn short", -2010.0, Some(-40.0), None, Ok(-55.0)),
        ("short of it", -2010.0, Some(-80.0), None, Err(true)),
        ("not cut", -2010.0, None, None, Err(false)),
    ];
    for (name, from, cut, sawn, expected) in cases {
        let mut model = Model::new();
        let ids = [purlin(&mut model), joist(&mut model, from, 240.0)];
        let cut = cut.map(|at| (ids[1], DVec3::X * (at - from), DVec3::ZERO));
        let sawn = sawn.map(|at: f64| (ids[0], DVec3::Y * (at + 70.0), DVec3::Y * 140.0));
        for (element, point, keep) in cut.into_iter().chain(sawn) {
            let normal = (point - keep).normalize();
            let cut = PlaneCut {
                element,
                point,
                normal,
                keep,
            };
            model.add_joint(JointParams::PlaneCut(cut)).unwrap();
        }
        let found = places(&model, &ids, Through::Square, 10).unwrap();
        let set = fasten(&model, &found, &m12()).pop();
        match (expected, set) {
            (Ok(y), Some(Ok(set))) => {
                let axes = set.fastener.world_axes(&model).unwrap();
                assert!((axes.start.y - y).abs() < 1e-6, "{name}: {axes:?}");
            }
            (Err(true), Some(Err(why))) => assert_eq!(why, Unfastened::NoWood(ids[1]), "{name}"),
            (Err(false), None) => {}
            (_, set) => panic!("{name}: {set:?}"),
        }
    }
}
