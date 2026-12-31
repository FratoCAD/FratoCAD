//! Loose tongues between panels: what the grooves take, where the tongues lie, and what gets none.

use frato_command::{CommandHost, Outcome};
use frato_session::Session;
use serde_json::{Value, json};

use super::common::*;
use super::real;

/// 100 thick, from a corner.
pub fn panel(session: &mut Session, origin: [f64; 3], length: f64, width: f64) -> u64 {
    let given = json!({"origin": origin, "length": length, "width": width, "thickness": 100});
    made(&run(session, "panel.create", given), "element")
}

fn lay(session: &mut Session, panels: &[u64], mut given: Value) -> Outcome {
    given["elements"] = json!(panels);
    run(session, "joint.tongue", given)
}

fn tongues(outcome: &Outcome) -> Vec<u64> {
    serde_json::from_value(outcome.value["elements"].clone()).unwrap()
}

/// The lowest and the highest corner, in millimetres.
pub fn reach(session: &mut Session, id: u64) -> [[f64; 3]; 2] {
    let (_, corners) = wood(session, id);
    let of = |pick: fn(f64, f64) -> f64, start: f64| {
        let all = corners
            .iter()
            .map(|at| at.map(|value| value as f64 / 100.0));
        all.fold([start; 3], |a, b| [0, 1, 2].map(|i| pick(a[i], b[i])))
    };
    [of(f64::min, f64::MAX), of(f64::max, f64::MIN)]
}

