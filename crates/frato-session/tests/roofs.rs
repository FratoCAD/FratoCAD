//! Roofs that stay roofs, through the public interface; volumes and clashes on the real kernel.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use common::*;
use frato_command::{CommandError, CommandHost, ConstructionView, ElementView, Outcome};
use frato_geom::{DVec2, DVec3};
use frato_io_native::{Format, Package};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

/// A pitch of 3 in 4: sine 0.6, cosine 0.8.
fn pitch() -> f64 {
    0.75_f64.atan()
}

fn real() -> Session {
    Session::new(Arc::new(KernelGeometry))
}

/// The outline of the houses, which is the outer face of the studs, anticlockwise from the front.
const RECTANGLE: [[f64; 2]; 4] = [
    [0.0, 0.0],
    [10_000.0, 0.0],
    [10_000.0, 6000.0],
    [0.0, 6000.0],
];
/// Two wings 6000 wide that meet at the corner in the origin.
const ANGLE: [[f64; 2]; 6] = [
    [0.0, 0.0],
    [12_000.0, 0.0],
    [12_000.0, 6000.0],
    [6000.0, 6000.0],
    [6000.0, 11_000.0],
    [0.0, 11_000.0],
];

/// From the inside of the walls the studs reach 15 + 160 out.
fn walls(session: &mut Session, outline: &[[f64; 2]], more: &Value) -> Vec<u64> {
    walls_along(session, outline, 175.0, more)
}

/// The only roof of the drawing.
fn roof(session: &Session) -> ConstructionView {
    let all = session.constructions();
    let mut roofs = all.into_iter().filter(|c| c.kind == "roof");
    let roof = roofs.next().expect("a roof");
    assert!(roofs.next().is_none());
    roof
}

fn elements(session: &Session) -> Vec<ElementView> {
    let own = roof(session).elements;
    let all = session.elements().into_iter();
    all.filter(|e| own.contains(&e.id)).collect()
}

fn called(session: &Session, name: &str) -> Vec<ElementView> {
    let all = elements(session).into_iter();
    all.filter(|e| e.name == name).collect()
}

/// The volume of every part in mm3, from its exact mesh of flat faces.
fn volumes(session: &mut Session) -> BTreeMap<u64, f64> {
    session.wait_idle();
    let scene = session.scene();
    let items = scene.items.iter();
    items.map(|i| (i.id, i.mesh.enclosed_volume())).collect()
}

fn close(value: f64, expected: f64, within: f64, what: &str) {
    assert!(
        (value - expected).abs() <= within,
        "{what}: {value} instead of {expected}"
    );
}

/// The volume of a hip rafter 120 x 240 over an outer corner with two eaves of pitch 3 in 4 and an
/// overhang of 500, backed, over plates 120 wide with 160 of the rafter left above them. It ends at
/// the pair of rafters 80 wide that goes through where the ridge begins, 3000 from both sides.
///
/// Seen from above, with the corner in the origin and both sides along the axes, it covers the strip
/// |x - y| <= s = 60 root 2 from the edge of the overhang at -500 to x = 3000 - 40, and to y = 3000,
/// where the other hip rafter comes. With u = x + y and v = x - y, an area dx dy is du dv / 2.
fn hip_volume() -> f64 {
    let root2 = 2.0_f64.sqrt();
    let s = 60.0 * root2;
    // The hip rises 0.75 on root 2 of plan, so its cosine is 1 / root(1 + 0.75^2 / 2). Upright the
    // rafter is that much thicker than 240. Beside the hip both surfaces fall by 0.75 |v| / 2.
    let thick = 240.0 * (1.0 + 0.75 * 0.75 / 2.0_f64).sqrt();
    // Along u: from x or y = -500, which is u = |v| - 1000, to x = 2960 or y = 3000.
    let strip = |v: f64| {
        let end = (5920.0 - v).min(6000.0 + v);
        (thick - 0.375 * v.abs()) * (end - (v.abs() - 1000.0)) / 2.0
    };
    // Between the bends of that function it is a parabola, for which the rule of Simpson is exact.
    let part = |a: f64, b: f64| (b - a) / 6.0 * (strip(a) + 4.0 * strip((a + b) / 2.0) + strip(b));
    let whole = part(-s, -40.0) + part(-40.0, 0.0) + part(0.0, s);
    // The top of the plates lies 160 / 0.8 = 200 below the hip at the corner. The lower side of the
    // rafter is there `thick` below the hip and rises by 0.375 u, so the plates reach into it by
    // a - 0.375 u, as far as u = c. They cover all of that: c is less than twice their width.
    let a = thick - 200.0;
    let c = a / 0.375;
    assert!(s < c && c < 240.0);
    // For u < s the strip is as wide as the corner allows, 2 u of v, then 2 s.
    let corner = a * s * s - 0.375 * 2.0 / 3.0 * s.powi(3);
    let rest = 2.0 * s * (a * (c - s) - 0.375 * (c * c - s * s) / 2.0);
    whole - (corner + rest) / 2.0
}

/// Three houses on walls 2500 high: plates 120 on them, 160 of the rafters above the plate, pitch 3 in
/// 4. The roof surface is at 2500 + 120 + 160 / 0.8 = 2820 over the wall and 3000 further in at 5070.
#[test]
fn roofs_stand_on_walls_without_clashes() {
    struct House {
        name: &'static str,
        outline: &'static [[f64; 2]],
        shape: &'static str,
        area: f64,
        /// Eaves, verge, ridge, hip, valley.
        lengths: [f64; 5],
        /// Some of the timbers, by name.
        counts: &'static [(&'static str, usize)],
        /// How many rafters go from the eaves to the ridge as they are, without a hip or valley.
        whole_rafters: usize,
        /// The walls at the gables.
        raised: &'static [&'static str],
    }
    // A hip or valley over 3500 in both directions: root(1 + 1 + 0.75^2).
    let slanting = 3500.0 * 2.5625_f64.sqrt();
    let houses = [
        // 800 of overhang at the gables, 1000 at the eaves. From verge to verge 10 800: the rafters
        // stand 10 720 apart at most, in 14 gaps under 800.
        House {
            name: "gable",
            outline: &RECTANGLE,
            shape: "gable",
            area: 10.8 * 7.0 / 0.8,
            lengths: [21_600.0, 4.0 * 3500.0 / 0.8, 10_800.0, 0.0, 0.0],
            counts: &[("Sparren", 30), ("Fußpfette", 2), ("Firstpfette", 1)],
            whole_rafters: 30,
            raised: &["Reicht bis unter das Dach: Wand 2, Wand 4"],
        },
        // The ridge from 3000 to 7000 has 5 gaps and so 6 pairs. From there to the corners at -500
        // are 3500, 5 gaps and 4 jack rafters, 8 times. One more in the middle of each end.
        House {
            name: "hip",
            outline: &RECTANGLE,
            shape: "hip",
            area: 11.0 * 7.0 / 0.8,
            lengths: [36_000.0, 0.0, 4000.0, 4.0 * slanting, 0.0],
            counts: &[
                ("Sparren", 12),
                ("Gratschifter", 34),
                ("Gratsparren", 4),
                ("Fußpfette", 4),
            ],
            // Those at the ends of the ridge reach over the hip and are bevelled there.
            whole_rafters: 8,
            raised: &[],
        },
        // The wing to the right is 12 900 by 7000, the other one 7000 by 4900 beyond it. Its rafters
        // stand 12 gaps of 780 from the end of the ridge at 3000 to 12 360, those of the other wing 11
        // gaps of 760 up to 11 360. The first one of each is bevelled at the hip, and at the inside only
        // those past the valley at 6500 are whole: from the fifth on, 6900 and 6800.
        House {
            name: "angle",
            outline: &ANGLE,
            shape: "gable",
            area: (12.9 * 7.0 + 7.0 * 4.9) / 0.8,
            lengths: [
                12_900.0 + 5900.0 + 4900.0 + 11_900.0,
                4.0 * 3500.0 / 0.8,
                9400.0 + 8400.0,
                slanting,
                slanting,
            ],
            counts: &[
                ("Gratsparren", 1),
                ("Kehlsparren", 1),
                ("Fußpfette", 4),
                ("Firstpfette", 2),
            ],
            whole_rafters: 12 + 8 + 11 + 7,
            raised: &["Reicht bis unter das Dach: Wand 2, Wand 5"],
        },
    ];
    for house in houses {
        let name = house.name;
        let mut s = real();
        walls(&mut s, house.outline, &json!({}));
        let params = json!({"shape": house.shape, "pitch": pitch()});
        let outcome = run(&mut s, "roof.create", params);
        let mut notes: Vec<&str> = outcome.notes.iter().map(|note| note.de.as_str()).collect();
        // See `a_hip_that_nobody_chose_is_said`.
        notes.retain(|note| !note.starts_with("Nicht nur Giebel"));
        assert_eq!(notes, house.raised, "{name}");
        close(
            outcome.value["area_m2"].as_f64().unwrap(),
            house.area,
            1e-6,
            name,
        );
        let kinds = ["eaves", "verge", "ridge", "hip", "valley"];
        for (kind, expected) in kinds.iter().zip(house.lengths) {
            let length = outcome.value["lengths"][kind].as_f64().unwrap_or(0.0);
            close(length, expected, 1e-3, &format!("{name}: {kind}"));
        }
        for (timber, count) in house.counts {
            assert_eq!(called(&s, timber).len(), *count, "{name}: {timber}");
        }
        let lines = roof(&s).params["lines"].clone();
        let ridge = lines.as_array().unwrap().iter();
        let ridge = ridge.clone().find(|line| line["kind"] == "ridge").unwrap();
        close(ridge["start"][2].as_f64().unwrap(), 5070.0, 1e-6, name);

        // No finding of any kind: no overlap, no joint with a problem, nothing that cannot be built.
        s.wait_idle();
        let found = run(&mut s, "model.check", json!({}));
        assert_eq!(found.value["findings"], json!([]), "{name}");

        // A common rafter is 3500 long in plan and upright 200 / 0.8 = 250 thick, both ends are cut
        // plumb. Each birdsmouth is 40 deep, square to it: a triangle with legs of 40 / 0.6 and
        // 40 / 0.8. On the ridge purlin, 70 on each side, there is room for that as well.
        let volumes = volumes(&mut s);
        let rafter = 80.0 * (3500.0 * 250.0 - 2.0 * (40.0 / 0.6) * (40.0 / 0.8) / 2.0);
        let rafters = called(&s, "Sparren").into_iter();
        let whole = rafters.filter(|timber| (volumes[&timber.id] - rafter).abs() < 1.0);
        assert_eq!(whole.count(), house.whole_rafters, "{name}");
        for timber in called(&s, "Gratsparren") {
            if name == "hip" {
                close(volumes[&timber.id], hip_volume(), 1.0, name);
            }
        }
    }
}

#[test]
fn hip_tips_and_heels_clear_the_rafters_and_floor() {
    // At 50° the tip crosses 0.8 × 1.44 / 2 mm² of a rafter. At 53° the hip also
    // reaches 240√(1+(cos(16°) tan(53°))²) − 160/cos(53°) − 120 = 3.15 below the plates.
    // With unequal pitches it can hit just one plate and still hook under the corner.
    let cases = [
        (1250.0, None),
        (
            1250.0,
            Some(json!({"roof": 1, "pitch": 53_f64.to_radians()})),
        ),
        (
            1249.739,
            Some(json!({"roof": 1, "side": 2, "pitch": 60_f64.to_radians()})),
        ),
    ];
    for (cut, edit) in cases {
        let mut s = real();
        let outline = [
            [0.0, 0.0],
            [10000.0, 0.0],
            [10000.0, 3750.0],
            [10000.0 - cut, 5750.0],
            [0.0, 5750.0],
        ];
        walls_along(
            &mut s,
            &outline,
            0.0,
            &json!({"height":2650, "details":"Holzrahmen 160", "side":"right"}),
        );
        if edit.is_some() {
            run(&mut s, "floor.create", json!({"along":[0,1,0]}));
        }
        run(
            &mut s,
            "roof.create",
            json!({"shape":"hip","pitch":50_f64.to_radians()}),
        );
        if let Some(params) = edit {
            run(&mut s, "roof.edit", params);
        }
        s.wait_idle();
        let check = run(&mut s, "model.check", json!({})).value;
        assert_eq!(check["complete"], true);
        assert_eq!(check["counts"]["error"], 0, "{cut}: {}", check["findings"]);
    }
}

/// Without wall plates all rafters lie on the walls, over outer and inner corners too.
#[test]
fn a_roof_without_wall_plates_lies_on_the_walls() {
    for outline in [&RECTANGLE[..], &ANGLE[..]] {
        let mut s = real();
        walls(&mut s, outline, &json!({"build_up": "frame"}));
        run(&mut s, "roof.create", json!({"shape": "hip"}));
        let outcome = run(&mut s, "roof.frame", json!({"plate": false}));
        assert!(says(&outcome, "Ohne Fußpfette"), "{outcome:?}");
        s.wait_idle();
        let found = run(&mut s, "model.check", json!({}));
        assert_eq!(found.value["findings"], json!([]));
    }
}

/// `eaves=` once set the break, so on a roof that has one the overhang says what it is.
#[test]
fn the_overhang_of_a_roof_with_a_break_says_that_it_is_not_the_break() {
    let (mut s, _) = Fake::session();
    on_points(&mut s);
    for (params, told) in [
        (json!({"overhang": 600}), false),
        (
            json!({"side": 1, "break_height": 750, "break_pitch": 0.25}),
            false,
        ),
        (json!({"side": 3, "overhang": 610}), false),
        (json!({"side": 1, "overhang": 620}), true),
        (json!({"overhang": 650}), true),
        // Who names the pitch of the break as well is the one most likely to mean the break.
        (
            json!({"side": 1, "overhang": 800, "break_pitch": 0.35}),
            true,
        ),
        (
            json!({"overhang": 650, "break_height": 800, "break_pitch": 0.25}),
            false,
        ),
    ] {
        let outcome = run(&mut s, "roof.edit", params.clone());
        assert_eq!(
            says(&outcome, "„knickhöhe=“"),
            told,
            "{params}: {outcome:?}"
        );
    }
}

fn says(outcome: &Outcome, part: &str) -> bool {
    outcome.notes.iter().any(|note| note.de.contains(part))
}

fn state(session: &mut Session) -> impl PartialEq + std::fmt::Debug + use<> {
    session.wait_idle();
    (drawn(session), session.joints(), session.constructions())
}

#[test]
fn a_roof_stays_the_same_roof_while_it_changes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    walls(&mut s, &RECTANGLE, &json!({}));
    run(&mut s, "roof.create", json!({"pitch": pitch()}));
    let first = roof(&s);
    assert_eq!(first.name, "Dach 1");

    // By hand: a bore in one rafter, another one moved along the eaves, a third one gone.
    let rafters = called(&s, "Sparren");
    let (bored, moved, gone) = (rafters[3].id, rafters[5].id, rafters[7].id);
    let place = |s: &mut Session, id: u64| {
        s.wait_idle();
        let scene = s.scene();
        scene.items.iter().find(|i| i.id == id).unwrap().frame
    };
    let frame = place(&mut s, bored);
    let start = frame.point_to_world(DVec3::new(1000.0, -50.0, 100.0));
    let bore = json!({"elements": [bored], "start": start, "direction": frame.y(), "diameter": 20});
    let bore = made(&run(&mut s, "joint.drill", bore), "joint");
    run(
        &mut s,
        "modify.move",
        json!({"elements": [moved], "by": [90, 0, 0]}),
    );
    run(&mut s, "edit.delete", json!({"elements": [gone]}));
    let before = state(&mut s);
    let ids = roof(&s).elements;
    let was = place(&mut s, moved);

    // Steeper: the same timbers with other lengths, 3500 / cos + 200 tan.
    let steep = 45.0_f64.to_radians();
    let outcome = run(&mut s, "roof.edit", json!({"pitch": steep}));
    assert!(
        says(&outcome, &format!("#{moved} Sparren (Lage)")),
        "{outcome:?}"
    );
    assert_eq!(roof(&s).elements, ids);
    let root2 = 2.0_f64.sqrt();
    for rafter in called(&s, "Sparren") {
        close(rafter.length, 3500.0 * root2 + 200.0, 1e-6, "steep rafter");
    }
    assert!(s.joints().iter().any(|joint| joint.id == bore));
    // The one that was moved is still 90 further along, and as steep as the others.
    let now = place(&mut s, moved);
    close(
        now.origin().x,
        was.origin().x,
        1e-6,
        "place along the eaves",
    );
    close(now.x().z, 1.0 / root2, 1e-9, "slope of the moved rafter");

    // One step back and forth.
    let after = state(&mut s);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(state(&mut s), before);
    run(&mut s, "edit.redo", json!({}));
    assert_eq!(state(&mut s), after);

    // The file holds the values, and the roof in it goes on as if it had never been saved.
    let path = dir.path().join("house.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let (mut t, _) = Fake::session();
    let outcome = run(&mut t, "file.open", json!({"path": path}));
    assert_eq!((state(&mut t), outcome.notes), (state(&mut s), Vec::new()));
    for session in [&mut s, &mut t] {
        run(session, "roof.edit", json!({"overhang": 700}));
        run(session, "roof.frame", json!({"rafter_height": 220}));
    }
    assert_eq!(state(&mut t), state(&mut s));
    assert_eq!(roof(&s).elements, ids);

    // Of two spacings under 625 there are 18 gaps instead of 14: 4 more pairs, all others are there.
    run(&mut s, "roof.frame", json!({"spacing": 625}));
    let wider = roof(&s).elements;
    assert_eq!(wider.len(), ids.len() + 8);
    assert!(ids.iter().all(|id| wider.contains(id)));

    run(&mut s, "roof.delete", json!({"roof": 1}));
    assert!(s.constructions().iter().all(|c| c.kind == "walls"));
    assert!(s.elements().iter().all(|e| !wider.contains(&e.id)));
    let error = run_err(&mut s, "roof.edit", json!({"pitch": 0.5}));
    assert!(matches!(error, CommandError::NotAvailable(_)), "{error:?}");
}

/// What a command must answer for a case: a number, or a bad parameter with this name.
fn same_answer(answer: Result<f64, CommandError>, expected: Result<f64, &str>, case: &str) {
    match (answer, expected) {
        (Ok(value), Ok(expected)) => close(value, expected, 1e-6, case),
        (Err(CommandError::BadParameter { name, message }), Err(key)) => {
            assert_eq!(name, key, "{case}: {message:?}");
        }
        (answer, expected) => panic!("{case}: {answer:?} instead of {expected:?}"),
    }
}

fn ridge(session: &Session) -> f64 {
    let lines = roof(session).params["lines"].clone();
    let mut lines = lines.as_array().unwrap().iter();
    let ridge = lines.find(|line| line["kind"] == "ridge").unwrap();
    ridge["end"][2].as_f64().unwrap()
}

/// The corners of the roof, whole millimetres, beginning with the lowest one on the left.
fn corners(session: &Session) -> Vec<[i64; 2]> {
    let corners = roof(session).params["corners"].clone();
    let corners: Vec<[f64; 2]> = serde_json::from_value(corners).unwrap();
    let round = |corner: &[f64; 2]| corner.map(|v| v.round() as i64);
    let mut corners: Vec<_> = corners.iter().map(round).collect();
    let first = corners.iter().enumerate().min_by_key(|(_, [x, y])| (y, x));
    let first = first.unwrap().0;
    corners.rotate_left(first);
    corners
}

