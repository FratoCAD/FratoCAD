//! Railings along an edge that stay railings, through the public interface; clashes on the real kernel. How the timbers are
//! laid out is tested in `frato-stair`.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::sync::Arc;

use common::*;
use frato_command::{CommandError, CommandHost, ConstructionView, ElementView, Outcome};
use frato_geom::DVec3;
use frato_session::{KernelGeometry, Session, UsualRailings};
use serde_json::{Value, json};

fn with(mut params: Value, more: Value) -> Value {
    let more = more.as_object().unwrap().clone();
    params.as_object_mut().unwrap().extend(more);
    params
}

fn railings(session: &Session) -> Vec<ConstructionView> {
    let all = session.constructions().into_iter();
    all.filter(|c| c.kind == "railing").collect()
}

fn named(session: &Session, name: &str) -> Vec<ElementView> {
    let all = session.elements().into_iter();
    all.filter(|e| e.name == name && e.group.starts_with("Umwehrung"))
        .collect()
}

fn texts(outcome: &Outcome) -> Vec<&str> {
    outcome.notes.iter().map(|note| note.de.as_str()).collect()
}

fn german(error: CommandError) -> String {
    match error {
        CommandError::BadParameter { message, .. }
        | CommandError::NotAvailable(message)
        | CommandError::Refused(message) => message.de,
        CommandError::Unknown(id) => id,
    }
}

fn state(session: &mut Session) -> impl PartialEq + std::fmt::Debug + use<> {
    session.wait_idle();
    (drawn(session), session.joints(), session.constructions())
}

/// A stair up to 2700 that ends at 3420, 1000 wide with its strings, and a floor of 262 over it with an opening.
///
/// Without a place the opening is the one that the program names.
fn house(s: &mut Session, stair: Value, opening: Option<[[f64; 2]; 2]>) {
    let up = json!({"start": [0, 0, 0], "to": [3360, 0, 0], "height": 2700});
    run(s, "stair.create", with(up, stair));
    let floor = [[-3000, -4000], [8000, -4000], [8000, 4000], [-3000, 4000]];
    let floor = floor.map(|[x, y]| [x, y, 2438]);
    let floor = json!({"outline": floor, "along": [1, 0, 0]});
    let told = run(s, "floor.create", floor);
    let told = texts(&told).concat();
    let opening = opening.unwrap_or_else(|| {
        let corners = told.split("„treppenloch ").nth(1).expect(&told);
        let mut corners = corners.split_whitespace().map(|corner| {
            let (x, y) = corner.split_once(';').unwrap();
            [x, y].map(|value| value.replace(',', ".").parse().unwrap())
        });
        [corners.next().unwrap(), corners.next().unwrap()]
    });
    let cut = json!({"from": opening[0], "to": opening[1], "floor": 1});
    run(s, "floor.opening", cut);
}

fn straight() -> Value {
    json!({"steps": 15, "going": 240})
}

const NARROW: Option<[[f64; 2]; 2]> = Some([[344.0, -500.0], [3420.0, 500.0]]);

fn numbers(outcome: &Outcome) -> (f64, u64, u64) {
    let value = |key: &str| outcome.value[key].as_f64().unwrap();
    let round = (value("length") * 1000.0).round() / 1000.0;
    (
        round,
        value("posts_in_all") as u64,
        value("infill_parts") as u64,
    )
}

shares! { railings_have_no_clashes: railings_have_no_clashes_1 railings_have_no_clashes_2 railings_have_no_clashes_3 }

/// The posts stand 20 behind the edge and are 80 thick, so the middle of a corner post is 60 beyond both edges of the opening, and that
/// of a post at the end of the line 40 before it. A field between posts 80 thick with `n` balusters of 30 leaves
/// `(middles - 80 - 30 n) / (n + 1)`, at most 120.
///
/// - Around the straight stair the sides are 3076, 1000 and 3076 long. On a long one the middles of the outer posts are 3076 - 40 + 60 =
///   3096 apart: three fields of 1032 with 6 balusters. Behind it 1000 + 120 = 1120: one field with 7. Posts: 2 + 2 + 4.
/// - With its own railing on the left the opening is 5 wider there. The head post goes on to 3520, and its face is that of
///   the handrail: that side is 3176 long and has no post at its end. From the face of the post at 3420 to the middle of the corner post at 284 there
///   are 3136, and on them fields as above; the back is 1005 + 120 = 1125 from middle to middle, with 7.
/// - The half turn is 2 x 1000 and 100 between: 2100 wide, of which 1100 are open beside the exit.
fn railings_have_no_clashes(share: Share) {
    let left = || with(straight(), json!({"railing": "left"}));
    let wider = Some([[344.0, -500.0], [3420.0, 505.0]]);
    let half = json!({"form": "half_landing", "turn": "left", "gap": 100, "railing": "none"});
    let railed = with(half.clone(), json!({"railing": "both"}));
    let winding = |turn: &str, railing: &str| json!({"form": "half_winding", "turn": turn, "railing": railing});
    let around = || json!({"stair": 1});
    let line = |points: Value| json!({"line": points, "gaps": "1000;1900"});
    let right = json!([[-2000, 1500, 2700], [2000, 1500, 2700], [2000, 3500, 2700]]);
    let slant = json!([[-2000, 1500, 2700], [2000, 1500, 2700], [3000, 2500, 2700]]);
    let ring = json!([
        [5000, -1000, 2700],
        [7000, -1000, 2700],
        [7000, 1000, 2700],
        [5000, 1000, 2700]
    ]);
    let ring = json!({"line": ring, "closed": true, "infill": "rails"});
    type Opening = Option<[[f64; 2]; 2]>;
    type Numbers = Option<(f64, u64, u64)>;
    let cases: [(&str, Value, Opening, Value, Numbers); 11] = [
        (
            "straight",
            straight(),
            NARROW,
            around(),
            Some((7152.0, 8, 43)),
        ),
        (
            "with its own railing",
            left(),
            wider,
            around(),
            Some((7257.0, 7, 43)),
        ),
        (
            "in boards",
            left(),
            wider,
            with(around(), json!({"infill": "boards"})),
            None,
        ),
        ("half turn", half, None, around(), None),
        (
            "half turn with its own railing",
            railed,
            None,
            around(),
            None,
        ),
        (
            "a line with a right angle",
            straight(),
            NARROW,
            line(right),
            None,
        ),
        ("a line with a slant", straight(), NARROW, line(slant), None),
        ("closed", straight(), NARROW, ring, None),
        (
            "half winding",
            winding("left", "none"),
            None,
            around(),
            None,
        ),
        (
            "half winding with its own railing",
            winding("right", "both"),
            None,
            around(),
            None,
        ),
        (
            "a lower rail on the floor",
            straight(),
            NARROW,
            with(around(), json!({"lower_gap": 0, "infill": "none"})),
            None,
        ),
    ];
    for (name, stair, opening, railing, by_hand) in share.of(cases) {
        let mut s = Session::new(Arc::new(KernelGeometry));
        house(&mut s, stair, opening);
        let outcome = run(&mut s, "railing.create", railing);
        assert_eq!(texts(&outcome), Vec::<&str>::new(), "{name}");
        println!("{name}: {}", outcome.value);
        if let Some(by_hand) = by_hand {
            assert_eq!(numbers(&outcome), by_hand, "{name}");
        }
        let clean = |s: &mut Session, what: &str| {
            s.wait_idle();
            let joints = s.joints().into_iter();
            let lost: Vec<_> = joints.filter(|joint| joint.issue.is_some()).collect();
            assert!(lost.is_empty(), "{name} {what}: {lost:?}");
            let found = run(s, "model.check", json!({}));
            let texts = found.value["findings"].as_array().unwrap().iter();
            let texts: Vec<_> = texts.map(|own| own["text"]["de"].clone()).collect();
            assert_eq!(texts, Vec::<Value>::new(), "{name} {what}");
        };
        clean(&mut s, "as made");
        // The whole house turned by 23 degrees needs no word, and neither does the railing made anew there.
        let all: Vec<u64> = s.elements().iter().map(|e| e.id).collect();
        let turn = json!({"elements": all, "centre": [500, 0, 0], "axis": [0, 0, 1],
            "angle": 23_f64.to_radians()});
        let outcome = run(&mut s, "modify.rotate", turn);
        assert_eq!(texts(&outcome), Vec::<&str>::new(), "{name}");
        clean(&mut s, "turned");
        if railings(&s)[0].params["stair"] == json!(1) {
            let place = |s: &mut Session| -> Vec<DVec3> {
                let all = s.scene();
                let posts: Vec<u64> = named(s, "Pfosten").iter().map(|e| e.id).collect();
                let items = all.items.iter().filter(|item| posts.contains(&item.id));
                items.map(|item| item.frame.origin()).collect()
            };
            let before = place(&mut s);
            run(&mut s, "railing.edit", json!({"from_stair": true}));
            s.wait_idle();
            let after = place(&mut s);
            assert_eq!(before.len(), after.len(), "{name}");
            for (a, b) in before.iter().zip(&after) {
                assert!(a.distance(*b) < 1e-6, "{name}: {a} {b}");
            }
        }
    }
}

