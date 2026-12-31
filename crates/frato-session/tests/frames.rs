//! Free-standing frames: posts and purlins with braces, and bolts where rafters lie on purlins.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use common::*;
use frato_command::{CommandError, CommandHost, Outcome};
use frato_geom::DVec3;
use frato_session::Session;
use serde_json::{Value, json};

fn german(outcome: &Outcome) -> Vec<&str> {
    outcome.notes.iter().map(|note| note.de.as_str()).collect()
}

fn named(session: &mut Session, name: &str, [from, to]: [[f64; 3]; 2], [w, h]: [f64; 2]) -> u64 {
    let drawn = json!({"start": from, "end": to, "width": w, "height": h, "name": name});
    made(&run(session, "beam.create", drawn), "element")
}

/// A purlin 140 x 240 along X from `from` to `to`, its underside at 2250, on posts 140 x 140 with their
/// axes at x = 0, 3000 and 6000.
fn row(session: &mut Session, from: f64, to: f64) -> (u64, [u64; 3]) {
    let purlin = [[from, -70.0, 2250.0], [to, -70.0, 2250.0]];
    let purlin = named(session, "Pfette", purlin, [140.0, 240.0]);
    let posts = [0.0, 3000.0, 6000.0].map(|x| {
        let post = [[x - 70.0, -70.0, 0.0], [x - 70.0, -70.0, 2250.0]];
        named(session, "Pfosten", post, [140.0, 140.0])
    });
    (purlin, posts)
}

#[test]
fn braces_report_the_posts_left_under_an_askew_purlin() {
    let (mut s, _) = Fake::session();
    let straight = named(
        &mut s,
        "South",
        [[0., 0., 2000.], [6000., 0., 2000.]],
        [140., 180.],
    );
    let skew = named(
        &mut s,
        "North",
        [[0., 4500., 2000.], [6000., 4540., 2000.]],
        [140., 180.],
    );
    let post = |s: &mut Session, x, y| named(s, "Post", [[x, y, 0.], [x, y, 2000.]], [140., 140.]);
    let south = post(&mut s, 3000., 0.);
    let north = post(&mut s, 3000., 4520.);
    let braces = |ids| json!({"elements": ids, "leg": 700});
    let out = run(
        &mut s,
        "joint.brace",
        braces([straight, skew, south, north]),
    );
    // Two sides of the south post only. The north purlin turns atan(40 / 6000) = 0.382 degrees.
    assert_eq!(out.value["elements"].as_array().unwrap().len(), 2);
    let tells = |en: &str, de: &str| {
        en.contains("askew")
            && en.contains("0.38°")
            && en.contains("modify.rotate")
            && de.contains("schief zueinander")
            && de.contains("0,38°")
            && de.contains("drehen")
    };
    assert!(
        out.notes
            .iter()
            .any(|m| m.de.contains(&format!("#{north} Post")) && tells(&m.en, &m.de)),
        "{:?}",
        out.notes
    );
    let west = post(&mut s, 1500., 4510.);
    let east = post(&mut s, 4500., 4530.);
    let CommandError::Refused(why) =
        run_err(&mut s, "joint.brace", braces([skew, west, north, east]))
    else {
        panic!()
    };
    assert!(
        tells(&why.en, &why.de) && !why.en.contains("none of the chosen posts"),
        "{why:?}"
    );
}

