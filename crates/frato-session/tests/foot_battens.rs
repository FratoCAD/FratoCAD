//! The timber beside the bottom plate that holds a wall on its floor, through the public interface. The numbers are those
//! worked out by hand in `docs/specs/element-screws.md`, section 11.6.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use common::*;
use frato_command::{CommandHost, Outcome};
use frato_session::Session;
use serde_json::{Value, json};

const GROUP: &str = "Mein Haus";
const OUTER: &str = "platte 15 OSB; ständer 160";
/// The raw floor: joists of 240 from height 0 and a sheet of 22.
const RAW: f64 = 262.0;

fn says(outcome: &Outcome, part: &str) -> bool {
    outcome.notes.iter().any(|note| note.de.contains(part))
}

fn floor(session: &mut Session, above: &str) {
    let floor = json!({"outline": [[-1000, -1000, 0], [7000, -1000, 0], [7000, 5000, 0], [-1000, 5000, 0]], "height": 0,
        "measure": "bottom", "joist_height": 240, "above": above, "lift_above": false});
    run(session, "floor.create", floor);
}

fn wall(session: &mut Session, from: [f64; 3], to: [f64; 3], more: Value) -> u64 {
    let mut wall = json!({"start": from, "end": to, "height": 2700});
    let more = more.as_object().unwrap().clone();
    wall.as_object_mut().unwrap().extend(more);
    made(&run(session, "wall.create", wall), "wall")
}

/// Puts a rule with these values into the group of the test, which wall 1 gives, and lets the wall have it.
fn rule(session: &mut Session, wall: u64, more: Value) -> Outcome {
    if session
        .detail_groups()
        .iter()
        .all(|own| own.name.de != GROUP)
    {
        run(session, "detail.save", json!({"name": GROUP, "wall": wall}));
    }
    let mut foot = json!({"name": GROUP, "situation": "foot"});
    let more = more.as_object().unwrap().clone();
    foot.as_object_mut().unwrap().extend(more);
    let said = run(session, "detail.rule", foot);
    let own = json!({"wall": wall, "details": GROUP});
    let mut now = run(session, "wall.edit", own);
    now.notes.extend(said.notes);
    now
}

/// A wall of 6 m along X on a floor with a sheet, its inner face at y = 0 and the room beyond, with the timber.
fn on_floor(base: f64) -> Session {
    let (mut s, _) = Fake::session();
    stand(&mut s, base);
    s
}

fn stand(s: &mut Session, base: f64) {
    floor(s, "platte 22");
    let more = json!({"layers": OUTER});
    wall(s, [0.0, 0.0, base], [6000.0, 0.0, base], more);
    rule(s, 1, json!({"foot_batten": "60x60"}));
}

fn door(session: &mut Session, wall: u64, position: f64, width: f64) -> u64 {
    let door = json!({"wall": wall, "position": position, "width": width, "kind": "door"});
    made(&run(session, "wall.opening", door), "opening")
}

/// The timbers with their boxes in the world, in tenths, in the order of their numbers.
fn battens(session: &Session) -> Vec<(u64, [f64; 3], [f64; 3])> {
    let all = session.elements().into_iter();
    let own = all.filter(|own| own.name == "Anschlagholz");
    let round = |corner: [f64; 3]| corner.map(|x| (x * 10.0).round() / 10.0 + 0.0);
    own.map(|own| {
        let place = session.place(own.id).unwrap();
        (own.id, round(place.low), round(place.high))
    })
    .collect()
}

/// From where to where they lie along X, sorted.
fn along(session: &Session) -> Vec<(f64, f64)> {
    let own = battens(session).into_iter();
    let mut own: Vec<_> = own.map(|(_, low, high)| (low[0], high[0])).collect();
    own.sort_by(|a, b| a.0.total_cmp(&b.0));
    own
}

fn lengths(session: &Session) -> Vec<f64> {
    let all = session.elements().into_iter();
    let own = all.filter(|own| own.name == "Anschlagholz");
    let mut own: Vec<f64> = own.map(|own| (own.length * 10.0).round() / 10.0).collect();
    own.sort_by(f64::total_cmp);
    own
}

/// Cases 1, 4 and 6: what lies beside the wall with a door, an inner wall and a second door.
#[test]
fn it_lies_on_the_raw_floor_between_what_ends_it() {
    let mut s = on_floor(RAW);
    door(&mut s, 1, 2000.0, 1010.0);
    let own = battens(&s);
    let boxes: Vec<_> = own.iter().map(|(_, low, high)| (*low, *high)).collect();
    assert_eq!(
        boxes,
        [
            ([0.0, 0.0, 262.0], [2000.0, 60.0, 322.0]),
            ([3010.0, 0.0, 262.0], [6000.0, 60.0, 322.0]),
        ]
    );
    // Below a window it goes on.
    let window = json!({"wall": 1, "position": 3500, "width": 1000, "kind": "window", "sill": 900});
    run(&mut s, "wall.opening", window);
    assert_eq!(along(&s), [(0.0, 2000.0), (3010.0, 6000.0)]);
    run(&mut s, "edit.undo", json!({}));

    let inner = json!({"layers": "ständer 100", "side": "right"});
    let (from, to) = ([4500.0, 0.0, RAW], [4500.0, 3000.0, RAW]);
    wall(&mut s, from, to, inner);
    let three = [(0.0, 2000.0), (3010.0, 4500.0), (4600.0, 6000.0)];
    assert_eq!(along(&s), three);
    run(&mut s, "edit.undo", json!({}));

    // At 45 degrees the wall is 141.42 wide along the timber and goes on by 60 while it crosses it.
    let inner = json!({"layers": "ständer 100", "side": "right"});
    let (from, to) = ([4500.0, 0.0, RAW], [6500.0, 2000.0, RAW]);
    wall(&mut s, from, to, inner);
    let three = [(0.0, 2000.0), (3010.0, 4500.0), (4701.4, 6000.0)];
    assert_eq!(along(&s), three);
    run(&mut s, "edit.undo", json!({}));

    // 390 of plate between two doors are too short for two screws, 400 are not.
    for (position, pieces) in [(3400.0, 2), (3410.0, 3)] {
        let door = json!({"wall": 1, "position": position, "width": 1000, "kind": "door"});
        let said = run(&mut s, "wall.opening", door);
        let is_named = says(
            &said,
            "An 1 Stelle neben der Schwelle ist kein Platz für ein Anschlagholz mit zwei Schrauben, dort liegt also keines: Wand 1 (390). Nötig sind 396 mm.",
        );
        assert_eq!(
            (along(&s).len(), is_named),
            (pieces, pieces == 2),
            "{said:?}"
        );
        run(&mut s, "edit.undo", json!({}));
    }
}

/// Case 5, with the wall drawn both ways and on both sides of its line.
#[test]
fn one_goes_through_at_the_corner_of_a_room() {
    for is_turned in [false, true] {
        let (mut s, _) = Fake::session();
        floor(&mut s, "platte 22");
        let corners = [[0.0, 4000.0, RAW], [0.0, 0.0, RAW], [6000.0, 0.0, RAW]];
        // The first wall runs through and is the long one.
        for (from, to) in [(corners[1], corners[2]), (corners[0], corners[1])] {
            let mut more = json!({"layers": OUTER, "side": "right"});
            let (from, to) = if is_turned {
                more["side"] = json!("left");
                (to, from)
            } else {
                (from, to)
            };
            if from[1] == to[1] {
                more["runs_through"] = json!(true);
            }
            wall(&mut s, from, to, more);
        }
        rule(&mut s, 1, json!({"foot_batten": "60x60"}));
        run(&mut s, "wall.edit", json!({"wall": 2, "details": GROUP}));
        assert_eq!(lengths(&s), [3940.0, 6000.0], "{is_turned}");
        for (id, low, _) in battens(&s) {
            // Both in the room, and none in the other.
            assert!(low[0] >= 0.0 && low[1] >= 0.0, "{id}: {low:?}");
        }
        run(&mut s, "edit.select", json!({"mode": "all"}));
        run(&mut s, "modify.rotate", json!({"angle": 23}));
        assert_eq!(lengths(&s), [3940.0, 6000.0]);
    }
}