/// The outline is the outer face of the studs whichever way the walls were drawn, and the height is
/// that of the walls. A plate 120 high lies on them; from its top it is 200 to the roof surface and
/// from there 2250 to the ridge.
#[test]
fn the_outline_comes_from_walls_or_points() {
    type Draw = fn(&mut Session) -> Value;
    fn house(s: &mut Session) {
        walls(s, &RECTANGLE, &json!({}));
    }
    let points = |z: f64| RECTANGLE.map(|[x, y]| [x, y, z]);
    let cases: [(&str, Draw, Value, Result<f64, &str>); 17] = [
        (
            "drawn clockwise",
            |s| {
                let inner = [[175, 175], [175, 5825], [9825, 5825], [9825, 175]];
                for (from, to) in inner.iter().zip(inner.iter().cycle().skip(1)) {
                    let wall = json!({"start": [from[0], from[1], 0], "end": [to[0], to[1], 0],
                        "side": "left"});
                    run(s, "wall.create", wall);
                }
                json!({})
            },
            json!({}),
            Ok(5070.0),
        ),
        (
            "with a wall inside and one that leads away",
            |s| {
                house(s);
                for (from, to) in [([5000, 175], [5000, 5825]), ([9825, 3000], [14_000, 3000])] {
                    let wall = json!({"start": [from[0], from[1], 0], "end": [to[0], to[1], 0],
                        "build_up": "inner"});
                    run(s, "wall.create", wall);
                }
                json!({})
            },
            json!({}),
            Ok(5070.0),
        ),
        (
            "two storeys",
            |s| {
                house(s);
                walls(s, &RECTANGLE, &json!({"base": 2700}));
                json!({})
            },
            json!({}),
            Ok(7770.0),
        ),
        // The front rises from 3320, the back from 2820: they meet 2666.67 behind the front.
        (
            "a higher wall in front",
            |s| {
                house(s);
                run(s, "wall.edit", json!({"wall": 1, "height": 3000}));
                json!({})
            },
            json!({}),
            Ok(5320.0),
        ),
        (
            "two houses, one chosen",
            |s| {
                house(s);
                let chosen = s.constructions()[0].elements.clone();
                walls(
                    s,
                    &RECTANGLE.map(|[x, y]| [x + 20_000.0, y]),
                    &json!({"height": 2400}),
                );
                json!({"elements": chosen})
            },
            json!({}),
            Ok(5070.0),
        ),
        (
            "two houses, none chosen",
            |s| {
                house(s);
                walls(s, &RECTANGLE.map(|[x, y]| [x + 20_000.0, y]), &json!({}));
                json!({})
            },
            json!({}),
            Err("elements"),
        ),
        (
            "a side is open",
            |s| {
                house(s);
                run(s, "wall.delete", json!({"wall": 2}));
                json!({})
            },
            json!({}),
            Err("elements"),
        ),
        ("no walls", |_| json!({}), json!({}), Err("outline")),
        // Points at the height of the plate, or a height for all of them.
        (
            "points",
            |_| json!({}),
            json!({"outline": points(2620.0)}),
            Ok(5070.0),
        ),
        (
            // The sides at x = 0 and x = 10 000 are the first and the third.
            "points clockwise and closed",
            |_| json!({}),
            json!({"outline": [[0, 0, 0], [0, 6000, 0], [10_000, 6000, 0], [10_000, 0, 0], [0, 0, 0]],
                "height": 2620, "gables": "1; 3"}),
            Ok(5070.0),
        ),
        (
            "height of the rafters",
            |_| json!({}),
            json!({"outline": points(0.0), "height": 2820, "measure": "rafter"}),
            Ok(5070.0),
        ),
        // 130 of the rafter above the plate: 130 / 0.8 instead of 200. With 120 the seat, (200 - 120) /
        // 0.6, would be longer than the plate is wide.
        (
            "less above the plate",
            |_| json!({}),
            json!({"outline": points(0.0), "height": 2620, "above_plate": 130}),
            Ok(5032.5),
        ),
        (
            "too little above the plate",
            |_| json!({}),
            json!({"outline": points(2620.0), "above_plate": 120}),
            Err("above_plate"),
        ),
        // Of a rafter 240 high 200 stay above it.
        (
            "higher rafters",
            |_| json!({}),
            json!({"outline": points(0.0), "height": 2620, "rafter_height": 240}),
            Ok(5120.0),
        ),
        (
            "no height",
            |_| json!({}),
            json!({"outline": points(0.0)}),
            Err("height"),
        ),
        (
            "nothing above the plate",
            |_| json!({}),
            json!({"outline": points(2620.0), "above_plate": 200}),
            Err("above_plate"),
        ),
        (
            "no such side",
            |_| json!({}),
            json!({"outline": points(2620.0), "gables": "2; 5"}),
            Err("gables"),
        ),
    ];
    for (case, draw, params, expected) in cases {
        let (mut s, _) = Fake::session();
        let mut own = draw(&mut s);
        let more = own.as_object_mut().unwrap();
        more.insert("pitch".into(), json!(pitch()));
        more.extend(params.as_object().unwrap().clone());
        let answer = s.execute("roof.create", &own).map(|_| ridge(&s));
        same_answer(answer, expected, case);
        if expected.is_ok() {
            let outline = [[0, 0], [10_000, 0], [10_000, 6000], [0, 6000]];
            assert_eq!(corners(&s), outline, "{case}");
        }
    }

    // The walls get higher and wider: the roof takes that when it is told to, with the same timbers.
    let (mut s, _) = Fake::session();
    house(&mut s);
    run(&mut s, "roof.create", json!({"pitch": pitch()}));
    let ids = roof(&s).elements;
    let mut higher = json!({"elements": elements_of_walls(&s), "height": 2700});
    run(&mut s, "wall.edit", higher.clone());
    close(ridge(&s), 5270.0, 1e-6, "it goes along by itself");
    run(&mut s, "edit.undo", json!({}));
    higher["lift_above"] = json!(false);
    run(&mut s, "wall.edit", higher);
    assert_eq!(ridge(&s), 5070.0);
    run(&mut s, "roof.edit", json!({"from_walls": true}));
    close(ridge(&s), 5270.0, 1e-6, "from the walls again");
    assert_eq!(roof(&s).elements, ids);
}

/// A shed roof on posts with all it needs in one line. Its rafters reach 500 over the outline on both
/// sides and are cut plumb: (5640 + 2 x 500) / cos 5 + 200 x tan 5 = 6682.86 long. At the sides nothing
/// stands out, so the purlins are as long as the outline. Only the high side has the overhang of the
/// high side: on a gable roof, which has none, it is refused.
#[test]
fn a_shed_roof_takes_its_purlins_and_the_overhang_at_its_high_side_with_it() {
    let line = |shape: &str| {
        json!({"outline": [[0, 0, 0], [7200, 0, 0], [7200, 5640, 0], [0, 5640, 0]],
            "shape": shape, "pitch": 5_f64.to_radians(), "height": 2490, "verge": 0,
            "high_overhang": 500, "plate_width": 140, "plate_height": 240, "ridge_width": 160,
            "ridge_height": 260})
    };
    let mut s = real();
    let sizes = |s: &Session, name: &str| -> Vec<[f64; 3]> {
        let all = called(s, name).into_iter();
        all.map(|e| [e.width, e.height, e.length]).collect()
    };
    run(&mut s, "roof.create", line("shed"));
    assert_eq!(sizes(&s, "Fußpfette"), [[140.0, 240.0, 7200.0]]);
    assert_eq!(sizes(&s, "Firstpfette"), [[160.0, 260.0, 7200.0]]);
    let rafters = |s: &Session, expected: f64| {
        let all = sizes(s, "Sparren");
        assert!(all.len() > 2);
        for [_, _, length] in all {
            close(length, expected, 0.01, "a rafter");
        }
    };
    rafters(&s, 6682.86);
    // Later by the same word: 200 less level are 200 / cos 5 = 200.76 less.
    run(&mut s, "roof.edit", json!({"high_overhang": 300}));
    rafters(&s, 6482.10);

    let refused = Fake::session().0.execute("roof.create", &line("gable"));
    same_answer(refused.map(|_| 0.0), Err("high_overhang"), "a gable roof");
}

/// At 35 degrees the high edge over these walls is still level at 4000.008, but a verge at 4000.01.
#[test]
fn a_shed_without_a_level_top_says_why_it_has_no_ridge_purlin() {
    let outline = |y: f64| json!([[0, 0, 0], [6000, 0, 0], [6000, 4000, 0], [0, y, 0]]);
    let check = |out: Outcome, missing: bool| {
        let notes = out
            .notes
            .iter()
            .filter(|n| n.en.contains("no ridge purlin") && n.de.contains("Keine Firstpfette"));
        assert_eq!(notes.count(), usize::from(missing), "{out:?}");
    };
    for (y, missing) in [(4000.008, false), (4000.01, true), (4010.0, true)] {
        let (mut s, _) = Fake::session();
        let shed = json!({"outline": outline(4000.0), "shape": "shed", "height": 2700, "pitch": 35_f64.to_radians()});
        check(run(&mut s, "roof.create", shed), false);
        check(
            run(&mut s, "roof.edit", json!({"outline": outline(y)})),
            missing,
        );
        assert_eq!(
            called(&s, "Firstpfette").len(),
            usize::from(!missing),
            "{y}"
        );
        check(run(&mut s, "roof.edit", json!({"name": "Anbau"})), false);
        check(run(&mut s, "roof.frame", json!({"ridge": "none"})), false);
        for _ in 0..2 {
            check(
                run(&mut s, "roof.frame", json!({"ridge": "purlin"})),
                missing,
            );
            assert_eq!(
                called(&s, "Firstpfette").len(),
                usize::from(!missing),
                "{y}"
            );
        }
        if missing {
            let result = s.execute("roof.edit", &json!({"high_overhang": 500}));
            let Err(CommandError::BadParameter { name, message }) = result else {
                panic!("{result:?}");
            };
            assert_eq!(name, "high_overhang");
            assert!(
                message.en.contains("level edge") && message.de.contains("waagerechten Kante"),
                "{message:?}"
            );
        }
    }
}

/// A ridge of 30 and 60 degrees without a purlin, rafters 80 by 200. The roof cuts both plumb; the joint by hand
/// cuts both on the plane that halves the 90 degrees between them, 45 degrees to each. From the common upper
/// edge the plumb cut runs back by 200 tan 30 = 115.47 along the flatter rafter and by 200 tan 60 = 346.41
/// along the steeper one, the mitre by 200 along both: one loses a wedge, the other gets one back.
#[test]
fn a_ridge_joint_by_hand_takes_the_place_of_the_plumb_cuts() {
    for by_contact in [false, true] {
        let mut s = real();
        let line = json!({"outline": [[0, 0, 0], [8000, 0, 0], [8000, 6000, 0], [0, 6000, 0]],
            "height": 2800, "measure": "rafter", "pitch": 30_f64.to_radians()});
        run(&mut s, "roof.create", line);
        let steep = json!({"side": 3, "pitch": 60_f64.to_radians()});
        run(&mut s, "roof.edit", steep);
        run(&mut s, "roof.frame", json!({"ridge": "none"}));
        let rafters = called(&s, "Sparren");
        let places = rafters.iter().filter_map(|e| Some((e.id, s.place(e.id)?)));
        let places: Vec<_> = places.collect();
        let first = |up: f64| {
            let own = places.iter().filter(|(_, place)| place.axis[1] * up > 0.0);
            let own = own.min_by(|(_, a), (_, b)| a.low[0].total_cmp(&b.low[0]));
            own.unwrap().0
        };
        let (flat, steep) = (first(1.0), first(-1.0));
        let before = volumes(&mut s);
        let params = if by_contact {
            json!({"elements": [flat, steep]})
        } else {
            json!({"first": flat, "second": steep})
        };
        let out = run(&mut s, "joint.ridge", params);
        assert!(says(&out, "Die Sparren hatten"));
        let after = volumes(&mut s);
        let wedge = |back: f64| (back - 200.0) * 200.0 / 2.0 * 80.0;
        let gained = |id: u64| after[&id] - before[&id];
        close(
            gained(flat),
            wedge(200.0 * 30_f64.to_radians().tan()),
            1.0,
            "the flatter one",
        );
        close(
            gained(steep),
            wedge(200.0 * 60_f64.to_radians().tan()),
            1.0,
            "the steeper one",
        );
        // The other pairs stay plumb.
        let others = after.iter().filter(|(id, _)| **id != flat && **id != steep);
        assert!(others.clone().count() > 20);
        assert!(
            others
                .into_iter()
                .all(|(id, volume)| (before[id] - volume).abs() < 1.0)
        );
    }
}

fn elements_of_walls(session: &Session) -> Vec<u64> {
    let all = session.constructions().into_iter();
    let walls = all.filter(|c| c.kind == "walls");
    walls.flat_map(|c| c.elements).collect()
}

/// A gable roof on points, with the ridge along X at 5070 and gables at x = 0 and x = 10 000.
fn on_points(session: &mut Session) {
    let outline = RECTANGLE.map(|[x, y]| [x, y, 2620.0]);
    let params = json!({"outline": outline, "pitch": pitch()});
    run(session, "roof.create", params);
}

#[test]
fn a_side_can_be_another_than_the_rest() {
    let slanting = 3500.0 * 2.5625_f64.sqrt();
    // In front the rafters are 160 / cos 45 above the plate and rise 1 in 1, behind 3 in 4.
    let root2 = 2.0_f64.sqrt();
    let depth = (6000.0 * 0.75 + 200.0 - 160.0 * root2) / 1.75;
    let kinds = ["eaves", "verge", "ridge", "hip", "break"];
    // The area, the lengths of these kinds, and the height of the ridge.
    let hipped = (
        10.9 * 7.0 / 0.8,
        [28_800.0, 8750.0, 7400.0, 2.0 * slanting, 0.0],
        5070.0,
    );
    let cases = [
        (json!({"side": 2, "kind": "eaves"}), hipped),
        (json!({"at": [10_200, 3100, 0], "kind": "eaves"}), hipped),
        (
            json!({"side": 1, "overhang": 800}),
            (
                10.8 * 7.3 / 0.8,
                [21_600.0, 18_250.0, 10_800.0, 0.0, 0.0],
                5070.0,
            ),
        ),
        // Of a gable it is the overhang there.
        (
            json!({"side": 2, "overhang": 600}),
            (
                11.0 * 7.0 / 0.8,
                [22_000.0, 17_500.0, 11_000.0, 0.0, 0.0],
                5070.0,
            ),
        ),
        (
            json!({"side": 1, "pitch": 45.0_f64.to_radians()}),
            (
                10.8e-3 * ((depth + 500.0) * root2 + (6500.0 - depth) / 0.8),
                [
                    21_600.0,
                    2.0 * ((depth + 500.0) * root2 + (6500.0 - depth) / 0.8),
                    10_800.0,
                    0.0,
                    0.0,
                ],
                2620.0 + 160.0 * root2 + depth,
            ),
        ),
        // From now on the upper edge at 2820 stays where it is, whatever the pitch.
        (
            json!({"measure": "rafter", "pitch": 45.0_f64.to_radians()}),
            (
                10.8 * 7.0 * root2,
                [21_600.0, 14_000.0 * root2, 10_800.0, 0.0, 0.0],
                5820.0,
            ),
        ),
        // Up to 750 over the eaves as before, which is 1000 in, then 1 in 4: 4000 behind the front it
        // meets the other side.
        (
            json!({"side": 1, "break_height": 750, "break_pitch": 0.25_f64.atan()}),
            (
                10.8e-3 * (4000.0 / 0.8 + 3000.0 * 1.0625_f64.sqrt()),
                [
                    21_600.0,
                    2.0 * (4000.0 / 0.8 + 3000.0 * 1.0625_f64.sqrt()),
                    10_800.0,
                    0.0,
                    10_800.0,
                ],
                4320.0,
            ),
        ),
    ];
    for (params, (area, lengths, height)) in cases {
        let (mut s, _) = Fake::session();
        on_points(&mut s);
        let outcome = run(&mut s, "roof.edit", params.clone());
        let what = params.to_string();
        close(
            outcome.value["area_m2"].as_f64().unwrap(),
            area,
            1e-6,
            &what,
        );
        for (kind, expected) in kinds.iter().zip(lengths) {
            let length = outcome.value["lengths"][kind].as_f64().unwrap_or(0.0);
            close(length, expected, 1e-3, &format!("{what}: {kind}"));
        }
        close(ridge(&s), height, 1e-6, &what);
    }

    let (mut s, _) = Fake::session();
    on_points(&mut s);
    let before = fingerprint(&s);
    for (params, key) in [
        (json!({"side": 9, "pitch": 0.5}), "side"),
        (json!({"side": 2, "pitch": 0.5}), "pitch"),
        (json!({"side": 1}), "pitch"),
        (json!({"kind": "gable"}), "at"),
        (json!({"side": 1, "break_height": 500}), "break_pitch"),
        (json!({"roof": 7, "pitch": 0.5}), "roof"),
    ] {
        let answer = s.execute("roof.edit", &params).map(|_| 0.0);
        same_answer(answer, Err(key), &params.to_string());
    }
    assert_eq!(fingerprint(&s), before);

    // The corner at the back on the right is cut out. The two sides that end there are shorter now, the
    // two new ones get new numbers.
    let of_side = |s: &Session, side: &str| -> Vec<u64> {
        let all = elements(s).into_iter().filter(|e| e.subgroup == side);
        all.map(|e| e.id).collect()
    };
    let front = of_side(&s, "Seite 1");
    let at = |s: &mut Session, id: u64| {
        s.wait_idle();
        let scene = s.scene();
        scene
            .items
            .iter()
            .find(|i| i.id == id)
            .unwrap()
            .frame
            .origin()
            .x
    };
    let verge = at(&mut s, front[14]);
    let cut = [
        [0, 0],
        [10_000, 0],
        [10_000, 4000],
        [7000, 4000],
        [7000, 6000],
        [0, 6000],
    ];
    let cut = cut.map(|[x, y]| [x, y, 0]);
    run(&mut s, "roof.edit", json!({"outline": cut}));
    let numbers = |s: &Session| -> Value {
        let sides = roof(s).params["sides"].clone();
        let sides = sides.as_array().unwrap().iter();
        sides.map(|side| side["id"].clone()).collect()
    };
    assert_eq!(numbers(&s), json!([1, 2, 5, 6, 3, 4]));
    // The ridge has another end now, 3000 behind the side at 7000. From the left gable up to there the
    // rafters are the same as before, and so is the one at the right gable.
    let now = of_side(&s, "Seite 1");
    let kept: Vec<u64> = front
        .iter()
        .copied()
        .filter(|id| now.contains(id))
        .collect();
    assert_eq!(kept, [&front[..6], &front[14..]].concat());
    close(
        at(&mut s, front[14]),
        verge,
        1e-6,
        "rafter at the right gable",
    );

    // Cut out on the left instead: the side at x = 3000 looks the other way than the one at 7000 did, so
    // it is a new one; the one at y = 4000 goes on, from there to the left.
    let cut = [
        [0, 0],
        [10_000, 0],
        [10_000, 6000],
        [3000, 6000],
        [3000, 4000],
        [0, 4000],
    ];
    let cut = cut.map(|[x, y]| [x, y, 0]);
    run(&mut s, "roof.edit", json!({"outline": cut}));
    assert_eq!(numbers(&s), json!([1, 2, 3, 7, 5, 4]));
}

#[test]
fn the_rules_reach_the_timbers() {
    let (mut s, _) = Fake::session();
    on_points(&mut s);
    let ids = roof(&s).elements;
    // How many there are of a name. Between the outer rafters are 10 720.
    for (params, counts) in [
        (
            json!({"ridge": "board"}),
            [("Firstbohle", 1), ("Firstpfette", 0)],
        ),
        (
            json!({"ridge": "none"}),
            [("Firstbohle", 0), ("Firstpfette", 0)],
        ),
        (json!({"plate": false}), [("Fußpfette", 0), ("Sparren", 30)]),
        (
            json!({"middle_purlins": "50%"}),
            [("Mittelpfette", 2), ("Sparren", 30)],
        ),
        (
            json!({"middle_purlins": "3700; 4400"}),
            [("Mittelpfette", 4), ("Sparren", 30)],
        ),
        (
            json!({"collar_ties": true, "collar_height": 4000}),
            [("Kehlbalken", 15), ("Sparren", 30)],
        ),
        (
            json!({"spacing": 1000, "spacing_from": "left"}),
            [("Sparren", 2 * 12), ("Fußpfette", 2)],
        ),
    ] {
        run(&mut s, "roof.frame", params.clone());
        for (name, count) in counts {
            assert_eq!(called(&s, name).len(), count, "{params} {name}");
        }
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(roof(&s).elements, ids);
    }

    // A new roof is told its purlins and its ridge at once.
    let (mut new, _) = Fake::session();
    let outline = RECTANGLE.map(|[x, y]| [x, y, 2620.0]);
    let params = json!({"outline": outline, "middle_purlins": "50%", "ridge": "board"});
    run(&mut new, "roof.create", params);
    let made = ["Mittelpfette", "Firstbohle", "Firstpfette"].map(|name| called(&new, name).len());
    assert_eq!(made, [2, 1, 0]);

    // Every rule by its name; what is not given stays.
    let all = json!({"rafter_width": 90, "rafter_height": 220, "spacing": 700,
        "spacing_from": "right", "birdsmouth": 35, "eaves_cut": "plumb_level", "eaves_face": 70,
        "plate_width": 140, "plate_height": 100, "ridge": "board", "ridge_width": 45,
        "ridge_height": 260, "middle_purlins": "50%; 4600", "purlin_width": 130,
        "purlin_height": 210, "hip_width": 110, "hip_height": 230, "backed_hips": false,
        "valley_width": 115, "valley_height": 235, "collar_ties": true, "collar_height": 3900,
        "collar_width": 65, "collar_depth": 150, "double": ["headers"], "shortest": 250});
    run(&mut s, "roof.frame", all);
    run(
        &mut s,
        "roof.frame",
        json!({"spacing": 650, "material": "KVH"}),
    );
    let size = |width: i32, height: i32| json!({"width": width as f64, "height": height as f64});
    let rules = json!({"rafter": size(90, 220),
        "spacing": {"fixed": {"distance": 650.0, "from": "right"}}, "birdsmouth": 35.0,
        "eaves_cut": {"plumb_level": {"face": 70.0}}, "plate": size(140, 100),
        "middle_purlins": [{"share": 0.5}, {"top": 4600.0}], "purlin": size(130, 210),
        "ridge": {"board": size(45, 260)}, "hip": size(110, 230), "valley": size(115, 235),
        "backed_hips": false, "collar_ties": {"section": size(65, 150), "height": 3900.0},
        "trimmer_joint":"screws", "double_trimmers": false, "double_headers": true, "shortest": 250.0});
    assert_eq!(roof(&s).params["rules"], rules);
    assert!(elements(&s).iter().all(|e| e.material == "KVH"));
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));

    // With all its timbers hidden the surfaces are out of sight too.
    assert_eq!(s.scene().outlines.len(), 2);
    run(
        &mut s,
        "edit.show",
        json!({"elements": ids, "mode": "hide"}),
    );
    assert!(s.scene().outlines.is_empty());
    run(&mut s, "edit.show", json!({"mode": "all"}));

    // The names are data of the drawing.
    run(&mut s, "roof.edit", json!({"language": "en"}));
    assert_eq!(
        (called(&s, "Rafter").len(), called(&s, "Sparren").len()),
        (30, 0)
    );
    assert!(elements(&s).iter().all(|e| e.group == "Roof 1"));
    run(&mut s, "edit.undo", json!({}));

    // Without timbers there are still two surfaces of 10.8 by 3.5 / 0.8 to be seen and listed.
    let dir = tempfile::tempdir().unwrap();
    run(&mut s, "roof.frame", json!({"timbers": false}));
    assert!(s.elements().is_empty());
    let scene = s.scene();
    let mut front: Vec<DVec3> = scene.outlines[0].corners.clone();
    front.sort_by(|a, b| a.z.total_cmp(&b.z).then(a.x.total_cmp(&b.x)));
    let expected = [
        [-400.0, -500.0, 2445.0],
        [10_400.0, -500.0, 2445.0],
        [-400.0, 3000.0, 5070.0],
        [10_400.0, 3000.0, 5070.0],
    ];
    assert_eq!((scene.outlines.len(), front.len()), (2, 4));
    for (corner, expected) in front.iter().zip(expected) {
        close(
            corner.distance(DVec3::from_array(expected)),
            0.0,
            1e-6,
            "corner",
        );
    }
    let path = dir.path().join("roof.csv");
    let outcome = run(&mut s, "list.roof", json!({"path": path, "language": "de"}));
    close(
        outcome.value["area_m2"].as_f64().unwrap(),
        94.5,
        1e-9,
        "area",
    );
    let text = std::fs::read_to_string(path).unwrap();
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().collect();
    let expected = [
        "Dach;Was;Wo;Anzahl;Länge [m];Fläche [m²];Neigung [°]",
        "Dach 1;Dachfläche;Seite 1;1;;47,25;36,9",
        "Dach 1;Dachfläche;Seite 3;1;;47,25;36,9",
        "Dach 1;Traufe;;2;21,60;;",
        "Dach 1;Ortgang;;4;17,50;;",
        "Dach 1;First;;1;10,80;;",
        "Σ;Dachfläche;;;;94,50;",
    ];
    assert_eq!(lines, expected);
    // Saved and opened it is still there, and gets its timbers when they are wanted.
    let path = dir.path().join("bare.frato");
    run(&mut s, "file.save", json!({"path": path}));
    run(&mut s, "file.open", json!({"path": path}));
    run(&mut s, "roof.frame", json!({"timbers": true}));
    assert_eq!(called(&s, "Sparren").len(), 30);
}