#[test]
fn one_command_braces_every_corner_with_room_for_it() {
    let (mut session, _) = Fake::session();
    let (purlin, posts) = row(&mut session, -600.0, 6600.0);
    let all = [&[purlin][..], &posts].concat();
    // To the axis of a brace of 100 x 100 the outer edge lies 50 * sqrt 2 = 70.7 further out. Beside the
    // outer posts the purlin goes on for 600 - 70 = 530, and the tenon goes no further than the brace, so there is enough
    // for legs of 459.3. The axis is 700 * sqrt 2 = 989.95 long. A tenon 70 wide goes on for 35 + its depth / sqrt 2: with 80
    // deep 91.57 at both ends, together 1173.09. In the middle post two meet, there they are 65 deep, which is 10.61 less.
    // Tenons of the usual 55 go on for 73.89 everywhere, together 1137.73, and leave 30 of the middle post.
    let mut braces = json!({"elements": all, "measure": "axis", "language": "de"});
    let told = german(&run(&mut session, "joint.brace", braces.clone())).join(" ");
    assert!(
        told.contains("1137,8 mm lang") && !told.contains("statt"),
        "{told}"
    );
    run(&mut session, "edit.undo", json!({}));
    braces["tenon"] = json!(80);
    let out = run(&mut session, "joint.brace", braces.clone());
    let middle = posts[1];
    assert_eq!(
        german(&out),
        [
            "4 Kopfbänder wurden angelegt, 100 × 100 mm, 1162,5 bis 1173,1 mm lang zu sägen."
                .to_owned(),
            format!(
                "Die Zapfen in #{middle} Pfosten sind 65 mm lang statt 80, damit sie sich nicht treffen."
            ),
            format!(
                "2 Ecken bleiben frei: zum Beispiel neben #{} Pfosten endet #{purlin} Pfette nach 530 mm, nötig sind 770,7 mm; bis 455 mm Schenkel passt es.",
                posts[0]
            ),
        ]
    );
    assert!(session.joints().iter().all(|joint| joint.issue.is_none()));
    let elements = session.elements();
    let made: Vec<_> = elements.iter().filter(|e| e.name == "Kopfband").collect();
    assert_eq!(made.len(), 4);
    // The second time each of these corners has one.
    let state = fingerprint(&session);
    let Err(CommandError::Refused(why)) = session.execute("joint.brace", &braces) else {
        panic!();
    };
    assert!(
        why.de.contains("4 Ecken haben schon ein Kopfband"),
        "{}",
        why.de
    );
    assert_eq!(fingerprint(&session), state);
}

#[test]
fn a_brace_can_have_tenons_square_to_post_and_purlin() {
    let (mut session, _) = Fake::session();
    let (purlin, posts) = row(&mut session, -600.0, 6600.0);
    let braces = json!({"elements": [posts[0], purlin], "measure": "axis", "leg": 520,
        "tenon": 80, "tenon_direction": "square", "language": "de"});
    // The axis is 520 * sqrt 2 = 735.39 long. A tenon 60 wide and 80 long at 45 degrees adds
    // (70 + 80) / sqrt 2 = 106.07 at each end, one along the brace just its 80.
    let out = run(&mut session, "joint.brace", braces);
    let told = |out: &Outcome, long: &str| {
        let told = german(out).join(" ");
        assert!(told.contains(long), "{told}");
    };
    // 670 × sqrt(2) = 947.523..., rounded up to saw.
    told(&out, "947,6 mm");
    let brace = out.value["elements"][0].as_u64().unwrap();
    let joint = |session: &Session, at: usize| {
        let joints = session.joints();
        let ours = joints
            .iter()
            .filter(|joint| joint.elements.contains(&brace));
        let joint = ours.into_iter().nth(at).unwrap();
        assert!(joint.issue.is_none(), "{:?}", joint.issue);
        (joint.id, joint.params["width"].as_f64().unwrap())
    };
    // The 60 were worked out when the brace was made and stay, also where 70 have room.
    for (direction, width) in [("axis", 60.0), ("square", 60.0)] {
        for at in 0..2 {
            let other =
                json!({"joint": joint(&session, at).0, "params": {"tenon_direction": direction}});
            run(&mut session, "joint.edit", other);
            assert_eq!(joint(&session, at).1, width, "{direction}");
        }
    }
    let wide = json!({"joint": joint(&session, 1).0, "params": {"width": 70}});
    let out = run(&mut session, "joint.edit", wide);
    told(
        &out,
        "Zapfen 61 statt 70 breit, mehr gibt das Holz nicht her.",
    );
    // Along the brace there is room for the 70 that were given.
    let ids: Vec<u64> = session.joints().iter().map(|joint| joint.id).collect();
    for joint in ids {
        let other = json!({"joint": joint, "params": {"tenon_direction": "axis"}});
        run(&mut session, "joint.edit", other);
    }
    assert_eq!(joint(&session, 1).1, 70.0);
}