/// Walls that are not joined to this one, at any height and also without touching it, end it as the others do, and no two
/// timbers cross.
#[test]
fn walls_beside_it_end_it_whether_they_are_joined_or_not() {
    // A lining 20 in front of the wall, with its own plate from 3500 to 5500.
    let mut s = on_floor(RAW);
    door(&mut s, 1, 2000.0, 1010.0);
    let lining = json!({"layers": "ständer 100", "side": "left", "height": 1200});
    let (from, to) = ([3500.0, 20.0, RAW], [5500.0, 20.0, RAW]);
    wall(&mut s, from, to, lining);
    let three = [(0.0, 2000.0), (3010.0, 3500.0), (5500.0, 6000.0)];
    assert_eq!(along(&s), three);
    // Above the timber it is in nobody's way.
    run(&mut s, "wall.edit", json!({"wall": 2, "base": RAW + 60.0}));
    assert_eq!(along(&s), [(0.0, 2000.0), (3010.0, 6000.0)]);

    // An inner wall of 125 that begins 30 in front of the wall, and one that stands on the screed. Its timber lies left of
    // it and butts against that of wall 1: at the sheet, or at the framing where no sheet reaches down to it.
    for (above, y, base, face, own) in [
        (
            "platte 22",
            30.0,
            RAW,
            3000.0,
            vec![(0.0, 3000.0), (3125.0, 6000.0)],
        ),
        (
            "platte 22; dämmung 40; platte 50 Estrich",
            0.0,
            352.0,
            3012.5,
            vec![(0.0, 6000.0)],
        ),
    ] {
        let mut s = on_floor(RAW);
        run(&mut s, "floor.frame", json!({"floor": 1, "above": above}));
        run(&mut s, "wall.edit", json!({"wall": 1, "base": RAW}));
        let more = json!({"layers": "platte 12.5; ständer 100; platte 12.5", "details": GROUP});
        wall(&mut s, [3000.0, y, base], [3000.0, 3000.0, base], more);
        let mut expected: Vec<_> = own
            .into_iter()
            .map(|(from, to)| ([from, 0.0, RAW], [to, 60.0, RAW + 60.0]))
            .collect();
        expected.push(([face - 60.0, 60.0, RAW], [face, 3000.0, RAW + 60.0]));
        let found: Vec<_> = battens(&s).iter().map(|own| (own.1, own.2)).collect();
        assert_eq!(found, expected, "{above}");
    }
}

/// Walls that meet at a slant: the timber ends where the sheets and battens of the other wall begin, and at a corner no two
/// timbers lie in each other.
#[test]
fn at_a_slant_it_ends_before_the_sheets_too() {
    // 150 of wall are 150 / sin(a) along the timber, which it crosses on 60 / tan(a). So are 160.
    let sheets = "platte 25; ständer 100; platte 25";
    for (angle, layers, behind) in [
        (45.0_f64, sheets, 4772.1),
        (30.0, sheets, 4903.9),
        (45.0, "lattung 60; ständer 100", 4786.3),
    ] {
        let mut s = on_floor(RAW);
        let (sin, cos) = angle.to_radians().sin_cos();
        let to = [4500.0 + 2000.0 * cos, 2000.0 * sin, RAW];
        let more = json!({"layers": layers, "side": "right"});
        wall(&mut s, [4500.0, 0.0, RAW], to, more);
        let both = [(0.0, 4500.0), (behind, 6000.0)];
        assert_eq!(along(&s), both, "{angle} {layers}");
    }
    // The first timber begins where the other wall leaves all of its width free: 60 / tan(60). The second one ends where
    // its lower corner is 60 above the first wall: (60 + 60 cos(60)) / sin(60). At 135 degrees its corner passes the end of
    // the first one at 60 / 2 / sin(45).
    for (angle, expected) in [(60.0_f64, [1096.1, 5965.4]), (135.0, [1157.6, 6000.0])] {
        let (mut s, _) = Fake::session();
        floor(&mut s, "platte 22");
        let (sin, cos) = angle.to_radians().sin_cos();
        let (end, corner) = ([1200.0 * cos, 1200.0 * sin, RAW], [0.0, 0.0, RAW]);
        let first = json!({"layers": OUTER, "side": "right", "runs_through": true});
        wall(&mut s, corner, [6000.0, 0.0, RAW], first);
        let second = json!({"layers": OUTER, "side": "right"});
        wall(&mut s, end, corner, second);
        rule(&mut s, 1, json!({"foot_batten": "60x60"}));
        run(&mut s, "wall.edit", json!({"wall": 2, "details": GROUP}));
        assert_eq!(lengths(&s), expected, "{angle}");
    }
}

/// Cases 7 and 8: which height counts below the wall, and where there is none.
#[test]
fn it_lies_on_the_sheet_and_not_on_the_screed() {
    for (above, base, underside) in [
        ("platte 22", RAW, Some(262.0)),
        // No sheet: the joists.
        ("ohne", 240.0, Some(240.0)),
        ("platte 22; dämmung 40; platte 50 Estrich", RAW, Some(262.0)),
        (
            "platte 22; dämmung 40; platte 50 Estrich",
            352.0,
            Some(262.0),
        ),
        // Sheets and boards on each other without a gap are one floor. What is on the insulation is none.
        ("platte 22; platte 18", 280.0, Some(280.0)),
        ("schalung 24; platte 18", 282.0, Some(282.0)),
        ("platte 22; dämmung 30; platte 25", 317.0, Some(262.0)),
        ("platte 22; platte 50 Estrich", 312.0, Some(262.0)),
        ("platte 22; folie 1; platte 18", 281.0, Some(281.0)),
        // Too far above every floor: at its own foot, or nowhere.
        ("platte 22", 1000.0, None),
    ] {
        let (mut s, _) = Fake::session();
        floor(&mut s, above);
        let ends = ([0.0, 0.0, base], [6000.0, 0.0, base]);
        wall(&mut s, ends.0, ends.1, json!({"layers": OUTER}));
        let said = rule(&mut s, 1, json!({"foot_batten": "60x60"}));
        let raised = format!(
            "Das Anschlagholz liegt auf der Rohdecke, die Wand steht höher: Wand 1 (Rohdecke 262, Wand {base})."
        );
        let is_raised = underside.is_some_and(|own| own < base);
        assert_eq!(says(&said, &raised), is_raised, "{base}: {said:?}");
        let low = |s: &Session| battens(s).iter().map(|own| own.1[2]).collect::<Vec<_>>();
        assert_eq!(low(&s), [underside.unwrap_or(base)], "{above} {base}");
        rule(&mut s, 1, json!({"foot_batten_on": "floor"}));
        let expected: Vec<f64> = underside.into_iter().collect();
        assert_eq!(low(&s), expected, "{above} {base}");
    }

    // On another wall there is none, and that is said once.
    let (mut s, _) = Fake::session();
    let more = json!({"layers": OUTER});
    wall(&mut s, [0.0; 3], [6000.0, 0.0, 0.0], more.clone());
    wall(&mut s, [0.0, 0.0, 2700.0], [6000.0, 0.0, 2700.0], more);
    let said = rule(&mut s, 2, json!({"foot_batten": "60x60"}));
    assert_eq!(battens(&s), []);
    let none = "Eine Wand bekommt kein Anschlagholz neben der Schwelle: Wand 2.";
    assert!(says(&said, none), "{said:?}");
}

/// Cases 9 and 10: the timbers keep their numbers and what somebody did to them.
#[test]
fn it_follows_and_keeps_what_was_done_by_hand() {
    let mut s = on_floor(RAW);
    let first = door(&mut s, 1, 2000.0, 1010.0);
    let there = battens(&s);
    let ids = |own: &[(u64, [f64; 3], [f64; 3])]| own.iter().map(|own| own.0).collect::<Vec<_>>();
    let [before, behind] = ids(&there)[..] else {
        panic!("{there:?}")
    };

    // The door 300 further on, and the floor 40 thicker with the wall on it.
    run(
        &mut s,
        "wall.opening",
        json!({"opening": first, "position": 2300}),
    );
    assert_eq!(ids(&battens(&s)), [before, behind]);
    assert_eq!(along(&s), [(0.0, 2300.0), (3310.0, 6000.0)]);
    run(&mut s, "edit.undo", json!({}));
    run(
        &mut s,
        "floor.frame",
        json!({"floor": 1, "joist_height": 280}),
    );
    run(&mut s, "wall.edit", json!({"wall": 1, "base": RAW + 40.0}));
    let higher = battens(&s);
    assert_eq!(ids(&higher), [before, behind]);
    assert!(higher.iter().all(|own| own.1[2] == 302.0), "{higher:?}");

    // Somebody marks the timber behind the door. A second door parts it: the mark stays behind the first one.
    let mark = json!({"elements": [behind], "comment": "schon da"});
    run(&mut s, "edit.attributes", mark);
    let second = door(&mut s, 1, 4000.0, 1000.0);
    let parted = battens(&s);
    assert_eq!(parted.len(), 3);
    let own = parted.iter().find(|own| own.0 == behind).unwrap();
    assert_eq!((own.1[0], own.2[0]), (3010.0, 4000.0));
    let all = s.elements();
    let marked = all.iter().filter(|own| own.comment == "schon da");
    assert_eq!(marked.map(|own| own.id).collect::<Vec<_>>(), [behind]);

    // One that is deleted stays away, also in a copy and while the wall changes: behind a door and behind another wall,
    // which have other numbers in the copy.
    let inner = json!({"layers": "ständer 100", "side": "right"});
    wall(
        &mut s,
        [1000.0, 0.0, RAW + 40.0],
        [1000.0, 3000.0, RAW + 40.0],
        inner,
    );
    let parted = battens(&s);
    let gone = parted.iter().map(|own| own.0);
    let gone: Vec<u64> = gone.filter(|id| ![before, behind].contains(id)).collect();
    assert_eq!(gone.len(), 2, "{parted:?}");
    run(&mut s, "edit.delete", json!({"elements": gone}));
    run(&mut s, "wall.edit", json!({"wall": 1, "height": 2800}));
    assert_eq!(ids(&battens(&s)), [before, behind]);
    run(&mut s, "edit.select", json!({"mode": "all"}));
    run(&mut s, "modify.copy", json!({"by": [0, 20_000, 0]}));
    assert_eq!(battens(&s).len(), 4);
    let _ = second;
}