/// Two panels of 2000 x 1000 x 100, 2e8 mm3 each, side by side at y = 1000.
#[test]
fn a_tongue_takes_its_grooves_from_both_panels() {
    type Case = (Value, f64, f64, &'static [[f64; 2]], [f64; 2]);
    let cases: [Case; 7] = [
        // 50 x 20 x 2000 from each.
        (json!({}), 0.0, 2e6, &[[40.0, 60.0]], [0.0, 2000.0]),
        // Of 50 to each side 2 lie in the gap of 4.
        (json!({}), 4.0, 1.92e6, &[[40.0, 60.0]], [0.0, 2000.0]),
        // 52 deep and 24 high.
        (
            json!({"clearance": 2}),
            0.0,
            2.496e6,
            &[[40.0, 60.0]],
            [0.0, 2000.0],
        ),
        // With 1 of clearance the groove is 2000 - 200 + 2 long, 51 deep and 22 high.
        (
            json!({"clearance": 1, "inset": 100}),
            0.0,
            51.0 * 22.0 * 1802.0,
            &[[40.0, 60.0]],
            [100.0, 1900.0],
        ),
        (
            json!({"position": "top", "offset": 0, "inset": 0, "width": 140, "thickness": 27}),
            0.0,
            70.0 * 27.0 * 2000.0,
            &[[73.0, 100.0]],
            [0.0, 2000.0],
        ),
        // In the middle of either half, at 25 and 75.
        (
            json!({"count": 2}),
            0.0,
            4e6,
            &[[15.0, 35.0], [65.0, 85.0]],
            [0.0, 2000.0],
        ),
        (
            json!({"count": 2, "offset": 5}),
            0.0,
            4e6,
            &[[5.0, 25.0], [75.0, 95.0]],
            [0.0, 2000.0],
        ),
    ];
    for (given, gap, taken, levels, along) in cases {
        let mut session = real();
        let first = panel(&mut session, [0.0; 3], 2000.0, 1000.0);
        let second = panel(&mut session, [0.0, 1000.0 + gap, 0.0], 2000.0, 1000.0);
        // The one with its other side up is the same panel.
        let turn = json!({"elements": [second], "about": "x",
            "centre": [1000, 1500.0 + gap, 50], "angle": std::f64::consts::PI});
        run(&mut session, "modify.rotate", turn);
        let made = tongues(&lay(&mut session, &[first, second], given.clone()));
        for id in [first, second] {
            assert_volume(&mut session, id, 2e8 - taken);
        }
        let width = given["width"].as_f64().unwrap_or(100.0);
        let middle = 1000.0 + gap / 2.0;
        let found: Vec<_> = made.iter().map(|id| reach(&mut session, *id)).collect();
        let by_hand: Vec<_> = levels
            .iter()
            .map(|[low, high]| {
                [
                    [along[0], middle - width / 2.0, *low],
                    [along[1], middle + width / 2.0, *high],
                ]
            })
            .collect();
        assert_eq!(found, by_hand, "{given}");

        // The same again lays none twice, and all of it is one step.
        let again = json!({"elements": [first, second]});
        if given == json!({}) {
            let why = run_err(&mut session, "joint.tongue", again).to_string();
            assert!(why.contains("one already"), "{why}");
        }
        run(&mut session, "edit.undo", json!({}));
        assert_eq!(session.elements().len(), 2);
        assert_volume(&mut session, first, 2e8);
    }
}

/// Without a material they are of plywood, which the delivered list knows, so that no list has to guess their weight.
#[test]
fn a_tongue_has_a_material() {
    for (given, expected, is_told) in [
        (json!({}), "Sperrholz", true),
        (json!({"material": " "}), "Sperrholz", true),
        (json!({"material": "OSB/3"}), "OSB/3", false),
    ] {
        let mut session = real();
        let first = panel(&mut session, [0.0; 3], 2000.0, 1000.0);
        let second = panel(&mut session, [0.0, 1000.0, 0.0], 2000.0, 1000.0);
        let outcome = lay(&mut session, &[first, second], given.clone());
        let tongue = tongues(&outcome)[0];
        let all = session.elements();
        let is = all.iter().find(|own| own.id == tongue).unwrap();
        assert_eq!(is.material, expected, "{given}");
        let mut notes = outcome.notes.iter();
        let told = notes
            .any(|n| n.de.contains("Material: Sperrholz") && n.en.contains("Material: Sperrholz"));
        assert_eq!(told, is_told, "{given}: {outcome:?}");
        // Those two are the panels.
        session.wait_idle();
        let table = session.list("production", None).unwrap();
        let guessed = "Without the weight of 2 parts. No material is given.";
        assert!(
            table.notes.iter().any(|n| n.en.starts_with(guessed)),
            "{:?}",
            table.notes
        );
    }
}

/// Four panels around a corner. The seams of 2000 go through, those of 1000 end 50 before it, half of a tongue.
#[test]
fn where_seams_meet_the_longest_goes_through() {
    let mut session = real();
    let corners = [[0.0, 0.0], [2000.0, 0.0], [0.0, 1000.0], [2000.0, 1000.0]];
    let panels = corners.map(|[x, y]| panel(&mut session, [x, y, 0.0], 2000.0, 1000.0));
    let made = tongues(&lay(&mut session, &panels, json!({})));
    let mut found: Vec<_> = made.iter().map(|id| reach(&mut session, *id)).collect();
    found.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap());
    let by_hand = [
        [[0.0, 950.0, 40.0], [2000.0, 1050.0, 60.0]],
        [[1950.0, 0.0, 40.0], [2050.0, 950.0, 60.0]],
        [[1950.0, 1050.0, 40.0], [2050.0, 2000.0, 60.0]],
        [[2000.0, 950.0, 40.0], [4000.0, 1050.0, 60.0]],
    ];
    assert_eq!(found, by_hand);
    // 50 x 20 x (2000 + 950). At the corner nothing is taken twice.
    for id in panels {
        assert_volume(&mut session, id, 2e8 - 2.95e6);
    }
}

