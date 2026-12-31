//! Fasteners on plans. The paper values follow from the building: two timbers, 1000 long and 200 high, lie one behind
//! the other from Y = 0 to 100 and from 100 to 200.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)] // test helpers

mod solid;

use std::collections::BTreeMap;
use std::sync::Arc;

use frato_drawing::{
    Arrangement, ByHand, Clip, Dimensions, Direction, Drilled, Edits, FastenerLook, FastenerShape,
    FastenersMeasured, LineKind, NoRoom, PlanFastener, PlanFasteners, PlanInput, PlanPart,
    PlanView, SeenPlan, Sheet, SheetSettings, Thing,
};
use frato_geom::{DVec2, DVec3};
use solid::building::beam;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn lying(id: u64, y: f64) -> PlanPart {
    let mut part = beam(
        ("T", "Timber"),
        v(0.0, y, 0.0),
        v(1000.0, y + 100.0, 200.0),
        DVec3::X,
    );
    part.id = id;
    part
}

/// A fastener with these ends in a joint of the parts 1 and 2.
fn own(joint: u64, shape: FastenerShape, text: &str, ends: [DVec3; 2]) -> PlanFastener {
    PlanFastener {
        joint,
        line: 0,
        shape,
        diameter: 16.0,
        ends,
        seats: Vec::new(),
        joins: vec![1, 2],
        wood: Vec::new(),
        part: None,
        text: text.into(),
    }
}

/// One along Y through both.
fn through(joint: u64, shape: FastenerShape, text: &str, x: f64) -> PlanFastener {
    let ends = [v(x, -20.0, 100.0), v(x, 220.0, 100.0)];
    PlanFastener {
        wood: wood(1.0),
        ..own(joint, shape, text, ends)
    }
}

/// What begins 20 before the first timber goes into both, 100 thick each, if 1 mm of thickness takes so much of its length.
fn wood(each: f64) -> Vec<Drilled> {
    let own = [(1, 20.0, 120.0), (2, 120.0, 220.0)];
    let own = own.map(|(part, from, to)| Drilled {
        part,
        from: from * each,
        to: to * each,
    });
    own.to_vec()
}

fn input(direction: Direction, items: Vec<PlanFastener>) -> PlanInput {
    let mut view = PlanView::new(direction);
    view.dimensions = Dimensions::None;
    PlanInput {
        name: "Plan".into(),
        parts: vec![lying(1, 0.0), lying(2, 100.0)],
        views: vec![view],
        fasteners: PlanFasteners {
            items: items.into_iter().map(Arc::new).collect(),
            look: Some(FastenerLook::Symbol),
            ..PlanFasteners::default()
        },
        ..PlanInput::default()
    }
}

fn at_scale(input: &PlanInput, scale: f64) -> Sheet {
    let settings = SheetSettings::default();
    let seen = SeenPlan::new(Arc::new(input.clone()), settings.language).unwrap();
    seen.at_scale(&settings, scale).unwrap()
}

/// The things of a kind of key, such as `/fastener/`, with their numbers.
fn things<'a>(sheet: &'a Sheet, piece: &str) -> Vec<(usize, &'a Thing)> {
    let all = sheet.things.iter().enumerate();
    all.filter(|(_, thing)| thing.key.contains(piece)).collect()
}

fn size(points: &[DVec2]) -> DVec2 {
    let low = points.iter().fold(DVec2::MAX, |low, p| low.min(*p));
    points.iter().fold(DVec2::MIN, |high, p| high.max(*p)) - low
}

/// The sizes of the lines of all signs, and how many fillings they have.
fn sign(sheet: &Sheet) -> (Vec<(LineKind, DVec2)>, usize) {
    let own = things(sheet, "/fastener/");
    let is_own = |thing: Option<u32>| {
        let mut own = own.iter();
        own.any(|(index, _)| thing.is_some_and(|thing| thing as usize == *index))
    };
    let lines = sheet.lines.iter().filter(|line| is_own(line.thing));
    let lines = lines.map(|line| (line.kind, size(&line.points))).collect();
    let fills = sheet.fills.iter().filter(|fill| is_own(fill.thing));
    (lines, fills.count())
}

