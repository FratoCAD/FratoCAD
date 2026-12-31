//! Cuts and notches that somebody made at a rafter keep what they belong to when the roof is changed: always the drawing is
//! compared with the roof drawn at once, in which the same is cut.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::sync::Arc;

use common::*;
use frato_command::{Cell, CommandHost, Outcome};
use frato_geom::DVec2;
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

const GABLE: House = House {
    shape: "gable",
    outline: &[[0, 0], [8000, 0], [8000, 6000], [0, 6000]],
    x: 3000.0,
};
const SHED: House = House {
    shape: "shed",
    ..GABLE
};
/// An L with wings 5000 wide. The common rafter of side 1 at 3340 leans against the ridge at y = 2500.
const ANGLE: House = House {
    shape: "hip",
    outline: &[
        [0, 0],
        [9000, 0],
        [9000, 5000],
        [5000, 5000],
        [5000, 9000],
        [0, 9000],
    ],
    x: 3340.0,
};

#[derive(Clone, Copy)]
struct House {
    shape: &'static str,
    outline: &'static [[i32; 2]],
    /// About where the rafter stands along side 1.
    x: f64,
}

/// The pitch and the overhang of all sides, and the pitch of side 3 if it has one of its own.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Roof(f64, f64, Option<f64>);

/// What is cut at the rafter, in measures that a change of the roof leaves alone. Level cuts lie so high over the lower corner
/// at the foot, plumb ones so far along the rafter from it, which is where the roof cuts its underside.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Work {
    /// At the underside, 200 long: so far from the foot or the head, named as `end` or only because it lies there.
    From(&'static str, f64, bool),
    /// The lower edge of such a notch lies so far in plan from the wall.
    Wall(f64),
    /// The upper edge of one at the top lies so far in plan from the ridge.
    Ridge(f64),
    Level(f64),
    Plumb(f64),
    Askew(f64),
    /// Plumb, so far along the rafter before the cut of the roof at its head.
    Head(f64),
}

/// A session with a roof, seen in the plan before it was turned.
struct Drawing {
    s: Session,
    turn: f64,
    rafter: u64,
    is: Roof,
    /// How the roof itself cuts the foot.
    eaves: &'static str,
}

impl Drawing {
    fn new(house: House, turn: f64, is: Roof) -> Self {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let turned = |[x, y]: &[i32; 2]| {
            let at = DVec2::from_angle(turn).rotate(DVec2::new((*x).into(), (*y).into()));
            [at.x, at.y, 0.0]
        };
        let outline: Vec<[f64; 3]> = house.outline.iter().map(turned).collect();
        let roof = json!({"outline": outline, "shape": house.shape, "pitch": is.0, "overhang": is.1,
            "height": 2600});
        run(&mut s, "roof.create", roof);
        let mut own = Self {
            s,
            turn,
            rafter: 0,
            is,
            eaves: "plumb",
        };
        if let Some(pitch) = is.2 {
            run(&mut own.s, "roof.edit", json!({"side": 3, "pitch": pitch}));
        }
        let rafters = own.s.elements().into_iter();
        let rafters = rafters.filter(|e| e.name == "Sparren").map(|e| e.id);
        let own_side = rafters.filter(|id| {
            let ([from, to], _) = own.ends(*id);
            to[1] - from[1] > 1.0 && (from[0] - house.x).abs() < 320.0
        });
        let own_side: Vec<u64> = own_side.collect();
        let away = |id: &u64| (own.ends(*id).0[0][0] - house.x).abs();
        let nearest = own_side.into_iter();
        let nearest = nearest.min_by(|a, b| away(a).total_cmp(&away(b)));
        own.rafter = nearest.unwrap();
        own
    }

    /// The lower corners of a rafter, and how long it is.
    fn ends(&self, id: u64) -> ([[f64; 3]; 2], f64) {
        let place = self.s.place(id).unwrap();
        let back = |[x, y, z]: [f64; 3]| {
            let at = DVec2::from_angle(-self.turn).rotate(DVec2::new(x, y));
            [at.x, at.y, z]
        };
        let elements = self.s.elements();
        let long = elements.iter().find(|e| e.id == id).unwrap().length;
        let (from, along) = (place.start, place.axis);
        let to = [0, 1, 2].map(|i| from[i] + along[i] * long);
        ([back(from), back(to)], long)
    }

