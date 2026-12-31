#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
//! Building state through edits, files and the model check.
mod common;

use common::{Fake, beam, newest, run, run_err};
use frato_command::CommandHost;
use frato_geom::{DVec3, Frame};
use frato_io_native::{Format, Package};
use frato_session::Session;
use frato_timber::Finished;
use serde_json::{Value, json};
use std::path::Path;

fn save(s: &mut Session, path: &Path) -> (u32, Value) {
    run(s, "file.save", json!({"path":path}));
    let saved = newest().load::<Value>(path).unwrap();
    (saved.source_version, saved.package.document)
}

fn wall(s: &mut Session) {
    run(
        s,
        "wall.create",
        json!({"start":[0,0,0],"end":[6000,0,0],"height":2600}),
    );
}

const MARK: &str = "building.mark";

#[test]
fn a_copied_lap_needs_a_partner_that_will_still_be_there() {
    for replace in [false, true] {
        let (mut s, _) = Fake::session();
        let support = |s: &mut Session, x| beam(s, [x, 0., 0.], [x + 3000., 0., 0.], 100., 200.);
        let first = support(&mut s, 0.);
        let gone = support(&mut s, 3500.);
        let cross = beam(&mut s, [1500., -1500., 0.], [1500., 1500., 0.], 100., 200.);
        run(&mut s, MARK, json!({"elements":[gone],"mark":"demolished"}));
        let other = replace.then(|| support(&mut s, 3500.));
        run(
            &mut s,
            "joint.half_lap",
            json!({"first":first,"second":cross}),
        );
        // 1500 + 3500 = 5000, the middle of the demolished support and its replacement.
        run(
            &mut s,
            "modify.copy",
            json!({"elements":[cross],"by":[3500,0,0]}),
        );
        let joints = s.joints();
        assert_eq!(joints.len(), 1 + usize::from(replace));
        assert!(joints.iter().all(|j| !j.elements.contains(&gone)));
        if let Some(other) = other {
            assert!(joints.iter().any(|j| j.elements.contains(&other)));
        }
    }
}

#[test]
fn welding_cannot_change_the_scope_of_work() {
    for (a, b) in [
        ("existing", "new"),
        ("new", "demolished"),
        ("demolished", "existing"),
    ] {
        let (mut s, _) = Fake::session();
        // One metre below the seam and 1.5 m above: only alike pieces may become 2.5 m.
        let lower = beam(&mut s, [0.; 3], [0., 0., 1000.], 100., 100.);
        let upper = beam(&mut s, [0., 0., 1000.], [0., 0., 2500.], 100., 100.);
        let mark = |id, state: &str| json!({"elements":[id],"mark":state});
        run(&mut s, MARK, mark(lower, a));
        run(&mut s, MARK, mark(upper, b));
        let pair = json!({"elements":[lower,upper]});
        let before = common::fingerprint(&s);
        let err = run_err(&mut s, "modify.merge", pair.clone())
            .to_string()
            .to_lowercase();
        assert!(err.contains(a) && err.contains(b), "{err}");
        assert_eq!(common::fingerprint(&s), before);
        run(&mut s, MARK, mark(upper, a));
        run(&mut s, "modify.merge", pair);
        assert_eq!(s.elements().len(), 1);
        assert_eq!(s.elements()[0].length, 2500.);
    }
}

const HOUSE: [[i32; 3]; 4] = [[0, 0, 0], [8000, 0, 0], [8000, 6000, 0], [0, 6000, 0]];

fn house(count: usize) -> Session {
    let (mut s, _) = Fake::session();
    for (a, b) in HOUSE.iter().zip(HOUSE.iter().cycle().skip(1)).take(count) {
        run(
            &mut s,
            "wall.create",
            json!({"start":a,"end":b,"height":2500}),
        );
    }
    s
}

fn partition(s: &mut Session) {
    run(
        s,
        "wall.create",
        json!({"start":[200,3062.5,0],"end":[7800,3062.5,0],"height":2500,"build_up":"inner"}),
    );
}

fn floor(s: &mut Session) {
    run(s, "floor.create", json!({"along":[0,1,0],"spacing":500}));
}

// Read back the sawn wood in house coordinates. Copies have new part numbers.
fn bodies(s: &mut Session, group: &str, view: Frame) -> Vec<Finished> {
    let model = common::saved_wood(s);
    model
        .elements()
        .filter(|(_, e)| e.attributes.group == group)
        .map(|(id, e)| Finished::of(&model.part(id).unwrap(), &e.frame, &view).unwrap())
        .collect()
}

fn unchanged(before: &[Finished], mut after: Vec<Finished>, case: &str) {
    assert!(!before.is_empty());
    assert_eq!(before.len(), after.len(), "{case}");
    for old in before {
        let at = after.iter().position(|new| !old.differs(new, 0.01));
        assert!(at.is_some(), "different finished part: {case}");
        after.swap_remove(at.unwrap());
    }
}