/// A wall along the opening makes a railing needless there. With one behind the opening there are two pieces, and the second one is named
/// with the line that makes it. Its face is 60 from the edge there, and the railing goes on up to it.
#[test]
fn a_wall_beside_the_opening_takes_the_place_of_the_railing() {
    let (mut s, _) = Fake::session();
    house(&mut s, straight(), NARROW);
    // On the left of the stair, over the edge; the wall lies on the right of its line.
    let along = json!({"start": [6000, 510, 2700], "end": [-2000, 510, 2700], "base": 2700});
    let wall = made(&run(&mut s, "wall.create", along), "wall");
    let outcome = run(&mut s, "railing.create", json!({"stair": 1}));
    let left_out = "Wo eine Wand an der Öffnung entlangläuft, steht keine Umwehrung (Seiten: 1).";
    assert_eq!(texts(&outcome), [left_out]);
    // The back, 10 longer up to the wall, and one long side.
    assert_eq!(numbers(&outcome).0, 1010.0 + 3076.0);

    // The wall goes, and the railing does not reach round the opening any more.
    let outcome = run(&mut s, "wall.delete", json!({"wall": wall}));
    let again = "„umwehrungsdaten 1 um_treppe=ja“ stellt sie neu um die Öffnung.";
    assert!(
        texts(&outcome).iter().any(|text| text.ends_with(again)),
        "{outcome:?}"
    );
    let outcome = run(&mut s, "railing.edit", json!({"from_stair": true}));
    assert_eq!((numbers(&outcome).0, texts(&outcome)), (7152.0, Vec::new()));

    let behind = json!({"start": [284, 3000, 2700], "end": [284, -3000, 2700], "base": 2700, "side": "right"});
    run(&mut s, "wall.create", behind);
    let outcome = run(&mut s, "railing.edit", json!({"from_stair": true}));
    assert_eq!(numbers(&outcome).0, 3076.0 + 60.0);
    let rest = "„umwehrung 284;-500;2700 3420;-500;2700 seite=rechts“";
    assert!(texts(&outcome)[1].contains(rest), "{outcome:?}");

    // With a railing on both sides of the stair the one around the opening goes on past the posts at its head up to 3520. A line
    // has a post of its own at its end, so it ends with the opening, and has the sizes of the rest.
    let both = json!({"railing": "both", "rail_height": 1000});
    run(&mut s, "stair.parts", both);
    let wide = json!({"floor": 1, "opening": 1, "from": [344, -505], "to": [3420, 505]});
    run(&mut s, "floor.opening", wide);
    let own = json!({"from_stair": true, "rail_height": 950, "inset": 20.5, "infill": "boards"});
    let outcome = run(&mut s, "railing.edit", own);
    assert_eq!(numbers(&outcome).0, 3520.0 - 284.0);
    let rest = "„umwehrung 284;-505;2700 3420;-505;2700 seite=rechts handlaufhöhe=950 randabstand=20,5 füllung=boards“";
    assert!(texts(&outcome)[1].contains(rest), "{outcome:?}");

    // A new railing begins with the settings, so the line names what differs from those.
    let usual = UsualRailings {
        height: 950.0,
        ..UsualRailings::default()
    };
    s.set_usual(usual).unwrap();
    for (height, named) in [(950, ""), (900, " handlaufhöhe=900")] {
        let again = json!({"from_stair": true, "rail_height": height});
        let outcome = run(&mut s, "railing.edit", again);
        let rest = format!("seite=rechts{named} randabstand=20,5 füllung=boards“");
        assert!(texts(&outcome)[1].contains(&rest), "{outcome:?}");
    }
}

/// A floor so long whose top is at 2762 over a stair 1000 wide between its strings, up to 5000 along Y.
fn manual_house(s: &mut Session, long: i32, opening: [[f64; 2]; 2], railing: &str) {
    let outline = [[0, 0, 0], [4000, 0, 0], [4000, long, 0], [0, long, 0]];
    let floor = json!({"outline": outline, "height": 2500, "measure": "bottom"});
    run(s, "floor.create", floor);
    let stair = json!({"start": [2000, 1000, 0], "to": [2000, 5000, 0], "height": 2762, "railing": railing});
    run(s, "stair.create", stair);
    let cut = json!({"from": opening[0], "to": opening[1], "floor": 1});
    run(s, "floor.opening", cut);
}