/// An opening of the floor and a stair in the way, and pieces no longer than the bar.
#[test]
fn holes_and_long_walls_part_it() {
    let mut s = on_floor(RAW);
    // 60 of the opening reach under the timber, whatever is left for the rim around it.
    let hole = json!({"floor": 1, "from": [2000, 0, 0], "to": [3000, 1000, 0], "clear": 0});
    run(&mut s, "floor.opening", hole);
    assert_eq!(along(&s), [(0.0, 2000.0), (3000.0, 6000.0)]);
    run(&mut s, "edit.undo", json!({}));

    // Two floors of one height side by side, with an opening in each.
    let (mut two, _) = Fake::session();
    for x in [-1000, 3000] {
        let floor = json!({"outline": [[x, -1000, 0], [x + 4000, -1000, 0], [x + 4000, 5000, 0], [x, 5000, 0]],
            "height": 0, "measure": "bottom", "joist_height": 240, "above": "platte 22", "lift_above": false});
        run(&mut two, "floor.create", floor);
    }
    let more = json!({"layers": OUTER});
    wall(&mut two, [0.0, 0.0, RAW], [6000.0, 0.0, RAW], more);
    rule(&mut two, 1, json!({"foot_batten": "60x60"}));
    for (floor, x) in [(1, 1000), (2, 4000)] {
        let hole =
            json!({"floor": floor, "from": [x, 0, 0], "to": [x + 1000, 1000, 0], "clear": 0});
        run(&mut two, "floor.opening", hole);
    }
    let three = [(0.0, 1000.0), (2000.0, 4000.0), (5000.0, 6000.0)];
    assert_eq!(along(&two), three);

    // 15 rises of 180 and goings of 270, the first front edge at 2000. The string is 310 wide and lies over the timber. Its
    // upper edge is 40 above the front edges, square to the pitch: 180 + 48.07 at 2000. So the lower one, 372.57 further
    // down, is 60 above the floor at 2000 + (60 + 372.57 - 228.07) / 180 * 270 = 2306.7. In front the string is cut plumb
    // at 1960; the timber may end up to 40 before it, where the board ends that the string is made of.
    let stair = json!({"start": [2000, 500, RAW], "to": [6000, 500, RAW], "width": 900, "height": 2700, "steps": 15});
    run(&mut s, "stair.create", stair);
    let [(0.0, before), (behind, 6000.0)] = along(&s)[..] else {
        panic!("{:?}", along(&s))
    };
    assert!((1920.0..=1960.0).contains(&before), "{before}");
    assert!((behind - 2306.7).abs() < 0.2, "{behind}");
    run(&mut s, "edit.undo", json!({}));

    rule(&mut s, 1, json!({"foot_batten_longest": 2500}));
    assert_eq!(lengths(&s), [2000.0, 2000.0, 2000.0]);
}

/// A stair that comes up from below: its last post and railing stand on the floor and higher than the stair is.
#[test]
fn a_stair_that_arrives_ends_it_too() {
    let straight = json!({"start": [1500, 500, -2700], "to": [4500, 500, -2700], "height": 2962, "width": 900, "railing": "both"});
    let winding = json!({"start": [5000, 2500, -2700], "to": [5000, 500, -2700], "height": 2962, "width": 900,
        "form": "quarter_winding", "turn": "right", "railing": "both"});
    for stair in [straight, winding] {
        let (mut s, _) = Fake::session();
        let outline = json!([
            [-1000, -1000, 0],
            [8000, -1000, 0],
            [8000, 5000, 0],
            [-1000, 5000, 0]
        ]);
        let own = json!({"outline": outline, "height": 0, "measure": "bottom", "joist_height": 240, "above": "platte 22", "lift_above": false});
        run(&mut s, "floor.create", own);
        let more = json!({"layers": OUTER});
        wall(&mut s, [0.0, 0.0, RAW], [7000.0, 0.0, RAW], more);
        rule(&mut s, 1, json!({"foot_batten": "60x60"}));
        run(&mut s, "stair.create", stair.clone());
        let hole = json!({"floor": 1, "from": [2222, 0, RAW], "to": [5457, 1000, RAW]});
        run(&mut s, "floor.opening", hole);
        let timbers = battens(&s);
        assert!(timbers.len() >= 2, "{timbers:?}");
        let mut posts = 0;
        for own in s
            .elements()
            .iter()
            .filter(|own| own.name.contains("pfosten"))
        {
            let place = s.place(own.id).unwrap();
            posts += 1;
            for (_, low, high) in &timbers {
                let apart = (0..3)
                    .any(|at| place.high[at] <= low[at] + 0.1 || place.low[at] >= high[at] - 0.1);
                assert!(apart, "{}: {place:?} in {low:?} {high:?}", own.name);
            }
        }
        assert!(
            posts > 0,
            "{:?}",
            s.elements()
                .iter()
                .map(|own| own.name.clone())
                .collect::<Vec<_>>()
        );
    }
}

/// The floor counts where it lies: beyond its edge, and where the next one is lower, higher or not there at all.
#[test]
fn each_piece_lies_on_the_floor_below_it() {
    let make = |first_to: f64, next: Option<f64>, on: &str| {
        let (mut s, _) = Fake::session();
        let mut lay = |from: f64, to: f64, height: f64| {
            let floor = json!({"outline": [[from, -1000, 0], [to, -1000, 0], [to, 5000, 0], [from, 5000, 0]], "along": [0, 1, 0],
                "height": height, "measure": "bottom", "joist_height": 240, "above": "platte 22", "lift_above": false});
            run(&mut s, "floor.create", floor);
        };
        lay(-1000.0, first_to, 0.0);
        if let Some(higher) = next {
            lay(first_to, 7000.0, higher);
        }
        let more = json!({"layers": OUTER});
        wall(&mut s, [0.0, 0.0, RAW], [6000.0, 0.0, RAW], more);
        let said = rule(
            &mut s,
            1,
            json!({"foot_batten": "60x60", "foot_batten_on": on}),
        );
        (s, said)
    };
    let places = |s: &Session| -> Vec<(f64, f64, f64)> {
        let own = battens(s).into_iter();
        own.map(|(_, low, high)| (low[0], high[0], low[2]))
            .collect()
    };
    let (s, said) = make(3000.0, None, "floor");
    assert_eq!(places(&s), [(0.0, 3000.0, RAW)]);
    let off = "An 1 Stelle liegt unter der Wand keine Decke und darum auch kein Anschlagholz: Wand 1 (3000).";
    assert!(says(&said, off), "{said:?}");
    let floorless = make(3000.0, None, "any").0;
    a_floor_that_ends_before_the_wall();
    for (next, height) in [(-60.0, 202.0), (60.0, 322.0)] {
        let (s, said) = make(3000.0, Some(next), "floor");
        let expected = [(0.0, 3000.0, RAW), (3000.0, 6000.0, height)];
        assert_eq!(places(&s), expected);
        // The second one lies all below or above the plate, and a screw needs 3 d in both timbers.
        let beside = "Anschlagholz an Schwelle (Wand 1): keine Schrauben, die Hölzer decken sich nur 0, nötig sind 48.";
        assert!(says(&said, beside), "{said:?}");
    }
    let (s, _) = make(10.0, Some(40.0), "floor");
    assert_eq!(places(&s), [(10.0, 6000.0, 302.0)]);

    // Where the edge between two floors crosses it at 45 degrees, neither carries all of its width for 60.
    let (mut s, _) = Fake::session();
    let (near, far) = ([2000, -1000, 0], [8000, 5000, 0]);
    for (height, outer) in [
        (0, [[-1000, 5000, 0], [-1000, -1000, 0]]),
        (60, [[9000, 5000, 0], [9000, -1000, 0]]),
    ] {
        let floor = json!({"outline": [near, far, outer[0], outer[1]], "along": [0, 1, 0], "height": height,
            "measure": "bottom", "joist_height": 240, "above": "platte 22", "lift_above": false});
        run(&mut s, "floor.create", floor);
    }
    let more = json!({"layers": OUTER});
    wall(&mut s, [0.0, 0.0, RAW], [6000.0, 0.0, RAW], more);
    rule(&mut s, 1, json!({"foot_batten": "60x60"}));
    let crossed = [(0.0, 3000.0, RAW), (3060.0, 6000.0, 322.0)];
    assert_eq!(places(&s), crossed);

    // Beyond the floor it lies at the foot of the wall and is screwed to the plate alone. What is done to it stays, also in a
    // copy, where the floor has another number.
    let mut s = floorless;
    let two = [(0.0, 3000.0, RAW), (3000.0, 6000.0, RAW)];
    assert_eq!(places(&s), two);
    // 2700 / 350 = 7.7: 8 spacings.
    assert_eq!(screws(&mut s), [9.0, 16.0]);
    let behind = battens(&s)[1].0;
    run(&mut s, "edit.delete", json!({"elements": [behind]}));
    door(&mut s, 1, 1000.0, 1000.0);
    let left = [(0.0, 1000.0, RAW), (2000.0, 3000.0, RAW)];
    assert_eq!(places(&s), left);
    run(&mut s, "edit.select", json!({"mode": "all"}));
    run(&mut s, "modify.copy", json!({"by": [0, 20_000, 0]}));
    assert_eq!(places(&s), [left, left].concat());
}

