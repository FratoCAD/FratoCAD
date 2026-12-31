//! The layers on, between and below the rafters, through the public interface; clashes on the real kernel. How
//! they are laid is measured in `frato-roof`.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::collections::BTreeSet;
use std::sync::Arc;

use common::*;
use frato_command::{CommandHost, ConstructionView, ElementView, Outcome};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

/// The outer face of the studs. 10 000 by 6000 under a pitch of 3 in 4 (sine 0.6, cosine 0.8) with 500 over the
/// eaves: 3500 / 0.8 = 4375 up the slope on both sides. 400 over the gables, 10 800 along the eaves, fifteen
/// rafters 765.71 apart.
const RECTANGLE: [[f64; 2]; 4] = [
    [0.0, 0.0],
    [10_000.0, 0.0],
    [10_000.0, 6000.0],
    [0.0, 6000.0],
];
const ANGLE: [[f64; 2]; 6] = [
    [0.0, 0.0],
    [12_000.0, 0.0],
    [12_000.0, 6000.0],
    [6000.0, 6000.0],
    [6000.0, 11_000.0],
    [0.0, 11_000.0],
];

/// Walls whose inside is 175 behind the outline, and a roof on them.
fn house(session: &mut Session, outline: &[[f64; 2]], roof: &Value) {
    walls_along(session, outline, 175.0, &json!({}));
    run(session, "roof.create", roof.clone());
}

fn gable(session: &mut Session) {
    house(session, &RECTANGLE, &json!({"pitch": 0.75_f64.atan()}));
}

fn roofs(session: &Session) -> Vec<ConstructionView> {
    let all = session.constructions().into_iter();
    all.filter(|c| c.kind == "roof").collect()
}

fn state(session: &mut Session) -> impl PartialEq + std::fmt::Debug + use<> {
    session.wait_idle();
    (drawn(session), session.joints(), session.constructions())
}

fn called(session: &Session, name: &str) -> Vec<ElementView> {
    let all = drawn(session).into_iter();
    all.filter(|e| e.name == name).collect()
}

fn ids(parts: &[ElementView]) -> BTreeSet<u64> {
    parts.iter().map(|part| part.id).collect()
}

/// Name, square metres, metres and pieces of every layer, to a thousandth.
fn sums(answer: &Value) -> Vec<(String, [f64; 3])> {
    let layers = answer["layers"].as_array().unwrap().iter();
    let layers = layers.map(|layer| {
        let values = ["area_m2", "length_m", "parts"].map(|name| layer[name].as_f64().unwrap());
        let name = layer["name"].as_str().unwrap().to_owned();
        (name, values.map(|value| (value * 1000.0).round() / 1000.0))
    });
    layers.collect()
}

fn layer(name: &str, sums: [f64; 3]) -> (String, [f64; 3]) {
    (name.to_owned(), sums)
}

fn said(outcome: &Outcome) -> Vec<&str> {
    outcome.notes.iter().map(|note| note.de.as_str()).collect()
}

/// Six pairs: 3920 between the outer middles, five gaps of 784. Rise/run 3/4:
/// (1500 + 300) / 0.8 = 2250 on each side.
fn short_roof(length: i32) -> Session {
    let mut s = Session::new(Arc::new(KernelGeometry));
    run(
        &mut s,
        "roof.create",
        json!({
            "outline": [[0,0,0],[length,0,0],[length,3000,0],[0,3000,0]],
            "pitch": 0.75_f64.atan(), "height": 3000, "overhang": 300, "verge": 0, "spacing": 800
        }),
    );
    s
}

fn lay(s: &mut Session) -> Outcome {
    run(
        s,
        "roof.layers",
        json!({"above":"counterbattens 30","counter_width":60}),
    )
}

fn reopen(s: &mut Session) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("roof.frato");
    run(s, "file.save", json!({"path":path}));
    run(s, "file.open", json!({"path":path}));
}

// Middle, number and length on the south slope, including any verge pieces.
fn south(s: &Session, name: &str) -> Vec<(i32, u64, i32)> {
    let mut rows: Vec<_> = called(s, name)
        .iter()
        .filter_map(|part| {
            let at = s.place(part.id).unwrap();
            let x = f64::midpoint(at.low[0], at.high[0]);
            (at.up[1] < -0.5).then_some((x.round() as i32, part.id, part.length.round() as i32))
        })
        .collect();
    rows.sort_unstable();
    rows
}

fn cut_at(s: &mut Session, id: u64, along: f64) -> u64 {
    let place = s.place(id).unwrap();
    let point = [0, 1, 2].map(|i| place.start[i] + place.axis[i] * along);
    let result = run(
        s,
        "modify.split",
        json!({"elements":[id],"point":point,"normal":place.axis,"gap":0}),
    );
    result.value["pieces"][0][1].as_u64().unwrap()
}

/// Only 100 at the foot of a rafter is sawn off and deleted. The counter batten over it still lies
/// on the rest, and in the drawing and the order there are as many as before, also from a file and
/// after the roof was turned.
#[test]
fn a_counter_batten_stays_over_a_rafter_that_lost_its_foot() {
    for opened in [false, true] {
        let mut s = short_roof(4000);
        lay(&mut s);
        let parts = |s: &mut Session| {
            let order = run(s, "list.roof", json!({})).value["layers"][0]["parts"].clone();
            (called(s, "Konterlattung").len(), order)
        };
        let before = parts(&mut s);
        assert_eq!(before, (12, json!(12)));
        let rafter = south(&s, "Sparren")[2].1;
        cut_at(&mut s, rafter, 100.);
        run(&mut s, "edit.delete", json!({"elements":[rafter]}));
        if opened {
            reopen(&mut s);
        }
        assert_eq!(parts(&mut s), before, "{opened}");
        let all: Vec<_> = s.elements().iter().map(|e| e.id).collect();
        run(
            &mut s,
            "modify.rotate",
            json!({"elements":all,"centre":[0,0,0],"about":"z","angle":23_f64.to_radians()}),
        );
        assert_eq!(parts(&mut s), before, "{opened}, turned");
    }
}

/// A counter batten and its rafter both shortened by hand: the end of the batten that the user made stays where it is,
/// although the layer now ends with the rafter. Only an end that nobody touched goes with the layer.
#[test]
fn a_counter_batten_is_shortened_by_hand_only_once() {
    // How the batten and how the rafter lose a piece, the batten afterwards, and how far its foot goes up the slope.
    // Of the rafter sawn at 1200 the layer covers 1201 (see below), less the 300 at the foot of the batten. The rafter
    // begins 150 below the batten: 1100 less at the foot leave 950 bare, less the 1 mm at the cut.
    for (batten, rafter, length, up) in [
        (("end", 850), ("end", 1050), 1400, 0.0),
        (("start", 1000), ("start", 1100), 1250, 0.0),
        (("start", 1100), ("start", 300), 1150, 0.0),
        (("start", 300), ("end", 1050), 901, 0.0),
        (("end", 0), ("end", 1050), 1201, 0.0),
        (("end", 0), ("start", 1100), 1301, 949.0),
    ] {
        for opened in [false, true] {
            let case = format!("{batten:?} {rafter:?} opened={opened}");
            let mut s = short_roof(4000);
            lay(&mut s);
            let row = south(&s, "Konterlattung")[2];
            let below = south(&s, "Sparren")[2].1;
            let cuts = [(row.1, batten), (below, rafter)];
            for (id, (end, by)) in cuts.into_iter().filter(|(_, (_, by))| *by > 0) {
                let cut = json!({"elements":[id], "end":end, "by":-by});
                run(&mut s, "modify.length", cut);
            }
            let foot = s.place(row.1).unwrap().start[2];
            if opened {
                reopen(&mut s);
            }
            for command in ["modify.rotate", "modify.rotate", "modify.copy"] {
                let all: Vec<_> = s.elements().iter().map(|e| e.id).collect();
                let how = if command == "modify.copy" {
                    json!({"elements":all, "by":[10000,0,0]})
                } else {
                    json!({"elements":all, "centre":[0,0,0], "about":"z", "angle":23_f64.to_radians()})
                };
                run(&mut s, command, how);
                let short: Vec<_> = called(&s, "Konterlattung")
                    .iter()
                    .filter(|part| part.length < 2249.0)
                    .map(|part| {
                        (
                            part.length.round() as i32,
                            s.place(part.id).unwrap().start[2],
                        )
                    })
                    .collect();
                assert_eq!(
                    short.len(),
                    if command == "modify.copy" { 2 } else { 1 },
                    "{case}"
                );
                for (is, start) in short {
                    assert_eq!(is, length, "{case} {command}");
                    assert!(
                        (start - foot - up * 0.6).abs() < 0.5,
                        "{case} {command}: {start} {foot}"
                    );
                }
            }
        }
    }
}

/// A row longer than 5000 has two pieces, and their joint goes with a rafter that lost its foot. What was sawn off at the
/// joint is missing there, and nowhere else.
#[test]
fn a_batten_sawn_at_the_joint_of_a_long_row_goes_with_the_joint() {
    // How deep the house is, what the lower batten loses at the joint and the rafter at one end, and the pieces then.
    // (6100 + 300) / 0.8 = 8000 on each side: 5000 + 3000. 849 are bare at the foot: 5000 - 300 and 8000 - 849 - 5000.
    // (4100 + 300) / 0.8 = 5500: the upper piece goes with the head of the rafter, and the lower one stays as sawn.
    for (depth, sawn, rafter, opened, pieces) in [
        (12200, 300, "start", false, vec![2151, 4700]),
        (12200, 300, "start", true, vec![2151, 4700]),
        (8200, 1000, "end", false, vec![4000]),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let house = json!({
            "outline": [[0,0,0],[14000,0,0],[14000,depth,0],[0,depth,0]],
            "pitch": 0.75_f64.atan(), "height": 3000, "overhang": 300, "verge": 0, "spacing": 800
        });
        run(&mut s, "roof.create", house);
        lay(&mut s);
        let (x, below, _) = south(&s, "Sparren")[2];
        let on_it = |s: &Session| -> Vec<_> {
            let rows = south(s, "Konterlattung").into_iter();
            rows.filter(|row| row.0 == x).collect()
        };
        let lower = on_it(&s).into_iter().find(|row| row.2 == 5000).unwrap().1;
        for (id, end, by) in [(lower, "end", -sawn), (below, rafter, -1000)] {
            let cut = json!({"elements":[id], "end":end, "by":by});
            run(&mut s, "modify.length", cut);
        }
        if opened {
            reopen(&mut s);
        }
        lay(&mut s);
        let mut is: Vec<_> = on_it(&s).iter().map(|row| row.2).collect();
        is.sort_unstable();
        assert_eq!(is, pieces, "{depth} opened={opened}");
    }
}

