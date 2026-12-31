//! `measure.angle` against triangles worked out by hand.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use common::*;
use frato_command::{CommandError, CommandHost};
use serde_json::json;

#[test]
fn the_angle_and_the_slopes_are_those_of_the_triangle() {
    let (mut s, _) = Fake::session();
    let pitch = (3f64 / 4.0).atan().to_degrees();
    // (corner, first, second, angle, slopes)
    let cases = [
        // A rafter that rises 3 on 4 over a level tie beam.
        (
            [0, 0, 0],
            [4000, 0, 3000],
            [5000, 0, 0],
            pitch,
            [pitch, 0.0],
        ),
        ([10, 20, 30], [10, 20, 90], [70, 20, 30], 90.0, [90.0, 0.0]),
        // Up on one side and down on the other, in one line.
        ([0, 0, 0], [1, 0, 1], [-1, 0, -1], 180.0, [45.0, 45.0]),
        ([0, 0, 0], [0, 700, 0], [0, 9, 0], 0.0, [0.0, 0.0]),
    ];
    for (at, first, second, angle, slopes) in cases {
        let ask = json!({"at": at, "first": first, "second": second});
        let done = run(&mut s, "measure.angle", ask.clone());
        let value = |key: &str| done.value[key].as_f64().unwrap();
        assert!(
            (value("angle") - angle).abs() < 1e-9,
            "{ask}: {}",
            done.value
        );
        assert!(
            (value("supplement") - (180.0 - angle)).abs() < 1e-9,
            "{ask}"
        );
        for (at, slope) in slopes.into_iter().enumerate() {
            let own = done.value["slopes"][at].as_f64().unwrap();
            assert!((own - slope).abs() < 1e-9, "{ask}: {}", done.value);
        }
    }
    let rafter = json!({"at": [0, 0, 0], "first": [4000, 0, 3000], "second": [5000, 0, 0]});
    let said = run(&mut s, "measure.angle", rafter).notes[0].de.clone();
    assert!(said.starts_with("Der Winkel ist 36,87°"), "{said}");
    // From above both legs run along X, and along X nothing is left of the second.
    let mut above =
        json!({"at": [0, 0, 0], "first": [4000, 0, 3000], "second": [5000, 0, 0], "plane": "z"});
    let done = run(&mut s, "measure.angle", above.clone());
    assert_eq!(done.value["angle"], 0.0);
    assert!((done.value["slopes"][0].as_f64().unwrap() - pitch).abs() < 1e-9);
    above["plane"] = json!("x");
    let error = run_err(&mut s, "measure.angle", above);
    assert!(matches!(error, CommandError::Refused(told) if told.de.starts_with("Die zweite")));
    let nothing = json!({"at": [1, 2, 3], "first": [4, 0, 3], "second": [1, 2, 3]});
    match s.execute("measure.angle", &nothing) {
        Err(CommandError::BadParameter { name, .. }) => assert_eq!(name, "second"),
        other => panic!("{other:?}"),
    }
}

/// Without an element a construction line is meant. These two are 10 apart at x = 0 and open by 0.01 degrees, so that they
/// meet 57 m away.
#[test]
fn construction_lines_that_are_almost_parallel_still_have_an_angle() {
    let (mut s, _) = Fake::session();
    let far = 10.0 + 1e5 * 0.01f64.to_radians().tan();
    let lines = [
        [[0.0, 0.0, 0.0], [1e5, 0.0, 0.0]],
        [[0.0, 10.0, 0.0], [1e5, far, 0.0]],
    ];
    for [start, end] in lines {
        run(&mut s, "aid.line", json!({"from": start, "to": end}));
    }
    let ask = json!({"first": [5e4, 0, 0], "second": [0, 10, 0]});
    let value = run(&mut s, "measure.angle", ask).value;
    assert!(
        (value["angle"].as_f64().unwrap() - 0.01).abs() < 1e-9,
        "{value}"
    );
    assert_eq!(value["first"]["length"], 1e5);
    let beside = json!({"first": [5e4, 20, 0]});
    match run_err(&mut s, "measure.angle", beside) {
        CommandError::BadParameter { name, .. } => assert_eq!(name, "first"),
        other => panic!("{other:?}"),
    }
}