/// Under 10 degrees the seat on the plate is as long as the plate is wide, to the last digit, and the
/// house stands askew. Rounding must not give one rafter another notch than the next.
#[test]
fn equal_rafters_of_a_flat_roof_have_one_number() {
    let (mut s, _) = Fake::session();
    let corners = [[0, 0], [8000, 6000], [4400, 10_800], [-3600, 4800]].map(|[x, y]| [x, y, 2700]);
    let given = json!({"outline": corners, "pitch": 10.0_f64.to_radians()});
    run(&mut s, "roof.create", given);
    run(&mut s, "list.number", json!({"purpose": "production"}));
    let rafters = called(&s, "Sparren");
    assert_eq!(rafters.len(), 30);
    let number = rafters[0].part_number;
    assert!(number.is_some() && rafters.iter().all(|r| r.part_number == number));
}

/// Name, size and place of every timber of some constructions, seen from `origin` and turned back by
/// a quarter turn if `turned`; and how many joints they have. Hundredths, so that rounding does not
/// count.
fn seen(session: &mut Session, own: &[u64], origin: DVec3, turned: bool) -> (Vec<String>, usize) {
    session.wait_idle();
    let all = session.constructions().into_iter();
    let ids: Vec<u64> = all
        .filter(|c| own.contains(&c.id))
        .flat_map(|c| c.elements)
        .collect();
    let back = |v: DVec3| {
        if turned {
            DVec3::new(v.y, -v.x, v.z)
        } else {
            v
        }
    };
    let round = |v: DVec3| v.to_array().map(|v| (v * 100.0).round() as i64);
    let scene = session.scene();
    let frames: BTreeMap<u64, _> = scene.items.iter().map(|i| (i.id, i.frame)).collect();
    let mut parts: Vec<String> = Vec::new();
    for e in session.elements().iter().filter(|e| ids.contains(&e.id)) {
        let frame = &frames[&e.id];
        let place = [
            back(frame.origin() - origin),
            back(frame.x() * 1000.0),
            back(frame.y() * 1000.0),
        ];
        let size = round(DVec3::new(e.length, e.width, e.height));
        parts.push(format!(
            "{} {} {size:?} {:?}",
            e.name,
            e.subgroup,
            place.map(round)
        ));
    }
    parts.sort();
    let joints = session.joints().into_iter();
    let joints = joints.filter(|joint| joint.elements.iter().all(|id| ids.contains(id)));
    (parts, joints.count())
}

/// The copy of a house is a house: whatever is done to both, they stay alike.
#[test]
fn a_copied_house_is_another_house() {
    let (mut s, _) = Fake::session();
    walls(&mut s, &RECTANGLE, &json!({}));
    let inside = json!({"start": [5000, 175, 0], "end": [5000, 5825, 0], "build_up": "inner"});
    run(&mut s, "wall.create", inside);
    run(&mut s, "wall.opening", json!({"wall": 1, "position": 2000}));
    run(&mut s, "roof.create", json!({"pitch": pitch()}));
    let ties = json!({"middle_purlins": "4000", "collar_ties": true, "collar_height": 4200});
    run(&mut s, "roof.frame", ties);
    let chimney = json!({"side": 3, "position": 6200, "up": 900, "kind": "chimney"});
    run(&mut s, "roof.opening", chimney);
    let dormer = json!({"side": 3, "position": 1500, "up": 700, "height": 700, "width": 2000});
    run(&mut s, "roof.dormer", dormer);
    // By hand: a stud and a rafter moved, another of each gone.
    let studs = s.elements().into_iter().filter(|e| e.name == "Ständer");
    let studs: Vec<u64> = studs.map(|e| e.id).collect();
    let rafters = called(&s, "Sparren");
    for (id, by) in [(studs[2], [30, 0, 0]), (rafters[5].id, [90, 0, 0])] {
        run(&mut s, "modify.move", json!({"elements": [id], "by": by}));
    }
    let gone = json!({"elements": [studs[4], rafters[7].id]});
    run(&mut s, "edit.delete", gone);

    let own = |s: &Session| -> Vec<u64> { s.constructions().iter().map(|c| c.id).collect() };
    let first = own(&s);
    run(&mut s, "edit.select", json!({"mode": "all"}));
    let count = s.elements().len();
    let outcome = run(
        &mut s,
        "modify.copy",
        json!({"by": [20_000, 0, 500], "count": 2}),
    );
    // Every copy is still there and nothing was made anew: 2 copies of all.
    let copied = outcome.value["elements"].as_array().unwrap().len();
    assert_eq!((copied, s.elements().len()), (2 * count, 3 * count));
    assert_eq!(
        outcome.created.len(),
        copied + outcome.value["joints"].as_array().unwrap().len()
    );
    let copies: Vec<u64> = own(&s)
        .into_iter()
        .filter(|id| !first.contains(id))
        .collect();
    let names =
        |s: &Session| -> Vec<String> { s.constructions().into_iter().map(|c| c.name).collect() };
    let mut all = names(&s);
    all.sort();
    let expected = [
        "Dach 1",
        "Dach 2",
        "Dach 3",
        "Wand 1 und 4 weitere",
        "Wand 11 und 4 weitere",
        "Wand 6 und 4 weitere",
    ];
    assert_eq!(all, expected);
    // The first copy, by its place.
    let second: Vec<u64> = s
        .constructions()
        .into_iter()
        .filter(|c| ["Dach 2", "Wand 6 und 4 weitere"].contains(&c.name.as_str()))
        .map(|c| c.id)
        .collect();
    assert!(second.iter().all(|id| copies.contains(id)));
    let along = DVec3::new(20_000.0, 0.0, 500.0);
    let house = seen(&mut s, &first, DVec3::ZERO, false);
    assert_eq!(seen(&mut s, &second, along, false), house);
    // Its gable walls end at its own roof.
    assert_eq!(
        [2, 4, 7, 9].map(|wall| wall_values(&s, wall)["roof"].clone()),
        [1, 1, 2, 2]
    );
    let groups: std::collections::BTreeSet<String> = {
        let all = s.constructions().into_iter();
        let ids: Vec<u64> = all
            .filter(|c| second.contains(&c.id))
            .flat_map(|c| c.elements)
            .collect();
        let parts = s.elements().into_iter().filter(|e| ids.contains(&e.id));
        parts.map(|e| e.group).collect()
    };
    let expected = ["Dach 2", "Wand 10", "Wand 6", "Wand 7", "Wand 8", "Wand 9"];
    assert!(groups.iter().eq(expected.iter()), "{groups:?}");

    // The same changes on both, the copy turned about its corner in between: x goes to y, y to -x.
    let change = |s: &mut Session, walls: [u32; 2], roof: u32, opening: u32| {
        for wall in walls[0]..=walls[1] {
            run(s, "wall.edit", json!({"wall": wall, "height": 2700}));
        }
        run(
            s,
            "wall.opening",
            json!({"opening": opening, "width": 1500}),
        );
        let params = json!({"roof": roof, "from_walls": true, "pitch": 0.7, "overhang": 600});
        run(s, "roof.edit", params);
    };
    change(&mut s, [1, 5], 1, 1);
    let house_now = seen(&mut s, &first, DVec3::ZERO, false);
    assert_ne!(house_now, house);
    let ids = s
        .constructions()
        .into_iter()
        .filter(|c| second.contains(&c.id));
    let ids: Vec<u64> = ids.flat_map(|c| c.elements).collect();
    let turn = json!({"elements": ids, "centre": along, "axis": [0, 0, 1],
        "angle": std::f64::consts::FRAC_PI_2});
    run(&mut s, "modify.rotate", turn);
    assert_eq!(seen(&mut s, &second, along, true), house);
    change(&mut s, [6, 10], 2, 2);
    assert_eq!(seen(&mut s, &second, along, true), house_now);

    // Some rafters are no roof, and a mirrored one is plain timber.
    let some: Vec<u64> = called_in(&s, "Dach 1").into_iter().take(9).collect();
    let before = own(&s);
    run(
        &mut s,
        "modify.copy",
        json!({"elements": some, "by": [0, 0, 9000]}),
    );
    let whole = called_in(&s, "Dach 1");
    let mirror = json!({"elements": whole, "point": [0, -3000, 0], "normal": [0, 1, 0],
        "copy": true});
    let outcome = run(&mut s, "modify.mirror", mirror);
    assert!(says(&outcome, "Die gespiegelte Kopie"), "{outcome:?}");
    assert_eq!(own(&s), before);
}

fn called_in(session: &Session, group: &str) -> Vec<u64> {
    let all = session.elements().into_iter().filter(|e| e.group == group);
    all.map(|e| e.id).collect()
}

/// What a file claims about a roof may be anything. What cannot be a roof is dropped, and its timbers
/// stay as they are.
#[test]
fn roofs_in_a_damaged_file_become_plain_timbers() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    on_points(&mut s);
    run(&mut s, "roof.edit", json!({"name": "Halle"}));
    run(&mut s, "roof.opening", json!({"side": 1}));
    run(&mut s, "roof.dormer", json!({"side": 3, "height": 700}));
    run(&mut s, "roof.layers", json!({"above": "lattung 40"}));
    let good = dir.path().join("good.frato");
    run(&mut s, "file.save", json!({"path": good}));
    let format = newest();
    let document = format.load::<Value>(&good).unwrap().package.document;
    let window = &document["constructions"][0]["recipe"]["openings"][0];
    let dormer = &document["constructions"][0]["recipe"]["dormers"][0];
    let mut batten = document["constructions"][0]["recipe"]["layers"]["above"].clone();
    batten[0]["fill"] = json!("x".repeat(81));
    let damages: [(&str, Value); 25] = [
        ("/corners", json!([[0, 0], [10_000, 0], [10_000, 6000]])),
        ("/corners", json!([])),
        ("/corners/2", json!([1e300, 6000])),
        ("/corners/2/0", json!(-5000)),
        ("/sides", json!([])),
        ("/sides/1/id", json!(1)),
        ("/sides/1/id", json!(0)),
        ("/next_side", json!(4)),
        ("/sides/0/pitch", json!(1e9)),
        ("/sides/0/level", json!({"plate": 1e300})),
        ("/rules/spacing", json!({"even": {"largest": 1e-9}})),
        ("/rules/rafter/width", json!(0)),
        ("/openings", json!([window, window])),
        ("/openings/0/id", json!(0)),
        ("/openings/0/middle", json!([1e300, 0])),
        ("/openings/0/width", json!(-800)),
        ("/dormers", json!([dormer, dormer])),
        ("/dormers/0/id", json!(0)),
        ("/dormers/0/place", json!([1e300, 0])),
        ("/dormers/0/height", json!(-700)),
        ("/dormers/0/layers", json!([])),
        ("/dormers/0/layers/1/thickness", json!(1e300)),
        ("/name", json!("x".repeat(81))),
        ("/material", json!("C24\u{0}")),
        ("/layers/above", batten),
    ];
    for (place, value) in damages {
        let mut document = document.clone();
        let recipe = &mut document["constructions"][0]["recipe"];
        *recipe.pointer_mut(place).unwrap() = value.clone();
        let bad = dir.path().join("bad.frato");
        format.save(&bad, &Package::new(document)).unwrap();
        let (mut t, _) = Fake::session();
        let outcome = run(&mut t, "file.open", json!({"path": bad}));
        assert!(
            says(&outcome, "nicht lesbar"),
            "{place} {value}: {outcome:?}"
        );
        assert!(t.constructions().is_empty(), "{place} {value}");
        assert_eq!(drawn(&t), drawn(&s), "{place} {value}");
    }
}

fn wall_values(session: &Session, wall: u64) -> Value {
    let all = session.constructions().into_iter();
    let mut walls = all.filter(|c| c.kind == "walls").flat_map(|c| {
        let walls = c.params["walls"].as_array().unwrap().clone();
        walls.into_iter()
    });
    walls.find(|other| other["id"] == wall).unwrap()
}

/// How high the upper edge of a wall is above its foot, this far from its start.
fn edge_at(session: &Session, wall: u64, along: f64) -> f64 {
    let wall = wall_values(session, wall);
    let line = wall["line"].as_array().cloned().unwrap_or_default();
    let at = |point: &Value| [0, 1].map(|n| point[n].as_f64().unwrap());
    let points: Vec<[f64; 2]> = line.iter().map(at).collect();
    let mut pieces = points.windows(2).map(|pair| (pair[0], pair[1]));
    let piece = pieces.find(|(from, to)| from[0] <= along && along < to[0]);
    piece.map_or(wall["height"].as_f64().unwrap(), |(from, to)| {
        from[1] + (to[1] - from[1]) * (along - from[0]) / (to[0] - from[0])
    })
}

/// The timbers of a wall that are called so.
fn called_in_wall(session: &Session, wall: u64, name: &str) -> Vec<ElementView> {
    let own = wall_values(session, wall)["elements"].clone();
    let own: Vec<u64> = serde_json::from_value(own).unwrap();
    let all = session.elements().into_iter();
    all.filter(|e| own.contains(&e.id) && e.name == name)
        .collect()
}