/// A floor from 300 to 6000 below a wall of 6250: 300 and 250 without a timber are told, however short they are.
fn a_floor_that_ends_before_the_wall() {
    let make = |on: &str, inner: bool| {
        let (mut s, _) = Fake::session();
        let floor = json!({"outline": [[300, -1000, 0], [6000, -1000, 0], [6000, 4000, 0], [300, 4000, 0]], "height": 0,
            "along": [0, 1, 0], "measure": "bottom", "joist_height": 240, "above": "platte 22", "lift_above": false});
        run(&mut s, "floor.create", floor);
        wall(
            &mut s,
            [0.0, 0.0, RAW],
            [6250.0, 0.0, RAW],
            json!({"layers": OUTER}),
        );
        if inner {
            // It takes 100 of the 250 at the end.
            let more = json!({"layers": "ständer 100", "side": "right"});
            wall(&mut s, [6000.0, 0.0, RAW], [6000.0, 3000.0, RAW], more);
        }
        let said = rule(
            &mut s,
            1,
            json!({"foot_batten": "60x60", "foot_batten_on": on}),
        );
        let check = run(&mut s, "model.check", json!({}));
        (said, check.value["findings"].to_string())
    };
    let is_told = |(said, found): &(Outcome, String), text: &str| {
        assert!(says(said, text), "{said:?}");
        assert_eq!(found.matches(text).count(), 1, "{found}");
    };
    let two = "An 2 Stellen, zusammen 550, liegt unter der Wand keine Decke und darum auch kein Anschlagholz: Wand 1 (300, 250).";
    is_told(&make("floor", false), two);
    let less = "An 2 Stellen, zusammen 450, liegt unter der Wand keine Decke und darum auch kein Anschlagholz: Wand 1 (300, 150).";
    is_told(&make("floor", true), less);
    let (said, found) = make("any", false);
    assert!(!says(&said, "keine Decke"), "{said:?}");
    assert!(!found.contains("keine Decke"), "{found}");

    // Two walls apart from each other are one finding, and a choice names those that it is about.
    let (mut s, _) = Fake::session();
    let floor = json!({"outline": [[300, -1000, 0], [6000, -1000, 0], [6000, 4000, 0], [300, 4000, 0]], "height": 0,
        "along": [0, 1, 0], "measure": "bottom", "joist_height": 240, "above": "platte 22", "lift_above": false});
    run(&mut s, "floor.create", floor);
    for (number, y) in [(1, 0.0), (2, 2000.0)] {
        let more = json!({"layers": OUTER});
        wall(&mut s, [0.0, y, RAW], [6250.0, y, RAW], more);
        let by_floor = json!({"foot_batten": "60x60", "foot_batten_on": "floor"});
        rule(&mut s, number, by_floor);
    }
    let of_second = s.elements().into_iter().filter(|own| {
        let place = s.place(own.id).unwrap();
        place.low[2] > RAW - 1.0 && place.low[1] > 1000.0
    });
    let of_second: Vec<u64> = of_second.map(|own| own.id).collect();
    let both = "An 4 Stellen, zusammen 1100, liegt unter der Wand keine Decke und darum auch kein Anschlagholz: Wand 1 (300, 250), Wand 2 (300, 250).";
    let second = "An 2 Stellen, zusammen 550, liegt unter der Wand keine Decke und darum auch kein Anschlagholz: Wand 2 (300, 250).";
    for (choice, text) in [(json!({}), both), (json!({"elements": of_second}), second)] {
        let check = run(&mut s, "model.check", choice);
        let found = check.value["findings"].to_string();
        assert_eq!(found.matches("keine Decke").count(), 1, "{found}");
        assert!(found.contains(text), "{found}");
    }
}

/// Case 11, and what a rule refuses.
#[test]
fn only_a_drawing_with_the_rule_needs_a_newer_program() {
    let dir = tempfile::tempdir().unwrap();
    let saved = |s: &mut Session, name: &str| {
        run(s, "edit.select", json!({"mode": "none"}));
        let path = dir.path().join(name);
        run(s, "file.save", json!({"path": path}));
        let loaded = newest().load::<Value>(&path).unwrap();
        (loaded.package.document, loaded.source_version)
    };
    let (mut s, _) = Fake::session();
    floor(&mut s, "platte 22");
    // The foot rule, not a separate choice for floor openings, must decide the version.
    run(&mut s, "floor.frame", json!({"joint":"hanger"}));
    let more = json!({"layers": OUTER});
    wall(&mut s, [0.0, 0.0, RAW], [6000.0, 0.0, RAW], more);
    run(&mut s, "detail.save", json!({"name": GROUP, "wall": 1}));
    let before = saved(&mut s, "a.frato");
    assert!(before.1 < 7, "{}", before.1);
    assert!(!before.0.to_string().contains("foot_batten"));

    // In the group alone, and then in the wall.
    let foot = json!({"name": GROUP, "situation": "foot", "foot_batten": "60x80", "foot_batten_screw": "10x140"});
    run(&mut s, "detail.rule", foot);
    assert_eq!(saved(&mut s, "b.frato").1, 7);
    let group = dir.path().join("group.fratodetails");
    run(&mut s, "file.export_details", json!({"path": group}));
    let text = json!({"name": GROUP, "situation": "foot"});
    run(&mut s, "wall.edit", json!({"wall": 1, "details": GROUP}));
    let there = battens(&s);
    assert_eq!(there[0].2, [6000.0, 60.0, 342.0]);
    let with = saved(&mut s, "c.frato").0;
    let (mut other, _) = Fake::session();
    run(
        &mut other,
        "file.open",
        json!({"path": dir.path().join("c.frato")}),
    );
    assert_eq!(battens(&other), there);
    assert_eq!(saved(&mut other, "d.frato").0, with);
    // In the wall alone, which waits for a floor: no timber and no screws, and yet the rule must not get lost.
    rule(&mut other, 1, json!({"foot_batten_on": "floor"}));
    run(&mut other, "detail.delete", json!({"name": GROUP}));
    run(&mut other, "floor.delete", json!({"floor": 1}));
    assert_eq!((battens(&other), rows(&mut other)), (vec![], vec![]));
    assert_eq!(saved(&mut other, "e.frato").1, 7);

    let refused = [
        json!({"foot_batten": "breit"}),
        json!({"foot_batten": "30x60"}),
        json!({"foot_batten": "60x250"}),
        json!({"foot_batten_longest": 500}),
        json!({"foot_batten_screw": "ohne"}),
        json!({"foot_batten_spacing": 1}),
    ];
    for wrong in refused {
        let mut params = text.clone();
        let own = wrong.as_object().unwrap().clone();
        params.as_object_mut().unwrap().extend(own);
        let was = fingerprint(&s);
        run_err(&mut s, "detail.rule", params);
        assert_eq!(fingerprint(&s), was, "{wrong}");
    }

    // A section that no timber can have, typed into the file: the rule goes, the drawing opens.
    let path = dir.path().join("c.frato");
    let mut package = newest().load::<Value>(&path).unwrap().package;
    let good = package.document.to_string();
    let broken = good.replace(
        "\"height\":80.0,\"longest\"",
        "\"height\":-80.0,\"longest\"",
    );
    assert_ne!(good, broken);
    package.document = serde_json::from_str(&broken).unwrap();
    newest().save(&path, &package).unwrap();
    run(&mut other, "file.open", json!({"path": path}));
    run(&mut other, "wall.edit", json!({"wall": 1, "height": 2800}));
    assert_eq!(battens(&other), []);

    for name in ["ohne", "none", "0"] {
        rule(&mut s, 1, json!({"foot_batten": name}));
        assert_eq!(battens(&s), [], "{name}");
        rule(&mut s, 1, json!({"foot_batten": "60x60"}));
        assert_eq!(battens(&s).len(), 1);
    }
}

/// The rows by their keys: how they are held, how many screws there are, how far apart and how long.
fn rows(session: &mut Session) -> Vec<(String, String, Option<[f64; 3]>)> {
    run(session, "edit.select", json!({"mode": "none"}));
    let told = run(session, "wall.screws", json!({}));
    let joints = session.joints();
    let rows = told.value["rows"].as_array().unwrap().iter();
    rows.map(|own| {
        let joint = joints
            .iter()
            .find(|view| Some(view.id) == own["joint"].as_u64());
        let params = joint.map(|view| {
            let value = |name: &str| view.params[name].as_f64().unwrap_or_default();
            ["count", "spacing", "length"].map(|name| (value(name) * 100.0).round() / 100.0)
        });
        let text = |name: &str| own[name].as_str().unwrap().to_owned();
        (text("key"), text("state"), params)
    })
    .collect()
}

/// The sum of the screws down and of the level ones.
fn screws(session: &mut Session) -> [f64; 2] {
    let rows = rows(session);
    ["batten_floor/", "batten_plate/"].map(|word| {
        let own = rows.iter().filter(|(key, ..)| key.starts_with(word));
        own.filter_map(|(_, _, own)| Some(own.as_ref()?[0])).sum()
    })
}

