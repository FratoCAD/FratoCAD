//! An outline from measured lengths and diagonals (`docs/specs/as-measured.md`, sections 2A and 6).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use common::*;
use frato_command::{CommandError, CommandHost, Outcome};
use frato_geom::DVec2;
use frato_session::Session;
use serde_json::{Value, json};

const SIDES: &str = "5200; 4071; 5177; 3981";
const BOTH: &str = "1-3: 6555; 2-4: 6590";

fn outline(outcome: &Outcome, key: &str) -> Vec<DVec2> {
    let points = outcome.value[key].as_array().unwrap().iter();
    let at = |point: &Value, axis: usize| point[axis].as_f64().unwrap();
    points.map(|p| DVec2::new(at(p, 0), at(p, 1))).collect()
}

fn notes(outcome: &Outcome) -> Vec<&str> {
    outcome.notes.iter().map(|note| note.en.as_str()).collect()
}

/// The lengths come from a tape and the corners by hand, x3 = (a² + d² - b²) / 2a over side 1 and corner 4 likewise over the
/// diagonal. The spread ones were found a second time by another way, see section 6. All in mm.
#[test]
fn an_outline_has_the_corners_worked_out_by_hand() {
    let kept = [[0.0, 0.0], [5200.0, 0.0], [5138.0, 4070.5], [-38.2, 3980.8]];
    let spread = [[0.0, 0.0], [5202.1, 0.0], [5133.3, 4072.1], [-45.0, 3982.4]];
    let longer = "Diagonal 2-4 is 10.8 longer than the other lengths make it.";
    let evenly = format!("{longer} This is spread over all lengths; none is off by more than 2.7.");
    let at_4 = format!("{longer} This is left at corner 4.");
    // An L: 6000 and 5000 long, 2000 and 2500 deep. All diagonals from the inner corner 4 run inside: 4-1 = √(2500² + 2000²),
    // 4-2 = √(3500² + 2000²), 4-6 = √(2500² + 3000²). Area 6 · 2 + 2.5 · 3 = 19.5.
    let l = [
        [0.0, 0.0],
        [6000.0, 0.0],
        [6000.0, 2000.0],
        [2500.0, 2000.0],
        [2500.0, 5000.0],
        [0.0, 5000.0],
    ];
    // Begun at corner 2, two of the diagonals from the first corner run outside: 1-4 = √(3500² + 5000²), 1-5 = √(6000² + 5000²).
    // The lengths fit other outlines as well, the corner that points into the room decides.
    let l_from_2 = [
        [0.0, 0.0],
        [2000.0, 0.0],
        [2000.0, 3500.0],
        [5000.0, 3500.0],
        [5000.0, 6000.0],
        [0.0, 6000.0],
    ];
    let l_sides = "6000 2000 3500 3000 2500 5000";
    // An arrow head: corner 3 at (1000; 1000) points inwards, 1-3 = 1000 · √2, sides 2 and 3 are √(3000² + 1000²). 2-4 runs
    // outside, so nothing is proposed for a check. Area 4000 · 1000 / 2 · 2 = 4.
    let arrow = [[0.0, 0.0], [4000.0, 0.0], [1000.0, 1000.0], [0.0, 4000.0]];
    // 5000 x 4000 inside walls of 300: 5600 x 4600 outside, both diagonals √(5600² + 4600²) = 7247.07.
    let inside = [
        [300.0, 300.0],
        [5300.0, 300.0],
        [5300.0, 4300.0],
        [300.0, 4300.0],
    ];
    let unchecked = "No length checks this outline.";
    let cases: Vec<(Value, &[[f64; 2]], f64, String)> = vec![
        (
            json!({"sides": SIDES, "diagonals": BOTH, "misfit": "keep"}),
            &kept,
            20.89,
            at_4,
        ),
        (
            json!({"sides": SIDES, "diagonals": BOTH}),
            &spread,
            20.9,
            evenly,
        ),
        (
            json!({"sides": "5200;4071 ; 5177mm; 3981 mm;", "diagonals": "3-1 = 6555"}),
            &kept,
            20.89,
            format!("{unchecked} Another diagonal, 2-4, would."),
        ),
        (
            json!({"sides": l_sides, "diagonals": "1-4: 3201,56; 2-4: 4031,13; 4-6: 3905,12"}),
            &l,
            19.5,
            format!("{unchecked} Another diagonal, 1-3, would."),
        ),
        (
            json!({"sides": "2000; 3500; 3000; 2500; 5000; 6000", "inward": "3",
                "diagonals": "1-3: 4031,13; 1-4: 6103,28; 1-5: 7810,25"}),
            &l_from_2,
            19.5,
            format!("{unchecked} Another diagonal, 2-6, would."),
        ),
        (
            json!({"sides": "4000; 3162,28; 3162,28; 4000", "diagonals": "1-3: 1414,21"}),
            &arrow,
            4.0,
            unchecked.to_owned(),
        ),
        (
            json!({"sides": "3000; 4000; 5000"}),
            &[[0.0, 0.0], [3000.0, 0.0], [3000.0, 4000.0]],
            6.0,
            unchecked.to_owned(),
        ),
        (
            json!({"sides": "5600; 4600; 5600; 4600", "diagonals": "1-3: 7247,07; 2-4: 7247,07",
                "measured": "outside", "thickness": 300}),
            &inside,
            20.0,
            String::new(),
        ),
    ];
    for (params, corners, area, note) in cases {
        for degrees in [0.0_f64, 23.0] {
            let way = DVec2::from_angle(degrees.to_radians());
            let at = DVec2::new(1000.0, -2000.0) * degrees.signum() * degrees.min(1.0);
            let mut own = params.clone();
            own["at"] = json!([at.x, at.y, 100.0]);
            own["direction"] = json!([way.x * 7.0, way.y * 7.0, 0]);
            let outcome = run(&mut session(), "survey.outline", own.clone());
            let found = outline(&outcome, "outline");
            assert_eq!(found.len(), corners.len(), "{own}");
            for (found, by_hand) in found.iter().zip(corners) {
                let by_hand = at + way.rotate(DVec2::from_array(*by_hand));
                assert!(
                    found.distance(by_hand) < 0.1,
                    "{own}: {found} is not {by_hand}"
                );
            }
            assert_eq!(outcome.value["area"], json!(area), "{own}");
            assert_eq!(outcome.value["outline"][0][2], json!(100.0));
            assert_eq!(notes(&outcome).join(" "), note, "{own}");
        }
    }
}