/// Walls 2500 high under all kinds of roofs, some with a wall across the house, on the real kernel.
/// Nothing overlaps and every cut can be made. How many posts there are says that the purlins lie on the
/// walls: one for every purlin that crosses a gable away from its ends.
#[test]
fn walls_end_at_the_roof_without_clashes() {
    struct Case {
        name: &'static str,
        outline: &'static [[f64; 2]],
        create: Value,
        then: Vec<(&'static str, Value)>,
        posts: usize,
    }
    let across = json!({"start": [4000, 175, 0], "end": [4000, 5825, 0], "build_up": "inner"});
    let cases = [
        // Middle purlins on both sides and the ridge, on two walls. The wall across stands right under a
        // tie, with the middle of its studs at 4234 where the seventh pair of rafters is. There only the
        // middle purlins lie on it.
        Case {
            name: "purlins and ties",
            outline: &RECTANGLE,
            create: json!({"pitch": pitch()}),
            then: vec![
                (
                    "wall.create",
                    json!({"start": [4171.8, 175, 0], "end": [4171.8, 5825, 0], "build_up": "inner"}),
                ),
                ("wall.edit", json!({"wall": 5, "top": "roof"})),
                (
                    "roof.frame",
                    json!({"middle_purlins": "50%", "collar_ties": true, "collar_height": 4200}),
                ),
            ],
            posts: 2 * 3 + 2,
        },
        // At 52 degrees the rafters come down on the cladding of the walls under the eaves, 55 outside of
        // the studs: it ends below them.
        Case {
            name: "level plate",
            outline: &RECTANGLE,
            create: json!({"pitch": 0.9, "gable_walls": "plate"}),
            then: vec![
                ("wall.create", across),
                (
                    "wall.edit",
                    json!({"wall": 5, "top": "roof", "level_plate": true}),
                ),
            ],
            posts: 3,
        },
        // Both ends and the high side are gables. The rafters end at the wall there, whose own
        // thickness is under the slope as well.
        Case {
            name: "shed",
            outline: &RECTANGLE,
            create: json!({"shape": "shed", "pitch": 0.3}),
            then: vec![],
            posts: 0,
        },
        // The undersides of slopes of 50 and 30 degrees do not meet under the ridge.
        Case {
            name: "unequal",
            outline: &RECTANGLE,
            create: json!({"pitch": 0.5}),
            then: vec![("roof.edit", json!({"side": 1, "pitch": 0.9}))],
            posts: 2,
        },
        // A purlin lies under each break.
        Case {
            name: "mansard",
            outline: &RECTANGLE,
            create: json!({"pitch": 1.2}),
            then: vec![(
                "roof.edit",
                json!({"break_height": 2000, "break_pitch": 0.5}),
            )],
            posts: 6,
        },
        // The wall inside passes the ridge of one wing and the valley, and goes on along the other wing.
        // The other two posts stand under the ridges at the gables.
        Case {
            name: "angle",
            outline: &ANGLE,
            create: json!({"pitch": pitch()}),
            then: vec![
                (
                    "wall.create",
                    json!({"start": [4000, 175, 0], "end": [4000, 10825, 0], "build_up": "inner"}),
                ),
                ("wall.edit", json!({"wall": 7, "top": "roof"})),
            ],
            posts: 2 + 2,
        },
        // A wall across passes under two hips.
        Case {
            name: "hip",
            outline: &RECTANGLE,
            create: json!({"shape": "hip", "pitch": pitch()}),
            then: vec![
                (
                    "wall.create",
                    json!({"start": [1500, 175, 0], "end": [1500, 5825, 0], "build_up": "inner"}),
                ),
                ("wall.edit", json!({"wall": 5, "top": "roof"})),
            ],
            posts: 2,
        },
        // Square under the hip at the corner of both wings and square under the valley. The hip rafter takes 14 off the
        // tip in which the plates meet, and beside the valley rafter the plate stays level: a post stands there. The other
        // two are at the ends of the ridges, where the hipped ends have none. That makes one.
        Case {
            name: "square under a hip and a valley",
            outline: &ANGLE,
            create: json!({"shape": "hip", "pitch": pitch()}),
            then: vec![
                (
                    "wall.create",
                    json!({"start": [800, 3200, 0], "end": [3200, 800, 0], "build_up": "inner"}),
                ),
                ("wall.edit", json!({"wall": 7, "top": "roof"})),
                (
                    "wall.create",
                    json!({"start": [3700, 5700, 0], "end": [5700, 3700, 0], "build_up": "inner"}),
                ),
                ("wall.edit", json!({"wall": 8, "top": "roof"})),
            ],
            posts: 1,
        },
        // The walls below end under the floor, and those above stand on it between the foot purlins.
        Case {
            name: "gables on a floor",
            outline: &RECTANGLE,
            create: json!({"pitch": pitch()}),
            then: vec![("floor.create", json!({})), ("wall.above", json!({}))],
            posts: 2,
        },
        // The roof still stands in the floor when its gables are closed.
        Case {
            name: "gables before the roof is lifted",
            outline: &RECTANGLE,
            create: json!({"pitch": pitch()}),
            then: vec![
                ("floor.create", json!({"lift_above": false})),
                ("wall.above", json!({})),
                ("roof.edit", json!({"from_walls": true})),
            ],
            posts: 2,
        },
        // The rafters lie on the walls themselves.
        Case {
            name: "no wall plates",
            outline: &RECTANGLE,
            create: json!({"pitch": pitch()}),
            then: vec![("roof.frame", json!({"plate": false}))],
            posts: 2,
        },
        // Low walls all around on the floor, and the roof on them.
        Case {
            name: "knee walls on a floor",
            outline: &RECTANGLE,
            create: json!({"pitch": pitch()}),
            then: vec![
                ("floor.create", json!({})),
                ("wall.above", json!({"height": 1000})),
                ("roof.edit", json!({"from_walls": true})),
            ],
            posts: 2,
        },
    ];
    for case in cases {
        let name = case.name;
        let mut s = real();
        walls(&mut s, case.outline, &json!({}));
        run(&mut s, "roof.create", case.create);
        for (id, params) in case.then {
            run(&mut s, id, params);
        }
        s.wait_idle();
        let found = run(&mut s, "model.check", json!({}));
        let found = found.value["findings"].as_array().unwrap();
        let first: Vec<&Value> = found.iter().take(5).collect();
        assert_eq!((found.len(), first), (0, vec![]), "{name}");
        // No cladding rises above the studs it is fixed to.
        let count = case.outline.len() as u64;
        for wall in (1..=count).map(|wall| wall_values(&s, wall)) {
            let highest = |line: &Value| {
                let points = line.as_array().into_iter().flatten();
                points.map(|p| p[1].as_f64().unwrap()).reduce(f64::max)
            };
            let studs = highest(&wall["line"]).or(wall["height"].as_f64()).unwrap();
            let layers = wall["layers"].as_array().unwrap().iter();
            let cladding = layers.filter_map(|layer| highest(&layer["line"]));
            assert!(cladding.fold(0.0, f64::max) <= studs, "{name}: {wall}");
        }
        let posts = s.elements().into_iter().filter(|e| e.name == "Pfosten");
        assert_eq!(posts.count(), case.posts, "{name}");
    }
}

/// A wall across the house whose studs begin `x` from the edge of the plates crosses a hip rafter 120 wide at 45 degrees. Its
/// plate lies level at the lowest place of the rafter in the wall, 60 root 2 / 2 nearer to the corner than `x`. Over the
/// edge the roof lies 2620 + 160 / cos high, see below, and the lower side of the rafter 240 / cos of its own pitch under
/// the hip, which climbs 1 / root 2 as steeply as the roof. However the house lies, that must not depend on the last digit
/// of a corner (28 December 2026: the upper edge of the rafter counted instead of the lower one).
#[test]
fn a_wall_ends_under_a_hip_rafter_however_the_house_lies() {
    for turn in [0.0_f64, 23.0, 71.0] {
        let (sine, cosine) = turn.to_radians().sin_cos();
        let turned = |[x, y]: [f64; 2]| {
            let (x, y) = (x - 370.0, y + 230.0);
            [x * cosine - y * sine, x * sine + y * cosine]
        };
        let (mut s, _) = Fake::session();
        walls(&mut s, &RECTANGLE.map(turned), &json!({}));
        run(
            &mut s,
            "roof.create",
            json!({"shape": "hip", "pitch": pitch()}),
        );
        let at = |place: [f64; 2]| {
            let [x, y] = turned(place);
            [x, y, 0.0]
        };
        let ends =
            json!({"start": at([1500.0, 5825.0]), "end": at([1500.0, 175.0]), "build_up": "inner"});
        run(&mut s, "wall.create", ends);
        run(&mut s, "wall.edit", json!({"wall": 5, "top": "roof"}));
        for degrees in [25.0_f64, 30.0, 33.0, 35.0, 40.0, 45.0, 50.0] {
            let steep = degrees.to_radians();
            run(&mut s, "roof.edit", json!({"pitch": steep}));
            let x = 1387.5;
            let own = (steep.tan() / 2.0_f64.sqrt()).atan();
            let hip = 2620.0 + 160.0 / steep.cos() + (x - 30.0 * 2.0_f64.sqrt()) * steep.tan();
            let seat = hip - 240.0 / own.cos();
            let what = format!("{degrees} degrees, turned by {turn}");
            // The studs stand 1387.5 to 1487.5 from the edge, and that is how far the hips are from the sides there. What only touches a layer, up to 0.01, does not count.
            close(edge_at(&s, 5, 5825.0 - 1437.5), seat, 0.02, &what);
            close(edge_at(&s, 5, 5825.0 - 4562.5), seat, 0.02, &what);
        }
    }
}

/// An inner wall 3300 high that is not linked with the roof reaches into both hip rafters at 25 degrees: by the sum of the
/// test above their lower side is at 2620 + 176.5 + 627.2 - 252.7 = 3171 there. At 45 degrees it lies at
/// 2620 + 226.3 + 1345.1 - 293.9 = 3897, so what was notched by hand is needless then.
#[test]
fn notches_by_hand_go_when_the_roof_no_longer_needs_them() {
    let mut s = real();
    walls(&mut s, &RECTANGLE, &json!({}));
    let flat = 25.0_f64.to_radians();
    run(
        &mut s,
        "roof.create",
        json!({"shape": "hip", "pitch": flat}),
    );
    let inner = json!({"start": [1500, 5000, 0], "end": [1500, 1000, 0], "height": 3300, "build_up": "inner"});
    run(&mut s, "wall.create", inner);
    let hips: Vec<u64> = called(&s, "Gratsparren").iter().map(|e| e.id).collect();
    let plates: Vec<u64> = called_in_wall(&s, 5, "Rähm").iter().map(|e| e.id).collect();
    let notch = json!({"hosts": plates, "guests": hips});
    let made = common::made(&run(&mut s, "joint.notch", notch), "joint");
    // A beam that somebody drew keeps what they notched into it.
    let beam = json!({"start": [1437.5, 900, 3200], "end": [1437.5, 2000, 3200], "width": 100, "height": 100});
    let beam = common::made(&run(&mut s, "beam.create", beam), "element");
    let own = json!({"hosts": [beam], "guests": hips});
    let own = common::made(&run(&mut s, "joint.notch", own), "joint");
    let before = state(&mut s);
    let there = |s: &Session, id| s.joints().iter().any(|joint| joint.id == id);
    let told = |outcome: &Outcome| {
        let own = outcome
            .notes
            .iter()
            .filter(|note| note.de.contains("Ausklinkungen von Hand"));
        own.map(|note| note.de.clone()).collect::<Vec<_>>()
    };

    // Nothing ever reached into the lower plate. The notch goes with the upper one all the same, in one step.
    let away = json!({"wall": 5, "start": [5000, 5000, 0], "end": [5000, 1000, 0]});
    let steep = json!({"pitch": 45.0_f64.to_radians()});
    for (command, values) in [("wall.edit", &away), ("roof.edit", &steep)] {
        let outcome = run(&mut s, command, values.clone());
        let is_there = (there(&s, made), there(&s, own));
        assert_eq!(
            (told(&outcome).len(), is_there),
            (1, (false, true)),
            "{command}"
        );
        run(&mut s, "edit.undo", json!({}));
    }

    // A little steeper they still reach into each other.
    let outcome = run(&mut s, "roof.edit", json!({"pitch": 25.5_f64.to_radians()}));
    assert_eq!((told(&outcome), there(&s, made)), (vec![], true));
    let outcome = run(&mut s, "roof.edit", json!({"pitch": 45.0_f64.to_radians()}));
    let notes = told(&outcome);
    assert_eq!(
        (notes.len(), there(&s, made), there(&s, own)),
        (1, false, true)
    );
    assert!(
        notes[0].contains(&format!("Verbindung #{made} (")),
        "{notes:?}"
    );
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(state(&mut s), before);

    // Somebody lifts the hip rafters out of the way for a while: the notch stays with its finding, also when the wall gets
    // another name, and fits again when they are back.
    let lift = |s: &mut Session, by: f64| {
        let outcome = run(
            s,
            "modify.move",
            json!({"elements": hips, "by": [0, 0, by]}),
        );
        assert_eq!((told(&outcome), there(s, made)), (vec![], true), "{by}");
    };
    lift(&mut s, 800.0);
    let outcome = run(&mut s, "wall.edit", json!({"wall": 5, "name": "Flurwand"}));
    assert_eq!((told(&outcome), there(&s, made)), (vec![], true));
    lift(&mut s, -800.0);

    // More notches than are told one by one with their timbers; then the wall goes where no hip rafter is. The numbers of all
    // are told, and the beam keeps its own.
    let mut all = vec![made];
    let hosts = [&plates[..], &plates[..1], &plates[1..]];
    for (host, set) in hosts
        .iter()
        .flat_map(|host| (1..16).map(move |set| (host, set)))
    {
        let guests = hips.iter().enumerate();
        let guests = guests.filter(|(at, _)| set & (1 << at) != 0);
        let guests: Vec<u64> = guests.map(|(_, hip)| *hip).collect();
        let notch = json!({"hosts": host, "guests": guests});
        if all.len() < 12
            && let Ok(outcome) = s.execute("joint.notch", &notch)
        {
            all.push(common::made(&outcome, "joint"));
        }
    }
    assert_eq!(all.len(), 12);
    let notes = told(&run(&mut s, "wall.edit", away));
    assert_eq!(notes.len(), 1);
    for id in all {
        assert!(
            !there(&s, id) && notes[0].contains(&format!("#{id}")),
            "{id}: {notes:?}"
        );
    }
    assert!(there(&s, own));
}

#[test]
fn a_new_wall_and_the_old_gable_choose_different_roofs() {
    for old in ["existing", "demolished"] {
        let (mut s, _) = Fake::session();
        walls(&mut s, &RECTANGLE, &json!({}));
        let roof = |pitch: f64| json!({"pitch":pitch.to_radians()});
        run(&mut s, "roof.create", roof(30.));
        run(
            &mut s,
            "building.mark",
            json!({"all":true,"mark":"existing"}),
        );
        run(&mut s, "building.mark", json!({"wall":2,"mark":old}));
        run(
            &mut s,
            "building.mark",
            json!({"roof":1,"mark":"demolished"}),
        );
        run(
            &mut s,
            "wall.create",
            json!({"start":[5000,300,0],"end":[5000,5700,0],"height":2500,"build_up":"inner"}),
        );
        let top = json!({"wall":5,"top":"roof"});
        run_err(&mut s, "wall.edit", top.clone());
        let mut replacement = roof(45.);
        if old == "demolished" {
            // Three surviving walls cannot supply a closed outline or a fourth bearing.
            run_err(&mut s, "roof.create", replacement.clone());
            replacement["outline"] = json!(RECTANGLE.map(|[x, y]| [x, y, 2620.]));
        }
        let out = run(&mut s, "roof.create", replacement);
        assert!(
            out.notes
                .iter()
                .any(|m| m.en.contains("wall 2") && m.de.contains("Wand 2"))
        );
        run(&mut s, "wall.edit", top);
        assert_eq!(wall_values(&s, 5)["roof"], 2);
        // 1175 in from the eaves; deduct the difference in rafter and seat depth.
        let survey = 2620. + 1175. * 30_f64.to_radians().tan() - 40. / 30_f64.to_radians().cos();
        for (number, angle) in [(1, 26_f64), (2, 37.)] {
            run(
                &mut s,
                "roof.edit",
                json!({"roof":number,"pitch":angle.to_radians()}),
            );
            close(edge_at(&s, 2, 1000.), survey, 1e-3, "surveyed gable");
        }
    }
}

/// The gable wall 2 begins 175 inside of the outer edge of the plates, and a stud 160 wide reaches from
/// there to 15 out. The top of the plates lies at 2620, 160 / cos below the roof; the rafters are 200 / cos
/// deep. So with 45 degrees the wall ends 1175 from the edge at
/// 2620 - 40 root 2 + 1175 = 3738.43, and with 30 degrees at 2620 - 46.188 + 678.387 = 3252.20.
#[test]
fn gable_walls_follow_their_roof() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    walls(&mut s, &RECTANGLE, &json!({}));
    let window = json!({"wall": 2, "position": 1000, "height": 2100, "sill": 900});
    let steep = 45.0_f64.to_radians();
    let flat = 30.0_f64.to_radians();
    run(&mut s, "roof.create", json!({"pitch": steep}));
    run(&mut s, "wall.opening", window);
    let (at_45, at_30) = (3738.4315, 3252.1987);
    close(edge_at(&s, 2, 1000.0), at_45, 1e-3, "45 degrees");
    close(
        edge_at(&s, 2, 5650.0 - 1000.0),
        at_45,
        1e-3,
        "the other side",
    );
    // The foot purlin, 120 wide, lies on the wall at its end.
    close(edge_at(&s, 2, 5750.0), 2500.0, 1e-6, "under the plate");
    // The walls under the eaves are as they were.
    assert_eq!(wall_values(&s, 1).get("line"), None);
    assert_eq!(wall_values(&s, 2)["roof"], 1);

    // Flatter, the window would reach into the lintel's place: nothing changes.
    let before = state(&mut s);
    let error = run_err(&mut s, "roof.edit", json!({"pitch": flat}));
    assert!(error.to_string().contains("opening 1"), "{error}");
    assert_eq!(state(&mut s), before);

    // With a lower window it goes, in one step, with the same timbers. A stud that was moved by hand
    // stays where it is and gets shorter like the others.
    run(
        &mut s,
        "wall.opening",
        json!({"opening": 1, "height": 1200}),
    );
    let moved = called_in_wall(&s, 2, "Ständer");
    let moved = moved.iter().max_by(|a, b| a.length.total_cmp(&b.length));
    let moved = moved.unwrap().clone();
    run(
        &mut s,
        "modify.move",
        json!({"elements": [moved.id], "by": [0, 7, 0]}),
    );
    let before = state(&mut s);
    let place = |s: &mut Session| {
        s.wait_idle();
        let scene = s.scene();
        let mut items = scene.items.iter();
        items.find(|i| i.id == moved.id).unwrap().frame.origin()
    };
    let was = place(&mut s);
    let outcome = run(&mut s, "roof.edit", json!({"pitch": flat}));
    assert!(
        says(&outcome, &format!("#{} Ständer (Lage)", moved.id)),
        "{outcome:?}"
    );
    close(edge_at(&s, 2, 1000.0), at_30, 1e-3, "30 degrees");
    assert_eq!(place(&mut s), was);
    let all = s.elements().into_iter();
    let now = all.filter(|e| e.id == moved.id).map(|e| e.length);
    assert!(now.sum::<f64>() < moved.length - 500.0);
    let after = state(&mut s);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(state(&mut s), before);
    run(&mut s, "edit.redo", json!({}));
    assert_eq!(state(&mut s), after);

    // Saved and opened, the walls still follow.
    let path = dir.path().join("gable.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let (mut t, _) = Fake::session();
    run(&mut t, "file.open", json!({"path": path}));
    assert_eq!(state(&mut t), after);
    // The roof 100 higher, and all of its timbers another 50.
    run(
        &mut t,
        "roof.edit",
        json!({"height": 2720, "measure": "plate"}),
    );
    let up = json!({"elements": roof(&t).elements, "by": [0, 0, 50]});
    run(&mut t, "modify.move", up);
    close(edge_at(&t, 2, 1000.0), at_30 + 150.0, 1e-3, "a higher roof");

    // Without the roof they stay as they are, whatever took it away.
    let elements = json!({"elements": roof(&s).elements});
    let id = roof(&s).id;
    for (command, params) in [
        ("roof.delete", json!({"roof": 1})),
        ("edit.delete", elements),
        ("construction.dissolve", json!({"construction": id})),
    ] {
        let walls = elements_of_walls(&s);
        let outcome = run(&mut s, command, params);
        let note = "Dach 1 gibt es nicht mehr; was daran endete, behält seine Form: Wand 2, Wand 4";
        assert!(says(&outcome, note), "{command}: {outcome:?}");
        assert_eq!(elements_of_walls(&s), walls);
        close(edge_at(&s, 2, 1000.0), at_30, 1e-3, command);
        assert_eq!(wall_values(&s, 2).get("roof"), None);
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(state(&mut s), after);
    }
    // So does one that is moved away.
    let away = json!({"elements": wall_values(&s, 2)["elements"], "by": [9000, 0, 0]});
    let outcome = run(&mut s, "modify.move", away);
    assert!(
        says(&outcome, "Nicht mehr unter Dach 1, Form behalten: Wand 2"),
        "{outcome:?}"
    );
    close(edge_at(&s, 2, 1000.0), at_30, 1e-3, "moved away");
    run(&mut s, "roof.edit", json!({"pitch": steep}));
    close(edge_at(&s, 2, 1000.0), at_30, 1e-3, "loose");
    close(edge_at(&s, 4, 1000.0), at_45, 1e-3, "still linked");
}

/// A house from 0 to 7000 and from 0 to 5000 with a wing from -5100 to 0 at its left end or its right one, and a long wall
/// under the gable of the house and the eaves of the wing. On the floor only the gables go on: that of the wing over its whole
/// width of 3400, those of the house from 0 to 5000. The window 1000 wide stands over the one below, from 1825 to 2825: 2000 from
/// the inner end of the wall at 4825, or 6750 from that at -4925.
#[test]
fn over_a_floor_a_gable_beside_a_wing_ends_with_its_roof() {
    let left = [
        [175, -4925],
        [3225, -4925],
        [3225, 175],
        [6825, 175],
        [6825, 4825],
        [175, 4825],
    ];
    let right = [
        [3775, -4925],
        [6825, -4925],
        [6825, 4825],
        [175, 4825],
        [175, 175],
        [3775, 175],
    ];
    let wide = [[0, 0], [7000, 0], [7000, 5000], [0, 5000]];
    // The wing, the long wall with its window, and the walls over the floor with where the window is there.
    for (ring, wing, (long, place), ends, over) in [
        (
            left,
            [0, 3400],
            (6, 2000.0),
            [
                [[0, -4925], [3400, -4925]],
                [[6825, 0], [6825, 5000]],
                [[175, 5000], [175, 0]],
            ],
            2175.0,
        ),
        (
            right,
            [3600, 7000],
            (2, 6750.0),
            [
                [[3600, -4925], [7000, -4925]],
                [[6825, 0], [6825, 5000]],
                [[175, 5000], [175, 0]],
            ],
            1825.0,
        ),
    ] {
        let mut s = real();
        for (from, to) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let ends = json!({"start": [from[0], from[1], 0], "end": [to[0], to[1], 0]});
            run(&mut s, "wall.create", ends);
        }
        let window =
            json!({"wall": long, "position": place, "width": 1000, "sill": 500, "height": 500});
        run(&mut s, "wall.opening", window);
        run(&mut s, "floor.create", json!({}));
        let [a, b] = wing;
        for outline in [wide, [[a, -5100], [b, -5100], [b, 0], [a, 0]]] {
            let outline = outline.map(|[x, y]| [x, y, 2762]);
            run(
                &mut s,
                "roof.create",
                json!({"outline": outline, "height": 2882}),
            );
        }
        run(&mut s, "roof.join", json!({"roof": 2, "main": 1}));
        let outcome = run(&mut s, "wall.above", json!({"openings": true}));
        let numbers: Vec<u64> = serde_json::from_value(outcome.value["walls"].clone()).unwrap();
        let upper = numbers.iter().map(|number| {
            let values = wall_values(&s, *number);
            [&values["start"], &values["end"]]
                .map(|point| [0, 1].map(|n| (point[n].as_f64().unwrap() * 10.0).round() as i64))
        });
        let upper: Vec<[[i64; 2]; 2]> = upper.collect();
        assert_eq!(upper, ends.map(|ends| ends.map(|p| p.map(|v: i64| v * 10))));
        let all = s.constructions().into_iter().filter(|c| c.kind == "walls");
        let openings = all.flat_map(|c| c.params["openings"].as_array().unwrap().clone());
        let above: Vec<Value> = openings
            .filter(|own| numbers.contains(&own["wall"].as_u64().unwrap()))
            .collect();
        assert_eq!(above.len(), 1, "{outcome:?}");
        close(above[0]["position"].as_f64().unwrap(), over, 1e-6, "window");
        s.wait_idle();
        let found = run(&mut s, "model.check", json!({}));
        assert_eq!(found.value["findings"], json!([]));
    }
}