#[test]
fn a_gap_or_a_crossing_does_not_pass_on_the_next_battens_number_or_cut() {
    for (dx, delete) in [(None, true), (None, false), (Some(1000), false)] {
        let mut s = short_roof(4000);
        lay(&mut s);
        let mut wanted = south(&s, "Konterlattung");
        let rafters = south(&s, "Sparren");
        let short = wanted[4].1;
        if delete {
            run(&mut s, "edit.delete", json!({"elements":[short]}));
            wanted.remove(4);
        } else {
            run(
                &mut s,
                "modify.length",
                json!({"elements":[short],"end":"end","by":-300}),
            );
            wanted[4].2 = 1950;
        }
        let rafter = rafters[1].1;
        if let Some(dx) = dx {
            run(
                &mut s,
                "modify.move",
                json!({"elements":[rafter],"by":[dx,0,0]}),
            );
            wanted[1].0 = 1824;
            wanted.sort_unstable();
        } else {
            run(&mut s, "edit.delete", json!({"elements":[rafter]}));
            wanted.remove(1);
        }
        let old = south(&s, "Konterlattung");
        run(&mut s, "roof.edit", json!({"name":"Dach X"}));
        assert_eq!(south(&s, "Konterlattung"), old);
        // Same settings: it is the position of the supports that changed.
        lay(&mut s);
        assert_eq!(south(&s, "Konterlattung"), wanted);
        reopen(&mut s);
        let again = run(&mut s, "roof.layers", json!({"gauge":331}));
        assert_eq!(south(&s, "Konterlattung"), wanted);
        assert!(!again.notes.iter().any(|n| n.en.contains("another version")));
    }
}

#[test]
fn a_roof_with_layers_keeps_its_storey_through_hand_edits_and_a_file() {
    let mut s = short_roof(4000);
    lay(&mut s);
    let rafters = south(&s, "Sparren");
    // One timber stands for the whole roof.
    let name = json!({"elements":[rafters[0].1],"name":"DG"});
    run(&mut s, "storey.name", name);
    let check = |s: &Session, step: &str| {
        let nameless = drawn(s).iter().filter(|part| part.storey != "DG").count();
        assert_eq!(nameless, 0, "{step}");
    };
    check(&s, "named");
    let by = json!({"elements":[rafters[1].1],"by":[1000,0,0]});
    run(&mut s, "modify.move", by);
    reopen(&mut s);
    run(&mut s, "roof.edit", json!({"name":"Dach X"}));
    check(&s, "changed after opening");
    lay(&mut s);
    check(&s, "laid on a moved rafter");
    reopen(&mut s);
    check(&s, "opened");
    run(&mut s, "roof.layers", json!({"gauge":331}));
    check(&s, "laid again after opening");
}

#[test]
fn the_verge_needs_wood_and_a_shared_row_is_not_missing() {
    for (index, dx, count, missing) in [
        (0, Some(120), 12, 1),
        (0, None, 11, 1),
        (2, Some(730), 11, 0),
    ] {
        let mut s = short_roof(4000);
        let r = south(&s, "Sparren")[index].1;
        if let Some(dx) = dx {
            run(&mut s, "modify.move", json!({"elements":[r],"by":[dx,0,0]}));
        } else {
            run(&mut s, "edit.delete", json!({"elements":[r]}));
        }
        let out = lay(&mut s);
        assert_eq!(
            out.notes
                .iter()
                .filter(|n| n.en.contains("without a counter batten"))
                .count(),
            missing
        );
        assert_eq!(called(&s, "Konterlattung").len(), count);
        assert_eq!(sums(&out.value)[0].1[1], count as f64 * 2.25);
        if index == 0 {
            let first = south(&s, "Konterlattung")[0];
            // The new verge is 60 clear of the moved rafter. Only the
            // batten centred at 160 (or 824 after deletion) may remain.
            let (_, corners) = wood(&mut s, first.1);
            assert_eq!(
                corners.iter().map(|p| p[0]).min(),
                Some(if dx.is_some() { 13000 } else { 79400 })
            );
        }
    }
}

#[test]
fn a_rafter_cut_in_two_still_carries_the_upper_batten() {
    for dx in [0, 250] {
        let mut s = short_roof(4000);
        let r = south(&s, "Sparren")[2].1;
        let upper = cut_at(&mut s, r, 1200.);
        if dx != 0 {
            run(
                &mut s,
                "modify.move",
                json!({"elements":[upper],"by":[dx,0,0]}),
            );
        }
        lay(&mut s);
        let rows = south(&s, "Konterlattung");
        if dx == 0 {
            assert_eq!((rows.len(), rows[2].2), (6, 2250));
        } else {
            assert_eq!((rows.len(), rows[2].0, rows[3].0), (7, 1608, 1858));
            // 1200 from the bottom of the blank is 1050 from the plumb
            // cut at the top. Each piece bridges 1 mm at the cut.
            assert_eq!((rows[2].2, rows[3].2), (1051, 1201));
        }
    }
}

#[test]
fn the_standing_rafters_determine_the_sheet_joints_after_opening() {
    let mut s = short_roof(9000);
    let rows = south(&s, "Sparren");
    run(
        &mut s,
        "edit.delete",
        json!({"elements":[rows[5].1,rows[6].1]}),
    );
    run(
        &mut s,
        "roof.layers",
        json!({"above":"boards 24; counterbattens 30; battens 30","below":"battens 30; panel 12.5","counter_width":60}),
    );
    let before = sums(&run(&mut s, "list.roof", json!({})).value);
    // Both sides 9000 x 2250, with two missing supports under the joints.
    assert_eq!(before[0].1, [40.5, 0., 82.]);
    reopen(&mut s);
    assert_eq!(sums(&run(&mut s, "list.roof", json!({})).value), before);
}

#[test]
fn split_battens_keep_their_metres_through_an_edit_and_a_file() {
    for (edit, total, count) in [
        ("delete", 23.75, 11.),
        // Eleven whole rows plus 1250, or 1150 when both feet go in one operation.
        ("head", 26., 12.),
        ("both feet", 25.90, 12.),
        ("double", 28.25, 14.),
        ("whole double", 29.25, 14.),
        ("pitch", 20.121, 12.),
        ("wider", 27., 13.),
        ("higher", 27., 13.),
        ("longer", 27.1, 13.),
        ("aside", 27., 13.),
        ("aside 500", 27., 13.),
        ("away", 25.75, 12.),
        ("renamed and raised", 25.75, 12.),
    ] {
        let mut s = short_roof(4000);
        let rafters = south(&s, "Sparren");
        if edit == "delete" {
            run(&mut s, "edit.delete", json!({"elements":[rafters[1].1]}));
        }
        lay(&mut s);
        let first = south(&s, "Konterlattung")[2].1;
        let cut = if edit == "both feet" { 1100. } else { 1000. };
        let tail = cut_at(&mut s, first, cut);
        let ids = ids(&called(&s, "Konterlattung"));
        match edit {
            "delete" | "head" => {
                run(&mut s, "edit.delete", json!({"elements":[first]}));
            }
            "both feet" => {
                let rafter = rafters[2].1;
                cut_at(&mut s, rafter, 1200.);
                run(&mut s, "edit.delete", json!({"elements":[first,rafter]}));
            }
            "double" => {
                run(
                    &mut s,
                    "modify.copy",
                    json!({"elements":[tail],"by":[60,0,0]}),
                );
            }
            "whole double" => {
                // One more whole row, 2250 long, beside an uncut batten.
                let row = south(&s, "Konterlattung")[1].1;
                run(
                    &mut s,
                    "modify.copy",
                    json!({"elements":[row],"by":[60,0,0]}),
                );
            }
            "pitch" => {
                // Six 1000 heads plus six times 1800/cos(0.7). The six loose ends
                // still slope at 3:4, so the list must warn about them.
                for (_, id, length) in south(&s, "Konterlattung") {
                    if length == 2250 {
                        cut_at(&mut s, id, 1000.);
                    }
                }
                run(
                    &mut s,
                    "edit.attributes",
                    json!({"elements":[tail],"group":"Delivery B"}),
                );
                run(
                    &mut s,
                    "roof.edit",
                    json!({"roof":1,"name":"Main","pitch":0.7}),
                );
            }
            "wider" => {
                run(&mut s, "modify.section", json!({"elements":ids,"width":80}));
            }
            "higher" => {
                run(
                    &mut s,
                    "modify.section",
                    json!({"elements":ids,"height":40}),
                );
            }
            "longer" => {
                run(
                    &mut s,
                    "modify.length",
                    json!({"elements":[first],"end":"end","by":100}),
                );
            }
            "away" => {
                run(
                    &mut s,
                    "modify.move",
                    json!({"elements":[tail],"by":[10000,0,0]}),
                );
            }
            "renamed and raised" => {
                let resized = json!({"elements":ids,"width":80,"height":40});
                run(&mut s, "modify.section", resized);
                run(
                    &mut s,
                    "edit.attributes",
                    json!({"elements":ids,"name":"Latte 80"}),
                );
                run(
                    &mut s,
                    "modify.move",
                    json!({"elements":[tail],"by":[0,0,100]}),
                );
            }
            _ => {
                let by = if edit == "aside 500" { 500 } else { 250 };
                run(
                    &mut s,
                    "modify.move",
                    json!({"elements":[rafters[2].1],"by":[by,0,0]}),
                );
                let out = lay(&mut s);
                assert!(
                    out.notes
                        .iter()
                        .any(|n| n.en.contains(&format!("#{tail} ")))
                );
            }
        }
        // 12 x 2250, less 1250 when moved away, or 10 x 2250 + the tail after deletion.
        for open in [false, true] {
            if open {
                reopen(&mut s);
                if edit == "both feet" {
                    let all: Vec<_> = s.elements().iter().map(|e| e.id).collect();
                    run(
                        &mut s,
                        "modify.rotate",
                        json!({"elements":all,"centre":[0,0,0],"about":"z","angle":23_f64.to_radians()}),
                    );
                }
            }
            let list = run(&mut s, "list.roof", json!({}));
            if edit == "pitch" {
                assert!(list.notes.iter().any(|n| n.en.contains("7.500 m")));
            }
            if matches!(edit, "away" | "pitch" | "renamed and raised") {
                assert!(
                    list.notes
                        .iter()
                        .any(|n| n.en.contains(&format!("#{tail} ")))
                );
            }
            let now = sums(&list.value);
            assert_eq!(&now[0].1[1..], &[total, count], "{edit} open={open}");
        }
    }
}