#[test]
fn panels_without_a_seam_or_without_room_get_no_tongue() {
    let mut session = real();
    let first = panel(&mut session, [0.0; 3], 2000.0, 1000.0);
    let beside = panel(&mut session, [0.0, 1000.0, 0.0], 2000.0, 1000.0);
    let higher = panel(&mut session, [0.0, -1000.0, 100.0], 2000.0, 1000.0);
    let far = panel(&mut session, [0.0, 2021.0, 0.0], 2000.0, 1000.0);
    let narrow = panel(&mut session, [2000.0, 0.0, 0.0], 45.0, 1000.0);
    let corner = panel(&mut session, [2000.0, 1000.0, 0.0], 900.0, 500.0);
    let timber = beam(
        &mut session,
        [0.0, 1000.0, 0.0],
        [2000.0, 1000.0, 0.0],
        100.0,
        100.0,
    );
    let cases = [
        (json!([first, higher]), json!({}), "side by side"),
        (json!([beside, far]), json!({}), "side by side"),
        (json!([first, corner]), json!({}), "side by side"),
        (json!([first, timber]), json!({}), "side by side"),
        (json!([first]), json!({}), "side by side"),
        (json!([first, narrow]), json!({}), "right through"),
        (
            json!([first, beside]),
            json!({"thickness": 101}),
            "only 100.0 mm",
        ),
        (
            json!([first, beside]),
            json!({"position": "top", "offset": 81}),
            "only 100.0 mm",
        ),
        (
            json!([first, beside]),
            json!({"count": 2, "thickness": 50}),
            "into each other",
        ),
        (json!([first, beside]), json!({"count": 3}), "one or two"),
        (
            json!([first, beside]),
            json!({"offset": 5}),
            "name it with `position`",
        ),
        (
            json!([first, beside]),
            json!({"count": 2, "position": "top"}),
            "either side",
        ),
        (json!([first, beside]), json!({"inset": 951}), "shorter"),
    ];
    let before = fingerprint(&session);
    for (elements, mut given, why) in cases {
        given["elements"] = elements;
        let error = run_err(&mut session, "joint.tongue", given.clone()).to_string();
        assert!(error.contains(why), "{given}: {error}");
        assert_eq!(fingerprint(&session), before, "{given}");
    }
}

fn unfit(session: &mut Session) -> Vec<String> {
    let found = run(session, "model.check", json!({"find": ["unfit"]}));
    let found = found.value["findings"].as_array().unwrap().iter();
    let text = |one: &Value| one["text"]["en"].as_str().unwrap().to_owned();
    found.map(text).collect()
}

/// Two panels of 2000 x 1000 x 100 with a tongue in the middle, so (100 - thickness) / 2 - clearance stay on both sides.
#[test]
fn a_tongue_that_leaves_too_little_wood_is_refused_or_told() {
    let cases = [
        (json!({"thickness": 100}), Err("saw a strip off")),
        (
            json!({"thickness": 98, "clearance": 1}),
            Err("saw a strip off"),
        ),
        // 8 are less than 42, and 25 are just enough.
        (
            json!({"thickness": 84}),
            Ok(Some("Only 8 mm of the panels")),
        ),
        (json!({"thickness": 50}), Ok(None)),
        // Even with the upper side it is meant to have nothing there; below it 40 stay for 30, or 20 for 40.
        (json!({"thickness": 60, "position": "top"}), Ok(None)),
        (
            json!({"thickness": 80, "position": "top"}),
            Ok(Some("Only 20 mm of the panels")),
        ),
    ];
    for (given, wanted) in cases {
        let mut session = real();
        let first = panel(&mut session, [0.0; 3], 2000.0, 1000.0);
        let second = panel(&mut session, [0.0, 1000.0, 0.0], 2000.0, 1000.0);
        let mut asked = given.clone();
        asked["elements"] = json!([first, second]);
        match wanted {
            Err(why) => {
                let error = run_err(&mut session, "joint.tongue", asked).to_string();
                assert!(error.contains(why), "{given}: {error}");
                assert_eq!(session.elements().len(), 2);
            }
            Ok(told) => {
                let notes = run(&mut session, "joint.tongue", asked).notes;
                let mut notes = notes.iter().map(|note| note.en.as_str());
                let found = notes.find(|note| note.contains("of the panels"));
                assert_eq!(found.is_some(), told.is_some(), "{given}: {found:?}");
                assert!(
                    found.unwrap_or("").contains(told.unwrap_or("")),
                    "{found:?}"
                );
                // It was drawn that way, so moving all of it says nothing more.
                let turn = json!({"elements": [first, second, 3], "about": "z", "centre": [0, 0, 0], "angle": 0.4});
                run(&mut session, "modify.rotate", turn);
                assert_eq!(unfit(&mut session), Vec::<String>::new(), "{given}");
            }
        }
    }
}

