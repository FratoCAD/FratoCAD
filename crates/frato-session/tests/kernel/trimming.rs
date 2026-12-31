//! Trimming goes by the wood that can be seen of a timber, not by how long it is drawn.

use std::f64::consts::PI;

use frato_command::{CommandError, CommandHost, Message};
use frato_geom::DVec3;
use frato_session::Session;
use serde_json::{Value, json};

use super::common::*;
use super::real;

/// Volume and corners.
type Wood = (f64, std::collections::BTreeSet<[i64; 3]>);

fn length(session: &Session, id: u64) -> f64 {
    let elements = session.elements();
    elements.iter().find(|own| own.id == id).unwrap().length
}

fn assert_length(session: &Session, id: u64, by_hand: f64) {
    let found = length(session, id);
    assert!((found - by_hand).abs() < 1e-6, "{found}, by hand {by_hand}");
}

/// The same corners, and the same volume but for the noise of adding it up.
fn assert_same_wood(now: &Wood, was: &Wood) {
    assert_eq!(now.1, was.1);
    assert!((now.0 - was.0).abs() < 0.01, "{} and {}", now.0, was.0);
}

/// Every joint of the drawing does something.
fn assert_no_joint_sleeps(session: &Session) {
    for joint in session.joints() {
        assert_eq!(joint.issue, None, "{}", joint.id);
    }
}

fn refused(session: &mut Session, params: Value) -> Message {
    match run_err(session, "joint.trim", params) {
        CommandError::Refused(why) => why,
        other => panic!("{other:?}"),
    }
}

/// A rafter of 80 x 180 that rises 3 in 4 and is 5000 long, turned in plan, and a purlin of 140 x 160 across it with its
/// middle on the axis of the rafter, so far before the upper end.
struct Roof {
    turn: f64,
    backwards: bool,
    before_end: f64,
}

impl Roof {
    /// The place `along` the axis of the rafter from its foot, `aside` of it and `up` square to both.
    fn place(&self, along: f64, aside: f64, up: f64) -> DVec3 {
        let at = DVec3::new(0.8 * along - 0.6 * up, aside, 0.6 * along + 0.8 * up);
        self.turned(at)
    }

    fn turned(&self, at: DVec3) -> DVec3 {
        let (sin, cos) = self.turn.sin_cos();
        DVec3::new(at.x * cos - at.y * sin, at.x * sin + at.y * cos, at.z)
    }

    fn draw(&self, session: &mut Session) -> [u64; 2] {
        // Beams are drawn by the lower corner to the right of them.
        let ends = if self.backwards {
            [(5000.0, 40.0), (0.0, 40.0)]
        } else {
            [(0.0, -40.0), (5000.0, -40.0)]
        };
        let [start, end] = ends.map(|(x, y)| self.place(x, y, -90.0).to_array());
        let rafter = beam(session, start, end, 80.0, 180.0);
        let middle = 5000.0 - self.before_end;
        let corner = |y| {
            let at = DVec3::new(0.8 * middle + 70.0, y, 0.6 * middle - 80.0);
            self.turned(at).to_array()
        };
        let purlin = beam(session, corner(-1000.0), corner(1000.0), 140.0, 160.0);
        [rafter, purlin]
    }
}

#[test]
fn a_purlin_ends_a_rafter_however_far_that_is_drawn_beyond_it() {
    // The purlin is plumb, 140 thick, and the rafter has 0.8 of its length in plan. So its axis meets the side 70 / 0.8 =
    // 87.5 before the middle, and the timber keeps 80 x 180 x (5000 - distance - 87.5). The cut leans 0.75 against the
    // rafter, so the lower edge goes on for 90 x 0.75 = 67.5 beyond the axis: that is where the drawn end goes if it was more
    // than 1000 beyond the cut.
    let table = [
        (125.0, 68_940_000.0, 5000.0),
        (625.0, 61_740_000.0, 5000.0),
        (1250.0, 52_740_000.0, 3730.0),
        (2400.0, 36_180_000.0, 2580.0),
    ];
    for (before_end, volume_by_hand, drawn) in table {
        for (turn, backwards, is_cut) in [
            (0.0, false, false),
            (0.0, false, true),
            (0.0, true, false),
            (23_f64.to_radians(), false, true),
            (23_f64.to_radians(), true, true),
        ] {
            let roof = Roof {
                turn,
                backwards,
                before_end,
            };
            let mut session = real();
            let [rafter, purlin] = roof.draw(&mut session);
            if is_cut {
                // Plumb, 105 above the middle of the purlin.
                let at = 5000.0 - before_end + 105.0;
                let cut = json!({"elements": [rafter], "point": roof.place(at, 0.0, 0.0),
                    "normal": roof.turned(DVec3::X), "keep": roof.place(0.0, 0.0, 0.0)});
                run(&mut session, "joint.plane_cut", cut);
                // It leans too: its lower edge lies 67.5 further on, beyond the drawn end if the purlin is near that.
                let beyond = (at + 67.5 - 5000.0).max(0.0);
                let missing = 80.0 * beyond * beyond / 0.75 / 2.0;
                assert_volume(&mut session, rafter, 14_400.0 * at - missing);
            }
            let was = (fingerprint(&session), wood(&mut session, rafter));
            let outcome = run(
                &mut session,
                "joint.trim",
                json!({"guest": rafter, "host": purlin}),
            );
            let case = format!(
                "{before_end} {turn} {backwards} {is_cut}: {:?}",
                outcome.notes
            );
            assert!(
                (volume(&mut session, rafter) - volume_by_hand).abs() < 1.0,
                "{case}"
            );
            assert_length(&session, rafter, drawn);
            assert_volume(&mut session, purlin, 140.0 * 160.0 * 2000.0);
            assert_no_joint_sleeps(&session);
            // The foot stays where it was in the world: of its four corners none is new.
            let foot = |corners: &std::collections::BTreeSet<[i64; 3]>| {
                let low = corners.iter().filter(|corner| corner[2] < 15_000);
                low.copied().collect::<Vec<_>>()
            };
            let now = wood(&mut session, rafter);
            assert_eq!(foot(&now.1), foot(&was.1.1), "{case}");
            // The cut that lay in the wood that went has gone with it, and is told.
            let gone = is_cut && drawn < 5000.0;
            let told = outcome
                .notes
                .iter()
                .any(|note| note.de.contains("ist entfallen"));
            assert_eq!(told, gone, "{case}");
            run(&mut session, "edit.undo", json!({}));
            assert_eq!(session.elements().len(), 2);
            assert_same_wood(&wood(&mut session, rafter), &was.1);
            assert_length(&session, rafter, 5000.0);
            assert!(!was.0.is_empty());
        }
    }
}