#[test]
fn each_fastener_has_its_sign_from_the_front_and_from_the_side() {
    use FastenerShape::{Bolt, Dowel, Hole, Screw};
    use LineKind::{Centre, Edge, Hidden};
    let slant = [v(300.0, -20.0, 100.0), v(300.0, -20.0, 100.0)];
    let along = 240.0 * std::f64::consts::FRAC_1_SQRT_2;
    let slant = [slant[0], slant[1] + v(along, along, 0.0)];
    let side = |x: f64| vec![(Centre, DVec2::new(x, 0.0))];
    let arm = |r: f64| 2.0 * (r + 0.4);
    let crossed = |d: f64| {
        let arms = [DVec2::new(arm(d / 2.0), 0.0), DVec2::new(0.0, arm(d / 2.0))];
        arms.map(|arm| (Edge, arm)).to_vec()
    };
    let round = |d: f64| vec![(Edge, DVec2::splat(d))];
    let with_cross = |d: f64| [round(d), crossed(d)].concat();
    let straight = |shape| through(1, shape, "", 500.0);
    // 240 are 24 mm at 1:10, and the axis goes 1 mm on at each end; a screw has a tip instead. 16 are 1.6 mm, at 1:50
    // the least circle of 1.2 mm is wider. Slanting by 45 degrees 240 are 16.97 mm long.
    let cases = [
        (straight(Bolt), Direction::Front, 10.0, with_cross(1.6), 0),
        (straight(Bolt), Direction::Front, 50.0, with_cross(1.2), 0),
        (straight(Screw), Direction::Front, 10.0, crossed(1.6), 0),
        (straight(Dowel), Direction::Front, 10.0, round(1.6), 8),
        (straight(Hole), Direction::Front, 10.0, round(1.6), 0),
        (straight(Bolt), Direction::Right, 10.0, side(26.0), 0),
        (straight(Screw), Direction::Right, 10.0, side(25.0), 1),
        (
            straight(Dowel),
            Direction::Right,
            10.0,
            vec![(Hidden, DVec2::new(24.0, 0.0)); 2],
            0,
        ),
        (
            own(1, Bolt, "", slant),
            Direction::Front,
            10.0,
            side(along / 10.0 + 2.0),
            0,
        ),
    ];
    for (own, direction, scale, wanted, fills) in cases {
        let what = format!("{:?} {direction:?} 1:{scale}", own.shape);
        let sheet = at_scale(&input(direction, vec![own]), scale);
        let (lines, filled) = sign(&sheet);
        assert_eq!((lines.len(), filled), (wanted.len(), fills), "{what}");
        for (line, wanted) in lines.iter().zip(&wanted) {
            assert_eq!(line.0, wanted.0, "{what}");
            assert!(line.1.distance(wanted.1) < 0.01, "{what}: {line:?}");
        }
    }
    // Head and nut are strokes over 0.75 of the diameter to each side: 2.4 mm. The nut has a second one of 0.55 of that.
    let mut bolt = straight(Bolt);
    bolt.seats = vec![0.0, 200.0];
    let (lines, _) = sign(&at_scale(&input(Direction::Right, vec![bolt]), 10.0));
    let strokes = lines.iter().filter(|line| line.0 == Edge);
    let strokes: Vec<f64> = strokes.map(|line| line.1.y).collect();
    assert_eq!(strokes.len(), 3);
    let wanted = [2.4, 2.4, 1.32];
    assert!(
        strokes
            .iter()
            .zip(wanted)
            .all(|(y, own)| (y - own).abs() < 0.01),
        "{strokes:?}"
    );
}

#[test]
fn a_fastener_behind_a_timber_it_does_not_join_is_left_out() {
    let bolt = through(1, FastenerShape::Bolt, "M16×240", 500.0);
    let mut plan = input(Direction::Front, vec![bolt]);
    // The third one lies before the others and hides them.
    plan.parts.push(lying(3, -200.0));
    let sheet = at_scale(&plan, 10.0);
    assert_eq!(things(&sheet, "/fasten").len(), 0);
    // From the side it stands beside the axis.
    plan.views[0].direction = Direction::Right;
    let sheet = at_scale(&plan, 10.0);
    assert_eq!(things(&sheet, "/fastener/").len(), 1);
}