/// Tile battens 4000 long on two slopes, all sawn in the middle.
/// 3:4: 1500/0.8 = 1875, less 350 and 40 in gaps of at most 345 gives 6 rows, so 12 x 4 = 48 m.
/// 4:3: 1500/0.6 = 2500, less 50 and 40 gives 8 rows, so 16 x 4 = 64 m. The middle of the first course, 25 up the
/// slope and 20 above it, is at 25 x 0.6 - 20 x 0.8 = -1 in plan, outside the eaves.
#[test]
fn a_saw_cut_ties_the_pieces_of_a_tile_batten() {
    let steep = json!({"above":"battens 40","batten_width":50,"first_batten":50,"gauge":345});
    let flat = json!({"above":"battens 30","batten_width":50,"gauge":345});
    for (rise, layers, edit, total, count) in [
        (0.75, &flat, "all", 48., 24.),
        (0.75, &flat, "tails", 48., 24.),
        // Another section and nothing in common any more: left out, but named.
        (0.75, &flat, "strange tails", 24., 12.),
        (4. / 3., &steep, "group", 64., 32.),
        // Without a joint only the course itself is left to go by.
        (4. / 3., &steep, "heads gone", 32., 16.),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let outline = [[0, 0, 0], [4000, 0, 0], [4000, 3000, 0], [0, 3000, 0]];
        let roof = json!({"outline":outline,"height":2700,"pitch":f64::atan(rise),
            "overhang":0,"verge":0,"spacing":800});
        run(&mut s, "roof.create", roof);
        run(&mut s, "roof.layers", layers.clone());
        let rows = ids(&called(&s, "Dachlattung"));
        let wider = |s: &mut Session, parts: &BTreeSet<u64>, width: i32| {
            let section = json!({"elements":parts,"width":width,"keep":"left"});
            run(s, "modify.section", section);
            let name = json!({"elements":parts,"name":"Tile batten wide"});
            run(s, "edit.attributes", name);
        };
        let regroup = |s: &mut Session, parts: &BTreeSet<u64>| {
            let group = json!({"elements":parts,"group":"Delivery B"});
            run(s, "edit.attributes", group);
        };
        if edit == "all" {
            wider(&mut s, &rows, 60);
            regroup(&mut s, &rows);
        }
        if edit == "group" {
            regroup(&mut s, &rows);
        }
        let before = ids(&drawn(&s));
        let cut = json!({"elements":rows,"point":[2000,0,0],"normal":[1,0,0],"gap":0});
        run(&mut s, "modify.split", cut);
        let tails: BTreeSet<_> = ids(&drawn(&s)).difference(&before).copied().collect();
        if edit.ends_with("tails") {
            wider(&mut s, &tails, 200);
        }
        if edit == "strange tails" {
            regroup(&mut s, &tails);
        }
        if edit == "heads gone" {
            run(&mut s, "edit.delete", json!({"elements":rows}));
        }
        reopen(&mut s);
        // As drawn, at 23 and at 90 degrees.
        for turn in [0_f64, 23., 67.] {
            let all = ids(&drawn(&s));
            let turned =
                json!({"elements":all,"centre":[0,0,0],"about":"z","angle":turn.to_radians()});
            if turn > 0. {
                run(&mut s, "modify.rotate", turned);
            }
            let list = run(&mut s, "list.roof", json!({}));
            let now = sums(&list.value);
            assert_eq!(&now[0].1[1..], &[total, count], "{edit}, by {turn}");
            let told = list.notes.iter().any(|n| n.en.contains("24.000 m"));
            assert_eq!(told, edit == "strange tails");
        }
    }
}

#[test]
fn a_split_counter_batten_belongs_to_the_roof_at_the_saw_cut() {
    // Six per slope, sqrt(1800² + 1350²) = 2250. Eleven whole and either
    // 1000 + 1250 or 700 + 700 + 850 = 27 m.
    // Even a copy within the reach of a displaced rafter has its own continuation.
    for (offset, pieces) in [
        (0, 13),
        (250, 13),
        (10000, 13),
        (0, 14),
        (250, 14),
        (10000, 14),
    ] {
        let mut s = short_roof(4000);
        lay(&mut s);
        let first = south(&s, "Konterlattung")[2].1;
        let tail = if pieces == 14 {
            let middle = cut_at(&mut s, first, 700.);
            cut_at(&mut s, middle, 700.)
        } else {
            cut_at(&mut s, first, 1000.)
        };
        let dir = tempfile::tempdir().unwrap();
        let check = |s: &mut Session, roof: u32, step: &str| {
            let path = dir.path().join(format!("{step}-{roof}.csv"));
            let args = json!({"roof":roof, "path":path, "language":"en"});
            let now = sums(&run(s, "list.roof", args).value);
            assert_eq!(
                &now[0].1[1..],
                &[27., f64::from(pieces)],
                "{offset} {step} roof {roof}"
            );
            let csv = std::fs::read_to_string(path).unwrap();
            assert!(
                csv.contains(&format!(
                    "Roof {roof},Konterlattung 30,On the rafters,{pieces},27.00,"
                )),
                "{csv}"
            );
        };
        if offset == 0 {
            check(&mut s, 1, "split");
            run(
                &mut s,
                "edit.attributes",
                json!({"elements":[tail],"group":"Delivery B"}),
            );
            check(&mut s, 1, "delivery");
            run(&mut s, "edit.undo", json!({}));
            check(&mut s, 1, "undo");
            run(&mut s, "edit.redo", json!({}));
            check(&mut s, 1, "redo");
        } else {
            run(&mut s, "edit.select", json!({"mode":"all"}));
            run(&mut s, "modify.copy", json!({"by":[offset,0,0]}));
            check(&mut s, 1, "copy");
            check(&mut s, 2, "copy");
        }
        reopen(&mut s);
        check(&mut s, 1, "opened");
        if offset != 0 {
            check(&mut s, 2, "opened");
        }
    }
}

#[test]
fn a_foreign_board_or_the_next_roofs_battens_are_not_in_the_order() {
    let mut s = short_roof(4000);
    let layers = json!({"above":"counterbattens 30; battens 30","counter_width":60});
    run(&mut s, "roof.layers", layers);
    let alone = sums(&run(&mut s, "list.roof", json!({})).value);
    let first = south(&s, "Konterlattung")[0].1;
    let all = ids(&drawn(&s));
    let copy = run(
        &mut s,
        "modify.copy",
        json!({"elements":all,"by":[4000,0,0]}),
    );
    let neighbour = copy.value["elements"][0].clone();
    run(
        &mut s,
        "construction.dissolve",
        json!({"elements":[neighbour]}),
    );
    let copy = run(
        &mut s,
        "modify.copy",
        json!({"elements":[first],"by":[100,0,0]}),
    );
    let board = copy.value["elements"].clone();
    run(
        &mut s,
        "modify.section",
        json!({"elements":board,"width":100}),
    );
    run(
        &mut s,
        "edit.attributes",
        json!({"elements":board,"name":"Filler","group":"Other"}),
    );
    // Both verge rows of the neighbour are within one bay of our own.
    // All that belongs here is six rows of 2250 on each slope. Its tile battens go on where ours end, but no saw
    // parted them.
    let list = run(&mut s, "list.roof", json!({"roof":1}));
    let now = sums(&list.value);
    assert_eq!(&now[0].1[1..], &[27., 12.]);
    assert_eq!(now, alone);
    assert!(!list.notes.iter().any(|n| n.en.contains("Filler")));
}

#[test]
fn another_timber_at_the_end_of_a_batten_is_not_a_continuation() {
    for height in [100, 30] {
        let mut s = short_roof(4000);
        lay(&mut s);
        let first = south(&s, "Konterlattung")[2].1;
        run(
            &mut s,
            "modify.length",
            json!({"elements":[first],"end":"end","by":-500}),
        );
        // The remaining 1750 run 1400 and rise 1050. A 300 long filler starts
        // at this corner, but the order is still 12 x 2250 less 500. Of the
        // same height as the batten it could be a piece of it, so it is named.
        let beam = json!({"start":[1638,1100,4025],"end":[1638,1340,4205],
            "width":100, "height":height, "name":"Füllholz"});
        let filler = run(&mut s, "beam.create", beam).value["element"].clone();
        let list = run(&mut s, "list.roof", json!({}));
        assert_eq!(&sums(&list.value)[0].1[1..], &[26.5, 12.], "{height}");
        let told = list
            .notes
            .iter()
            .any(|n| n.en.contains(&format!("#{filler} ")));
        assert_eq!(told, height == 30);
    }
}

#[test]
fn a_delivery_group_does_not_change_the_saw_gap_or_bevel() {
    // At a plumb cut the two blanks overlap by 30 x 3/4 = 22.5 mm.
    // A square saw gap of 4 instead takes 4 out of the 27000.
    for (normal, gap, metres) in [([0., 1., 0.], 0, 27.0225), ([0., 0.8, 0.6], 4, 26.996)] {
        let mut s = short_roof(4000);
        lay(&mut s);
        let first = south(&s, "Konterlattung")[2].1;
        let cut = json!({"elements":[first],"point":[1638,500,3575],"normal":normal,"gap":gap});
        let tail = run(&mut s, "modify.split", cut).value["pieces"][0][1].clone();
        run(
            &mut s,
            "edit.attributes",
            json!({"elements":[tail],"group":"Delivery B"}),
        );
        let list = run(&mut s, "list.roof", json!({}));
        let row = &list.value["layers"][0];
        assert_eq!(row["parts"], 13);
        assert!(
            (row["length_m"].as_f64().unwrap() - metres).abs() < 0.00001,
            "{row}"
        );
    }
}