/// A beam of 80 x 180 along X, 5000 long, whose measures are given from the end that stays.
struct Level {
    end: &'static str,
}

impl Level {
    fn x(&self, along: f64) -> f64 {
        if self.end == "end" {
            along
        } else {
            5000.0 - along
        }
    }

    /// A beam across from `from` on, so wide.
    fn across(&self, s: &mut Session, from: f64, z: f64, [w, h]: [f64; 2]) -> u64 {
        // Drawn along Y it lies on the low side of its line.
        let right = self.x(from).max(self.x(from + w));
        beam(s, [right, -1000.0, z], [right, 1000.0, z], w, h)
    }
}

#[test]
fn what_lies_in_the_wood_keeps_its_place_and_what_lay_in_the_rest_goes() {
    for end in ["end", "start"] {
        let own = Level { end };
        let mut session = real();
        let s = &mut session;
        let guest = beam(s, [0.0; 3], [5000.0, 0.0, 0.0], 80.0, 180.0);
        let host = own.across(s, 3000.0, 20.0, [100.0, 140.0]);
        // In the wood that stays: a bore, a notch 100 long and 40 deep, and a chamfer of 20 from 200 on.
        let bore = |x| json!({"elements": [guest], "start": [own.x(x), 40, 0], "direction": [0, 0, 1], "diameter": 20});
        let notch = |at| json!({"end": end, "at": at, "length": 100, "depth": 40, "side": "top"});
        run(s, "joint.drill", bore(2600.0));
        recess(s, guest, notch(2500.0));
        let [stop, open] = if end == "end" {
            ["from_start", "from_end"]
        } else {
            ["from_end", "from_start"]
        };
        run(
            s,
            "joint.chamfer",
            json!({"elements": [guest], "edges": "top_front", "size": 20, stop: 200, open: 0}),
        );
        let stays = session_joints(s);
        // And beyond the host: another bore, another notch, a half lap and a cut 600 before the end, in this order.
        run(s, "joint.drill", bore(4300.0));
        recess(s, guest, notch(600.0));
        let lap = own.across(s, 3900.0, 90.0, [80.0, 180.0]);
        run(s, "joint.half_lap", json!({"first": guest, "second": lap}));
        let cut = json!({"elements": [guest], "point": [own.x(4400.0), 0, 0],
            "normal": [1, 0, 0.75], "keep": [own.x(2000.0), 40, 90]});
        run(s, "joint.plane_cut", cut);
        let goes: Vec<u64> = session_joints(s)
            .into_iter()
            .filter(|id| !stays.contains(id))
            .collect();
        // One bore goes on into a board beside the beam, which keeps it.
        let ends = [own.x(3600.0), own.x(4000.0)];
        let (from, to) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
        let board = beam(s, [from, 80.0, 0.0], [to, 80.0, 0.0], 60.0, 180.0);
        run(
            s,
            "joint.drill",
            json!({"elements": [guest, board], "start": [own.x(3800.0), 0, 90], "direction": [0, 1, 0], "diameter": 20}),
        );
        assert_no_joint_sleeps(s);
        let before = wood(s, guest);

        let outcome = run(s, "joint.trim", json!({"guest": guest, "host": host}));
        assert_length(s, guest, 3000.0);
        // The chamfer is missing where the notch is.
        let by_hand = 14_400.0 * 3000.0 - PI * 100.0 * 180.0 - 320_000.0 - 200.0 * 2700.0;
        assert_volume(s, guest, by_hand);
        assert_volume(s, lap, 80.0 * 180.0 * 2000.0);
        assert_volume(s, board, 60.0 * 180.0 * 400.0 - PI * 100.0 * 60.0);
        // Nothing of what stays has moved: every corner behind the new end was there before.
        let is_new = |corner: &&[i64; 3]| !before.1.contains(*corner);
        let now = wood(s, guest);
        let at_cut = (own.x(3000.0) * 100.0).round() as i64;
        assert!(
            now.1
                .iter()
                .filter(is_new)
                .all(|corner| corner[0] == at_cut)
        );
        assert_no_joint_sleeps(s);
        let left = session_joints(s);
        assert!(stays.iter().all(|id| left.contains(id)));
        assert!(!goes.iter().any(|id| left.contains(id)));
        let told = outcome.notes.iter().map(|note| note.de.as_str());
        let told = told
            .filter(|note| note.contains("entfallen"))
            .collect::<String>();
        assert!(
            goes.iter().all(|id| told.contains(&id.to_string())),
            "{told}"
        );
        run(s, "edit.undo", json!({}));
        assert_same_wood(&wood(s, guest), &before);
        assert_length(s, guest, 5000.0);
    }
}