#[test]
fn equal_fasteners_next_to_each_other_have_one_label() {
    let screw = |joint: u64, x: f64| through(joint, FastenerShape::Screw, "8×240", x);
    let labels = |items: Vec<PlanFastener>| {
        let sheet = at_scale(&input(Direction::Front, items), 10.0);
        assert_eq!(sheet.omitted, 0);
        let own = things(&sheet, "/fastening/").into_iter();
        let own = own.map(|(_, thing)| (thing.key.clone(), thing.text.clone(), thing.also.len()));
        own.collect::<Vec<_>>()
    };
    let said = |key: &str, text: &str, also: usize| (key.to_owned(), text.to_owned(), also);
    let six = |x: f64| screw(4, 100.0 + 60.0 * x);
    let field = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0].map(six).to_vec();
    assert_eq!(
        labels(field),
        [said("front/fastening/j4/screw", "6× 8×240", 0)]
    );
    // Other parts are another group. 50 are 5 mm on the paper, 700 are 70.
    let other = |x: f64| PlanFastener {
        joins: vec![1],
        wood: wood(1.0).into_iter().take(1).collect(),
        ..screw(5, x)
    };
    let near = vec![screw(4, 100.0), other(150.0)];
    assert_eq!(
        labels(near),
        [said("front/fastening/j4/screw", "2× 8×240", 1)]
    );
    // Both lie in a row on the first timber, as far from each other as they like. If they share none they stay two.
    let far = vec![screw(4, 100.0), other(800.0)];
    assert_eq!(
        labels(far),
        [said("front/fastening/j4/screw", "2× 8×240", 1)]
    );
    let of = |part: u64, joint: u64, x: f64| PlanFastener {
        joins: vec![part],
        wood: (wood(1.0).into_iter().filter(|own| own.part == part)).collect(),
        ..screw(joint, x)
    };
    let wanted = [
        said("front/fastening/j4/screw", "8×240", 0),
        said("front/fastening/j5/screw", "8×240", 0),
    ];
    assert_eq!(labels(vec![of(1, 4, 100.0), of(2, 5, 800.0)]), wanted);
    let row = [100.0, 500.0, 900.0].map(|x| screw(4, x)).to_vec();
    assert_eq!(
        labels(row),
        [said("front/fastening/j4/screw", "3× 8×240", 0)]
    );
    // Two places of one joint under one label. At a smaller scale they are one place, so the key does not count them.
    let ends = [100.0, 120.0, 900.0].map(|x| screw(4, x)).to_vec();
    assert_eq!(
        labels(ends),
        [said("front/fastening/j4/screw", "3× 8×240", 0)]
    );
    // Two labels of one kind are known by the first line of each, here the fourth, and that of another kind by the kind. One is
    // called the same when it is the only one.
    let bolt = through(4, FastenerShape::Bolt, "M16×240", 450.0);
    let fourth = PlanFastener {
        line: 3,
        ..of(2, 4, 800.0)
    };
    let fifth = PlanFastener {
        line: 4,
        ..of(2, 4, 810.0)
    };
    let two = vec![bolt, of(1, 4, 100.0), fifth, fourth];
    let wanted = [
        said("front/fastening/j4/bolt", "M16×240", 0),
        said("front/fastening/j4/screw", "8×240", 0),
        said("front/fastening/j4/screw.4", "2× 8×240", 0),
    ];
    let mut found = labels(two.clone());
    found.sort();
    assert_eq!(found, wanted);
    assert_eq!(labels(two[2..].to_vec()), wanted[2..]);
}

/// The sum of the numbers before `×` with those that have none.
fn sum(labels: &[String]) -> usize {
    let count = |own: &String| own.split_once("× ").map_or(1, |own| own.0.parse().unwrap());
    labels.iter().map(count).sum()
}