/// Along its brace a tenon 80 long at 45 degrees goes 80 / sqrt 2 = 56.6 deep: 23.4 of a purlin 80 high stay, less than a third.
/// With a level mortise the length is the depth: 60 of 80 leave 20.
#[test]
fn a_brace_says_what_its_tenon_leaves_of_a_thin_purlin() {
    for (direction, tenon, stays) in [("axis", 80, "23,4"), ("flat", 60, "20")] {
        let (mut session, _) = Fake::session();
        let purlin = [[0.0, 0.0, 2000.0], [3000.0, 0.0, 2000.0]];
        let purlin = named(&mut session, "Pfette", purlin, [100.0, 80.0]);
        let post = [[0.0, 0.0, 0.0], [0.0, 0.0, 2000.0]];
        let post = named(&mut session, "Pfosten", post, [100.0, 100.0]);
        let braces = json!({"elements": [post, purlin], "leg": 600, "tenon": tenon,
            "tenon_direction": direction, "language": "de"});
        let told = german(&run(&mut session, "joint.brace", braces)).join(" ");
        let left = format!("Hinter dem Zapfenloch bleiben von #{purlin} Pfette {stays} von 80 mm.");
        assert!(told.contains(&left), "{told}");
    }
}

#[test]
fn braces_go_only_where_they_are_wanted() {
    // The purlin stands out by 1430 beside the outer posts, so there is room at all six corners, two of
    // them outside of the row.
    let cases = [
        (json!({}), 6, 2),
        (json!({"sides": "inner"}), 4, 0),
        (json!({"towards": [1, 0, 0]}), 3, 1),
        (json!({"towards": [-1, 0, 0], "sides": "inner"}), 2, 0),
    ];
    for (wanted, count, count_outside) in cases {
        let (mut session, _) = Fake::session();
        let (purlin, posts) = row(&mut session, -1500.0, 7500.0);
        // A sill below the posts and a rafter over the purlin have corners as well, but no heads.
        let sill = [[-1500.0, -70.0, -140.0], [7500.0, -70.0, -140.0]];
        let sill = named(&mut session, "Schwelle", sill, [140.0, 140.0]);
        let rafter = [[1500.0, -500.0, 2400.0], [1500.0, 3000.0, 2800.0]];
        let rafter = named(&mut session, "Sparren", rafter, [80.0, 200.0]);
        let mut params = wanted.clone();
        params["elements"] = json!([&[purlin, sill, rafter][..], &posts].concat());
        let out = run(&mut session, "joint.brace", params);
        let made = out.value["elements"].as_array().unwrap();
        let is_outside = |id: &&Value| {
            let place = session.place(id.as_u64().unwrap()).unwrap();
            place.low[0] < 0.0 || place.high[0] > 6000.0
        };
        let outside = made.iter().filter(is_outside).count();
        assert_eq!((made.len(), outside), (count, count_outside), "{wanted}");
    }
    // Two timbers alone are braced wherever they meet, here at the foot.
    let (mut session, _) = Fake::session();
    let sill = named(&mut session, "", [[0.0; 3], [3000.0, 0.0, 0.0]], [140.0; 2]);
    let post = [[1000.0, 0.0, 140.0], [1000.0, 0.0, 2000.0]];
    let post = named(&mut session, "", post, [140.0; 2]);
    let out = run(
        &mut session,
        "joint.brace",
        json!({"elements": [sill, post]}),
    );
    assert_eq!(out.value["elements"].as_array().map(Vec::len), Some(2));
    let other = named(
        &mut session,
        "",
        [[0.0, 900.0, 0.0], [900.0; 3]],
        [100.0; 2],
    );
    let apart = json!({"elements": [sill, other]});
    assert!(matches!(
        run_err(&mut session, "joint.brace", apart),
        CommandError::Refused(_)
    ));
}