fn session_joints(session: &Session) -> Vec<u64> {
    session.joints().iter().map(|joint| joint.id).collect()
}

/// What was made at the end that is cut off has gone with it. None of it may turn up at the new end.
#[test]
fn a_joint_at_the_end_that_goes_is_gone_and_named() {
    type Make = fn(&mut Session, &Level, u64);
    let kinds: [(&str, Make); 6] = [
        ("tenon", |s, own, guest| {
            let host = own.across(s, 5000.0, 0.0, [200.0, 180.0]);
            run(s, "joint.tenon", json!({"guest": guest, "host": host}));
        }),
        ("trim", |s, own, guest| {
            let host = own.across(s, 4600.0, 0.0, [200.0, 180.0]);
            run(s, "joint.trim", json!({"guest": guest, "host": host}));
        }),
        ("trim nearly 1000 beyond the new end", |s, own, guest| {
            let host = own.across(s, 4050.0, 0.0, [200.0, 180.0]);
            run(s, "joint.trim", json!({"guest": guest, "host": host}));
        }),
        ("end cut", |s, own, guest| {
            run(
                s,
                "joint.end_cut",
                json!({"element": guest, "end": own.end, "tilt": 0.3}),
            );
        }),
        ("head", |s, own, guest| {
            let head = json!({"elements": [guest], "end": own.end, "length": 150, "depth": 60, "shape": "slope"});
            run(s, "joint.head", head);
        }),
        ("tenon without wood", |s, own, guest| {
            // It sleeps, and must not wake up at the new end, 900 before its host.
            let host = own.across(s, 5000.0, 0.0, [200.0, 180.0]);
            run(s, "joint.tenon", json!({"guest": guest, "host": host}));
            let back = own.x(3900.0) - own.x(5000.0);
            let away = json!({"elements": [host], "by": [back, 0, 0]});
            run(s, "modify.move", away);
        }),
    ];
    for (kind, make) in kinds {
        for end in ["end", "start"] {
            let own = Level { end };
            let mut session = real();
            let s = &mut session;
            let guest = beam(s, [0.0; 3], [5000.0, 0.0, 0.0], 80.0, 180.0);
            let host = own.across(s, 3000.0, 20.0, [100.0, 140.0]);
            make(s, &own, guest);
            let old = session_joints(s);
            let outcome = run(s, "joint.trim", json!({"guest": guest, "host": host}));
            assert_volume(s, guest, 14_400.0 * 3000.0);
            assert_no_joint_sleeps(s);
            let left = session_joints(s);
            assert!(
                !left.contains(&old[0]) && left.len() == 1,
                "{kind}: {left:?}"
            );
            let told = outcome
                .notes
                .iter()
                .any(|note| note.de.contains("entfallen"));
            assert!(told, "{kind}: {:?}", outcome.notes);
        }
    }
}