/// The post at the head of the stair is 80 wide, and the handrail 60 wide would touch it with a packing piece; the lower rail with its 80 would
/// be cut into it.
#[test]
fn the_widest_rail_keeps_clear_of_the_post_of_the_stair() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    manual_house(&mut s, 6000, [[1495.0, 1448.0], [2505.0, 4725.0]], "both");
    let sizes = json!({"stair": 1, "inset": 15, "post": 80, "rail_width": 60, "lower_width": 80});
    run(&mut s, "railing.create", sizes);
    let clashes = |s: &mut Session| {
        s.wait_idle();
        let found = run(s, "model.check", json!({}));
        let texts = found.value["findings"].as_array().unwrap().iter();
        let texts = texts.map(|own| own["text"]["de"].as_str().unwrap().to_owned());
        texts
            .filter(|text| text.contains("Umwehrung") || text.contains("Untergurt"))
            .collect::<Vec<_>>()
    };
    assert_eq!(clashes(&mut s), Vec::<String>::new());
    let lying = json!({"lower_width": 40, "infill": "rails", "bar_width": 80});
    run(&mut s, "railing.edit", lying);
    assert_eq!(clashes(&mut s), Vec::<String>::new());
}

/// From 1390 to the stair at 1500 there are 110 free, which is enough for a baluster in between only if the rule is less. With 80 the railing goes round one
/// more corner there, and what is along the line begins 110 later.
#[test]
fn gaps_stay_where_they_are_when_a_side_is_put_in_front() {
    let (mut s, _) = Fake::session();
    manual_house(&mut s, 6000, [[1390.0, 1448.0], [2580.0, 4725.0]], "none");
    let sizes = json!({"stair": 1, "gaps": "1000;1900"});
    run(&mut s, "railing.create", sizes);
    let is = |s: &Session| {
        let params = railings(s)[0].params.clone();
        (params["gaps"].clone(), params["edge"]["line"].clone())
    };
    let (_, line) = is(&s);
    let outcome = run(&mut s, "railing.edit", json!({"baluster_gap": 80}));
    let (gaps, longer) = is(&s);
    assert_eq!((gaps, texts(&outcome)), (json!("1110;2010"), Vec::new()));
    assert_eq!(longer[1], line[0]);
    // At 170 - 110 = 60 no post fits beside the first one, which is 80 thick, when that side goes again.
    let two = json!({"gaps": "170;1060 2000;2900"});
    run(&mut s, "railing.edit", two);
    let outcome = run(&mut s, "railing.edit", json!({"baluster_gap": 120}));
    let gone = "Die Linie hat jetzt andere Längen, darum sind diese Lücken weg: 170;1060. „lücken=“ setzt neue.";
    assert_eq!(texts(&outcome), [gone]);
    assert_eq!(is(&s), (json!("1890;2790"), line));
}

/// 600 higher the stair has more rises, and it ends beyond the opening. The railing went up with the floor. A floor that ends at 6000 has no
/// room for the stair any more.
#[test]
fn a_stair_that_outgrows_its_opening_is_told_with_a_line_that_works() {
    let line = "„wechsel decke=1 öffnung=1 von=1420;1448 bis=2580;6030“ die Öffnung groß genug";
    let no_room = "Für eine größere ist in Decke 1 kein Platz";
    for (long, says) in [(8000, line), (6000, no_room)] {
        let (mut s, _) = Fake::session();
        manual_house(&mut s, long, [[1420.0, 1448.0], [2580.0, 4725.0]], "none");
        run(&mut s, "railing.create", json!({"stair": 1}));
        let higher = json!({"floor": 1, "height": 3100, "measure": "bottom"});
        let outcome = run(&mut s, "floor.edit", higher);
        let told = texts(&outcome);
        let own = told.iter().filter(|text| text.contains("Umwehrung 1"));
        let own: Vec<_> = own.collect();
        let [outgrown, raised] = own[..] else {
            panic!("{told:?}");
        };
        assert!(outgrown.contains(says), "{outgrown}");
        assert_eq!(*raised, "Um 600 mit angehoben: Umwehrung 1.");
        if long == 6000 {
            continue;
        }
        let larger = json!({"floor": 1, "opening": 1, "from": [1420, 1448], "to": [2580, 6030]});
        run(&mut s, "floor.opening", larger);
        let outcome = run(&mut s, "railing.edit", json!({"from_stair": true}));
        // 6030 - 1448 = 4582 on both sides and 1160 behind.
        assert_eq!(numbers(&outcome).0, 2.0 * 4582.0 + 1160.0);
    }
}

#[test]
fn a_railing_stays_the_same_railing_while_it_changes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let line = json!({"line": [[0, 0, 100], [6000, 0, 100], [6000, 3000, 100]]});
    run(&mut s, "railing.create", line.clone());
    let ids = railings(&s)[0].elements.clone();
    assert_eq!(railings(&s)[0].name, "Umwehrung 1");

    // By hand: one post moved, one baluster gone.
    let posts = named(&s, "Pfosten");
    let (moved, gone) = (posts[1].id, named(&s, "Geländerstab")[4].id);
    run(
        &mut s,
        "modify.move",
        json!({"elements": [moved], "by": [7, 0, 0]}),
    );
    run(&mut s, "edit.delete", json!({"elements": [gone]}));
    let before = state(&mut s);
    let outcome = run(
        &mut s,
        "railing.edit",
        json!({"rail_height": 1000, "baluster": 25}),
    );
    let hand = format!("#{moved} Pfosten (Lage)");
    assert!(
        texts(&outcome).iter().any(|text| text.contains(&hand)),
        "{outcome:?}"
    );
    let now = railings(&s)[0].elements.clone();
    assert!(ids.iter().all(|id| now.contains(id) || *id == gone));
    assert!(!now.contains(&gone));
    // Longer in the direction of the line, so that the post is where it was, less its 7.
    let after = state(&mut s);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(state(&mut s), before);
    run(&mut s, "edit.redo", json!({}));
    assert_eq!(state(&mut s), after);

    // The timber that goes with its place is named.
    let outcome = run(&mut s, "railing.edit", json!({"posts": 0}));
    assert!(
        texts(&outcome).iter().any(|text| text.contains("Pfosten")),
        "{outcome:?}"
    );
    run(&mut s, "edit.undo", json!({}));

    let path = dir.path().join("railing.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let (mut t, _) = Fake::session();
    let outcome = run(&mut t, "file.open", json!({"path": path}));
    assert_eq!((state(&mut t), outcome.notes), (state(&mut s), Vec::new()));
    for session in [&mut s, &mut t] {
        run(
            session,
            "railing.edit",
            json!({"gaps": "1000;1900 3000;3900"}),
        );
        run(session, "railing.edit", json!({"infill": "boards"}));
    }
    assert_eq!(state(&mut t), state(&mut s));

    // The copy is a railing of its own.
    let whole = railings(&s)[0].elements.clone();
    run(
        &mut s,
        "modify.copy",
        json!({"elements": whole, "by": [0, 9000, 300]}),
    );
    let [first, second] = &railings(&s)[..] else {
        panic!("{:?}", railings(&s));
    };
    assert_eq!([&first.name, &second.name], ["Umwehrung 1", "Umwehrung 2"]);
    assert_eq!(second.params["edge"]["bottom"], json!(400.0));
    // Mirrored it is plain timbers, as a stair is, and so it is when it is taken apart.
    let mirror = json!({"elements": second.elements, "point": [0, 0, 0], "normal": [1, 0, 0]});
    let outcome = run(&mut s, "modify.mirror", mirror);
    assert_eq!(outcome.notes.len(), 1, "{outcome:?}");
    let [only] = &railings(&s)[..] else {
        panic!("{:?}", railings(&s));
    };
    let (whole, parts) = (only.id, only.elements.clone());
    let count = s.elements().len();
    run(
        &mut s,
        "construction.dissolve",
        json!({"construction": whole}),
    );
    assert_eq!((railings(&s), s.elements().len()), (Vec::new(), count));
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "railing.delete", json!({"railing": 1}));
    let left = count - parts.len();
    assert_eq!((railings(&s), s.elements().len()), (Vec::new(), left));
}

