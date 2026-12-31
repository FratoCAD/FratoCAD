//! Tenons with round edges and beside the middle of their timber.

use std::collections::BTreeSet;

use frato_io_native::UpgradeStep;

use super::*;

/// A shape of `4 n` equal sides, its corners on the circle: that is a circle in straight strokes.
fn circle(radius: f64, n: f64) -> f64 {
    2.0 * n * radius * radius * (PI / (2.0 * n)).sin()
}

/// A post 140 x 140, 1000 high, on a sill 140 x 140, 2000 long.
#[test]
fn a_round_tenon_and_its_mortise_have_the_volumes_derived_by_hand() {
    // Of each edge the square of the radius goes, and the quarter of a circle stays. Both narrow sides half round with a radius
    // of 20 take twelve strokes for a quarter, so that a stroke misses the circle by no more than 0.05; 10 takes eight.
    let lost = |radius: f64, n: f64| 4.0 * radius * radius - circle(radius, n);
    let cases = [
        (json!({}), 0.0, 0.0),
        (
            json!({"shape": "round"}),
            lost(20.0, 12.0),
            lost(22.0, 12.0),
        ),
        // A radius alone says that the edges are round, and there is no room for more than 20.
        (json!({"radius": 10}), lost(10.0, 8.0), lost(12.0, 8.0)),
        (json!({"radius": 35}), lost(20.0, 12.0), lost(22.0, 12.0)),
    ];
    for (given, tenon, mortise) in cases {
        let mut session = real();
        let sill = beam(
            &mut session,
            [0.0, 0.0, 0.0],
            [2000.0, 0.0, 0.0],
            140.0,
            140.0,
        );
        let post = beam(
            &mut session,
            [1000.0, 0.0, 140.0],
            [1000.0, 0.0, 1140.0],
            140.0,
            140.0,
        );
        let mut asked = json!({"guest": post, "host": sill, "thickness": 40, "width": 100, "length": 80, "play": 2,
            "tenon_direction": "axis"});
        for (name, value) in given.as_object().unwrap() {
            asked[name.as_str()] = value.clone();
        }
        let joint = made(&run(&mut session, "joint.tenon", asked), "joint");
        let block = 140.0 * 140.0;
        assert_volume(&mut session, post, block * 1000.0 + (4000.0 - tenon) * 80.0);
        assert_volume(
            &mut session,
            sill,
            block * 2000.0 - (44.0 * 104.0 - mortise) * 82.0,
        );

        // Another length keeps the edges, sharp ones are plain again.
        run(
            &mut session,
            "joint.edit",
            json!({"joint": joint, "params": {"length": 60}}),
        );
        assert_volume(&mut session, post, block * 1000.0 + (4000.0 - tenon) * 60.0);
        assert_eq!(opens_in_version_5(&mut session), tenon == 0.0, "{given}");
        run(
            &mut session,
            "joint.edit",
            json!({"joint": joint, "params": {"shape": "square"}}),
        );
        assert_volume(&mut session, post, block * 1000.0 + 4000.0 * 60.0);
        assert!(opens_in_version_5(&mut session), "{given}");
    }
}

/// Without play the tenon fills its mortise, wherever it stands in its timber. The post covers x from 1000 to 1140 and y from 0 to 140.
#[test]
fn a_tenon_beside_the_middle_takes_its_mortise_along() {
    for (y, z) in [(0.0, 0.0), (0.0, 25.0), (-30.0, 0.0), (15.0, -40.0)] {
        let mut session = real();
        let sill = beam(
            &mut session,
            [0.0, 0.0, 0.0],
            [2000.0, 0.0, 0.0],
            140.0,
            140.0,
        );
        let post = beam(
            &mut session,
            [1000.0, 0.0, 140.0],
            [1000.0, 0.0, 1140.0],
            140.0,
            140.0,
        );
        let asked = json!({"guest": post, "host": sill, "thickness": 40, "width": 60, "length": 80,
            "shape": "round", "offset_y": y, "offset_z": z});
        run(&mut session, "joint.tenon", asked);
        session.wait_idle();
        let scene = session.scene();
        let frame = scene
            .items
            .iter()
            .find(|item| item.id == post)
            .unwrap()
            .frame;
        let (across, up) = (frame.y(), frame.z());
        let (_, corners) = wood(&mut session, post);
        // The middle of the lowest corners is that of the tip.
        let tip: Vec<DVec3> = corners
            .iter()
            .map(|at| DVec3::from(at.map(|value| value as f64 / 100.0)))
            .filter(|at| (at.z - 60.0).abs() < 0.01)
            .collect();
        let low = tip.iter().copied().fold(DVec3::MAX, DVec3::min);
        let high = tip.iter().copied().fold(DVec3::MIN, DVec3::max);
        let by_hand = DVec3::new(1070.0, 70.0, 60.0) + across * y + up * z;
        assert!(
            ((low + high) / 2.0 - by_hand).length() < 0.02,
            "{y} {z}: {tip:?}"
        );
        let found = run(&mut session, "model.check", json!({"find": ["overlap"]}));
        assert_eq!(found.value["findings"], json!([]), "{y} {z}");
    }
}