/// The joists lie at 2500, on the walls, and the sheets on them end at 2762. A gable wall there goes to the
/// outer edge of the plates, 175 further than the wall below. Under the lifted roof it ends as high above its
/// foot as that wall did, less 2500: 1000 from its start at 1063.43 with 45 degrees and with 30 at
/// 120 - 46.188 + 577.350 = 651.16, see above. Its bottom plate lies between the foot purlins, which are 120
/// wide: 6000 - 240 = 5760.
#[test]
fn a_floor_on_the_walls_ends_the_gable_walls() {
    let steep = 45.0_f64.to_radians();
    let up = 3738.4315;
    let below = "Endet unter Decke 1: Wand 2, Wand 4.";
    let is_up = |s: &Session| {
        close(edge_at(s, 2, 1000.0), up, 1e-3, "up to the roof");
        assert_eq!(wall_values(s, 2)["roof"], 1);
    };
    let is_level = |s: &Session| {
        assert_eq!(edge_at(s, 2, 1000.0), 2500.0);
        assert_eq!(wall_values(s, 2).get("roof"), None);
    };
    let (mut s, _) = Fake::session();
    walls(&mut s, &RECTANGLE, &json!({}));
    run(&mut s, "roof.create", json!({"pitch": steep}));
    let before = state(&mut s);
    let outcome = run(&mut s, "floor.create", json!({}));
    assert!(says(&outcome, below), "{outcome:?}");
    assert!(says(&outcome, "„wandauf“ schließt"), "{outcome:?}");
    is_level(&s);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(state(&mut s), before);

    // High above the roof or between the walls it is in nobody's way, until it rests on the studs.
    let above = RECTANGLE.map(|[x, y]| [x, y, 9000.0]);
    for floor in [json!({"outline": above}), json!({"edge": "inside"})] {
        let outcome = run(&mut s, "floor.create", floor);
        assert!(!says(&outcome, "Endet unter"), "{outcome:?}");
        is_up(&s);
        run(&mut s, "edit.undo", json!({}));
    }
    run(&mut s, "floor.create", json!({"edge": "inside"}));
    let outcome = run(&mut s, "floor.edit", json!({"rest": 100}));
    assert!(says(&outcome, below), "{outcome:?}");
    is_level(&s);
    // Without it they go up again as soon as the roof is laid on the walls anew.
    run(&mut s, "floor.delete", json!({"floor": 1}));
    run(&mut s, "roof.edit", json!({"from_walls": true}));
    is_up(&s);

    // A window in the gable has no place under the floor.
    let window = json!({"wall": 2, "position": 2325, "width": 1000, "sill": 2800, "height": 800});
    run(&mut s, "wall.opening", window);
    let before = state(&mut s);
    let error = run_err(&mut s, "floor.create", json!({}));
    let error = error.to_string();
    assert!(
        error.contains("Wall 2 has to end under Floor 1: "),
        "{error}"
    );
    assert_eq!(state(&mut s), before);
    run(
        &mut s,
        "wall.opening",
        json!({"opening": 1, "remove": true}),
    );

    // The command that the note names closes both gables, and only those.
    run(&mut s, "floor.create", json!({}));
    let error = run_err(&mut s, "wall.edit", json!({"wall": 2, "top": "roof"}));
    let error = error.to_string();
    assert!(error.contains("Ends under Floor 1: wall 2."), "{error}");
    let before = state(&mut s);
    let outcome = run(&mut s, "wall.above", json!({}));
    assert_eq!(outcome.value["walls"], json!([5, 6]));
    assert!(outcome.notes.is_empty(), "{outcome:?}");
    for (wall, x, ends) in [(5, 9825.0, [0.0, 6000.0]), (6, 175.0, [6000.0, 0.0])] {
        let values = wall_values(&s, wall);
        let places = [&values["start"], &values["end"]].map(|p| [0, 1].map(|n| p[n].as_f64()));
        for (place, y) in places.iter().zip(ends) {
            close(place[0].unwrap(), x, 1e-6, "the line of the wall below");
            close(place[1].unwrap(), y, 1e-6, "the edge of the house");
        }
        close(edge_at(&s, wall, 1000.0), 1063.4315, 1e-3, "on the floor");
        let plates = called_in_wall(&s, wall, "Schwelle");
        let plates: Vec<f64> = plates.iter().map(|plate| plate.length).collect();
        assert_eq!(plates.len(), 1);
        close(plates[0], 5760.0, 1e-6, "between the foot purlins");
    }
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(state(&mut s), before);
    run(&mut s, "edit.redo", json!({}));
    let flat = 30.0_f64.to_radians();
    run(&mut s, "roof.edit", json!({"pitch": flat}));
    close(edge_at(&s, 5, 1000.0), 651.1623, 1e-3, "it follows");
    // Nothing is open any more. A wall at the eaves is as high as the one below, and the roof is in its way.
    let error = run_err(&mut s, "wall.above", json!({}));
    assert!(error.to_string().contains("no room for a wall"), "{error}");
    let outcome = run(&mut s, "wall.above", json!({"wall": 1}));
    close(edge_at(&s, 7, 1000.0), 2500.0, 1e-6, "level");
    assert!(
        says(&outcome, "Dach 1 liegt noch auf der Decke."),
        "{outcome:?}"
    );
    run(&mut s, "edit.undo", json!({}));
    // A new roof finds them over the walls that end below.
    run(&mut s, "roof.delete", json!({"roof": 1}));
    let outcome = run(&mut s, "roof.create", json!({"pitch": steep}));
    let raised = "Reicht bis unter das Dach: Wand 5, Wand 6";
    assert!(says(&outcome, raised), "{outcome:?}");
    assert_eq!(outcome.notes.len(), 1, "{outcome:?}");
    close(edge_at(&s, 5, 1000.0), 1063.4315, 1e-3, "the new roof");
    is_level(&s);

    // The studs of a wall across are at x from 4000 to 4160. A floor over the room behind it lies on 60 of
    // them.
    let (mut s, _) = Fake::session();
    walls(&mut s, &RECTANGLE, &json!({}));
    run(&mut s, "roof.create", json!({"pitch": steep}));
    let across = json!({"start": [4000, 175, 0], "end": [4000, 5825, 0], "layers": "ständer 160"});
    run(&mut s, "wall.create", across);
    let room = [[4100, 200], [9000, 200], [9000, 5800], [4100, 5800]].map(|[x, y]| [x, y, 2500]);
    run(&mut s, "floor.create", json!({"outline": room}));
    let error = run_err(&mut s, "wall.edit", json!({"wall": 5, "top": "roof"}));
    let error = error.to_string();
    assert!(
        error.contains("Ends under Floor 1: wall 5. `wallabove wall=5`"),
        "{error}"
    );
}

/// Which walls end at the roof, and how, is told by the parameters. The edge at 1000 is 2500 in a level
/// wall, else that of 45 degrees as above.
#[test]
fn what_the_walls_at_a_gable_do_is_a_choice() {
    let steep = 45.0_f64.to_radians();
    let up = 3738.4315;
    let on_plate = |s: &Session| wall_values(s, 2)["gable_apart"] == true;
    for (wanted, edge, plate) in [
        ("roof", up, false),
        ("plate", up, true),
        ("level", 2500.0, false),
    ] {
        let (mut s, _) = Fake::session();
        walls(&mut s, &RECTANGLE, &json!({}));
        let params = json!({"pitch": steep, "gable_walls": wanted});
        run(&mut s, "roof.create", params);
        close(edge_at(&s, 2, 1000.0), edge, 1e-3, wanted);
        assert_eq!(on_plate(&s), plate, "{wanted}");
        // And each of them can become each other one.
        for (wanted, edge, plate) in [
            ("roof", up, false),
            ("plate", up, true),
            ("level", 2500.0, false),
        ] {
            run(&mut s, "roof.edit", json!({"gable_walls": wanted}));
            close(edge_at(&s, 2, 1000.0), edge, 1e-3, wanted);
            assert_eq!(on_plate(&s), plate, "{wanted}");
        }
    }
    // An upper storey: only its walls are meant. A hipped end that becomes a gable takes its wall up, and
    // the plate brings it down again.
    let (mut s, _) = Fake::session();
    walls(&mut s, &RECTANGLE, &json!({}));
    walls(&mut s, &RECTANGLE, &json!({"base": 2700}));
    run(
        &mut s,
        "roof.create",
        json!({"pitch": steep, "shape": "hip"}),
    );
    assert_eq!(edge_at(&s, 6, 1000.0), 2500.0);
    let outcome = run(&mut s, "roof.edit", json!({"side": 2, "kind": "gable"}));
    assert!(
        says(&outcome, "Reicht bis unter das Dach: Wand 6"),
        "{outcome:?}"
    );
    close(edge_at(&s, 6, 1000.0), up, 1e-3, "upper storey");
    assert_eq!(edge_at(&s, 2, 1000.0), 2500.0);
    run(&mut s, "roof.edit", json!({"side": 2, "kind": "eaves"}));
    // It carries the roof now, and is as high as the carpenter says.
    run(&mut s, "wall.edit", json!({"wall": 6, "height": 2600}));
    assert_eq!(edge_at(&s, 6, 1000.0), 2600.0);

    // A roof on the lower of two storeys, as that of a porch beside a house: the walls that carry the
    // upper one stay below it.
    let (mut s, _) = Fake::session();
    walls(&mut s, &RECTANGLE, &json!({}));
    let lower = elements_of_walls(&s);
    walls(&mut s, &RECTANGLE, &json!({"base": 2500}));
    let outcome = run(&mut s, "roof.create", json!({"elements": lower}));
    // Both upper walls start at 2500, where the plates sit on the lower walls. Their outer
    // layers cross the plates all the way up to 2620, giving 2620 - 2500 = 120 mm of overlap.
    let notes: Vec<_> = outcome
        .notes
        .iter()
        .map(|note| (note.is_warning, note.de.as_str()))
        .collect();
    assert_eq!(
        notes,
        [
            (
                true,
                "Die Fußpfetten von Dach 1 ragen bis zu 120,0 mm hoch in die äußeren Schichten von Wand 6."
            ),
            (
                true,
                "Die Fußpfetten von Dach 1 ragen bis zu 120,0 mm hoch in die äußeren Schichten von Wand 8."
            ),
            (
                false,
                "Auf diesen Wänden steht noch ein Geschoss, das Dach stößt hinein. Ohne gewählte Wände kommt „dach“ auf das oberste."
            ),
        ]
    );
    assert_eq!([2, 6].map(|wall| edge_at(&s, wall, 1000.0)), [2500.0; 2]);

    // A wall that is drawn later has nothing to do with the roof until that is laid on the walls again.
    let (mut s, _) = Fake::session();
    walls(&mut s, &RECTANGLE, &json!({}));
    run(&mut s, "roof.create", json!({"pitch": steep}));
    run(&mut s, "wall.delete", json!({"wall": 2}));
    let anew = json!({"start": [9825, 175, 0], "end": [9825, 5825, 0]});
    run(&mut s, "wall.create", anew);
    run(&mut s, "roof.edit", json!({"pitch": steep}));
    assert_eq!(edge_at(&s, 5, 1000.0), 2500.0);
    run(&mut s, "roof.edit", json!({"from_walls": true}));
    close(edge_at(&s, 5, 1000.0), up, 1e-3, "drawn later");

    // At 60 degrees the rafters come down on the counter battens of the walls under the eaves, which reach
    // 55 out from the studs: to 2620 - 40 / cos - 55 tan = 2444.74. Without the roof they are whole again.
    run(&mut s, "roof.edit", json!({"pitch": 60.0_f64.to_radians()}));
    let battens = |s: &Session, length: f64| {
        let all = called_in_wall(s, 1, "Konterlatte");
        assert!(!all.is_empty());
        for batten in all {
            close(batten.length, length, 1e-3, "counter batten");
        }
        assert_eq!(edge_at(s, 1, 1000.0), 2500.0);
    };
    battens(&s, 2444.737);
    run(&mut s, "roof.delete", json!({"roof": 1}));
    battens(&s, 2500.0);

    // A roof that begins 320 lower than it should, with 10 degrees: over the jack at 940 the wall ends at
    // 2300 - 40 / cos + 1115 tan = 2456. Less two plates and the lintel, 122 and 160, that is too low for a
    // window up to 2200, and its wall stays as it is. The roof is made all the same.
    let (mut s, _) = Fake::session();
    walls(&mut s, &RECTANGLE, &json!({}));
    run(
        &mut s,
        "wall.opening",
        json!({"wall": 2, "position": 1000, "height": 1300}),
    );
    let low = json!({"pitch": 10.0_f64.to_radians(), "height": 2300});
    let outcome = run(&mut s, "roof.create", low);
    assert!(
        says(&outcome, "Reicht bis unter das Dach: Wand 4"),
        "{outcome:?}"
    );
    assert!(
        says(&outcome, "Wand 2 endet nicht am Dach: "),
        "{outcome:?}"
    );
    assert_eq!(
        (edge_at(&s, 2, 1000.0), wall_values(&s, 2).get("roof")),
        (2500.0, None)
    );
}

/// A plumb cut at either end gives a blank of run / cos + height tan. The third jack's
/// long edge is 1640 from the corner, less half the hip width projected at 45 degrees.
/// The dormer meets the 45 degree roof after 1200 / (1 - tan); its header leans back
/// another 45 degrees, so the bottom runs a further 160 tan(45 - pitch) past the top.
#[test]
fn hand_changes_follow_the_slope_at_both_ends() {
    use frato_geom::Convex;
    use frato_timber::{ElementId, Finished, Model};
    use std::f64::consts::{FRAC_PI_4, SQRT_2};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pitch.frato");
    let make = |shape: &str, pitch: f64| {
        let (mut s, _) = Fake::session();
        let roof = json!({"outline":[[0,0,2600],[8000,0,2600],[8000,6000,2600],[0,6000,2600]],
            "shape":shape, "pitch":pitch, "overhang":500, "rafter_width":80, "rafter_height":200,
            "spacing":800, "ridge":"purlin"});
        run(&mut s, "roof.create", roof);
        s
    };
    for (name, index, angles) in [
        ("Sparren", 2, &[35., 45., 40., 40.][..]),
        ("Gratschifter", 2, &[35.][..]),
        ("Gaubensparren", 1, &[10.][..]),
    ] {
        let jack = name == "Gratschifter";
        let dormer = name == "Gaubensparren";
        let pitch = if dormer {
            FRAC_PI_4
        } else {
            40_f64.to_radians()
        };
        let shape = if jack { "hip" } else { "gable" };
        let mut s = make(shape, pitch);
        if dormer {
            run(&mut s, "roof.dormer", json!({"at":[4000,1000,0]}));
        }
        let rafters = called(&s, name);
        let neighbour = rafters[index + 1].id;
        // Change at the foot, extra length, extra height on each side of the centre.
        let changes = [
            (
                "modify.length",
                json!({"end":"start","by":120}),
                -120.,
                120.,
                0.,
            ),
            ("modify.section", json!({"height":240}), 0., 0., 20.),
            (
                "modify.length",
                json!({"end":"start","by":-200}),
                200.,
                -200.,
                0.,
            ),
            ("modify.length", json!({"end":"end","by":-30}), 0., -30., 0.),
            ("modify.move", json!({"by":[90,0,0]}), 0., 0., 0.),
        ];
        let mut cases = Vec::new();
        let mut own = rafters.iter().skip(index).filter(|r| r.id != neighbour);
        for (command, mut params, along, extra, half) in changes {
            let r = own.next().unwrap();
            params["elements"] = json!([r.id]);
            run(&mut s, command, params);
            cases.push((r.id, along, extra, half, s.place(r.id).unwrap()));
            if jack || dormer {
                break;
            }
        }
        let before = state(&mut s);
        for (step, &degrees) in angles.iter().enumerate() {
            let a = f64::to_radians(degrees);
            let overhang = if dormer {
                300.
            } else if step == 3 {
                700.
            } else {
                500.
            };
            if dormer {
                run(&mut s, "roof.dormer", json!({"dormer":1, "pitch":a}));
            } else if step == 3 {
                run(
                    &mut s,
                    "roof.edit",
                    json!({"height":2900, "overhang":overhang}),
                );
            } else {
                run(&mut s, "roof.edit", json!({"pitch":a}));
            }
            if step == 0 {
                run(&mut s, "edit.undo", json!({}));
                assert_eq!(state(&mut s), before);
                for &(id, .., start) in &cases {
                    assert_eq!(s.place(id).unwrap(), start);
                }
                run(&mut s, "edit.redo", json!({}));
            }
            run(&mut s, "file.save", json!({"path":path}));
            let doc = newest().load::<Value>(&path).unwrap().package.document;
            let model: Model = serde_json::from_value(doc["model"].clone()).unwrap();
            let other = model.element(ElementId(neighbour)).unwrap().frame;
            let (run, height, seat) = if dormer {
                (1200. / (1. - a.tan()), 160., 120. * a.sin())
            } else {
                (if jack { 1640. - 60. * SQRT_2 } else { 3000. }, 200., 40.)
            };
            let length = (overhang + run) / a.cos()
                + height * a.tan()
                + if dormer {
                    height * (FRAC_PI_4 - a).tan()
                } else {
                    0.
                };
            for &(id, along, extra, half, start) in &cases {
                let what = format!("{name} #{id} at {degrees}, overhang {overhang}");
                let id = ElementId(id);
                let beam = model.element(id).unwrap();
                let frame = beam.frame;
                let foot = other.point_to_local(frame.origin());
                close(foot.x, along, 1e-6, &what);
                close(frame.origin().x, start.start[0], 1e-6, &what);
                if step == 2 {
                    close(frame.origin().distance(start.start.into()), 0., 1e-6, &what);
                }
                close(frame.x().distance(other.x()), 0., 1e-9, &what);
                close(beam.length(), length + extra, 1e-6, &what);
                let body = Finished::of(&model.part(id).unwrap(), &frame, &frame).unwrap();
                // 240 instead of 200 about the centre adds 20 above the roof and 20 to the seat.
                close(foot.z + body.reach(DVec3::Z).1, height + half, 1e-6, &what);
                // At the outer edge of the plate: the plumb heel runs up by x = depth tan.
                // The dormer's 120 wide seat cuts 120 sin square to its slope.
                let x = overhang / a.cos() + seat * a.tan() - along;
                let wood = |dz| {
                    let p = DVec3::new(x, 40., seat + half + dz);
                    let r = DVec3::splat(0.06);
                    body.overlaps(&Convex::block(p - r, p + r).unwrap())
                };
                assert!(!wood(-0.5) && wood(0.5), "{what}: birdsmouth");
            }
        }
    }

    // Rafter six: right edge of the first at -400 + 80, five of eleven gaps
    // over 8800 - 80, then moved 90. Its place is 3733.6 even on a new grid.
    let mut s = make("gable", 40_f64.to_radians());
    let id = called(&s, "Sparren")[5].id;
    run(
        &mut s,
        "modify.move",
        json!({"elements":[id],"by":[90,0,0]}),
    );
    for (command, edit) in [
        ("roof.frame", json!({"spacing":700})),
        ("roof.edit", json!({"length":9000})),
        ("roof.edit", json!({"verge":600})),
    ] {
        run(&mut s, command, edit);
        close(s.place(id).unwrap().start[0], 3733.6, 0.05, command);
        run(&mut s, "edit.undo", json!({}));
    }

    // The first 800 of 5149.75 is a repair piece even on a longer roof.
    // At 25 degrees the blank loses 1194.66. A rafter shortened from the
    // foot to 1300 would be only 105.34, less than its 200 high section.
    let mut s = make("gable", FRAC_PI_4);
    let rafters = called(&s, "Sparren");
    let (tail, short) = (rafters[2].id, rafters[3].id);
    let place = s.place(tail).unwrap();
    let point = DVec3::from(place.start) + 800. * DVec3::from(place.axis);
    let cut = json!({"elements":[tail],"point":point,"normal":place.axis});
    run(&mut s, "modify.split", cut);
    let trim = json!({"elements":[short],"end":"start","length":1300});
    run(&mut s, "modify.length", trim);
    let head = rafters[4].id;
    let trim = json!({"elements":[head],"end":"end","by":-2600});
    run(&mut s, "modify.length", trim);
    let length = |s: &Session, id| {
        s.elements()
            .into_iter()
            .find(|e| e.id == id)
            .unwrap()
            .length
    };
    // 5149.75 - 2600 = 2549.75 is over half the shorter blank (3955.08).
    // Following it down leaves 1355.08, now under half on the way back.
    let flat = 25_f64.to_radians();
    let left = 3500. / flat.cos() + 200. * flat.tan() - 2600.;
    close(length(&s, head), 2549.75, 0.01, "head cut");
    for pitch in [50_f64.to_radians(), flat, FRAC_PI_4] {
        let out = run(&mut s, "roof.edit", json!({"pitch":pitch}));
        close(length(&s, tail), 800., 1e-6, "repair piece");
        if pitch > FRAC_PI_4 {
            run(&mut s, "edit.undo", json!({}));
            continue;
        }
        close(length(&s, head), left, 1e-6, "head cut below half");
        if pitch == flat {
            close(length(&s, short), 1300., 1e-6, "no scrap");
        } else {
            assert!(says(&out, &format!("#{head} Sparren (Maße)")), "{out:?}");
        }
    }

    // A level row spans -400 to 8400. Split at 4000 it leaves 4400;
    // shortened by 3000 it leaves 5800 even when a window divides the row.
    let split = json!({"point":[4000,0,0],"normal":[1,0,0]});
    let window = json!({"side":1,"position":1500,"up":1600,"width":900,"length":1200});
    for (command, mut hand, edit, params, expected) in [
        (
            "modify.length",
            json!({"length":600,"end":"end"}),
            "roof.edit",
            json!({"length":7000}),
            600.,
        ),
        (
            "modify.split",
            split,
            "roof.edit",
            json!({"length":9000}),
            4400.,
        ),
        (
            "modify.length",
            json!({"by":-3000,"end":"end"}),
            "roof.opening",
            window,
            5800.,
        ),
    ] {
        let mut s = make("gable", 40_f64.to_radians());
        let layers = json!({"above":"lattung 30","batten_length":12000});
        run(&mut s, "roof.layers", layers);
        let row = called(&s, "Dachlattung")[6].id;
        hand["elements"] = json!([row]);
        run(&mut s, command, hand);
        run(&mut s, edit, params);
        close(length(&s, row), expected, 1e-6, edit);
    }
}

/// The free bore stays in plan on the axis, 100 above the underside. Its distance along the
/// rafter at 30 degrees is (2700 cos 45 - 100 sin 45 + 100 sin 30) / cos 30. Then take
/// four chains of changes of the roof back in another order.
#[test]
fn a_bore_in_a_rafter_comes_back_with_the_pitch() {
    let degrees = |pitch: f64| pitch.to_radians();
    let (mut s, _) = Fake::session();
    walls(&mut s, &RECTANGLE, &json!({}));
    run(
        &mut s,
        "roof.create",
        json!({"pitch": degrees(45.0), "overhang": 500}),
    );
    let rafter = called(&s, "Sparren")[3].id;
    let frame = |s: &mut Session| {
        s.wait_idle();
        let scene = s.scene();
        scene.items.iter().find(|i| i.id == rafter).unwrap().frame
    };
    let now = frame(&mut s);
    let bores = [(2700.0, 0.0, now.y()), (900.0, 40.0, now.y())].map(|(x, y, direction)| {
        let start = now.point_to_world(DVec3::new(x, y, 100.0));
        let bore = json!({"elements": [rafter], "start": start, "direction": direction, "diameter": 20,
            "depth": 30});
        made(&run(&mut s, "joint.drill", bore), "joint")
    });
    let start = |s: &Session, bore: u64| -> DVec3 {
        serde_json::from_value(joint_params(s, bore)["start"].clone()).unwrap()
    };
    let was = bores.map(|bore| start(&s, bore));
    run(&mut s, "roof.edit", json!({"pitch": degrees(30.0)}));
    let flat = frame(&mut s);
    close(
        flat.point_to_local(start(&s, bores[0])).x,
        2180.63,
        0.01,
        "from the foot",
    );
    run(&mut s, "roof.edit", json!({"pitch": degrees(45.0)}));

    let bored = |enabled: bool| ("joint.edit", json!({"joint": bores[0], "enabled": enabled}));
    let pitch = |pitch: f64| ("roof.edit", json!({"pitch": degrees(pitch)}));
    let eaves = |overhang: f64| ("roof.edit", json!({"overhang": overhang}));
    let higher = |by: f64| {
        (
            "modify.length",
            json!({"elements": [rafter], "end": "end", "by": by}),
        )
    };
    let chains = [
        vec![
            pitch(30.0),
            eaves(700.0),
            pitch(20.0),
            eaves(500.0),
            pitch(45.0),
        ],
        vec![
            bored(false),
            pitch(60.0),
            eaves(300.0),
            pitch(45.0),
            bored(true),
            eaves(500.0),
        ],
        vec![
            higher(-2600.0),
            pitch(25.0),
            higher(2600.0),
            bored(false),
            pitch(45.0),
            bored(true),
        ],
        vec![
            eaves(900.0),
            pitch(35.0),
            bored(false),
            pitch(55.0),
            eaves(500.0),
            bored(true),
            pitch(45.0),
        ],
    ];
    for (n, chain) in chains.into_iter().enumerate() {
        for (command, params) in chain {
            run(&mut s, command, params);
        }
        for (bore, was) in bores.iter().zip(was) {
            let is = start(&s, *bore);
            assert!(is.distance(was) < 1e-3, "chain {n}: {is}, not {was}");
        }
    }
}