/// The side that was clicked stays, else the longer part of the wood that can be seen.
#[test]
fn the_side_that_was_clicked_stays_and_else_the_longer_one() {
    // Drawn from 0 to `drawn`, cut off square or trimmed at `seen`; the host goes from `from` to `from` + 100.
    let cases = [
        // Without a cut: as before, the end nearer to the host goes.
        (2000.0, 2000.0, 700.0, None, 1200.0),
        (2000.0, 2000.0, 1300.0, None, 1300.0),
        // Of 0 to 1000 there are 600 before the host and 300 behind it, although the drawn start is nearer.
        (1950.0, 1000.0, 600.0, None, 600.0),
        (2000.0, 2000.0, 700.0, Some(100.0), 700.0),
        (2000.0, 2000.0, 1300.0, Some(1900.0), 600.0),
        (5000.0, 5000.0, 3000.0, Some(4900.0), 1900.0),
        (5000.0, 5000.0, 3000.0, Some(100.0), 3000.0),
        // Another timber ends the wood beyond its drawn end, and what lies there counts as well.
        (2000.0, 2750.0, 1000.0, Some(2370.0), 1650.0),
        (600.0, 1450.0, 470.0, None, 880.0),
        (1000.0, 1850.0, 1050.0, Some(1700.0), 700.0),
        (1000.0, 1850.0, 1050.0, Some(500.0), 1050.0),
    ];
    for (drawn, seen, from, clicked, stays) in cases {
        let mut session = real();
        let s = &mut session;
        let guest = beam(s, [0.0; 3], [drawn, 0.0, 0.0], 80.0, 180.0);
        let host = Level { end: "end" }.across(s, from, 20.0, [100.0, 140.0]);
        if seen < drawn {
            let cut = json!({"elements": [guest], "point": [seen, 0, 0], "normal": [1, 0, 0], "keep": [0, 0, 0]});
            run(s, "joint.plane_cut", cut);
        }
        if seen > drawn {
            let far = Level { end: "end" }.across(s, seen, 20.0, [100.0, 140.0]);
            run(s, "joint.trim", json!({"guest": guest, "host": far}));
            assert_volume(s, guest, 14_400.0 * seen);
        }
        let mut params = json!({"guest": guest, "host": host});
        if let Some(x) = clicked {
            params["near"] = json!([x, 0, 90]);
        }
        run(s, "joint.trim", params);
        assert_volume(s, guest, 14_400.0 * stays);
        assert_no_joint_sleeps(s);
    }
    // A click somewhere else says nothing.
    let mut session = real();
    let s = &mut session;
    let guest = beam(s, [0.0; 3], [2000.0, 0.0, 0.0], 80.0, 180.0);
    let host = Level { end: "end" }.across(s, 700.0, 20.0, [100.0, 140.0]);
    let aside = json!({"guest": guest, "host": host, "near": [100, 500, 90]});
    let why = refused(s, aside);
    assert!(
        why.de.starts_with("Der Punkt liegt nicht auf"),
        "{}",
        why.de
    );
}

/// The host spans 1900 to 2100. A tie keeps the drilled 1900 at the start, unless the tail was clicked.
#[test]
fn the_tail_must_be_longer_by_more_than_the_trim_tolerance() {
    // At 4000 the rounded sum is just below the limit; the very next length is above it.
    let tie = 4000.0_f64 + 1e-9;
    for (length, click, start) in [
        (4000.0, None, true),
        (tie, None, true),
        (tie.next_up(), None, false),
        (4000.0, Some(3900), false),
        (tie.next_up(), Some(100), true),
    ] {
        let s = &mut real();
        let guest = beam(s, [0.0; 3], [length, 0.0, 0.0], 100.0, 200.0);
        let bore = json!({"elements": [guest], "start": [500,50,200], "direction": [0,0,-1], "diameter": 16});
        run(s, "joint.drill", bore);
        let host = beam(s, [2100.0, -500.0, 0.0], [2100.0, 500.0, 0.0], 200.0, 200.0);
        let mut trim = json!({"guest": guest, "host": host});
        if let Some(x) = click {
            trim["near"] = json!([x, 50, 0]);
        }
        run(s, "joint.trim", trim);
        let corners = wood(s, guest).1;
        let ends = [corners.first().unwrap()[0], corners.last().unwrap()[0]];
        assert_eq!(
            ends,
            if start {
                [0, 190_000]
            } else {
                [210_000, 400_000]
            }
        );
        let hole = if start { PI * 8.0 * 8.0 * 200.0 } else { 0.0 };
        assert_volume(s, guest, 38_000_000.0 - hole);
    }
}

/// A beam goes into a post at its side and comes out at its top. The part above is cut level there, or told that it cannot
/// be; it never goes unasked.
#[test]
fn the_part_that_comes_out_of_the_end_of_a_post_stays_or_is_refused() {
    // The post stands from 1000 to 1140. The axis begins at 0;0;0, is 5000 long and rises so much in 1; it meets the side of the
    // post so far below its top.
    // Rising 3 in 4 it meets the side after 1000 / 0.8 = 1250 and the top, 40 higher, after (750 + 40) / 0.6 = 1316.667. So
    // 3683.333 stay above it.
    // Rising 1 in 20 it meets the side after 1000 x 1.0012492 = 1001.2492 and comes out of the top 100 further on, but no
    // saw cuts at less than 6 degrees.
    let steep = (0.75, 40.0, 1250.0, Some(3_683.333_333));
    let flat = (0.05, 5.0, 1_001.249_220, None);
    for (rise, below, before, beyond) in [steep, flat] {
        for (clicked, wants_low) in [(None, false), (Some(4000.0), false), (Some(400.0), true)] {
            let mut session = real();
            let s = &mut session;
            let long = f64::hypot(1.0, rise);
            let axis = DVec3::new(1.0 / long, 0.0, rise / long);
            let up = DVec3::new(-axis.z, 0.0, axis.x);
            // Beams are drawn by a lower corner.
            let corner = |along: f64| (axis * along - up * 90.0 - DVec3::Y * 40.0).to_array();
            let guest = beam(s, corner(0.0), corner(5000.0), 80.0, 180.0);
            let top = 1000.0 * rise + below;
            let post = beam(
                s,
                [1000.0, -70.0, -900.0],
                [1000.0, -70.0, top],
                140.0,
                140.0,
            );
            let mut params = json!({"guest": guest, "host": post});
            if let Some(along) = clicked {
                params["near"] = json!((axis * along).to_array());
            }
            let stays = if wants_low { Some(before) } else { beyond };
            let Some(stays) = stays else {
                let was = fingerprint(s);
                let why = refused(s, params);
                let is_told =
                    why.de.contains("beginnt am Ende") && why.de.contains("nur der andere Teil");
                assert!(is_told, "{}", why.de);
                assert_eq!(fingerprint(s), was);
                continue;
            };
            run(s, "joint.trim", params);
            assert_volume(s, guest, 14_400.0 * stays);
            assert_no_joint_sleeps(s);
        }
    }
}