#[test]
fn one_command_bolts_every_crossing_and_copies_take_their_bolts_along() {
    let (mut session, _) = Fake::session();
    let (purlin, posts) = row(&mut session, -600.0, 6600.0);
    let second = [[-600.0, 2930.0, 2250.0], [6600.0, 2930.0, 2250.0]];
    let second = named(&mut session, "Pfette", second, [140.0, 240.0]);
    // Rafters 80 x 200 with their axes at x = 0, 900 and 1800. The first one is over a post.
    let rafters = [0.0, 900.0, 1800.0].map(|x| {
        let rafter = [[x + 40.0, -500.0, 2490.0], [x + 40.0, 3500.0, 2490.0]];
        named(&mut session, "Sparren", rafter, [80.0, 200.0])
    });
    let all = [&[purlin, second][..], &posts, &rafters].concat();
    // 200 + 240 + 20.55 make 480. A screw of 8 goes 48 into the purlin: 260.
    let bolts = json!({"elements": all, "diameter": 12});
    let out = run(&mut session, "fastener.crossings", bolts.clone());
    let post = posts[0];
    assert_eq!(
        german(&out),
        [
            "5 Bolzen wurden gesetzt: M12 × 480 mm.".to_owned(),
            format!(
                "1 Kreuzung bleibt frei: Für die Mutter ist kein Platz, dort sitzt #{post} Pfosten."
            ),
            "Holzschrauben brauchen keine Mutter: denselben Befehl noch einmal mit art=holzschraube geben."
                .to_owned(),
        ]
    );
    // A length that is not enough: the thread takes 6 x 8 = 48 behind the 200 of the rafter.
    let short = json!({"elements": all, "kind": "screw", "length": 200});
    let short = run_err(&mut session, "fastener.crossings", short);
    let CommandError::Refused(why) = &short else {
        panic!("{short:?}");
    };
    let enough = "Länge reicht es nicht bis in #1 Pfette: nötig sind mindestens 248 mm, die nächste übliche Länge ist 260 mm.";
    assert!(why.de.contains(enough), "{}", why.de);
    // A pin has to get more than 1 into the purlin behind the 200, and a bore is not sold.
    for (kind, said, is_least) in [
        (
            "dowel",
            "nötig sind mindestens 202 mm, die nächste übliche Länge ist 220 mm.",
            202,
        ),
        ("bore", "nötig sind mindestens 202 mm.", 202),
    ] {
        let of = |length: i32| json!({"elements": [purlin, rafters[0]], "kind": kind, "length": length, "diameter": 12});
        let short = run_err(&mut session, "fastener.crossings", of(is_least - 1));
        let CommandError::Refused(why) = &short else {
            panic!("{short:?}");
        };
        assert!(why.de.ends_with(said), "{}", why.de);
        run(&mut session, "fastener.crossings", of(is_least));
        let set = session.joints().pop().unwrap();
        assert!(set.issue.is_none(), "{set:?}");
        run(&mut session, "edit.undo", json!({}));
    }
    let screws = json!({"elements": all, "kind": "screw"});
    let out = run(&mut session, "fastener.crossings", screws);
    assert_eq!(
        german(&out),
        [
            "1 Holzschraube wurde gesetzt: 8 × 260 mm.",
            "5 Kreuzungen haben schon ein Verbindungsmittel."
        ]
    );
    let state = fingerprint(&session);
    let again = run_err(&mut session, "fastener.crossings", bolts);
    assert!(matches!(again, CommandError::Refused(_)), "{again:?}");
    assert_eq!(fingerprint(&session), state);

    // Both bolts of a rafter come along with every copy of it.
    let copied = json!({"elements": [rafters[1]], "by": [300, 0, 0], "count": 2});
    run(&mut session, "modify.copy", copied);
    let divided = json!({"elements": [rafters[2]], "from": [0, 0, 0], "to": [900, 0, 0], "parts": 3,
        "last": true});
    run(&mut session, "modify.divide", divided);
    let items = session.fasteners().unwrap();
    let places = items.iter().map(|item| item.frame.origin().x.round());
    let mut places: Vec<f64> = places.collect();
    places.sort_by(f64::total_cmp);
    let expected = [0.0, 900.0, 1200.0, 1500.0, 1800.0, 2100.0, 2400.0, 2700.0];
    let expected: Vec<f64> = expected.into_iter().flat_map(|x| [x, x]).collect();
    assert_eq!(places, expected);
}