#[test]
fn boards_on_rafters_have_a_label_for_each_of_which_there_are_fewer() {
    // Rafters along Y at each 600, boards along X at each 200, and two screws at each crossing: a row on each board and one
    // on each rafter. The fewer of both give the labels.
    for (rafters, boards) in [(5_u32, 3_u32), (3, 5)] {
        let mut plan = input(Direction::Top, Vec::new());
        plan.parts.clear();
        let long = DVec2::new(600.0 * f64::from(rafters), 200.0 * f64::from(boards));
        for at in 0..rafters {
            let x = 600.0 * f64::from(at);
            let (from, to) = (v(x, 0.0, 0.0), v(x + 80.0, long.y, 100.0));
            let mut part = beam(("S", "Rafter"), from, to, DVec3::Y);
            part.id = u64::from(100 + at);
            plan.parts.push(part);
        }
        for at in 0..boards {
            let y = 200.0 * f64::from(at);
            let (from, to) = (v(0.0, y, 100.0), v(long.x, y + 150.0, 124.0));
            let mut part = beam(("B", "Board"), from, to, DVec3::X);
            part.id = u64::from(200 + at);
            plan.parts.push(part);
        }
        for number in 0..rafters * boards {
            let (rafter, board) = (number % rafters, number / rafters);
            let at = DVec2::new(600.0 * f64::from(rafter), 200.0 * f64::from(board));
            for y in [30.0, 120.0] {
                let ends = [124.0, 64.0].map(|z| v(at.x + 40.0, at.y + y, z));
                let joint = u64::from(number + 1);
                let mut screw = own(joint, FastenerShape::Screw, "5×60", ends);
                screw.joins = vec![u64::from(100 + rafter), u64::from(200 + board)];
                plan.fasteners.items.push(Arc::new(screw));
            }
        }
        let sheet = at_scale(&plan, 10.0);
        let labels = things(&sheet, "/fastening/").into_iter();
        let labels: Vec<String> = labels.map(|(_, own)| own.text.clone()).collect();
        assert_eq!(labels.len(), 3, "{labels:?}");
        assert_eq!(sum(&labels), 30, "{labels:?}");
    }
}

#[test]
fn a_section_counts_what_it_shows() {
    let bolt = |joint: u64, x: f64, z: f64| {
        let ends = [v(x, -20.0, z), v(x, 220.0, z)];
        own(joint, FastenerShape::Bolt, "M16×240", ends)
    };
    // The one at the far end is put in from the other side.
    let turned = |mut own: PlanFastener| {
        own.ends.reverse();
        own
    };
    let pair = [(3, 40.0), (3, 160.0)].map(|(joint, z)| bolt(joint, 3000.0, z));
    let truss = [
        &[turned(bolt(1, 200.0, 40.0)), bolt(2, 5800.0, 40.0)],
        &pair[..],
    ]
    .concat();
    let rows = |x: [f64; 3]| [50.0, 150.0].map(|z| x.map(|x| bolt(1, x, z))).concat();
    // Along the timbers. The bolt at the far end lies behind the lower one of the pair.
    let across = (DVec3::X, Direction::Right);
    // And from above, through the upper row.
    let level = (DVec3::Z, Direction::Top);
    let cases = [
        ("the middle of a truss", truss, across, 3000.0, "2× M16×240"),
        (
            "a pair of three",
            rows([1000.0, 1300.0, 1600.0]),
            across,
            1300.0,
            "2× M16×240",
        ),
        (
            "a row of three",
            rows([1000.0, 1300.0, 1600.0]),
            level,
            150.0,
            "3× M16×240",
        ),
    ];
    for (what, items, (normal, direction), at, wanted) in cases {
        let mut plan = input(direction, items);
        for (part, y) in plan.parts.iter_mut().zip([0.0, 100.0]) {
            let id = part.id;
            let to = v(6000.0, y + 100.0, 200.0);
            *part = beam(("T", "Timber"), v(0.0, y, 0.0), to, DVec3::X);
            part.id = id;
        }
        let mut view = PlanView::section(direction, normal * at, None).unwrap();
        view.dimensions = Dimensions::None;
        plan.views = vec![view];
        let sheet = at_scale(&plan, 10.0);
        let labels = things(&sheet, "/fastening/").into_iter();
        let labels: Vec<&str> = labels.map(|(_, own)| own.text.as_str()).collect();
        assert_eq!(labels, [wanted], "{what}");
    }
}