/// Cases 2, 3 and 4: how many screws there are and how far apart, and how many of them have no joist below.
#[test]
fn screws_hold_it_on_the_floor_and_at_the_plate() {
    let mut s = on_floor(RAW);
    door(&mut s, 1, 2000.0, 1010.0);
    let row = |key: &str, count: f64, spacing: f64| {
        let own = Some([count, spacing, 120.0]);
        (key.to_owned(), "rule".to_owned(), own)
    };
    let expected = [
        row("batten_floor/w1/o1", 9.0, 336.25),
        row("batten_floor/w1/start", 6.0, 340.0),
        row("batten_plate/w1/o1", 8.0, 336.25),
        row("batten_plate/w1/start", 5.0, 340.0),
    ];
    assert_eq!(rows(&mut s), expected);
    let told = run(&mut s, "wall.screws", json!({"wall": 1}));
    // The joists are 80 wide, one every 625. Of the places only 1510 is 24 or more from both edges of one, which lies from
    // 1460 to 1540; 5850 is 15 from the edge of the one at 5835.
    let open =
        "Anschlagholz an Decke (Wand 1): bei 14 von 15 Schrauben liegt nur die Platte darunter.";
    assert!(says(&told, open), "{told:?}");
    let check = run(&mut s, "model.check", json!({}));
    let said = check.value["findings"].as_array().unwrap().iter();
    let said: Vec<&str> = said
        .map(|own| own["text"]["de"].as_str().unwrap())
        .collect();
    // 120 - 60 - 22 in a joist and 120 - 60 - 15 in the plate. The row that holds in no joist says nothing about its thread.
    let thin = "Anschlagholz (Wand 1): die Schrauben halten mit 38 bis 45 Gewinde, üblich sind 48.";
    let wanted = [thin, open];
    let said: Vec<&str> = said
        .into_iter()
        .filter(|own| !own.contains("vermessen"))
        .collect();
    assert_eq!(said, wanted);

    // On the site list a row names what it is screwed to, also the one behind the door that holds in the sheet alone. The
    // timber itself belongs to no element.
    let named = |s: &mut Session| -> Vec<(Value, String)> {
        let list = run(s, "list.element_screws", json!({})).value["rows"].clone();
        let own = list.as_array().unwrap().iter();
        let own = own.filter(|own| own["situation"] == "batten_floor");
        let name = |own: &Value| {
            own["other_element"]["name"]
                .as_str()
                .unwrap_or("-")
                .to_owned()
        };
        own.map(|own| (own["element"].clone(), name(own))).collect()
    };
    let floor = (Value::Null, "Decke 1".to_owned());
    assert_eq!(named(&mut s), [floor.clone(), floor]);
    // From -1000 on in four of 2000: the row from 3160 to 5850 lies on the third and the fourth, and that from 150 to 1850 on
    // the first and the second. The only joist that one meets is in the second.
    run(&mut s, "floor.divide", json!({"floor": 1, "widest": 2000}));
    let of = ["Decke 1 / 1", "Decke 1 / 3"].map(|name| (Value::Null, name.to_owned()));
    assert_eq!(named(&mut s), of);
    run(&mut s, "edit.undo", json!({}));

    run(&mut s, "edit.select", json!({"mode": "all"}));
    run(&mut s, "modify.rotate", json!({"angle": 23}));
    assert_eq!(rows(&mut s), expected);
    run(&mut s, "edit.undo", json!({}));

    let inner = json!({"layers": "ständer 100", "side": "right"});
    wall(&mut s, [4500.0, 0.0, RAW], [4500.0, 3000.0, RAW], inner);
    assert_eq!(screws(&mut s), [16.0, 13.0]);
}

/// Where neither a joist nor a sheet is below a place, no screw is set there, and the others stay where they are. That holds
/// as well once the floor is another one, and leaves alone what somebody decided.
#[test]
fn over_bare_joists_only_those_in_timber_are_set() {
    // 6000 - 300 = 5700, and 5700 / 350 = 16.3: 17 spacings of 335.29 from 150 on, so 18 places.
    let places: Vec<f64> = (0..18)
        .map(|own| 150.0 + 5700.0 / 17.0 * f64::from(own))
        .collect();
    let boxes = |s: &Session, low: f64, high: f64| -> Vec<(f64, f64)> {
        let all = s.elements().into_iter();
        let all = all.map(|own| s.place(own.id).unwrap());
        all.filter(|own| own.low[1] < 0.0 && own.high[1] > 60.0)
            .filter(|own| own.low[2] > low - 1.0 && own.high[2] < high + 1.0)
            .map(|own| (own.low[0], own.high[0]))
            .collect()
    };
    let down = |s: &mut Session| -> (Vec<(String, String)>, f64) {
        let own = rows(s).into_iter();
        let own = own.filter(|own| own.0.starts_with("batten_floor/"));
        let own: Vec<_> = own.collect();
        let count = own.iter().filter_map(|own| Some(own.2?[0])).sum();
        (own.into_iter().map(|own| (own.0, own.1)).collect(), count)
    };
    // From where to where a screw holds in joists, 24 from their edges, and what lies on them.
    let held = |s: &Session| -> (f64, f64) {
        let joists = boxes(s, 0.0, 240.0);
        let sheets = boxes(s, 240.0, RAW);
        assert!(!joists.is_empty());
        let is_in = |own: &f64| {
            joists
                .iter()
                .any(|(a, b)| *own >= a + 24.0 && *own <= b - 24.0)
        };
        let is_on = |own: &f64| sheets.iter().any(|(a, b)| own >= a && own <= b);
        let all = |is: &dyn Fn(&f64) -> bool| places.iter().filter(|own| is(own)).count() as f64;
        (all(&is_in), all(&|own| is_in(own) || is_on(own)))
    };
    let (mut s, _) = Fake::session();
    let floor = json!({"outline": [[0, -1000, 0], [6000, -1000, 0], [6000, 4000, 0], [0, 4000, 0]], "along": [0, 1, 0],
        "height": 0, "measure": "bottom", "joist_height": 240, "above": "none"});
    run(&mut s, "floor.create", floor);
    let more = json!({"layers": OUTER});
    wall(
        &mut s,
        [0.0, 0.0, 240.0],
        [6000.0, 0.0, 240.0],
        more.clone(),
    );
    let by_floor = json!({"foot_batten": "60x60", "foot_batten_on": "floor"});
    let said = rule(&mut s, 1, by_floor);
    let (bare, _) = held(&s);
    assert!((1.0..18.0).contains(&bare), "{bare}");
    let row = |key: &str, state: &str| (key.to_owned(), state.to_owned());
    let start = "batten_floor/w1/start";
    let told = |walls: &str, times: f64| {
        let (set, of) = (bare * times, 18.0 * times);
        let left = of - set;
        format!(
            "Anschlagholz an Decke ({walls}): {set} von {of} Schrauben nach unten gesetzt, bei den anderen {left} fehlt unten das Holz. Füllhölzer zwischen den Balken geben diesen Halt, oder man setzt von Hand Schrauben in die Balken."
        )
    };
    assert!(says(&said, &told("Wand 1", 1.0)), "{said:?}");
    let first = down(&mut s);
    assert_eq!((first.0[0].clone(), first.1), (row(start, "rule"), bare));
    assert_eq!(screws(&mut s)[1], 17.0);
    // The site list counts the same, and so do the holes in the timber.
    let list = run(&mut s, "list.element_screws", json!({}));
    let listed = list.value["rows"].as_array().unwrap().iter();
    let listed = listed.filter(|own| own["situation"] == "batten_floor");
    let listed: f64 = listed.map(|own| own["count"].as_f64().unwrap()).sum();
    assert_eq!(listed, bare);

    // A second wall is not told again, and the check adds both up.
    let other = json!({"layers": OUTER, "details": GROUP});
    let created = json!({"start": [0, 2000, 240], "end": [6000, 2000, 240], "height": 2700});
    let mut created = created.as_object().unwrap().clone();
    created.extend(other.as_object().unwrap().clone());
    let said = run(&mut s, "wall.create", Value::Object(created));
    assert!(!says(&said, "nach unten gesetzt"), "{said:?}");
    let check = run(&mut s, "model.check", json!({}));
    let findings = check.value["findings"].to_string();
    assert_eq!(findings.matches("nach unten gesetzt").count(), 1);
    assert!(
        findings.contains(&told("Wand 1, Wand 2", 2.0)),
        "{findings}"
    );
    run(&mut s, "edit.undo", json!({}));

    // With a sheet on the joists it is one row again, and without it the same as before.
    let sheet = |s: &mut Session, above: &str| {
        run(s, "edit.select", json!({"mode": "none"}));
        run(s, "floor.frame", json!({"floor": 1, "above": above}));
        let top = if above == "none" { 240.0 } else { RAW };
        run(s, "wall.edit", json!({"wall": 1, "base": top}));
    };
    sheet(&mut s, "platte 22");
    assert_eq!(down(&mut s), (vec![row(start, "rule")], 18.0));
    sheet(&mut s, "none");
    assert_eq!(down(&mut s), first);

    // Where some of the sheets are left, their part keeps its screws.
    sheet(&mut s, "platte 22");
    let far = |s: &Session| -> Vec<u64> {
        let far = s.elements().into_iter().filter(|own| {
            let place = s.place(own.id).unwrap();
            place.low[2] > 239.0 && place.high[2] < 263.0 && place.high[0] > 3000.0
        });
        far.map(|own| own.id).collect()
    };
    let gone = json!({"elements": far(&s)});
    run(&mut s, "edit.delete", gone);
    let (_, some) = held(&s);
    assert!(bare < some && some < 18.0, "{some}");
    assert_eq!(down(&mut s).1, some);
    run(&mut s, "edit.undo", json!({}));

    // Of several rows over bare joists one is changed, or deleted. A sheet makes one row of the others, which goes on around the
    // changed one, and without it they are where they were.
    let joint_of = |s: &mut Session, key: &str| {
        run(s, "edit.select", json!({"mode": "none"}));
        let all = run(s, "wall.screws", json!({})).value["rows"].clone();
        let mut own = all.as_array().unwrap().iter();
        own.find(|own| own["key"] == key).unwrap()["joint"].clone()
    };
    let first_row = |s: &mut Session| joint_of(s, start);
    sheet(&mut s, "none");
    run(&mut s, "floor.frame", json!({"floor": 1, "spacing": 500}));
    let apart = down(&mut s);
    assert!(apart.0.len() > 2, "{apart:?}");
    let joint = first_row(&mut s);
    let longer = json!({"joint": joint, "params": {"length": 130}});
    run(&mut s, "joint.edit", longer);
    let changed = down(&mut s);
    assert_eq!((changed.0[0].1.as_str(), changed.1), ("by_hand", apart.1));
    sheet(&mut s, "platte 22");
    let whole = down(&mut s);
    assert_eq!((whole.0[0].clone(), whole.1), (row(start, "by_hand"), 18.0));
    run(&mut s, "wall.edit", json!({"wall": 1, "height": 2800}));
    assert_eq!(down(&mut s), whole);
    sheet(&mut s, "none");
    assert_eq!(down(&mut s), changed);
    let joint = first_row(&mut s);
    run(&mut s, "joint.delete", json!({"joint": joint}));
    assert_eq!(down(&mut s).1, apart.1 - 1.0);
    sheet(&mut s, "platte 22");
    assert_eq!(down(&mut s), (vec![row(start, "rule")], 18.0));

    // The changed one need not be the first: no second screw comes where it stands, also where the sheet lies on a part only.
    sheet(&mut s, "none");
    assert_eq!(down(&mut s), apart);
    let second = format!("{start}/p2");
    let joint = joint_of(&mut s, &second);
    let longer = json!({"joint": joint, "params": {"length": 130}});
    run(&mut s, "joint.edit", longer);
    let changed = down(&mut s);
    sheet(&mut s, "platte 22");
    let whole = down(&mut s);
    assert_eq!(whole.1, 18.0);
    assert!(whole.0.contains(&row(&second, "by_hand")), "{whole:?}");
    run(&mut s, "wall.edit", json!({"wall": 1, "height": 2700}));
    assert_eq!(down(&mut s), whole);
    let gone = json!({"elements": far(&s)});
    run(&mut s, "edit.delete", gone);
    let (_, some) = held(&s);
    assert!(some < 18.0);
    let part = down(&mut s);
    assert_eq!(part.1, some);
    assert!(part.0.contains(&row(&second, "by_hand")), "{part:?}");
    run(&mut s, "edit.undo", json!({}));
    sheet(&mut s, "none");
    assert_eq!(down(&mut s), changed);
    let joint = joint_of(&mut s, &second);
    run(&mut s, "joint.delete", json!({"joint": joint}));
    sheet(&mut s, "platte 22");
    // It stays known that this piece was deleted, for the day when there are pieces again.
    let gone = row(&second, "deleted");
    let whole = (vec![row(start, "rule"), gone.clone()], 18.0);
    assert_eq!(down(&mut s), whole);

    // Who deleted the row gets none in pieces either.
    let own = first_row(&mut s);
    run(&mut s, "joint.delete", json!({"joint": own}));
    sheet(&mut s, "none");
    assert_eq!(down(&mut s), (vec![row(start, "deleted"), gone], 0.0));
}