#[test]
fn the_finished_counter_battens_lie_on_the_rafters_that_remain() {
    // At 40 + 2 * 784 = 1608, the 80 wide rafter spans 1568..1648. Move
    // it by 250: 1818..1898, so the 60 wide batten must span 1828..1888.
    // The top normal of the south slope is (0, -0.6, 0.8). Along the
    // ridge even 250 leaves contact; 0.05 down the normal leaves daylight.
    let moved = json!({"by": [250,0,0]});
    let down = json!({"by": [250,0.03,-0.04]});
    let skew = json!({"centre": [1608,0,3000], "axis": [0,0,1], "angle": 0.01});
    for (command, mut args, pair, shifted, lost) in [
        ("modify.move", moved.clone(), true, 2, 0),
        ("modify.move", moved, false, 1, 0),
        ("modify.move", down, false, 0, 1),
        // In whole millimetres up the fall, 2249 still leaves one on the
        // roof; at 2250 the plumb-cut eaves meet the ridge. The 150 extra of
        // the square blank overlap the roof, the finished face does not.
        (
            "modify.move",
            json!({"by": [250, 1799.2, 1349.4]}),
            false,
            1,
            0,
        ),
        ("modify.move", json!({"by": [250, 1800, 1350]}), false, 0, 1),
        ("modify.rotate", skew, false, 0, 1),
        ("edit.delete", json!({}), false, 0, 1),
    ] {
        let mut s = short_roof(4000);
        let mut rafters: Vec<_> = called(&s, "Sparren")
            .into_iter()
            .filter(|part| {
                let at = s.place(part.id).unwrap();
                (at.low[0] - 1568.0).abs() < 0.01 && (pair || at.axis[1] > 0.0)
            })
            .map(|part| part.id)
            .collect();
        rafters.sort_unstable();
        assert_eq!(rafters.len(), if pair { 2 } else { 1 });
        let eaves = match args["by"][1].as_f64() {
            Some(1799.2) => Some(149920),
            Some(1800.0) => Some(150000),
            _ => None,
        };
        args["elements"] = json!(rafters);
        run(&mut s, command, args);
        let outcome = run(
            &mut s,
            "roof.layers",
            json!({"above": "counterbattens 30", "counter_width": 60}),
        );
        let battens = called(&s, "Konterlattung");
        assert_eq!(battens.len(), 12 - lost, "{command}");
        let missing: Vec<_> = outcome
            .notes
            .iter()
            .filter(|n| n.en.contains("without a counter batten"))
            .collect();
        assert_eq!(missing.len(), lost, "{command}");
        if lost > 0 {
            assert!(missing[0].en.contains("1 (side 1)") && missing[0].de.contains("1 (Seite 1)"));
        }
        // Measure the faces on the finished bodies. In hundredths of a mm,
        // 8z - 6y at the eaves is 8 * 297500 + 6 * 30000 = 2560000.
        let up = |p: &[i64; 3]| 8 * p[2] - 6 * p[1];
        let mut spans = Vec::new();
        for b in &battens {
            let (_, corners) = wood(&mut s, b.id);
            let xs: BTreeSet<_> = corners.iter().map(|p| p[0]).collect();
            if xs.contains(&182800) && s.place(b.id).unwrap().axis[1] > 0.0 {
                assert_eq!(corners.iter().map(up).min(), Some(2560000));
                if eaves.is_some() {
                    let bottom = corners.iter().filter(|p| up(p) == 2560000);
                    assert_eq!(bottom.map(|p| p[1]).max(), Some(150000));
                }
            }
            spans.push(xs);
        }
        let count = |edges| {
            spans
                .iter()
                .filter(|xs| **xs == BTreeSet::from(edges))
                .count()
        };
        assert_eq!(count([182800, 188800]), shifted);
        assert_eq!(count([157800, 163800]), usize::from(!pair));
        if command == "modify.move" {
            let (_, corners) = wood(&mut s, rafters[0]);
            assert_eq!(
                corners.iter().map(up).max(),
                Some(if lost == 0 || eaves.is_some() {
                    2560000
                } else {
                    2559950
                })
            );
            if let Some(y) = eaves {
                let top = corners.iter().filter(|p| up(p) == 2560000);
                assert_eq!(top.map(|p| p[1]).min(), Some(y));
            }
            assert_eq!(
                corners.iter().map(|p| p[0]).collect::<BTreeSet<_>>(),
                BTreeSet::from([181800, 189800])
            );
        }
        if pair {
            reopen(&mut s);
            // The first move was not an edit of the batten. A second move
            // of the rafters followed by a fresh layout must take it along.
            run(
                &mut s,
                "modify.move",
                json!({"elements":rafters,"by":[80,0,0]}),
            );
            let again = lay(&mut s);
            assert!(!again.notes.iter().any(|n| n.en.contains("another version")));
            let now = called(&s, "Konterlattung");
            assert_eq!(ids(&now), ids(&battens));
            assert_eq!(
                now.iter()
                    .filter(|b| (s.place(b.id).unwrap().low[0] - 1908.0).abs() < 0.01)
                    .count(),
                2
            );
        }
    }
}

#[test]
fn the_roof_list_adds_the_finished_pieces_of_each_course() {
    let mut s = short_roof(4000);
    run(
        &mut s,
        "roof.layers",
        json!({"above": "counterbattens 30; battens 30", "counter_width": 60}),
    );
    let all: Vec<_> = ids(&called(&s, "Konterlattung")).into_iter().collect();
    let first = all[0];
    let place = s.place(first).unwrap();
    let along = |mm: f64| [0, 1, 2].map(|i| place.start[i] + place.axis[i] * mm);
    let list = |s: &mut Session| sums(&run(s, "list.roof", json!({})).value);
    let across = list(&mut s)[1].clone();
    // Twelve times 2350. A square cut, unlike a change of length, leaves the blank untouched.
    // Split another 4 mm out of this one at 1000: 998 + 1198. Only the first keeps the key.
    for (command, args, metres, pieces) in [
        (
            "modify.length",
            json!({"elements": all, "end": "start", "by": 100}),
            28.2,
            12.0,
        ),
        (
            "modify.length",
            json!({"elements": [first], "end": "start", "by": -100}),
            28.1,
            12.0,
        ),
        (
            "joint.plane_cut",
            json!({"elements":[first], "point":along(2200.0), "normal":place.axis, "keep":place.start}),
            28.05,
            12.0,
        ),
        (
            "modify.split",
            json!({"elements":[first], "point":along(1000.0), "normal":place.axis, "gap":4}),
            28.046,
            13.0,
        ),
        ("edit.delete", json!({"elements":[first]}), 27.048, 12.0),
    ] {
        run(&mut s, command, args);
        let now = list(&mut s);
        assert_eq!(&now[0].1[1..], &[metres, pieces], "{command}");
        assert_eq!(now[1], across, "{command}");
    }
}

/// The layers of a tiled roof. The membrane reaches 24 · 0.75 = 18 further up than the rafters. Counter battens lie 25 above the rafters and are 25 · 0.75 = 18.75 longer than
/// they, battens lie 55 above: 4375 + 41.25 - 350 - 40 = 4026.25 in twelve gaps of 335.52. In every row three
/// boards or battens meet on rafters; 4375 are 27 boards of 160 and one of 55.
#[test]
fn one_word_covers_a_roof() {
    let (mut s, _) = Fake::session();
    let error = run_err(&mut s, "roof.layers", json!({}));
    assert!(error.to_string().contains("no roof yet"), "{error}");
    gable(&mut s);
    let bare = state(&mut s);

    let outcome = run(&mut s, "roof.layers", json!({}));
    assert_eq!(
        said(&outcome),
        ["Lattung auf Seite 1, Seite 3: 13 Reihen, Lattmaß 335,5 mm"]
    );
    let tiles = [
        layer("Schalung", [94.5, 0.0, 168.0]),
        layer("Folie", [94.889, 0.0, 0.0]),
        layer("Konterlattung", [94.905, 131.813, 30.0]),
        layer("Dachlattung", [95.391, 280.8, 78.0]),
    ];
    assert_eq!(sums(&outcome.value), tiles);
    let board = called(&s, "Schalung")[0].clone();
    assert_eq!(
        (
            board.group.as_str(),
            board.subgroup.as_str(),
            board.material.as_str()
        ),
        ("Dach 1", "Schalung", "C24")
    );
    assert_eq!(
        roofs(&s)[0].params["layers_above"],
        "schalung 24 C24; folie 1 Unterdeckbahn; konterlattung 30 C24; lattung 30 C24"
    );

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("roof.csv");
    run(&mut s, "list.roof", json!({"path": path, "language": "de"}));
    let text = std::fs::read_to_string(path).unwrap();
    let rows: Vec<&str> = text.lines().filter(|row| row.contains("Auf den")).collect();
    assert_eq!(
        rows,
        [
            "Dach 1;Schalung 24;Auf den Sparren;168;;94,50;",
            "Dach 1;Folie 1;Auf den Sparren;;;94,89;",
            "Dach 1;Konterlattung 30;Auf den Sparren;30;131,81;94,91;",
            "Dach 1;Dachlattung 30;Auf den Sparren;78;280,80;95,39;",
        ]
    );

    // The list counts what is there: without the boards their row says so, and the foil has no parts to miss.
    let boards = called(&s, "Schalung")
        .iter()
        .map(|e| e.id)
        .collect::<Vec<_>>();
    run(&mut s, "edit.delete", json!({"elements": boards}));
    let fewer = dir.path().join("fewer.csv");
    run(
        &mut s,
        "list.roof",
        json!({"path": fewer, "language": "de"}),
    );
    let text = std::fs::read_to_string(fewer).unwrap();
    assert!(
        text.contains("Dach 1;Schalung 24;Auf den Sparren;;;0,00;"),
        "{text}"
    );
    assert!(text.contains(rows[1]) && text.contains(rows[3]), "{text}");
    run(&mut s, "edit.undo", json!({}));

    // For other programs the roof is one thing with all its parts.
    let path = dir.path().join("roof.ifc");
    run(&mut s, "file.export_ifc", json!({"path": path}));
    let (mut other, _) = Fake::session();
    run(&mut other, "file.import_ifc", json!({"path": path}));
    let whole = other
        .assemblies()
        .into_iter()
        .find(|one| one.name == "Dach 1");
    assert_eq!(whole.unwrap().elements.len(), roofs(&s)[0].elements.len());

    let error = run_err(&mut s, "roof.layers", json!({}));
    assert!(error.to_string().contains("at least one"), "{error}");
    run(&mut s, "roof.layers", json!({"build_up": "none"}));
    assert_eq!(state(&mut s), bare);
    run(&mut s, "roof.frame", json!({"timbers": false}));
    let error = run_err(&mut s, "roof.layers", json!({}));
    assert!(error.to_string().contains("no timbers"), "{error}");
}