    fn world(&self, [x, y, z]: [f64; 3]) -> [f64; 3] {
        let at = DVec2::from_angle(self.turn).rotate(DVec2::new(x, y));
        [at.x, at.y, z]
    }

    /// The cosine and the sine of its pitch.
    fn rise(&self) -> (f64, f64) {
        let ([from, to], long) = self.ends(self.rafter);
        ((to[1] - from[1]) / long, (to[2] - from[2]) / long)
    }

    fn cut(&mut self, work: Work) -> u64 {
        let ([from, to], long) = self.ends(self.rafter);
        let (cos, sin) = self.rise();
        let mut notch = json!({"elements": [self.rafter], "length": 200, "depth": 30});
        let at = match work {
            Work::Head(back) => {
                // The upper corner of the square end, 200 over the lower one, lies at the ridge.
                let back = back + 200.0 * sin / cos;
                let point = [to[0], to[1] - back * cos, to[2] - back * sin];
                let plane = json!({"elements": [self.rafter], "point": self.world(point),
                    "normal": self.world([0.0, 1.0, 0.0]), "keep": self.world(from)});
                let made = run(&mut self.s, "joint.plane_cut", plane);
                return made.value["joints"][0].as_u64().unwrap();
            }
            Work::From(end, at, is_named) => {
                if is_named || end == "end" {
                    notch["end"] = json!(end);
                }
                at
            }
            Work::Wall(y) => (y - from[1]) / cos,
            Work::Ridge(away) => {
                notch["side"] = json!("top");
                long - away / cos - 200.0
            }
            Work::Level(over) | Work::Plumb(over) | Work::Askew(over) => {
                let (point, normal) = match work {
                    Work::Level(_) => ([from[0], from[1], from[2] + over], [0.0, 0.0, 1.0]),
                    Work::Plumb(_) => (
                        [from[0], from[1] + over * cos, from[2] + over * sin],
                        [0.0, 1.0, 0.0],
                    ),
                    _ => (
                        [from[0], from[1] + over * cos, from[2] + over * sin],
                        [0.0, cos, sin],
                    ),
                };
                let keep = [to[0], to[1], to[2] + 1000.0];
                let plane = json!({"elements": [self.rafter], "point": self.world(point),
                    "normal": self.world(normal), "keep": self.world(keep)});
                let made = run(&mut self.s, "joint.plane_cut", plane);
                return made.value["joints"][0].as_u64().unwrap();
            }
        };
        notch["at"] = json!(at);
        let made = run(&mut self.s, "joint.recess", notch);
        made.value["joints"][0].as_u64().unwrap()
    }

    /// Changes all that is different in one step.
    fn change(&mut self, next: Roof) -> Outcome {
        let mut edit = json!({});
        if next.0 != self.is.0 {
            edit["pitch"] = json!(next.0);
        }
        if next.1 != self.is.1 {
            edit["overhang"] = json!(next.1);
        }
        let mut told = Outcome::default();
        if edit != json!({}) {
            told = run(&mut self.s, "roof.edit", edit);
        }
        if let Some(pitch) = next.2 {
            told = run(&mut self.s, "roof.edit", json!({"side": 3, "pitch": pitch}));
        }
        self.is = next;
        told
    }

    fn cut_eaves(&mut self, eaves: &'static str) {
        run(&mut self.s, "roof.frame", json!({"eaves_cut": eaves}));
        self.eaves = eaves;
    }