#[test]
fn several_joints_are_released_at_once_by_number_or_by_kind() {
    let (mut session, _) = Fake::session();
    let purlins = [0.0, 3000.0].map(|y| {
        let purlin = [[0.0, y, 0.0], [5000.0, y, 0.0]];
        named(&mut session, "Pfette", purlin, [140.0, 240.0])
    });
    let rafters = [1000.0, 2000.0, 3000.0].map(|x| {
        let rafter = [[x, -500.0, 240.0], [x, 3500.0, 240.0]];
        named(&mut session, "Sparren", rafter, [80.0, 200.0])
    });
    let all = [&purlins[..], &rafters].concat();
    // Four screws, joints 1 to 4, and two bolts, 5 and 6.
    for (kind, count) in [("screw", 2), ("bolt", 3)] {
        let some = [&purlins[..], &rafters[..count]].concat();
        let some = json!({"elements": some, "kind": kind});
        run(&mut session, "fastener.crossings", some);
    }
    let left = |session: &Session| -> Vec<u64> {
        let joints = session.joints().into_iter().map(|joint| joint.id);
        joints.collect()
    };
    let before = left(&session);
    let [first, second, third, fourth, fifth, sixth] = before[..] else {
        panic!("{before:?}");
    };
    let is = |ids: &[u64]| Some(ids.to_vec());
    let near = [purlins[0], purlins[1], rafters[0]];
    let cases = [
        (
            json!({"joint": second}),
            is(&[first, third, fourth, fifth, sixth]),
        ),
        (
            json!({"joints": format!("{first}-{third}")}),
            is(&[fourth, fifth, sixth]),
        ),
        (
            json!({"joints": format!("#{sixth}; {first}")}),
            is(&[second, third, fourth, fifth]),
        ),
        // A range takes what there is of it, and a kind the others leave alone.
        (
            json!({"joints": format!("{fourth} - 900")}),
            is(&[first, second, third]),
        ),
        (
            json!({"joints": "1-900", "kind": "bolt"}),
            is(&[first, second, third, fourth]),
        ),
        (
            json!({"elements": all, "kind": "screw"}),
            is(&[fifth, sixth]),
        ),
        (json!({"elements": near, "kind": "screw"}), None),
        // Nothing of it goes if one number is wrong.
        (json!({"joints": format!("{first};900")}), is(&before)),
        (json!({"joints": "900-901"}), is(&before)),
        (json!({"joints": "1-"}), is(&before)),
        (json!({"joints": " "}), is(&before)),
        (json!({"joint": first, "elements": all}), is(&before)),
        (json!({"elements": all}), is(&before)),
        (json!({"elements": all, "kind": "rod"}), is(&before)),
        (json!({"kind": "screw"}), is(&before)),
        (json!({}), is(&before)),
    ];
    for (given, expected) in cases {
        let done = session.execute("joint.delete", &given);
        let now = left(&session);
        match expected {
            Some(expected) => assert_eq!(now, expected, "{given}"),
            None => assert_eq!(now.len(), 4, "two screws hold one rafter: {given}"),
        }
        let gone = before.len() - now.len();
        assert_eq!(done.is_ok(), gone > 0, "{given}");
        if gone > 1 {
            let told = format!("{gone} Verbindungen gelöst.");
            assert_eq!(german(&done.unwrap()), [told], "{given}");
        }
        if gone > 0 {
            run(&mut session, "edit.undo", json!({}));
        }
        assert_eq!(left(&session), before, "one step back: {given}");
    }
    // What is chosen stands for the timbers where a kind is told.
    run(&mut session, "edit.select", json!({"elements": near}));
    run(&mut session, "joint.delete", json!({"kind": "screw"}));
    assert_eq!(left(&session).len(), 4);
}

#[test]
fn a_pitch_turns_a_level_beam_up_and_keeps_its_length() {
    let (mut session, _) = Fake::session();
    let pitch = std::f64::consts::FRAC_PI_6;
    let mut rafter = json!({"start": [100, 0, 2400], "end": [100, 2000, 2400], "pitch": pitch});
    let id = made(&run(&mut session, "beam.create", rafter.clone()), "element");
    // 2000 cos 30 = 1732.05 in plan and 2000 sin 30 = 1000 up.
    let end = DVec3::from_array(session.place(id).unwrap().end);
    let expected = DVec3::new(100.0, 3_000_000.0_f64.sqrt(), 3400.0);
    assert!((end - expected).length() < 1e-6, "{end}");
    rafter["end"] = json!([100, 2000, 2500]);
    let refused = run_err(&mut session, "beam.create", rafter);
    assert!(
        matches!(refused, CommandError::BadParameter { .. }),
        "{refused:?}"
    );
}

