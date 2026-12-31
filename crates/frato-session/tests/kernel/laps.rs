//! T and corner laps whose ends are cut at the other timber.

use super::*;

/// The first lies along X from 0 to `end`, 100 wide and 200 high, the second is 120 x 200 at the same height.
fn lapped(session: &mut Session, end: f64, second: [[f64; 3]; 2], more: Value) -> [u64; 2] {
    let first = beam(session, [0.0; 3], [end, 0.0, 0.0], 100.0, 200.0);
    let second = beam(session, second[0], second[1], 120.0, 200.0);
    let mut lap = json!({"first": first, "second": second});
    lap.as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    run(session, "joint.half_lap", lap);
    [first, second]
}

#[test]
fn ends_are_cut_at_the_other_timber() {
    // The second goes along Y between 880 and 1000, from 20 on. Flush, both ends grow to the outer sides, 1000 and 0.
    let corner = [[1000.0, 20.0, 0.0], [1000.0, 1000.0, 0.0]];
    // It comes to the first at 45 degrees. Its axis meets the far side of that one after 1000 x sqrt 2 + 60, and both cover a
    // parallelogram of 100 x 120 x sqrt 2.
    let root = 2f64.sqrt();
    let slanting = [
        [0.0, 1000.0, 0.0],
        [1400.0 / root, 1000.0 - 1400.0 / root, 0.0],
    ];
    for (what, end, second, more, volumes) in [
        (
            "corner",
            940.0,
            corner,
            json!({"ratio": 0.25, "back_cut": 0}),
            [
                100.0 * 200.0 * 1000.0 - 120.0 * 100.0 * 50.0,
                120.0 * 200.0 * 1000.0 - 120.0 * 100.0 * 150.0,
            ],
        ),
        // Both end 30 before the outer sides, at 970 and 30. The notches are 51 and 153 deep. They begin 10 beside the other
        // timber and end 10 behind its end, so both are 100 along the first and 80 along the second.
        (
            "corner cut back",
            940.0,
            corner,
            json!({"ratio": 0.25, "back_cut": 30, "clearance": 4, "side_clearance": 10}),
            [
                100.0 * 200.0 * 970.0 - 100.0 * 80.0 * 51.0,
                120.0 * 200.0 * 970.0 - 100.0 * 80.0 * 153.0,
            ],
        ),
        // Of a T only the end of the second is at the other timber; 20 stay in front of it.
        (
            "T",
            2000.0,
            [[620.0, 60.0, 0.0], [620.0, 1000.0, 0.0]],
            json!({"back_cut": 20}),
            [
                100.0 * 200.0 * 2000.0 - 120.0 * 80.0 * 100.0,
                120.0 * 200.0 * 980.0 - 120.0 * 80.0 * 100.0,
            ],
        ),
        (
            "slanting T",
            2000.0,
            slanting,
            json!({"back_cut": 0}),
            [
                100.0 * 200.0 * 2000.0 - 12_000.0 * root * 100.0,
                120.0 * 200.0 * (1000.0 * root + 60.0) - 12_000.0 * root * 100.0,
            ],
        ),
        // What goes on past the other one crosses it, and stays as long as it is.
        (
            "cross",
            2000.0,
            [[620.0, -400.0, 0.0], [620.0, 1000.0, 0.0]],
            json!({"back_cut": 0}),
            [
                100.0 * 200.0 * 2000.0 - 120.0 * 100.0 * 100.0,
                120.0 * 200.0 * 1400.0 - 120.0 * 100.0 * 100.0,
            ],
        ),
    ] {
        let mut session = real();
        let timbers = lapped(&mut session, end, second, more);
        for (id, by_hand) in timbers.into_iter().zip(volumes) {
            eprintln!("{what} #{id}");
            assert_volume(&mut session, id, by_hand);
        }
    }
}

/// A timber that goes on past the other one stays as long as it is, also if it is cut through where an end of its own would
/// move: 80 beside the axis of a rail of 100, or 540 of the 585 that a rail of 200 covers at 20 degrees.
#[test]
fn a_crossing_timber_cut_through_near_its_lap_loses_nothing() {
    for (width, degrees, away) in [(100.0, 90.0, 80.0), (200.0, 20.0, 540.0)] {
        let mut session = real();
        let rail = [[-3000.0, 0.0, 0.0], [3000.0, 0.0, 0.0]];
        let rail = beam(&mut session, rail[0], rail[1], width, 100.0);
        let (sin, cos) = f64::to_radians(degrees).sin_cos();
        // The axis of the post goes through that of the rail, at y = width / 2.
        let place = |along: f64| {
            let (x, y) = (cos * along + 50.0 * sin, sin * along - 50.0 * cos);
            [x, y + width / 2.0, 0.0]
        };
        let post = beam(&mut session, place(-2000.0), place(2000.0), 100.0, 100.0);
        let lap = json!({"first": rail, "second": post, "back_cut": 0});
        run(&mut session, "joint.half_lap", lap);
        // Half as high over the parallelogram that both cover.
        let whole = 100.0 * 100.0 * 4000.0 - width * 100.0 / sin * 50.0;
        assert_volume(&mut session, post, whole);
        let split = json!({"elements": [post], "point": place(away), "normal": [cos, sin, 0.0]});
        let pieces = run(&mut session, "modify.split", split).value["pieces"][0].clone();
        let pieces = pieces.as_array().unwrap().iter();
        let left: f64 = pieces
            .map(|id| wood(&mut session, id.as_u64().unwrap()).0)
            .sum();
        assert!((left - whole).abs() < 1.0, "{degrees}: {left} of {whole}");
    }
}