/// A timber with another section or length goes along with the railing: it stays where it was made beside the one that the railing would have there.
#[test]
fn a_timber_with_a_size_of_its_own_goes_along() {
    let line = json!([[0, 0, 100], [6000, 0, 100], [6000, 3000, 100]]);
    let pair = || {
        let (mut s, _) = Fake::session();
        run(&mut s, "railing.create", json!({"line": line}));
        s
    };
    let (mut by_hand, mut plain) = (pair(), pair());
    // The numbers are the same in both. Of each kind the second one, which stands or lies apart from the beginning of its side.
    let kinds = ["Pfosten", "Handlauf", "Untergurt", "Geländerstab"];
    let ids = kinds.map(|name| named(&plain, name)[1].id);
    run(
        &mut by_hand,
        "modify.section",
        json!({"elements": ids, "width": 100, "height": 110}),
    );
    let longer = json!({"elements": [ids[3]], "end": "start", "by": 30});
    run(&mut by_hand, "modify.length", longer);
    // From the place of the plain one to that of the other, along the axes of the plain one.
    let aside = |by_hand: &mut Session, plain: &mut Session, id: u64| {
        let frame = |s: &mut Session| {
            s.wait_idle();
            let scene = s.scene();
            scene.items.iter().find(|item| item.id == id).unwrap().frame
        };
        let (own, plain) = (frame(by_hand), frame(plain));
        let by = own.origin() - plain.origin();
        [plain.x(), plain.y(), plain.z()].map(|axis| (by.dot(axis) * 1000.0).round() / 1000.0)
    };
    let before = ids.map(|id| aside(&mut by_hand, &mut plain, id));
    assert!(before.iter().all(|by| *by != [0.0; 3]), "{before:?}");
    let turn = json!({"centre": [500, 0, 0], "axis": [0, 0, 1], "angle": 23_f64.to_radians()});
    let mut is_told = false;
    for (id, params) in [
        ("railing.edit", json!({"rail_height": 1100})),
        ("railing.edit", json!({"lower_gap": 120})),
        ("railing.edit", json!({"spacing": 1100})),
        (
            "railing.edit",
            json!({"line": [[-500, 200, 100], [7000, 200, 100], [7000, 4000, 100]]}),
        ),
        ("railing.edit", json!({"inset": 60, "level": 400})),
        ("railing.edit", json!({"baluster_gap": 90})),
        ("modify.rotate", turn),
        ("railing.edit", json!({"rail_height": 900})),
    ] {
        for s in [&mut by_hand, &mut plain] {
            let mut params = params.clone();
            if id == "modify.rotate" {
                params["elements"] = json!(railings(s)[0].elements);
            }
            let outcome = run(s, id, params);
            // Another section about its middle is a size and no other place.
            let own = format!("#{} Handlauf (", ids[1]);
            let told = texts(&outcome).into_iter().find(|text| text.contains(&own));
            assert!(
                told.is_none_or(|text| text.contains(&format!("{own}Maße)"))),
                "{told:?}"
            );
            is_told |= told.is_some();
        }
        let now = ids.map(|id| aside(&mut by_hand, &mut plain, id));
        assert_eq!(now, before, "{id} {params}");
    }
    assert!(is_told);
}