/// The bodies of bolts reach beyond the timber. It alone is measured, unless there is none.
#[test]
fn overall_sizes_are_those_of_the_timber() {
    // 1000 x 200 x 200 of timber, and a bolt that is 20 longer on both sides.
    let body = || {
        let mut part = beam(
            ("", "M16"),
            v(492.0, -20.0, 92.0),
            v(508.0, 220.0, 108.0),
            DVec3::Y,
        );
        part.size = "M16×240".into();
        part.id = 9;
        part
    };
    let drawn = |parts: Vec<PlanPart>, look: Option<FastenerLook>, clip: Option<Clip>| {
        let mut plan = input(
            Direction::Top,
            vec![through(1, FastenerShape::Bolt, "M16×240", 500.0)],
        );
        plan.views[0].dimensions = Dimensions::default();
        plan.views[0].clip = clip;
        plan.fasteners.look = look;
        if look.is_none() {
            plan.fasteners.items.clear();
        }
        plan.parts = parts;
        let sheet = at_scale(&plan, 10.0);
        let own = sheet.things.iter();
        let own = own.filter(|own| own.key.starts_with("top/") && own.text.parse::<f64>().is_ok());
        let mut own: Vec<String> = own.map(|own| own.text.clone()).collect();
        own.sort_unstable();
        own.dedup();
        (own, sheet)
    };
    let timber = || vec![lying(1, 0.0), lying(2, 100.0)];
    // A piece of the view around the bolt: its values still count from the edge of the timber, so to
    // the axes of both it is 50 and 150.
    let piece = Clip {
        at: v(500.0, 0.0, 0.0),
        low: DVec2::new(-200.0, -60.0),
        high: DVec2::new(200.0, 260.0),
        is_round: false,
        is_detail: false,
    };
    for (clip, wanted) in [(None, ["200", "1000"]), (Some(piece), ["50", "150"])] {
        let (bare, _) = drawn(timber(), None, clip);
        for own in wanted {
            assert!(bare.contains(&own.into()), "{own}: {bare:?}");
        }
        for look in [
            None,
            Some(FastenerLook::Symbol),
            Some(FastenerLook::True),
            Some(FastenerLook::None),
        ] {
            let (own, sheet) = drawn([timber(), vec![body()]].concat(), look, clip);
            assert_eq!(own, bare, "{look:?}");
            assert_eq!(sheet.omitted, 0, "{look:?}");
        }
    }
    let (alone, _) = drawn(vec![body()], None, None);
    assert!(alone.contains(&"240".into()), "{alone:?}");
}

#[test]
fn a_label_goes_far_off_before_it_is_left_out_and_then_is_named() {
    // 30 boards of 30, so 3 on the paper: between their edges is no room for a label. The bolt lies 45 from the edge of
    // them all, and a label usually stands no farther off than 32.
    let bolt = PlanFastener {
        ends: [v(500.0, -20.0, 465.0), v(500.0, 220.0, 465.0)],
        ..through(1, FastenerShape::Bolt, "M16×240", 500.0)
    };
    let mut plan = input(Direction::Front, vec![bolt]);
    plan.parts.clear();
    for at in 0..30_i32 {
        let low = 30.0 * f64::from(at);
        let (from, to) = (v(0.0, 0.0, low), v(1000.0, 200.0, low + 30.0));
        let mut part = beam(("B", "Board"), from, to, DVec3::X);
        part.id = if at == 15 {
            1
        } else {
            100 + u64::from(at.unsigned_abs())
        };
        plan.parts.push(part);
    }
    plan.parts.push(PlanPart {
        id: 2,
        ..lying(2, 200.0)
    });
    let sheet = at_scale(&plan, 10.0);
    assert_eq!((sheet.omitted, sheet.without_room.len()), (0, 0));
    let is_label = |text: &&frato_drawing::Text| text.content == "M16×240";
    assert_eq!(sheet.texts.iter().filter(is_label).count(), 1);
    // Bolts of different length close together, so that no two share a label.
    let crowd = |count: u32| {
        let bolt = |own: u32| {
            let x = 400.0 + 200.0 * f64::from(own) / f64::from(count);
            let text = format!("M16×{}", 240 + own);
            through(u64::from(own) + 1, FastenerShape::Bolt, &text, x)
        };
        input(Direction::Front, (0..count).map(bolt).collect())
    };
    // The first ones close in the others. Only the scale can help where it is given.
    let plan = crowd(60);
    let settings = SheetSettings::default();
    let seen = SeenPlan::new(Arc::new(plan), settings.language).unwrap();
    let fixed = seen.at_scale(&settings, 10.0).unwrap();
    let free = seen.on(&settings).unwrap();
    for (sheet, advice) in [
        (fixed, "größeren Maßstab wählen"),
        (free, "größeres Blatt wählen"),
    ] {
        assert!(sheet.omitted > 3, "{advice}");
        assert_eq!(sheet.omitted, sheet.without_room.len(), "{advice}");
        let mut names = sheet.all_without_room(settings.language);
        names.truncate(3);
        let is_written = |name: &String| sheet.texts.iter().any(|text| text.content == *name);
        assert!(!names.iter().any(is_written), "{names:?}");
        let note = format!(
            "ohne Platz: {} und {} weitere – {advice}",
            names.join(", "),
            sheet.omitted - 3
        );
        let said = sheet.texts.iter().map(|text| text.content.as_str());
        let said: Vec<&str> = said.filter(|text| text.contains("ohne Platz")).collect();
        assert_eq!(said, [note]);
    }
    // Where a view has labels only as far as there is room, one line says how many bolts go without.
    let mut plan = crowd(60);
    plan.views[0].numbers_if_room = true;
    let sheet = at_scale(&plan, 10.0);
    let labels = things(&sheet, "/fastening/").into_iter();
    let labels = labels.filter(|(_, own)| !own.text.is_empty()).count();
    assert!((1..60).contains(&labels), "{labels}");
    assert_eq!((sheet.omitted, sheet.unlabelled), (0, 60 - labels));
    let note = format!("Verbindungsmittel ohne Beschriftung: {}", 60 - labels);
    assert!(
        sheet.texts.iter().any(|text| text.content == note),
        "{note}"
    );
}