/// On an L the two wings end in gables, and at the outer corner between them there is a hip. It is said where, and what is
/// offered makes a gable of the shorter side there: side 6 is 8000 long and side 1 is 11 000.
#[test]
fn a_hip_that_nobody_chose_is_said() {
    let (mut s, _) = Fake::session();
    let outline = [
        [0, 0, 2620],
        [11_000, 0, 2620],
        [11_000, 5000, 2620],
        [6000, 5000, 2620],
        [6000, 8000, 2620],
        [0, 8000, 2620],
    ];
    let params = json!({"outline": outline, "pitch": pitch()});
    let outcome = run(&mut s, "roof.create", params.clone());
    let gables = |s: &Session| {
        let sides = roof(s).params["sides"].as_array().unwrap().clone();
        let gables = sides.into_iter().filter(|side| side["gable"] == true);
        gables
            .map(|side| side["id"].as_u64().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(gables(&s), [2, 5]);
    let how = "zwischen Seite 6 und Seite 1. Für einen Giebel dort: „dachdaten dach=1 seite=5 art=traufe“, danach „dachdaten dach=1 seite=6 art=giebel“; der Giebel an Seite 5 wird dabei zum Walm.";
    assert!(says(&outcome, how), "{:?}", outcome.notes);
    for (side, kind) in [(5, "eaves"), (6, "gable")] {
        run(
            &mut s,
            "roof.edit",
            json!({"roof": 1, "side": side, "kind": kind}),
        );
    }
    assert_eq!(gables(&s), [2, 6]);

    // Who asks for hips knows it.
    let (mut s, _) = Fake::session();
    let mut hipped = params;
    hipped["shape"] = json!("hip");
    let outcome = run(&mut s, "roof.create", hipped);
    assert!(!says(&outcome, "Walm"), "{:?}", outcome.notes);
}

/// A house of 10 m by 8 m gets longer. The start stays unless somebody says otherwise. The length runs along the ridge and
/// across the joists, also when the width is the longer side. What leaves no room for the timbers is refused.
#[test]
fn a_rectangle_gets_a_length_and_a_width() {
    let outline = json!([[0, 0, 0], [10000, 0, 0], [10000, 8000, 0], [0, 8000, 0]]);
    for (kind, key) in [("roof", "roof"), ("floor", "floor")] {
        for (sizes, [left, right, front, back]) in [
            (json!({"length": 10500}), [0, 10500, 0, 8000]),
            (
                json!({"length": 10500, "end": "start"}),
                [-500, 10000, 0, 8000],
            ),
            (
                json!({"length": 10500, "end": "both"}),
                [-250, 10250, 0, 8000],
            ),
            (json!({"length": 9000, "width": 7000}), [0, 9000, 0, 7000]),
            (json!({"width": 11000}), [0, 10000, 0, 11000]),
        ] {
            let mut s = real();
            run(
                &mut s,
                &format!("{kind}.create"),
                json!({"outline": outline, "height": 2600}),
            );
            let mut params = sizes.clone();
            params[key] = json!(1);
            let command = format!("{kind}.edit");
            run(&mut s, &command, params);
            let view = s.constructions().remove(0).params;
            let corners: Vec<[f64; 2]> = serde_json::from_value(view["corners"].clone()).unwrap();
            let most = |at: usize| {
                corners
                    .iter()
                    .map(move |own| own[at])
                    .fold(f64::MIN, f64::max)
            };
            let least = |at: usize| {
                corners
                    .iter()
                    .map(move |own| own[at])
                    .fold(f64::MAX, f64::min)
            };
            let expected = [left, right, front, back].map(f64::from);
            assert_eq!(
                [least(0), most(0), least(1), most(1)],
                expected,
                "{kind} {sizes}"
            );
            let size =
                json!({"length": expected[1] - expected[0], "width": expected[3] - expected[2]});
            assert_eq!(view["rectangle"], size, "{kind} {sizes}");
        }
        for (name, value, limit) in [
            ("length", 10.5, "Meinst du 10500?"),
            ("width", 8.25, "Meinst du 8250?"),
            ("length", 1.5, "mindestens"),
        ] {
            let mut s = real();
            let new = json!({"outline": outline, "height": 2600});
            run(&mut s, &format!("{kind}.create"), new);
            let before = s.elements().len();
            let params = json!({key: 1, name: value});
            let error = run_err(&mut s, &format!("{kind}.edit"), params);
            let said = format!("{error:?}");
            assert!(
                said.contains("keinen Platz") && said.contains(limit),
                "{said}"
            );
            assert_eq!(s.elements().len(), before);
        }
        let mut s = real();
        let angled = json!([
            [0, 0, 0],
            [10000, 0, 0],
            [10000, 4000, 0],
            [5000, 4000, 0],
            [5000, 8000, 0],
            [0, 8000, 0]
        ]);
        run(
            &mut s,
            &format!("{kind}.create"),
            json!({"outline": angled, "height": 2600}),
        );
        let error = run_err(
            &mut s,
            &format!("{kind}.edit"),
            json!({key: 1, "length": 11000}),
        );
        assert!(format!("{error:?}").contains("kein Rechteck"), "{error:?}");
    }
}

/// Walls and a floor stay below a roof that gets longer. The lines that the message gives bring them along.
#[test]
fn what_stays_below_a_longer_roof_is_told_with_its_lines() {
    let mut s = real();
    let corners = [[0, 0, 0], [8000, 0, 0], [8000, 6000, 0], [0, 6000, 0]];
    for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        let wall = json!({"start": from, "end": to, "height": 2600});
        run(&mut s, "wall.create", wall);
    }
    run(&mut s, "floor.create", json!({"height": 2600}));
    run(&mut s, "roof.create", json!({}));
    let outcome = run(&mut s, "roof.edit", json!({"length": 10_850}));
    for part in [
        "Wand 2, Decke 1",
        "„wanddaten wand=2 anfangspunkt=10500;0;0 endpunkt=10500;6000;0 mitnehmen=nein“",
        "„deckendaten decke=1 länge=10850“",
    ] {
        assert!(says(&outcome, part), "{part}: {:?}", outcome.notes);
    }
    let wall =
        json!({"wall": 2, "start": [10_500, 0, 0], "end": [10_500, 6000, 0], "take_along": false});
    run(&mut s, "wall.edit", wall);
    let outcome = run(&mut s, "floor.edit", json!({"floor": 1, "length": 10_850}));
    assert!(!says(&outcome, "bleibt"), "{:?}", outcome.notes);
    let outcome = run(&mut s, "roof.edit", json!({"length": 10_850}));
    assert!(!says(&outcome, "Nur das Dach"), "{:?}", outcome.notes);
}

// 14 gaps on 10 m: take the seven odd zero-based places. A post covers just one
// board of place 7. A dormer at 2500..4900 removes place 5, not a substitute.
#[test]
fn paired_ties_follow_the_grid_and_keep_three_layer_bolts() {
    use frato_geom::{Convex, Frame};
    use frato_session::Hardware;
    use frato_timber::{ElementId, Finished, Model};
    let (mut s, _) = Fake::session();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ties.frato");
    let outline = [
        [0, 0, 940],
        [10000, 0, 940],
        [10000, 8500, 940],
        [0, 8500, 940],
    ];
    run(
        &mut s,
        "roof.create",
        json!({"outline":outline,"pitch":42_f64.to_radians(),"trimmer_joint":"none"}),
    );
    let before = state(&mut s);
    for params in [
        json!({"tie":"pair"}),
        json!({"tie":"between","collar_height":2800,"tie_joint":"hanger"}),
        json!({"tie":"pair","setback":100,"collar_height":3000}),
    ] {
        run_err(&mut s, "roof.frame", params);
        assert_eq!(state(&mut s), before);
    }
    run(
        &mut s,
        "roof.frame",
        json!({"tie":"pair","middle_purlins":"50%"}),
    );
    let check = |s: &mut Session, count: usize, length: f64| {
        let pins = s.fasteners().unwrap();
        assert_eq!(pins.len(), count * 2);
        for pin in pins {
            assert_eq!(pin.elements.len(), 3);
            let Hardware::Fastener {
                length: l,
                nuts,
                washers,
                ..
            } = pin.hardware
            else {
                panic!()
            };
            assert_eq!((l, nuts, washers.len()), (length, 1, 2));
        }
    };
    // Window x=3512..4112, board x=3508.57..3568.57. The lower header
    // starts 80 down the slope. Its bottom at the board is
    // 940 + 160/cos42 - 500 tan42 + (up-80) sin42 - 200 cos42.
    // The top of the tie is 3013.3586: contact at up = 3751.7620.
    for (up, count) in [(3900., 7), (3751.78, 7), (3751.74, 6)] {
        let outcome = run(
            &mut s,
            "roof.opening",
            json!({
                "side":1, "kind":"window", "position":3512, "up":up, "width":600, "length":600
            }),
        );
        assert_eq!(
            called(&s, "Zange").len(),
            2 * count,
            "{up}: {:?}",
            outcome.notes
        );
        check(&mut s, count, 240.);
        run(&mut s, "edit.undo", json!({}));
    }
    // A centred resize keeps the centre at H + 80; an explicit move
    // keeps the edited coordinate. After the pitch drops the moved board
    // lies wholly above its mate: 2853 + 30 > 2600 + 160.
    let boards = called(&s, "Zange");
    let id = boards[0].id;
    let mate = boards[1].id;
    for (command, params, z, misses) in [
        (
            "modify.section",
            json!({"elements":[id],"width":60,"height":180}),
            2590.2320,
            false,
        ),
        (
            "modify.move",
            json!({"elements":[id],"by":[0,0,30]}),
            2883.3586,
            true,
        ),
    ] {
        run(&mut s, command, params);
        let outcome = run(&mut s, "roof.edit", json!({"pitch":38_f64.to_radians()}));
        let scene = s.scene();
        let bottom = |number| {
            scene
                .items
                .iter()
                .find(|e| e.id == number)
                .unwrap()
                .frame
                .origin()
                .z
        };
        close(bottom(id), z, 0.01, "edited board");
        close(bottom(mate), 2600.2320, 0.01, "mate");
        let warned = outcome.notes.iter().any(|note| {
            note.en.contains("fastener does not go through")
                && [id, mate]
                    .iter()
                    .all(|n| note.en.contains(&format!("Zange #{n}")))
        });
        assert_eq!(warned, misses, "{:?}", outcome.notes);
        run(&mut s, "edit.undo", json!({}));
        run(&mut s, "edit.undo", json!({}));
    }
    // H = 940 + 2125 tan(p); blank = 8500 - 2 (2125 - 140/sin p).
    // M12 with washers and nut: 60 + 80 + 60 + 8 + 10.8 + 1.75 = 220.55.
    for (pitch, blank, bolt_z, bolt_y) in [
        (42., 4668.4534, 2933.3586, 2124.1804),
        (38., 4704.7954, 2680.2320, 2129.9392),
    ] {
        if pitch == 38. {
            run(&mut s, "roof.edit", json!({"pitch":38_f64.to_radians()}));
        }
        let boards = called(&s, "Zange");
        assert_eq!(boards.len(), 14);
        for board in boards {
            close(board.length, blank, 0.01, "blank");
        }
        // Probe the wood after all cuts, not the joint inputs. First station
        // x = -360 + 10720/14. At mid-depth the slope end is 80/sin(p)
        // outboard of the bore. On either side of the 6.5 mm bore radius
        // a 0.16 mm cube must find air, then wood, in each of the three layers.
        run(&mut s, "file.save", json!({"path":path}));
        let doc = newest().load::<Value>(&path).unwrap().package.document;
        let model: Model = serde_json::from_value(doc["model"].clone()).unwrap();
        let x = -360. + 10720. / 14.;
        let mut tested = 0;
        for pin in s.fasteners().unwrap() {
            let p = pin.frame.origin();
            close(p.z, bolt_z, 0.01, "bolt height");
            close(p.y.min(8500. - p.y), bolt_y, 0.01, "bolt line");
            if (p.x - x).abs() > 200. {
                continue;
            }
            let wood = pin
                .elements
                .iter()
                .map(|&number| {
                    let id = ElementId(number);
                    Finished::of(
                        &model.part(id).unwrap(),
                        &model.element(id).unwrap().frame,
                        &Frame::WORLD,
                    )
                    .unwrap()
                })
                .collect::<Vec<_>>();
            let probe = |dx, u, dz| {
                let y = if p.y < 4250. { u } else { 8500. - u };
                let q = DVec3::new(x + dx, y, bolt_z + dz);
                let r = DVec3::splat(0.08);
                let cube = Convex::block(q - r, q + r).unwrap();
                wood.iter().any(|w| w.overlaps(&cube))
            };
            for dx in [-70., 0., 70.] {
                for sign in [-1., 1.] {
                    assert!(
                        !probe(dx, bolt_y, sign * 6.25),
                        "bore blocked: {pitch}, {dx}, {sign}"
                    );
                    assert!(
                        probe(dx, bolt_y, sign * 6.75),
                        "bore too wide: {pitch}, {dx}, {sign}"
                    );
                }
                if dx != 0. {
                    let end = bolt_y - 80. / f64::to_radians(pitch).sin();
                    assert!(!probe(dx, end - 0.25, 0.), "long: {pitch}, {dx}");
                    assert!(probe(dx, end + 0.25, 0.), "short: {pitch}, {dx}");
                }
            }
            tested += 1;
        }
        assert_eq!(tested, 2);
    }
    // For h=120 the screw needs 68 cos(p) <= 60 mm:
    // 58.89 at 30°, 61.63 at 25°. Neither end may leave a stray screw.
    run(
        &mut s,
        "roof.frame",
        json!({"tie":"between","collar_height":2300,"tie_joint":"screws","collar_depth":120}),
    );
    for (p, screws) in [(30_f64, 30), (25., 0)] {
        let changed = run(&mut s, "roof.edit", json!({"pitch":p.to_radians()}));
        assert_eq!(s.fasteners().unwrap().len(), screws, "{:?}", changed.notes);
        assert_eq!(says(&changed, "zu wenig Holz für Schrauben"), screws == 0);
    }
    for _ in 0..3 {
        run(&mut s, "edit.undo", json!({}));
    }
    // The end of a leaning post and the middle of a horizontal beam
    // cross station 8. Removing the host of station 2 also removes its pair.
    let host = s.fasteners().unwrap()[0]
        .elements
        .iter()
        .copied()
        .find(|id| !boards.iter().any(|e| e.id == *id))
        .unwrap();
    for (command, params) in [
        (
            "beam.create",
            json!({"start":[5000,4250,0],"end":[5050,4250,3800],"width":140,"height":140}),
        ),
        (
            "beam.create",
            json!({"start":[4400,4250,2650],"end":[5600,4250,2650],"width":140,"height":140}),
        ),
        ("edit.delete", json!({"elements":[host]})),
    ] {
        let outcome = run(&mut s, command, params);
        assert!(says(&outcome, "kein Kehlholz"), "{:?}", outcome.notes);
        assert_eq!(called(&s, "Zange").len(), 12);
        check(&mut s, 6, 240.);
        run(&mut s, "edit.undo", json!({}));
    }
    let (mut source, _) = Fake::session();
    let post = dir.path().join("post.frato");
    run(
        &mut source,
        "beam.create",
        json!({"start":[5000,4250,0],"end":[5000,4250,3800],"width":140,"height":140,"name":"Pfosten"}),
    );
    run(&mut source, "file.save", json!({"path":post}));
    let inserted = run(
        &mut s,
        "file.insert",
        json!({"path":post,"base":[0,0,0],"to":[0,0,0]}),
    );
    assert!(says(&inserted, "Pfosten"), "{:?}", inserted.notes);
    assert_eq!(called(&s, "Zange").len(), 12);
    let far = run(
        &mut s,
        "beam.create",
        json!({"start":[30000,0,0],"end":[30000,0,1000],"width":100,"height":100}),
    );
    assert!(!says(&far, "kein Kehlholz"));
    check(&mut s, 6, 240.);
    let dormer = run(
        &mut s,
        "roof.dormer",
        json!({"roof":1,"side":1,"position":2500,"up":1600,"width":2400,"height":1000}),
    );
    // The post exclusion is rebuilt, but the same omission is only told once.
    assert_eq!(
        dormer
            .notes
            .iter()
            .filter(|n| n.en.contains("station 6:"))
            .count(),
        1
    );
    run(
        &mut s,
        "roof.opening",
        json!({"roof":1,"side":1,"kind":"chimney","position":7000,"up":3100,"width":600,"length":500,"clear":50}),
    );
    check(&mut s, 5, 240.);
    let outcome = run(&mut s, "roof.edit", json!({"roof":1,"length":10500}));
    assert!(says(&outcome, "Ortgang"), "{:?}", outcome.notes);
    check(&mut s, 5, 240.);
    run(
        &mut s,
        "roof.dormer",
        json!({"roof":1,"dormer":1,"width":3000}),
    );
    check(&mut s, 5, 240.);
    // The last kept place is -360 + 13*748 = 9364.
    let ids = called(&s, "Zange");
    let scene = s.scene();
    let mut xs = scene
        .items
        .iter()
        .filter(|item| ids.iter().any(|e| e.id == item.id))
        .map(|item| (item.frame.origin() + item.frame.y() * 30.).x.round() as i32)
        .collect::<Vec<_>>();
    xs.sort_unstable();
    assert_eq!(
        xs,
        [318, 458, 1814, 1954, 6302, 6442, 7798, 7938, 9294, 9434]
    );
    // M16: 200 + 10 + 14.8 + 2 = 226.8 -> 240.
    run(&mut s, "roof.frame", json!({"roof":1,"diameter":16}));
    check(&mut s, 5, 240.);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "roof.frame", json!({"roof":1,"rafter_width":100}));
    // 10500 + 800 - 100 = 14 gaps of 800. At x = 2050 the board
    // reaches 2160 through the dormer trimmer. At x = 6850 it reaches
    // 6960 into the chimney clearance (starts at 6950). Only 1,11,13 fit.
    check(&mut s, 3, 260.);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "file.save", json!({"path":path}));
    assert_eq!(newest().load::<Value>(&path).unwrap().source_version, 9);
    let (mut t, _) = Fake::session();
    run(&mut t, "file.open", json!({"path":path}));
    check(&mut t, 5, 240.);
    run(&mut t, "edit.delete", json!({"elements":[ids[0].id]}));
    check(&mut t, 4, 240.);
    run(&mut t, "edit.undo", json!({}));
    check(&mut t, 5, 240.);
}

// 4080 + 2 × (400 - 40) = 6 bays at 800. Every second station:
// x = 440, 2040, 3640. Purlin top at 1000 + 1600 tan(45°) = 2600.
fn short_tie_roof() -> (Session, u64) {
    let mut s = real();
    run(
        &mut s,
        "roof.create",
        json!({
            "outline":[[0,0,0],[4080,0,0],[4080,6400,0],[0,6400,0]], "height":1000,
            "pitch":45_f64.to_radians(), "gables":"2;4", "middle_purlins":"50%", "language":"de"
        }),
    );
    let near = called(&s, "Mittelpfette")[0].id;
    (s, near)
}

fn pairs(s: &mut Session, n: usize) {
    assert_eq!(called(s, "Zange").len(), 2 * n);
    assert_eq!(s.fasteners().unwrap().len(), 2 * n);
}

fn saved_timber(path: &std::path::Path, number: u64) -> frato_timber::Finished {
    use frato_geom::Frame;
    use frato_timber::{ElementId, Finished, Model};
    let doc = newest().load::<Value>(path).unwrap().package.document;
    let model: Model = serde_json::from_value(doc["model"].clone()).unwrap();
    let id = ElementId(number);
    Finished::of(
        &model.part(id).unwrap(),
        &model.element(id).unwrap().frame,
        &Frame::WORLD,
    )
    .unwrap()
}