    fn save_and_open(&mut self) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("roof.frato");
        run(&mut self.s, "file.save", json!({"path": path}));
        let mut next = Session::new(Arc::new(KernelGeometry));
        run(&mut next, "file.open", json!({"path": path}));
        self.s = next;
    }

    /// Where a cut lies: the distance of a plane from the first corner of the wall, or the measures of a notch.
    fn place(&self, joint: u64) -> Vec<f64> {
        let params = joint_params(&self.s, joint);
        let list = |key: &str| -> Option<[f64; 3]> {
            serde_json::from_value(params.get(key)?.clone()).ok()
        };
        if let (Some(point), Some(normal)) = (list("point"), list("normal")) {
            let from: f64 = point.iter().zip(normal).map(|(a, b)| a * b).sum();
            // The normal may point to either side.
            let to: f64 = normal.iter().map(|part| part * 100.0).sum();
            return [normal[0], normal[1], normal[2], from]
                .map(|part| part * to.signum())
                .to_vec();
        }
        let from_end = params["end"] == json!("end");
        let at = params["at"].as_f64().unwrap();
        let (_, long) = self.ends(self.rafter);
        let length = params["length"].as_f64().unwrap();
        let at = if from_end { long - at - length } else { at };
        vec![at, length, params["depth"].as_f64().unwrap()]
    }

    /// The length of the rafter in the part list.
    fn sawn(&mut self) -> f64 {
        let name = json!({"elements": [self.rafter], "name": "Own"});
        run(&mut self.s, "edit.attributes", name);
        self.s.wait_idle();
        let parts = self.s.list("production", None).unwrap();
        let column = |key: &str| parts.columns.iter().position(|c| c.key == key).unwrap();
        let (names, lengths) = (column("name"), column("length"));
        let own = |cell: &Cell| matches!(cell, Cell::Text(text) if text == "Own");
        let row = parts.rows.iter().find(|row| own(&row.cells[names]));
        let Cell::Number { value, .. } = row.unwrap().cells[lengths] else {
            panic!("no length")
        };
        value
    }

    /// Compares the work with that in the roof drawn at once.
    fn assert_as_drawn_at_once(&self, house: House, works: &[(Work, u64)], what: &str) -> Self {
        let mut there = Self::new(house, self.turn, self.is);
        if self.eaves != there.eaves {
            there.cut_eaves(self.eaves);
        }
        for (work, joint) in works {
            let drawn = there.cut(*work);
            let (is, drawn) = (self.place(*joint), there.place(drawn));
            let is_same = is.iter().zip(&drawn).all(|(a, b)| (a - b).abs() < 0.01);
            assert!(is_same, "{what}, {work:?}: {is:?}, not {drawn:?}");
        }
        there
    }
}

/// Both changes in one step and one after the other, there and back. Beside the ways of the list each roof is saved and opened
/// between its changes once.
fn play(houses: &[House], ways: &[&[Roof]], works: &[Work]) {
    for (number, way) in ways.iter().enumerate() {
        for house in houses {
            for turn in [0.0, 23_f64.to_radians()] {
                let mut own = Drawing::new(*house, turn, way[0]);
                let made: Vec<(Work, u64)> =
                    works.iter().map(|work| (*work, own.cut(*work))).collect();
                for next in &way[1..] {
                    own.change(*next);
                    let what = format!("{}, way {number}, turned by {turn}, {next:?}", house.shape);
                    own.assert_as_drawn_at_once(*house, &made, &what);
                    if turn > 0.0 {
                        own.save_and_open();
                    }
                }
            }
        }
    }
}

/// The lower corner of the rafter lies at y = -500 with an overhang of 500 and a pitch of 0.6 radians: 200 high, it is cut plumb.
/// A notch 1500 along from there without a name begins at -500 + 1500 cos 0.6 = 738.0 from the wall. That stays, and so do
/// 1500 from a foot that was named and what takes wood from an end.
#[test]
fn a_notch_stays_at_its_end_or_at_its_place_in_the_building() {
    let start = Roof(0.6, 500.0, None);
    let ways: [&[Roof]; 4] = [
        &[
            start,
            Roof(0.6, 800.0, None),
            Roof(0.6, 600.0, None),
            Roof(0.7, 600.0, None),
            start,
        ],
        &[Roof(0.6, 800.0, None), start],
        &[start, Roof(0.7, 800.0, None), start],
        &[
            start,
            Roof(0.7, 500.0, None),
            Roof(0.7, 800.0, None),
            Roof(0.6, 800.0, None),
        ],
    ];
    let mut works = vec![
        Work::Wall(-500.0 + 1500.0 * 0.6_f64.cos()),
        Work::From("start", 1900.0, true),
        Work::From("start", 0.0, false),
        Work::From("end", 0.0, false),
    ];
    play(&[SHED], &ways, &works);
    works.push(Work::Ridge(500.0));
    play(&[GABLE, ANGLE], &ways, &works);
    // The ridge goes aside with another pitch behind. What was near it goes along, what was near the wall does not.
    let behind: [&[Roof]; 1] = [&[
        start,
        Roof(0.6, 500.0, Some(0.8)),
        Roof(0.6, 700.0, Some(0.7)),
    ]];
    play(&[GABLE], &behind, &works);
}