/// 4375 up the slope, less 50 at the eaves and 40 at the ridge, leaves
/// 4285 for 13 gaps of at most 330. One note covers both sides.
#[test]
fn a_first_batten_flush_with_the_eaves_says_when_it_moved() {
    let (mut s, _) = Fake::session();
    gable(&mut s);
    for first in [34.7, 50.0] {
        let layers = json!({"above": "lattung 30", "batten_width": 50,
            "first_batten": first, "gauge": 330});
        let out = run(&mut s, "roof.layers", layers);
        let gauge = out.value["battens"][0]["gauge"].as_f64().unwrap();
        assert!((gauge - 4285.0 / 13.0).abs() < 1e-6, "{gauge}");
        let notices = out.notes.iter().filter(|note| {
            note.en.contains("50 mm instead of 34.7 mm") && note.de.contains("50 mm statt 34,7 mm")
        });
        assert_eq!(
            notices.count(),
            usize::from(first < 50.0),
            "{:?}",
            out.notes
        );
    }
}

/// What was changed by hand, and the numbers of all that is still there, outlive a change of the layers.
#[test]
fn layers_keep_their_parts_when_they_change() {
    let (mut s, _) = Fake::session();
    gable(&mut s);
    run(&mut s, "roof.layers", json!({}));
    let battens = called(&s, "Dachlattung");
    let (gone, marked) = (battens[4].id, battens[7].id);
    run(&mut s, "edit.delete", json!({"elements": [gone]}));
    let mark = json!({"elements": [marked], "comment": "hier"});
    run(&mut s, "edit.attributes", mark);
    let before = state(&mut s);
    let kept = ids(&called(&s, "Dachlattung"));

    // A finer gauge: 4026.25 in fourteen gaps, so two more rows of three on each side.
    run(&mut s, "roof.layers", json!({"gauge": 300}));
    let finer = called(&s, "Dachlattung");
    assert_eq!(finer.len(), 90 - 1);
    assert!(ids(&finer).is_superset(&kept));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(state(&mut s), before);

    // Sheets instead of the boards, without a membrane: the battens are now the third layer, and still the same.
    let sheets = json!({"above": "platte 22; konterlattung 30; lattung 30"});
    run(&mut s, "roof.layers", sheets);
    assert_eq!(called(&s, "Schalung"), []);
    let battens = called(&s, "Dachlattung");
    assert_eq!(ids(&battens), kept);
    let comment = |b: &&ElementView| b.id == marked && b.comment == "hier";
    assert!(battens.iter().any(|b| comment(&b)));
    // Sheets go between the rafters and the battens of the lining: those stay the same too.
    let lining = |s: &mut Session, below: &str| {
        run(s, "roof.layers", json!({"below": below}));
        let own = called(s, "Lattung");
        assert!(own.len() > 10);
        ids(&own)
    };
    let lined = lining(&mut s, "lattung 30; platte 12.5");
    assert_eq!(lining(&mut s, "platte 15; lattung 30; platte 12.5"), lined);
    // Steeper, the same again.
    run(&mut s, "roof.edit", json!({"pitch": 0.7}));
    assert!(ids(&called(&s, "Dachlattung")).is_superset(&kept));
    assert_eq!(s.elements().iter().filter(|e| e.id == gone).count(), 0);
}

/// The lining lies between 31 and 43.5 below the rafters, from the wall at 175 to the ridge purlin at 2930: at
/// both heights there is room for (2755 - 12.5 · 0.6) / 0.8 = 3434.375. Along the house it is 9650 long.
#[test]
fn a_lining_ends_at_the_walls_below() {
    let (mut s, _) = Fake::session();
    gable(&mut s);
    let lining = |answer: &Value| {
        let sums = sums(answer);
        let (_, [area, ..]) = sums
            .iter()
            .find(|(name, _)| name == "Innenbekleidung")
            .unwrap();
        *area
    };
    let answer = |s: &mut Session, roof: u32| {
        let same = json!({"roof": roof, "row_offset": 625});
        run(s, "roof.layers", same).value
    };
    let first = run(&mut s, "roof.layers", json!({"build_up": "insulated"})).value;
    assert_eq!(lining(&first), 66.283);
    let between = roofs(&s)[0].params["layers_between"].clone();
    assert_eq!(between, "dämmung 200 Mineralwolle");
    let whole = |length: f64| (length * 2.0 * 3.434_375 * 1000.0).round() / 1000.0;
    assert_eq!(whole(9.65), 66.283);

    // An inner wall 125 thick is in the way only once it goes up to the roof.
    let inner = json!({"start": [4000, 175, 0], "end": [4000, 5825, 0], "build_up": "inner"});
    let inner = made(&run(&mut s, "wall.create", inner), "wall");
    assert_eq!(lining(&answer(&mut s, 1)), 66.283);
    run(&mut s, "wall.edit", json!({"wall": inner, "top": "roof"}));
    let parted = whole(9.65 - 0.125);
    assert_eq!(lining(&answer(&mut s, 1)), parted);

    // A copy without walls stays as it is, wherever it goes.
    let roof = roofs(&s)[0].elements.clone();
    let away = json!({"elements": roof, "by": [30_000, 0, 0]});
    run(&mut s, "modify.copy", away);
    assert_eq!(lining(&answer(&mut s, 2)), parted);
    // Nor does it matter whether it has a plate.
    run(&mut s, "roof.frame", json!({"roof": 2, "plate": false}));
    assert_eq!(lining(&answer(&mut s, 2)), parted);
    let wall = json!({"wall": inner});
    run(&mut s, "wall.delete", wall);
    assert_eq!(lining(&answer(&mut s, 1)), 66.283);

    // Without walls it ends at the inner edge of the plates, 120 wide: 2760 of 3000 long, and from 120 to the
    // purlin at 1430 there is room for (1310 - 12.5 · 0.6) / 0.8 = 1628.125. Where the roof ends at another one
    // there is no plate, so it is 2880 long. The valley boards begin at the wall there and take nothing.
    for [x0, y0, x1, y1] in [[0, 20_000, 8000, 26_000], [2500, 17_000, 5500, 20_000]] {
        let outline = [[x0, y0, 0], [x1, y0, 0], [x1, y1, 0], [x0, y1, 0]];
        let roof = json!({"outline": outline, "height": 2620, "pitch": 0.75_f64.atan()});
        run(&mut s, "roof.create", roof);
    }
    let small = |length: f64| (length * 2.0 * 1.628_125 * 1000.0).round() / 1000.0;
    let own = json!({"roof": 4, "below": "platte 12.5"});
    let alone = lining(&run(&mut s, "roof.layers", own).value);
    assert_eq!(alone, small(2.76));
    run(&mut s, "roof.join", json!({"roof": 4, "main": 3}));
    assert_eq!(lining(&answer(&mut s, 4)), small(2.88));
    run(&mut s, "roof.join", json!({"roof": 4, "remove": true}));
    assert_eq!(lining(&answer(&mut s, 4)), alone);
}

shares! { layers_fit_on_all_kinds_of_roofs: layers_fit_1 layers_fit_2 }

fn layers_fit_on_all_kinds_of_roofs(share: Share) {
    let pitch = 0.75_f64.atan();
    let cases = [
        (
            "gable",
            &RECTANGLE[..],
            json!({"pitch": pitch}),
            vec![
                (
                    "wall.create",
                    json!({"start": [4171.8, 175, 0], "end": [4171.8, 5825, 0], "build_up": "inner"}),
                ),
                ("wall.edit", json!({"wall": 5, "top": "roof"})),
                (
                    "roof.frame",
                    json!({"middle_purlins": "50%", "collar_ties": true, "collar_height": 4200}),
                ),
                (
                    "roof.opening",
                    json!({"side": 1, "position": 6000, "up": 1500}),
                ),
                (
                    "roof.opening",
                    json!({"kind": "chimney", "side": 3, "position": 7000, "up": 3200}),
                ),
            ],
        ),
        (
            "shed",
            &RECTANGLE[..],
            json!({"shape": "shed", "pitch": 0.3}),
            vec![],
        ),
        (
            "mansard",
            &RECTANGLE[..],
            json!({"pitch": 1.2}),
            vec![(
                "roof.edit",
                json!({"break_height": 2000, "break_pitch": 0.5}),
            )],
        ),
        (
            "unequal",
            &ANGLE[..],
            json!({"shape": "hip", "pitch": 0.6}),
            vec![("roof.edit", json!({"side": 1, "pitch": 0.8}))],
        ),
    ];
    let kinds = ["own", "own", "shared", "between"];
    for ((name, outline, roof, then), rafters) in share.of(cases.into_iter().zip(kinds)) {
        let mut s = Session::new(Arc::new(KernelGeometry));
        house(&mut s, outline, &roof);
        for (command, params) in then {
            run(&mut s, command, params);
        }
        let outcome = run(&mut s, "roof.layers", json!({"build_up": "insulated"}));
        fits(&mut s, name);
        sheets_are_as_said(&mut s, 1, &outcome.value);
        if name == "shed" {
            plans_show_one_side(&mut s, &outcome.value);
        }
        // In elements nothing is in the way of anything either.
        let done = run(&mut s, "roof.divide", json!({"rafters": rafters}));
        let count = done.value["elements"].as_array().unwrap().len();
        assert!(count > 4, "{name}: {count} elements");
        fits(&mut s, &format!("{name}, {rafters}"));
    }
}

#[track_caller]
fn fits(session: &mut Session, name: &str) {
    session.wait_idle();
    let found = run(session, "model.check", json!({}));
    assert_eq!(found.value["findings"], json!([]), "{name}");
}