#[test]
fn each_board_needs_both_finished_purlin_tops() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bearing.frato");
    for (degrees, offset) in [(0_f64, 0.), (23., 80_000.)] {
        let (mut s, near) = short_tie_roof();
        run(&mut s, "roof.frame", json!({"tie":"pair"}));
        let angle = degrees.to_radians();
        let axis = DVec3::new(angle.cos(), angle.sin(), 0.);
        let origin = DVec3::X * offset;
        if degrees != 0. {
            let ids: Vec<_> = elements(&s).iter().map(|e| e.id).collect();
            run(
                &mut s,
                "modify.rotate",
                json!({"elements":ids,"centre":[0,0,0],"about":"z","angle":angle}),
            );
            run(
                &mut s,
                "modify.move",
                json!({"elements":ids,"by":origin.to_array()}),
            );
        }
        let at = |x: f64| (origin + axis * x).to_array();
        // The last right board spans 3680..3740. Any strip covering more
        // than 1 mm² bears. Across 140 mm the last passing cut on a 0.001
        // grid is 3680.008 (1.12 mm²), the first failing one 3680.007 (0.98).
        for (x, n) in [(3680.008, 3), (3680.007, 2), (3000., 2)] {
            let cut = run(
                &mut s,
                "joint.plane_cut",
                json!({
                    "elements":[near], "point":at(x), "normal":axis.to_array(), "keep":at(0.)
                }),
            );
            assert_eq!(
                says(&cut, "Platz 6: kein Kehlholz (Auflager"),
                n == 2,
                "{x}: {:?}",
                cut.notes
            );
            pairs(&mut s, n);
            run(&mut s, "file.save", json!({"path":path}));
            let wood = saved_timber(&path, near);
            close(
                wood.reach(axis).1 - origin.dot(axis),
                x,
                0.0001,
                "finished purlin end",
            );
            if x == 3000. {
                let edit = run(&mut s, "roof.edit", json!({"pitch":39_f64.to_radians()}));
                assert_eq!(edit.value["tie_stations"], json!({"fitted":2,"omitted":1}));
                assert!(
                    edit.notes
                        .iter()
                        .any(|m| m.en.contains("station 6: no tie (no bearing"))
                );
                pairs(&mut s, 2);
                run(&mut s, "edit.undo", json!({}));
            }
            run(&mut s, "edit.undo", json!({}));
            pairs(&mut s, 3);
        }
        // Cut through the middle board at 2040 - 40 - 30. The loose
        // half also carries the next board and the entire last station.
        run(
            &mut s,
            "modify.split",
            json!({"elements":[near],"point":at(1970.),"normal":axis.to_array()}),
        );
        pairs(&mut s, 3);
        run(&mut s, "file.save", json!({"path":path}));
        run(&mut s, "file.open", json!({"path":path}));
        run(&mut s, "roof.frame", json!({"tie":"pair"}));
        pairs(&mut s, 3);
    }
}

#[test]
fn only_purlin_pairs_follow_a_missing_or_lowered_support() {
    let (mut s, near) = short_tie_roof();
    run(&mut s, "edit.delete", json!({"elements":[near]}));
    for (settings, n) in [
        (json!({"tie":"pair", "collar_height":"purlin"}), 0),
        (json!({"tie":"pair", "collar_height":3000}), 6),
        (
            json!({"tie":"between", "every":2, "collar_height":"purlin"}),
            3,
        ),
    ] {
        let frame = run(&mut s, "roof.frame", settings);
        let boards = called(&s, "Zange").len() + called(&s, "Kehlbalken").len();
        assert_eq!(boards, n, "{:?}", frame.notes);
        if n == 0 {
            assert_eq!(frame.value["tie_stations"], json!({"omitted":3}));
            pairs(&mut s, 0);
        }
        run(&mut s, "edit.undo", json!({}));
    }
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "roof.frame", json!({"tie":"pair"}));
    for (dz, n) in [(-100, 0), (100, 3)] {
        run(
            &mut s,
            "modify.move",
            json!({"elements":[near], "by":[0,0,dz]}),
        );
        pairs(&mut s, n);
    }
    run(&mut s, "edit.undo", json!({}));
    pairs(&mut s, 0);
}

/// A 9 by 8 m rectangle turned before picking the corners. The rounding at
/// the eaves is much less than a millimetre across the width of a cheek.
#[test]
fn unbolted_cheeks_tolerate_rounded_roof_corners() {
    for degrees in [0_f64, 7., 23., 37., 90.] {
        let turn = DVec2::from_angle(degrees.to_radians());
        for scale in [1_f64, 10., 100.] {
            let outline = [[0., 0.], [9000., 0.], [9000., 8000.], [0., 8000.]].map(|xy| {
                let p = turn.rotate(DVec2::from_array(xy)) + DVec2::new(1000., 2000.);
                ((p * scale).round() / scale).extend(0.).to_array()
            });
            let (mut s, _) = Fake::session();
            run(
                &mut s,
                "roof.create",
                json!({"outline":outline,"height":2800,"pitch":42_f64.to_radians(),"middle_purlins":"50%"}),
            );
            let frame = run(&mut s, "roof.frame", json!({"tie":"pair","bolts":0}));
            let counts = &frame.value["tie_stations"];
            assert!(
                counts.get("fitted").is_some() && counts.get("not_held").is_none(),
                "{degrees} {scale}: {:?}",
                frame.notes
            );
        }
    }
}

/// Station 4: boards x=1940..2000 and 2080..2140, rafters #4 and #11 between them.
/// A lost bolt leaves the boards in place. Count the station once, even with both ends loose.
#[test]
fn paired_ties_need_a_distinct_live_bolt_through_each_end() {
    let move_both = |x| json!({"elements":[4,11],"by":[x,0,0]});
    let bolt = |length| json!({"joint":78,"params":{"length":length}});
    let mut cases = vec![
        (
            1,
            "joint.edit",
            json!({"joint":78,"enabled":false}),
            true,
            5,
        ),
        (1, "joint.delete", json!({"joint":78}), true, 5),
        (
            1,
            "joint.edit",
            json!({"joint":78,"params":{"kind":"bore"}}),
            true,
            5,
        ),
        // Both bolts now go through #11, neither through #4.
        (
            1,
            "joint.edit",
            json!({"joint":78,"params":{"start":[1940,4780,2680],
            "end":[2140,4780,2680],"only_selected":false}}),
            true,
            6,
        ),
        // At 45 degrees the lower pin is at y = 1680 - 60 sqrt(2) - 30.
        // Putting the upper on this line leaves 12 bolts but only 11 sets of holes.
        (
            2,
            "joint.edit",
            json!({"joint":81,"params":{"start":[1940,1565.147186,2650]}}),
            true,
            12,
        ),
    ];
    // M12 needs 60 + 80 + 60 + 2 x 4 + 10.8 + 1.75 = 220.55, not the stock length of 240.
    for length in [120, 200, 215, 220, 221, 240] {
        cases.push((1, "joint.edit", bolt(length), length < 221, 6));
    }
    // Two nuts with washers and one turn each: 200 + 2(4 + 10.8 + 1.75) = 233.1.
    // A plain dowel needs just the wood, from x=1940 to x=2140.
    for (kind, first) in [("rod", 234), ("dowel", 200)] {
        for length in [first - 1, first] {
            cases.push((
                1,
                "joint.edit",
                json!({"joint":78,"params":{"kind":kind,"length":length}}),
                length < first,
                6,
            ));
        }
    }
    // Only with a pin can the board bridge up to its own width.
    for bolts in [0, 1] {
        cases.push((
            bolts,
            "modify.move",
            json!({"elements":[22],"by":[200,0,0]}),
            true,
            bolts * 6,
        ));
        for shift in [1, 20, 59, 61, 110, 250] {
            cases.push((
                bolts,
                "modify.move",
                move_both(shift),
                shift > if bolts == 0 { 1 } else { 60 },
                bolts * 6,
            ));
        }
    }
    for (bolts, command, args, loose, listed) in cases {
        let (mut s, _) = short_tie_roof();
        let frame = json!({"tie":"pair","bolts":bolts});
        run(&mut s, "roof.frame", frame.clone());
        let edit = run(&mut s, command, args.clone());
        let lost = |o: &Outcome| {
            o.notes.iter().any(|m| {
                m.en.contains("station 4")
                    && m.en.contains("not held")
                    && m.de.contains("ohne Halt")
            })
        };
        assert_eq!(lost(&edit), loose, "{bolts} {args}: {:?}", edit.notes);
        assert_eq!(called(&s, "Zange").len(), 6);
        assert_eq!(s.fasteners().unwrap().len(), listed, "{args}");
        if bolts == 2 {
            // The list still has both pins. In the wood only the lower axis is clear.
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("pins.frato");
            run(&mut s, "file.save", json!({"path":path}));
            for (id, x) in [(22, 1970.), (4, 2040.), (23, 2110.)] {
                let wood = saved_timber(&path, id);
                for shift in [-30., 30.] {
                    let p = DVec3::new(x, 1680. - 60. * 2_f64.sqrt() + shift, 2680. + shift);
                    let r = DVec3::splat(0.1);
                    let probe = frato_geom::Convex::block(p - r, p + r).unwrap();
                    assert_eq!(wood.overlaps(&probe), shift > 0., "#{id}: {p}");
                }
            }
        }
        if args == move_both(250) {
            assert!(says(&edit, "250 mm"), "{:?}", edit.notes);
        }
        let far = run(
            &mut s,
            "beam.create",
            json!({"start":[-9000,-9000,0],"end":[-9000,-5000,0]}),
        );
        assert!(!lost(&far), "{:?}", far.notes);
        let again = run(&mut s, "roof.frame", frame);
        let counts = if loose {
            json!({"fitted":2,"not_held":1})
        } else {
            json!({"fitted":3})
        };
        assert_eq!(
            again.value["tie_stations"], counts,
            "{args}: {:?}",
            again.notes
        );
        assert_eq!(lost(&again), loose, "{args}: {:?}", again.notes);
    }

    // At fixed height an edit of one rafter does not run the exclusion rule.
    // Stop #4 at y=1000, well before y=1595: warn without taking either board away.
    let (mut s, _) = short_tie_roof();
    run(
        &mut s,
        "roof.frame",
        json!({"tie":"pair","collar_height":2600}),
    );
    let cut = run(
        &mut s,
        "modify.stretch",
        json!({
            "elements":[4],"way":"length","end":"end","to":[2040,1000,2000]
        }),
    );
    assert!(says(&cut, "Zange ohne Halt"), "{:?}", cut.notes);
    pairs(&mut s, 3);
}

#[test]
fn hand_deletions_count_once_per_station_after_rebuilding() {
    let (mut s, near) = short_tie_roof();
    run(&mut s, "roof.frame", json!({"tie":"pair"}));
    let boards = called(&s, "Zange");
    for n in [1, 2] {
        let taken: Vec<_> = boards.iter().take(n).map(|e| e.id).collect();
        run(&mut s, "edit.delete", json!({"elements":taken}));
        let edit = run(&mut s, "roof.edit", json!({"pitch":39_f64.to_radians()}));
        assert_eq!(
            edit.value["tie_stations"],
            json!({"fitted":2,"removed_by_hand":1})
        );
        assert!(
            edit.notes
                .iter()
                .any(|m| m.en == "Tie stations: 2 fitted, 1 removed by hand.")
        );
        assert!(says(&edit, "2 belegt, 1 von Hand entfernt."));
        assert_eq!(s.fasteners().unwrap().len(), 4);
        run(&mut s, "edit.undo", json!({}));
        run(&mut s, "edit.undo", json!({}));
    }
    // Keep an edit to the middle station. The last station loses its
    // edited board with its seat; name the loss and restore it on undo.
    let (middle, last) = (boards[2].id, boards[4].id);
    run(
        &mut s,
        "modify.section",
        json!({"elements":[middle,last],"width":70,"height":160}),
    );
    run(
        &mut s,
        "edit.delete",
        json!({"elements":[boards[0].id,boards[1].id]}),
    );
    let cut = run(
        &mut s,
        "joint.plane_cut",
        json!({"elements":[near],"point":[3000,0,0],"normal":[1,0,0],"keep":[0,0,0]}),
    );
    assert!(
        cut.notes
            .iter()
            .any(|m| m.en.contains("removed:") && m.en.contains(&format!("#{last} "))),
        "{:?}",
        cut.notes
    );
    let edit = run(&mut s, "roof.edit", json!({"pitch":39_f64.to_radians()}));
    assert_eq!(
        edit.value["tie_stations"],
        json!({"fitted":1,"omitted":1,"removed_by_hand":1})
    );
    assert!(says(&edit, "1 belegt, 1 ausgelassen, 1 von Hand entfernt."));
    let wide = |s: &Session| {
        called(s, "Zange")
            .into_iter()
            .filter(|e| e.width == 70.)
            .map(|e| e.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(wide(&s), [middle]);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(wide(&s), [middle, last]);
}

#[test]
fn posts_meet_the_finished_tie_not_its_old_end() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("peg.frato");
    let (mut s, _) = short_tie_roof();
    run(&mut s, "roof.frame", json!({"tie":"pair","bolts":0}));
    let id = called(&s, "Zange")[0].id;
    run(&mut s, "edit.select", json!({"elements":[id]}));
    run(
        &mut s,
        "fastener.create",
        json!({"kind":"peg","diameter":20,
        "start":[340,2600,2680],"end":[400,2600,2680],"only_selected":true}),
    );
    run(
        &mut s,
        "joint.plane_cut",
        json!({"elements":[id],"point":[0,4000,0],"normal":[0,1,0],"keep":[0,2000,0]}),
    );
    run(&mut s, "edit.select", json!({"mode":"none"}));
    // The left board spans x=340..400. Its slope cut starts at
    // y=1600-140/sin(45°). Touching the opposite end is not a clash.
    // At 4100 the post misses the saw cut but hits after stretching.
    let post = |s: &mut Session, y: i32| {
        run(
            s,
            "beam.create",
            json!({
                "start":[335,y,0],"end":[335,y,3100],"width":50,"height":50
            }),
        )
    };
    let clear = post(&mut s, 4100);
    assert!(!says(&clear, "kein Kehlholz"));
    run(&mut s, "edit.undo", json!({}));
    run(
        &mut s,
        "modify.stretch",
        json!({"elements":[id],"way":"length","end":"end","to":[400,4250,2600]}),
    );
    for (y, hit) in [(4100, true), (4249, true), (4250, false), (4410, false)] {
        let change = post(&mut s, y);
        assert_eq!(says(&change, "stößt an"), hit, "{y}: {:?}", change.notes);
        assert_eq!(called(&s, "Zange").len(), 6);
        assert_eq!(s.fasteners().unwrap().len(), 1);
        run(&mut s, "file.save", json!({"path":path}));
        let (start, end) = saved_timber(&path, id).reach(DVec3::Y);
        close(start, 1600. - 140. * 2_f64.sqrt(), 0.01, "slope cut");
        close(end, 4250., 0.01, "stretched end");
        run(&mut s, "edit.undo", json!({}));
    }
}

#[test]
fn a_wall_head_blocks_a_pair_but_a_linked_gable_yields_to_it() {
    // The two plates span x=1000..3000, y=3040..3200, z=2640..2760.
    // Only station 4 crosses them: x=1940..2000 and 2080..2140, each
    // cutting 60 × 160 × 60 out of each plate. At z=2600 they only touch.
    // The gable at x=0..365 overlaps the first board by 25, but it is
    // the wall that must give way there, not the pair.
    for angle in [0_f64, 23_f64.to_radians()] {
        let (sin, cos) = angle.sin_cos();
        let at = |x: f64, y: f64| [x * cos - y * sin, x * sin + y * cos, 0.];
        let house = json!({
            "outline":[at(0.,0.),at(4080.,0.),at(4080.,6400.),at(0.,6400.)],"height":1000,
            "pitch":45_f64.to_radians(),"gables":"2;4","middle_purlins":"50%","language":"de"
        });
        for (layers, height, gable, count) in [
            ("studs 160", 2760, false, 2),
            ("studs 160", 2600, false, 3),
            ("studs 365", 1000, true, 3),
            ("panel 365 Brick", 1000, true, 3),
        ] {
            let (start, end) = if gable {
                (at(365., 6280.), at(365., 120.))
            } else {
                (at(1000., 3200.), at(3000., 3200.))
            };
            let wall = json!({"start":start,"end":end,"height":height,"layers":layers,"side":"right","language":"de"});
            for wall_first in [true, false] {
                let mut s = real();
                if wall_first {
                    run(&mut s, "wall.create", wall.clone());
                }
                run(&mut s, "roof.create", house.clone());
                let mut reply = run(&mut s, "roof.frame", json!({"tie":"pair"}));
                let plain =
                    (!wall_first && height == 2600).then(|| s.list("production", None).unwrap());
                if !wall_first {
                    reply = run(&mut s, "wall.create", wall.clone());
                    if gable {
                        run(&mut s, "wall.edit", json!({"wall":1,"top":"roof","roof":1}));
                    }
                }
                pairs(&mut s, count);
                if count == 2 {
                    assert!(
                        reply
                            .notes
                            .iter()
                            .any(|note| note.en.contains("station 4: no tie (#")
                                && note.de.contains("Platz 4: kein Kehlholz (#")
                                && note.de.contains("Rähm")),
                        "{:?}",
                        reply.notes
                    );
                }
                run(&mut s, "wall.delete", json!({"wall":1}));
                pairs(&mut s, 3);
                if let Some(plain) = plain {
                    assert_eq!(s.list("production", None).unwrap(), plain);
                }
            }
        }
    }
}

#[test]
fn retained_ties_bear_at_their_finished_levels() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notched.frato");
    // Notch floor 2600 - 20 = 2580, lap shoulder halfway at 2590.
    // Lowered together, both seats are at 2500. Each covers 60 × 140.
    for (degrees, lap, together) in [
        (0_f64, false, false),
        (23., false, false),
        (0., true, false),
        (0., false, true),
    ] {
        let (mut s, _) = short_tie_roof();
        run(&mut s, "roof.frame", json!({"tie":"pair"}));
        if degrees != 0. {
            let ids: Vec<_> = elements(&s).iter().map(|e| e.id).collect();
            run(
                &mut s,
                "modify.rotate",
                json!({"elements":ids,"centre":[0,0,0],"about":"z","angle":degrees.to_radians()}),
            );
        }
        let mut joints = Vec::new();
        let fit = if together {
            run(
                &mut s,
                "modify.move",
                json!({"elements":[17,18,20,21,22,23,24,25],"by":[0,0,-100]}),
            )
        } else {
            let boards = if lap { vec![20] } else { (20..=25).collect() };
            run(
                &mut s,
                "modify.move",
                json!({"elements":boards,"by":[0,0,-20]}),
            );
            let hosts = if lap {
                let cut = run(&mut s, "joint.half_lap", json!({"elements":[20,17]}));
                joints.push(cut.value["joints"][0].as_u64().unwrap());
                vec![18]
            } else {
                vec![17, 18]
            };
            let cut = run(
                &mut s,
                "joint.notch",
                json!({"hosts":hosts,"guests":boards}),
            );
            joints.push(common::made(&cut, "joint"));
            cut
        };
        assert!(!says(&fit, "Auflager"), "{:?}", fit.notes);
        pairs(&mut s, 3);
        run(&mut s, "file.save", json!({"path":path}));
        let bottom = saved_timber(&path, 20).reach(DVec3::Z).0;
        close(
            bottom,
            if together { 2500. } else { 2580. },
            0.001,
            "lowered underside",
        );
        let mut reopened = real();
        run(&mut reopened, "file.open", json!({"path":path}));
        run(
            &mut reopened,
            "edit.attributes",
            json!({"elements":[1],"comment":"x"}),
        );
        pairs(&mut reopened, 3);
        assert!(
            joints
                .iter()
                .all(|id| reopened.joints().iter().any(|j| j.id == *id))
        );
    }
}

#[test]
fn existing_pairs_stay_on_the_upper_pieces_of_split_rafters() {
    // At 45° the middle purlin is at y=1600, z=2600. Both cuts leave
    // the bolt on the upper piece, which has no rafter key of its own.
    // Three occupied stations still have two boards and two bolts each.
    for y in [700, 1500] {
        let (mut s, _) = short_tie_roof();
        run(&mut s, "roof.frame", json!({"tie":"pair","bolts":1}));
        let south: Vec<_> = called(&s, "Sparren")
            .into_iter()
            .filter(|e| s.place(e.id).unwrap().axis[1] > 0.)
            .map(|e| e.id)
            .collect();
        let d = std::f64::consts::FRAC_1_SQRT_2;
        run(
            &mut s,
            "modify.split",
            json!({
                "elements":south, "point":[2040,y,1000+y], "normal":[0,d,d]
            }),
        );
        run(
            &mut s,
            "beam.create",
            json!({
                "start":[-9000,-9000,0],"end":[-9000,-5000,0]
            }),
        );
        pairs(&mut s, 3);
    }
}