/// Sharp edges have no radius.
#[test]
fn a_radius_of_sharp_edges_is_refused() {
    let mut session = real();
    let sill = beam(
        &mut session,
        [0.0, 0.0, 0.0],
        [2000.0, 0.0, 0.0],
        140.0,
        140.0,
    );
    let post = beam(
        &mut session,
        [1000.0, 0.0, 140.0],
        [1000.0, 0.0, 1140.0],
        140.0,
        140.0,
    );
    let before = session.document();
    let asked = json!({"guest": post, "host": sill, "shape": "square", "radius": 10});
    let refused = session.execute("joint.tenon", &asked);
    assert!(
        matches!(&refused, Err(CommandError::BadParameter { name, .. }) if *name == "radius"),
        "{refused:?}"
    );
    assert_eq!(before, session.document());
}

/// A post stands on a sill 100 high with a tenon of 80 that cannot be seen. A bolt goes through it 200 above the sill, where its
/// shoulder is.
#[test]
fn a_plan_measures_a_bolt_from_the_shoulder_and_not_from_the_hidden_tip() {
    let mut session = real();
    let sill = beam(&mut session, [0.0; 3], [1500.0, 0.0, 0.0], 100.0, 100.0);
    let post = json!({"start": [700, 0, 100], "end": [700, 0, 1900], "width": 100, "height": 100, "up": [0, 1, 0]});
    let post = made(&run(&mut session, "beam.create", post), "element");
    let tenon = json!({"guest": post, "host": sill, "length": 80});
    run(&mut session, "joint.tenon", tenon);
    let bolt = json!({"start": [750, 0, 300], "direction": [0, 1, 0], "diameter": 12});
    run(&mut session, "fastener.create", bolt);
    let plan = json!({"elements": [sill, post], "views": ["front"], "fasteners_measured": "each"});
    run(&mut session, "drawing.new", plan);
    let sheet = loop {
        session.wait_idle();
        let state = session.drawing_sheet(1).unwrap();
        if !state.is_working {
            break state.sheet.unwrap();
        }
    };
    let key = format!("front/distances/e{post}-/");
    let own = sheet.texts.iter().filter(|own| {
        let at = usize::try_from(own.thing.unwrap()).unwrap();
        sheet.things[at].key.starts_with(&key)
    });
    let own: Vec<&str> = own.map(|own| own.text.text.as_str()).collect();
    assert_eq!(own, ["200"]);
}

/// Where the scene of a brace on a post lies in the world: as it is, or turned about an axis that is none of the world and mirrored.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pose {
    degrees: f64,
    mirrored: bool,
    /// The brace is drawn from the post outwards.
    from_post: bool,
}

pub(crate) const AS_IT_IS: Pose = Pose {
    degrees: 0.0,
    mirrored: false,
    from_post: false,
};

impl Pose {
    /// `along` goes up the post, `deep` into it from its face, `aside` along the face.
    fn put(&self, [along, deep, aside]: [f64; 3]) -> DVec3 {
        let aside = if self.mirrored { -aside } else { aside };
        self.turn(DVec3::new(deep, aside, along))
    }

    /// About (1, 2, 3).
    fn turn(&self, at: DVec3) -> DVec3 {
        let axis = DVec3::new(1.0, 2.0, 3.0).normalize();
        let (sin, cos) = self.degrees.to_radians().sin_cos();
        at * cos + axis.cross(at) * sin + axis * axis.dot(at) * (1.0 - cos)
    }

    /// A beam by its axis; `up` is the way of its height.
    fn timber(
        &self,
        session: &mut Session,
        ends: [[f64; 3]; 2],
        up: [f64; 3],
        [width, height]: [f64; 2],
    ) -> u64 {
        let [start, end] = ends.map(|end| self.put(end));
        let up = self.put(up);
        let corner = up * (height / 2.0) + up.cross((end - start).normalize()) * (width / 2.0);
        let drawn = json!({"start": start - corner, "end": end - corner, "up": up,
            "width": width, "height": height});
        made(&run(session, "beam.create", drawn), "element")
    }