#[test]
fn moving_a_survey_is_not_a_request_to_refit_it() {
    for (original, copy) in [("Decke 1", "Decke 2"), ("Wand 6", "Wand 14")] {
        let mut s = house(4);
        let gable = original == "Wand 6";
        if !gable {
            partition(&mut s);
        }
        floor(&mut s);
        if gable {
            run(&mut s, "wall.above", json!({"height":2500}));
            run(
                &mut s,
                "roof.create",
                json!({"shape":"gable","gables":"2;4","pitch":35_f64.to_radians()}),
            );
        } else {
            run(
                &mut s,
                "floor.frame",
                json!({"floor":1,"split":true,"joist_joint":"butt"}),
            );
        }
        run(&mut s, MARK, json!({"all":true,"mark":"existing"}));
        let before = bodies(&mut s, original, Frame::WORLD);
        if gable {
            let out = run(
                &mut s,
                "roof.edit",
                json!({"roof":1,"pitch":42_f64.to_radians()}),
            );
            let notices: Vec<_> = out
                .notes
                .iter()
                .filter(|m| m.en.contains("not fitted"))
                .collect();
            assert_eq!(notices.len(), 1);
            assert!(notices[0].en.contains("wall 6") && notices[0].de.contains("Wand 8"));
        } else {
            run(&mut s, MARK, json!({"wall":5,"mark":"demolished"}));
        }
        let ids: Vec<_> = s.elements().into_iter().map(|e| e.id).collect();
        let angle = 23_f64.to_radians();
        // Raising the supporting storey by 2600 - 2500 moves everything above up 100.
        for (command, args, view) in [
            (
                "modify.move",
                json!({"elements":ids,"by":[1000,0,0]}),
                Frame::WORLD.moved(DVec3::X * 1000.),
            ),
            (
                "modify.rotate",
                json!({"elements":ids,"about":"z","centre":[0,0,0],"angle":angle}),
                Frame::WORLD.rotated(DVec3::ZERO, DVec3::Z, angle),
            ),
            (
                "modify.copy",
                json!({"elements":ids,"by":[0,20000,0]}),
                Frame::WORLD.moved(DVec3::Y * 20000.),
            ),
            (
                "wall.edit",
                json!({"wall":[1,2,3,4],"height":2600}),
                Frame::WORLD.moved(DVec3::Z * 100.),
            ),
        ] {
            let out = run(&mut s, command, args);
            assert!(
                !out.notes.iter().any(|m| m.en.contains("keeps its joists")),
                "{out:?}"
            );
            let group = if command == "modify.copy" {
                copy
            } else {
                original
            };
            unchanged(
                &before,
                bodies(&mut s, group, view.unwrap()),
                &format!("{command} {group}"),
            );
            run(&mut s, "edit.undo", json!({}));
        }
    }
}

#[test]
fn removing_a_sloping_floor_leaves_the_measured_wall_heads() {
    for marked in [false, true] {
        let mut s = house(4);
        run(
            &mut s,
            "wall.create",
            json!({"start":[4000,200,0],"end":[4000,5800,0],"height":2300,"build_up":"inner"}),
        );
        floor(&mut s);
        run(
            &mut s,
            "floor.edit",
            json!({"floor":1,"heights":"2620;2620;2900;2900","measure":"bottom"}),
        );
        run(&mut s, "wall.edit", json!({"wall":5,"top":"floor"}));
        if marked {
            run(&mut s, MARK, json!({"all":true,"mark":"existing"}));
        }
        run(&mut s, MARK, json!({"floor":1,"mark":"demolished"}));
        // Wall 3 is cut across its depth. The partition also rises along its length.
        let groups = ["Wand 3", "Wand 5"];
        let old = groups.map(|g| bodies(&mut s, g, Frame::WORLD));
        let out = run(
            &mut s,
            "wall.create",
            json!({"start":[0,9000,0],"end":[5000,9000,0],"height":2500}),
        );
        assert!(out.notes.iter().any(|m| m.en.contains("keep their shape")));
        run(&mut s, "wall.frame", json!({"wall":6,"spacing":600}));
        for (group, before) in groups.into_iter().zip(old) {
            unchanged(&before, bodies(&mut s, group, Frame::WORLD), group);
        }
    }
}

#[test]
fn the_joists_go_up_with_the_floor_but_the_posts_stay_on_the_ground() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("posts.frato");
    // The girder is 280 deep, so its underside is the wall height less 280.
    for (height, length) in [(2600, 2320.), (2300, 2020.)] {
        let mut s = house(4);
        partition(&mut s);
        floor(&mut s);
        run(
            &mut s,
            "floor.frame",
            json!({"floor":1,"split":true,"joist_joint":"butt"}),
        );
        run(
            &mut s,
            "floor.girder",
            json!({"floor":1,"from":[0,1500,0],"to":[8000,1500,0],"posts":true,"place":"under"}),
        );
        run(&mut s, MARK, json!({"all":true,"mark":"existing"}));
        run(
            &mut s,
            "wall.edit",
            json!({"wall":[1,2,3,4,5],"height":height}),
        );
        for reopen in [false, true] {
            if reopen {
                save(&mut s, &path);
                run(&mut s, "file.open", json!({"path":path}));
            }
            let parts = s.elements();
            let at = |name: &str| {
                parts
                    .iter()
                    .filter(|e| e.name == name)
                    .map(|e| (s.place(e.id).unwrap().low[2], e.length))
                    .collect::<Vec<_>>()
            };
            assert_eq!(at("Unterzug"), [(length, 8000.)]);
            let posts = at("Stütze");
            assert!(
                !posts.is_empty() && posts.iter().all(|p| *p == (0., length)),
                "{posts:?}"
            );
        }
    }
}

#[test]
fn no_new_contact_keeps_the_surveyed_corners() {
    let mut s = house(4);
    run(
        &mut s,
        "wall.create",
        json!({"start":[2000,200,0],"end":[2000,5800,0],"height":2500,"build_up":"inner"}),
    );
    floor(&mut s);
    run(
        &mut s,
        "roof.create",
        json!({"shape":"gable","gables":"2;4","pitch":35_f64.to_radians()}),
    );
    run(&mut s, MARK, json!({"wall":1,"mark":"existing"}));
    let before = bodies(&mut s, "Wand 1", Frame::WORLD);
    for (cmd, args) in [
        ("wall.frame", json!({"wall":3,"spacing":545})),
        (
            "wall.create",
            json!({"start":[800,3100,0],"end":[1450,3100,0],"height":2500,"build_up":"inner"}),
        ),
        (
            "wall.opening",
            json!({"wall":3,"position":4100,"kind":"door"}),
        ),
        ("floor.frame", json!({"floor":1,"spacing":550})),
        ("roof.edit", json!({"roof":1,"pitch":42_f64.to_radians()})),
        (
            "wall.edit",
            json!({"wall":5,"start":[2500,200,0],"end":[2500,5800,0]}),
        ),
    ] {
        run(&mut s, cmd, args);
        // Through at both ends: 8000 + 2 x (15 lining + 160 studs).
        let plates: Vec<_> = s
            .elements()
            .into_iter()
            .filter(|e| e.group == "Wand 1" && matches!(e.name.as_str(), "Schwelle" | "Rähm"))
            .map(|e| e.length)
            .collect();
        assert_eq!(plates, [8350.; 3], "{cmd}");
        unchanged(&before, bodies(&mut s, "Wand 1", Frame::WORLD), cmd);
        run(&mut s, "edit.undo", json!({}));
    }
}