/// The eaves are shortened by sawing the rafters and deleting the pieces with the keys.
/// 4080 between the gables: seven pairs of rafters, three of them (stations 2, 4 and 6) with a
/// tie of two boards and a bolt at each end. The purlin is at y=1600, z=2600. A cut at y=700
/// leaves the tie on the upper pieces, one at y=3000 on the lower ones.
#[test]
fn ties_stay_on_the_pieces_left_of_sawn_rafters() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("feet.frato");
    let d = std::f64::consts::FRAC_1_SQRT_2;
    // The sides that are sawn, whether one rafter with a tie goes altogether, what stays.
    for (y, sides, whole, turned, left) in [
        (700., 1, false, false, 3),
        (700., 2, false, true, 3),
        (700., 2, true, false, 2),
        (3000., 1, false, false, 0),
    ] {
        let case = format!("{y} {sides} {whole} {turned}");
        let (mut s, _) = short_tie_roof();
        run(&mut s, "roof.frame", json!({"tie":"pair","bolts":1}));
        for board in called(&s, "Zange") {
            run(
                &mut s,
                "edit.attributes",
                json!({"elements":[board.id],"comment":"mine"}),
            );
        }
        let bolts = |s: &Session| -> Vec<_> {
            let all = s.fasteners().unwrap().into_iter();
            all.map(|f| (f.frame.origin(), f.elements)).collect()
        };
        let before = bolts(&s);
        let mut feet = Vec::new();
        for (way, y) in [(1., y), (-1., 6400. - y)].into_iter().take(sides) {
            let rafters = called(&s, "Sparren").into_iter();
            let side = rafters.filter(|e| s.place(e.id).unwrap().axis[1] * way > 0.);
            let side: Vec<_> = side.map(|e| e.id).collect();
            assert_eq!(side.len(), 7);
            let z = 1000. + if way > 0. { y } else { 6400. - y };
            run(
                &mut s,
                "modify.split",
                json!({"elements":side,"point":[2040,y,z],"normal":[0,d * way,d]}),
            );
            feet.extend(side);
        }
        if whole {
            // The bolt names the piece in which it sits.
            let bolt = &s.fasteners().unwrap()[0];
            let upper = bolt.elements.iter().find(|id| {
                let all = s.elements();
                all.iter().any(|e| e.id == **id && e.name == "Sparren")
            });
            feet.push(*upper.unwrap());
        }
        let deleted = run(&mut s, "edit.delete", json!({"elements":feet}));
        // Of the whole one nothing is left, of the others the upper piece.
        let why = if whole {
            "Sparren von Hand gelöscht"
        } else {
            "der Sparren reicht nicht bis dorthin"
        };
        assert_eq!(says(&deleted, why), left < 3, "{case}: {:?}", deleted.notes);
        if turned {
            let all: Vec<_> = s.elements().iter().map(|e| e.id).collect();
            run(
                &mut s,
                "modify.rotate",
                json!({"elements":all,"centre":[0,0,0],"about":"z","angle":23_f64.to_radians()}),
            );
        }
        let holds = |s: &mut Session, step: &str| {
            let boards = called(s, "Zange");
            assert_eq!(boards.len(), 2 * left, "{case} {step}");
            assert!(boards.iter().all(|e| e.comment == "mine"), "{case} {step}");
            let there = bolts(s);
            assert_eq!(there.len(), 2 * left, "{case} {step}");
            // Each where it was, turned with the roof, through both boards and a rafter.
            let turn = DVec2::from_angle(if turned { 23_f64.to_radians() } else { 0. });
            for (at, through) in there {
                let same = |(was, _): &(DVec3, _)| {
                    at.distance(turn.rotate(was.truncate()).extend(was.z)) < 0.01
                };
                assert!(before.iter().any(same), "{case} {step}: {at}");
                let all = s.elements();
                let rafters = all
                    .iter()
                    .filter(|e| through.contains(&e.id) && e.name == "Sparren");
                assert_eq!((through.len(), rafters.count()), (3, 1), "{case} {step}");
            }
        };
        holds(&mut s, "deleted");
        run(&mut s, "edit.undo", json!({}));
        run(&mut s, "edit.redo", json!({}));
        holds(&mut s, "again");
        run(&mut s, "file.save", json!({"path":path}));
        let mut s = real();
        run(&mut s, "file.open", json!({"path":path}));
        // Whatever works the roof out again finds the same pieces.
        run(&mut s, "roof.frame", json!({"tie":"pair","bolts":1}));
        holds(&mut s, "opened");
    }
}

/// A rafter sawn 190 up from its foot, the foot deleted. What is left still lies on the wall
/// plate, the middle purlin and the ridge purlin and meets the rafter opposite: three seats and
/// the ridge joint, also when the roof is worked out anew for a name, turned or from a file. It is
/// the rafter of the roof now, so with another pitch it goes along and keeps all four. A file does
/// not say what was sawn: with one saved in between, or by an earlier version, the piece is a loose
/// timber that stays where it is and loses them, and that is said.
#[test]
fn a_rafter_without_its_foot_keeps_its_seats() {
    for is_loose in [false, true] {
        keeps_its_seats(is_loose);
    }
}

fn keeps_its_seats(is_loose: bool) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("foot.frato");
    let mut s = real();
    run(
        &mut s,
        "roof.create",
        json!({
            "outline":[[0,0,0],[8080,0,0],[8080,7200,0],[0,7200,0]],"height":1000,
            "pitch":0.75_f64.atan(),"shape":"gable","overhang":400,"verge":400,"spacing":800,
            "middle_purlins":"60%","language":"de"
        }),
    );
    let foot = called(&s, "Sparren").into_iter().find(|e| {
        let place = s.place(e.id).unwrap();
        place.axis[1] > 0. && place.low[0] < 1240. && place.high[0] > 1240.
    });
    let foot = foot.unwrap().id;
    run(
        &mut s,
        "modify.split",
        json!({"elements":[foot],"point":[1240,-152,836],"normal":[0,0.8,0.6],"gap":0}),
    );
    let left = s.elements().iter().map(|e| e.id).max().unwrap();
    if is_loose {
        run(&mut s, "file.save", json!({"path":path}));
        s = real();
        run(&mut s, "file.open", json!({"path":path}));
    }
    run(&mut s, "edit.delete", json!({"elements":[foot]}));
    for (step, held) in [
        ("named", (3, 1)),
        ("turned", (3, 1)),
        ("opened", (3, 1)),
        ("pitch", if is_loose { (0, 0) } else { (3, 1) }),
    ] {
        let lost = "Rest eines zersägten Holzes";
        match step {
            "turned" => {
                let all: Vec<_> = s.elements().iter().map(|e| e.id).collect();
                run(
                    &mut s,
                    "modify.rotate",
                    json!({"elements":all,"centre":[0,0,0],"about":"z","angle":23_f64.to_radians()}),
                );
            }
            "opened" => {
                run(&mut s, "file.save", json!({"path":path}));
                s = real();
                run(&mut s, "file.open", json!({"path":path}));
            }
            "pitch" => {
                let changed = run(&mut s, "roof.edit", json!({"roof":1,"pitch":0.8}));
                assert_eq!(says(&changed, lost), is_loose, "{:?}", changed.notes);
            }
            _ => {}
        }
        if step != "pitch" {
            let named = run(&mut s, "roof.edit", json!({"roof":1,"name":step}));
            assert!(!says(&named, lost), "{step}: {:?}", named.notes);
        }
        s.wait_idle();
        let joints = s.joints();
        let own = joints.iter().filter(|j| j.elements.contains(&left));
        let own: Vec<_> = own.collect();
        assert!(own.iter().all(|j| j.issue.is_none()), "{step}");
        let count = |of: &str| own.iter().filter(|j| j.edit_command == of).count();
        assert_eq!(
            (count("joint.birdsmouth"), count("joint.ridge")),
            held,
            "{step}"
        );
    }
}

/// A rafter with a tie is sawn at y=-200 and y=1250, 200 below the eaves line and 350 below the
/// purlin. The tie at z=2600 is bolted to the third piece. Without the first piece the three ties
/// stay; without the third there is nothing left that carries one of them, although the second is
/// still there. Without bolts nothing shows that a piece carries a tie: with the rafter deleted below
/// z=2250 two ties are fitted, not three. The first tie is at the second rafter, x from 400 to 480.
#[test]
fn a_tie_goes_with_the_piece_that_carries_it() {
    let d = std::f64::consts::FRAC_1_SQRT_2;
    let (mut s, _) = short_tie_roof();
    run(&mut s, "roof.frame", json!({"tie":"pair","bolts":1}));
    let bolt = s.fasteners().unwrap()[0].frame.origin();
    // The piece of the rafter in which this bolt sits.
    let carrier = |s: &Session| {
        let mut all = s.fasteners().unwrap().into_iter();
        let own = all.find(|f| f.frame.origin().distance(bolt) < 0.01);
        let own = own.unwrap().elements;
        // A loose piece is no part of the roof.
        let mut all = s.elements().into_iter();
        let piece = all.find(|e| e.name == "Sparren" && own.contains(&e.id));
        piece.unwrap().id
    };
    let pieces_with_bolts = |s: &Session| -> Vec<Vec<u64>> {
        let all = s.fasteners().unwrap().into_iter();
        all.map(|f| f.elements).collect()
    };
    let first = carrier(&s);
    let way = s.place(first).unwrap().axis[1].signum();
    for y in [-200., 1250.] {
        let at = if way > 0. { y } else { 6400. - y };
        let piece = carrier(&s);
        run(
            &mut s,
            "modify.split",
            json!({"elements":[piece],"point":[2040,at,1000. + y],"normal":[0,d * way,d]}),
        );
    }
    // What is done to the foot alone does not touch the piece in which the bolt sits.
    let foot = json!([first]);
    for (command, params) in [
        ("modify.section", json!({"elements":foot,"width":100})),
        ("modify.section", json!({"elements":foot,"height":220})),
        ("modify.move", json!({"elements":foot,"by":[80,0,0]})),
    ] {
        let was = pieces_with_bolts(&s);
        run(&mut s, command, params);
        pairs(&mut s, 3);
        assert_eq!(pieces_with_bolts(&s), was, "{command}");
        run(&mut s, "edit.undo", json!({}));
    }
    run(&mut s, "edit.delete", json!({"elements":[first]}));
    pairs(&mut s, 3);
    let piece = carrier(&s);
    let deleted = run(&mut s, "edit.delete", json!({"elements":[piece]}));
    assert!(
        says(&deleted, "der Sparren reicht nicht bis dorthin"),
        "{:?}",
        deleted.notes
    );
    pairs(&mut s, 2);

    let (mut s, _) = short_tie_roof();
    let rafter = called(&s, "Sparren").into_iter().find(|e| {
        let place = s.place(e.id).unwrap();
        place.axis[1] > 0. && (place.low[0] - 400.).abs() < 1.
    });
    let rafter = rafter.unwrap().id;
    run(
        &mut s,
        "modify.split",
        json!({"elements":[rafter],"point":[2040,1250,2250],"normal":[0,d,d]}),
    );
    run(&mut s, "edit.delete", json!({"elements":[rafter]}));
    run(
        &mut s,
        "roof.frame",
        json!({"tie":"pair","bolts":0,"collar_height":1800}),
    );
    assert_eq!(called(&s, "Zange").len(), 4);
}

/// A rafter is moved 200 aside, a beam of the same section drawn in its old line, and the rafter
/// deleted whole. The beam never was a piece of it: a new pitch leaves it where it is, and it is
/// still there when the roof is deleted.
#[test]
fn a_beam_drawn_in_the_line_of_a_deleted_rafter_stays_a_beam() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("beam.frato");
    for opened in [false, true] {
        let mut s = real();
        run(
            &mut s,
            "roof.create",
            json!({
                "outline":[[0,0,0],[8080,0,0],[8080,7200,0],[0,7200,0]],"height":1000,
                "pitch":0.75_f64.atan(),"shape":"gable","overhang":400,"verge":400,
                "spacing":800,"language":"de"
            }),
        );
        let rafter = called(&s, "Sparren").into_iter().find(|e| {
            let place = s.place(e.id).unwrap();
            place.axis[1] > 0. && place.low[0] < 1240. && place.high[0] > 1240.
        });
        let rafter = rafter.unwrap().id;
        run(
            &mut s,
            "modify.move",
            json!({"elements":[rafter],"by":[200,0,0]}),
        );
        let beam = run(
            &mut s,
            "beam.create",
            json!({"start":[1280,400,1250],"end":[1280,1200,1850],"width":80,"height":200}),
        );
        let beam = common::made(&beam, "element");
        let place = |s: &Session| {
            let at = s.place(beam).unwrap();
            (at.start, at.axis, at.low, at.high)
        };
        let before = place(&s);
        run(&mut s, "edit.delete", json!({"elements":[rafter]}));
        if opened {
            run(&mut s, "file.save", json!({"path":path}));
            s = real();
            run(&mut s, "file.open", json!({"path":path}));
        }
        assert!(!roof(&s).elements.contains(&beam), "{opened}");
        run(&mut s, "roof.edit", json!({"roof":1,"pitch":0.8}));
        assert_eq!(place(&s), before, "{opened}");
        run(&mut s, "roof.delete", json!({"roof":1}));
        assert_eq!(place(&s), before, "{opened}");
    }
}

#[test]
fn retained_ties_use_any_timber_under_the_two_seats() {
    let (mut s, near) = short_tie_roof();
    run(&mut s, "roof.frame", json!({"tie":"pair"}));
    // Right half begins 10 mm before the board at 2080. Its top stays
    // at 2600 over both stations, regardless of which face is uppermost.
    run(
        &mut s,
        "modify.split",
        json!({"elements":[near],"point":[2070,0,0],"normal":[1,0,0]}),
    );
    for (command, args) in [
        (
            "modify.stretch",
            json!({"elements":[26],"way":"length","end":"end","change":100}),
        ),
        (
            "modify.roll",
            json!({"elements":[26],"angle":std::f64::consts::PI}),
        ),
        (
            "modify.section",
            json!({"elements":[26],"width":140,"height":200,"keep":"top"}),
        ),
    ] {
        run(&mut s, command, args);
        pairs(&mut s, 3);
        run(&mut s, "edit.undo", json!({}));
    }
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.delete", json!({"elements":[near]}));
    pairs(&mut s, 0);
    // Drawn backwards: y = 1740 - 140 .. 1740, z = 2360 + 240.
    run(
        &mut s,
        "beam.create",
        json!({"start":[4480,1740,2360],"end":[-400,1740,2360],"width":140,"height":240}),
    );
    pairs(&mut s, 3);
}

#[test]
fn retained_ties_warn_on_a_hand_edit_and_ignore_a_deleted_board() {
    let post = |s: &mut Session, x| {
        run(
            s,
            "beam.create",
            json!({"start":[x,3000,0],"end":[x,3000,3100],"width":50,"height":50,"name":"Post"}),
        )
    };
    let (mut s, _) = short_tie_roof();
    run(&mut s, "roof.frame", json!({"tie":"pair"}));
    post(&mut s, 280);
    // The 10 mm gap at x=330..340 becomes a 20 mm overlap.
    for (command, args) in [
        ("modify.move", json!({"elements":[20],"by":[-30,0,0]})),
        (
            "modify.section",
            json!({"elements":[20],"width":90,"height":160,"keep":"right"}),
        ),
    ] {
        let edit = run(&mut s, command, args);
        assert!(
            edit.notes
                .iter()
                .any(|m| m.en.contains("hits #26 Post") && m.de.contains("stößt an #26 Post")),
            "{:?}",
            edit.notes
        );
        pairs(&mut s, 3);
        run(&mut s, "edit.undo", json!({}));
    }
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.delete", json!({"elements":[20]}));
    post(&mut s, 370);
    let frame = run(&mut s, "roof.frame", json!({"tie":"pair"}));
    assert_eq!(
        frame.value["tie_stations"],
        json!({"fitted":2,"removed_by_hand":1})
    );
    assert!(called(&s, "Zange").iter().any(|e| e.id == 21));
    assert_eq!(s.fasteners().unwrap().len(), 4);
}

#[test]
fn retained_ties_repeat_omissions_only_with_the_totals() {
    let (mut s, near) = short_tie_roof();
    run(&mut s, "roof.frame", json!({"tie":"pair"}));
    // The same station stays out but for a different reason after reset.
    run(
        &mut s,
        "beam.create",
        json!({"start":[1950,3000,0],"end":[1950,3000,3100],"width":50,"height":50,"name":"Post"}),
    );
    run(&mut s, "edit.delete", json!({"elements":[near]}));
    for (command, args) in [
        ("construction.reset", json!({"construction":1})),
        ("roof.frame", json!({"tie":"pair"})),
    ] {
        let edit = run(&mut s, command, args);
        assert!(
            says(&edit, "Platz 4: kein Kehlholz (#26 Post)"),
            "{:?}",
            edit.notes
        );
        assert!(says(&edit, "2 belegt, 1 ausgelassen."));
        pairs(&mut s, 2);
    }
    let edit = run(
        &mut s,
        "edit.attributes",
        json!({"elements":[1],"comment":"x"}),
    );
    assert!(!says(&edit, "Platz 4") && !says(&edit, "Kehlholzplätze"));
}

#[test]
fn explicit_tie_settings_alone_raise_the_file_version() {
    let (mut s, _) = Fake::session();
    on_points(&mut s);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("version.frato");
    // A roof made before opening joints. Keep the version-eight boundary under test.
    run(&mut s, "file.save", json!({"path":path}));
    let saved = newest().load::<Value>(&path).unwrap();
    assert_eq!(saved.source_version, 9);
    let older = Format::new(&[Ok, Ok, Ok, Ok, Ok, Ok, Ok]);
    assert!(older.load::<Value>(&path).is_err());
    before_opening_joints(&mut s, &path);
    // All stations omitted: no bolt or board that could otherwise keep the version up.
    for (params, version) in [
        (
            json!({"tie":"pair","every":100,"collar_height":3600,"bolts":0,"setback":0}),
            8,
        ),
        (json!({"collar_ties":false}), 1),
        (json!({"collar_height":3600}), 1),
        (json!({"tie":"between","tie_joint":"screws"}), 8),
        (json!({"tie_joint":"tenon"}), 8),
    ] {
        let outcome = run(&mut s, "roof.frame", params.clone());
        if params["tie_joint"] == "screws" {
            assert!(says(&outcome, "Hirnholz"));
            let hardware = run(&mut s, "list.hardware", json!({}));
            assert!(
                hardware.value.to_string().contains("end grain"),
                "{:?}",
                hardware.value
            );
        }
        if params["tie_joint"] == "tenon" {
            assert_eq!(
                s.joints()
                    .iter()
                    .filter(|j| j.edit_command == "joint.tenon")
                    .count(),
                30
            );
        }
        run(&mut s, "file.save", json!({"path":path}));
        assert_eq!(
            newest().load::<Value>(&path).unwrap().source_version,
            version,
            "{params}"
        );
    }
}

/// The common level of the purlins is 940 + 2125 tan(p). The finished
/// surface is 43.5 lower even where no pair is left in the grid.
#[test]
fn a_linked_loft_moves_with_its_purlins_and_is_never_silently_lost() {
    let (mut s, _) = Fake::session();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("loft.frato");
    run(
        &mut s,
        "roof.create",
        json!({"outline":[[0,0,940],[10000,0,940],[10000,8500,940],[0,8500,940]],"pitch":42_f64.to_radians()}),
    );
    before_opening_joints(&mut s, &path);
    run(
        &mut s,
        "roof.frame",
        json!({"tie":"pair","every":100,"middle_purlins":"50%"}),
    );
    run(
        &mut s,
        "roof.layers",
        json!({"build_up":"insulated","ceiling":"kehlbalken"}),
    );
    let check = |s: &mut Session, wanted: f64| {
        s.wait_idle();
        let ids = called(s, "Innenbekleidung");
        let scene = s.scene();
        let panels = scene
            .items
            .iter()
            .filter(|item| ids.iter().any(|e| e.id == item.id));
        let level = panels
            .filter(|item| item.frame.z().z > 0.99999)
            .collect::<Vec<_>>();
        assert!(!level.is_empty(), "no level lining at {wanted}");
        for item in level {
            close(item.frame.origin().z, wanted, 0.1, "ceiling underside");
        }
    };
    check(&mut s, 2809.86);
    let before = state(&mut s);
    for (id, params) in [
        ("roof.frame", json!({"timbers":false})),
        ("roof.frame", json!({"collar_ties":false})),
        ("roof.layers", json!({"ceiling":2800})),
        ("roof.layers", json!({"ceiling":"NaN"})),
    ] {
        run_err(&mut s, id, params);
        assert_eq!(state(&mut s), before);
    }
    run(&mut s, "roof.edit", json!({"pitch":38_f64.to_radians()}));
    check(&mut s, 2556.73);
    run(&mut s, "edit.undo", json!({}));
    check(&mut s, 2809.86);
    run(&mut s, "file.save", json!({"path":path}));
    assert_eq!(newest().load::<Value>(&path).unwrap().source_version, 9);
    run(&mut s, "file.open", json!({"path":path}));
    check(&mut s, 2809.86);
    run(&mut s, "roof.layers", json!({"ceiling":"first"}));
    run(&mut s, "file.save", json!({"path":path}));
    assert_eq!(newest().load::<Value>(&path).unwrap().source_version, 8);
}

#[test]
fn single_ties_take_the_roof_choice_only_when_they_are_made() {
    let (mut s, _) = Fake::session();
    on_points(&mut s);
    let out = run(
        &mut s,
        "roof.frame",
        json!({"trimmer_joint":"hanger","tie":"between","collar_height":3600}),
    );
    assert!(says(&out, "statt Balkenschuhen") && says(&out, "Hirnholz"));
    let pins = s.fasteners().unwrap().len();
    assert!(pins > 0);
    run(&mut s, "roof.frame", json!({"trimmer_joint":"tenon"}));
    assert_eq!(s.fasteners().unwrap().len(), pins);
    run(&mut s, "roof.frame", json!({"collar_ties":false}));
    run(
        &mut s,
        "roof.frame",
        json!({"tie":"between","collar_height":3600}),
    );
    assert!(s.fasteners().unwrap().is_empty());
    assert_eq!(
        s.joints()
            .iter()
            .filter(|j| j.edit_command == "joint.tenon")
            .count(),
        30
    );
}