/// Of a row the fasteners stay that still hold, as after a plane cut at the same place.
#[test]
fn a_row_of_fasteners_stays_as_long_as_one_of_them_holds() {
    // Two beams side by side, and the first one ends at 2900. A row along them from `first`, 300 apart, of which so many lie
    // before that.
    let bolts = json!({"kind": "bolt", "diameter": 12});
    let screws =
        json!({"kind": "screw", "diameter": 8, "length": 140, "rows": 2, "row_spacing": 60});
    let dowels = json!({"kind": "dowel", "diameter": 12});
    let cases = [
        (&bolts, 1500, 10, Some("5 von 10")),
        (&screws, 2700, 2, Some("2 von 4")),
        (&dowels, 2700, 2, Some("1 von 2")),
        (&bolts, 3500, 3, None),
        (&dowels, 3500, 1, None),
    ];
    for (parts, first, count, short) in cases {
        let draw = |s: &mut Session| {
            let guest = beam(s, [0.0; 3], [5000.0, 0.0, 0.0], 80.0, 180.0);
            let other = beam(s, [500.0, 80.0, 0.0], [4900.0, 80.0, 0.0], 80.0, 180.0);
            let mut row = parts.clone();
            for (name, value) in [
                ("start", json!([first, -1, 60])),
                ("direction", json!([0, 1, 0])),
                ("along", json!([1, 0, 0])),
                ("count", json!(count)),
                ("spacing", json!(300)),
            ] {
                row[name] = value;
            }
            let row = made(&run(s, "fastener.create", row), "joint");
            (guest, other, row)
        };
        let mut session = real();
        let s = &mut session;
        let (guest, other, row) = draw(s);
        assert_no_joint_sleeps(s);
        let host = Level { end: "end" }.across(s, 2900.0, 20.0, [100.0, 140.0]);
        let outcome = run(s, "joint.trim", json!({"guest": guest, "host": host}));
        // What keeps a row from holding is known when the solids are.
        let left = [guest, other].map(|id| wood(s, id));
        let own = s.joints().into_iter().find(|joint| joint.id == row);
        let Some(short) = short else {
            assert!(own.is_none(), "{first}");
            assert_volume(s, guest, 14_400.0 * 2900.0);
            assert_volume(s, other, 14_400.0 * 4400.0);
            let named = format!("Verbindung #{row} ist entfallen");
            assert!(outcome.notes.iter().any(|note| note.de.starts_with(&named)));
            continue;
        };
        let issue = own.unwrap().issue.unwrap();
        assert!(issue.de.contains(short), "{}", issue.de);
        let mut session = real();
        let p = &mut session;
        draw(p);
        let cut = json!({"elements": [guest], "point": [2900, 0, 0], "normal": [1, 0, 0], "keep": [0, 0, 0]});
        run(p, "joint.plane_cut", cut);
        for (id, left) in [guest, other].into_iter().zip(&left) {
            assert_same_wood(left, &wood(p, id));
        }
    }
    // Three beams side by side: beyond the cut the bolts hold the two others, with all their holes.
    let mut session = real();
    let s = &mut session;
    let guest = beam(s, [0.0; 3], [5000.0, 0.0, 0.0], 80.0, 180.0);
    let others = [80.0, 160.0].map(|y| beam(s, [500.0, y, 0.0], [4900.0, y, 0.0], 80.0, 180.0));
    let mut row = bolts.clone();
    row["start"] = json!([3500, -1, 60]);
    row["direction"] = json!([0, 1, 0]);
    row["along"] = json!([1, 0, 0]);
    row["count"] = json!(3);
    row["spacing"] = json!(300);
    let row = made(&run(s, "fastener.create", row), "joint");
    let host = Level { end: "end" }.across(s, 2900.0, 20.0, [100.0, 140.0]);
    let was = others.map(|id| wood(s, id));
    let outcome = run(s, "joint.trim", json!({"guest": guest, "host": host}));
    assert_volume(s, guest, 14_400.0 * 2900.0);
    for (id, was) in others.iter().zip(&was) {
        assert_same_wood(&wood(s, *id), was);
    }
    let own = s.joints().into_iter().find(|joint| joint.id == row);
    assert_eq!(own.unwrap().elements, others);
    assert_no_joint_sleeps(s);
    let told = format!("Verbindung #{row} geht nicht mehr durch #{guest}");
    assert!(outcome.notes.iter().any(|note| note.de.starts_with(&told)));
}