/// Section 6: how far each length is off in the end, and the diagonal before. Measured the other way round, the same house
/// is its mirror image: the lengths between its corners and what they are off stay.
#[test]
fn what_does_not_fit_is_said_for_each_length() {
    let off = |outcome: &Outcome, key: &str| -> Vec<(u64, u64, f64)> {
        let own = outcome.value[key].as_array().unwrap().iter();
        let of = own.map(|own| {
            let end = |key: &str| own[key].as_u64().unwrap();
            (end("from"), end("to"), own["off"].as_f64().unwrap())
        });
        of.collect()
    };
    let close = |found: Vec<(u64, u64, f64)>, by_hand: &[(u64, u64, f64)]| {
        let same = |(a, b): (&(u64, u64, f64), &(u64, u64, f64))| {
            (a.0, a.1) == (b.0, b.1) && (a.2 - b.2).abs() < 0.06
        };
        assert!(
            found.len() == by_hand.len() && found.iter().zip(by_hand).all(same),
            "{found:?} is not {by_hand:?}"
        );
    };
    let there = json!({"sides": SIDES, "diagonals": BOTH});
    let there = run(&mut session(), "survey.outline", there);
    close(off(&there, "misfit"), &[(2, 4, 10.8)]);
    let sides = [(1, 2, -2.1), (2, 3, -1.6), (3, 4, -2.1), (1, 4, -1.7)];
    let left: Vec<_> = sides
        .into_iter()
        .chain([(1, 3, 2.7), (2, 4, 2.7)])
        .collect();
    close(off(&there, "left"), &left);

    // A sound survey of a long corridor: against the other lengths a short side is off by 30, as every small error shows
    // there, the diagonals only by 7.
    let corridor =
        json!({"sides": "10000; 2400; 10000; 2400", "diagonals": "1-3: 10291; 2-4: 10284"});
    let corridor = run(&mut session(), "survey.outline", corridor);
    assert!(off(&corridor, "left").iter().all(|own| own.2.abs() < 1.8));
    // Section 6 with 6605 for 2-4, 26 longer than the others make it: side 2-3 is off by 43 against its others, over its 1 %,
    // but 2-4 explains the misfit best, and 26 is within its 66.
    let wide = json!({"sides": SIDES, "diagonals": "1-3: 6555; 2-4: 6605"});
    run(&mut session(), "survey.outline", wide);

    let back = json!({"sides": "3981; 5177; 4071; 5200", "diagonals": BOTH});
    let back = run(&mut session(), "survey.outline", back);
    close(off(&back, "misfit"), &[(2, 4, 10.8)]);
    let (there, back) = (outline(&there, "corners"), outline(&back, "corners"));
    let same = [0, 3, 2, 1];
    for a in 0..4 {
        for b in 0..a {
            let lengths = [
                there[a].distance(there[b]),
                back[same[a]].distance(back[same[b]]),
            ];
            assert!(
                (lengths[0] - lengths[1]).abs() < 0.01,
                "{a} {b}: {lengths:?}"
            );
        }
    }
}