/// With the upper edge of a rafter 200 high at 0.6 radians 200 tan 0.6 = 136.8 further along than the lower one, plumb cuts
/// 150 and 250 along the upper edge lie 13.2 and 113.2 further in than that of the roof.
#[test]
fn cuts_by_hand_at_the_foot_keep_their_measures() {
    let start = Roof(0.6, 500.0, None);
    let ways: [&[Roof]; 3] = [
        &[start, Roof(0.35, 500.0, None), start],
        &[start, Roof(0.8, 500.0, None), start],
        &[
            start,
            Roof(0.35, 700.0, None),
            Roof(0.35, 500.0, None),
            Roof(0.8, 600.0, None),
        ],
    ];
    let over = 200.0 * 0.6_f64.tan();
    for plumb in [150.0 - over, 250.0 - over] {
        let works = [Work::Level(60.0), Work::Plumb(plumb), Work::Askew(300.0)];
        play(&[GABLE, SHED, ANGLE], &ways, &works);
    }
    // And it is sawn as long as before.
    for plumb in [150.0 - over, 250.0 - over] {
        let mut own = Drawing::new(GABLE, 0.0, start);
        for work in [Work::Level(60.0), Work::Plumb(plumb)] {
            own.cut(work);
        }
        let before = own.sawn();
        own.change(Roof(0.8, 500.0, None));
        own.change(start);
        let is = own.sawn();
        assert!((is - before).abs() < 0.01, "{is}, not {before}");
    }
}

/// The rafter of side 1 beside the wing leans against the ridge and is cut plumb 200 before it. With 0.75 on that side it ends
/// at a hip far below. The cut stays 200 before the ridge, where the rafters beside it end, and that is told. With 0.6 it is
/// back. Where side 3 becomes a gable there is no ridge any more, and the cut goes.
#[test]
fn a_cut_at_the_ridge_does_not_go_to_another_end() {
    let start = Roof(0.6, 500.0, None);
    let is_told = |told: &Outcome, words: &str| {
        let mut notes = told.notes.iter();
        notes.any(|note| note.de.contains(words))
    };
    let (off, gone) = ("nimmt jetzt nichts mehr weg", "nicht mehr gibt");
    for turn in [0.0, 23_f64.to_radians()] {
        let mut own = Drawing::new(ANGLE, turn, start);
        let head = |own: &Drawing, id: u64| own.ends(id).0[1];
        let cut_at = |own: &Drawing, y: f64| {
            json!({"elements": [own.rafter], "point": own.world([0.0, y, 0.0]),
                "normal": own.world([0.0, 1.0, 0.0]), "keep": own.world([0.0, y - 500.0, 0.0])})
        };
        // The ridge lies over the lower corner of the square end, by 200 square to the rafter.
        let (cos, sin) = own.rise();
        let before = head(&own, own.rafter)[1] - 200.0 * sin;
        let plane = cut_at(&own, before - 200.0 * cos);
        let made = run(&mut own.s, "joint.plane_cut", plane);
        let cut = made.value["joints"][0].as_u64().unwrap();
        let (place, sawn) = (own.place(cut), own.sawn());
        let told = run(&mut own.s, "roof.edit", json!({"side": 1, "pitch": 0.75}));
        assert!(is_told(&told, off), "{:?}", told.notes);
        assert!(head(&own, own.rafter)[1] < 1000.0);
        // The furthest of the others on this side ends at the ridge.
        let rafters = own.s.elements().into_iter();
        let rafters = rafters.filter(|e| e.name == "Sparren").map(|e| e.id);
        let on_side = rafters.filter(|id| {
            let [from, to] = own.ends(*id).0;
            to[1] - from[1] > 1.0 && from[1] < 0.0
        });
        let ridge = on_side.map(|id| head(&own, id)[1]).fold(0.0, f64::max);
        let (cos, sin) = own.rise();
        let is = own.place(cut);
        let far = is[3].abs();
        let ridge = ridge - 200.0 * sin;
        assert!(
            (far - (ridge - 200.0 * cos)).abs() < 0.01,
            "{is:?}, {ridge}"
        );
        own.save_and_open();
        let told = run(&mut own.s, "roof.edit", json!({"side": 1, "pitch": 0.6}));
        assert!(!is_told(&told, off), "{:?}", told.notes);
        let is = own.place(cut);
        let is_back = is.iter().zip(&place).all(|(a, b)| (a - b).abs() < 0.01);
        assert!(is_back, "{is:?}, not {place:?}");
        let is = own.sawn();
        assert!((is - sawn).abs() < 0.01, "{is}, not {sawn}");

        let mut own = Drawing::new(GABLE, turn, start);
        let (cos, _) = own.rise();
        let y = head(&own, own.rafter)[1] - 200.0 * cos;
        let plane = cut_at(&own, y);
        let made = run(&mut own.s, "joint.plane_cut", plane);
        let cut = made.value["joints"][0].as_u64().unwrap();
        let told = run(&mut own.s, "roof.edit", json!({"side": 3, "kind": "gable"}));
        assert!(is_told(&told, gone), "{:?}", told.notes);
        assert!(own.s.joints().iter().all(|joint| joint.id != cut));
    }
}