#[test]
fn a_gap_is_told_with_its_length_and_the_line_that_closes_it() {
    // The end that is drawn, the one that a cut leaves, where the host begins.
    let cases = [
        (3750.0, 3750.0, 5000.0, 1250),
        (5000.0, 3000.0, 3500.0, 500),
    ];
    for (drawn, seen, from, gap) in cases {
        let mut session = real();
        let s = &mut session;
        let guest = beam(s, [0.0; 3], [drawn, 0.0, 0.0], 80.0, 180.0);
        let host = Level { end: "end" }.across(s, from, 20.0, [100.0, 140.0]);
        if seen < drawn {
            let cut = json!({"elements": [guest], "point": [seen, 0, 0], "normal": [1, 0, 0], "keep": [0, 0, 0]});
            run(s, "joint.plane_cut", cut);
        }
        let before = fingerprint(s);
        let pair = json!({"guest": guest, "host": host});
        let why = refused(s, pair.clone());
        let line = format!("„länge #{guest} änderung={gap} ende=ende“");
        assert_eq!(
            why.de,
            format!("#{guest} endet {gap} vor #{host}. {line} verlängert es.")
        );
        assert_eq!(fingerprint(s), before);
        let next = why.next.unwrap();
        run(s, next.id, next.params.into());
        run(s, "joint.trim", pair);
        assert_volume(s, guest, 14_400.0 * from);
        assert_no_joint_sleeps(s);
    }
    // Beside the host there is nothing to make longer: its axis passes 500 above.
    let mut session = real();
    let s = &mut session;
    let guest = beam(s, [0.0; 3], [2000.0, 0.0, 0.0], 80.0, 180.0);
    let host = Level { end: "end" }.across(s, 3000.0, 590.0, [100.0, 140.0]);
    let why = refused(s, json!({"guest": guest, "host": host}));
    assert!(
        why.de.contains("treffen sich nicht") && why.next.is_none(),
        "{}",
        why.de
    );
}

/// Named without an order, the timber that runs through the other one is cut; if both do, somebody has to say which.
#[test]
fn of_two_timbers_the_one_that_runs_through_the_other_is_cut() {
    let mut session = real();
    let s = &mut session;
    let guest = beam(s, [0.0; 3], [5000.0, 0.0, 0.0], 80.0, 180.0);
    // Its middle lies 20 above the top of the beam.
    let high = Level { end: "end" }.across(s, 3000.0, 60.0, [100.0, 280.0]);
    run(s, "joint.trim", json!({"elements": [high, guest]}));
    assert_volume(s, guest, 14_400.0 * 3000.0);

    let other = beam(s, [0.0, 3000.0, 0.0], [5000.0, 3000.0, 0.0], 80.0, 180.0);
    let across = beam(s, [2600.0, 0.0, 0.0], [2600.0, 6000.0, 0.0], 80.0, 180.0);
    let before = fingerprint(s);
    let why = refused(s, json!({"elements": [other, across]}));
    let lines = [(other, across), (across, other)].map(|(a, b)| format!("„anpassen #{a} #{b}“"));
    assert!(lines.iter().all(|line| why.de.contains(line)), "{}", why.de);
    assert_eq!(fingerprint(s), before);
    let next = why.next.unwrap();
    run(s, next.id, next.params.into());
    // The part behind the crossing beam is shorter: 2520 of 5000 stay before it.
    assert_volume(s, other, 14_400.0 * 2520.0);
}