/// A stair, its floor and its railing belong together, but nothing moves without being asked.
#[test]
fn a_railing_says_when_it_does_not_fit_the_opening_any_more() {
    let (mut s, _) = Fake::session();
    house(&mut s, straight(), NARROW);
    run(
        &mut s,
        "railing.create",
        json!({"stair": 1, "gaps": "200;900"}),
    );
    let again = "Umwehrung 1 bleibt, wo sie ist, und passt nicht mehr zur Öffnung von Treppe 1. „umwehrungsdaten 1 um_treppe=ja“ stellt sie neu um die Öffnung.";
    let is_told = |outcome: &Outcome| texts(outcome).contains(&again);

    // What changes nothing about the opening is no reason, and neither is another height of the railing.
    for (id, params) in [
        ("stair.parts", json!({"tread_thickness": 50})),
        ("railing.edit", json!({"rail_height": 1000})),
    ] {
        assert!(!is_told(&run(&mut s, id, params)), "{id}");
    }

    // The opening says how high it stands as well.
    let level = json!({"from_stair": true, "level": 100});
    let error = german(run_err(&mut s, "railing.edit", level));
    assert!(error.contains("Das geht nicht zusammen"), "{error}");

    let place = railings(&s)[0].params["edge"].clone();
    let longer = json!({"floor": 1, "opening": 1, "from": [144, -500], "to": [3420, 500]});
    let outcome = run(&mut s, "floor.opening", longer);
    assert!(is_told(&outcome), "{outcome:?}");
    assert_eq!(railings(&s)[0].params["edge"], place);
    // Said once.
    let outcome = run(&mut s, "floor.edit", json!({"name": "EG"}));
    assert!(!is_told(&outcome), "{outcome:?}");
    let outcome = run(&mut s, "railing.edit", json!({"from_stair": true}));
    assert_eq!(numbers(&outcome).0, 1000.0 + 2.0 * 3276.0);
    let gone = "Die Linie hat jetzt andere Längen, darum sind diese Lücken weg: 200;900. „lücken=“ setzt neue.";
    assert_eq!(texts(&outcome), [gone]);

    // A railing at the stair: the post at its head holds this one, whose side ends beyond the opening then.
    run(
        &mut s,
        "stair.parts",
        json!({"railing": "left", "rail_height": 1000}),
    );
    run(
        &mut s,
        "floor.opening",
        json!({"floor": 1, "opening": 1, "from": [144, -500], "to": [3420, 505]}),
    );
    let outcome = run(&mut s, "railing.edit", json!({"from_stair": true}));
    assert_eq!(numbers(&outcome).0, 1005.0 + 2.0 * 3276.0 + 100.0);
    // Thicker posts do not touch it any more, 20 + (100 - 80) / 2 behind the edge: a packing piece does it.
    let outcome = run(&mut s, "railing.edit", json!({"post": 100}));
    assert_eq!(numbers(&outcome).0, 1005.0 + 2.0 * 3276.0 + 100.0);
    // Further away it has a post of its own at the corner of the opening.
    let outcome = run(&mut s, "railing.edit", json!({"inset": 60}));
    assert_eq!(numbers(&outcome).0, 1005.0 + 2.0 * 3276.0);

    // The floor goes up and takes the railing along; it still fits.
    let outcome = run(
        &mut s,
        "floor.edit",
        json!({"height": 2538, "measure": "bottom"}),
    );
    assert_eq!(
        railings(&s)[0].params["edge"]["bottom"],
        json!(2800.0),
        "{outcome:?}"
    );
    assert!(!is_told(&outcome), "{outcome:?}");
    let left = json!({"height": 2438, "measure": "bottom", "lift_above": false});
    let outcome = run(&mut s, "floor.edit", left);
    assert!(is_told(&outcome), "{outcome:?}");
    run(&mut s, "edit.undo", json!({}));

    // Everything together, and the copy belongs to the copied stair.
    let all: Vec<u64> = s.elements().iter().map(|e| e.id).collect();
    let outcome = run(
        &mut s,
        "modify.move",
        json!({"elements": all, "by": [100, 50, 0]}),
    );
    assert_eq!(texts(&outcome), Vec::<&str>::new());
    run(
        &mut s,
        "modify.copy",
        json!({"elements": all, "by": [0, 20000, 0]}),
    );
    let links: Vec<Value> = railings(&s)
        .iter()
        .map(|own| own.params["stair"].clone())
        .collect();
    assert_eq!(links, [1, 2]);
    let alone = railings(&s)[0].elements.clone();
    run(
        &mut s,
        "modify.copy",
        json!({"elements": alone, "by": [0, -20000, 0]}),
    );
    assert_eq!(railings(&s)[2].params["stair"], Value::Null);

    let outcome = run(&mut s, "stair.delete", json!({"stair": 1}));
    let gone = "Umwehrung 1 bleibt, wo sie ist, aber die Öffnung mit der Treppe, für die sie da ist, gibt es so nicht mehr. „umwehrungweg 1“ löscht sie.";
    assert!(texts(&outcome).contains(&gone), "{outcome:?}");
    assert_eq!(railings(&s).len(), 3);
}

/// What cannot be made says why, and leaves the drawing as it was.
#[test]
fn odd_values_are_refused_in_words() {
    let (mut s, _) = Fake::session();
    let of = |points: Value| json!({"line": points});
    let long = || of(json!([[0, 0, 0], [4000, 0, 0]]));
    for (id, params, says) in [
        (
            "railing.create",
            json!({}),
            "Es fehlt, wo die Umwehrung steht",
        ),
        (
            "railing.create",
            json!({"stair": 1}),
            "Es gibt keine Treppe 1.",
        ),
        (
            "railing.create",
            json!({"stair": 1, "side": "left"}),
            "Das geht nicht zusammen",
        ),
        ("railing.create", of(json!([])), "mindestens zwei Punkte"),
        (
            "railing.create",
            of(json!([[0, 0, 0], [0, 0, 0]])),
            "mindestens zwei Punkte",
        ),
        (
            "railing.create",
            of(json!([[0, 0, 0], [90, 0, 0]])),
            "zu kurz",
        ),
        (
            "railing.create",
            of(json!([[0, 0, 0], [4000, 0, 300]])),
            "auf einer Höhe",
        ),
        (
            "railing.create",
            of(json!([
                [0, 0, 0],
                [4000, 0, 0],
                [4000, 2000, 0],
                [2000, 2000, 0],
                [2000, -2000, 0]
            ])),
            "kreuzt sich",
        ),
        (
            "railing.create",
            with(long(), json!({"rail_height": 0})),
            "Oberkante des Handlaufs",
        ),
        (
            "railing.create",
            with(long(), json!({"rail_height": 1e6})),
            "Höhe der Umwehrung",
        ),
        (
            "railing.create",
            with(long(), json!({"gaps": "1000"})),
            "keine Lücke wie 2000;2900",
        ),
        (
            "railing.create",
            with(long(), json!({"gaps": "3000;9000"})),
            "zwei Abstände",
        ),
        (
            "railing.create",
            with(long(), json!({"spacing": 1000, "posts": 2})),
            "nur eines von beiden",
        ),
        (
            "railing.edit",
            json!({"rail_height": 900}),
            "Es gibt noch keine Umwehrung",
        ),
    ] {
        let before = state(&mut s);
        let error = run_err(&mut s, id, params.clone());
        let text = german(error);
        assert!(text.contains(says), "{params}: {text}");
        assert_eq!(state(&mut s), before, "{params}");
    }
    // Neither is worth a word: a point twice, three on one line, and a line of 200, which is two posts.
    let same = of(json!([[0, 0, 0], [0, 0, 0], [2000, 0, 0], [4000, 0, 0]]));
    let outcome = run(&mut s, "railing.create", same);
    assert_eq!((numbers(&outcome).0, texts(&outcome)), (4000.0, Vec::new()));
    let short = of(json!([[0, 5000, 0], [200, 5000, 0]]));
    let outcome = run(&mut s, "railing.create", short);
    assert_eq!(numbers(&outcome), (200.0, 2, 0));
    let error = run_err(
        &mut s,
        "railing.edit",
        json!({"railing": 1, "from_stair": true}),
    );
    assert!(german(error).contains("gehört zu keiner Treppe"));
}