/// A sheet makes one row of 18 places from 150 to 5850, 5700 / 17 = 335.29 apart, and only those that a changed screw stands
/// nearest to are left to it.
#[test]
fn each_changed_screw_takes_the_place_nearest_to_it() {
    let step = 5700.0 / 17.0;
    for (params, joists, count) in [
        // Above joists at 400 the rule has no place at all, so only the changed screw is left when the sheet comes.
        (json!({"length": 130}), Some(400), 1),
        // One in the place from which it comes and one three places on: the two between them are set.
        (
            json!({"count": 2, "spacing": 3.0 * step, "along": [1, 0, 0]}),
            None,
            2,
        ),
    ] {
        let (mut s, _) = Fake::session();
        let floor = json!({"outline": [[0, -1000, 0], [6000, -1000, 0], [6000, 4000, 0], [0, 4000, 0]], "along": [0, 1, 0],
            "height": 0, "measure": "bottom", "joist_height": 240, "above": "none"});
        run(&mut s, "floor.create", floor);
        run(&mut s, "floor.frame", json!({"floor": 1, "spacing": 500}));
        let more = json!({"layers": OUTER});
        wall(&mut s, [0.0, 0.0, 240.0], [6000.0, 0.0, 240.0], more);
        rule(
            &mut s,
            1,
            json!({"foot_batten": "60x60", "foot_batten_on": "floor"}),
        );
        run(&mut s, "edit.select", json!({"mode": "none"}));
        let set = run(&mut s, "wall.screws", json!({})).value["rows"].clone();
        let mut set = set.as_array().unwrap().iter();
        let second = set.find(|own| own["key"] == "batten_floor/w1/start/p2");
        let joint = second.unwrap()["joint"].clone();
        run(
            &mut s,
            "joint.edit",
            json!({"joint": joint, "params": params}),
        );
        if let Some(spacing) = joists {
            let frame = json!({"floor": 1, "spacing": spacing});
            run(&mut s, "floor.frame", frame);
            assert_eq!(screws(&mut s)[0], 1.0);
        }
        run(
            &mut s,
            "floor.frame",
            json!({"floor": 1, "above": "platte 22"}),
        );
        let down = |s: &mut Session, wanted: &str| -> f64 {
            let own = rows(s).into_iter();
            let own =
                own.filter(|own| own.0.starts_with("batten_floor/") && own.1.as_str() == wanted);
            own.map(|own| own.2.unwrap()[0]).sum()
        };
        let now = ["rule", "by_hand"].map(|state| down(&mut s, state));
        let hand = f64::from(count);
        assert_eq!(now, [18.0 - hand, hand], "{params}");
    }
}

/// A drawing saved with 0.7.0: wall 1 with a changed screw and a second one of the rule beside it, wall 2 over a gap of 25
/// between two sheets, beside its middle, and wall 3 beside the edge of a single one, each with 18 places. What holds nothing
/// goes with the first change, whatever that is about, and this one says so.
#[test]
fn screws_of_an_older_version_go_with_a_word() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = path.join("tests/made_frato/battens_0_7_0.frato");
    let (mut s, _) = Fake::session();
    let mut notes = run(&mut s, "file.open", json!({"path": path})).notes;
    assert_eq!(screws(&mut s)[0], 19.0 + 18.0 + 18.0);
    // `model.check` may have looked before.
    run(&mut s, "model.check", json!({}));
    for y in [20_000, 21_000] {
        let beam = json!({"start": [0, y, 0], "end": [3000, y, 0], "width": 100, "height": 100});
        notes.extend(run(&mut s, "beam.create", beam).notes);
        assert_eq!(screws(&mut s)[0], 18.0);
    }
    let told = notes.iter().map(|note| note.de.as_str());
    let told: Vec<&str> = told.filter(|note| note.contains("Anschlagh")).collect();
    let wanted = "37 Schrauben von Anschlaghölzern nach unten, von einer früheren Programmversion gesetzt, fallen weg: Wand 1: 1 (neben einer von Hand geänderten); Wand 2: 18 (über einer Fuge von 25 mm); Wand 3: 18 (neben einer einzelnen Plattenkante).";
    assert_eq!(told, [wanted]);
}