#[test]
fn a_change_by_hand_goes_to_every_label_that_holds_what_it_knows() {
    let change = |key: &str, also: &[&str], is_hidden: bool| ByHand {
        key: format!("front/fastening/{key}/bolt"),
        also: also
            .iter()
            .map(|key| format!("front/fastening/{key}/bolt"))
            .collect(),
        by: DVec2::new(if is_hidden { 0.0 } else { 10.0 }, 0.0),
        is_hidden,
        ..ByHand::default()
    };
    let hidden = |key: &str, also: &[&str]| change(key, also, true);
    // The bolts lie next to each other. Equal ones have one label, others not.
    let [same, other] = ["M16×300", "M12×300"];
    let one = |is_hidden, moved| vec![("j1", "3× M16×300", is_hidden, moved)];
    let two = |is_hidden| {
        vec![
            ("j1", "2× M16×300", is_hidden, 0.0),
            ("j2", "M12×300", is_hidden, 0.0),
        ]
    };
    let cases = [
        (same, vec![], one(false, 0.0)),
        // Whatever the change knows of the row, all of it is hidden, and never a part of the sum.
        (same, vec![hidden("j2", &[])], one(true, 0.0)),
        (same, vec![hidden("j9", &["j2"])], one(true, 0.0)),
        // Two rows that became one.
        (
            same,
            vec![change("j1", &[], false), hidden("j2", &[])],
            one(true, 10.0),
        ),
        // One that became two.
        (other, vec![hidden("j1", &["j2"])], two(true)),
        (other, vec![hidden("j9", &[])], two(false)),
    ];
    for (text, changes, wanted) in cases {
        let bolt = |joint: u64, text: &str, x: f64| through(joint, FastenerShape::Bolt, text, x);
        let items = vec![
            bolt(1, same, 300.0),
            bolt(1, same, 340.0),
            bolt(2, text, 380.0),
        ];
        let plan = input(Direction::Front, items);
        let settings = SheetSettings::default();
        let seen = SeenPlan::new(Arc::new(plan), settings.language).unwrap();
        let arrangement = Arrangement::of(&seen.at_scale(&settings, 10.0).unwrap());
        let edits = Edits {
            changes: &changes,
            ..Edits::default()
        };
        let sheet = seen.arranged(&settings, &arrangement, &edits).unwrap();
        let own = things(&sheet, "/fastening/").into_iter();
        let own = own.map(|(_, own)| {
            (
                own.key.clone(),
                own.text.clone(),
                own.is_hidden,
                own.moved.x,
            )
        });
        let own: Vec<_> = own.collect();
        let wanted = wanted.into_iter().map(|(key, text, is_hidden, moved)| {
            (
                format!("front/fastening/{key}/bolt"),
                text.to_owned(),
                is_hidden,
                moved,
            )
        });
        assert_eq!(own, wanted.collect::<Vec<_>>(), "{changes:?}");
        let is_unknown = changes
            .iter()
            .any(|own| own.key.ends_with("j9/bolt") && own.also.is_empty());
        assert_eq!(sheet.asleep.len(), usize::from(is_unknown), "{changes:?}");
    }
}