/// Sheets of layers are as large as said, on the real kernel too.
#[track_caller]
fn sheets_are_as_said(session: &mut Session, roof: u32, answer: &Value) {
    for (part, thickness) in [("Schalung", 24.0), ("Innenbekleidung", 12.5)] {
        let sums = sums(answer);
        let (_, [area, ..]) = sums.iter().find(|(name, _)| name == part).unwrap();
        let made = body_area(session, roof, (part, thickness));
        assert!((made - area).abs() < 0.02, "{roof}: {part} {made} {area}");
    }
}

/// Square metres of the sheets of a layer, from the bodies in the model.
fn body_area(session: &mut Session, roof: u32, (part, thickness): (&str, f64)) -> f64 {
    session.wait_idle();
    let (scene, group) = (session.scene(), format!("Dach {roof}"));
    let mut own = called(session, part);
    own.retain(|sheet| sheet.group == group);
    let own = ids(&own);
    let items = scene.items.iter().filter(|i| own.contains(&i.id));
    let volume: f64 = items.map(|i| i.mesh.enclosed_volume()).sum();
    volume / thickness / 1.0e6
}

/// A house with a dormer and a wing on walls of its own. Each roof gets its layers, and nothing is in the way of
/// anything. The battens of the dormer are the same ones after another build-up, and stay with it.
#[test]
fn layers_end_at_dormers_and_at_other_roofs() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    gable(&mut s);
    let dormer = json!({"at": [2500, 500, 0], "width": 1800, "height": 900});
    run(&mut s, "roof.dormer", dormer);
    let corners = [
        [5675, 0, 0],
        [5675, -3825, 0],
        [8325, -3825, 0],
        [8325, 0, 0],
    ];
    for ends in corners.windows(2) {
        let wall = json!({"start": ends[0], "end": ends[1]});
        run(&mut s, "wall.create", wall);
    }
    let wing = [[5500, -4000], [8500, -4000], [8500, 0], [5500, 0]].map(|[x, y]| [x, y, 0]);
    let wing = json!({"outline": wing, "height": 2620, "pitch": 0.75_f64.atan()});
    run(&mut s, "roof.create", wing);
    run(&mut s, "roof.join", json!({}));
    fits(&mut s, "bare");

    let layers = |s: &mut Session, roof: u32, more: Value| {
        let mut params = json!({"roof": roof});
        let own = params.as_object_mut().unwrap();
        own.extend(more.as_object().unwrap().clone());
        run(s, "roof.layers", params)
    };
    let outcomes = [1, 2].map(|roof| layers(&mut s, roof, json!({"build_up": "insulated"})));
    fits(&mut s, "both");
    for (roof, outcome) in (1..).zip(&outcomes) {
        sheets_are_as_said(&mut s, roof, &outcome.value);
    }
    // 15 degrees are the first step of the gauge, at most 320.
    let gauges = outcomes[0].value["battens"].as_array().unwrap();
    let small = gauges.iter().find(|row| row["dormer"] == 1).unwrap();
    assert!(small["gauge"].as_f64().unwrap() <= 320.0, "{small}");
    let small = said(&outcomes[0]).into_iter();
    assert_eq!(
        small.filter(|note| note.contains("auf Gaube 1: ")).count(),
        1
    );

    let battens = ids(&called(&s, "Dachlattung"));
    let sheets = json!({"above": "platte 24; konterlattung 30; lattung 30"});
    layers(&mut s, 1, sheets);
    assert_eq!(ids(&called(&s, "Dachlattung")), battens);
    fits(&mut s, "sheets");
    // So it is in elements, beside the valleys and the dormer too.
    run(&mut s, "roof.divide", json!({"widest": 2000}));
    fits(&mut s, "in elements");
    run(&mut s, "edit.undo", json!({}));
    // Under higher eaves the main roof goes on, up to the rafters of the wing.
    run(&mut s, "roof.edit", json!({"roof": 2, "height": 3620}));
    fits(&mut s, "higher eaves");
    run(&mut s, "edit.undo", json!({}));
    // Without the wing the main roof is whole again; so it is without the dormer. Undone, both holes are back.
    let made = |s: &mut Session| body_area(s, 1, ("Dachplatten", 24.0));
    let with_both = made(&mut s);
    run(&mut s, "roof.join", json!({"remove": true}));
    let with_dormer = made(&mut s);
    assert!(with_both < with_dormer - 5.0, "{with_both} {with_dormer}");
    run(&mut s, "roof.dormer", json!({"dormer": 1, "remove": true}));
    let whole = made(&mut s);
    assert!((whole - 94.5).abs() < 0.02, "{whole}");
    for before in [with_dormer, with_both] {
        run(&mut s, "edit.undo", json!({}));
        let now = made(&mut s);
        assert!((now - before).abs() < 1e-6, "{now} {before}");
    }
}

/// A plan of the inside shows what lies below the rafters, one of the outside what lies on them.
fn plans_show_one_side(session: &mut Session, answer: &Value) {
    let dir = tempfile::tempdir().unwrap();
    let elements = roofs(session)[0].elements.clone();
    for (side, place) in [("inside", "below"), ("outside", "above")] {
        let path = dir.path().join(format!("{side}.svg"));
        let plan = json!({"elements": elements, "path": path, "layers": side});
        let plan = run(session, "sheet.plan", plan).value;
        let layers = answer["layers"].as_array().unwrap().iter();
        let layers = layers.filter(|layer| layer["place"] == place);
        let parts: u64 = layers.map(|layer| layer["parts"].as_u64().unwrap()).sum();
        assert_eq!(plan["plans"][0]["parts"], json!(parts), "{side}");
    }
}

/// Whoever types the example that stands in an empty field gets these layers, in either language.
#[test]
fn the_example_in_the_field_of_layers_can_be_typed() {
    let (mut session, _) = Fake::session();
    gable(&mut session);
    run(&mut session, "floor.create", json!({}));
    let ends = json!({"start": [0, 20_000, 0], "end": [4000, 20_000, 0]});
    let cases = [
        ("wall.create", "layers", ends, 3),
        (
            "detail.save",
            "layers",
            json!({"name": "Eigene", "wall": 1}),
            3,
        ),
        (
            "detail.save",
            "inner_layers",
            json!({"name": "Eigene", "wall": 1}),
            3,
        ),
        ("roof.layers", "above", json!({"roof": 1}), 4),
        ("roof.layers", "between", json!({"roof": 1}), 1),
        ("roof.layers", "below", json!({"roof": 1}), 3),
        ("floor.frame", "above", json!({"floor": 1}), 1),
        ("floor.frame", "below", json!({"floor": 1}), 2),
        ("floor.frame", "between", json!({"floor": 1}), 1),
    ];
    for (command, field, mut given, layers) in cases {
        let label = {
            let spec = session.specs().iter().find(|spec| spec.id == command);
            let param = spec.unwrap().params.iter().find(|p| p.name == field);
            param.unwrap().label
        };
        for (label, or) in [(label.en, ", or "), (label.de, ", oder ")] {
            let (_, example) = label.split_once('(').unwrap();
            let example = example.trim_end_matches(')').split(or).next().unwrap();
            assert_eq!(
                example.split(';').count(),
                layers,
                "{command} {field}: {example}"
            );
            given[field] = json!(example);
            let said = session.execute(command, &given);
            assert!(said.is_ok(), "{command} {field} {example}: {said:?}");
            // The next wall stands at the same place.
            if command == "wall.create" {
                run(&mut session, "edit.undo", json!({}));
            }
        }
    }
}

fn small_roof(above: &str) -> Session {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let roof = json!({"outline": [[0,0,0],[4000,0,0],[4000,3000,0],[0,3000,0]],
        "height": 2700, "pitch": 0.75_f64.atan(), "overhang": 0, "verge": 0});
    run(&mut s, "roof.create", roof);
    run(&mut s, "roof.layers", json!({"above": above}));
    s
}

/// 1500 / 0.8 = 1875, eleven courses of 160 and one of 115 each side. The first
/// board measures 4 x 0.16 m; sawing at 1 m leaves 0.16 and 0.48 m² respectively.
#[test]
fn the_roofer_counts_the_pieces_left_after_sawing() {
    let mut s = small_roof("boards 24");
    let board = called(&s, "Schalung")[0].id;
    let cut = json!({"elements": [board], "point": [1000,0,0], "normal": [1,0,0]});
    let pieces = run(&mut s, "modify.split", cut).value["pieces"][0].clone();
    let dir = tempfile::tempdir().unwrap();
    for (gone, parts, area) in [
        (None, 25., 15.),
        (Some(0_usize), 24., 14.84),
        (Some(1), 24., 14.52),
    ] {
        if let Some(i) = gone {
            run(&mut s, "edit.delete", json!({"elements": [pieces[i]]}));
        }
        let path = dir.path().join(format!("{area}.csv"));
        let answer = run(&mut s, "list.roof", json!({"path": path, "language": "en"})).value;
        assert_eq!(sums(&answer), [layer("Schalung", [area, 0., parts])]);
        let csv = std::fs::read_to_string(path).unwrap();
        assert!(csv.contains(&format!(",{parts},,{area:.2},")), "{csv}");
        if gone.is_some() {
            run(&mut s, "edit.undo", json!({}));
        }
    }
}