#[test]
fn a_changed_neighbour_names_only_the_marked_walls_it_altered() {
    // Partition 5 meets 1 and 3. Shortening at its start removes only the tee on 1.
    // A thinner wall 2 changes the through end of 1. Spacing affects only its own wall.
    let ring = json!([1, 2, 3, 4]);
    for (marked, command, mut args, expected) in [
        (json!(1), "modify.copy", json!({"by":[1000,0,0]}), "wall 1"),
        (
            ring.clone(),
            "modify.copy",
            json!({"by":[1000,0,0]}),
            "wall 1, wall 3",
        ),
        (
            ring.clone(),
            "wall.edit",
            json!({"wall":5,"start":[4500,0,0],"end":[4500,6000,0]}),
            "wall 1, wall 3",
        ),
        (
            ring,
            "wall.edit",
            json!({"wall":5,"start":[4000,1000,0]}),
            "wall 1",
        ),
        (
            json!(1),
            "wall.edit",
            json!({"wall":2,"build_up":"inner"}),
            "wall 1",
        ),
        (json!(1), "wall.frame", json!({"wall":1,"spacing":545}), ""),
        (json!(1), "wall.frame", json!({"wall":3,"spacing":545}), ""),
        (
            json!(1),
            "wall.opening",
            json!({"wall":1,"position":1500,"kind":"door"}),
            "",
        ),
    ] {
        let mut s = house(4);
        run(
            &mut s,
            "wall.create",
            json!({"start":[4000,0,0],"end":[4000,6000,0],"height":2500,"build_up":"inner"}),
        );
        run(&mut s, MARK, json!({"wall":marked,"mark":"existing"}));
        if command == "modify.copy" {
            let ids: Vec<_> = s
                .elements()
                .into_iter()
                .filter(|e| e.group == "Wand 5")
                .map(|e| e.id)
                .collect();
            args["elements"] = json!(ids);
        }
        let out = run(&mut s, command, args.clone());
        let names: Vec<_> = out
            .notes
            .iter()
            .filter_map(|n| {
                n.en.strip_prefix("Corners or junctions changed on marked walls: ")
            })
            .collect();
        let wanted = (!expected.is_empty()).then(|| format!("{expected}. Undo restores them."));
        assert_eq!(
            names,
            wanted.as_slice(),
            "{command} {args} {marked}: {:?}",
            out.notes
        );
    }
}

#[test]
fn new_contacts_use_the_ordinary_corners_of_each_state() {
    // Reference house: at each corner the lower number gains 175, the other 15.
    // 6 butts against 125 of partition 5. The first wall stands alone in A2/A3.
    let ring = [8350, 6190, 8190, 6030];
    for (case, sills, changed) in [
        (
            "partition before marking",
            vec![8350, 6190, 8190, 6030, 6000, 3875],
            "wall 1, wall 3",
        ),
        (
            "partition after marking",
            vec![8000, 6175, 8190, 6015, 6000, 3875],
            "wall 1",
        ),
        ("redraw", vec![8000, 8350, 6015, 6015], "wall 1"),
        (
            "extend",
            vec![8350, 6190, 8190, 6030, 6000, 3875],
            "wall 1, wall 3",
        ),
        ("two rounds", ring.to_vec(), "wall 1"),
        ("three rounds", ring.to_vec(), "wall 1"),
    ] {
        let initial = match case {
            "two rounds" => 3,
            "three rounds" => 2,
            _ => 4,
        };
        let mut s = house(initial);
        let mut notes = Vec::new();
        let mut draw = |s: &mut Session, start, end| {
            let out = run(
                s,
                "wall.create",
                json!({"start":start,"end":end,"height":2500,"build_up":"inner"}),
            );
            notes.extend(out.notes);
        };
        let mark =
            |s: &mut Session, walls: Value| run(s, MARK, json!({"wall":walls,"mark":"existing"}));
        if initial < 4 {
            for i in initial..4 {
                run(&mut s, MARK, json!({"all":true,"mark":"existing"}));
                run(
                    &mut s,
                    "wall.create",
                    json!({"start":HOUSE[i],"end":HOUSE[(i+1)%4],"height":2500}),
                );
            }
            run(&mut s, MARK, json!({"all":true,"mark":"existing"}));
            notes.extend(run(&mut s, "wall.frame", json!({"wall":4,"spacing":600})).notes);
        } else if case == "redraw" {
            mark(&mut s, json!(1));
            run(&mut s, "wall.delete", json!({"wall":2}));
            notes.extend(
                run(
                    &mut s,
                    "wall.create",
                    json!({"start":HOUSE[1],"end":HOUSE[2],"height":2500}),
                )
                .notes,
            );
        } else {
            let early = case == "partition after marking";
            if early {
                mark(&mut s, json!(1));
            }
            draw(&mut s, [4000, 0, 0], [4000, 6000, 0]);
            if case == "extend" {
                draw(&mut s, [4000, 1500, 0], [7000, 1500, 0]);
            }
            if !early {
                mark(&mut s, json!([1, 2, 3, 4]));
            }
            if case == "extend" {
                notes.extend(run(&mut s, "wall.edit", json!({"wall":6,"end":[8000,1500,0]})).notes);
            } else {
                draw(&mut s, [4000, 3000, 0], [8000, 3000, 0]);
            }
        }
        let warnings: Vec<_> = notes
            .iter()
            .filter(|n| n.en.contains("Undo restores") && n.de.contains("Rückgängig"))
            .collect();
        assert_eq!(warnings.len(), 1, "{case} {notes:?}");
        assert!(warnings[0].en.contains(changed), "{case} {warnings:?}");
        let parts = s.elements();
        let mut got: Vec<_> = parts
            .iter()
            .filter(|e| e.name == "Schwelle")
            .map(|e| (&e.group, e.length))
            .collect();
        got.sort_by_key(|(g, _)| *g);
        assert_eq!(
            got.into_iter().map(|(_, n)| n).collect::<Vec<_>>(),
            sills.into_iter().map(f64::from).collect::<Vec<_>>(),
            "{case}"
        );
        if case.contains("partition") || case == "extend" {
            // Each tee adds two backing studs. Only 5 gets them, not outer wall 2.
            assert_eq!(parts.iter().filter(|e| e.group == "Wand 5").count(), 24 + 2);
            assert_eq!(parts.iter().filter(|e| e.group == "Wand 2").count(), 38);
        }
    }
}