#[test]
fn one_end_of_every_timber_goes_to_a_point() {
    let (mut session, _) = Fake::session();
    let posts = [[0.0, 481.0, 2731.0], [900.0, -20.0, 1000.0]].map(|[x, foot, head]| {
        named(
            &mut session,
            "",
            [[x, 0.0, foot], [x, 0.0, head]],
            [140.0; 2],
        )
    });
    let to = json!({"elements": posts, "end": "start", "to": [77, 55, 0]});
    run(&mut session, "modify.length", to.clone());
    let ends = posts.map(|id| {
        let place = session.place(id).unwrap();
        (place.start, place.end)
    });
    let expected = [
        ([0.0, 0.0, 0.0], [0.0, 0.0, 2731.0]),
        ([900.0, 0.0, 0.0], [900.0, 0.0, 1000.0]),
    ];
    assert_eq!(ends, expected);
    // Nothing is left to do, and a timber never ends up with less than nothing.
    let state = fingerprint(&session);
    assert_eq!(
        run(&mut session, "modify.length", to.clone()).notes.len(),
        1
    );
    let mut beyond = to.clone();
    beyond["to"] = json!([0, 0, 1000]);
    let refused = run_err(&mut session, "modify.length", beyond);
    assert!(matches!(refused, CommandError::Refused(_)), "{refused:?}");
    let mut both = to;
    both["by"] = json!(5);
    let refused = run_err(&mut session, "modify.length", both);
    assert!(
        matches!(refused, CommandError::BadParameter { .. }),
        "{refused:?}"
    );
    assert_eq!(fingerprint(&session), state);
}

/// A post is as long as it was fitted: its purlin lies at 2300, and it does not matter whether the post was drawn too short,
/// right, or through the purlin and beyond. The same for a purlin that was fitted between two posts: drawn 560 long it
/// has no room for a leg of 600, at 800 it has.
#[test]
fn braces_go_to_the_finished_ends_of_a_timber() {
    let mut found = Vec::new();
    for top in [2250.0, 2300.0, 2600.0] {
        let (mut s, _) = Fake::session();
        let purlin = [[-2000.0, -70.0, 2300.0], [2000.0, -70.0, 2300.0]];
        let purlin = named(&mut s, "Pfette", purlin, [140.0, 200.0]);
        let post = [[-70.0, -70.0, 0.0], [-70.0, -70.0, top]];
        let post = named(&mut s, "Pfosten", post, [140.0, 140.0]);
        run(&mut s, "joint.trim", json!({"guest": post, "host": purlin}));
        let braces = json!({"elements": [purlin, post], "leg": 600});
        let out = run(&mut s, "joint.brace", braces);
        let made: Vec<u64> = serde_json::from_value(out.value["elements"].clone()).unwrap();
        assert_eq!(made.len(), 2, "drawn up to {top}: {:?}", german(&out));
        let places = made.iter().map(|id| s.place(*id).unwrap());
        found.push(
            places
                .map(|place| (place.low, place.high))
                .collect::<Vec<_>>(),
        );
    }
    assert_eq!([&found[0], &found[2]], [&found[1]; 2]);

    let (mut s, _) = Fake::session();
    let posts = [0.0, 940.0].map(|x| {
        let post = [[x, -70.0, 0.0], [x, -70.0, 2600.0]];
        named(&mut s, "Pfosten", post, [140.0, 140.0])
    });
    let rail = [[140.0, -70.0, 1800.0], [700.0, -70.0, 1800.0]];
    let rail = named(&mut s, "Riegel", rail, [140.0, 140.0]);
    run(
        &mut s,
        "joint.trim",
        json!({"guest": rail, "host": posts[1]}),
    );
    let braces = json!({"elements": [posts[0], rail], "leg": 600});
    let out = run(&mut s, "joint.brace", braces);
    assert_eq!(out.value["elements"].as_array().map(Vec::len), Some(2));
}