/// 4 x 1.875 on either slope. At y = 700 both 1250 wide sheets are
/// sawn through; their blanks overlap by 22 x 0.75 = 16.5 mm. A chimney
/// with 50 clearance all round takes 400 x (400 / 0.8 + 16.5) mm².
#[test]
fn the_roofer_counts_the_covered_area_once_even_at_a_bevel() {
    for (case, expected, parts) in [
        ("upright", 15., 12.),
        ("chimney", 14.7934, 11.),
        ("bevel", 15., 25.),
        ("rename", 15., 25.),
        ("copy", 15., 25.),
        ("off the sheet", 14.52, 24.),
    ] {
        let panels = matches!(case, "upright" | "chimney");
        let mut s = small_roof(if panels { "panel 22 OSB" } else { "boards 24" });
        if case == "chimney" {
            run(
                &mut s,
                "roof.opening",
                json!({"kind":"chimney","side":1,"position":1300,"up":500,"width":300,"length":300}),
            );
        }
        let sheets = called(&s, if panels { "Dachplatten" } else { "Schalung" });
        let mut cut = json!({"elements":[sheets[0].id], "point":[1000,0,0], "normal":[1,0,0]});
        if case == "upright" {
            cut =
                json!({"elements":[sheets[0].id,sheets[1].id], "point":[0,700,0],"normal":[0,1,0]});
        } else if case == "bevel" {
            cut["normal"] = json!([1, 0.5, 0]);
        }
        let loose = run(&mut s, "modify.split", cut).value["pieces"][0][1].clone();
        let mut roof = 1;
        match case {
            "rename" => {
                run(&mut s, "roof.edit", json!({"name":"Anbau"}));
                run(
                    &mut s,
                    "edit.attributes",
                    json!({"elements":[loose],"name":"Rest","material":"C30"}),
                );
            }
            "copy" => {
                let all: Vec<_> = drawn(&s).iter().map(|e| e.id).collect();
                run(
                    &mut s,
                    "modify.copy",
                    json!({"elements":all, "by":[10000,0,0]}),
                );
                roof = 2;
            }
            "off the sheet" => {
                // In place the 3000 x 160 piece counts; 0.1 mm past the end it no longer fits.
                run(
                    &mut s,
                    "modify.move",
                    json!({"elements":[loose],"by":[0.1,0,0]}),
                );
            }
            _ => {}
        }
        let answer = run(&mut s, "list.roof", json!({"roof":roof})).value;
        let layer = &answer["layers"][0];
        assert!(
            (layer["area_m2"].as_f64().unwrap() - expected).abs() < 1e-5,
            "{case}: {layer}"
        );
        assert_eq!(layer["parts"].as_f64(), Some(parts), "{case}: {layer}");
    }
}

/// At 45° the underside peaks 40√2 below 4200. Across 5670 the average
/// drop from that peak is 5670/4. The membrane runs (3200-120)√2 - 1
/// up each slope; its length is 4080 less the two end walls. A remaining
/// middle purlin casts a shadow of 2 × (40+1) on its slope.
#[test]
fn walls_and_lining_only_stop_at_timbers_still_there() {
    let peak = 4200. - 40. * 2_f64.sqrt();
    let slope = 3080. * 2_f64.sqrt() - 1.;
    let gable = (peak - 5670. / 4.) * 5670. * 365. / 1e9;
    for (wall, ridge, remove, pairs) in [
        (60, "none", "Mittelpfette", true),
        (365, "none", "Mittelpfette", false),
        (365, "purlin", "Mittelpfette", false),
        (365, "purlin", "Firstpfette", false),
        (365, "board", "Firstbohle", false),
        (0, "none", "Mittelpfette", true),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let split = ridge == "purlin" && remove == "Mittelpfette";
        let end = if split { 8000 } else { 4080 };
        if wall != 0 {
            // At station 4 the right board spans 2080..2140.
            let x = if pairs { 2140 } else { 365 };
            let mut walls = vec![(x, 6035, 365)];
            if split {
                walls.push((7635, 365, 6035));
            }
            for (x, from, to) in walls {
                run(
                    &mut s,
                    "wall.create",
                    json!({
                        "start":[x,from,0],"end":[x,to,0],"height":900,
                        "layers":format!("panel {wall} Brick")
                    }),
                );
            }
            run(
                &mut s,
                "wall.frame",
                json!({"sheet_length":10000,"sheet_width":10000}),
            );
            run(&mut s, "edit.select", json!({"mode":"none"}));
        }
        run(
            &mut s,
            "roof.create",
            json!({
                "outline":[[0,0,900],[end,0,900],[end,6400,900],[0,6400,900]],
                "height":1000,"pitch":std::f64::consts::FRAC_PI_4,"gables":"2;4",
                "measure":"plate","plate_height":100,"plate_width":120,"ridge":ridge,
                "middle_purlins":if remove == "Mittelpfette" {"50%"} else {""},"language":"de"
            }),
        );
        if wall == 60 {
            run(&mut s, "wall.edit", json!({"wall":1,"top":"roof","roof":1}));
        }
        if pairs {
            run(
                &mut s,
                "roof.frame",
                json!({"roof":1,"tie":"pair","bolts":0}),
            );
        }
        let lay = |s: &mut Session| {
            run(
                s,
                "roof.layers",
                json!({"roof":1,"below":"membrane 1 Vapour brake"}),
            )
        };
        if !pairs {
            lay(&mut s);
        }
        let mut parts = called(&s, remove);
        if split {
            // From x = -400 to 4300. Both middle seats are 140 wide and
            // average 240 + 70 - 40√2 deep; at the ridge add 35 instead of 70.
            let left = parts[0].id;
            let right = cut_at(&mut s, left, 4700.);
            let seat = |rise: f64| 365. * 140. * (240. + rise - 40. * 2_f64.sqrt()) / 1e9;
            for (id, seats) in [(left, 2.), (right, 1.)] {
                if id == right {
                    reopen(&mut s);
                }
                run(&mut s, "edit.delete", json!({"elements":[id]}));
                let walls = s.elements().into_iter().filter(|e| e.material == "Brick");
                let wall = walls
                    .max_by_key(|e| s.place(e.id).unwrap().low[0] as i32)
                    .unwrap();
                let brick = volume(&mut s, wall.id) / 1e9;
                let expected = gable - seat(35.) - seats * seat(70.);
                assert!((brick - expected).abs() < 1e-5, "{seats}: {brick}");
            }
            continue;
        }
        if pairs {
            parts.truncate(1);
        }
        run(&mut s, "edit.delete", json!({"elements":ids(&parts)}));
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(called(&s, "Zange").len(), if pairs { 6 } else { 0 });
        run(&mut s, "edit.redo", json!({}));
        if pairs {
            lay(&mut s);
        }
        for step in ["deleted", "opened", "reframed"] {
            if step == "opened" {
                reopen(&mut s);
            } else if step == "reframed" {
                let off = if pairs {
                    json!({"collar_ties":false})
                } else {
                    json!({"middle_purlins":"","ridge":"none"})
                };
                run(&mut s, "roof.frame", off);
            }
            assert!(called(&s, "Zange").is_empty());
            if wall != 0 {
                let id = s
                    .elements()
                    .into_iter()
                    .find(|e| e.material == "Brick")
                    .unwrap()
                    .id;
                let high = s.place(id).unwrap().high[2];
                assert!((high - peak).abs() < 0.01, "{step} {wall} {ridge}: {high}");
                if wall == 365 {
                    let brick = volume(&mut s, id) / 1e9;
                    assert!((brick - gable).abs() < 1e-5, "{step} {ridge}: {brick}");
                }
            }
            if wall != 60 {
                let area = run(&mut s, "list.roof", json!({})).value["layers"][0]["area_m2"]
                    .as_f64()
                    .unwrap();
                let expected = if pairs {
                    3840. * (2. * slope - 82.)
                } else {
                    3595. * 2. * slope
                } / 1e6;
                assert!(
                    (area - expected).abs() < 1e-5,
                    "{step} {wall} {ridge}: {area}"
                );
            }
        }
    }
}

/// 8 m between gables. Each slope runs 3 m to the ridge less half the 140
/// purlin and the horizontal shift through 1 mm of membrane.
#[test]
fn both_lists_measure_the_membrane_up_to_the_ridge_purlin() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let pitch = 38_f64.to_radians();
    let outline = [[0., 0.], [8350., 0.], [8350., 6350.], [0., 6350.]];
    house(&mut s, &outline, &json!({"pitch": pitch}));
    let roof = run(
        &mut s,
        "roof.layers",
        json!({"below":"membrane 1 Vapour brake"}),
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("insulation.csv");
    let insulation = run(&mut s, "list.insulation", json!({"path": path}));
    let rows = insulation.value["rows"].as_array().unwrap();
    let row = rows
        .iter()
        .find(|r| r["material"] == "Vapour brake")
        .unwrap();
    let expected = 16. * (2930. - pitch.sin()) / pitch.cos() / 1000.;
    for area in [&roof.value["layers"][0]["area_m2"], &row["area"]] {
        assert!((area.as_f64().unwrap() - expected).abs() < 0.0001, "{area}");
    }
}

/// An L of two wings 6000 wide at 45 degrees. The rafters reach 160√2 over the plate at 2700 and 500 lower at the
/// eaves. Up the slope of 3500√2 = 4950 there are 31 rows of boards 160 wide or 4 of sheets 1250 wide, and all of them
/// go on in the elements that begin further up, at the valley.
#[test]
fn rows_of_boards_and_sheets_go_on_across_the_joints_of_elements() {
    let outline = json!([
        [0, 0, 0],
        [12000, 0, 0],
        [12000, 6000, 0],
        [6000, 6000, 0],
        [6000, 11000, 0],
        [0, 11000, 0]
    ]);
    for (above, name, width, count) in [
        ("schalung 24", "Schalung", 160., 31),
        ("platte 22 OSB/3", "Dachplatten", 1250., 4),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let roof = json!({"outline":outline,"height":2700,"pitch":45_f64.to_radians(),
            "overhang":500,"verge":300,"spacing":800});
        run(&mut s, "roof.create", roof);
        run(&mut s, "roof.divide", json!({"widest":3000}));
        run(&mut s, "roof.layers", json!({"above":above}));
        s.wait_idle();
        let sheets = ids(&called(&s, name));
        let mut rows = BTreeSet::new();
        for part in s
            .scene()
            .items
            .iter()
            .filter(|part| sheets.contains(&part.id))
        {
            let start = part.frame.origin().z;
            let row = (start - 2200. - 160. * 2_f64.sqrt()) / (width * 0.5_f64.sqrt());
            assert!(
                (row - row.round()).abs() < 1e-3,
                "{name} {} at {start}",
                part.id
            );
            rows.insert(row.round() as i32);
        }
        assert_eq!(rows, (0..count).collect(), "{name}");
    }
}