#[test]
fn no_joist_breaks_over_a_demolished_wall() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("joists.frato");
    for (before, sole) in [(true, false), (false, false), (false, true)] {
        let mut s = house(if sole { 0 } else { 4 });
        partition(&mut s);
        run(&mut s, MARK, json!({"all":true,"mark":"existing"}));
        let remove = json!({"wall":if sole {1} else {5},"mark":"demolished"});
        if before {
            run(&mut s, MARK, remove.clone());
        }
        run(
            &mut s,
            "floor.create",
            json!({"outline":HOUSE,"height":2500,"along":[0,1,0],"spacing":500,"above":"none"}),
        );
        run(
            &mut s,
            "floor.frame",
            json!({"floor":1,"split":true,"joist_joint":"butt"}),
        );
        // Grid lines 500 to 7500: 15 interior joists. At y = 3062.5 - 125/2,
        // two 3000 pieces meet on each line. The edge joists miss the partition.
        let spans = |s: &Session| {
            s.elements()
                .into_iter()
                .filter(|e| e.group == "Decke 1" && e.name == "Deckenbalken")
                .map(|e| {
                    let p = s.place(e.id).unwrap();
                    (p.low[1], p.high[1])
                })
                .collect::<Vec<_>>()
        };
        if !before {
            let note = run(&mut s, MARK, remove);
            assert!(
                note.notes
                    .iter()
                    .any(|m| m.en.contains("30") && m.de.contains("30"))
            );
            let split = spans(&s);
            for span in [(0., 3000.), (3000., 6000.)] {
                assert_eq!(split.iter().filter(|&&s| s == span).count(), 15);
            }
            run(&mut s, "floor.frame", json!({"floor":1,"spacing":625}));
            run(&mut s, "floor.frame", json!({"floor":1,"spacing":500}));
        }
        save(&mut s, &path);
        run(&mut s, "file.open", json!({"path":path}));
        assert_eq!(spans(&s), [(0., 6000.); 15]);
    }
}

#[cfg(feature = "kernel")]
fn rectangle() -> Session {
    let mut s = Session::new(std::sync::Arc::new(frato_session::KernelGeometry));
    let corners = [[0, 0, 0], [8000, 0, 0], [8000, 5000, 0], [0, 5000, 0]];
    for (start, end) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        run(
            &mut s,
            "wall.create",
            json!({"start":start,"end":end,"height":2500}),
        );
    }
    s
}

#[cfg(feature = "kernel")]
#[test]
fn a_plan_keeps_its_stage_across_the_last_mark_and_a_copy() {
    let mut s = rectangle();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("permit.frato");
    let old = json!({"all":true,"mark":"existing"});
    let clear = json!({"all":true,"mark":"new"});
    run(&mut s, MARK, old.clone());
    let ask = json!({"views":["ground_plans"],"stage":"before"});
    let set = run(&mut s, "drawing.permit", ask).value["set"].to_string();
    for marked in [true, false, true] {
        run(
            &mut s,
            MARK,
            if marked { old.clone() } else { clear.clone() },
        );
        assert_eq!(save(&mut s, &path).0, 9);
        run(&mut s, "file.open", json!({"path":path}));
        let (_, file) = save(&mut s, &path);
        let plans = &file["drawings"];
        assert_eq!(plans["sets"][0]["permit"]["stage"], "before");
        let view = &plans["plans"][0]["recipe"];
        assert_eq!(view["ground"]["stage"], "before");
        assert_eq!(view["permit"]["stage"], "before");
    }
    run(&mut s, MARK, clear);
    let id =
        run(&mut s, "drawing.copy", json!({"drawing":1,"name":"Copy"})).value["drawing"].clone();
    run(
        &mut s,
        "drawing.permit",
        json!({"set":set,"stage":"change"}),
    );
    let (version, file) = save(&mut s, &path);
    assert_eq!(version, 9);
    assert_eq!(
        file["drawings"]["plans"][1]["recipe"]["ground"]["stage"],
        "before"
    );
    run(&mut s, "drawing.delete", json!({"drawing":id}));
    let (version, file) = save(&mut s, &path);
    assert!(!file["drawings"].to_string().contains("\"stage\""));
    assert!(version < 9);
    let change = run(&mut s, "drawing.ground_plan", json!({})).value;
    let before = run(&mut s, "drawing.ground_plan", json!({"stage":"before"})).value;
    assert_ne!(change["drawing"], before["drawing"]);
}

#[test]
fn an_opening_number_can_be_used_again_but_not_its_old_mark() {
    let (mut s, _) = Fake::session();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wall.frato");
    wall(&mut s);
    let door = json!({"wall":1,"position":1000,"width":885,"height":2000,"kind":"door"});
    run(&mut s, "wall.opening", door.clone());
    run(&mut s, MARK, json!({"wall":1,"mark":"demolished"}));
    let before = save(&mut s, &path).1;
    // The old opening remains. Neither a second opening nor a window may outlive wall 1.
    for (command, args) in [
        ("wall.opening", json!({"wall":1,"position":3500})),
        ("windows.create", json!({"wall":1,"position":3500})),
        ("windows.create", json!({"opening":1})),
    ] {
        let error = run_err(&mut s, command, args);
        assert!(
            matches!(&error, frato_command::CommandError::Refused(reason)
            if reason.en.contains("wall 1 is marked for demolition")),
            "{error:?}"
        );
        assert_eq!(save(&mut s, &path).1, before);
    }
    run(&mut s, "edit.undo", json!({}));
    let plain = save(&mut s, &path).0;
    assert!(plain < 9);
    run_err(&mut s, MARK, json!({"opening":1,"mark":"existing"}));
    let marked = run(&mut s, MARK, json!({"wall":1,"mark":"existing"}));
    assert_eq!(marked.value["existing"], 2);
    let (version, old) = save(&mut s, &path);
    assert_eq!(version, 9);
    assert!(
        Format::new(&[Ok, Ok, Ok, Ok, Ok, Ok, Ok])
            .load::<Value>(&path)
            .is_err()
    );
    run(&mut s, "wall.opening", json!({"opening":1,"remove":true}));
    let kept = json!([{"kind":"wall","id":1,"mark":"existing"}]);
    assert_eq!(save(&mut s, &path).1["building_state"], kept);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(
        save(&mut s, &path).1["building_state"],
        old["building_state"]
    );
    run(&mut s, "edit.redo", json!({}));
    run(&mut s, "wall.opening", door);
    assert_eq!(save(&mut s, &path).1["building_state"], kept);
    run(&mut s, MARK, json!({"all":true,"mark":"new"}));
    let (version, current) = save(&mut s, &path);
    assert_eq!(version, plain);
    assert!(current.get("building_state").is_none());
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(save(&mut s, &path).0, 9);
}