    /// A post 140 x 140 x 2000 and a brace, 1000 along its axis up to the face of the post, which it meets at `angle` in the middle.
    pub(crate) fn brace(&self, session: &mut Session, angle: f64, size: [f64; 2]) -> [u64; 2] {
        let (sin, cos) = angle.to_radians().sin_cos();
        let ends = [[-1000.0, 70.0, 0.0], [1000.0, 70.0, 0.0]];
        let post = self.timber(session, ends, [0.0, 1.0, 0.0], [140.0, 140.0]);
        let mut ends = [[-1000.0 * cos, -1000.0 * sin, 0.0], [0.0; 3]];
        if self.from_post {
            ends.reverse();
        }
        let brace = self.timber(session, ends, [sin, -cos, 0.0], size);
        [post, brace]
    }
}

/// How long the part is that is sawn for this element.
fn sawn(session: &mut Session, id: u64) -> f64 {
    session.wait_idle();
    let table = session.list("production", None).unwrap();
    let at = table.columns.iter().position(|c| c.key == "length");
    let row = table.rows.iter().find(|row| row.elements.contains(&id));
    match row.unwrap().cells[at.unwrap()] {
        Cell::Number { value, .. } => value,
        ref other => panic!("{other:?}"),
    }
}

/// The numbers of section 8 in `docs/specs/tenon-end.md`: a brace 100 x 140 with a tenon 40 thick, 90 wide and 50 deep. At 45 degrees
/// it is 90 √2 = 127.279 long at the shoulder and 50 less at its end: 40 · 50 · (127.279 - 25) = 204,558.4. With a play of 2 the mortise
/// is 127.279 + 2 + 2 √2 = 132.108 long at the face, 52 less at its floor: 44 · 52 · (132.108 - 26) = 242,774.3. The blank goes on
/// for 45 + 50 / √2 = 80.355 to the lower corner at the toe.
/// A tenon is made like this if nobody chooses.
#[test]
fn a_level_mortise_has_the_corners_and_the_volumes_derived_by_hand() {
    let poses = [
        AS_IT_IS,
        Pose {
            from_post: true,
            ..AS_IT_IS
        },
        Pose {
            degrees: 23.0,
            ..AS_IT_IS
        },
        Pose {
            degrees: 23.0,
            mirrored: true,
            from_post: true,
        },
    ];
    // Corners: along the post and into it, heel and toe at the shoulder, then toe and heel at the end.
    let tenon_45 = [
        [-63.640, 0.0],
        [63.640, 0.0],
        [63.640, 50.0],
        [-13.640, 50.0],
    ];
    let tenon_60 = [
        [-51.962, 0.0],
        [51.962, 0.0],
        [51.962, 50.0],
        [-23.094, 50.0],
    ];
    let cases = [
        (45.0, 0.0, 80.355, 204_558.4, 204_558.4, tenon_45, tenon_45),
        (
            45.0,
            2.0,
            80.355,
            204_558.4,
            242_774.3,
            tenon_45,
            [
                [-66.468, 0.0],
                [65.640, 0.0],
                [65.640, 52.0],
                [-14.468, 52.0],
            ],
        ),
        (60.0, 0.0, 69.282, 178_978.6, 178_978.6, tenon_60, tenon_60),
        // F = 103.923 + 2 + 2 / sin 60 = 108.232, G = F - 52 / tan 60 = 78.210.
        (
            60.0,
            2.0,
            69.282,
            178_978.6,
            213_290.4,
            tenon_60,
            [
                [-54.271, 0.0],
                [53.962, 0.0],
                [53.962, 52.0],
                [-24.248, 52.0],
            ],
        ),
    ];
    for (angle, play, beyond, tenon, mortise, in_tenon, in_mortise) in cases {
        for pose in poses {
            let what = format!("{angle}° play {play} {pose:?}");
            let mut session = real();
            let [post, brace] = pose.brace(&mut session, angle, [100.0, 140.0]);
            let asked = json!({"guest": brace, "host": post, "thickness": 40, "width": 90,
                "length": 50, "play": play});
            run(&mut session, "joint.tenon", asked);
            assert_volume(&mut session, brace, 14_000_000.0 + tenon);
            assert_volume(&mut session, post, 39_200_000.0 - mortise);
            let long = sawn(&mut session, brace);
            // The list has it in tenths; the corners below say it exactly.
            assert!((long - 1000.0 - beyond).abs() < 0.05, "{what}: {long}");
            for (id, corners, half) in [(brace, in_tenon, 20.0), (post, in_mortise, 20.0 + play)] {
                let (_, found) = wood(&mut session, id);
                for ([along, deep], aside) in corners.into_iter().zip([half, -half, half, -half]) {
                    let by_hand = pose.put([along, deep, aside]) * 100.0;
                    let is_there = |at: &[i64; 3]| {
                        by_hand.distance(DVec3::from(at.map(|value| value as f64))) < 1.5
                    };
                    assert!(found.iter().any(is_there), "{what}: {along} {deep}");
                }
            }
            let found = run(&mut session, "model.check", json!({"find": ["overlap"]}));
            assert_eq!(found.value["findings"], json!([]), "{what}");
        }
    }
}