/// A 20 mm lining, 45 degrees. At height d in the lining the
/// two finished solids must exchange sides at y=1500-d tan(22.5°).
#[test]
fn the_loft_lining_meets_the_slope_through_its_whole_depth() {
    use frato_geom::{Convex, DVec3, Frame};
    use frato_timber::{ElementId, Finished, Model};
    let (mut s, _) = Fake::session();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mitre.frato");
    let z = 800. + 220. * 2_f64.sqrt();
    run(
        &mut s,
        "roof.create",
        json!({"outline":[[0,0,z],[8000,0,z],[8000,6000,z],[0,6000,z]],"measure":"rafter","pitch":45_f64.to_radians()}),
    );
    let result = run(
        &mut s,
        "roof.layers",
        json!({"ceiling":2300,"below":"panel 20 Gypsum board"}),
    );
    let rows = result.value["layers"].as_array().unwrap();
    let ceiling = rows.iter().find(|r| r["part"] == "ceiling").unwrap();
    // Without walls 120 mm is allowed at each gable for the plate.
    let mid = 7.76 * (3. + 0.02 * (2_f64.sqrt() - 1.));
    assert!((ceiling["area_m2"].as_f64().unwrap() - mid).abs() < 0.001);
    run(&mut s, "file.save", json!({"path":path}));
    let doc = newest().load::<Value>(&path).unwrap().package.document;
    let model: Model = serde_json::from_value(doc["model"].clone()).unwrap();
    let mut panels = Vec::new();
    for element in called(&s, "Innenbekleidung") {
        let id = ElementId(element.id);
        let frame = &model.element(id).unwrap().frame;
        let body = Finished::of(&model.part(id).unwrap(), frame, &Frame::WORLD).unwrap();
        panels.push((frame.z().z > 0.99999, body));
    }
    for d in [1., 19.] {
        let y = 1500. - d * (2_f64.sqrt() - 1.);
        for delta in [-0.25, 0.25] {
            let at = DVec3::new(3197., y + delta, 2300. + d);
            let half = DVec3::splat(0.04);
            let probe = Convex::block(at - half, at + half).unwrap();
            let found = panels
                .iter()
                .filter(|(_, body)| body.overlaps(&probe))
                .map(|(level, _)| *level)
                .collect::<Vec<_>>();
            assert_eq!(found, [delta > 0.], "d={d}, y={y}, shift={delta}");
        }
    }
}

/// 3840 between the gable walls, and up each slope 3080√2 less the 1 mm of the membrane. Each
/// middle purlin keeps 82 of that free, but only as long as it is there.
#[test]
fn both_lists_lay_the_membrane_through_where_a_purlin_was_deleted() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    run(
        &mut s,
        "roof.create",
        json!({
            "outline":[[0,0,900],[4080,0,900],[4080,6400,900],[0,6400,900]],
            "height":1000,"pitch":std::f64::consts::FRAC_PI_4,"gables":"2;4",
            "measure":"plate","plate_height":100,"plate_width":120,"ridge":"none",
            "middle_purlins":"50%","verge":400,"language":"de"
        }),
    );
    run(
        &mut s,
        "roof.layers",
        json!({"roof":1,"below":"membrane 1 Vapour brake"}),
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("insulation.csv");
    let check = |s: &mut Session, left: f64| {
        let slopes = 2. * (3080. * 2_f64.sqrt() - 1.);
        let expected = 3840. * (slopes - 82. * left) / 1e6;
        let roof = run(s, "list.roof", json!({})).value;
        let insulation = run(s, "list.insulation", json!({"path":path})).value;
        let rows = insulation["rows"].as_array().unwrap();
        let row = rows
            .iter()
            .find(|r| r["material"] == "Vapour brake")
            .unwrap();
        for area in [&roof["layers"][0]["area_m2"], &row["area"]] {
            let area = area.as_f64().unwrap();
            assert!((area - expected).abs() < 1e-4, "{left}: {area}");
        }
    };
    check(&mut s, 2.);
    let purlins = called(&s, "Mittelpfette");
    let first = purlins[0].id;
    run(
        &mut s,
        "edit.delete",
        json!({"elements":[first,purlins[1].id]}),
    );
    check(&mut s, 0.);
    run(&mut s, "edit.undo", json!({}));
    // From -400 to the centre at 2040; the last 330 beyond x=4150
    // never cross the lining (120..3960).
    let middle = cut_at(&mut s, first, 2440.);
    // Neither a new name nor extra length outside the gable changes its shadow.
    run(
        &mut s,
        "edit.attributes",
        json!({"elements":[middle],"name":"East"}),
    );
    run(
        &mut s,
        "modify.length",
        json!({"elements":[middle],"end":"end","by":1000}),
    );
    check(&mut s, 2.);
    run(&mut s, "edit.undo", json!({}));
    let end = cut_at(&mut s, middle, 2110.);
    run(&mut s, "edit.delete", json!({"elements":[first]}));
    check(&mut s, 1.5);
    run(&mut s, "edit.delete", json!({"elements":[middle]}));
    check(&mut s, 1.);
    run(
        &mut s,
        "modify.move",
        json!({"elements":[end],"by":[10000,0,0]}),
    );
    reopen(&mut s);
    check(&mut s, 1.);
}

#[test]
fn a_shortened_purlin_does_not_recut_the_panels_in_the_order() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    run(
        &mut s,
        "roof.create",
        json!({
            "outline":[[0,0,0],[9600,0,0],[9600,8000,0],[0,8000,0]],
            "pitch":0.75_f64.atan(),"height":1000,"overhang":400,"verge":400,
            "middle_purlins":"60%","gables":"2;4","language":"de"
        }),
    );
    run(
        &mut s,
        "roof.layers",
        json!({"below":"panel 12.5 Gypsum; membrane 1"}),
    );
    let before = sums(&run(&mut s, "list.roof", json!({})).value);
    let purlin = called(&s, "Mittelpfette")[0].id;
    cut_at(&mut s, purlin, 5200.);
    run(&mut s, "edit.delete", json!({"elements":[purlin]}));
    let after = sums(&run(&mut s, "list.roof", json!({})).value);
    // Half a purlin no longer shadows the membrane. None of the
    // 50 panels already cut to fit around it gained any material.
    assert_eq!(after[0].1[2], 50.);
    assert_eq!(after[0], before[0]);
    assert!(after[1].1[0] > before[1].1[0]);
}

/// A 24 mm batten must stop 24 tan(22.5 degrees) short of the cold edge.
/// Otherwise the last row overlaps the first level one by almost 10 mm.
#[test]
fn the_loft_battens_stop_at_the_warm_edge() {
    for shape in [
        "gable",
        "hip",
        "insulated",
        "unequal",
        "shed dormer",
        "gable dormer",
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let z = 800. + 200. * 2_f64.sqrt();
        let kind = if shape == "hip" { "hip" } else { "gable" };
        run(
            &mut s,
            "roof.create",
            json!({
                "outline":[[-200,-200,z],[10200,-200,z],[10200,8200,z],[-200,8200,z]],
                "measure":"rafter","shape":kind,"pitch":45_f64.to_radians(),"language":"de"
            }),
        );
        if shape == "unequal" {
            run(
                &mut s,
                "roof.edit",
                json!({"side":3,"pitch":30_f64.to_radians()}),
            );
        }
        if shape == "insulated" {
            run(
                &mut s,
                "roof.frame",
                json!({"collar_ties":true,"collar_height":2600}),
            );
            run(
                &mut s,
                "roof.layers",
                json!({"build_up":"insulated","ceiling":"collar"}),
            );
        } else {
            run(
                &mut s,
                "roof.layers",
                json!({"between":"insulation 200 Mineral wool","below":"battens 24; panel 12.5 Gypsum board","ceiling":2500}),
            );
        }
        if shape.ends_with("dormer") {
            let (kind, pitch, width, height) = if shape == "shed dormer" {
                ("shed", 10_f64, 2000, 1100)
            } else {
                ("gable", 45_f64, 1500, 900)
            };
            run(
                &mut s,
                "roof.dormer",
                json!({"at":[5000,300,0],"width":width,"kind":kind,"pitch":pitch.to_radians(),"height":height}),
            );
            if kind == "gable" {
                // The upright back meets the finish, not the ties 24 + 12.5 mm higher.
                for part in ["Innenbekleidung", "Lattung"] {
                    let top = called(&s, part)
                        .iter()
                        .map(|b| s.place(b.id).unwrap())
                        .filter(|p| p.up[1].abs() > 0.99999)
                        .map(|p| p.high[2])
                        .fold(0., f64::max);
                    assert!((top - 2500.).abs() < 0.01, "{part} back: {top}");
                }
            }
        }
        if shape == "gable" {
            let end = called(&s, "Lattung")
                .iter()
                .map(|b| s.place(b.id).unwrap())
                .filter(|p| p.high[1] < 4000. && p.low[2] < 2500.)
                .map(|p| p.high[1])
                .fold(0., f64::max);
            assert!(
                (end - (1500. + 36.5 * 2_f64.sqrt() - 12.5 * (2_f64.sqrt() - 1.))).abs() < 0.02,
                "{end}"
            );
        }
        fits(&mut s, shape);
        let all = ids(&drawn(&s));
        run(
            &mut s,
            "modify.rotate",
            json!({"elements":all,"about":"z","centre":[0,0,0],"angle":23_f64.to_radians()}),
        );
        fits(&mut s, shape);
    }
}

/// Clear length 4240 - 2 x 120 = 4000. At 45 degrees the warm slopes
/// run (1400 - 120) sqrt(2) each, the ceiling 4000 - 2 x 1400. At 700 centres
/// with a row at either edge that gives 4 + 4 sloping rows and 3 level.
#[test]
fn the_loft_keeps_split_battens_in_their_own_total() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let z = 800. + 224. * 2_f64.sqrt();
    run(
        &mut s,
        "roof.create",
        json!({
            "outline":[[0,0,z],[4240,0,z],[4240,4000,z],[0,4000,z]],
            "measure":"rafter","pitch":45_f64.to_radians(),"gables":"2;4","language":"de"
        }),
    );
    run(
        &mut s,
        "roof.layers",
        json!({"ceiling":2200,"below":"battens 24","batten_spacing":700}),
    );
    for count in [3, 4] {
        if count == 4 {
            let level = called(&s, "Lattung")
                .into_iter()
                .find(|b| (s.place(b.id).unwrap().start[2] - 2200.).abs() < 0.01)
                .unwrap();
            cut_at(&mut s, level.id, 1000.);
        }
        let list = run(&mut s, "list.roof", json!({})).value;
        let rows = list["layers"].as_array().unwrap();
        for (part, metres, pieces) in [("slope", 32., 8), ("ceiling", 12., count)] {
            let row = rows.iter().find(|r| r["part"] == part).unwrap();
            assert_eq!(row["parts"], pieces, "{part}, rows {rows:?}");
            assert!((row["length_m"].as_f64().unwrap() - metres).abs() < 0.001);
        }
    }
}