/// However a railing came to its values, it is the one that these values give at once.
#[test]
fn changes_one_after_the_other_give_the_same_as_all_at_once() {
    let mut seed = 0x2545_F491_4F6C_DD1D_u64;
    let mut any = move |count: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % count
    };
    let (mut s, _) = Fake::session();
    let lines = [
        json!([[0, 0, 0], [5000, 0, 0]]),
        json!([[0, 0, 0], [5000, 0, 0], [5000, 3000, 0]]),
        json!([[0, 0, 0], [5000, 0, 0], [7000, 2000, 0], [7000, 6000, 0]]),
        json!([
            [0, 0, 0],
            [4000, 0, 0],
            [4000, 4000, 0],
            [0, 4000, 0],
            [0, 0, 0]
        ]),
    ];
    let mut values = json!({"line": lines[0], "side": "left", "gaps": "none"});
    run(&mut s, "railing.create", values.clone());
    let mut made = 0;
    for step in 0..100 {
        let mut change = json!({});
        for _ in 0..=any(2) {
            let (name, value) = match any(14) {
                0 => ("line", lines[any(4) as usize].clone()),
                1 => ("side", json!(["left", "right"][any(2) as usize])),
                2 => (
                    "gaps",
                    json!(["none", "1000;1900", "1000;1900 2600;3300"][any(3) as usize]),
                ),
                3 => ("rail_height", json!(800 + 50 * any(8))),
                4 => ("inset", json!(-20 + 20 * any(5) as i64)),
                5 => ("post", json!(60 + 20 * any(4))),
                6 => ("spacing", json!(700 + 200 * any(8))),
                7 => ("posts", json!(any(4))),
                8 => (
                    "infill",
                    json!(["balusters", "boards", "rails", "none"][any(4) as usize]),
                ),
                9 => ("lower_rail", json!([0, 60, 80][any(3) as usize])),
                10 => ("baluster_gap", json!(80 + 10 * any(6))),
                11 => ("longest", json!([2500, 6000, 13000][any(3) as usize])),
                12 => ("rail_width", json!(60 + 10 * any(5))),
                _ => ("material", json!(["C24", "Lärche"][any(2) as usize])),
            };
            let own = change.as_object_mut().unwrap();
            // Of the two that say where the posts are the later one counts.
            for (one, other) in [("posts", "spacing"), ("spacing", "posts")] {
                if name == one {
                    own.remove(other);
                    values.as_object_mut().unwrap().remove(other);
                }
            }
            own.insert(name.to_owned(), value);
        }
        // Without a word a new line has the side and the gaps that it asks for.
        if change.get("line").is_some() {
            for key in ["side", "gaps"] {
                if change.get(key).is_none() {
                    change[key] = values[key].clone();
                }
            }
        }
        let wanted = with(values.clone(), change.clone());
        let before = state(&mut s);
        if s.execute("railing.edit", &change).is_err() {
            // What is refused at once is refused as a change.
            let (mut t, _) = Fake::session();
            assert!(
                t.execute("railing.create", &wanted).is_err(),
                "{step}: {change}"
            );
            assert_eq!(state(&mut s), before, "{step}: {change}");
            continue;
        }
        made += 1;
        values = wanted;
        let (mut t, _) = Fake::session();
        run(&mut t, "railing.create", values.clone());
        // Without the numbers of the elements, which count what was there before.
        let parts = |s: &mut Session| {
            s.wait_idle();
            let scene = s.scene();
            let mut all: Vec<String> = scene
                .items
                .iter()
                .map(|item| {
                    let frame = item.frame;
                    let places = [frame.origin(), frame.x() * 1e3, frame.y() * 1e3];
                    let places = places.map(|p| p.to_array().map(|v| (v * 100.0).round() as i64));
                    let element = s.elements().into_iter().find(|e| e.id == item.id).unwrap();
                    format!(
                        "{places:?} {} {} {:.2?}",
                        element.name, element.material, element.length
                    )
                })
                .collect();
            all.sort();
            all
        };
        assert_eq!(parts(&mut s), parts(&mut t), "{step}: {change} to {values}");
    }
    assert!(made >= 60, "only {made} of 100 were possible");
}

/// For other programs a railing is one thing with its timbers, and its sheets show it from outside, from above and from the side.
#[test]
fn a_railing_goes_into_files_lists_and_sheets() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    house(&mut s, straight(), NARROW);
    run(
        &mut s,
        "railing.create",
        json!({"stair": 1, "storey": "OG"}),
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.ifc");
    run(&mut s, "file.export_ifc", json!({"path": path}));
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.matches(",.GUARDRAIL.)").count(), 1);
    let (mut back, _) = Fake::session();
    run(&mut back, "file.import_ifc", json!({"path": path}));
    let all = back.assemblies();
    let railing = all.iter().find(|one| one.name == "Umwehrung 1").unwrap();
    // Eight posts, three handrails, a lower rail in each of 7 fields and 43 balusters.
    assert_eq!(railing.elements.len(), 8 + 3 + 7 + 43);

    let own = railings(&s)[0].elements.clone();
    let pictures = std::env::var_os("FRATO_SHEETS_OUT");
    let rail = named(&s, "Handlauf")[0].id;
    for (name, id, params) in [
        ("plan", "sheet.plan", json!({"elements": own})),
        ("part", "sheet.part", json!({"elements": [rail]})),
    ] {
        let path = json!({"path": dir.path().join(format!("{name}.svg"))});
        let outcome = run(&mut s, id, with(path, params));
        let file = outcome.value["files"][0].as_str().unwrap();
        let sheet = std::fs::read_to_string(file).unwrap();
        assert!(
            sheet.contains("Handlauf") || sheet.contains("Umwehrung"),
            "{name}"
        );
        if let Some(folder) = &pictures {
            let folder = std::path::Path::new(folder);
            std::fs::copy(file, folder.join(format!("railing {name}.svg"))).unwrap();
        }
    }
}

/// The front edge of the first step of a stair, and the first point of a railing.
fn places(s: &Session, kind: &str) -> Vec<Value> {
    let views = s.constructions();
    let views = views.iter().filter(|own| own.kind == kind);
    let place = |own: &ConstructionView| match kind {
        "stair" => own.params["start"].clone(),
        _ => own.params["edge"]["line"][0].clone(),
    };
    views.map(place).collect()
}