/// Square to the post all three are the same tenon. Along the axis nothing has changed: at 45 degrees 40 x 90 x 50 in both timbers,
/// the blank 45 + 50 - 25 = 70 beyond its axis, the corners of the floor (50 ± 45) / √2 deep.
#[test]
fn the_other_directions_of_a_tenon_stay_as_they_were() {
    let made_at = |angle: f64, direction: &str| {
        let mut session = real();
        let [post, brace] = AS_IT_IS.brace(&mut session, angle, [100.0, 140.0]);
        let asked = json!({"guest": brace, "host": post, "thickness": 40, "width": 90, "length": 50,
            "tenon_direction": direction});
        run(&mut session, "joint.tenon", asked);
        let long = sawn(&mut session, brace);
        let [post, brace] = [post, brace].map(|id| {
            let (_, corners) = wood(&mut session, id);
            (volume(&mut session, id), corners)
        });
        (long, post, brace)
    };
    let square = made_at(90.0, "axis");
    assert_eq!(square.1.0.round(), 39_200_000.0 - 180_000.0);
    for direction in ["flat", "square"] {
        assert_eq!(made_at(90.0, direction), square, "{direction}");
    }
    let (long, post, brace) = made_at(45.0, "axis");
    assert!((long - 1070.0).abs() < 1e-3, "{long}");
    assert_eq!(post.0.round(), 39_200_000.0 - 180_000.0);
    assert_eq!(brace.0.round(), 14_000_000.0 + 180_000.0);
    let deep: BTreeSet<i64> = post.1.iter().map(|at| at[0]).collect();
    assert_eq!(deep, BTreeSet::from([0, 354, 6718, 14_000]));
}

/// A brace 100 x 100 with a tenon 70 wide is 140 long at the shoulder at 30 degrees. 10 of it stay at the end: 130 tan 30 = 75.06.
/// At 28 degrees it is 70 / sin 28 = 149.1, and 139.1 tan 28 = 73.96.
#[test]
fn a_level_mortise_goes_only_as_deep_as_the_end_of_its_tenon_stays_broad() {
    let mut session = real();
    let [post, brace] = AS_IT_IS.brace(&mut session, 30.0, [100.0, 100.0]);
    let asked = |deep: f64| {
        json!({"guest": brace, "host": post, "thickness": 40, "width": 70, "length": deep,
            "tenon_direction": "flat"})
    };
    let before = session.document();
    let CommandError::Refused(why) = run_err(&mut session, "joint.tenon", asked(80.0)) else {
        panic!();
    };
    assert!(why.de.contains("Bis 75 mm geht es."), "{}", why.de);
    assert!(why.en.contains("up to 75 mm will do"), "{}", why.en);
    assert_eq!(before, session.document());
    run(&mut session, "joint.tenon", asked(75.0));

    let flatter = json!({"elements": [brace], "about": "y", "angle": (-2f64).to_radians(), "centre": [0, 0, 0]});
    run(&mut session, "modify.rotate", flatter);
    session.wait_idle();
    let joints = session.joints();
    let issue = joints[0].issue.as_ref().unwrap();
    assert!(issue.de.contains("Bis 73 mm geht es."), "{}", issue.de);
}

/// The drawing as a file, and the oldest version of the format that opens it.
fn version_of(session: &mut Session) -> (Vec<u8>, usize) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("own.frato");
    run(session, "file.save", json!({"path": path}));
    let steps: [UpgradeStep; 6] = [Ok, Ok, Ok, Ok, Ok, Ok];
    let opens = |n: &usize| Format::new(&steps[..*n]).load::<Value>(&path).is_ok();
    let version = 1 + (0..=steps.len()).find(opens).unwrap();
    (std::fs::read(&path).unwrap(), version)
}

/// A program that does not know the level mortise would make another one without a word.
#[test]
fn a_level_mortise_raises_the_file_version_as_long_as_it_is_there() {
    let mut session = real();
    let [post, brace] = AS_IT_IS.brace(&mut session, 45.0, [100.0, 140.0]);
    let asked = json!({"guest": brace, "host": post, "length": 50, "tenon_direction": "axis"});
    let joint = made(&run(&mut session, "joint.tenon", asked), "joint");
    let before = version_of(&mut session);
    assert!(before.1 < 7);
    let mut turn = |direction: &str| {
        let edit = json!({"joint": joint, "params": {"tenon_direction": direction}});
        run(&mut session, "joint.edit", edit);
        version_of(&mut session)
    };
    assert_eq!(turn("flat").1, 7);
    assert_eq!(turn("axis"), before);
}