#[test]
fn lengths_that_give_no_outline_are_refused_with_the_reason() {
    let square = "4000; 4000; 4000; 4000";
    let five = "4000; 4000; 4000; 4000; 4000";
    // Of 2-4 other lengths make 6579, see above.
    let cases = [
        (
            five,
            "1-3: 6500",
            "5 corners need 2 diagonals that do not cross, 1 is given. Measure 1-4 as well. Each has to run inside the room; if a corner points into it, measure from that corner.",
        ),
        (
            five,
            "1-3: 6500; 2-4: 6500",
            "5 corners need 2 diagonals that do not cross. Of the 2 given only 1 can count, the others cross. Measure 1-4 as well.",
        ),
        (square, "", "4 corners need a diagonal. Measure 1-3."),
        (
            SIDES,
            "1-3: 9500",
            "5200, 4071 and 9500 make no triangle: 5200 and 4071 together are only 9271. Check side 1, side 2 and diagonal 1-3.",
        ),
        (
            "2000; 3000; 3000; 4000",
            "1-3: 5000",
            "2000, 3000 and 5000 make no triangle: 2000 and 3000 together are 5000 as well, so these three corners lie in one line. Check side 1, side 2 and diagonal 1-3.",
        ),
        (
            SIDES,
            "1-3: 6555; 2-4: 6950",
            "Diagonal 2-4 is measured as 6950, the other lengths make it 6579. That is too much for a tape. Which length is wrong does not follow for certain: measure this diagonal again first, then the other diagonal, then the sides.",
        ),
        // Off by 211 only, of which spreading leaves 54.
        (
            SIDES,
            "1-3: 6555; 2-4: 6790",
            "Diagonal 2-4 is measured as 6790, the other lengths make it 6579.",
        ),
        // A long wall with a slight kink: 1-3 cannot tell where corner 2 is, 2-4 can.
        (
            "4000; 4000; 4000; 8000; 4000",
            "1-3: 8002; 1-4: 8944",
            "4000 and 4000 together are only 8000. Check side 1, side 2 and diagonal 1-3. If these corners really lie nearly in one line, measure 2-4 as well.",
        ),
        (
            "6000; 4031; 3905; 5000",
            "2-4: 7810",
            "These lengths fit two outlines: corner 3 points into the room or not. Measure 1-3 as well, or name the corners that point into the room: inward=3, or inward=0 for none.",
        ),
        (
            "2000; 3500; 3000; 2500; 5000; 6000",
            "1-3: 4031; 1-4: 6103; 1-5: 7810",
            "These lengths fit several outlines: it is open which of the corners 2, 3 and 4 point into the room. Measure 2-6 as well, or name the corners that point into the room: for example inward=2, or inward=0 for none.",
        ),
        // Seven triangles with corners of 60 degrees around corner 1 are more than a whole turn.
        (
            "4000; 4000; 4000; 4000; 4000; 4000; 4000; 4000; 4000",
            "1-3: 4000; 1-4: 4000; 1-5: 4000; 1-6: 4000; 1-7: 4000; 1-8: 4000",
            "Side 7 crosses side 1. Diagonals have to run inside the room, and the corners count counter-clockwise.",
        ),
        (square, "1-3", "write each diagonal with its two corners"),
        (
            square,
            "1-3: NaN",
            "write each diagonal with its two corners",
        ),
        (
            square,
            "0-3: 5000",
            "there is no corner 0, the outline has 4",
        ),
        (
            square,
            "1-99999999999999999999: 5000",
            "write each diagonal with its two corners",
        ),
        (square, "1-4: 5000", "1-4 is no diagonal"),
        (square, "2-2: 5000", "2-2 is no diagonal"),
        (
            square,
            "1-3: 5000; 3-1: 5000",
            "diagonal 1-3 is given twice",
        ),
        (
            square,
            "1-3: 1e300",
            "a length has to lie between 100 and 100000 mm",
        ),
        ("4000; -4000; 4000; 4000", "1-3: 5000", "side 2 is -4000;"),
        ("4000; 0; 4000; 4000", "1-3: 5000", "side 2 is 0;"),
        (
            "4000; inf; 4000; 4000",
            "1-3: 5000",
            "write the lengths with semicolons",
        ),
        ("4000; viertausend", "", "write the lengths with semicolons"),
        (
            "4000; 4000",
            "",
            "an outline has 3 to 24 sides, 2 are given",
        ),
        ("", "", "an outline has 3 to 24 sides, 0 are given"),
    ];
    for (sides, diagonals, reason) in cases {
        let mut s = session();
        let before = fingerprint(&s);
        let params = json!({"sides": sides, "diagonals": diagonals, "height": 2500});
        let told = match run_err(&mut s, "survey.outline", params) {
            CommandError::Refused(told) => told,
            CommandError::BadParameter { message, .. } => message,
            other => panic!("{sides} {diagonals}: {other:?}"),
        };
        assert!(
            told.en.contains(reason),
            "{sides} | {diagonals}: {}",
            told.en
        );
        assert!(
            fingerprint(&s) == before && s.aids().is_empty(),
            "{sides} | {diagonals}"
        );
    }
    let refused = [
        (
            json!({"measured": "outside"}),
            "need the thickness of the walls",
        ),
        (
            json!({"measured": "outside", "thickness": 2100}),
            "leave no room inside",
        ),
        (json!({"direction": [0, 0, 1]}), "straight up or down"),
        (json!({"inward": "5"}), "there is no corner 5"),
        (json!({"inward": "0; 3"}), "there is no corner 0"),
        (json!({"inward": "3, 3"}), "corner 3 is given twice"),
        (json!({"inward": "1; 2; 3; 4"}), "that leaves 1 here"),
        (
            json!({"inward": "drei"}),
            "write the numbers of the corners",
        ),
        (json!({"at": [1.0e9, 0, 0]}), "too far out"),
    ];
    for (mut params, reason) in refused {
        params["sides"] = json!(SIDES);
        params["diagonals"] = json!(BOTH);
        match run_err(&mut session(), "survey.outline", params) {
            CommandError::BadParameter { message, .. } => assert!(message.en.contains(reason)),
            other => panic!("{reason}: {other:?}"),
        }
    }
}