/// The purlin is cut askew: at its underside it ends at x = 500, at its axis at 700. The post ends at x = 70, so a leg of
/// 600 at 45 degrees goes to 670 and hangs in the air with its upper end, while the axis has room for 630. 500 - 70 = 430
/// is the longest leg.
#[test]
fn a_brace_lies_on_wood_with_its_whole_end() {
    for tenon in [0, 80] {
        let (mut s, _) = Fake::session();
        let purlin = [[-2000.0, -70.0, 2300.0], [1400.0, -70.0, 2300.0]];
        let purlin = named(&mut s, "Pfette", purlin, [140.0, 200.0]);
        let post = [[-70.0, -70.0, 0.0], [-70.0, -70.0, 2600.0]];
        let post = named(&mut s, "Pfosten", post, [140.0, 140.0]);
        run(&mut s, "joint.trim", json!({"guest": post, "host": purlin}));
        let cut = json!({"elements": [purlin], "point": [500, 0, 2300], "normal": [1, 0, -2], "keep": [0, 0, 2300]});
        run(&mut s, "joint.plane_cut", cut);
        let brace = |leg: u32| json!({"elements": [post, purlin], "leg": leg, "towards": [1, 0, 0], "tenon": tenon});
        for leg in [600, 435] {
            let CommandError::Refused(why) = run_err(&mut s, "joint.brace", brace(leg)) else {
                panic!("{leg}");
            };
            assert!(why.de.contains("bis 430 mm Schenkel passt es"), "{why:?}");
        }
        let out = run(&mut s, "joint.brace", brace(430));
        assert_eq!(out.value["elements"].as_array().map(Vec::len), Some(1));
    }
}

/// The nose of a tenon along the brace, 80 long and 70 wide, lies (80 + 35) / √2 = 81.3 further along the purlin than where the axis of the
/// brace meets it, 100 / √2 = 70.7 before the end of the leg. So a leg of 600 takes 610.6 of the purlin: 605 are not enough,
/// and 590 is the longest leg in steps of 5. With a level mortise it stays within the 600.
#[test]
fn the_tenon_of_a_brace_does_not_come_out_at_the_end_of_the_purlin() {
    let frame = |end: f64| {
        let (mut s, _) = Fake::session();
        let purlin = [[-2000.0, -70.0, 2300.0], [end, -70.0, 2300.0]];
        let purlin = named(&mut s, "Pfette", purlin, [140.0, 200.0]);
        let post = [[-140.0, -70.0, 0.0], [-140.0, -70.0, 2300.0]];
        let post = named(&mut s, "Pfosten", post, [140.0, 140.0]);
        (s, purlin, post)
    };
    let brace = |s: &Session, [post, purlin]: [u64; 2], leg: u32| {
        assert_eq!(s.joints().len(), 0);
        json!({"elements": [post, purlin], "leg": leg, "towards": [1, 0, 0], "tenon": 80, "tenon_direction": "axis"})
    };
    let (mut s, purlin, post) = frame(600.0);
    let mut params = brace(&s, [post, purlin], 600);
    params["tenon_direction"] = json!("flat");
    run(&mut s, "joint.brace", params);
    let (mut s, purlin, post) = frame(605.0);
    for leg in [600, 595] {
        let params = brace(&s, [post, purlin], leg);
        let CommandError::Refused(why) = run_err(&mut s, "joint.brace", params) else {
            panic!("{leg}");
        };
        for part in [
            "kommt der Zapfen am Ende heraus",
            "bis 590 mm Schenkel passt es",
        ] {
            assert!(why.de.contains(part), "{why:?}");
        }
    }
    let params = brace(&s, [post, purlin], 590);
    run(&mut s, "joint.brace", params);

    // One that is there says it when its purlin gets shorter, and once.
    let (mut s, purlin, post) = frame(1000.0);
    let params = brace(&s, [post, purlin], 600);
    run(&mut s, "joint.brace", params);
    let mut shorten = |to: f64| {
        let params = json!({"elements": [purlin], "end": "end", "length": 2000.0 + to});
        let out = run(&mut s, "modify.length", params);
        german(&out).join(" ")
    };
    let told = "am Ende ihres Balkens herauskommen, um bis zu 5,6 mm";
    for (to, is_told) in [(611.0, false), (605.0, true), (605.0, false)] {
        let says = shorten(to);
        assert_eq!(says.contains(told), is_told, "{to}: {says}");
    }
}