/// An opening that goes 300 aside takes its stair and its railing along. What cannot go stays with everything else, and says why.
#[test]
fn a_moved_opening_takes_its_stair_and_its_railing_along() {
    let aside = json!({"floor": 1, "opening": 1, "at": [1882, 300]});
    let went = "Mit der Öffnung mitgegangen: Treppe 1, Umwehrung 1. Mit „mitnehmen=nein“ bleiben sie stehen.";
    let not = "Nicht mit der Öffnung mitgegangen: Treppe 1, Umwehrung 1.";
    let small = "Treppe 1 bleibt, wo sie ist, und die Öffnung 1 ist auf einer Seite 300 mm zu klein für sie.";
    let wall = json!({"start": [5000, 650, 0], "end": [-1000, 650, 0], "base": 0, "height": 2400});
    let through = json!({
        "start": [5000, 510, 0], "end": [-1000, 510, 0], "base": 0, "height": 2400, "layers": "studs 125"
    });
    let lower = [
        [-1000, -1000, 0],
        [5000, -1000, 0],
        [5000, 200, 0],
        [-1000, 200, 0],
    ];
    let lower = json!({"outline": lower, "along": [1, 0, 0], "height": 0, "measure": "top"});
    for (what, first, more, says, goes) in [
        ("both go", None, json!({}), vec![went.to_owned()], true),
        (
            "it is told to go alone",
            None,
            json!({"take_along": false}),
            vec![format!(
                "{small} „treppendaten treppe=1 antritt=0;300“ verschiebt sie um denselben Weg."
            )],
            false,
        ),
        (
            "another size",
            None,
            json!({"length": 3100}),
            vec![small.to_owned()],
            false,
        ),
        (
            // Over its strings the stair reaches up to 500.
            "a wall from 650 on",
            Some(("wall.create", wall)),
            json!({}),
            vec![
                format!(
                    "{not} Treppe 1 müsste dort 150 mm weiter zur Seite, um nicht in Wand 1 zu stehen."
                ),
                small.to_owned(),
            ],
            false,
        ),
        (
            // From 510 to 635: the far side is reached with 800, the near one after going back by 290.
            "a wall that the stair would go right through",
            Some(("wall.create", through)),
            json!({}),
            vec![
                format!(
                    "{not} Treppe 1 müsste dort 290 mm weiter zur Seite, um nicht in Wand 1 zu stehen."
                ),
                small.to_owned(),
            ],
            false,
        ),
        (
            "the lower floor ends at 200",
            Some(("floor.create", lower)),
            json!({}),
            vec![
                format!("{not} Der Antritt von Treppe 1 stünde nicht mehr auf Decke 2."),
                small.to_owned(),
            ],
            false,
        ),
    ] {
        let (mut s, _) = Fake::session();
        house(&mut s, straight(), NARROW);
        run(&mut s, "railing.create", json!({"stair": 1}));
        if let Some((id, params)) = first {
            run(&mut s, id, params);
        }
        let railing = places(&s, "railing");
        let before = state(&mut s);
        let outcome = run(&mut s, "floor.opening", with(aside.clone(), more));
        let told = texts(&outcome);
        assert!(told.len() >= says.len(), "{what}: {told:?}");
        assert_eq!(told[..says.len()], says, "{what}");
        let by = if goes { 300.0 } else { 0.0 };
        assert_eq!(places(&s, "stair"), [json!([0.0, by])], "{what}");
        let moved = railing
            .iter()
            .map(|at| json!([at[0], at[1].as_f64().unwrap() + by]));
        assert_eq!(places(&s, "railing"), moved.collect::<Vec<_>>(), "{what}");
        run(&mut s, "edit.undo", json!({}));
        assert!(state(&mut s) == before, "{what}");
    }
}

/// Two stairs in one opening go together. A railing that was drawn along a chimney goes with that, and one that runs on beyond stays.
#[test]
fn everything_in_and_around_an_opening_goes_with_it() {
    let (mut s, _) = Fake::session();
    house(
        &mut s,
        straight(),
        Some([[344.0, -500.0], [3420.0, 1500.0]]),
    );
    let second = json!({"start": [0, 1000, 0], "to": [3360, 1000, 0], "height": 2700});
    run(&mut s, "stair.create", with(second, straight()));
    let chimney =
        json!({"floor": 1, "kind": "chimney", "at": [6000, -2000], "length": 600, "width": 600});
    run(&mut s, "floor.opening", chimney);
    let ring = [
        [5700, -2300, 2700],
        [6300, -2300, 2700],
        [6300, -1700, 2700],
        [5700, -1700, 2700],
    ];
    run(
        &mut s,
        "railing.create",
        json!({"line": ring, "closed": true}),
    );
    let beyond = [
        [5700, -1700, 2700],
        [5700, -2300, 2700],
        [2000, -2300, 2700],
    ];
    run(&mut s, "railing.create", json!({"line": beyond}));

    let outcome = run(
        &mut s,
        "floor.opening",
        json!({"floor": 1, "opening": 1, "at": [1982, 600]}),
    );
    let went = "Mit der Öffnung mitgegangen: Treppe 1, Treppe 2. ";
    assert!(texts(&outcome)[0].starts_with(went), "{outcome:?}");
    assert_eq!(
        places(&s, "stair"),
        [json!([100.0, 100.0]), json!([100.0, 1100.0])]
    );

    let outcome = run(
        &mut s,
        "floor.opening",
        json!({"floor": 1, "opening": 2, "at": [6100, -2000]}),
    );
    let told = texts(&outcome);
    assert!(
        told[0].starts_with("Mit der Öffnung mitgegangen: Umwehrung 1. "),
        "{told:?}"
    );
    let left = "Steht, wo sie war, obwohl die Öffnung 2 jetzt anders liegt: Umwehrung 2.";
    assert_eq!(told[1], left);
    assert_eq!(
        places(&s, "railing"),
        [json!([5800.0, -2300.0]), json!([5700.0, -1700.0])]
    );
}

/// The opening does not follow its stair. The line that is told brings it there, and the railing with it.
#[test]
fn a_stair_that_is_moved_names_the_line_for_its_opening() {
    let (mut s, _) = Fake::session();
    house(&mut s, straight(), NARROW);
    run(&mut s, "railing.create", json!({"stair": 1}));
    let railing = places(&s, "railing")[0][1].as_f64().unwrap();
    let outcome = run(&mut s, "stair.edit", json!({"start": [0, 300]}));
    let line = "Die Öffnung 1 in Decke 1 bleibt, wo sie ist. „wechsel decke=1 öffnung=1 mitte=1882;300“ verlegt sie um denselben Weg.";
    assert!(texts(&outcome).contains(&line), "{outcome:?}");
    let outcome = run(
        &mut s,
        "floor.opening",
        json!({"floor": 1, "opening": 1, "at": [1882, 300]}),
    );
    let went = "Mit der Öffnung mitgegangen: Umwehrung 1. Mit „mitnehmen=nein“ bleiben sie stehen.";
    assert_eq!(texts(&outcome), [went]);
    assert_eq!(places(&s, "stair"), [json!([0.0, 300.0])]);
    assert_eq!(places(&s, "railing")[0][1], json!(railing + 300.0));
}