/// Round edges only go with a tenon that stands square on the other beam. The choice is kept for sharp ones.
#[test]
fn round_edges_let_a_tenon_with_a_level_mortise_stand_square_and_say_so() {
    let mut session = real();
    let [post, brace] = AS_IT_IS.brace(&mut session, 45.0, [100.0, 140.0]);
    let asked = json!({"guest": brace, "host": post, "thickness": 40, "width": 60, "length": 50,
        "tenon_direction": "flat"});
    let joint = made(&run(&mut session, "joint.tenon", asked), "joint");
    let (level, _) = wood(&mut session, post);
    let mut shape = |shape: &str| {
        let edit = json!({"joint": joint, "params": {"shape": shape}});
        let notes = run(&mut session, "joint.edit", edit).notes;
        let told = notes.iter().any(|note| {
            note.de
                .contains("Mit runden Kanten steht der Zapfen rechtwinklig auf dem anderen Holz.")
        });
        (told, wood(&mut session, post).0)
    };
    let (told, round) = shape("round");
    assert!(told && round > level + 1000.0, "{round} {level}");
    assert_eq!(shape("square"), (false, level));
}

/// Eight braces at 60 degrees below one beam, each with a tenon 40 thick, 90 wide and 50 long. Along the brace one is 180,000 mm³, with a
/// level mortise 40 · 50 · (103.923 - 14.434) = 178,978.6. The last one is 20 wide: 23.09 at the shoulder, and (23.09 - 10) tan 60 =
/// 22.67 is as deep as it can go.
#[test]
fn many_tenons_take_the_named_values_in_one_step() {
    let mut session = real();
    let s = &mut session;
    let ends = [[0.0, -70.0, -70.0], [12_000.0, -70.0, -70.0]];
    let host = beam(s, ends[0], ends[1], 140.0, 140.0);
    let mut all = vec![host];
    let (sin, cos) = 60f64.to_radians().sin_cos();
    for at in 1..=8 {
        let x = 1300.0 * f64::from(at);
        let low = [x - 1000.0 * cos, 0.0, -1000.0 * sin - 70.0];
        let up = [-sin, 0.0, cos];
        let half = DVec3::from(up) * 70.0;
        let [start, end] = [low, [x, 0.0, -70.0]].map(|end| DVec3::from(end) - half);
        let [start, end] = [start, end].map(|end| end + DVec3::new(0.0, -50.0, 0.0));
        let drawn = json!({"start": start, "end": end, "up": up, "width": 100, "height": 140});
        all.push(made(&run(s, "beam.create", drawn), "element"));
    }
    let whole = volume(s, host);
    for (index, brace) in all.iter().enumerate().skip(1) {
        let width = if index == 8 { 20 } else { 90 };
        let asked = json!({"guest": brace, "host": host, "width": width, "length": 50, "play": 0,
            "tenon_direction": "axis"});
        run(s, "joint.tenon", asked);
    }
    let taken = |s: &mut Session| whole - volume(s, host);
    let along = 7.0 * 180_000.0 + 40_000.0;
    assert!((taken(s) - along).abs() < 1.0, "{}", taken(s));
    let before = s.document();
    let line = |more: Value| {
        let mut line = json!({"elements": all, "existing": "change"});
        for (name, value) in more.as_object().unwrap() {
            line[name.as_str()] = value.clone();
        }
        line
    };

    let outcome = run(s, "joint.tenon", line(json!({"tenon_direction": "flat"})));
    let note = &outcome.notes[0].de;
    assert!(
        note.starts_with("7 Zapfen wurden geändert. 1 bleibt wie bisher. 1: "),
        "{note}"
    );
    assert!(note.contains("Bis 22 mm geht es"), "{note}");
    assert_eq!(outcome.value["joints"].as_array().unwrap().len(), 7);
    let level = 7.0 * 178_978.6 + 40_000.0;
    assert!((taken(s) - level).abs() < 1.0, "{}", taken(s));
    for joint in s.joints() {
        let is_last = joint.params["width"] == json!(20.0);
        assert!(is_last || joint.params["width"] == json!(90.0));
        assert_eq!(joint.params["length"], json!(50.0));
        assert_eq!(
            joint.params["tenon_direction"],
            if is_last { "axis" } else { "flat" }
        );
    }

    // Once more there is only the last one, by its pair and the other way round. The others are told, and nothing is a step.
    let changed = s.document();
    let again = run_err(
        s,
        "joint.tenon",
        json!({"guest": host, "host": all[8], "tenon_direction": "flat", "existing": "change"}),
    );
    assert!(
        matches!(&again, CommandError::Refused(why) if why.de.contains("Bis 22 mm")),
        "{again:?}"
    );
    let same = run(s, "joint.tenon", line(json!({"play": 0})));
    assert!(
        same.notes[0]
            .de
            .contains("8 Zapfen haben diese Werte schon."),
        "{same:?}"
    );
    assert_eq!(s.document(), changed);
    run(s, "edit.undo", json!({}));
    assert_eq!(s.document().state, before.state);

    let kept = run_err(
        s,
        "joint.tenon",
        json!({"elements": all, "tenon_direction": "flat"}),
    );
    assert!(
        matches!(&kept, CommandError::Refused(why) if why.de.contains("„vorhandene=ändern“")),
        "{kept:?}"
    );
    let nothing = run_err(s, "joint.tenon", line(json!({})));
    assert!(matches!(&nothing, CommandError::BadParameter { name, .. } if name == "existing"));
    let none = json!({"elements": all[1..], "length": 40, "existing": "change"});
    assert!(matches!(
        run_err(s, "joint.tenon", none),
        CommandError::Refused(_)
    ));
    assert_eq!(s.document().state, before.state);
}