#[test]
fn the_window_keeps_its_mark_when_separated_from_its_wall() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("window.frato");
    for (state, copy) in [
        ("existing", false),
        ("demolished", false),
        ("existing", true),
    ] {
        let (mut s, _) = Fake::session();
        wall(&mut s);
        run(&mut s, "wall.opening", json!({"wall":1,"position":1000}));
        run(&mut s, "windows.create", json!({"opening":1}));
        run(&mut s, MARK, json!({"wall":1,"mark":state}));
        let window: Vec<_> = s
            .elements()
            .into_iter()
            .filter(|e| e.group == "Fenster 1")
            .map(|e| e.id)
            .collect();
        assert!(!window.is_empty());
        // Every member belonged to the marked opening; none becomes new stock.
        let parts = if copy {
            let out = run(
                &mut s,
                "modify.copy",
                json!({"elements":window, "by":[12000,0,0]}),
            );
            let ids = out.value["elements"].as_array().unwrap();
            assert_eq!(ids.len(), window.len());
            ids.iter().map(|v| v.as_u64().unwrap()).collect()
        } else {
            let stud = s
                .elements()
                .into_iter()
                .find(|e| e.group == "Wand 1")
                .unwrap()
                .id;
            run(&mut s, "construction.dissolve", json!({"elements":[stud]}));
            window
        };
        save(&mut s, &path);
        run(&mut s, "file.open", json!({"path":path}));
        let doc = save(&mut s, &path).1;
        let marks = doc["building_state"].as_array().unwrap();
        for id in parts {
            assert!(marks.contains(&json!({"kind":"part","id":id,"mark":state})));
        }
    }
}

#[test]
fn bad_rows_are_named_without_dropping_the_rest_of_the_file() {
    let (mut s, _) = Fake::session();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("marks.frato");
    wall(&mut s);
    run(&mut s, "wall.opening", json!({"wall":1,"position":1000}));
    let mut file = save(&mut s, &path).1;
    let valid = json!({"kind":"wall","id":1,"mark":"existing"});
    file["building_state"] = json!([
        {"kind":"opening","id":1,"mark":"demolished"},
        {"kind":"wall","id":1,"mark":"later"},
        valid, {"kind":"wall","id":1,"mark":"demolished"},
        {"kind":"wall","id":-1,"mark":"existing"},
        {"kind":"wall","id":"1","mark":"existing"},
        {"kind":"wall","id":1.5,"mark":"existing"},
        {"kind":"part","id":999999,"mark":"existing"}
    ]);
    newest().save(&path, &Package::new(file)).unwrap();
    let read = run(&mut s, "file.open", json!({"path":path}));
    for word in [
        "opening 1",
        "later",
        "demolished",
        "999999",
        "wall -1",
        "wall \"1\"",
        "wall 1.5",
    ] {
        assert!(
            read.notes.iter().any(|note| note.en.contains(word)),
            "{:?}",
            read.notes
        );
    }
    assert_eq!(save(&mut s, &path).1["building_state"], json!([valid]));
}

#[test]
fn wall_marks_follow_element_joints_copies_and_loose_mirror_images() {
    let (mut s, _) = Fake::session();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("original.frato");
    let other = dir.path().join("other.frato");
    wall(&mut s);
    run(
        &mut s,
        "wall.opening",
        json!({"wall":1,"position":1000,"width":885,"kind":"door"}),
    );
    run(&mut s, MARK, json!({"mark":"existing","all":true}));
    let original = save(&mut s, &path).1["building_state"].clone();
    assert_eq!(original.as_array().unwrap().len(), 2);
    for (command, args) in [
        ("wall.joint", json!({"wall":1,"position":3500})),
        ("wall.divide", json!({"wall":1,"longest":3000})),
    ] {
        run(&mut s, command, args);
        assert_eq!(save(&mut s, &other).1["building_state"], original);
        run(&mut s, "edit.undo", json!({}));
    }
    let ids: Vec<_> = s.elements().iter().map(|e| e.id).collect();
    for (command, args) in [
        ("modify.copy", json!({"elements":ids,"by":[0,0,3000]})),
        (
            "file.insert",
            json!({"path":path,"to":[0,5000,0],"base":[0,0,0]}),
        ),
    ] {
        run(&mut s, command, args);
        let doc = save(&mut s, &other).1;
        let rows = doc["building_state"].as_array().unwrap();
        // Two walls, each with its own opening, not one row per generated stud.
        assert_eq!(rows.len(), 4);
        for kind in ["wall", "opening"] {
            assert_eq!(
                rows.iter()
                    .filter(|v| v["kind"] == kind && v["mark"] == "existing")
                    .count(),
                2
            );
        }
        run(&mut s, "edit.undo", json!({}));
    }
    for copy in [false, true] {
        run(
            &mut s,
            "modify.mirror",
            json!({"elements":ids,"point":[0,2000,0],"normal":[0,1,0],"copy":copy}),
        );
        let doc = save(&mut s, &other).1;
        let rows = doc["building_state"].as_array().unwrap();
        assert_eq!(
            rows.iter()
                .filter(|v| v["kind"] == "part" && v["mark"] == "existing")
                .count(),
            ids.len()
        );
        run(&mut s, "edit.undo", json!({}));
    }
}