#[test]
fn distances_come_from_the_axes() {
    let row = [70.0, 130.0, 190.0].map(|x| through(1, FastenerShape::Bolt, "M16", x));
    let mut plan = input(Direction::Front, row.to_vec());
    let mut texts = |measured| {
        plan.fasteners.measured = measured;
        let sheet = at_scale(&plan, 5.0);
        let own = things(&sheet, "/distances/").into_iter();
        let own = own.filter(|(_, thing)| !thing.text.is_empty() && thing.within.is_some());
        let mut own: Vec<String> = own.map(|(_, thing)| thing.text.clone()).collect();
        own.sort_unstable();
        own
    };
    // 70 from the end, and then 60 and 60. They stand in the middle of the 200, with 100 on both sides.
    assert_eq!(texts(FastenersMeasured::No), Vec::<String>::new());
    assert_eq!(
        texts(FastenersMeasured::All),
        ["100", "100", "60", "60", "70"]
    );
    assert_eq!(
        texts(FastenersMeasured::Groups),
        ["100", "100", "120", "70"]
    );
    // From above one sees both timbers beside each other, and the same line serves both.
    let row = [70.0, 130.0, 190.0].map(|x| through(1, FastenerShape::Bolt, "M16", x));
    let mut plan = input(Direction::Top, row.to_vec());
    plan.fasteners.measured = FastenersMeasured::All;
    let sheet = at_scale(&plan, 5.0);
    let own = things(&sheet, "/distances/").into_iter();
    let own = own.filter(|(_, thing)| !thing.key.contains("/j"));
    assert_eq!(own.count(), 1);
    // Four times 50 are 40 mm on the paper, or 10: too few for the sum, and the sheet says so.
    let row = [100.0, 150.0, 200.0, 250.0, 300.0];
    let row = row.map(|x| through(1, FastenerShape::Bolt, "M16", x));
    let mut plan = input(Direction::Front, row.to_vec());
    plan.fasteners.measured = FastenersMeasured::All;
    let whole = "4 × 50 = 200";
    for (scale, text) in [(5.0, whole), (20.0, "4 × 50")] {
        let sheet = at_scale(&plan, scale);
        let own = things(&sheet, "/distances/").into_iter();
        assert_eq!(own.filter(|(_, thing)| thing.text == text).count(), 1);
        let lost = sheet.without_room.contains(&NoRoom::Value(whole.into()));
        assert_eq!(lost, text != whole, "{:?}", sheet.without_room);
    }
}

#[test]
fn a_slanting_fastener_is_measured_where_one_sees_it_meet_the_wood() {
    // It goes 1 along X with each 1 along Y, and begins 20 before the timbers at X = 180. So it goes into the first one at
    // X = 200, from that into the second one at 300, and comes out at 400.
    let ends = [v(180.0, -20.0, 100.0), v(420.0, 220.0, 100.0)];
    let bolt = PlanFastener {
        wood: wood(std::f64::consts::SQRT_2),
        ..own(1, FastenerShape::Bolt, "M16", ends)
    };
    let cases = [
        (Direction::Front, ["200", "300"]),
        (Direction::Top, ["200", "300"]),
        // Where it comes out of each. The first one lies behind the second one, but both begin and end together.
        (Direction::Back, ["300", "400"]),
    ];
    for (direction, wanted) in cases {
        let mut plan = input(direction, vec![bolt.clone()]);
        plan.fasteners.measured = FastenersMeasured::All;
        let sheet = at_scale(&plan, 5.0);
        let own = things(&sheet, "/distances/").into_iter();
        let own = own.filter(|(_, thing)| !thing.text.is_empty() && thing.within.is_some());
        let own: Vec<String> = own.map(|(_, thing)| thing.text.clone()).collect();
        assert_eq!(own, wanted, "{direction:?}");
    }
}

#[test]
fn distances_have_the_same_keys_from_both_sides() {
    let keys = |direction: Direction, left_out: usize| {
        let items = [150.0, 300.0, 500.0].map(|x| through(1, FastenerShape::Bolt, "M16", x));
        let mut items = items.to_vec();
        items[1].line = 1;
        items[2].joint = 2;
        items.drain(..left_out);
        let mut plan = input(direction, items);
        plan.fasteners.measured = FastenersMeasured::All;
        let sheet = at_scale(&plan, 5.0);
        let own = things(&sheet, "/distances/").into_iter();
        let own = own.map(|(_, thing)| {
            let (_, key) = thing.key.split_once('/').unwrap();
            (key.to_owned(), thing.text.clone())
        });
        // Of two equal timbers either can have the line.
        let own: BTreeMap<String, String> = own.filter(|own| !own.1.is_empty()).collect();
        own
    };
    let front = keys(Direction::Front, 0);
    // The last one lies in the middle: from the start.
    assert_eq!(front["distances/e1-/j1.1/low"], "150");
    assert_eq!(front["distances/e1-/j1.1/j1.2"], "150");
    assert_eq!(front["distances/e1-/j1.2/j2.1"], "200");
    assert_eq!(keys(Direction::Back, 0), front);
    // The second one is called the same when the first one is gone.
    let rest = keys(Direction::Front, 1);
    assert_eq!(rest["distances/e1-/j1.2/low"], "300");
    assert_eq!(rest["distances/e1-/j1.2/j2.1"], "200");
    assert_eq!(keys(Direction::Back, 1), rest);
}