/// The volumes of all timbers with this name.
fn volumes(session: &mut Session, name: &str) -> Vec<f64> {
    session.wait_idle();
    let own = session
        .elements()
        .into_iter()
        .filter(|own| own.name == name);
    let ids: Vec<u64> = own.map(|own| own.id).collect();
    ids.into_iter().map(|id| volume(session, id)).collect()
}

/// The tenons of older carports go along their braces, those of older timber-framed walls are square to the sill. They stay so
/// when the drawing is changed, copied and mirrored, whatever new ones get.
#[test]
fn older_carports_and_walls_keep_the_tenons_of_their_braces() {
    let carport =
        json!({"start": [0, 0, 0], "length": 3000, "depth": 3000, "height": 2300, "overhang": 0});
    let wall = json!({"points": [[0, 0, 0], [4400, 0, 0]]});
    // Neither change is one of the braces.
    let cases = [
        ("canopy", carport, "Kopfband", 4, "axis", "overhang_front"),
        ("timberwall", wall, "Strebe", 2, "square", "rail_height"),
    ];
    for (kind, made, name, count, direction, other) in cases {
        let create = format!("{kind}.create");
        let mut session = real();
        run(&mut session, &create, made.clone());
        let new = volumes(&mut session, name);

        let mut session = real();
        let s = &mut session;
        let mut older = made;
        older["tenon_direction"] = json!(direction);
        // Named, as they are the only ones that an older file knows.
        let (value, usual) = if kind == "canopy" {
            ("tenon", 80)
        } else {
            ("pins", 20)
        };
        older[value] = json!(usual);
        run(s, &create, older);
        let all: Vec<u64> = s.elements().iter().map(|own| own.id).collect();
        let was = volumes(s, name);
        assert_eq!((was.len(), new.len()), (count, count), "{kind}");
        assert!((was[0] - new[0]).abs() > 1000.0, "{kind}: {was:?} {new:?}");
        // Files from before the choice do not name it, and neither does this one.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("older.frato");
        run(s, "file.save", json!({"path": path}));
        let mut package = newest().load::<Value>(&path).unwrap().package;
        // Before version 8 a wall made holes only, at exactly the same places.
        if kind == "timberwall" {
            for joint in package.document["model"]["joints"].as_array_mut().unwrap() {
                if joint["params"]["fastener"]["parts"]["kind"] == "peg" {
                    joint["params"]["fastener"]["parts"]["kind"] = json!("bore");
                }
            }
            Format::new(&[Ok, Ok, Ok, Ok, Ok])
                .save(&path, &package)
                .unwrap();
        }
        let file = package.document;
        for new in ["tenon_direction", "brace_tenon", "thinner_pins"] {
            assert!(!file.to_string().contains(new), "{kind}: {new}");
        }
        run(s, "file.open", json!({"path": path}));
        assert!(version_of(s).1 < 7, "{kind}");
        for (is, was) in volumes(s, name).into_iter().zip(&was) {
            assert!((is - was).abs() < 1e-3, "{kind} opened: {is} {was}");
        }
        let edit = format!("{kind}.edit");
        let copy = json!({"elements": all, "by": [0, 20_000, 0]});
        let mirror =
            json!({"elements": all, "point": [0, -5000, 0], "normal": [0, 1, 0], "copy": true});
        let steps = [
            (edit.as_str(), json!({other: 110}), 1),
            ("modify.copy", copy, 2),
            (edit.as_str(), json!({kind: 2, other: 130}), 2),
            ("modify.mirror", mirror, 3),
        ];
        for (command, params, times) in steps {
            run(s, command, params);
            let is = volumes(s, name);
            assert_eq!(is.len(), times * count, "{kind} {command}");
            let same = |own: &f64| was.iter().any(|was| (own - was).abs() < 1e-3);
            assert!(is.iter().all(same), "{kind} {command}: {is:?} {was:?}");
            assert!(s.fasteners().unwrap().iter().all(|item| !matches!(
                item.hardware,
                Hardware::Fastener {
                    kind: frato_timber::FastenerKind::Peg,
                    ..
                }
            )));
        }
        if kind == "timberwall" {
            let filled = run(s, &edit, json!({"timberwall":1, "pins":20}));
            assert!(filled.notes.iter().any(|note| note.en.contains("existing")));
            assert!(!s.fasteners().unwrap().is_empty());
        }
    }
}