#[test]
fn a_replacement_does_not_clash_and_both_halves_of_the_old_post_stay_out() {
    let (mut s, _) = Fake::session();
    let post = |s: &mut Session| beam(s, [0., 0., 0.], [0., 0., 3000.], 120., 120.);
    let old = post(&mut s);
    post(&mut s);
    let doubles = |s: &mut Session| {
        let out = run(s, "model.check", json!({}));
        out.value["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["kind"] == "double")
            .count()
    };
    assert_eq!(doubles(&mut s), 1);
    let mark = json!({"elements":[old],"mark":"demolished"});
    run(&mut s, MARK, mark.clone());
    assert_eq!(doubles(&mut s), 0);
    run(
        &mut s,
        "modify.split",
        json!({"elements":[old],"point":[0,0,1500],"normal":[0,0,1]}),
    );
    let counts = run(&mut s, MARK, mark).value;
    assert_eq!(counts, json!({"existing":0,"demolished":2,"new":1}));
}

#[cfg(feature = "kernel")]
#[test]
fn purchases_deliveries_and_exchange_count_the_right_work() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("list.csv");
    let mut s = rectangle();
    let partition = |x| json!({"start":[x,200,0],"end":[x,4800,0],"height":2500});
    run(&mut s, "wall.create", partition(4000));
    run(&mut s, "wall.screws", json!({"screw":"usual"}));
    run(&mut s, MARK, json!({"all":true,"mark":"existing"}));
    run(&mut s, MARK, json!({"wall":5,"mark":"demolished"}));
    let refused = run_err(&mut s, "list.boards", json!({"path":path}));
    assert!(format!("{refused:?}").contains("No new panels"));
    run(&mut s, "wall.create", partition(2500));
    run(
        &mut s,
        "sheathing.fasten",
        json!({"kind":"staple","layer":"1","elements":"all"}),
    );
    for (i, mark) in ["existing", "demolished", "new"].into_iter().enumerate() {
        let y = 8000. + 3000. * i as f64;
        let host = beam(&mut s, [0., y, 0.], [3000., y, 0.], 100., 200.);
        let guest = beam(
            &mut s,
            [1500., y + 50., 0.],
            [1500., y + 2000., 0.],
            100.,
            200.,
        );
        run(&mut s, "joint.hanger", json!({"host":host,"guest":guest}));
        run(&mut s, MARK, json!({"elements":[host,guest],"mark":mark}));
    }
    for cmd in [
        "list.boards",
        "list.insulation",
        "list.sheathing_fasteners",
        "list.element_screws",
        "list.hardware",
        "load.plan",
    ] {
        let args = if cmd == "load.plan" {
            json!({})
        } else {
            json!({"path":path})
        };
        let out = run(&mut s, cmd, args);
        assert!(
            out.notes.iter().any(|n| n.en.contains("Parts omitted:")),
            "{cmd}: {:?}",
            out.notes
        );
        let v = &out.value;
        match cmd {
            "list.boards" => assert_eq!(v["boards"], 5),
            "list.insulation" => {
                let area: f64 = v["rows"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|r| r["area"].as_f64().unwrap())
                    .sum();
                assert!((area - 9.42).abs() < 0.005, "{v}");
            }
            "list.sheathing_fasteners" => assert_eq!(v["sums"][0]["quantity"], 248, "{v}"),
            "list.element_screws" => assert_eq!(v["rows"], json!([])),
            "list.hardware" => {
                assert_eq!(v["hardware"].as_array().unwrap().len(), 1, "{v}");
                assert_eq!(v["hardware"][0]["quantity"], 1);
            }
            _ => {
                let load = &v["loads"][0];
                assert_eq!(load["elements"][0]["number"], 6, "{v}");
                assert_eq!(load["weight"].as_f64().unwrap().round(), 510.);
            }
        }
    }
    let elements = run(
        &mut s,
        "list.export",
        json!({"layout":"elements","path":path}),
    );
    assert!(elements.notes.iter().any(|n| n.en.contains("Included:")));
    assert!(std::fs::read_to_string(&path).unwrap().contains("Wand 5"));
    run(
        &mut s,
        "wall.opening",
        json!({"wall":3,"position":1000,"width":1200,"height":1200,"sill":900}),
    );
    run(&mut s, "windows.create", json!({"all":true}));
    run(&mut s, MARK, json!({"wall":3,"mark":"demolished"}));
    run(
        &mut s,
        "wall.opening",
        json!({"wall":1,"position":1500,"width":885,"height":2050,"kind":"door"}),
    );
    run(&mut s, "windows.create", json!({"all_doors":true}));
    let windows = run(&mut s, "list.windows", json!({}));
    assert_eq!(windows.value["lines"].as_array().unwrap().len(), 1);
    assert_eq!(windows.value["lines"][0]["kind"], "door");
    for layout in ["order", "material", "cutting"] {
        let out = if layout == "cutting" {
            run(&mut s, "list.cutting", json!({"path":path}))
        } else {
            run(&mut s, "list.export", json!({"path":path,"layout":layout}))
        };
        assert!(
            out.notes
                .iter()
                .any(|n| n.en.contains("wall 1 (opening 2)")),
            "{layout}: {:?}",
            out.notes
        );
    }

    // One post of each kind: the exchange and sheet scopes contain all three, except BTLx.
    let mut s = Session::new(std::sync::Arc::new(frato_session::KernelGeometry));
    for (y, mark) in [(0., "existing"), (500., "demolished"), (1000., "new")] {
        let id = beam(&mut s, [0., y, 0.], [0., y, 3000.], 100., 100.);
        run(&mut s, MARK, json!({"elements":[id],"mark":mark}));
    }
    for (cmd, file) in [
        ("file.export_ifc", "a.ifc"),
        ("file.export_step", "a.step"),
        ("file.export_mesh", "a.stl"),
        ("file.export_mesh", "a.glb"),
        ("file.export_btlx", "a.btlx"),
        ("sheet.part", "part.svg"),
        ("list.export", "drawings.csv"),
    ] {
        let mut ask = json!({"path":dir.path().join(file)});
        if cmd == "list.export" {
            ask["layout"] = json!("drawings");
        }
        let out = run(&mut s, cmd, ask);
        if cmd.starts_with("file.") {
            assert_eq!(
                out.value["parts"],
                if cmd == "file.export_btlx" { 1 } else { 3 }
            );
        }
        let expected = if cmd == "file.export_btlx" {
            "Parts omitted: 1 existing, 1 demolished (#1, #2)."
        } else {
            "Included: 1 existing, 1 demolished."
        };
        assert!(
            out.notes.iter().any(|n| n.en == expected),
            "{file}: {:?}",
            out.notes
        );
    }
}