/// Two sheets with a seam of 20 below the middle of the row: the screws hold there, and the list names the floor.
#[test]
fn the_floor_is_named_at_a_seam_too() {
    let (mut s, _) = Fake::session();
    let floor = json!({"outline": [[0, -1000, 0], [6000, -1000, 0], [6000, 2000, 0], [0, 2000, 0]], "height": 0,
        "along": [1, 0, 0], "measure": "bottom", "joist_height": 240, "spacing": 625, "above": "platte 22"});
    run(&mut s, "floor.create", floor);
    let frame = json!({"floor": 1, "sheet_width": 1500, "sheet_length": 6000, "sheets_along": true, "row_offset": 0,
        "joints_on_joists": false, "along_walls": "none"});
    run(&mut s, "floor.frame", frame);
    // They meet at y = 500 and go 10 apart, to 490 and 510.
    let all = s.elements().into_iter();
    let sheets = all.filter(|own| s.place(own.id).unwrap().low[2] > 239.0);
    let sheets: Vec<(u64, f64)> = sheets
        .map(|own| (own.id, s.place(own.id).unwrap().low[1]))
        .collect();
    assert_eq!(sheets.len(), 2, "{sheets:?}");
    for (id, low) in sheets {
        let by = if low < 0.0 { -10 } else { 10 };
        run(
            &mut s,
            "modify.move",
            json!({"elements": [id], "by": [0, by, 0]}),
        );
    }
    // The timber lies from 470 to 530, its screws at 500. No joist is nearer to them than 24.
    let more = json!({"layers": OUTER});
    wall(&mut s, [0.0, 470.0, RAW], [6000.0, 470.0, RAW], more);
    rule(&mut s, 1, json!({"foot_batten": "60x60"}));
    let list = run(&mut s, "list.element_screws", json!({})).value["rows"].clone();
    let own = list.as_array().unwrap().iter();
    let own = own.filter(|own| own["situation"] == "batten_floor");
    let own: Vec<_> = own
        .map(|own| (&own["count"], &own["other_element"]["name"]))
        .collect();
    assert_eq!(own, [(&json!(18), &json!("Decke 1"))]);
}

/// A storey of six walls, drawn one by one: what they have in common is said once and is one finding.
#[test]
fn a_storey_says_little_about_them() {
    let (mut s, _) = Fake::session();
    floor(&mut s, "platte 22 OSB/3");
    let corners = [
        [0.0, 0.0, RAW],
        [6000.0, 0.0, RAW],
        [6000.0, 4000.0, RAW],
        [0.0, 4000.0, RAW],
    ];
    let outer = json!({"layers": "platte 15 OSB/3; ständer 160 C24", "side": "right", "details": "Holzrahmen 160"});
    let inner = json!({"layers": "platte 12.5 Gipsfaserplatte; ständer 120 C24; platte 12.5 Gipsfaserplatte",
        "details": "Innenwand 120"});
    let nexts = corners.iter().cycle().skip(1);
    let mut walls: Vec<_> = corners
        .iter()
        .zip(nexts)
        .map(|(a, b)| (*a, *b, outer.clone()))
        .collect();
    let (middle, left) = ([3000.0, 0.0, RAW], [0.0, 2000.0, RAW]);
    walls.push((middle, [3000.0, 4000.0, RAW], inner.clone()));
    walls.push((left, [2940.0, 2000.0, RAW], inner));
    let mut notes: Vec<String> = Vec::new();
    for (from, to, more) in walls {
        let mut wall = json!({"start": from, "end": to, "height": 2700});
        let more = more.as_object().unwrap().clone();
        wall.as_object_mut().unwrap().extend(more);
        let said = run(&mut s, "wall.create", wall).notes.into_iter();
        notes.extend(
            said.map(|own| own.de)
                .filter(|own| own.contains("Anschlagholz")),
        );
    }
    // The inner walls part those of three outer ones.
    assert_eq!(battens(&s).len(), 9);
    assert!((1..=5).contains(&notes.len()), "{notes:#?}");
    let check = run(&mut s, "model.check", json!({}));
    let said = check.value["findings"].as_array().unwrap().iter();
    let said = said.map(|own| own["text"]["de"].as_str().unwrap());
    let said: Vec<&str> = said.filter(|own| own.contains("Anschlagholz")).collect();
    assert!((1..=5).contains(&said.len()), "{said:#?}");
    let sheet: Vec<_> = said
        .iter()
        .filter(|own| own.contains("nur die Platte"))
        .collect();
    assert_eq!(sheet.len(), 1, "{said:#?}");
}

/// Without a timber below there is nothing to screw down to, and that is said once for all walls.
#[test]
fn on_concrete_only_the_plate_holds_it() {
    let (mut s, _) = Fake::session();
    for (y, layers) in [(0.0, OUTER), (5000.0, "platte 12.5 GK; ständer 160")] {
        let more = json!({"layers": layers});
        wall(&mut s, [0.0, y, 0.0], [6000.0, y, 0.0], more);
    }
    let said = rule(&mut s, 1, json!({"foot_batten": "60x60"}));
    // These screws have no value for the bore, and that of the foot is about others.
    assert!(says(&said, "nichts anderes sagt."), "{said:?}");
    // Who screws the elements together after that still hears of it.
    let foot = json!({"wall": 1, "situation": "foot", "screw": "usual"});
    run(&mut s, "wall.edit", json!({"wall": 1, "base": RAW}));
    floor(&mut s, "platte 22");
    let said = run(&mut s, "wall.screws", foot);
    assert!(says(&said, "„vorgebohrt=beide“"), "{said:?}");
    for _ in 0..3 {
        run(&mut s, "edit.undo", json!({}));
    }
    let said = run(&mut s, "wall.edit", json!({"wall": 2, "details": GROUP}));
    // 120 - 60 - 12.5 are not enough, and that has to be seen, but not at every change.
    assert!(!says(&said, "üblich sind 48"), "{said:?}");
    let check = run(&mut s, "model.check", json!({}));
    let thin = "Anschlagholz (Wand 1, Wand 2): die Schrauben halten mit 45 bis 47,5 Gewinde, üblich sind 48.";
    let said = check.value["findings"].to_string();
    assert_eq!(said.matches("üblich sind 48").count(), 1, "{said}");
    assert!(said.contains(thin), "{said}");
    // 5700 / 350 = 16.3: 17 spacings.
    assert_eq!(screws(&mut s), [0.0, 34.0]);
    let told = run(&mut s, "wall.screws", json!({}));
    let place = "Anschlagholz an Decke (Wand 1, Wand 2): keine Schrauben, darunter liegt kein Holz";
    let own = told.notes.iter().filter(|note| note.de.starts_with(place));
    assert_eq!(own.count(), 1, "{told:?}");

    // Right before the heads there is no room for the driver, and there is no other side to drive them from.
    let beam = json!({"start": [0, 160, 30], "end": [6000, 160, 30], "width": 200, "height": 60});
    run(&mut s, "beam.create", beam);
    let told = run(&mut s, "wall.screws", json!({}));
    let blocked = "Anschlagholz an Schwelle (Wand 1): keine Schrauben, hinter den Köpfen ist #41 im Weg: Platz ist für 100, Schraube und Schrauber brauchen 270.";
    assert!(told.notes.iter().any(|note| note.de == blocked), "{told:?}");
    run(&mut s, "edit.undo", json!({}));
    let said = rule(&mut s, 1, json!({"foot_batten_screw": "8x80"}));
    let longer = "Mit „anschlagholz_schraube=8“ ohne Länge sucht das Programm eine, die passt.";
    assert!(says(&said, longer), "{said:?}");
}

/// What somebody did to a row stays at its place when a door before it changes the pieces, in a file and in a copy.
#[test]
fn rows_changed_by_hand_stay_where_they_are() {
    let mut s = on_floor(RAW);
    door(&mut s, 1, 2000.0, 1010.0);
    let joint = |s: &mut Session, wanted: &str| {
        run(s, "edit.select", json!({"mode": "none"}));
        let told = run(s, "wall.screws", json!({}));
        let rows = told.value["rows"].as_array().unwrap().clone();
        let own = rows.iter().find(|own| own["key"] == wanted).unwrap();
        own["joint"].as_u64().unwrap()
    };
    for key in ["batten_plate/w1/o1", "batten_floor/w1/o1"] {
        let own = joint(&mut s, key);
        let longer = json!({"joint": own, "params": {"length": 130}});
        run(&mut s, "joint.edit", longer);
    }
    let down = joint(&mut s, "batten_floor/w1/start");
    run(&mut s, "joint.delete", json!({"joint": down}));
    let states = |s: &mut Session| -> Vec<(String, String)> {
        let own = rows(s).into_iter();
        own.map(|(key, state, _)| (key, state)).collect()
    };
    let expected = [
        ("batten_floor/w1/o1", "by_hand"),
        ("batten_floor/w1/start", "deleted"),
        ("batten_plate/w1/o1", "by_hand"),
        ("batten_plate/w1/start", "rule"),
    ]
    .map(|(key, state)| (key.to_owned(), state.to_owned()));
    assert_eq!(states(&mut s), expected);
    // The door goes 200 on, and the row behind it stays where it is in what is left there.
    let on = json!({"opening": 1, "position": 2200});
    run(&mut s, "wall.opening", on);
    assert_eq!(states(&mut s), expected);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let (mut other, _) = Fake::session();
    run(&mut other, "file.open", json!({"path": path}));
    assert_eq!(states(&mut other), expected);

    // Without its timber there is no row, and nothing to say about it.
    let own = battens(&other)[0].0;
    let said = run(&mut other, "edit.delete", json!({"elements": [own]}));
    assert!(!says(&said, "keine Schrauben"), "{said:?}");
    assert_eq!(battens(&other).len(), 1);

    run(&mut s, "edit.select", json!({"mode": "all"}));
    run(&mut s, "modify.copy", json!({"by": [0, 20_000, 0]}));
    let copied = states(&mut s);
    let of = |state: &str| copied.iter().filter(|own| own.1 == state).count();
    assert_eq!(
        ["rule", "deleted", "by_hand"].map(of),
        [2, 2, 4],
        "{copied:?}"
    );
}