/// Cut off, the timber stays drawn as long as it was. Then its drawn ends go to where it can be seen to end, and nothing
/// else changes.
#[test]
fn a_timber_is_drawn_as_long_as_it_can_be_seen_to_be() {
    // Along its axis from 0 to 5000, a square cut at 3000 and a slanting one 300 from the start, which leans 0.75 and so
    // begins 0.75 x 90 = 67.5 before that. Drawn from 232.5 to 3000 it is 2767.5 long and keeps 80 x 180 x 2700.
    for (backwards, turn) in [(false, 0.0), (true, 0.0), (false, 23.0), (true, 23.0)] {
        let mut session = real();
        let s = &mut session;
        let ends = if backwards {
            [[5000.0, 80.0, 0.0], [0.0, 80.0, 0.0]]
        } else {
            [[0.0; 3], [5000.0, 0.0, 0.0]]
        };
        let timber = beam(s, ends[0], ends[1], 80.0, 180.0);
        let cut = |x: f64, normal: [f64; 3], keep: f64| json!({"elements": [timber], "point": [x, 40, 90], "normal": normal, "keep": [keep, 40, 90]});
        let bore = json!({"elements": [timber], "start": [2600, 40, 0], "direction": [0, 0, 1], "diameter": 20});
        run(s, "joint.drill", bore);
        run(s, "joint.plane_cut", cut(300.0, [-1.0, 0.0, 0.75], 2000.0));
        let stays = session_joints(s);
        // Slanting and beyond the next one, it cuts nothing in the end.
        run(s, "joint.plane_cut", cut(4000.0, [1.0, 0.0, 0.75], 2000.0));
        let outcome = run(s, "joint.plane_cut", cut(3000.0, [1.0, 0.0, 0.0], 2000.0));
        let next = outcome.notes.iter().find_map(|note| {
            let is_it = note.de.contains("ist gekappt; gezeichnet bleibt 5000,0")
                && note.de.contains(&format!("„länge #{timber} sichtbar=ja“"));
            note.next.clone().filter(|_| is_it)
        });
        let next = next.unwrap_or_else(|| panic!("{:?}", outcome.notes));
        let about = json!({"elements": [timber], "axis": [0, 0, 1], "angle": f64::to_radians(turn), "centre": [0, 0, 0]});
        if turn > 0.0 {
            run(s, "modify.rotate", about);
        }
        let before = wood(s, timber);
        assert_volume(s, timber, 14_400.0 * 2700.0 - PI * 100.0 * 180.0);

        run(s, next.id, next.params.clone().into());
        assert_length(s, timber, 2767.5);
        assert_same_wood(&wood(s, timber), &before);
        assert_eq!(session_joints(s), stays);
        assert_no_joint_sleeps(s);
        // Once more there is nothing to do, and no step to take back.
        let again = run(s, next.id, next.params.into());
        assert!(
            again
                .notes
                .iter()
                .any(|note| note.de.starts_with("Nichts geändert"))
        );
        run(s, "edit.undo", json!({}));
        assert_length(s, timber, 5000.0);
        assert_same_wood(&wood(s, timber), &before);
        assert_eq!(session_joints(s).len(), stays.len() + 2);
    }
}

/// A tenon stands out over the drawn end and stays; a slanting end cut that a plane cut goes through is counted from the
/// drawn end, so that end cannot move.
#[test]
fn joints_at_the_ends_stay_as_they_are_or_hold_the_drawn_end() {
    let mut session = real();
    let s = &mut session;
    let timber = beam(s, [0.0; 3], [5000.0, 0.0, 0.0], 80.0, 180.0);
    let post = beam(s, [-200.0, -500.0, 0.0], [-200.0, 500.0, 0.0], 200.0, 180.0);
    let post = json!({"guest": timber, "host": post});
    run(s, "joint.tenon", post);
    let cut = json!({"elements": [timber], "point": [3000, 0, 0], "normal": [1, 0, 0], "keep": [0, 0, 0]});
    run(s, "joint.plane_cut", cut);
    let before = wood(s, timber);
    let visible = json!({"elements": [timber], "visible": true});
    run(s, "modify.length", visible);
    assert_length(s, timber, 3000.0);
    assert_same_wood(&wood(s, timber), &before);
    assert_no_joint_sleeps(s);
    assert_eq!(session_joints(s).len(), 1);

    let slanting = beam(s, [0.0, 3000.0, 0.0], [5000.0, 3000.0, 0.0], 80.0, 180.0);
    // It leans 1 to 1 and so takes a wedge of 180; the plane cut takes the last 50.
    let end = json!({"element": slanting, "end": "end", "tilt": PI / 4.0});
    run(s, "joint.end_cut", end);
    let cut = json!({"elements": [slanting], "point": [4950, 3000, 0], "normal": [1, 0, 0], "keep": [0, 3000, 0]});
    run(s, "joint.plane_cut", cut);
    let before = fingerprint(s);
    let visible = json!({"elements": [slanting], "visible": true});
    let why = run_err(s, "modify.length", visible);
    let from_end = "zählt ab dem gezeichneten Ende";
    assert!(matches!(why, CommandError::Refused(why) if why.de.contains(from_end)));
    assert_eq!(fingerprint(s), before);

    // Another timber would lose its lap with the wood that is only drawn. Named together with one that could be drawn
    // shorter, it is this one that is told.
    let [free, lapped] = [4000.0, 5000.0].map(|y| {
        let beam = beam(s, [0.0, y, 0.0], [5000.0, y, 0.0], 80.0, 180.0);
        let cut = json!({"elements": [beam], "point": [3000, y, 0], "normal": [1, 0, 0], "keep": [0, y, 0]});
        (beam, cut)
    });
    let across = beam(
        s,
        [4500.0, 4700.0, 90.0],
        [4500.0, 5300.0, 90.0],
        80.0,
        180.0,
    );
    let lap = run(
        s,
        "joint.half_lap",
        json!({"first": lapped.0, "second": across}),
    );
    let lap = made(&lap, "joint");
    for (_, cut) in [&free, &lapped] {
        run(s, "joint.plane_cut", cut.clone());
    }
    let before = fingerprint(s);
    let visible = json!({"elements": [free.0, lapped.0], "visible": true});
    let CommandError::Refused(why) = run_err(s, "modify.length", visible) else {
        panic!("not refused");
    };
    let told = [
        format!("Verbindung #{lap} sitzt an #{}", lapped.0),
        format!("verlöre #{across}"),
    ];
    assert!(told.iter().all(|told| why.de.contains(told)), "{}", why.de);
    assert_eq!(fingerprint(s), before);
    for (name, value) in [
        ("end", json!("end")),
        ("by", json!(100)),
        ("length", json!(3000)),
    ] {
        let mut both = json!({"elements": [slanting], "visible": true});
        both[name] = value;
        let why = run_err(s, "modify.length", both);
        assert!(matches!(why, CommandError::BadParameter { name: ref own, .. } if own == name));
    }
}