#[test]
fn a_view_or_a_joint_has_its_own_way() {
    let items = vec![
        through(1, FastenerShape::Bolt, "M16", 100.0),
        through(2, FastenerShape::Bolt, "M20", 800.0),
    ];
    let mut plan = input(Direction::Front, items);
    let drawn = |plan: &PlanInput| {
        let sheet = at_scale(plan, 10.0);
        let is_there = |key: &str| {
            let thing = sheet.things.iter().find(|thing| thing.key == key);
            thing.is_some_and(|thing| !thing.is_hidden && thing.low != thing.high)
        };
        [
            "fastener/j1",
            "fastening/j1/bolt",
            "fastener/j2",
            "fastening/j2/bolt",
        ]
        .map(|key| is_there(&format!("front/{key}")))
    };
    assert_eq!(drawn(&plan), [true; 4]);
    let looks = |all: &[(&str, FastenerLook)]| -> BTreeMap<String, FastenerLook> {
        let all = all.iter().map(|(key, look)| ((*key).to_owned(), *look));
        all.collect()
    };
    plan.fasteners.looks = looks(&[("front/fastener/j1", FastenerLook::None)]);
    assert_eq!(drawn(&plan), [false, false, true, true]);
    // Those left out are still there to be found.
    let sheet = at_scale(&plan, 10.0);
    assert!(things(&sheet, "/fastener/j1")[0].1.is_hidden);
    plan.fasteners.looks = looks(&[
        ("front", FastenerLook::None),
        ("front/fastener/j1", FastenerLook::Symbol),
    ]);
    assert_eq!(drawn(&plan), [true, true, false, false]);
    // Without a word about them the plan is the one it was before they were known.
    plan.fasteners.looks.clear();
    plan.fasteners.look = None;
    let before = PlanInput {
        fasteners: PlanFasteners::default(),
        ..plan.clone()
    };
    assert_eq!(at_scale(&plan, 10.0), at_scale(&before, 10.0));
}

#[test]
fn covered_pieces_of_a_sheathing_row_go_but_keep_one_key() {
    use frato_drawing::{FixingRow, PlanFixing};

    let mut plan = input(Direction::Front, Vec::new());
    // A post from 400 to 600 stands in front of the sheet at y = 0. Of a row from
    // 100 to 900 we see 300 on each side, or 15 on paper at 1:20.
    let mut post = beam(
        ("P", "Post"),
        v(400.0, -200.0, 0.0),
        v(600.0, -100.0, 200.0),
        DVec3::Z,
    );
    post.id = 3;
    plan.parts.push(post);
    let row = |key: &str, a: f64, b: f64| FixingRow {
        sheet: 1,
        key: format!("fixing/e1/{key}"),
        outward: -DVec3::Y,
        ends: [a, b].map(|x| v(x, 0.0, 100.0)),
        on_site: false,
    };
    plan.fixings.push(PlanFixing {
        text: "Staples".into(),
        site_text: None,
        rows: vec![
            row("edge-1", 100.0, 900.0),
            row("edge-2", 500.0, 500.0),
            row("edge-3", 800.0, 800.0),
        ],
    });
    let sheet = at_scale(&plan, 20.0);
    let rows = things(&sheet, "/fixing/e1/edge-");
    assert_eq!(rows.len(), 2);
    for (index, thing) in rows {
        let own = sheet
            .lines
            .iter()
            .filter(|line| line.thing == u32::try_from(index).ok());
        let lengths: Vec<_> = own.map(|line| size(&line.points).length()).collect();
        let wanted = match thing.key.as_str() {
            "front/fixing/e1/edge-1" => 15.0,
            "front/fixing/e1/edge-3" => 1.6, // Both arms of the cross.
            _ => 0.0,
        };
        assert_eq!(lengths.len(), 2);
        assert!(lengths.iter().all(|length| (length - wanted).abs() < 0.01));
    }
}