/// Every length counts the same, whatever is typed first: the outline comes from the diagonals that the others fit best, and a
/// triangle that is nearly flat does not settle it. The kink is off the line of the wall by 20 and 60, no length by more than
/// 3 mm; with 1-3 too long for its triangle in the first.
#[test]
fn an_outline_is_the_same_from_every_corner_and_in_every_order() {
    let l = vec![
        [0.0, 0.0],
        [6000.0, 0.0],
        [6000.0, 2000.0],
        [2500.0, 2000.0],
        [2500.0, 5000.0],
        [0.0, 5000.0],
    ];
    let kink = |off: f64| {
        vec![
            [0.0, 0.0],
            [4000.0, -off],
            [8000.0, 0.0],
            [8000.0, 4000.0],
            [0.0, 4000.0],
        ]
    };
    // Corners, area, how far off a distance may be, and what the tape was off, for the sides and then the diagonals.
    type Case = (Vec<[f64; 2]>, f64, f64, &'static [f64]);
    let cases: [Case; 3] = [
        (l, 19.5, 1.0, &[0.0]),
        (
            kink(20.0),
            32.08,
            20.0,
            &[3.0, -2.0, 1.0, 2.0, -3.0, 3.0, 2.0, -2.0, 3.0, -2.0],
        ),
        (
            kink(60.0),
            32.24,
            20.0,
            &[-2.0, 3.0, -1.0, -2.0, 2.0, -3.0, -1.0, 3.0, -2.0, 3.0],
        ),
    ];
    for (corners, area, within, errors) in cases {
        let count = corners.len();
        let at = |corner: usize| DVec2::from_array(corners[corner % count]);
        let pairs = (0..count).flat_map(|a| (a + 2..count).map(move |b| (a, b)));
        let sides = (0..count).map(|a| (a, (a + 1) % count));
        let taped: Vec<(usize, usize, f64)> = sides
            .chain(pairs.filter(|pair| *pair != (0, count - 1)))
            .zip(errors.iter().cycle())
            .map(|((a, b), off)| (a, b, (at(a).distance(at(b)) + off).round()))
            .collect();
        let (sides, diagonals) = taped.split_at(count);
        let mut first: Option<Vec<DVec2>> = None;
        for start in 0..count {
            // Corner `start` is called 1.
            let name = |corner: usize| (corner + count - start) % count + 1;
            let sides = sides.iter().cycle().skip(start).take(count);
            let sides: Vec<String> = sides.map(|own| own.2.to_string()).collect();
            let mut written: Vec<String> = diagonals
                .iter()
                .map(|(a, b, length)| format!("{}-{}: {length}", name(*a), name(*b)))
                .collect();
            for order in 0..3 {
                match order {
                    0 => {}
                    1 => written.reverse(),
                    _ => written.rotate_left(count / 2),
                }
                let params = json!({"sides": sides.join("; "), "diagonals": written.join("; ")});
                let outcome = run(&mut session(), "survey.outline", params.clone());
                let mut found = outline(&outcome, "outline");
                found.rotate_right(start);
                let first = first.get_or_insert_with(|| found.clone());
                for a in 0..count {
                    for b in 0..a {
                        let own = found[a].distance(found[b]);
                        let by_hand = at(a).distance(at(b));
                        assert!((own - by_hand).abs() < within, "{params}: {a} {b}: {own}");
                        let same = first[a].distance(first[b]);
                        assert!(
                            (own - same).abs() < 0.001,
                            "{params}: {a} {b}: {own}, {same}"
                        );
                    }
                }
                let off = outcome.value["area"].as_f64().unwrap() - area;
                assert!(off.abs() < 0.06, "{params}: {off}");
            }
        }
    }
}

/// People separate the diagonals in more than one way; the comma in a number stays one.
#[test]
fn diagonals_are_read_however_they_are_separated() {
    for diagonals in [
        "1-3: 6555, 2-4: 6590",
        "1-3: 6555 2-4: 6590",
        "1-3 6555; 2-4 6590",
        "3 - 1 = 6555,0 mm, 2–4: 6590,0mm",
    ] {
        let params = json!({"sides": SIDES, "diagonals": diagonals});
        let left = run(&mut session(), "survey.outline", params).value["left"].clone();
        let taped: Vec<f64> = left.as_array().unwrap()[4..]
            .iter()
            .map(|own| own["measured"].as_f64().unwrap())
            .collect();
        assert_eq!(taped, [6555.0, 6590.0], "{diagonals}");
    }
}

/// As many corners and diagonals as it takes, the ones that settle it last: the corners of a circle of 10 m come out again.
#[test]
fn the_largest_survey_comes_out_on_its_circle() {
    let at =
        |corner: usize| DVec2::from_angle(corner as f64 * std::f64::consts::TAU / 24.0) * 1.0e4;
    let length = |a: usize, b: usize| at(a).distance(at(b % 24)).round();
    let sides: Vec<String> = (0..24).map(|a| length(a, a + 1).to_string()).collect();
    let pairs = (0..24).flat_map(|a| (a + 2..24).map(move |b| (a, b)));
    let pairs = pairs.filter(|pair| *pair != (0, 23));
    let mut all: Vec<String> = pairs
        .map(|(a, b)| format!("{}-{}:{}", a + 1, b + 1, length(a, b)))
        .collect();
    all.reverse();
    let params = json!({"sides": sides.join(";"), "diagonals": all.join(";")});
    let found = outline(&run(&mut session(), "survey.outline", params), "corners");
    for a in 0..24 {
        for b in 0..a {
            let off = found[a].distance(found[b]) - at(a).distance(at(b));
            assert!(off.abs() < 1.0, "{a} {b}: {off}");
        }
    }
}

/// The walls are the same as if somebody had drawn them one after the other, but in one step. The answer gives the outline
/// that a floor takes, and a room as large as the outline.
#[test]
fn walls_of_a_survey_are_ordinary_walls() {
    let mut s = session();
    let params = json!({"sides": SIDES, "diagonals": BOTH, "height": 2480, "at": [100, 200, 300]});
    let outcome = run(&mut s, "survey.outline", params);
    assert_eq!(outcome.value["walls"], json!([1, 2, 3, 4]));
    let corners = outcome.value["outline"].as_array().unwrap().clone();

    let mut by_hand = session();
    for (start, end) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        let wall = json!({"start": start, "end": end, "height": 2480});
        run(&mut by_hand, "wall.create", wall);
    }
    assert_eq!(parts(&s), parts(&by_hand));

    let rooms = run(&mut s, "room.name", json!({})).value["rooms"].clone();
    assert_eq!(rooms.as_array().unwrap().len(), 1, "{rooms}");
    assert_eq!(rooms[0]["area"], outcome.value["area"]);

    let floor = json!({"outline": corners, "height": 2780});
    run(&mut s, "floor.create", floor);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!((s.elements().len(), s.constructions().len()), (0, 0));

    // Without a height there are lines, one for each side. Walls drawn thinner than they are measured are told.
    let lines = run(
        &mut s,
        "survey.outline",
        json!({"sides": SIDES, "diagonals": BOTH}),
    );
    assert_eq!(lines.value["aids"], json!([1, 2, 3, 4]));
    assert_eq!((s.aids().len(), s.elements().len()), (4, 0));
    let thick = json!({"sides": SIDES, "diagonals": BOTH, "height": 2480, "build_up": "frame",
        "measured": "outside", "thickness": 365});
    let told = run(&mut s, "survey.outline", thick);
    let drawn_thin = "The walls are 365 thick and drawn 160 thick by their build-up.";
    assert!(
        notes(&told).iter().any(|note| note.starts_with(drawn_thin)),
        "{:?}",
        told.notes
    );
}

/// The parts without their numbers: a wall that gets a neighbour later has its timbers numbered in another order.
fn parts(session: &Session) -> Vec<String> {
    let own = drawn(session).into_iter().map(|mut part| {
        part.id = 0;
        format!("{part:?}")
    });
    let mut own: Vec<String> = own.collect();
    own.sort_unstable();
    own
}

fn session() -> Session {
    Fake::session().0
}