/// Two rows of two posts 140 thick, and at each post one brace 100 x 100 at 45 degrees. Both its tenons are 40 x 70 x 80 along the
/// brace, 224,000 mm³, and 40 · 55 · (98.995 - 27.5) = 157,288.9 with a level mortise.
#[test]
fn a_carport_makes_its_braces_anew_with_another_direction_of_the_tenons() {
    let mut session = real();
    let s = &mut session;
    let made =
        json!({"start": [0, 0, 0], "length": 3000, "depth": 3000, "height": 2300, "overhang": 0});
    run(s, "canopy.create", made);
    let level = volumes(s, "Kopfband");
    assert_eq!(level.len(), 4);
    run(s, "canopy.edit", json!({"tenon_direction": "axis"}));
    for (is, was) in volumes(s, "Kopfband").into_iter().zip(&level) {
        assert!(
            (is - was - 2.0 * (224_000.0 - 157_288.9)).abs() < 1.0,
            "{is} {was}"
        );
    }
    let version = version_of(s).1;
    assert!(version < 7);
    // Also without a tenon the recipe is one that 0.6.0 would read wrong.
    run(
        s,
        "canopy.edit",
        json!({"tenon": 0, "tenon_direction": "flat"}),
    );
    assert_eq!(version_of(s).1, 7);
}

/// The lengths of all tenons whose guest has this name, in steps of 1 mm.
fn lengths(session: &Session, name: &str) -> Vec<f64> {
    let named: Vec<u64> = session
        .elements()
        .into_iter()
        .filter(|own| own.name == name)
        .map(|own| own.id)
        .collect();
    let joints = session.joints().into_iter();
    let own = joints.filter(|own| own.params.get("tenon_direction").is_some());
    let own = own.filter(|own| named.contains(&own.elements[0]));
    own.map(|own| own.params["length"].as_f64().unwrap())
        .collect()
}

/// 80 along a brace at 45 degrees go 80 sin 45 = 56.6 deep, so a tenon with a level mortise is 55 deep if nobody says it. From both
/// sides of a post of 120 that leaves 120 - 2 · 55 = 10, in one of 100 only (100 - 10) / 2 = 45 go.
#[test]
fn a_tenon_under_a_slanting_timber_is_as_deep_as_it_was_if_nobody_says_it() {
    let carport =
        json!({"start": [0, 0, 0], "length": 6000, "depth": 3000, "height": 2300, "overhang": 0});
    // Two rows of three posts. Only at the middle ones are there braces on both sides: 8 braces with 16 tenons, 4 of them there.
    for (more, posts, most, least) in [
        (json!({}), 80.0, 55.0, 55.0),
        (json!({"post_width": 120}), 80.0, 55.0, 55.0),
        (json!({"post_width": 100}), 80.0, 55.0, 45.0),
        (json!({"tenon_direction": "square"}), 80.0, 55.0, 55.0),
        // Whoever names a length means both.
        (json!({"tenon": 60}), 60.0, 60.0, 60.0),
        (json!({"tenon": 80, "post_width": 200}), 80.0, 80.0, 80.0),
        (
            json!({"tenon_direction": "axis", "post_width": 200}),
            80.0,
            80.0,
            80.0,
        ),
    ] {
        let mut made = carport.clone();
        let more_of = more.as_object().unwrap().clone();
        made.as_object_mut().unwrap().extend(more_of);
        let mut s = real();
        run(&mut s, "canopy.create", made);
        assert_eq!(lengths(&s, "Pfosten"), [posts; 6], "{more}");
        let braces = lengths(&s, "Kopfband");
        let short = braces.iter().filter(|own| **own == least).count();
        let of_short = if most == least { 16 } else { 4 };
        assert_eq!((braces.len(), short), (16, of_short), "{more}: {braces:?}");
        assert!(
            braces.iter().all(|own| [least, most].contains(own)),
            "{more}: {braces:?}"
        );
        assert_eq!(findings(&mut s), json!([]), "{more}");
    }

    let mut s = real();
    run(&mut s, "canopy.create", carport);
    run(&mut s, "canopy.edit", json!({"tenon": 50}));
    assert_eq!(lengths(&s, "Pfosten"), [50.0; 6]);
    assert_eq!(lengths(&s, "Kopfband"), [50.0; 16]);

    for (degrees, direction, length) in [
        (45.0, "flat", 55.0),
        (45.0, "square", 55.0),
        (45.0, "axis", 80.0),
        (90.0, "flat", 80.0),
    ] {
        let mut s = real();
        let [post, brace] = AS_IT_IS.brace(&mut s, degrees, [100.0, 140.0]);
        let asked = json!({"guest": brace, "host": post, "tenon_direction": direction});
        run(&mut s, "joint.tenon", asked);
        let is = |s: &Session| s.joints()[0].params["length"].as_f64().unwrap();
        assert_eq!(is(&s), length, "{degrees} {direction}");
        // Emptied, a length that was named is the usual one again.
        for (named, found) in [(json!(40), 40.0), (json!(null), length)] {
            let edit = json!({"joint": s.joints()[0].id, "params": {"length": named}});
            run(&mut s, "joint.edit", edit);
            assert_eq!(is(&s), found, "{degrees} {direction}");
        }
    }
}