/// The walls 1 and 3 are 8 m long, 2 and 4 are 5 m.
#[cfg(feature = "kernel")]
#[test]
fn the_element_list_tells_the_state_and_weighs_only_what_stays() {
    let mut s = rectangle();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("elements.csv");
    let ask = json!({"layout":"elements","path":path,"language":"de"});
    let list = |s: &mut Session| {
        let value = run(s, "list.export", ask.clone()).value;
        (std::fs::read_to_string(&path).unwrap(), value)
    };
    let (new, value) = list(&mut s);
    assert!(!new.contains("Bauzustand"));
    let weigh = |i: usize| value["elements"][i]["weight"].as_f64().unwrap();
    let weights = [0, 1, 2, 3].map(weigh);
    let goes = "Abbruch zählt nicht in der Summe";
    let cases = [
        (
            [(1, "existing"), (3, "demolished")],
            ["Bestand", "Neubau", "Abbruch", "Neubau"],
            "Σ 3",
        ),
        (
            [(3, "existing"), (2, "existing")],
            ["Bestand", "Bestand", "Bestand", "Neubau"],
            "Σ 4",
        ),
        (
            [(1, "demolished"), (2, "demolished")],
            ["Abbruch", "Abbruch", "Bestand", "Neubau"],
            "Σ 2",
        ),
    ];
    for (marks, states, count) in cases {
        for (wall, mark) in marks {
            run(&mut s, MARK, json!({"wall":wall,"mark":mark}));
        }
        let (csv, value) = list(&mut s);
        let rows: Vec<Vec<&str>> = csv.lines().map(|line| line.split(';').collect()).collect();
        assert_eq!(rows[0].last(), Some(&"Bauzustand"), "{csv}");
        let mut sum = 0.0;
        for (i, state) in states.into_iter().enumerate() {
            assert_eq!(rows[i + 1].last(), Some(&state), "{csv}");
            let own = &value["elements"][i];
            assert_eq!(own["weight"], json!(weights[i]));
            let goes = state == "Abbruch";
            assert_eq!(own["points"].as_array().unwrap().is_empty(), goes, "{own}");
            sum += if goes { 0.0 } else { weights[i] };
        }
        let total = rows.iter().find(|row| row.get(1) == Some(&count));
        let total: f64 = total.unwrap()[6].parse().unwrap();
        assert!(
            (total - sum).abs() <= 2.0,
            "{total} instead of {sum}: {csv}"
        );
        assert!(csv.contains("Enthalten: "), "{csv}");
        assert_eq!(csv.contains(goes), states.contains(&"Abbruch"), "{csv}");
    }
    run(&mut s, MARK, json!({"all":true,"mark":"new"}));
    assert_eq!(list(&mut s).0, new);
}

#[cfg(feature = "kernel")]
#[test]
fn walls_to_go_have_no_plan_and_are_named() {
    let dir = tempfile::tempdir().unwrap();
    let (plans, list) = (dir.path().join("plans.dxf"), dir.path().join("list.csv"));
    // The walls that go, those that are chosen, how many get their three plans, and what is said.
    type Case<'a> = (&'a [usize], &'a [usize], usize, Option<&'a str>);
    let cases: [Case; 5] = [
        (&[], &[], 4, None),
        (&[3], &[], 3, Some("Ohne Plan: 1 Abbruch (Wand 3).")),
        (&[2, 3], &[1, 2], 1, Some("Ohne Plan: 1 Abbruch (Wand 2).")),
        (&[3], &[1], 1, None),
        (
            &[1, 2, 3, 4],
            &[],
            0,
            Some("Ohne Plan: 4 Abbruch (Wand 1, Wand 2, Wand 3, +1)."),
        ),
    ];
    for (go, chosen, count, said) in cases {
        let mut s = rectangle();
        for wall in go {
            run(&mut s, MARK, json!({"wall":wall,"mark":"demolished"}));
        }
        let walls: Vec<_> = chosen.iter().map(|wall| format!("Wand {wall}")).collect();
        let parts = s
            .elements()
            .into_iter()
            .filter(|e| walls.contains(&e.group));
        let mut ask = json!({"path":plans,"by":"assembly","language":"de"});
        if !chosen.is_empty() {
            ask["elements"] = parts.map(|own| json!(own.id)).collect();
        }
        if count == 0 {
            let refused = run_err(&mut s, "sheet.plans", ask);
            assert!(
                format!("{refused:?}").contains(said.unwrap()),
                "{refused:?}"
            );
        } else {
            let out = run(&mut s, "sheet.plans", ask);
            assert_eq!(out.value["plans"].as_array().unwrap().len(), 3 * count);
            let notes = out.notes.iter().map(|note| note.de.as_str());
            let notes: Vec<_> = notes.filter(|note| note.contains("Abbruch (")).collect();
            assert_eq!(notes, Vec::from_iter(said), "{go:?} {chosen:?}");
        }
        if chosen.is_empty() {
            let ask = json!({"layout":"drawings","path":list,"language":"de"});
            run(&mut s, "list.export", ask);
            let list = std::fs::read_to_string(&list).unwrap();
            assert_eq!(list.contains("Ohne Plan"), said.is_some(), "{list}");
            assert!(list.contains(said.unwrap_or_default()), "{list}");
        }
    }
}