/// A window 1800 wide begins 1200 up the roof and parts the rafter in its middle. What was cut 1900 from the foot is told once
/// and lies where it was when the window goes; a notch 300 from the foot stays in the timber.
#[test]
fn a_notch_that_a_window_leaves_without_timber_is_told_and_comes_back() {
    let mut own = Drawing::new(GABLE, 0.0, Roof(0.6, 500.0, None));
    let ([from, _], long) = own.ends(own.rafter);
    let far = own.cut(Work::From("start", 1900.0, true));
    let near = own.cut(Work::From("start", 300.0, true));
    let places = [own.place(far), own.place(near)];
    let window = json!({"side": 1, "position": from[0] - 600.0, "up": 1200, "width": 1800,
        "length": 700});
    let told = run(&mut own.s, "roof.opening", window);
    assert!(own.ends(own.rafter).1 < 1900.0);
    let naming = |told: &Outcome, id: u64| {
        let words = format!("Aussparung {id} ");
        let notes = told.notes.iter();
        notes.filter(|note| note.de.contains(&words)).count()
    };
    let is = [naming(&told, far), naming(&told, near)];
    assert_eq!(is, [1, 0], "{:?}", told.notes);
    let gone = json!({"opening": 1, "remove": true});
    let told = run(&mut own.s, "roof.opening", gone);
    assert_eq!(naming(&told, far), 0, "{:?}", told.notes);
    assert!((own.ends(own.rafter).1 - long).abs() < 0.01);
    assert_eq!([own.place(far), own.place(near)], places);
}

#[test]
fn the_cut_at_a_chimney_stays_plumb_until_the_chimney_goes() {
    let mut own = Drawing::new(GABLE, 0., Roof(0.75_f64.atan(), 400., None));
    let ([from, _], _) = own.ends(own.rafter);
    let chimney =
        json!({"kind":"chimney","at":[from[0]-40.,1550,0],"width":400,"length":400,"clear":50});
    run(&mut own.s, "roof.opening", chimney);
    let id = own.cut(Work::Head(180.));
    own.change(Roof(0.5, 400., None));
    let normal = own.place(id);
    assert!(
        (normal[1] - 1.).abs() < 1e-8 && normal[2].abs() < 1e-8,
        "{normal:?}"
    );
    let said = run(
        &mut own.s,
        "roof.opening",
        json!({"opening":1,"remove":true}),
    );
    assert!(
        said.notes
            .iter()
            .any(|n| n.en.contains(&format!("Cut #{id} ("))),
        "{said:?}"
    );
}