/// A panel grows away from its lower side, at 0. The tongue from 40 to 60 keeps its middle, at 50.
#[test]
fn a_tongue_that_leaves_too_little_wood_after_a_change_is_told_until_it_fits_again() {
    let thinner = |thickness: f64| (json!([1, 2]), json!({"thickness": thickness}));
    let thicker = |height: f64| (json!([3]), json!({"height": height}));
    let none = "nothing is left of the panel on one side";
    let cases = [
        (thinner(70.0), None, 20.0),
        (thinner(65.0), Some("only 5 mm of the panel"), 20.0),
        // The groove is open: 15 of the 20 lie in the panel.
        (thinner(55.0), Some(none), 15.0),
        (thicker(50.0), None, 50.0),
        (thicker(90.0), Some("only 5 mm of the panel"), 90.0),
        (thicker(100.0), Some(none), 100.0),
    ];
    for ((ids, size), told, deep) in cases {
        let mut session = real();
        let first = panel(&mut session, [0.0; 3], 2000.0, 1000.0);
        let second = panel(&mut session, [0.0, 1000.0, 0.0], 2000.0, 1000.0);
        let joint = lay(&mut session, &[first, second], json!({}));
        let joint = joint.value["joints"][0].clone();
        let mut change = size.clone();
        change["elements"] = ids;
        let notes = run(&mut session, "modify.section", change).notes;
        let says = |lines: &[String]| match told {
            Some(why) => lines.iter().any(|line| line.contains(why)),
            None => !lines.iter().any(|line| line.contains("of the panel")),
        };
        let notes: Vec<String> = notes.into_iter().map(|note| note.en).collect();
        assert!(says(&notes), "{size}: {notes:?}");
        // The joint stays, and takes what the tongue fills.
        let thickness = size["thickness"].as_f64().unwrap_or(100.0);
        let left = 2e6 * thickness - 50.0 * deep * 2000.0;
        assert_volume(&mut session, first, left);
        let turn = json!({"elements": [1, 2, 3], "about": "z", "centre": [0, 0, 0], "angle": 0.4});
        run(&mut session, "modify.rotate", turn);
        let found = unfit(&mut session);
        assert_eq!(
            found.len(),
            usize::from(told.is_some()),
            "{size}: {found:?}"
        );
        assert!(says(&found), "{size}: {found:?}");
        let dir = tempfile::tempdir().unwrap();
        let path = json!({"path": dir.path().join("tongue.frato")});
        run(&mut session, "file.save", path.clone());
        run(&mut session, "file.open", path);
        assert_eq!(unfit(&mut session), found, "{size}");
        // As it was, by hand.
        let back = json!({"elements": [1, 2], "thickness": 100});
        run(&mut session, "modify.section", back);
        let back = json!({"elements": [3], "height": 20});
        run(&mut session, "modify.section", back);
        assert_eq!(unfit(&mut session), Vec::<String>::new(), "{size}");
        // Clearance that takes too much is told as well, until it is taken back.
        for (clearance, why) in [
            (30, None),
            (35, Some("only 5 mm of the panel")),
            (40, Some(none)),
            (0, None),
        ] {
            let params = json!({"joint": joint, "params": {"clearance": clearance}});
            let notes = run(&mut session, "joint.edit", params).notes;
            let is_told = |own: &str| notes.iter().any(|note| note.en.contains(own));
            assert!(why.is_none_or(is_told), "{clearance}: {notes:?}");
            let found = unfit(&mut session);
            assert_eq!(found.len(), usize::from(why.is_some()), "{found:?}");
        }
    }
}

/// Turned away from the other panel, the second one has no groove any more although the tongue still stands in it.
#[test]
fn a_tongue_that_lost_one_of_its_grooves_is_told_until_it_fits_again() {
    let mut session = real();
    let first = panel(&mut session, [0.0; 3], 2000.0, 900.0);
    let second = panel(&mut session, [0.0, 900.0, 0.0], 2000.0, 1250.0);
    lay(&mut session, &[first, second], json!({}));
    let turn = |angle: f64| json!({"elements": [second], "about": "z", "centre": [0, 0, 0], "angle": angle});
    let why = "takes no wood from one of its timbers any more";
    let notes = run(&mut session, "modify.rotate", turn(0.4)).notes;
    assert!(notes.iter().any(|note| note.en.contains(why)), "{notes:?}");
    assert_volume(&mut session, second, 2e6 * 125.0);
    let found = unfit(&mut session);
    assert!(found.len() == 1 && found[0].contains(why), "{found:?}");
    run(&mut session, "modify.rotate", turn(-0.4));
    assert_eq!(unfit(&mut session), Vec::<String>::new());
}