/// A copied wall on the same floor has its rows from the rule, as many as the first one, and no joints beside them: those of
/// the timber and those through the plate.
#[test]
fn a_copy_has_the_rows_of_its_rule_and_no_more() {
    let listed = |s: &Session| -> f64 {
        let all = s.joints().into_iter();
        let own = all.filter_map(|view| view.params["count"].as_f64());
        own.sum()
    };
    for (values, screws) in [
        // 5700 / 350 = 16.3: 17 spacings.
        (json!({"foot_batten": "60x60"}), 35.0),
        (json!({"screw": "8x300"}), 0.0),
    ] {
        let (mut s, _) = Fake::session();
        let floor = json!({"outline": [[-3000, -6000, 0], [9000, -6000, 0], [9000, 9000, 0], [-3000, 9000, 0]], "along": [0, 1, 0],
            "height": 0, "measure": "bottom", "joist_height": 240, "above": "platte 22", "lift_above": false});
        run(&mut s, "floor.create", floor);
        let more = json!({"layers": OUTER});
        wall(&mut s, [0.0, 0.0, RAW], [6000.0, 0.0, RAW], more);
        rule(&mut s, 1, values);
        let before = listed(&s);
        assert!(
            before > 0.0 && (screws == 0.0 || before == screws),
            "{before}"
        );
        let parts = s.elements().into_iter();
        let parts = parts.filter(|own| own.group == "Wand 1").map(|own| own.id);
        let parts: Vec<u64> = parts.collect();
        let said = run(
            &mut s,
            "modify.copy",
            json!({"elements": parts, "by": [0, 3000, 0]}),
        );
        let own = rows(&mut s);
        let sum = |wall: &str| -> f64 {
            let own = own.iter().filter(|(key, ..)| key.contains(wall));
            own.filter_map(|(_, _, own)| Some(own.as_ref()?[0])).sum()
        };
        assert_eq!(
            [sum("/w1/"), sum("/w2/"), listed(&s)],
            [before, before, 2.0 * before]
        );
        assert!(!says(&said, "nicht kopierten"), "{said:?}");
    }
}

/// Section 11.5: with an installation layer of 60 the timber is its lowest batten. The room side is at y = 0, so the sheet
/// takes 12.5, the layer lies from -72.5 to -12.5, and the timber fills it up to 322.
#[test]
fn battens_further_inside_make_room_for_it() {
    let boxes = |s: &Session, kind: &str| -> Vec<([f64; 3], [f64; 3], f64)> {
        let all = s.elements().into_iter();
        let own = all.filter(|own| own.name == kind);
        own.map(|own| {
            let place = s.place(own.id).unwrap();
            (place.low, place.high, own.length)
        })
        .collect()
    };
    for (word, name) in [("konterlattung", "Konterlatte"), ("lattung", "Latte")] {
        let (mut s, _) = Fake::session();
        floor(&mut s, "platte 22");
        let layers = format!("platte 12.5 GK; {word} 60; platte 15 OSB; ständer 160");
        let more = json!({"layers": layers});
        wall(&mut s, [0.0, 0.0, RAW], [6000.0, 0.0, RAW], more);
        door(&mut s, 1, 2000.0, 1010.0);
        let before = boxes(&s, name);
        let said = rule(&mut s, 1, json!({"foot_batten": "60x60"}));
        assert!(!says(&said, "stecken beide ineinander"), "{said:?}");
        let own: Vec<_> = battens(&s).iter().map(|own| (own.1, own.2)).collect();
        let first = ([0.0, -72.5, 262.0], [2000.0, -12.5, 322.0]);
        assert_eq!((own.len(), own[0]), (2, first), "{word}");

        let after = boxes(&s, name);
        let is_low = |own: &&([f64; 3], [f64; 3], f64)| own.0[2] < 322.0 - 0.01;
        assert!(before.iter().any(|own| is_low(&own)), "{word}");
        assert_eq!(after.iter().filter(is_low).count(), 0, "{word}: {after:?}");
        if word == "lattung" {
            // The lowest ones are gone, and the others are what they were.
            let low = before.iter().filter(is_low).count();
            assert_eq!(after.len(), before.len() - low);
        } else {
            assert_eq!(after.len(), before.len());
            for (was, is) in before.iter().zip(&after) {
                let from = was.0[2].max(322.0);
                assert!((is.0[2] - from).abs() < 0.01, "{was:?} {is:?}");
                assert_eq!(is.1, was.1);
                assert!((is.2 - (was.1[2] - from)).abs() < 0.01, "{was:?} {is:?}");
            }
        }

        // In 40 there is no room for 60. That is said, and nothing is cut.
        let thin = json!({"wall": 1, "layers": format!("platte 12.5 GK; {word} 40; platte 15 OSB; ständer 160")});
        let said = run(&mut s, "wall.edit", thin);
        let tight = "Das Anschlagholz ist 60 mm breit, die nächste Platte auf der Raumseite aber nur 40 mm entfernt: Wand 1.";
        assert!(says(&said, tight), "{said:?}");
    }
}

/// It is laid on the site: the element weighs and hangs as before, and yet the timber is on every list and in every file.
#[cfg(feature = "kernel")]
#[test]
fn it_belongs_to_the_site_and_not_to_the_element() {
    let dir = tempfile::tempdir().unwrap();
    let export = |s: &mut Session, command: &str, name: &str, layout: &str| {
        let path = dir.path().join(name);
        let mut params = json!({"path": path});
        if !layout.is_empty() {
            params["layout"] = json!(layout);
            params["language"] = json!("de");
        }
        let done = run(s, command, params);
        (done.value, std::fs::read_to_string(path).unwrap())
    };
    let weights = |s: &mut Session| -> Vec<f64> {
        let (list, _) = export(s, "list.export", "elements.csv", "elements");
        let list = list["elements"].as_array().unwrap().iter();
        list.map(|own| own["weight"].as_f64().unwrap()).collect()
    };
    // The weights come from the solids, so this one needs the real kernel.
    let mut s = Session::new(std::sync::Arc::new(frato_session::KernelGeometry));
    stand(&mut s, RAW);
    door(&mut s, 1, 2000.0, 1010.0);
    let with = weights(&mut s);
    // 60 x 60 x 4990 of C24 are more than 7 kg; the bores in the plate are less than 0.1.
    rule(&mut s, 1, json!({"foot_batten": "none"}));
    let without = weights(&mut s);
    assert!(!with.is_empty());
    assert_eq!(with.len(), without.len());
    for (with, without) in with.iter().zip(&without) {
        assert!((with - without).abs() < 0.2, "{with} {without}");
    }
    run(&mut s, "edit.undo", json!({}));
    if battens(&s).is_empty() {
        run(&mut s, "edit.undo", json!({}));
    }
    assert_eq!(lengths(&s), [2000.0, 2990.0]);

    let (_, timber) = export(&mut s, "list.export", "timber.csv", "production");
    let line = |length: &str| {
        let mut lines = timber.lines();
        lines.any(|line| line.contains("Anschlagholz") && line.contains(length))
    };
    assert!(line("2000") && line("2990"), "{timber}");
    let (_, ifc) = export(&mut s, "file.export_ifc", "a.ifc", "");
    let lines = ifc.lines().filter(|line| line.contains("Anschlagholz"));
    let own = ["=IFCMEMBER(", "=IFCBEAM("].map(|class| {
        let own = lines.clone().filter(|line| line.contains(class));
        own.count()
    });
    assert_eq!(own, [2, 0]);
    let (_, btlx) = export(&mut s, "file.export_btlx", "a.btlx", "");
    assert!(btlx.contains("Anschlagholz"));

    let site = run(&mut s, "list.element_screws", json!({})).value["rows"].clone();
    let site = site.as_array().unwrap().iter();
    let own = site.filter(|own| own["situation"].as_str().unwrap().starts_with("batten_"));
    let own: Vec<_> = own.map(|own| (&own["in_workshop"], &own["head"])).collect();
    assert!(!own.is_empty());
    let expected = (&json!(false), &json!("flange"));
    assert!(own.iter().all(|own| *own == expected), "{own:?}");
    // The screws are in the room before the wall: only sheets that come before them later have to wait.
    let inner = "platte 15 OSB; ständer 160; platte 15 OSB";
    for (layers, waits) in [
        (inner.to_owned(), false),
        (format!("platte 12.5 GK; lattung 60; {inner}"), true),
    ] {
        run(&mut s, "wall.edit", json!({"wall": 1, "layers": layers}));
        let site = run(&mut s, "list.element_screws", json!({})).value["rows"].clone();
        for row in site.as_array().unwrap() {
            let sheets = row["stay_off"].as_array().unwrap().iter();
            let sheets: Vec<f64> = sheets
                .map(|id| s.place(id.as_u64().unwrap()).unwrap().low[1])
                .collect();
            assert_eq!(!sheets.is_empty(), waits, "{row}");
            assert!(sheets.iter().all(|low| *low > -12.6), "{row}");
        }
    }
}