#[cfg(feature = "kernel")]
#[test]
fn a_saw_gets_old_timbers_only_from_whoever_picks_them() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("saw.btlx");
    let mut s = Session::new(std::sync::Arc::new(frato_session::KernelGeometry));
    let mut ids = Vec::new();
    for (y, mark) in [
        (0., "existing"),
        (500., "demolished"),
        (1000., "new"),
        (1500., "existing"),
    ] {
        let id = beam(&mut s, [0., y, 0.], [0., y, 3000. + y], 100., 100.);
        run(&mut s, MARK, json!({"elements":[id],"mark":mark}));
        ids.push(id);
    }
    // What is bought is no part to cut, old or not.
    let bought = beam(&mut s, [0., 2000., 0.], [0., 2000., 900.], 100., 100.);
    let ask = json!({"elements":[bought],"bought":true});
    run(&mut s, "edit.attributes", ask);
    run(&mut s, MARK, json!({"elements":[bought],"mark":"existing"}));
    for (command, ask) in [
        ("file.export_btlx", json!({"path":path})),
        (
            "list.export",
            json!({"path":dir.path().join("order.csv"),"layout":"order"}),
        ),
    ] {
        let out = run(&mut s, command, ask);
        let said = "Parts omitted: 2 existing, 1 demolished (";
        let mut notes = out.notes.iter();
        assert!(notes.any(|n| n.en.starts_with(said)), "{:?}", out.notes);
    }
    let ask = json!({"path":dir.path().join("plan.dxf")});
    let plan = &run(&mut s, "sheet.plan", ask).value["plans"][0];
    let counts = ["parts", "existing", "demolished", "bought"].map(|key| plan[key].clone());
    assert_eq!(json!(counts), json!([1, 2, 1, 1]), "{plan}");
    run(&mut s, "edit.delete", json!({"elements":[bought]}));
    let [old, gone, new, other] = ids[..] else {
        panic!()
    };
    // What is picked, how many timbers are written, and how many left out are named one by one.
    let cases = [
        (json!({}), 1, 3),
        (json!({"name":"*"}), 1, 3),
        (json!({"elements":[old, gone, new]}), 2, 1),
        (json!({"elements":[other]}), 1, 0),
    ];
    for (mut ask, count, left) in cases {
        ask["path"] = json!(path);
        let out = run(&mut s, "file.export_btlx", ask.clone());
        assert_eq!(out.value["parts"], count, "{ask}");
        let file = std::fs::read_to_string(&path).unwrap();
        assert_eq!(file.matches("<Part ").count(), count, "{ask}");
        let named = out.details.iter().filter(|own| own.en.contains("left out"));
        assert_eq!(named.count(), left, "{ask}: {:?}", out.details);
    }
    run(&mut s, "edit.delete", json!({"elements":[new]}));
    std::fs::write(&path, "kept").unwrap();
    for (elements, way, counts) in [
        (None, true, "2 existing, 1 demolished ("),
        (Some(gone), false, "0 existing, 1 demolished ("),
    ] {
        let mut ask = json!({"path":path});
        if let Some(id) = elements {
            ask["elements"] = json!([id]);
        }
        let refused = format!("{:?}", run_err(&mut s, "file.export_btlx", ask));
        assert!(refused.contains("No BTLx file written"), "{refused}");
        assert!(refused.contains(counts), "{refused}");
        assert_eq!(
            refused.contains("Select existing timbers"),
            way,
            "{refused}"
        );
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "kept");
}

#[cfg(feature = "kernel")]
#[test]
fn the_replacement_cannot_take_over_the_surveyed_corners() {
    let mut s = rectangle();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("walls.csv");
    run(&mut s, MARK, json!({"all":true,"mark":"existing"}));
    run(&mut s, MARK, json!({"wall":3,"mark":"demolished"}));
    let survey = |s: &mut Session| {
        [("existing", 119), ("demolished", 49)].map(|(state, count)| {
            run(s, "list.export", json!({"state":state,"path":path}));
            let csv = std::fs::read_to_string(&path).unwrap();
            let parts = csv
                .lines()
                .filter(|l| l.ends_with(";Bestand") || l.ends_with(";Abbruch"));
            let amounts = parts.filter_map(|row| row.split(';').nth(1)?.parse::<usize>().ok());
            assert_eq!(amounts.sum::<usize>(), count, "{state}");
            // The note counts the new wall as omitted; compare all stock rows and totals.
            csv.lines()
                .take_while(|line| !line.starts_with("\"Wegen Bauzustand"))
                .collect::<Vec<_>>()
                .join("\n")
        })
    };
    let before = survey(&mut s);
    run(
        &mut s,
        "wall.create",
        json!({"start":[8000,5000,0],"end":[0,5000,0],"height":2500}),
    );
    assert_eq!(survey(&mut s), before);
}

#[cfg(feature = "kernel")]
#[test]
fn an_old_loose_beam_only_affects_the_order_that_would_take_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = rectangle();
    run(
        &mut s,
        "windows.create",
        json!({"wall":1,"position":1500,"width":1200,"height":1200,"sill":900}),
    );
    run(&mut s, "wall.screws", json!({"screw":"usual"}));
    let id = beam(&mut s, [0., 8000., 0.], [2000., 8000., 0.], 100., 200.);
    run(&mut s, MARK, json!({"elements":[id],"mark":"existing"}));
    for bought in [false, true] {
        if bought {
            run(
                &mut s,
                "edit.attributes",
                json!({"elements":[id],"bought":true}),
            );
        }
        for cmd in ["list.windows", "list.hardware", "list.element_screws"] {
            let out = run(&mut s, cmd, json!({"path":dir.path().join("list.csv")}));
            // Only the loose bought beam belongs in hardware, never in the two other orders.
            assert_eq!(
                out.notes.iter().any(|n| n.en.contains("1 existing")),
                bought && cmd == "list.hardware",
                "{cmd}: {:?}",
                out.notes
            );
        }
    }
    // Three walls, two corners. Six screws each, needed even on the old side.
    let mut s = Session::new(std::sync::Arc::new(frato_session::KernelGeometry));
    let corners = [[0, 0, 0], [6000, 0, 0], [6000, 4500, 0], [0, 4500, 0]];
    for pair in corners.windows(2) {
        run(
            &mut s,
            "wall.create",
            json!({"start":pair[0],"end":pair[1],"height":2700}),
        );
    }
    run(
        &mut s,
        "wall.screws",
        json!({"situation":"corner","screw":"8"}),
    );
    run(&mut s, MARK, json!({"wall":1,"mark":"existing"}));
    run(&mut s, MARK, json!({"wall":3,"mark":"demolished"}));
    for (group, count) in [("Wand 1", 6), ("Wand 2", 12), ("Wand 3", 6)] {
        let out = run(&mut s, "list.element_screws", json!({"group":group}));
        let rows = out.value["rows"].as_array().unwrap();
        assert_eq!(
            rows.iter()
                .map(|r| r["count"].as_u64().unwrap())
                .sum::<u64>(),
            count,
            "{group}: {rows:?}"
        );
    }
}