/// What the roof does between two changes and takes back again: a rafter ends at a break or a window for a while, or its foot
/// is cut another way. Cuts and notches without timber go along meanwhile. Nothing depends on how the house is turned.
#[test]
fn a_break_a_window_and_another_cut_at_the_eaves_leave_no_trace() {
    let start = Roof(0.6, 500.0, None);
    let next = [Roof(0.6, 800.0, None), Roof(0.7, 600.0, None)];
    let window = |own: &Drawing| {
        let ([from, _], _) = own.ends(own.rafter);
        json!({"side": 1, "position": from[0] - 600.0, "up": 900, "width": 1800, "length": 1500})
    };
    let edit = |params: Value| ("roof.edit", params);
    let broken = |height: f64, pitch: f64| {
        edit(json!({"side": 1, "break_height": height, "break_pitch": pitch}))
    };
    let straight = || edit(json!({"side": 1, "straight": true}));
    let closed = || ("roof.opening", json!({"opening": 1, "remove": true}));
    let works = [
        Work::Wall(-500.0 + 1500.0 * 0.6_f64.cos()),
        Work::From("start", 1900.0, true),
        Work::From("end", 900.0, true),
        Work::Level(60.0),
        Work::Plumb(113.2),
        Work::Head(600.0),
    ];
    for house in [GABLE, SHED] {
        for turn in [0.0, 23_f64.to_radians(), 90_f64.to_radians()] {
            let mut own = Drawing::new(house, turn, start);
            let mut works = works.to_vec();
            if house.shape == "gable" {
                works.push(Work::Ridge(500.0));
            }
            let made: Vec<(Work, u64)> = works.iter().map(|work| (*work, own.cut(*work))).collect();
            let ways = [
                (broken(1500.0, 0.4), straight()),
                (broken(500.0, 0.75), straight()),
                (("roof.opening", window(&own)), closed()),
            ];
            for ((there, params), (back, undone)) in ways {
                run(&mut own.s, there, params);
                for roof in next.into_iter().chain([start]) {
                    own.change(roof);
                }
                own.change(next[0]);
                // The ridge moves, the lower rafter does not.
                if house.shape == "gable" {
                    own.change(Roof(0.6, 800.0, Some(0.7)));
                }
                run(&mut own.s, back, undone);
                let what = format!("{}, {there}, turned by {turn}", house.shape);
                own.assert_as_drawn_at_once(house, &made, &what);
                own.change(Roof(0.6, 500.0, own.is.2.map(|_| 0.6)));
            }
            for eaves in ["level", "square", "plumb"] {
                own.cut_eaves(eaves);
                for roof in next.into_iter().chain([start]) {
                    let what = format!("{}, {eaves}, turned by {turn}, {roof:?}", house.shape);
                    own.assert_as_drawn_at_once(house, &made, &what);
                    own.change(roof);
                }
            }
            own.assert_as_drawn_at_once(house, &made, "back again");
        }
    }
}

/// A chamfer runs along the edge of a rafter: with another pitch and another overhang it leaves as much of both ends as before.
#[test]
fn a_chamfer_keeps_its_distance_from_both_ends_of_a_rafter() {
    let mut drawing = Drawing::new(SHED, 0.0, Roof(0.6, 500.0, None));
    let chamfer = json!({"elements": [drawing.rafter], "edges": "bottom_front", "size": 12.0,
        "from_start": 700.0, "from_end": 400.0});
    let made = run(&mut drawing.s, "joint.chamfer", chamfer);
    let joint = made.value["joints"][0].as_u64().unwrap();
    for next in [Roof(0.7, 500.0, None), Roof(0.7, 900.0, None)] {
        drawing.change(next);
        let shown = joint_params(&drawing.s, joint);
        assert_eq!(shown["edges"], json!("bottom_front"));
        for (name, wanted) in [("size", 12.0), ("from_start", 700.0), ("from_end", 400.0)] {
            let is = shown[name].as_f64().unwrap();
            assert!((is - wanted).abs() < 1e-6, "{name}: {is}");
        }
    }
}

/// A head at the foot of a rafter is measured from the plumb cut there, and stays so with another pitch, overhang and section:
/// a slope takes a triangle whose two sides stand at 90 degrees less the pitch.
#[test]
fn a_head_stays_at_the_plumb_foot_of_its_rafter() {
    let mut drawing = Drawing::new(GABLE, 0.3, Roof(0.6, 500.0, None));
    let id = drawing.rafter;
    let values = json!({"elements": [id], "shape": "slope", "length": 150.0, "depth": 90.0});
    let made = run(&mut drawing.s, "joint.head", values);
    let joint = made.value["joints"][0].as_u64().unwrap();
    assert_eq!(made.value["joints"].as_array().unwrap().len(), 1);
    for next in [
        Roof(0.6, 500.0, None),
        Roof(0.7, 500.0, None),
        Roof(0.7, 900.0, None),
    ] {
        if next != drawing.is {
            drawing.change(next);
        }
        let elements = drawing.s.elements();
        let width = elements.iter().find(|e| e.id == id).unwrap().width;
        let mut wood_with = |enabled: bool| {
            let set = json!({"joint": joint, "enabled": enabled});
            run(&mut drawing.s, "joint.edit", set);
            wood(&mut drawing.s, id).0
        };
        let gone = wood_with(false) - wood_with(true);
        let wanted = 0.5 * 150.0 * 90.0 * next.0.cos() * width;
        assert!(
            (gone - wanted).abs() < 1e-2,
            "{next:?}: {gone} instead of {wanted}"
        );
    }
}