fn findings(session: &mut Session) -> Value {
    run(session, "model.check", json!({})).value["findings"].clone()
}

/// A beam 120 high with a timber on it and one below it, tenons as long as these.
fn from_both_sides(s: &mut Session, above: f64, below: f64, is_above_first: bool) -> [u64; 3] {
    let host = beam(s, [0.0, 0.0, 0.0], [2000.0, 0.0, 0.0], 140.0, 120.0);
    let mut both = [(120.0, 1120.0, above), (-1000.0, 0.0, below)];
    if !is_above_first {
        both.reverse();
    }
    let [a, b] = both.map(|(from, to, length)| {
        let guest = beam(s, [1000.0, 0.0, from], [1000.0, 0.0, to], 140.0, 140.0);
        let tenon = json!({"guest": guest, "host": host, "length": length});
        run(s, "joint.tenon", tenon);
        guest
    });
    [host, a, b]
}

/// In a beam of 120 two mortises of 55 leave 10 mm between them, two of 56 only 8.
#[test]
fn changed_tenons_leave_wood_to_the_others_in_the_same_timber() {
    let few = "weniger als 10 mm";
    for (first, second, length, is_changed) in [
        (40.0, 40.0, 55.0, true),
        (40.0, 40.0, 56.0, false),
        // On the way there it would be 80 + 55 or 55 + 80, but only the end counts.
        (80.0, 30.0, 55.0, true),
        (30.0, 80.0, 55.0, true),
    ] {
        let mut session = real();
        let s = &mut session;
        let all = from_both_sides(s, first, second, first > second);
        let line = json!({"elements": all, "existing": "change", "length": length});
        let is = |s: &Session| {
            let joints = s.joints().into_iter();
            joints
                .map(|own| own.params["length"].as_f64().unwrap())
                .collect::<Vec<_>>()
        };
        let before = is(s);
        if is_changed {
            run(s, "joint.tenon", line);
            assert_eq!(is(s), [length; 2], "{first} {second}");
        } else {
            let why = run_err(s, "joint.tenon", line);
            assert!(
                matches!(&why, CommandError::Refused(why) if why.de.contains(few)),
                "{why:?}"
            );
            assert_eq!(is(s), before);
        }
    }

    // One alone is told and changed all the same: 120 - 70 - 40 = 10, with 75 it is 5.
    let mut session = real();
    let s = &mut session;
    from_both_sides(s, 40.0, 40.0, true);
    let joint = s.joints()[0].id;
    for (length, is_told) in [(70, false), (75, true)] {
        let edit = json!({"joint": joint, "params": {"length": length}});
        let notes = run(s, "joint.edit", edit).notes;
        assert_eq!(
            notes.iter().any(|note| note.de.contains(few)),
            is_told,
            "{notes:?}"
        );
        assert_eq!(s.joints()[0].params["length"], json!(f64::from(length)));
    }

    // The tenon that the beam has itself begins at its end. A mortise 120 long, in the middle of a timber of 140 that stands flush with
    // that end, leaves 10 mm to it, one of 122 only 9.
    let mut session = real();
    let s = &mut session;
    let rail = beam(s, [0.0, 0.0, 0.0], [2000.0, 0.0, 0.0], 140.0, 140.0);
    let post = beam(s, [-140.0, 0.0, -500.0], [-140.0, 0.0, 500.0], 140.0, 140.0);
    let upper = beam(s, [0.0, 0.0, 140.0], [0.0, 0.0, 1140.0], 140.0, 140.0);
    run(s, "joint.tenon", json!({"guest": rail, "host": post}));
    let long = json!({"guest": upper, "host": rail, "thickness": 110});
    run(s, "joint.tenon", long);
    let mut line = json!({"elements": [rail, upper], "existing": "change", "thickness": 120});
    run(s, "joint.tenon", line.clone());
    line["thickness"] = json!(122);
    let why = run_err(s, "joint.tenon", line);
    assert!(
        matches!(&why, CommandError::Refused(why) if why.de.contains(few)),
        "{why:?}"
    );
}