/// Two storeys, 2700 each, with one stair above the other or one through both. Only what goes up through the floor of the opening goes along.
#[test]
fn an_opening_takes_the_stair_that_goes_up_through_its_floor() {
    let storeys = |s: &mut Session, steps: u32| {
        let two = steps == 15;
        for (at, from) in [(2438, 344), (5138, if two { 344 } else { 3944 })] {
            let floor = [[-3000, -4000], [8000, -4000], [8000, 4000], [-3000, 4000]];
            let floor = floor.map(|[x, y]| [x, y, at]);
            run(
                s,
                "floor.create",
                json!({"outline": floor, "along": [1, 0, 0]}),
            );
            let floor = if at == 2438 { 1 } else { 2 };
            let to = if two { 3420 } else { 7020 };
            let cut = json!({"from": [from, -500], "to": [to, 500], "floor": floor});
            run(s, "floor.opening", cut);
        }
        for foot in if two { &[0, 2700][..] } else { &[0] } {
            let up = json!({"start": [0, 0, foot], "to": [3360, 0, foot], "steps": steps, "going": 240,
                "height": steps * 180});
            run(s, "stair.create", up);
        }
    };
    for (floor, starts) in [(1, [300.0, 0.0]), (2, [0.0, 300.0])] {
        let (mut s, _) = Fake::session();
        storeys(&mut s, 15);
        for stair in [1, 2] {
            run(&mut s, "railing.create", json!({"stair": stair}));
        }
        let railings = places(&s, "railing");
        let aside = json!({"floor": floor, "opening": 1, "at": [1882, 300]});
        let outcome = run(&mut s, "floor.opening", aside);
        let went = format!(
            "Mit der Öffnung mitgegangen: Treppe {floor}, Umwehrung {floor}. Mit „mitnehmen=nein“ bleiben sie stehen."
        );
        assert_eq!(texts(&outcome), [went.as_str()]);
        assert_eq!(places(&s, "stair"), starts.map(|y| json!([0.0, y])));
        let moved = railings.iter().zip(starts);
        let moved = moved.map(|(at, y)| json!([at[0], at[1].as_f64().unwrap() + y]));
        assert_eq!(places(&s, "railing"), moved.collect::<Vec<_>>());
    }

    // The upper stair is moved: only the opening in the upper floor is its own.
    let (mut s, _) = Fake::session();
    storeys(&mut s, 15);
    let outcome = run(&mut s, "stair.edit", json!({"stair": 2, "start": [0, 300]}));
    let line = "„wechsel decke=2 öffnung=1 mitte=1882;300“ verlegt sie um denselben Weg.";
    let told = texts(&outcome);
    assert!(told.iter().any(|text| text.ends_with(line)), "{told:?}");
    assert!(
        !told.iter().any(|text| text.contains("decke=1")),
        "{told:?}"
    );

    // One stair through both floors needs both openings.
    let (mut s, _) = Fake::session();
    storeys(&mut s, 30);
    let aside = json!({"floor": 1, "opening": 1, "at": [3682, 300]});
    let outcome = run(&mut s, "floor.opening", aside);
    let not = "Nicht mit der Öffnung mitgegangen: Treppe 1. Treppe 1 geht auch durch Öffnung 1 in Decke 2, dort fehlten ihr 300 mm.";
    assert_eq!(texts(&outcome)[0], not);
    assert_eq!(places(&s, "stair"), [json!([0.0, 0.0])]);
}

/// A stair shares its opening with another one, which would lack room if the opening went after the first.
#[test]
fn the_line_for_an_opening_leaves_every_stair_in_it_its_room() {
    let stays = "Die Öffnung 1 in Decke 1 bleibt, wo sie ist.";
    let short = "Um denselben Weg verlegt, fehlten Treppe 2 dort 300 mm.";
    // The opening is 300 longer than needed, so the first stair still fits after the first move, and not after the second.
    for (start, larger) in [([-300, 0], false), ([0, -300], true)] {
        let (mut s, _) = Fake::session();
        house(&mut s, straight(), Some([[44.0, -500.0], [3420.0, 1500.0]]));
        let second = json!({"start": [0, 1000, 0], "to": [3360, 1000, 0], "height": 2700});
        run(&mut s, "stair.create", with(second, straight()));
        let outcome = run(&mut s, "stair.edit", json!({"stair": 1, "start": start}));
        let told = texts(&outcome);
        assert!(
            told.contains(&format!("{stays} {short}").as_str()),
            "{told:?}"
        );
        let line = "„wechsel decke=1 öffnung=1 von=44;-800 bis=3420;1500“";
        let count = told.iter().filter(|text| text.contains(line)).count();
        assert_eq!(count, usize::from(larger), "{told:?}");
        assert!(!told.iter().any(|text| text.contains(" at=")), "{told:?}");
    }
}

/// Stairs that turn back go along with everything on them, and nothing clashes there that did not before.
#[test]
fn half_turns_go_along_with_their_opening() {
    for form in ["half_landing", "half_winding"] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        house(&mut s, json!({"form": form, "turn": "left"}), None);
        run(&mut s, "railing.create", json!({"stair": 1}));
        let finds = |s: &mut Session| {
            let found = run(s, "model.check", json!({}));
            found.value["findings"].as_array().unwrap().len()
        };
        assert_eq!(finds(&mut s), 0, "{form}");
        let views = s.constructions();
        let floor = views.iter().find(|own| own.kind == "floor").unwrap();
        let middle = &floor.params["openings"][0]["middle"];
        let [x, y] = [0, 1].map(|at| middle[at].as_f64().unwrap() + 300.0);
        let railing = places(&s, "railing")[0].clone();
        let aside = json!({"floor": 1, "opening": 1, "at": [x, y]});
        let outcome = run(&mut s, "floor.opening", aside);
        let went = "Mit der Öffnung mitgegangen: Treppe 1, Umwehrung 1. ";
        assert!(texts(&outcome)[0].starts_with(went), "{form}: {outcome:?}");
        assert_eq!(places(&s, "stair"), [json!([300.0, 300.0])], "{form}");
        let moved = [0, 1].map(|at| railing[at].as_f64().unwrap() + 300.0);
        assert_eq!(places(&s, "railing"), [json!(moved)], "{form}");
        assert_eq!(finds(&mut s), 0, "{form}");
    }
}