/// The new end goes through a bore whose middle lies beyond it. What the bore takes from the wood that stays is gone.
#[test]
fn a_bore_that_the_new_end_goes_through_still_cuts() {
    // Radius 30, the middle 20 beyond the end: a piece of the round 10 high goes, 80 deep.
    let round = 900.0 * f64::acos(20.0 / 30.0) - 20.0 * f64::sqrt(500.0);
    let by_hand = 14_400.0 * 2920.0 - 80.0 * round;
    for is_trimmed in [true, false] {
        let mut session = real();
        let s = &mut session;
        let guest = beam(s, [0.0; 3], [5000.0, 0.0, 0.0], 80.0, 180.0);
        let bore = json!({"elements": [guest], "start": [2940, -1, 90], "direction": [0, 1, 0], "diameter": 60});
        run(s, "joint.drill", bore);
        if is_trimmed {
            let host = Level { end: "end" }.across(s, 2920.0, 20.0, [100.0, 140.0]);
            run(s, "joint.trim", json!({"guest": guest, "host": host}));
        } else {
            let cut = json!({"elements": [guest], "point": [2920, 0, 0], "normal": [1, 0, 0], "keep": [0, 0, 0]});
            run(s, "joint.plane_cut", cut);
            let visible = json!({"elements": [guest], "visible": true});
            run(s, "modify.length", visible.clone());
            let again = run(s, "modify.length", visible);
            let told = again.notes.iter().map(|note| note.de.as_str());
            let told = told.collect::<String>();
            let is_told = told.contains("Nichts geändert") && told.contains("braucht das");
            assert!(is_told, "{told}");
        }
        // Drawn to the far side of the bore.
        assert_length(s, guest, 2970.0);
        assert_volume(s, guest, by_hand);
        assert_eq!(session_joints(s).len(), 2);
        assert_no_joint_sleeps(s);
    }
}

/// A rafter of a roof that ends at a beam stays so when the roof changes: it keeps the length it got, is cut once, and
/// the joints it had at the end that is gone do not come back.
#[test]
fn a_roof_that_changes_leaves_a_trimmed_rafter_as_it_is() {
    let mut session = real();
    let s = &mut session;
    let outline = [[0, 0, 0], [6000, 0, 0], [6000, 8000, 0], [0, 8000, 0]];
    let roof = json!({"outline": outline, "pitch": PI / 4.0, "height": 2500});
    run(s, "roof.create", roof);
    let is_rafter = |own: &&frato_command::ElementView| own.name == "Sparren";
    // The fourth one does not lie at the gable.
    let rafter = s.elements().iter().filter(is_rafter).nth(3).unwrap().id;
    let place = s.place(rafter).unwrap();
    let [start, end] = [place.start, place.end].map(DVec3::from);
    let middle = DVec3::from(place.low).midpoint(place.high.into());
    // A beam 100 thick across the middle of the rafter, its axis on that of the rafter.
    // Beams are drawn by a lower corner, and the width grows to the side of up x axis.
    let across = DVec3::from(place.axis).cross(DVec3::Z).normalize();
    let low = middle - DVec3::Z * 80.0 - DVec3::Z.cross(across) * 50.0;
    let [a, b] = [-500.0, 500.0].map(|by| (low + across * by).to_array());
    let host = beam(s, a, b, 100.0, 160.0);
    run(s, "joint.trim", json!({"guest": rafter, "host": host}));
    let (was, long) = (wood(s, rafter), length(s, rafter));
    assert!(long < 0.75 * start.distance(end));
    let of_it = |s: &Session| {
        let joints = s.joints().into_iter();
        let own = joints.filter(|joint| joint.elements.contains(&rafter));
        own.map(|joint| (joint.edit_command, joint.issue.is_some()))
            .collect::<Vec<_>>()
    };
    let joints = of_it(s);
    assert!(joints.contains(&("joint.trim", false)), "{joints:?}");
    run(s, "roof.edit", json!({"verge": 400}));
    assert_same_wood(&wood(s, rafter), &was);
    assert_length(s, rafter, long);
    assert_eq!(of_it(s), joints);
}