/// A tongue lies from 40 to 60 in panels of 100, or a rebate is there. Nothing goes through it.
#[test]
fn what_is_in_a_seam_already_is_not_cut_through() {
    let mut session = real();
    let first = panel(&mut session, [0.0; 3], 2000.0, 1000.0);
    let second = panel(&mut session, [0.0, 1000.0, 0.0], 2000.0, 1000.0);
    let there = lay(&mut session, &[first, second], json!({})).value["joints"][0].clone();
    let before = fingerprint(&session);
    for (id, mut asked) in [
        ("joint.tongue", json!({"position": "top", "offset": 30})),
        (
            "joint.tongue",
            json!({"position": "top", "offset": 19.5, "clearance": 1}),
        ),
        ("joint.rebate", json!({})),
    ] {
        asked["elements"] = json!([first, second]);
        let why = run_err(&mut session, id, asked.clone()).to_string();
        assert!(
            why.contains(&format!("joint #{there} is there")),
            "{asked}: {why}"
        );
        assert_eq!(fingerprint(&session), before, "{asked}");
    }
    // Side by side there is room for two more: 10 to 30 and 70 to 90.
    let more = json!({"count": 2, "offset": 10});
    assert_eq!(tongues(&lay(&mut session, &[first, second], more)).len(), 2);
    assert_volume(&mut session, first, 2e8 - 3.0 * 2e6);
    // Across their end one ends before the first of them: 1000 less half of its width.
    let end = panel(&mut session, [2000.0, 0.0, 0.0], 500.0, 2000.0);
    let across = tongues(&lay(&mut session, &[first, end], json!({})));
    let by_hand = [[1950.0, 0.0, 40.0], [2050.0, 950.0, 60.0]];
    assert_eq!(reach(&mut session, across[0]), by_hand);

    let mut session = real();
    let first = panel(&mut session, [0.0; 3], 2000.0, 1000.0);
    let second = panel(&mut session, [0.0, 1000.0, 0.0], 2000.0, 1000.0);
    let both = json!({"elements": [first, second]});
    run(&mut session, "joint.rebate", both.clone());
    for id in ["joint.tongue", "joint.rebate"] {
        let why = run_err(&mut session, id, both.clone()).to_string();
        assert!(why.contains("a rebate already, joints #1 and #2"), "{why}");
    }
}

/// A rail lies in the upper side of a panel and of a bearer, both 100 thick, with its middle at 80. Made 70 high it goes
/// from 45 to 115 and takes 55 of the 100 of the bearer, whatever the panel says.
#[test]
fn a_rail_too_deep_in_a_bearer_is_told_beside_a_panel_too() {
    for is_beside in [false, true] {
        let mut session = real();
        let bearer = beam(
            &mut session,
            [-100.0, 1000.0, 0.0],
            [-100.0, 0.0, 0.0],
            100.0,
            100.0,
        );
        let mut hosts = vec![bearer];
        if is_beside {
            hosts.push(panel(&mut session, [0.0; 3], 2000.0, 1000.0));
        }
        let rail = beam(
            &mut session,
            [-150.0, 400.0, 60.0],
            [1000.0, 400.0, 60.0],
            20.0,
            40.0,
        );
        let notch = json!({"hosts": hosts, "guests": [rail]});
        run(&mut session, "joint.notch", notch);
        let higher = json!({"elements": [rail], "height": 70});
        run(&mut session, "modify.section", higher);
        let found = unfit(&mut session);
        assert_eq!(found.len(), 1, "{is_beside}: {found:?}");
        assert!(
            found[0].contains("55.0 mm deep in 100.0 mm"),
            "{is_beside}: {found:?}"
        );
    }
}
