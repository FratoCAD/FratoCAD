//! The list of building parts for energy advice. Areas, masses and heat capacities are worked out by hand in
//! `docs/specs/building-envelope.md`, section 6, or beside the case.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::float_cmp
)]

mod common;

use std::path::Path;

use calamine::{Data, Reader, Xlsx, open_workbook};
use common::{Fake, made, newest, run, run_err};
use frato_command::{CommandHost, Outcome};
use frato_io_native::{Format, Package};
use frato_session::Session;
use serde_json::{Value, json};

const LIST: &str = "list.envelope";
const SET: &str = "envelope.set";
const LAYERED: &str =
    "platte 15 Innenputz; platte 300 Kalkstein; platte 120 Schaum; platte 10 Außenputz";

/// With materials of round values: density, thermal conductivity, heat capacity.
fn session() -> Session {
    let (mut s, _) = Fake::session();
    for (name, density, lambda, capacity) in [
        ("Innenputz", 1500.0, 0.70, 1000.0),
        ("Kalkstein", 1800.0, 0.99, 1000.0),
        ("Schaum", 20.0, 0.035, 1270.0),
        ("Außenputz", 1900.0, 1.0, 1000.0),
        ("Ziegel", 1400.0, 0.58, 1000.0),
        // 0.584 m²K/W at 100 mm.
        ("Boden", 1000.0, 0.1 / 0.584, 1000.0),
    ] {
        let row = json!({"name": name, "kind": "mineral", "density": density, "lambda": lambda,
            "heat_capacity": capacity});
        run(&mut s, "material.set", row);
    }
    s
}

/// The inner corners of walls of this thickness around a rectangle, anticlockwise from the left in front.
fn inner([x, y]: [f64; 2], thick: f64) -> [[f64; 2]; 4] {
    let (x, y) = ([thick, x - thick], [thick, y - thick]);
    [[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]]
}

fn turned([x, y]: [f64; 2], degrees: f64) -> [f64; 2] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    [x * cos - y * sin, x * sin + y * cos]
}

fn survey_point(turn: f64) -> impl Fn([f64; 2]) -> [f64; 2] + Copy {
    move |p| {
        let [x, y] = turned(p, turn);
        [x + if turn == 0. { 0. } else { 80_000. }, y]
    }
}

fn walls(s: &mut Session, corners: &[[f64; 2]], base: f64, more: &Value) {
    for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        let [start, end] = [from, to].map(|[x, y]| [*x, *y, base]);
        let mut wall = json!({"start": start, "end": end});
        let more = more.as_object().unwrap().clone();
        wall.as_object_mut().unwrap().extend(more);
        run(s, "wall.create", wall);
    }
}

/// 10 x 8 m outside, 3 m high, walls 1 in front, 2 on the right, 3 behind, 4 on the left.
fn house(s: &mut Session, layers: &str, thick: f64, degrees: f64) {
    let corners = inner([10_000.0, 8000.0], thick).map(|own| turned(own, degrees));
    walls(
        s,
        &corners,
        0.0,
        &json!({"height": 3000, "layers": layers, "storey": "EG"}),
    );
}

fn list(s: &mut Session) -> Value {
    run(s, LIST, json!({})).value
}

fn of_kind<'a>(list: &'a Value, kind: &str) -> Vec<&'a Value> {
    let parts = list["parts"].as_array().unwrap().iter();
    parts.filter(|own| own["kind"] == kind).collect()
}

/// The rows of a part with what each borders on and its gross area.
fn borders(list: &Value, part: &str) -> Vec<(String, f64)> {
    let parts = list["parts"].as_array().unwrap().iter();
    let own = parts.filter(|own| own["part"] == part);
    let own = own.map(|own| {
        let borders = own["borders"].as_str().unwrap().to_owned();
        (borders, own["gross_m2"].as_f64().unwrap())
    });
    let mut own: Vec<(String, f64)> = own.collect();
    own.sort_by(|a, b| a.0.cmp(&b.0));
    own
}

fn says(outcome: &Outcome, part: &str) -> bool {
    outcome.notes.iter().any(|note| note.de.contains(part))
}

#[track_caller]
fn assert_near(value: &Value, wanted: f64, by: f64) {
    let got = value.as_f64().unwrap_or(f64::NAN);
    assert!((got - wanted).abs() <= by, "{value} for {wanted}");
}

/// Saves the drawing with a change to its text, and opens it.
fn reopened(s: &mut Session, change: &dyn Fn(&mut Value)) -> Outcome {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("house.frato");
    run(s, "file.save", json!({"path": path}));
    let format = newest();
    let mut document = format.load::<Value>(&path).unwrap().package.document;
    change(&mut document);
    format.save(&path, &Package::new(document)).unwrap();
    run(s, "file.open", json!({"path": path}))
}

fn recipes<'a>(document: &'a mut Value, kind: &str) -> Vec<&'a mut Value> {
    let all = document["constructions"].as_array_mut().unwrap().iter_mut();
    let all = all.map(|own| &mut own["recipe"]);
    all.filter(|own| own["kind"] == kind).collect()
}

/// The wall with this number in a file.
fn in_file(document: &mut Value, number: u64) -> &mut Value {
    let walls = recipes(document, "walls").into_iter();
    let mut walls = walls.flat_map(|own| own["set"]["walls"].as_array_mut().unwrap());
    walls.find(|own| own["id"] == number).unwrap()
}

#[test]
fn walls_have_their_outer_length_and_a_direction() {
    let directions = |s: &mut Session| -> Vec<(f64, Value, Value)> {
        let list = list(s);
        let walls = of_kind(&list, "wall").into_iter();
        let walls = walls.map(|own| {
            assert_eq!(
                (&own["borders"], &own["pitch"]),
                (&json!("outside"), &json!(90.0))
            );
            let area = own["gross_m2"].as_f64().unwrap();
            (area, own["azimuth"].clone(), own["compass"].clone())
        });
        walls.collect()
    };
    let expected = |own: [(u16, &str); 4]| -> Vec<(f64, Value, Value)> {
        let own = own.into_iter().zip([30.0, 24.0, 30.0, 24.0]);
        own.map(|((azimuth, compass), area)| (area, json!(azimuth), json!(compass)))
            .collect()
    };
    let square = [(180, "S"), (90, "E"), (0, "N"), (270, "W")];
    let skew = [(157, "SE"), (67, "NE"), (337, "NW"), (247, "SW")];
    for (degrees, north, wanted) in [(0.0, 0, square), (23.0, 0, skew), (0.0, 23, skew)] {
        let mut s = session();
        house(&mut s, "platte 300 Kalkstein", 300.0, degrees);
        let outcome = run(&mut s, LIST, json!({}));
        assert!(says(&outcome, "wo Norden ist"));
        assert!(outcome.value["parts"][0]["compass"].is_null());
        run(&mut s, "project.data", json!({"north": north.to_string()}));
        assert_eq!(directions(&mut s), expected(wanted), "{degrees}, {north}");
    }
}

/// At 1 m high the unrounded areas in the energy calculation give lengths
/// in metres. Check each face as well as the whole outer perimeter.
#[test]
fn skew_faces_end_at_the_corners_of_the_outer_plan() {
    let check = |s: &mut Session, lengths: &[f64], turn: f64, thickness: f64| {
        let energy = run(s, "list.energy", json!({})).value;
        let parts = energy["states"][0]["parts"].as_array().unwrap();
        let outside = parts.iter().filter(|p| p["borders"] == "outside");
        let total: f64 = outside.clone().map(|p| p["net_m2"].as_f64().unwrap()).sum();
        for (i, length) in lengths.iter().enumerate() {
            let wall = format!("wall {}", i + 1);
            let row = outside.clone().find(|p| p["part"] == wall).unwrap();
            assert_near(&row["net_m2"], length / 1000., 0.00001);
        }
        assert_near(&json!(total), lengths.iter().sum::<f64>() / 1000., 0.00001);
        // Divide the first face at its left corner with a second heated room.
        let points = [[-100., 0.], [-100., -2000.], [2800., -2000.], [2800., 0.]]
            .map(|[x, y]| turned([x, y - thickness], turn));
        annexe(s, &points, 1000., 200., "");
        let (whole, shared) = wall_shares(s, "wall 1", "heated");
        assert!(shared > 0. && shared < whole);
        assert_near(&json!(whole), lengths[0] / 1000., 0.00001);
    };
    for angle in [60_f64, 70., 90., 110., 135.] {
        let (sin, cos) = angle.to_radians().sin_cos();
        let (back, depth) = (10000. - 4000. * cos, 4000. * sin);
        for (turn, right) in [(0., 340.), (23., 200.)] {
            let mut s = session();
            let corners =
                [[0., 0.], [10000., 0.], [back, depth], [0., depth]].map(|p| turned(p, turn));
            for (i, (start, end)) in corners
                .iter()
                .zip(corners.iter().cycle().skip(1))
                .enumerate()
            {
                let layers = if i == 1 && right == 200. {
                    "platte 200 Ziegel"
                } else {
                    "platte 15 Innenputz; platte 300 Ziegel; platte 25 Innenputz"
                };
                run(
                    &mut s,
                    "wall.create",
                    json!({"start":[start[0],start[1],0],
                    "end":[end[0],end[1],0], "height":1000, "layers":layers}),
                );
            }
            // The right corners are supplementary. Offset the right line by
            // right/sin horizontally; moving front and back adds ±340 cot α.
            check(
                &mut s,
                &[
                    10340. + (right + 340. * cos) / sin,
                    4000. + 680. / sin,
                    back + 340. + (right - 340. * cos) / sin,
                    depth + 680.,
                ],
                turn,
                340.,
            );
        }
    }
    // A diagonal step back: the 135° turn adds what the 225° turn takes away.
    let mut s = session();
    let step = [
        [0., 0.],
        [8000., 0.],
        [8000., 6000.],
        [5000., 6000.],
        [3000., 4000.],
        [0., 4000.],
    ];
    walls(
        &mut s,
        &step,
        0.,
        &json!({"height":1000,"layers":"platte 340 Ziegel"}),
    );
    let extra = 340. * (2_f64.sqrt() - 1.);
    check(
        &mut s,
        &[
            8680.,
            6680.,
            3340. + extra,
            2000. * 2_f64.sqrt(),
            3340. - extra,
            4680.,
        ],
        0.,
        340.,
    );

    // A joint in the middle of the wall must not take away the full 200 mm.
    let mut s = session();
    let square = inner([9000., 6000.], 0.).map(|p| turned(p, -55.));
    walls(
        &mut s,
        &square,
        0.,
        &json!({"height":1000,"layers":"platte 100 Ziegel; platte 100 Ziegel"}),
    );
    check(&mut s, &[9400., 6400., 9400., 6400.], -55., 200.);

    // L plan: wall 4 gains 340 at the top and loses 120 at the inside turn.
    let mut s = session();
    let order = [
        [0., 0.],
        [11000., 0.],
        [11000., 5000.],
        [6000., 5000.],
        [6000., 9000.],
        [0., 9000.],
    ]
    .map(|p| turned(p, 23.));
    let thick = "platte 15 Innenputz; platte 285 Ziegel; platte 40 Innenputz";
    let layers = [
        thick,
        thick,
        "platte 60 Ziegel; platte 60 Ziegel",
        "platte 200 Ziegel",
        thick,
        thick,
    ];
    for ((start, end), layer) in order.iter().zip(order.iter().cycle().skip(1)).zip(layers) {
        run(
            &mut s,
            "wall.create",
            json!({"start":[start[0],start[1],0],
            "end":[end[0],end[1],0],"height":1000,"layers":layer}),
        );
    }
    check(
        &mut s,
        &[11680., 5460., 5140., 4220., 6540., 9680.],
        23.,
        340.,
    );

    // Both storeys give the same outer corner over 200 mm of height.
    // Front length 9000 + 340 + 340 cot(35°), times 2.5 m = 24.564 m².
    let mut s = session();
    let back = 9000. - 5500. / 70_f64.to_radians().tan();
    let plan = [[0., 0.], [9000., 0.], [back, 5500.], [0., 5500.]];
    for (z, name) in [(0., "Low"), (2300., "High")] {
        walls(
            &mut s,
            &plan,
            z,
            &json!({"height":2500,"layers":thick,"storey":name}),
        );
    }
    let energy = run(&mut s, "list.energy", json!({})).value;
    let parts = energy["states"][0]["parts"].as_array().unwrap();
    for wall in ["wall 1", "wall 5"] {
        let row = parts.iter().find(|p| p["part"] == wall).unwrap();
        assert_near(&row["net_m2"], 24.564, 0.0005);
    }
    annexe(
        &mut s,
        &[
            [-100., -340.],
            [-100., -2340.],
            [2800., -2340.],
            [2800., -340.],
        ],
        2500.,
        200.,
        "Low",
    );
    assert_near(
        &json!(wall_shares(&mut s, "wall 1", "heated").0),
        24.564,
        0.0005,
    );
}

/// Three walls (or five for a projection past both ends); the house closes the fourth side.
fn annexe(s: &mut Session, points: &[[f64; 2]], height: f64, thickness: f64, storey: &str) {
    for pair in points.windows(2) {
        let [start, end] = [pair[0], pair[1]].map(|[x, y]| [x, y, 0.]);
        let mut wall = json!({"start":start,"end":end,"height":height,
            "layers":format!("platte {thickness} Ziegel")});
        if !storey.is_empty() {
            wall["storey"] = json!(storey);
        }
        run(s, "wall.create", wall);
    }
}

/// Without openings net is gross. Unlike list.envelope this gives the unrounded shares.
fn wall_shares(s: &mut Session, wall: &str, border: &str) -> (f64, f64) {
    let energy = run(s, "list.energy", json!({})).value;
    let parts = energy["states"][0]["parts"].as_array().unwrap();
    let rows = parts.iter().filter(|row| row["part"] == wall);
    let area = |row: &Value| row["net_m2"].as_f64().unwrap();
    (
        rows.clone().map(area).sum(),
        rows.filter(|row| row["borders"] == border).map(area).sum(),
    )
}

#[test]
fn an_annexe_divides_but_never_shortens_the_outer_face() {
    // East face: 8 × 2.8 = 22.4. Four metres flush or inset: 4 × 2.8 = 11.2 each.
    for turn in [0., 23.] {
        let point = survey_point(turn);
        for (from, to, thick, height) in [
            (0., 4000., 240., 2800.),
            (4000., 8000., 240., 2800.),
            (0., 8000., 365., 2800.),
            (1000., 5000., 115., 2800.),
            (-1000., 9000., 240., 2800.),
            (0., 4000., 240., 2000.),
        ] {
            let mut s = session();
            walls(
                &mut s,
                &inner([10000., 8000.], 365.).map(point),
                0.,
                &json!({"height":2800,"layers":"platte 365 Ziegel","storey":"EG"}),
            );
            let (low, high) = (from + thick, to - thick);
            let mut points = vec![
                [10000., low],
                [14000. - thick, low],
                [14000. - thick, high],
                [10000., high],
            ];
            if from < 0. {
                points.insert(0, [10000., 0.]);
                points.push([10000., 8000.]);
            }
            let points: Vec<_> = points.into_iter().map(point).collect();
            annexe(&mut s, &points, height, thick, "EG");
            if height < 2800. {
                // A lid on the low room: its top is at 2 m.
                let outline =
                    [[10000., from], [14000., from], [14000., to], [10000., to]].map(|p| {
                        let [x, y] = point(p);
                        [x, y, height - 180.]
                    });
                run(
                    &mut s,
                    "floor.create",
                    json!({"outline":outline,"joist_height":180,"above":"none","lift_above":false}),
                );
            }
            for border in ["heated", "unheated"] {
                if border == "unheated" {
                    let [x, y] = point([5000., 4000.]);
                    run(
                        &mut s,
                        "room.name",
                        json!({"at":[x,y,1000.],"name":"Living"}),
                    );
                }
                let (total, shared) = wall_shares(&mut s, "wall 2", border);
                let wanted = (to - from).min(8000.) * height / 1e6;
                assert!(
                    (total - 22.4).abs() < 0.00001 && (shared - wanted).abs() < 0.00001,
                    "{turn}° {from}..{to} × {height}, {border}: {total}, shared {shared} for {wanted}"
                );
            }
        }
    }
}

#[test]
fn an_old_wall_with_a_new_door_loses_only_the_door_from_its_heated_face() {
    let mut s = session();
    house(&mut s, LAYERED, 445., 0.);
    run(
        &mut s,
        "building.mark",
        json!({"mark":"existing","all":true}),
    );
    run(
        &mut s,
        "wall.opening",
        json!({"wall":1,"position":1000,"width":885,"height":2000,"kind":"door"}),
    );
    // 10 by 3 outside less 0.885 by 2.
    let after = list(&mut s);
    assert_eq!(after["parts"][0]["net_m2"], 28.23);
    run(
        &mut s,
        "building.mark",
        json!({"wall":1,"mark":"demolished"}),
    );
    // Removing the outside wall opens the only heated room.
    assert!(s.execute(LIST, &json!({})).is_err());
}

#[test]
fn openings_and_the_sides_of_a_roof_have_rows_of_their_own() {
    let mut s = session();
    house(&mut s, LAYERED, 445.0, 0.0);
    run(&mut s, "project.data", json!({"north": "0"}));
    for (position, width, height, sill, kind) in [
        (500, 2000, 1200, 900, "window"),
        (3500, 1000, 2100, 0, "door"),
        (5500, 2000, 1200, 900, "window"),
    ] {
        let opening = json!({"wall": 1, "position": position, "width": width, "height": height,
            "sill": sill, "kind": kind});
        run(&mut s, "wall.opening", opening);
    }
    let own = list(&mut s);
    let front = &own["parts"][0];
    assert_eq!(
        (&front["gross_m2"], &front["net_m2"]),
        (&json!(30.0), &json!(23.1))
    );
    let openings = of_kind(&own, "opening");
    let areas: Vec<&Value> = openings.iter().map(|own| &own["net_m2"]).collect();
    assert_eq!(areas, [&json!(2.4), &json!(2.1), &json!(2.4)]);
    assert!(
        openings
            .iter()
            .all(|own| own["azimuth"] == 180 && own["u_value"].is_null())
    );
    assert_eq!(
        own["missing"]["u_value"],
        json!(["opening 1", "opening 2", "opening 3"])
    );
    assert_eq!(own["missing"]["mass"], json!([]));
    assert_eq!(own["missing"]["heat_capacity"], json!([]));
    let front = own["sums"].as_array().unwrap().iter();
    let mut front = front.filter(|own| own["kind"] == "wall" && own["compass"] == "S");
    assert_eq!(front.next().unwrap()["net_m2"], 23.1);

    // 10 · 4 √2 on each side, without the overhang.
    let roof = json!({"pitch": 45_f64.to_radians(), "overhang": 500});
    run(&mut s, "roof.create", roof);
    let own = list(&mut s);
    let sides = of_kind(&own, "roof");
    assert_eq!(sides.len(), 2, "{sides:?}");
    for (side, compass) in sides.iter().zip(["S", "N"]) {
        assert_near(&side["gross_m2"], 56.57, 0.011);
        assert_eq!(
            (&side["pitch"], &side["compass"]),
            (&json!(45.0), &json!(compass))
        );
    }
}

#[test]
fn layers_give_mass_heat_capacity_and_u_value() {
    for degrees in [0., 23.] {
        let mut framed = session();
        run(
            &mut framed,
            "material.set",
            json!({"name":"Timber","kind":"solid",
            "density":400,"heat_capacity":1800,"lambda":0.13}),
        );
        let mut wool = json!({"name":"Wool","kind":"mineral","density":40,"heat_capacity":900});
        run(&mut framed, "material.set", wool.clone());
        walls(
            &mut framed,
            &inner([5000., 4000.], 0.).map(survey_point(degrees)),
            0.,
            &json!({"height":2500,"layers":"studs 160 Timber + Wool"}),
        );
        let before = list(&mut framed);
        wool["lambda"] = json!(0.04);
        run(&mut framed, "material.set", wool);
        let after = list(&mut framed);
        assert!(before["parts"][0]["u_value"].is_null());
        // Three plates and n studs: (180 L + n × 60 × 2320) / (2500 L).
        // Wall 1: L = 5320, n = 11, share 0.187128. Wall 2 runs through just one
        // corner: L = 4160, n = 9, share 0.192462, U = 0.334339 at 0.13 and 0.04.
        assert_eq!(after["parts"][0]["u_value"], 0.332);
        let energy = run(&mut framed, "list.energy", json!({})).value;
        let parts = energy["states"][0]["parts"].as_array().unwrap();
        let side = parts.iter().find(|p| p["part"] == "wall 2").unwrap();
        // Heat loss still takes the outside area, 4.32 × 2.5 m².
        assert_near(&side["w_per_k"], 3.610862, 0.00001);
        for house in [before, after] {
            assert_near(&house["parts"][0]["mass_kg_m2"], 17.179, 0.05);
            // Walls 3 and 4: (5160, 10), (4000, 8). Shares × outside areas × 0.16 m:
            // 1.43047 m³ timber, 6.28153 wool. 572.19 + 251.26 kg;
            // 572.19 × 0.5 + 251.26 × 0.25 Wh/K.
            assert_eq!(house["mass_kg"], 823.);
            assert_eq!(house["heat_capacity_wh_k"], 349.);
        }
    }

    let mut s = session();
    house(&mut s, LAYERED, 445.0, 0.0);
    // 22.5 + 540 + 2.4 + 19; 584 548 / 3600; (22.5 + 85 · 1.8) / 3.6; 1 / (0.17 + 0.0214 + 0.3030 + 3.4286 + 0.01).
    let outer = list(&mut s);
    let outer = &outer["parts"][0];
    for (key, value, by) in [
        ("mass_kg_m2", 583.9, 0.0),
        ("heat_capacity", 162.4, 0.0),
        ("heat_capacity_inside", 48.75, 0.06),
        ("u_value", 0.254, 0.0),
    ] {
        assert_near(&outer[key], value, by);
    }

    // A wall of 175 across, 315 kg/m²: 87.5 mm count from each side.
    let across = json!({"start": [5000, 445, 0], "end": [5000, 7555, 0], "height": 3000,
        "layers": "platte 175 Kalkstein"});
    let number = made(&run(&mut s, "wall.create", across), "wall");
    let own = list(&mut s);
    let inner = own["parts"].as_array().unwrap().iter();
    let inner: Vec<&Value> = inner
        .filter(|own| own["part"] == format!("wall {number}"))
        .collect();
    let [inner] = inner[..] else {
        panic!("{inner:?}");
    };
    assert_eq!(inner["borders"], "heated");
    assert!(inner["azimuth"].is_null());
    assert_eq!(inner["mass_kg_m2"], 315.0);
    assert_eq!(inner["heat_capacity"], 87.5);
    assert_near(&inner["heat_capacity_sides"][0], 43.75, 0.06);
    assert_eq!(inner["heat_capacity_inside"], 87.5);
    // 7.11 long between the outer walls.
    assert_near(&inner["gross_m2"], 7.11 * 3.0, 0.01);

    // As a bare outer wall 100 mm count.
    let mut s = session();
    house(&mut s, "platte 175 Kalkstein", 175.0, 0.0);
    let own = list(&mut s);
    assert_eq!(own["parts"][0]["heat_capacity"], 87.5);
    assert_eq!(own["parts"][0]["heat_capacity_inside"], 50.0);
}

/// The house of 1962: 9.99 x 8.49 m outside, brick between two plasters, on the ground.
#[test]
fn a_house_that_was_measured_has_the_areas_of_the_survey() {
    let mut s = session();
    let corners = inner([9990.0, 8490.0], 340.0);
    let layers = "platte 15 Innenputz; platte 300 Ziegel; platte 25 Außenputz";
    walls(
        &mut s,
        &corners,
        0.0,
        &json!({"height": 2500, "layers": layers}),
    );
    run(&mut s, "project.data", json!({"north": "0"}));
    let outline = [
        [0, 0, -100],
        [9990, 0, -100],
        [9990, 8490, -100],
        [0, 8490, -100],
    ];
    run(&mut s, "floor.create", json!({"outline": outline}));
    // S 2.01 x 1.38, 1.26 x 1.13, 1.01 x 2.13; N 1.38 x 1.26, 0.63 x 0.76, 1.01 x 2.13; E and W 1.25 x 1.26.
    for (wall, position, width, height) in [
        (1, 500, 2010, 1380),
        (1, 3500, 1260, 1130),
        (1, 6000, 1010, 2130),
        (3, 500, 1380, 1260),
        (3, 3000, 630, 760),
        (3, 6000, 1010, 2130),
        (2, 3000, 1250, 1260),
        (4, 3000, 1250, 1260),
    ] {
        let opening = json!({"wall": wall, "position": position, "width": width, "height": height,
            "sill": if height > 2000 { 0 } else { 800 }});
        run(&mut s, "wall.opening", opening);
    }
    let own = list(&mut s);
    let walls = of_kind(&own, "wall");
    // 24.975 - 2.7738 - 1.4238 - 2.1513; 21.225 - 1.575; 24.975 - 1.7388 - 0.4788 - 2.1513.
    for (wall, gross, net) in [
        (0, 24.975, 18.6261),
        (1, 21.225, 19.65),
        (2, 24.975, 20.6061),
        (3, 21.225, 19.65),
    ] {
        assert_near(&walls[wall]["gross_m2"], gross, 0.0051);
        assert_near(&walls[wall]["net_m2"], net, 0.0051);
        assert_near(&walls[wall]["u_value"], 1.36, 0.005);
        assert_eq!(walls[wall]["mass_kg_m2"], 490.0);
        assert_eq!(walls[wall]["heat_capacity"], 136.1);
        assert_eq!(walls[wall]["heat_capacity_inside"], 39.3);
    }
    assert_eq!(borders(&own, "floor 1"), [("ground".to_owned(), 84.82)]);
}

/// Ground storey of two rooms, a floor, and an attic without a room: what is heated, and what each part borders on.
#[test]
fn a_part_is_divided_where_its_other_side_changes() {
    let mut s = session();
    house(&mut s, "platte 300 Kalkstein", 300.0, 0.0);
    // 200 thick from 5900 on, so 5.6 and 3.6 m of the 9.4 inside.
    let across = json!({"start": [5900, 300, 0], "end": [5900, 7700, 0], "height": 3000,
        "layers": "platte 200 Kalkstein", "storey": "EG"});
    run(&mut s, "wall.create", across);
    for z in [-300, 3000] {
        let outline = [[0, 0, z], [10_000, 0, z], [10_000, 8000, z], [0, 8000, z]];
        run(&mut s, "floor.create", json!({"outline": outline}));
    }
    let all = |own: &str, area: f64| vec![(own.to_owned(), area)];
    let own = list(&mut s);
    assert_eq!(borders(&own, "wall 1"), all("outside", 30.0));
    assert_eq!(borders(&own, "wall 5"), all("heated", 22.2));
    assert_eq!(borders(&own, "floor 1"), all("ground", 80.0));

    // Only the left room is heated: the wall across is an outer wall of the warm part, and the others end at its middle.
    run(&mut s, "room.name", json!({"room": 1, "name": "Wohnen"}));
    let outcome = run(&mut s, LIST, json!({}));
    assert!(says(&outcome, "Nicht beheizt, weil sie keinen Namen haben"));
    // From the middle of the wall across to the outer corner, 4 m.
    assert!(says(&outcome, "Wand 1 ohne 12,00 m², Wand 3 ohne 12,00 m²"));
    let own = outcome.value;
    let heated: Vec<&Value> = own["rooms"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| &r["heated"])
        .collect();
    assert_eq!(heated, [&json!(true), &json!(false)]);
    let shares = [borders(&own, "wall 1"), borders(&own, "wall 3")];
    let floors = [borders(&own, "floor 1"), borders(&own, "floor 2")];
    assert_eq!(borders(&own, "wall 5"), all("unheated", 22.2));
    assert_eq!(borders(&own, "wall 2"), []);
    // From the outer corner to the middle of the wall across, 6000 from the corner on both.
    for own in shares {
        assert_eq!(own, all("outside", 18.0));
    }
    // 80 m² by the areas of the rooms, 5.6 of 9.2.
    let part = 80.0 * 5.6 / 9.2;
    assert!(
        (floors[0][0].1 - part).abs() < 0.02,
        "{floors:?} for {part}"
    );
    assert_eq!((floors[0].len(), floors[0][0].0.as_str()), (1, "ground"));
}

/// Without terrain a slab beside a cellar looks just like a deck over a passage.
/// At U = 1 the loss in W/K is the area in m², or 0.6 times that when ground is entered.
#[test]
fn free_undersides_above_the_lowest_storey_need_a_ground_entry() {
    for (case, turn, floor, area) in [
        ("cellar", 0., 2, 5. * 8.),
        ("outer", 0., 2, 5. * 8.),
        ("joint", 23., 2, 5.182 * 8.),
        ("passage", 23., 2, 3. * 8.),
        ("bay", 0., 2, 1.2 * 3.),
        ("porch", 0., 2, 4. * 4.),
        ("piles", 0., 2, 4. * 8.),
        ("garage", 0., 1, 5.635 * 7.27),
    ] {
        let mut s = session();
        let point = survey_point(turn);
        let room = |s: &mut Session, left, right, base, height, storey: &str| {
            let outer = case == "outer";
            let ends = inner([right - left, 8000.], if outer { 0. } else { 365. })
                .map(|[x, y]| point([left + x, y]));
            walls(
                s,
                &ends,
                base,
                &json!({"height":height,"storey":storey,"layers":"platte 365 Ziegel",
                "side":if outer {"left"} else {"right"}}),
            );
        };
        let slab = |s: &mut Session, left, right, bottom, top, z: f64| {
            let outline = [[left, bottom], [right, bottom], [right, top], [left, top]].map(|p| {
                let [x, y] = point(p);
                [x, y, z - 200.]
            });
            run(
                s,
                "floor.create",
                json!({"outline":outline,"joist_height":200,"above":"none","lift_above":false}),
            );
        };
        match case {
            "cellar" | "outer" | "joint" => {
                let edge = if case == "joint" { 4818. } else { 5000. };
                room(&mut s, 0., 5000., -2500., 2300., "KG");
                slab(&mut s, 0., edge, 0., 8000., 0.);
                slab(&mut s, edge, 10000., 0., 8000., 0.);
                room(&mut s, 0., 10000., 0., 2800., "EG");
                run(&mut s, SET, json!({"storey":"KG","heated":"no"}));
                let err = run_err(&mut s, SET, json!({"floor":1,"neighbour":"ground"}));
                assert!(format!("{err:?}").contains("keine freie Unterseite"));
            }
            "passage" => {
                for left in [0., 9000.] {
                    room(&mut s, left, left + 6000., 0., 2800., "EG");
                }
                for (left, right) in [(0., 6000.), (6000., 9000.), (9000., 15000.)] {
                    slab(&mut s, left, right, 0., 8000., 3000.);
                }
                room(&mut s, 0., 15000., 3000., 2800., "OG");
            }
            "garage" => {
                // Three walls with their base lines on the outside, open on the right.
                let side = [[6000., 8000.], [0., 8000.], [0., 0.], [6000., 0.]];
                for pair in side.windows(2) {
                    let [start, end] = [pair[0], pair[1]].map(|[x, y]| [x, y, 0.]);
                    run(
                        &mut s,
                        "wall.create",
                        json!({"start":start,"end":end,"side":"left",
                        "storey":"EG","height":2800,"layers":"platte 365 Ziegel"}),
                    );
                }
                slab(&mut s, 365., 6000., 365., 7635., 3000.);
                room(&mut s, 0., 6000., 3000., 2800., "OG");
            }
            "piles" => {
                room(&mut s, 0., 6000., 0., 2800., "EG");
                slab(&mut s, 0., 6000., 0., 8000., 0.);
                room(&mut s, 6000., 10000., 1500., 2800., "EG");
                slab(&mut s, 6000., 10000., 0., 8000., 1500.);
                // Two free undersides must still produce just one note.
                room(&mut s, 12000., 16000., 1500., 2800., "EG");
                slab(&mut s, 12000., 16000., 0., 8000., 1500.);
            }
            _ => {
                room(&mut s, 0., 6000., 0., 2800., "EG");
                slab(&mut s, 0., 6000., 0., 8000., 3000.);
                let (right, back) = if case == "bay" {
                    (7200., 5000.)
                } else {
                    (10000., 6000.)
                };
                room(&mut s, 0., 6000., 3000., 2800., "OG");
                let ends =
                    inner([right - 6000., back - 2000.], 365.).map(|[x, y]| [x + 6000., y + 2000.]);
                walls(
                    &mut s,
                    &ends,
                    3000.,
                    &json!({"height":2800,"storey":"OG","layers":"platte 365 Ziegel"}),
                );
                slab(&mut s, 6000., right, 2000., back, 3000.);
            }
        }
        run(&mut s, SET, json!({"floor":floor,"u_value":"1"}));
        let steps = [
            (None, "outside", 1.),
            (Some("ground"), "ground", 0.6),
            (Some("none"), "outside", 1.),
        ];
        let count = if matches!(case, "cellar" | "outer" | "joint") {
            3
        } else {
            1
        };
        for (setting, border, factor) in steps.into_iter().take(count) {
            if let Some(value) = setting {
                run(&mut s, SET, json!({"floor":floor,"neighbour":value}));
            }
            let energy = run(&mut s, "list.energy", json!({}));
            let rows = energy.value["states"][0]["parts"].as_array().unwrap();
            let own = rows
                .iter()
                .find(|row| row["part"] == format!("floor {floor}"))
                .unwrap();
            assert_eq!(own["borders"], border, "{case}");
            assert_near(&own["w_per_k"], area * factor, 0.00001);
            for result in [&energy, &run(&mut s, LIST, json!({}))] {
                let notes: Vec<_> = result
                    .notes
                    .iter()
                    .filter(|n| n.en.contains("neighbour=ground"))
                    .collect();
                assert_eq!(notes.len(), usize::from(border == "outside"), "{case}");
                for note in notes {
                    assert!(note.en.contains(&format!("floor={floor} neighbour=ground")));
                    assert!(note.de.contains(&format!("decke={floor} nachbar=erdreich")));
                    if case == "piles" {
                        assert!(note.en.contains("Floors 2, 3"));
                    } else {
                        assert!(!note.en.contains("Floors"), "rooms below must not be named");
                    }
                }
            }
        }
    }
}

/// A copy upstairs has its own entry. A room below suppresses it, not the original.
#[test]
fn a_ground_entry_that_no_longer_applies_is_named_once() {
    let (mut s, slab) = survey_house(0., 6000., 2500., MASONRY);
    run(&mut s, "floor.create", slab(-300., 6300., -180.));
    run(&mut s, SET, json!({"floor":1,"neighbour":"ground"}));
    let ids: Vec<_> = s.elements().iter().map(|e| e.id).collect();
    run(
        &mut s,
        "modify.copy",
        json!({"elements":ids,"by":[0,0,2680]}),
    );
    let own = run(&mut s, LIST, json!({}));
    assert_eq!(
        borders(&own.value, "floor 2"),
        [("heated".to_owned(), 33.66)]
    );
    let notes: Vec<_> = own
        .notes
        .iter()
        .filter(|n| n.en.contains("neighbour=none"))
        .collect();
    assert_eq!(notes.len(), 1);
    assert!(notes[0].de.contains("decke=2 nachbar=nichts"));
    assert!(!notes[0].de.contains("Decke 1"));
    let bad = run_err(&mut s, SET, json!({"floor":2,"neighbour":"ground"}));
    assert!(format!("{bad:?}").contains("keine freie Unterseite"));
    run(&mut s, SET, json!({"floor":2,"neighbour":"none"}));
    let cleared = run(&mut s, LIST, json!({}));
    assert!(!says(&cleared, "nachbar=nichts"));
    assert_eq!(of_kind(&cleared.value, "floor")[0]["neighbour_typed"], true);
}

/// What lies behind another wall against the outer face counts, as far as that wall goes.
#[test]
fn a_wall_borders_on_the_room_behind_the_wall_that_stands_against_it() {
    let thin = "platte 115 Kalkstein";
    // A garage 4 m long inside against the right side of the house: 4.23 · 2.6, and the rest of 24 m² is free.
    let garage = [
        [10_115.0, 2000.0],
        [14_115.0, 2000.0],
        [14_115.0, 6000.0],
        [10_115.0, 6000.0],
    ];
    let garage_wall = 4.23 * 2.6;
    // The same house once more beside it.
    let twin = inner([10_000.0, 8000.0], 445.0).map(|[x, y]| [x + 10_000.0, y]);
    let one = |border: &str| vec![(border.to_owned(), 24.0)];
    let [cold, warm] = [Some(false), None];
    for (corners, height, layers, heated, expected, other) in [
        (
            garage,
            2600,
            thin,
            cold,
            vec![
                ("outside".to_owned(), 24.0 - garage_wall),
                ("unheated".to_owned(), garage_wall),
            ],
            vec![],
        ),
        (
            twin,
            3000,
            LAYERED,
            warm,
            one("neighbour"),
            one("neighbour"),
        ),
        (twin, 3000, LAYERED, cold, one("unheated"), vec![]),
    ] {
        let mut s = session();
        house(&mut s, LAYERED, 445.0, 0.0);
        walls(
            &mut s,
            &corners,
            0.0,
            &json!({"height": height, "layers": layers, "storey": "EG"}),
        );
        if let Some(heated) = heated {
            reopened(&mut s, &|document| {
                document["rooms"] = json!([{"at": [12_000, 4000, 0], "heated": heated}]);
            });
        }
        let own = list(&mut s);
        for (wall, expected) in [("wall 2", expected), ("wall 8", other)] {
            let found = borders(&own, wall);
            assert_eq!(found.len(), expected.len(), "{wall}: {found:?}");
            for ((border, area), (wanted, size)) in found.iter().zip(&expected) {
                assert_eq!(border, wanted, "{wall}");
                assert!(
                    (area - size).abs() < 0.03,
                    "{wall}: {found:?} for {expected:?}"
                );
            }
        }
        // 1 / (3.7630 + 0.26): inner surfaces on both sides.
        let parts = own["parts"].as_array().unwrap().iter();
        let mut inside = parts.filter(|own| own["part"] == "wall 2" && own["borders"] != "outside");
        assert_near(&inside.next().unwrap()["u_value"], 0.249, 0.0006);
    }
}

#[test]
fn an_annexe_shelters_only_its_profile_including_across_an_opening() {
    // East face 8 × 4.2, annexe y = 2..6, opening y = 2.5..3.5 at 2.2..2.9.
    // The gable rests on two 120 mm seats at 2 m. Over the other 3.76 m
    // its mean height is 0.47 below the ridge, over the opening 0.50 below.
    let ridge = 3.1 - 0.04 * 1.25_f64.sqrt();
    let gable = 0.24 * 2. + 3.76 * (ridge - 0.47);
    for (degrees, heights, shared, sheltered) in [
        (0., "", gable, ridge - 0.50 - 2.2),
        // Rising 2 to 3 m, crossing the sill at y = 2.8.
        (23., "2940; 2060", 10., 0.7 * 0.175 / 2.),
        // 2 m for one metre, 2.8 for three. Step halfway across the opening.
        (90., "0:2800; 2760:2800; 2760:2000; 3520:2000", 10.4, 0.3),
    ] {
        let mut s = session();
        let point = survey_point(degrees);
        for (size, x, y, height) in [
            ([10000., 8000.], 0., 0., 4200),
            ([5000., 4000.], 10000., 2000., 2000),
        ] {
            let corners = inner(size, 240.).map(|[a, b]| point([x + a, y + b]));
            walls(
                &mut s,
                &corners,
                0.,
                &json!({"height":height,"layers":"platte 240 Ziegel"}),
            );
        }
        if heights.is_empty() {
            let outline = inner([5000., 4000.], 0.).map(|[x, y]| [x + 10000., y + 2000., 2000.]);
            run(
                &mut s,
                "roof.create",
                json!({"outline":outline,"height":2100,
                    "pitch":0.5_f64.atan(),"measure":"plate","ridge":"none",
                    "plate_height":100,"plate_width":120,"verge":0,"overhang":0}),
            );
        } else {
            run(&mut s, "wall.edit", json!({"wall":8,"heights":heights}));
        }
        run(
            &mut s,
            "wall.opening",
            json!({"wall":2,"position":2260,"width":1000,"sill":2200,"height":700}),
        );
        run(&mut s, SET, json!({"opening":1,"u_value":"1"}));
        let envelope = list(&mut s);
        let faces = envelope["parts"].as_array().unwrap();
        let energy = run(&mut s, "list.energy", json!({})).value;
        let rows = energy["states"][0]["parts"].as_array().unwrap();
        let outside = 33.6 - shared;
        let exposed = 0.7 - sheltered;
        for (part, border, gross, net) in [
            ("wall 2", "neighbour", shared, shared - sheltered),
            ("wall 2", "outside", outside, outside - exposed),
            ("wall 8", "neighbour", shared, shared),
            ("opening 1", "outside", exposed, exposed),
            ("opening 1", "neighbour", sheltered, sheltered),
        ] {
            let matches = |row: &&Value| row["part"] == part && row["borders"] == border;
            let face = faces.iter().find(matches).unwrap();
            assert_near(&face["gross_m2"], gross, 0.005);
            let loss = rows.iter().find(matches).unwrap();
            assert_near(&loss["net_m2"], net, 0.00001);
            if part == "opening 1" {
                let watts = if border == "outside" { net } else { 0. };
                assert_near(&loss["w_per_k"], watts, 0.00001);
            }
        }
    }

    // Neither a return between two houses nor a step in an inner lining
    // opens a strip to the air. Full faces: 16 × 2.7 and 8 × 3.
    for (lining, length, height, wall, whole) in [
        (false, 16000., 2700, "wall 2", 43.2),
        (true, 8000., 3000, "wall 5", 24.),
    ] {
        let mut s = session();
        let layers = json!({"height":height,"layers":"platte 240 Ziegel"});
        walls(&mut s, &inner([10000., length], 240.), 0., &layers);
        if lining {
            for (x, thick) in [(4760., 240.), (5000., 115.)] {
                annexe(&mut s, &[[x, 240.], [x, 7760.]], 3000., thick, "");
            }
            run(
                &mut s,
                "wall.edit",
                json!({"wall":6,"heights":"0:2000; 2000:2000; 2000:3000; 7520:3000"}),
            );
        } else {
            for y in [0., 8000.] {
                let corners = inner([8000., 8000.], 240.).map(|[a, b]| [10000. + a, y + b]);
                walls(&mut s, &corners, 0., &layers);
                run(&mut s, "edit.select", json!({"mode":"none"}));
            }
            for y in [0, 8000] {
                let end = y + 8000;
                let outline = [
                    [18000, y, 2700],
                    [18000, end, 2700],
                    [10000, end, 2700],
                    [10000, y, 2700],
                ];
                run(
                    &mut s,
                    "roof.create",
                    json!({"outline":outline,"height":2800,
                        "pitch":35_f64.to_radians(),"measure":"plate","ridge":"none",
                        "plate_height":100,"plate_width":120,"verge":0,"overhang":0}),
                );
            }
        }
        assert_eq!(
            borders(&list(&mut s), wall),
            [("neighbour".to_owned(), whole)]
        );
    }
}

/// Rooms on both sides of a wall of 115 from `x` on; its middle divides front and openings.
#[test]
fn an_opening_before_the_end_of_a_wall_is_shared() {
    for (x, warm, from, width, height, gross, open) in [
        // 10 - 2.0575; 4.445 - 2.0575 of the 4 m.
        (2000.0, 2, 445.0, 4000.0, 2500.0, 23.8275, 5.969),
        // 10 - 4.0575; 0.3875 of the 3 m.
        (4000.0, 2, 1445.0, 3000.0, 1200.0, 17.8275, 0.465),
    ] {
        let mut s = session();
        house(&mut s, LAYERED, 445.0, 0.0);
        let across = json!({"start": [x, 445, 0], "end": [x, 7555, 0], "height": 3000,
            "layers": "platte 115 Kalkstein", "storey": "EG"});
        run(&mut s, "wall.create", across);
        let window = json!({"wall": 1, "position": from - 445.0, "width": width, "height": height,
            "sill": 200});
        run(&mut s, "wall.opening", window);
        run(&mut s, "room.name", json!({"room": warm, "name": "Wohnen"}));
        let own = list(&mut s);
        let front = &own["parts"][0];
        assert_near(&front["gross_m2"], gross, 0.006);
        assert_near(&front["net_m2"], gross - open, 0.006);
        assert_near(&of_kind(&own, "opening")[0]["net_m2"], open, 0.006);
    }
}

/// What was set for the heating of a room is never left without a room, and never changes without a word.
#[test]
fn what_is_set_for_the_heating_goes_with_the_room() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("heated.frato");
    let version = |s: &mut Session| {
        run(s, "file.save", json!({"path": path}));
        newest().load::<Value>(&path).unwrap().source_version
    };
    let heating = |s: &mut Session| -> Vec<(bool, String)> {
        let list = list(s);
        let rooms = list["rooms"].as_array().unwrap().iter();
        let rooms = rooms.map(|own| {
            let why = own["why"].as_str().unwrap().to_owned();
            (own["heated"].as_bool().unwrap(), why)
        });
        rooms.collect()
    };
    let [preset, cold] = [(true, "preset".to_owned()), (false, "set".to_owned())];
    let across = |x: f64| {
        json!({"start": [x, 300, 0], "end": [x, 7700, 0], "height": 3000,
            "layers": "platte 200 Kalkstein", "storey": "EG"})
    };
    // 5.7 m of living room on the left, 3.5 m on the right that is not heated.
    let drawn = |name: &str, larger: &str| {
        let mut s = session();
        house(&mut s, "platte 300 Kalkstein", 300.0, 0.0);
        run(&mut s, "wall.create", across(6000.0));
        let lowest = version(&mut s);
        reopened(&mut s, &|document| {
            let mut rooms = json!([{"at": [8000, 4000, 0], "name": name, "heated": false}]);
            if !larger.is_empty() {
                let named = json!({"at": [3000, 4000, 0], "name": larger});
                rooms.as_array_mut().unwrap().push(named);
            }
            document["rooms"] = rooms;
        });
        assert_eq!(version(&mut s), 8);
        (s, lowest)
    };
    let right = json!({"start": [9700, 300, 0], "end": [9700, 7700, 0], "height": 3000,
        "layers": "platte 300 Kalkstein", "storey": "EG"});

    // A second name inside the same room must not take over when clearing the first.
    for waiting in [false, true] {
        for heated in [false, true] {
            let mut s = session();
            house(&mut s, "platte 300 Kalkstein", 300.0, 0.0);
            reopened(&mut s, &|d| {
                let a = json!({"at":[3000,4000,0],"name":"Kitchen","heated":heated});
                let b = json!({"at":[8000,4000,0],"name":"Hall","heated":!heated});
                d["rooms"] = if waiting { json!([b, a]) } else { json!([a]) };
            });
            let clear = json!({"room":1,"name":""});
            run(&mut s, "room.name", clear.clone());
            assert_eq!(list(&mut s)["rooms"][0]["name"], "");
            run(&mut s, "edit.undo", json!({}));
            assert_eq!(list(&mut s)["rooms"][0]["name"], "Kitchen");
            run(&mut s, "room.name", clear);
            reopened(&mut s, &|_| {});
            assert_eq!(heating(&mut s), [(heated, "set".to_owned())]);
        }
    }
    // A second Bath still owns its setting while its outside wall is gone.
    let (mut s, _) = drawn("Bath", "Bath");
    run(&mut s, "wall.delete", json!({"wall":2}));
    run(&mut s, "room.name", json!({"room":1, "name":"Bath"}));
    assert_eq!(
        run(&mut s, "room.name", json!({})).value["without_room"],
        json!(["Bath"])
    );
    run(&mut s, "wall.create", right.clone());
    assert_eq!(heating(&mut s), [preset.clone(), cold.clone()]);

    // Without a name it goes, a room on the same spot is like any other, and undo brings it back.
    let (mut s, lowest) = drawn("", "");
    let outcome = run(&mut s, "wall.delete", json!({"wall": 2}));
    assert!(says(
        &outcome,
        "Räume ohne Namen, die es nicht mehr gibt: 1"
    ));
    assert_eq!(version(&mut s), lowest);
    run(&mut s, "wall.create", right.clone());
    assert_eq!(heating(&mut s), [preset.clone(), preset.clone()]);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(heating(&mut s), [preset.clone(), cold.clone()]);

    // With a name it waits, says so, comes back with a word, and can be taken away without any room.
    let (mut s, lowest) = drawn("Abstell", "");
    let gone = "keine Wände mehr: „Abstell“ (als unbeheizt gesetzt)";
    assert!(says(&run(&mut s, "wall.delete", json!({"wall": 2})), gone));
    let outcome = run(&mut s, "wall.create", right);
    assert!(says(
        &outcome,
        "ist wieder „Abstell“ und als unbeheizt gesetzt"
    ));
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "wall.delete", json!({"wall": 1}));
    assert_eq!(version(&mut s), 8);
    let outcome = run(&mut s, "room.name", json!({"name": ""}));
    assert!(says(&outcome, "„Abstell“"), "{:?}", outcome.notes);
    assert_eq!(version(&mut s), lowest);

    // One from a file that never had a room: a name taken from another room leaves it, and it can be taken away.
    let (mut s, lowest) = drawn("", "");
    reopened(&mut s, &|document| {
        document["rooms"] = json!([{"at": [50_000, 0, 0], "heated": false}]);
    });
    run(&mut s, "room.name", json!({"room": 1, "name": ""}));
    assert_eq!(version(&mut s), 8);
    run(&mut s, "room.name", json!({"name": ""}));
    assert_eq!(version(&mut s), lowest);

    for (names, command, ask, said, wanted) in [
        (
            ["", ""],
            "wall.delete",
            json!({"wall": 5}),
            "im Ganzen als unbeheizt gesetzt",
            vec![cold.clone()],
        ),
        (
            ["Abstell", "Wohnen"],
            "wall.delete",
            json!({"wall": 5}),
            "gilt nicht mehr: Abstell (als unbeheizt gesetzt)",
            vec![preset.clone()],
        ),
        (
            ["", ""],
            "wall.create",
            across(8500.0),
            "Nur Raum 2 bleibt als unbeheizt gesetzt. Nichts gesetzt ist für: Raum 3",
            vec![preset.clone(), cold, preset],
        ),
    ] {
        let (mut s, _) = drawn(names[0], names[1]);
        let outcome = run(&mut s, command, ask);
        assert!(says(&outcome, said), "{said}: {:?}", outcome.notes);
        assert_eq!(heating(&mut s), wanted, "{said}");
    }
}

/// The cold room spans x = 4 to 8 m. A lower room ending at 6 m
/// covers exactly half of it. Only a heated majority gives F = 0.8.
#[test]
fn the_loft_factor_follows_the_nearest_rooms_under_its_own_area() {
    // Width and heating of the storey directly below, one further down,
    // gap at the gable, deck above (opposite corners), expected wall factor.
    let platform = [5750., 1750., 6250., 2250.];
    let full = [0., 0., 8000., 4000.];
    for (width, heated, deeper, gap, deck, factor) in [
        (0., false, None, 0., None, 0.5),          // garage
        (3800., true, None, 0., None, 0.5),        // cellar under house only
        (8000., false, None, 0., None, 0.5),       // cold cellar under garage too
        (8000., true, None, 0., None, 0.8),        // heated cellar or first storey
        (8000., true, Some(false), 0., None, 0.8), // loft above house with cellar
        (8000., false, Some(true), 0., None, 0.5), // intervening cold storey
        (6000., true, None, 0., None, 0.5),
        (6100., true, None, 0., None, 0.8),
        (8000., true, None, 2., None, 0.8),
        (8000., true, None, 0., Some(platform), 0.8),
        (8000., true, None, 0., Some([4000., 0., 6000., 4000.]), 0.5),
        (8000., true, None, 0., Some([4000., 0., 5999., 4000.]), 0.8),
        (8000., true, None, 0., Some(full), 0.5),
    ] {
        for degrees in [0., 23.] {
            let mut s = session();
            let point = |x, y| {
                let [x, y] = turned([x, y], degrees);
                [x + 80_000., y - 10_000.]
            };
            let rectangle = |width| inner([width, 4000.], 0.).map(|[x, y]| point(x, y));
            let level = |z, [a, b, c, d]: [f64; 4]| {
                [[a, b], [c, b], [c, d], [a, d]].map(|[x, y]| {
                    let [x, y] = point(x, y);
                    [x, y, z]
                })
            };
            let roof = |s: &mut Session| {
                run(
                    s,
                    "roof.create",
                    json!({"outline":level(2500., [0.,0.,8000.-gap,4000.]),"pitch":35_f64.to_radians()}),
                );
            };
            if degrees != 0. {
                roof(&mut s);
            }
            let storey = |s: &mut Session, w, z, name: &str| {
                walls(
                    s,
                    &rectangle(w),
                    z,
                    &json!({"height":2500,"layers":"platte 300 Ziegel","storey":name}),
                );
            };
            storey(&mut s, 8000., 0., "Top");
            let [[x, y], [u, v]] = [point(3800., 0.), point(3800., 4000.)];
            run(
                &mut s,
                "wall.create",
                json!({"start":[x,y,0],"end":[u,v,0],
                "height":2500,"layers":"platte 200 Ziegel","storey":"Top"}),
            );
            if width > 0. {
                storey(
                    &mut s,
                    width,
                    -2680.,
                    if degrees == 0. { "1" } else { "Lower" },
                );
                run(
                    &mut s,
                    "floor.create",
                    json!({"outline":level(-180.,full),"joist_height":180,
                    "above":"none","lift_above":false}),
                );
            }
            if deeper.is_some() {
                storey(&mut s, 8000., -5360., "Bottom");
            }
            if let Some(corners) = deck {
                run(
                    &mut s,
                    "floor.create",
                    json!({"outline":level(2100.,corners)}),
                );
            }
            if degrees == 0. {
                roof(&mut s);
            }
            let rooms = run(&mut s, "room.name", json!({})).value;
            for room in rooms["rooms"].as_array().unwrap() {
                let warm = match room["storey"].as_str().unwrap() {
                    "Top" => room["area"] != 16.0,
                    "Bottom" => deeper == Some(true),
                    _ => heated,
                };
                if !warm {
                    run(&mut s, SET, json!({"room":room["room"],"heated":"no"}));
                }
            }
            let outcome = run(&mut s, "list.energy", json!({}));
            if width == 8000. && heated && deck.is_none() {
                // The heated half of the same attic still gets its warning.
                assert!(says(&outcome, "Darunter das Dachgeschoss"));
            }
            let energy = outcome.value;
            let parts = energy["states"][0]["parts"].as_array().unwrap();
            let wall = parts
                .iter()
                .find(|p| p["part"] == "wall 5" && p["borders"] == "unheated")
                .unwrap();
            assert_eq!(
                wall["factor"], factor,
                "{width}, {heated}, {deeper:?}, {gap}, {deck:?}, {degrees}"
            );
        }
    }
}

/// The storey under a roof is cold: its floor closes the house, and roof and gables are left out.
#[test]
fn a_loft_without_a_room_is_not_heated() {
    let mut s = session();
    house(&mut s, "platte 300 Kalkstein", 300.0, 0.0);
    let outline = [
        [0, 0, 3000],
        [10_000, 0, 3000],
        [10_000, 8000, 3000],
        [0, 8000, 3000],
    ];
    run(&mut s, "floor.create", json!({"outline": outline}));
    run(&mut s, "room.name", json!({"room": 1, "name": "Wohnen"}));
    let outside = borders(&list(&mut s), "floor 1");
    assert_eq!(outside, [("outside".to_owned(), 80.0)]);
    let outline = outline.map(|[x, y, _]| [x, y, 3300]);
    run(
        &mut s,
        "roof.create",
        json!({"outline": outline, "pitch": 45_f64.to_radians()}),
    );
    let outcome = run(&mut s, LIST, json!({}));
    assert_eq!(
        borders(&outcome.value, "floor 1"),
        [("unheated".to_owned(), 80.0)]
    );
    assert!(of_kind(&outcome.value, "roof").is_empty());
    assert!(says(&outcome, "grenzt an keinen beheizten Raum"));
}

/// What somebody typed goes before what the layers say, is kept in version 8 and nowhere else, and a file cannot bring
/// what may not be typed.
#[test]
fn typed_values_are_kept_in_the_eighth_version() {
    let mut s = session();
    house(&mut s, LAYERED, 445.0, 0.0);
    let opening = json!({"wall": 1, "position": 500, "width": 1000, "height": 1200, "sill": 900});
    run(&mut s, "wall.opening", opening);
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let version = |path: &Path| newest().load::<Value>(path).unwrap().source_version;
    run(&mut s, "file.save", json!({"path": path("plain.frato")}));
    let lowest = version(&path("plain.frato"));
    assert!(lowest < 7, "{lowest}");

    let outcome = reopened(&mut s, &|document| {
        let wall = in_file(document, 1);
        wall["u_value"] = json!(1.4);
        wall["mass"] = json!(500);
        in_file(document, 2)["neighbour"] = json!("heated");
        in_file(document, 3)["neighbour"] = json!("ground");
        let mut all = recipes(document, "walls");
        all[0]["set"]["openings"][0]["u_value"] = json!(2.8);
        document["rooms"] = json!([{"at": [5000, 4000, 0], "heated": true}]);
    });
    assert!(!says(&outcome, "unbrauchbar"), "{:?}", outcome.notes);
    let outcome = run(&mut s, LIST, json!({}));
    assert!(
        says(&outcome, "3 Werte sind eingetragen"),
        "{:?}",
        outcome.notes
    );
    let own = &outcome.value;
    assert_eq!(own["rooms"][0]["why"], "set");
    let wall = &own["parts"][0];
    for (key, value) in [
        ("u_value", json!(1.4)),
        ("u_typed", json!(true)),
        ("u_reckoned", json!(0.254)),
        ("mass_kg_m2", json!(500.0)),
        ("mass_typed", json!(true)),
    ] {
        assert_eq!(wall[key], value, "{key}");
    }
    assert_eq!(of_kind(own, "opening")[0]["u_value"], 2.8);
    assert_eq!(borders(own, "wall 2"), [("neighbour".to_owned(), 24.0)]);
    assert_eq!(borders(own, "wall 3"), [("ground".to_owned(), 30.0)]);
    let walls = of_kind(own, "wall");
    // R 3.7630 and what the surfaces have: 0.26 towards the neighbour, 0.13 towards the ground.
    assert_near(&walls[1]["u_value"], 1.0 / (3.7630 + 0.26), 0.0006);
    assert_near(&walls[2]["u_value"], 1.0 / (3.7630 + 0.13), 0.0006);

    // It stays through saving, and an older program does not open it.
    run(&mut s, "file.save", json!({"path": path("typed.frato")}));
    assert_eq!(version(&path("typed.frato")), 8);
    let older = Format::new(&[Ok, Ok, Ok, Ok, Ok, Ok]);
    assert!(older.load::<Value>(&path("typed.frato")).is_err());
    run(&mut s, "file.open", json!({"path": path("typed.frato")}));
    assert_eq!(&list(&mut s)["parts"], &own["parts"]);

    // What cannot be is left out with a note, the parts stay, and the file is as it was before.
    let outcome = reopened(&mut s, &|document| {
        for (wall, key, value) in [
            (1, "u_value", json!(0.04)),
            (1, "mass", json!("schwer")),
            (2, "u_value", json!(1e300)),
            (2, "mass", json!(-1)),
            (2, "neighbour", json!("Nachbar")),
            (3, "mass", json!([1])),
            (3, "neighbour", json!(7)),
        ] {
            in_file(document, wall)[key] = value;
        }
        let mut all = recipes(document, "walls");
        all[0]["set"]["openings"][0]["u_value"] = json!({"u": 1});
        let at = [5000, 4000, 0];
        document["rooms"] = json!([{"at": at, "heated": "ja"}, {"heated": true},
            {"at": at, "name": null, "heated": false}]);
    });
    assert!(
        says(&outcome, "11 Angaben für die Energieberatung"),
        "{:?}",
        outcome.notes
    );
    run(&mut s, "file.save", json!({"path": path("again.frato")}));
    assert_eq!(version(&path("again.frato")), lowest);
    let bytes = |name: &str| std::fs::read(path(name)).unwrap();
    assert_eq!(bytes("again.frato"), bytes("plain.frato"));
}

/// Two rooms of 10 x 8 m outside with wall 5 between them, a window in wall 1, a floor on the ground and a roof with a window.
fn whole_house() -> Session {
    let mut s = session();
    house(&mut s, LAYERED, 445.0, 0.0);
    let more = json!({"start": [5000, 445, 0], "end": [5000, 7555, 0], "height": 3000,
        "layers": "platte 100 Ziegel", "storey": "EG"});
    run(&mut s, "wall.create", more);
    let opening = json!({"wall": 1, "position": 500, "width": 1000, "height": 1200, "sill": 900});
    run(&mut s, "wall.opening", opening);
    let outline = [[0, 0], [10_000, 0], [10_000, 8000], [0, 8000]].map(|[x, y]| [x, y, -242]);
    run(&mut s, "floor.create", json!({"outline": outline}));
    run(&mut s, "roof.create", json!({"pitch": 45_f64.to_radians()}));
    // Before version 9 neither recipe specified a separate opening joint.
    reopened(&mut s, &|doc| {
        recipes(doc, "floor")[0]
            .as_object_mut()
            .unwrap()
            .remove("trimmer_joint");
        recipes(doc, "roof")[0]["rules"]
            .as_object_mut()
            .unwrap()
            .remove("trimmer_joint");
    });
    run(&mut s, "roof.opening", json!({"at": [2500, 2000, 0]}));
    s
}

/// Each kind of part takes its values, one call is one undo step, and an empty text gives back the drawing as it was.
#[test]
fn values_are_set_and_taken_away() {
    let mut s = whole_house();
    let dir = tempfile::tempdir().unwrap();
    let saved = |s: &mut Session, name: &str| {
        let path = dir.path().join(name);
        run(s, "file.save", json!({"path": path}));
        std::fs::read(path).unwrap()
    };
    let before = saved(&mut s, "before.frato");

    // Even where the drawing gives the same answer, keep the explicit choice alone in version 8.
    let load = |name: &str| newest().load::<Value>(&dir.path().join(name)).unwrap();
    assert!(load("before.frato").source_version < 8);
    run(&mut s, SET, json!({"floor":1,"neighbour":"ground"}));
    saved(&mut s, "ground.frato");
    let mut file = load("ground.frato");
    assert_eq!(file.source_version, 8);
    assert_eq!(
        recipes(&mut file.package.document, "floor")[0]["neighbour"],
        "ground"
    );
    run(
        &mut s,
        "file.open",
        json!({"path":dir.path().join("ground.frato")}),
    );
    assert_eq!(of_kind(&list(&mut s), "floor")[0]["neighbour_typed"], true);
    run(&mut s, SET, json!({"floor":1,"neighbour":"none"}));
    assert_eq!(saved(&mut s, "withdrawn.frato"), before);
    for invalid in [json!("heated"), json!(7)] {
        let outcome = reopened(&mut s, &|doc| {
            recipes(doc, "floor")[0]["neighbour"] = invalid.clone();
        });
        assert!(says(&outcome, "unbrauchbar"));
        assert_eq!(saved(&mut s, "cleared.frato"), before);
    }

    let elements: Vec<_> = s
        .constructions()
        .iter()
        .filter(|c| matches!(c.kind, "walls" | "floor"))
        .map(|c| c.elements[0])
        .collect();
    let both = run(
        &mut s,
        SET,
        json!({"elements":elements,"neighbour":"ground"}),
    );
    assert_eq!(both.value["parts"], json!(["wall 1", "floor 1"]));
    run(&mut s, "edit.undo", json!({}));

    // The call, the row, and what stands there afterwards.
    let calls = [
        (
            json!({"wall": 1, "u_value": "1,4", "mass": "500"}),
            "wall 1",
            "u_value",
            json!(1.4),
        ),
        (
            json!({"wall": 1, "u_value": "1.5"}),
            "wall 1",
            "mass_kg_m2",
            json!(500.0),
        ),
        (
            json!({"wall": 2, "neighbour": "heated"}),
            "wall 2",
            "borders",
            json!("neighbour"),
        ),
        (
            json!({"wall": 3, "neighbour": "ground"}),
            "wall 3",
            "borders",
            json!("ground"),
        ),
        (
            json!({"wall": 5, "mass": "0"}),
            "wall 5",
            "mass_kg_m2",
            json!(0.0),
        ),
        (
            json!({"floor": 1, "u_value": "1.2"}),
            "floor 1",
            "u_value",
            json!(1.2),
        ),
        (
            json!({"roof": 1, "mass": "40"}),
            "roof 1 side 1",
            "mass_kg_m2",
            json!(40.0),
        ),
        (
            json!({"opening": 1, "u_value": "2.8"}),
            "opening 1",
            "u_value",
            json!(2.8),
        ),
        (
            json!({"roof": 1, "opening": 1, "u_value": "2.7"}),
            "roof 1 window 1",
            "u_value",
            json!(2.7),
        ),
        (
            json!({"room": 2, "heated": "no"}),
            "wall 5",
            "borders",
            json!("unheated"),
        ),
    ];
    let row = |s: &mut Session, part: &str| {
        let list = list(s);
        let parts = list["parts"].as_array().unwrap();
        let own = parts.iter().find(|own| own["part"] == part);
        own.unwrap_or_else(|| panic!("{part}: {parts:?}")).clone()
    };
    for (call, part, key, value) in &calls {
        run(&mut s, SET, call.clone());
        assert_eq!(&row(&mut s, part)[*key], value, "{call}");
    }
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(row(&mut s, "wall 5")["borders"], "heated");
    run(&mut s, "edit.redo", json!({}));

    // Both rooms are in the storey: with one cold again nothing would be left of wall 5.
    run(&mut s, SET, json!({"storey": "eg", "heated": "yes"}));
    assert_eq!(row(&mut s, "wall 5")["borders"], "heated");
    assert_ne!(saved(&mut s, "typed.frato"), before);

    for call in [
        json!({"storey": "EG", "heated": "preset"}),
        json!({"wall": 1, "u_value": "", "mass": ""}),
        json!({"wall": 2, "neighbour": "none"}),
        json!({"wall": 3, "neighbour": "none"}),
        json!({"wall": 5, "mass": ""}),
        json!({"floor": 1, "u_value": ""}),
        json!({"roof": 1, "mass": ""}),
        json!({"opening": 1, "u_value": ""}),
        json!({"roof": 1, "opening": 1, "u_value": ""}),
    ] {
        run(&mut s, SET, call);
    }
    assert_eq!(saved(&mut s, "after.frato"), before);

    // A stud, a joist or a rafter stands for its part; what else is chosen does not count.
    run(
        &mut s,
        "beam.create",
        json!({"start": [20_000, 0, 0], "end": [20_000, 0, 2000]}),
    );
    let all: Vec<u64> = s.elements().iter().map(|own| own.id).collect();
    let post = all.iter().max().unwrap();
    let outcome = run(&mut s, SET, json!({"elements": all, "u_value": "3"}));
    let parts = json!([
        "wall 1", "wall 2", "wall 3", "wall 4", "wall 5", "floor 1", "roof 1"
    ]);
    assert_eq!(outcome.value["parts"], parts);

    for (call, reason) in [
        (json!({"wall": 1}), "Es fehlt, was gesetzt werden soll"),
        (
            json!({"wall": 1, "floor": 1, "mass": "1"}),
            "Nur eines auf einmal",
        ),
        (json!({"room": 1, "u_value": "1"}), "nur: beheizt"),
        (
            json!({"wall": 1, "heated": "yes"}),
            "nur: U-Wert, Masse, Nachbar",
        ),
        (json!({"opening": 1, "mass": "30"}), "nur: U-Wert"),
        (
            json!({"floor": 1, "neighbour": "heated"}),
            "Erdreich (ground) oder nichts (none)",
        ),
        (
            json!({"roof": 1, "neighbour": "ground"}),
            "nur: U-Wert, Masse",
        ),
        (
            json!({"elements": all, "neighbour": "ground"}),
            "nur: U-Wert, Masse",
        ),
        (json!({"wall": 5, "neighbour": "heated"}), "zwischen Räumen"),
        (json!({"wall": 1, "u_value": "0.04"}), "von 0,05 bis 10"),
        (json!({"wall": 1, "u_value": "NaN"}), "von 0,05 bis 10"),
        (json!({"wall": 1, "mass": "5001"}), "von 0 bis 5000"),
        (json!({"wall": 9, "mass": "1"}), "keine Wand 9"),
        (json!({"room": 9, "heated": "yes"}), "nur 1 bis 2"),
        (json!({"storey": "OG", "heated": "yes"}), "es gibt: EG"),
        (json!({"opening": 7, "u_value": "1"}), "Öffnung 7"),
        (
            json!({"elements": [post], "mass": "1"}),
            "Keines der Hölzer",
        ),
    ] {
        let error = format!("{:?}", run_err(&mut s, SET, call.clone()));
        assert!(error.contains(reason), "{call}: {error}");
    }
}

/// The list in the answer, in CSV, in Excel and on paper has the same numbers, and the rooms stand in it too.
#[test]
fn the_written_list_has_the_numbers_of_the_answer() {
    let mut s = session();
    house(&mut s, LAYERED, 445.0, 0.0);
    run(&mut s, "project.data", json!({"north": "0"}));
    let dir = tempfile::tempdir().unwrap();
    let write = |s: &mut Session, name: &str| {
        let path = dir.path().join(name);
        let value = run(s, LIST, json!({"path": path, "language": "de"})).value;
        (path, value)
    };
    let (csv, value) = write(&mut s, "list.csv");
    let text = std::fs::read_to_string(csv).unwrap();
    for part in [
        ";Außenluft;180;S;90;30,00;30,00;0,254;gerechnet;0,254;583,9;gerechnet;162,4;48,8",
        "Wand;Außenluft;S;30,00;17517;",
        "Streifen an Deckenrändern fehlen, die Summe ist nicht die Hüllfläche.",
        "Planungshilfe, kein Nachweis.",
        // 9.11 x 7.11 m between the walls.
        "1;;EG;64,77;ja;Vorgabe",
    ] {
        assert!(text.contains(part), "{part} in\n{text}");
    }
    // 583.9 · 108 m², all with their decimals.
    assert_eq!(value["mass_kg"], 63_061.0);
    let (book, _) = write(&mut s, "list.xlsx");
    let mut book: Xlsx<_> = open_workbook(book).unwrap();
    assert_eq!(book.sheet_names()[0], "Bauteile Energieberatung");
    let sheet = |book: &mut Xlsx<_>, at: usize| book.worksheet_range_at(at).unwrap().unwrap();
    let has = |sheet: &calamine::Range<Data>, wanted: f64| {
        let mut cells = sheet.used_cells();
        cells.any(|(_, _, own)| matches!(own, Data::Float(own) if (own - wanted).abs() < 0.06))
    };
    let parts = sheet(&mut book, 0);
    for key in [
        "mass_kg_m2",
        "heat_capacity",
        "heat_capacity_inside",
        "gross_m2",
        "u_value",
    ] {
        assert!(
            has(&parts, value["parts"][0][key].as_f64().unwrap()),
            "{key}"
        );
    }
    assert!(has(&sheet(&mut book, 2), 64.77));
    let (pages, _) = write(&mut s, "list.pdf");
    assert!(std::fs::read(pages).unwrap().starts_with(b"%PDF"));

    for degrees in [0., 23.] {
        let mut divided = session();
        let point = survey_point(degrees);
        walls(
            &mut divided,
            &inner([8000., 5000.], 0.).map(point),
            0.,
            &json!({"height":2600,"layers":"panel 200 C24"}),
        );
        let [start, end] = [[3950., 0.], [3950., 5000.]]
            .map(point)
            .map(|[x, y]| [x, y, 0.]);
        run(
            &mut divided,
            "wall.create",
            json!({"start":start,"end":end,"height":2600,
            "layers":"panel 20 C24; panel 80 OSB"}),
        );
        run(&mut divided, "project.data", json!({"north":"0"}));
        // The left room sees the 20 mm layer first. U = 1 / (0.13 + 0.1/0.13 + 0.13) either way.
        for (warm, direction, expected) in [(1, 90., "20 C24; 80 OSB"), (2, 270., "80 OSB; 20 C24")]
        {
            for room in [1, 2] {
                let heated = if room == warm { "yes" } else { "no" };
                run(&mut divided, SET, json!({"room":room,"heated":heated}));
            }
            let (path, answer) = write(&mut divided, &format!("layers-{degrees}-{warm}.csv"));
            let row = answer["parts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["part"] == "wall 5")
                .unwrap();
            assert_near(&row["azimuth"], direction - degrees, 0.);
            assert_eq!(row["construction"], expected);
            assert_eq!(row["u_value"], 0.972);
            assert!(std::fs::read_to_string(path).unwrap().contains(expected));
            let (path, _) = write(&mut divided, &format!("layers-{degrees}-{warm}.xlsx"));
            let mut book: Xlsx<_> = open_workbook(path).unwrap();
            assert!(
                sheet(&mut book, 0)
                    .used_cells()
                    .any(|(_, _, cell)| matches!(cell, Data::String(text) if text == expected))
            );
        }
    }

    let error = format!("{:?}", run_err(&mut s, LIST, json!({"storey": "OG"})));
    assert!(error.contains("nur: „EG“"), "{error}");
    let error = format!("{:?}", run_err(&mut session_with_a_wall(), LIST, json!({})));
    assert!(
        error.contains("Keine Wände umschließen einen Raum"),
        "{error}"
    );
}

fn session_with_a_wall() -> Session {
    let mut s = session();
    let wall = json!({"start": [0, 0, 0], "end": [5000, 0, 0], "height": 2500});
    run(&mut s, "wall.create", wall);
    s
}

/// Inside 6 x 4.5 m, walls 300 mm. Also draw it 80 m away, turned by 23 degrees.
fn survey(degrees: f64) -> (Session, impl Fn(f64, f64, f64) -> Value) {
    let (mut s, slab) = survey_house(degrees, 6000., 2500., "platte 300 Ziegel");
    run(&mut s, "room.name", json!({"room":1,"name":"Living"}));
    (s, slab)
}

const MASONRY: &str = "platte 300 Ziegelmauerwerk";

fn survey_house(
    degrees: f64,
    width: f64,
    height: f64,
    layers: &'static str,
) -> (Session, impl Fn(f64, f64, f64) -> Value) {
    let point = survey_point(degrees);
    let mut s = session();
    let inside = inner([width, 4500.], 0.).map(point);
    walls(
        &mut s,
        &inside,
        0.,
        &json!({"height":height, "layers":layers, "storey":"EG"}),
    );
    let slab = move |left, right, z| {
        let corners = [[left, -300.], [right, -300.], [right, 4800.], [left, 4800.]];
        let outline = corners.map(|p| {
            let [x, y] = point(p);
            [x, y, z]
        });
        json!({"outline": outline,"joist_height":180,"above":"none","lift_above":false})
    };
    (s, slab)
}

fn deck(s: &mut Session, degrees: f64, number: usize, left: f64, right: f64, z: f64) {
    deck_in(s, degrees, number, [left, 0., right, 4500.], z);
}

fn deck_in(
    s: &mut Session,
    degrees: f64,
    number: usize,
    [left, bottom, right, top]: [f64; 4],
    z: f64,
) {
    let point = survey_point(degrees);
    let outline = [[left, bottom], [right, bottom], [right, top], [left, top]].map(|p| {
        let [x, y] = point(p);
        [x, y, z]
    });
    let [x, y] = turned([0., 1.], degrees);
    run(
        s,
        "floor.create",
        json!({"outline":outline,"height":z,"along":[x,y,0],
        "joist_height":180,"above":"none","lift_above":false}),
    );
    run(s, SET, json!({"floor":number,"u_value":"1"}));
}

fn transmission(s: &mut Session) -> Value {
    run(
        s,
        "energy.set",
        json!({"volume":"100","outside":"-10","thermal_bridges":"0"}),
    );
    run(s, "list.energy", json!({})).value
}

#[test]
fn the_uncovered_part_is_named_on_either_side_and_only_known_losses_are_added() {
    for degrees in [0., 23.] {
        let point = survey_point(degrees);
        let mut framed = session();
        let points = inner([6000., 4500.], 0.)
            .map(point)
            .map(|[x, y]| [x, y, 0.]);
        run(
            &mut framed,
            "timberwall.create",
            json!({"points":points,"closed":true,"height":2500,
            "thickness":160,"braces":"none","pins":0,"infill":"Lehmstein"}),
        );
        deck(&mut framed, degrees, 1, 0., 6000., -180.);
        deck(&mut framed, degrees, 2, 0., 6000., 2500.);
        let loss = transmission(&mut framed);
        assert_eq!(loss["missing"]["u_value"], json!(["timber-framed wall 1"]));
        assert!(
            !loss["missing"]["parts"][0]["elements"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        let state = &loss["states"][0];
        // Only the two decks are known: 27 × 0.6 + 5.68 × 4.18.
        assert_near(&state["h_t_known"], 39.9424, 0.001);
        for key in ["h_t", "h_t_per_m2", "load_kw", "shares"] {
            assert!(state[key].is_null(), "{key}: {state}");
        }

        let mut corner = session();
        walls(
            &mut corner,
            &inner([8000., 5000.], 0.).map(point),
            0.,
            &json!({"height":2500,"layers":"panel 200 C24","storey":"EG"}),
        );
        for (number, z) in [(1, -180.), (2, 2500.)] {
            deck_in(
                &mut corner,
                degrees,
                number,
                [-200., -200., 8200., 5200.],
                z,
            );
        }
        let points = [[3000., -10.], [3000., 2500.], [-10., 2500.]]
            .map(point)
            .map(|[x, y]| [x, y, 0.]);
        run(
            &mut corner,
            "timberwall.create",
            json!({"points":points,"closed":false,
            "height":2500,"thickness":160,"braces":"none","pins":0,"storey":"EG"}),
        );
        let loss = transmission(&mut corner);
        // Both rooms are warm, including the 160 mm return at the elbow.
        assert_eq!(loss["missing"]["u_value"], json!([]));
        assert!(loss["states"][0]["h_t"].is_number(), "{loss}");

        let (mut s, slab) = survey(degrees);
        for (floor, z) in [(1, -180.), (2, 2500.)] {
            run(&mut s, "floor.create", slab(-300., 3500., z));
            run(&mut s, SET, json!({"floor":floor,"u_value":"0.8"}));
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gaps.csv");
        let own = run(&mut s, LIST, json!({"path":path,"language":"en"})).value;
        let gaps = &own["missing"]["boundaries"];
        let csv = std::fs::read_to_string(path).unwrap();
        assert!(
            csv.contains("Floor missing below heated room 1: 11.25"),
            "{csv}"
        );
        assert!(csv.contains("Ceiling or roof missing above heated room 1: 11.25"));
        assert_eq!(gaps.as_array().unwrap().len(), 2);
        // 2.5 × 4.5 m open, in the unturned room centred at (4750,2250).
        for (gap, side) in [(&gaps[0], "below"), (&gaps[1], "above")] {
            assert_eq!(gap["side"], side);
            assert_eq!(gap["room"], 1);
            assert_eq!(gap["area_m2"], 11.25);
            let shift = if degrees == 0. { 0. } else { 80_000. };
            let [x, y] = turned(
                [
                    gap["at"][0].as_f64().unwrap() - shift,
                    gap["at"][1].as_f64().unwrap(),
                ],
                -degrees,
            );
            assert!(
                (3500.0..6000.0).contains(&x) && (0.0..4500.0).contains(&y),
                "{gap}"
            );
            if degrees == 0. {
                assert_eq!(gap["at"], json!([4750.0, 2250.0]));
            }
        }
        run(
            &mut s,
            "energy.set",
            json!({"volume":"100","outside":"-12"}),
        );
        let loss = run(&mut s, "list.energy", json!({})).value;
        assert_eq!(loss["missing"]["boundaries"], *gaps);
        assert_eq!(loss["missing"]["u_value"], json!([]));
        let state = &loss["states"][0];
        for key in ["h_t", "h_t_per_m2", "load_kw", "shares"] {
            assert!(state[key].is_null(), "{key}: {state}");
        }
        // 23.4 × 2.5 m walls; 3.8 × 5.1 m each floor, F=0.6 down and 1 up; bridges 0.1 × A.
        let known =
            58.5 / (0.13 + 0.3 / 0.58 + 0.04) + 19.38 * 0.8 * 1.6 + 0.1 * (58.5 + 2. * 19.38);
        assert_near(&state["h_t_known"], known, 0.02);
        for z in [-180., 2500.] {
            run(&mut s, "floor.create", slab(3500., 6300., z));
        }
        assert_eq!(list(&mut s)["missing"]["boundaries"], json!([]));
    }
}

#[test]
fn only_the_first_ceiling_over_each_part_of_the_room_counts() {
    for degrees in [0., 23.] {
        let point = survey_point(degrees);
        let mut stepped = session();
        let outside = [[0., 0.], [8880., 0.], [8905., 7065.], [-20., 7090.]];
        walls(
            &mut stepped,
            &outside.map(point),
            0.,
            &json!({"height":2450,"layers":"panel 360 C24","storey":"EG"}),
        );
        for (from, to, side, thickness) in [
            ([-11., 3900.], [8894., 3930.], "left", 240),
            ([5100., 0.], [5085., 3917.], "right", 120),
            ([5900.5, 4160.], [5925., 7073.], "right", 120),
        ] {
            let [start, end] = [from, to].map(point).map(|[x, y]| [x, y, 0.]);
            run(
                &mut stepped,
                "wall.create",
                json!({"start":start,"end":end,"side":side,"height":2450,
                "layers":format!("panel {thickness} C24"),"storey":"EG"}),
            );
        }
        for (z, h, corners) in [
            (
                2450.,
                240,
                [
                    [-358.986, -360.],
                    [9238.728, -360.],
                    [9266.273, 7423.989],
                    [-381.020, 7451.013],
                ],
            ),
            (
                2380.,
                48,
                [
                    [6021., 4160.],
                    [8895., 4170.],
                    [8905., 7065.],
                    [6045., 7073.],
                ],
            ),
        ] {
            let outline = corners.map(point).map(|[x, y]| [x, y, z]);
            run(
                &mut stepped,
                "floor.create",
                json!({"outline":outline,"height":z,"joist_height":h,"lift_above":false}),
            );
        }
        // Shoelace areas: 75.0315 m² outside, 8.32575 m² dropped.
        // To the partition axes (60, 120 mm): 11.1181 m² instead.
        let room = run(&mut stepped, "room.name", json!({}));
        let number = &room.value["rooms"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["area"] == 8.33)
            .unwrap()["room"];
        for (heated, want) in [("yes", 75.0315), ("no", 63.9134)] {
            run(&mut stepped, SET, json!({"room":number,"heated":heated}));
            let total: f64 = of_kind(&list(&mut stepped), "floor")
                .iter()
                .map(|row| row["gross_m2"].as_f64().unwrap())
                .sum();
            assert!((total - want).abs() < 0.01, "{heated} {degrees}: {total}");
        }

        let (mut narrow, _) = survey_house(degrees, 6000., 2500., "panel 200 C24");
        deck(&mut narrow, degrees, 1, 0., 6000., -180.);
        deck(&mut narrow, degrees, 2, 0., 5700., 2500.);
        deck(&mut narrow, degrees, 3, 5700., 6000., 2500.);
        let loss = transmission(&mut narrow);
        let state = &loss["states"][0];
        let ceilings: f64 = state["parts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| {
                matches!(row["part"].as_str(), Some("floor 2" | "floor 3"))
                    && row["borders"] == "outside"
            })
            .map(|row| row["net_m2"].as_f64().unwrap())
            .sum();
        // (5.7 + 0.3) × 4.5 to air; 27 × 0.6 to ground; 22.6 × 2.5 m² of C24.
        assert!((ceilings - 27.).abs() < 0.001);
        assert_near(&state["h_t"], 76.27069, 0.001);

        // The same strip closed by the 500 mm wall of the upper storey.
        let (mut covered, _) = survey_house(degrees, 6000., 2500., "panel 200 C24");
        deck(&mut covered, degrees, 1, 0., 6000., -180.);
        deck_in(
            &mut covered,
            degrees,
            2,
            [-200., -200., 5700., 4700.],
            2500.,
        );
        deck_in(
            &mut covered,
            degrees,
            3,
            [5700., -200., 6200., 4700.],
            2500.,
        );
        walls(
            &mut covered,
            &inner([5700., 4500.], 0.).map(point),
            2680.,
            &json!({"height":2500,"layers":"panel 500 C24","storey":"OG"}),
        );
        deck(&mut covered, degrees, 4, 0., 6000., 5180.);
        let loss = transmission(&mut covered);
        assert_eq!(loss["missing"]["boundaries"], json!([]));
        assert_near(&loss["states"][0]["h_t"], 91.459, 0.001);

        let (mut joined, _) = survey_house(degrees, 6000., 2500., "panel 200 C24");
        deck(&mut joined, degrees, 1, 0., 6000., -180.);
        deck_in(&mut joined, degrees, 2, [-200., -200., 6200., 4700.], 2500.);
        walls(
            &mut joined,
            &inner([6000., 4500.], 0.).map(point),
            2680.,
            &json!({"height":2500,"layers":"panel 200 C24","storey":"OG"}),
        );
        let points = [[3000., -10.], [3000., 4510.]]
            .map(point)
            .map(|[x, y]| [x, y, 2680.]);
        run(
            &mut joined,
            "timberwall.create",
            json!({"points":points,"closed":false,
            "height":2500,"thickness":160,"braces":"none","pins":0,"storey":"OG"}),
        );
        deck(&mut joined, degrees, 3, 0., 6000., 5180.);
        // Both storeys heated: even the 4.5 × 0.16 strip lies inside.
        assert_eq!(
            borders(&list(&mut joined), "floor 2"),
            [("heated".to_owned(), 31.36)]
        );

        let (mut s, slab) = survey(degrees);
        run(&mut s, "floor.create", slab(-300., 6300., -180.));
        run(&mut s, "floor.create", slab(-300., 6300., 2500.));
        run(&mut s, "floor.create", slab(-300., 6300., 3900.));
        let full = list(&mut s);
        // 6.6 × 5.1 = 33.66, not twice that. A half-width deck leaves a
        // double-height bay with half the room area and half the wall strips.
        assert_eq!(borders(&full, "floor 2"), [("outside".to_owned(), 33.66)]);
        assert!(borders(&full, "floor 3").is_empty());
        let half = slab(-300., 3000., 2500.);
        run(
            &mut s,
            "floor.edit",
            json!({"floor":2, "outline":half["outline"]}),
        );
        let split = list(&mut s);
        for id in ["floor 2", "floor 3"] {
            assert_eq!(
                borders(&split, id),
                [("outside".to_owned(), 16.83)],
                "{split}"
            );
        }
        assert_eq!(split["missing"]["boundaries"], json!([]));
        run(&mut s, "floor.delete", json!({"floor":2}));
        assert_eq!(
            borders(&list(&mut s), "floor 3"),
            [("outside".to_owned(), 33.66)]
        );
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(list(&mut s), split);
        run(&mut s, "floor.create", slab(3000., 6300., 2500.));
        let joined = list(&mut s);
        assert!(borders(&joined, "floor 3").is_empty());
        assert_eq!(borders(&joined, "floor 4"), [("outside".to_owned(), 16.83)]);
        if degrees == 0. {
            // With a real room above the higher deck, that deck is its floor
            // against the cold void, not another ceiling of the lower room.
            let inside = inner([6000., 4500.], 0.);
            walls(
                &mut s,
                &inside,
                4080.,
                &json!({"height":2500,"layers":"platte 300 Ziegel","storey":"OG"}),
            );
            run(&mut s, "room.name", json!({"room":2,"name":"Study"}));
            assert_eq!(
                borders(&list(&mut s), "floor 3"),
                [("unheated".to_owned(), 33.66)]
            );
            // A 1 × 2 m stair opening reduces only the net area of its own deck.
            run(
                &mut s,
                "floor.opening",
                json!({"floor":2,"from":[1000,1000,2500],"to":[2000,3000,2500],"kind":"stairs"}),
            );
            let open = list(&mut s);
            assert_eq!(borders(&open, "floor 3"), [("unheated".to_owned(), 33.66)]);
            let low = of_kind(&open, "floor")
                .into_iter()
                .find(|row| row["part"] == "floor 2")
                .unwrap();
            assert_eq!(low["net_m2"], 14.83);
            let gaps = open["missing"]["boundaries"].as_array().unwrap();
            let gap = gaps.iter().find(|gap| gap["room"] == 1).unwrap();
            assert_eq!(gap["side"], "above");
            assert_eq!(gap["area_m2"], 2.);
            assert_eq!(gap["opening"], true);
            assert_eq!(gap["holds_back"], false);
        }
    }
}

#[test]
fn each_deck_counts_once_and_only_a_free_overlap_can_hold_back_the_total() {
    for degrees in [0., 23.] {
        let point = survey_point(degrees);
        for (case, side, want, size) in [
            ("crossing", "above", 63.36, 63.36),
            ("raised", "below", 27., 0.54),
            // The passage and the wall take nothing from 9.6 × 6.6.
            ("passage", "above", 63.36, 0.),
            // Both outlines project 50 mm on all sides: 9.7 × 6.7.
            ("projecting", "above", 64.99, 0.),
            // Only 4.88 of 8.88 clear metres heated, panel in the cold room.
            ("cold", "above", 63.36 * 4.88 / 8.88, 0.),
            ("frame", "above", 63.36, 0.),
            ("tiny", "above", 63.36, 0.),
            ("bearing", "above", 63.36, 1.32),
        ] {
            let raised = case == "raised";
            let mut s = session();
            let (width, depth, layers) = if raised {
                (6000., 4500., "panel 200 C24")
            } else {
                (9000., 6000., "panel 300 C24")
            };
            walls(
                &mut s,
                &inner([width, depth], 0.).map(point),
                0.,
                &json!({"height":2500,"layers":layers,"storey":"EG"}),
            );
            let line = |x, y, end| [[x, y], [x, end]].map(point).map(|[a, b]| [a, b, 0.]);
            if raised || case == "frame" {
                let points = if raised {
                    line(3000., -10., 4510.)
                } else {
                    line(5000., 10., 6000.)
                };
                run(
                    &mut s,
                    "timberwall.create",
                    json!({"points":points,"height":2500,
                    "thickness":160,"braces":"none","pins":0,"storey":"EG"}),
                );
            }
            let bearing = matches!(case, "tiny" | "bearing");
            if bearing || matches!(case, "passage" | "cold") {
                let (x, thickness) = if bearing { (4800., 300) } else { (5000., 120) };
                let [start, end] = line(x, 0., if case == "passage" { 5000. } else { 6000. });
                run(
                    &mut s,
                    "wall.create",
                    json!({"start":start,"end":end,"side":"left",
                    "height":2500,"layers":format!("panel {thickness} C24"),"storey":"EG"}),
                );
            }
            let edge = if case == "projecting" { 350. } else { 300. };
            let full = [-edge, -edge, 9000. + edge, 6000. + edge];
            let mut n = 0;
            let mut lay = |[l, b, r, t]: [f64; 4], z: i32, height: i32, u: &str| {
                n += 1;
                let outline = [[l, b], [r, b], [r, t], [l, t]]
                    .map(point)
                    .map(|[a, b]| [a, b, 0.]);
                let [x, y] = turned([0., 1.], degrees);
                // At 23° both crossing ceilings rise 1% along the house.
                let top = if case == "crossing" && degrees != 0. && n > 1 {
                    z + 96
                } else {
                    z
                };
                run(
                    &mut s,
                    "floor.create",
                    json!({"outline":outline,"along":[x,y,0],
                    "heights":format!("{z};{top};{top};{z}"),"joist_height":height,
                    "above":"none","lift_above":false}),
                );
                run(&mut s, SET, json!({"floor":n,"u_value":u}));
            };
            if raised {
                // Both ends claim the same 0.12 × 4.5 under the partition.
                lay([0., 0., 3000., 4500.], 240, 180, "1");
                lay([2880., 0., 6000., 4500.], 240, 180, "1");
                lay([0., 0., 6000., 4500.], 2500, 180, "1");
            } else {
                lay(full, -180, 180, "1");
                if case == "crossing" {
                    // 9.6 × 6.6, not twice that.
                    lay(full, 2500, 120, "1");
                    lay(full, 2560, 180, "1");
                } else if bearing {
                    // 6.6 × 0.2 m on the wall, or 6.6 × 0.0002 m (no note).
                    let lap = if case == "tiny" { 0.2 } else { 200. };
                    lay([-300., -300., 4750., 6300.], 2500, 180, "1");
                    lay([4750. - lap, -300., 9300., 6300.], 2500, 180, "1");
                } else {
                    lay(full, 2500, 180, "1");
                    if case == "cold" {
                        lay([5010., 10., 8990., 5990.], 2400, 100, "1");
                        let [x, y] = point([2000., 3000.]);
                        run(
                            &mut s,
                            "room.name",
                            json!({"at":[x,y,1000],"name":"Living"}),
                        );
                    }
                }
            }
            if degrees != 0. {
                reopened(&mut s, &|_| {});
            }
            let loss = transmission(&mut s);
            let state = &loss["states"][0];
            let parts = state["parts"].as_array().unwrap();
            let total: f64 = parts
                .iter()
                .filter(|p| {
                    p["part"].as_str().unwrap().starts_with("floor ")
                        && p["borders"] == if raised { "ground" } else { "outside" }
                })
                .map(|p| p["net_m2"].as_f64().unwrap())
                .sum();
            assert!((total - want).abs() < 0.001, "{case} {degrees}: {total}");
            let gaps = &loss["missing"]["boundaries"];
            assert_eq!(list(&mut s)["missing"]["boundaries"], *gaps);
            if size == 0. {
                assert_eq!(*gaps, json!([]));
            } else {
                assert_eq!(gaps[0]["side"], side, "{case} {degrees}: {gaps}");
                assert_eq!(gaps[0]["area_m2"], size);
                for (lang, words) in [
                    ("en", "overlap counted once (X"),
                    ("de", "Überlappung nur einmal gezählt (X"),
                ] {
                    assert!(gaps[0][lang].as_str().unwrap().contains(words));
                }
                assert_eq!(gaps[0]["holds_back"], case == "crossing");
            }
            assert_eq!(
                state["h_t"].is_number(),
                case != "crossing",
                "{case}: {gaps}"
            );
        }
    }
}

fn energy_of(s: &mut Session, floors: usize) -> Value {
    for floor in 1..=floors {
        run(s, SET, json!({"floor":floor, "u_value":"0.8"}));
    }
    run(s, "energy.set", json!({"volume":"100","outside":"-12"}));
    run(s, "list.energy", json!({})).value
}

/// 23.4 × 5 m of masonry and just two exposed 6.6 × 5.1 m decks:
/// 117 × (1/(.13 + .3/.81 + .04) + .1) + 33.66 × (.8 × 1.6 + .2) = 278.03 W/K.
/// With ventilation (100 × .190) and 32 K: 9.51 kW.
#[test]
fn the_air_between_decks_and_the_air_of_a_gallery() {
    for gap in [0., 20., 140., 300., 499., 500., 501.] {
        let (mut s, slab) = survey_house(0., 6000., 2500., MASONRY);
        let height = if gap == 140. { 60. } else { 180. };
        let foot = 2500. + height + gap + 180.;
        run(&mut s, "floor.create", slab(-300., 6300., -180.));
        let mut low = slab(-300., 6300., 2500.);
        low["joist_height"] = json!(height);
        run(&mut s, "floor.create", low);
        run(&mut s, "floor.create", slab(-300., 6300., foot - 180.));
        walls(
            &mut s,
            &inner([6000., 4500.], 0.),
            foot,
            &json!({"height":2500, "layers":MASONRY, "storey":"OG"}),
        );
        run(&mut s, "floor.create", slab(-300., 6300., foot + 2500.));
        let loss = energy_of(&mut s, 4);
        let own = list(&mut s);
        assert_eq!(loss["missing"]["boundaries"], json!([]));
        if gap <= 500. {
            for deck in ["floor 2", "floor 3"] {
                assert_eq!(
                    borders(&own, deck),
                    [("heated".to_owned(), 33.66)],
                    "{gap} mm"
                );
            }
            assert_near(&loss["states"][0]["h_t"], 278.03, 0.01);
            assert_near(&loss["states"][0]["load_kw"], 9.51, 0.01);
        } else {
            assert_eq!(borders(&own, "floor 3"), [("unheated".to_owned(), 33.66)]);
        }
    }

    // At 9.3 m add 2 × 3.3 × 5 m of wall and 3.3 × 5.1 m per deck.
    for (width, right, want) in [
        (9300., 4620., 367.31),
        (6000., 3000., 278.03),
        (6000., 6300., 278.03),
    ] {
        let (mut s, slab) = survey_house(0., width, 2500., MASONRY);
        let edge = width + 300.;
        run(&mut s, "floor.create", slab(-300., edge, -180.));
        run(&mut s, "floor.create", slab(-300., right, 2500.));
        if width == 9300. {
            run(
                &mut s,
                "wall.create",
                json!({"start":[4800,0,0],"end":[4800,4500,0],
                "height":2500,"layers":MASONRY,"storey":"EG"}),
            );
            run(&mut s, "floor.create", slab(4680., edge, 2500.));
        } else if right == edge {
            run(
                &mut s,
                "floor.opening",
                json!({"floor":2, "from":[3000,0,2500],"to":[6000,4500,2500],"kind":"other"}),
            );
        }
        walls(
            &mut s,
            &inner([width, 4500.], 0.),
            2680.,
            &json!({"height":2500, "layers":MASONRY, "storey":"OG"}),
        );
        run(&mut s, "floor.create", slab(-300., edge, 5180.));
        let loss = energy_of(&mut s, if width == 9300. { 4 } else { 3 });
        assert_eq!(loss["missing"]["boundaries"], json!([]));
        assert_near(&loss["states"][0]["h_t"], want, 0.01);
        if width == 6000. {
            run(&mut s, SET, json!({"room":1,"heated":"no"}));
            let get = |s: &mut Session, storey| {
                run(s, LIST, json!({"storey":storey})).value["missing"]["boundaries"].clone()
            };
            assert_eq!(get(&mut s, "EG"), json!([]));
            let gaps = get(&mut s, "OG");
            assert_eq!(gaps[0]["area_m2"], 13.5);
            assert_eq!(gaps[0]["side"], "below");
            assert_eq!(gaps[0]["holds_back"], right < edge);
            assert_eq!(gaps[0]["opening"], right == edge);
            run(&mut s, SET, json!({"room":1,"heated":"yes"}));
            run(&mut s, SET, json!({"room":2,"heated":"no"}));
            let gaps = get(&mut s, "EG");
            assert_eq!(gaps[0]["side"], "above");
            assert_eq!(gaps[0]["area_m2"], 13.5);
            assert_eq!(gaps[0]["holds_back"], right < edge);
        }
    }
}

#[test]
fn only_substantial_gaps_hold_back_totals() {
    // 5 × 4 m: 12.5 × 4000 = 0.05 m², 50 × 4000 = exactly 1 %.
    // Either side of each limit differs by 2 mm², invisible at list precision.
    for turn in [0., 23.] {
        let point = survey_point(turn);
        for width in [12.4995, 12.5, 12.5005, 49.9995, 50., 50.0005] {
            let mut s = session();
            walls(
                &mut s,
                &inner([5000., 4000.], 0.).map(point),
                0.,
                &json!({"height":2500,"layers":MASONRY,"storey":"EG"}),
            );
            let right = 5000. - width;
            for z in [-180., 2500.] {
                let outline = [
                    [-300., -300.],
                    [right, -300.],
                    [right, 4300.],
                    [-300., 4300.],
                ]
                .map(|p| {
                    let [x, y] = point(p);
                    [x, y, z]
                });
                run(
                    &mut s,
                    "floor.create",
                    json!({"outline":outline,"joist_height":180,"above":"none","lift_above":false}),
                );
            }
            let check = |loss: Value| {
                let gaps = loss["missing"]["boundaries"].as_array().unwrap();
                assert_eq!(
                    gaps.len(),
                    if width < 12.5 { 0 } else { 2 },
                    "{turn}° {width}"
                );
                for gap in gaps {
                    assert_eq!(gap["holds_back"], width > 50., "{turn}° {width}");
                }
                assert_eq!(
                    loss["states"][0]["h_t"].is_null(),
                    width > 50.,
                    "{turn}° {width}"
                );
            };
            check(energy_of(&mut s, 2));
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("gaps.frato");
            run(&mut s, "file.save", json!({"path":path}));
            run(&mut s, "file.open", json!({"path":path}));
            check(run(&mut s, "list.energy", json!({})).value);
        }
    }

    // At 4.5 m long, 11 mm stays below 0.05 m², 12 mm shows.
    // 60 mm covers exactly 1 % of 27 m². Check the real area before rounding.
    for width in [11., 12., 59., 60., 61.] {
        let (mut s, slab) = survey_house(0., 6000., 2500., MASONRY);
        for z in [-180., 2500.] {
            run(&mut s, "floor.create", slab(-300., 6000. - width, z));
        }
        let loss = energy_of(&mut s, 2);
        let gaps = loss["missing"]["boundaries"].as_array().unwrap();
        assert_eq!(gaps.len(), if width < 12. { 0 } else { 2 });
        for gap in gaps {
            assert_near(&gap["area_m2"], width * 0.0045, 0.0051);
            let x = gap["at"][0].as_f64().unwrap();
            assert!((6000. - width..6000.).contains(&x));
            assert_eq!(gap["holds_back"], width > 60.);
        }
        assert_eq!(loss["states"][0]["h_t"].is_null(), width > 60.);
    }
    let (mut s, slab) = survey_house(0., 6000., 2500., MASONRY);
    for z in [-180., 2500.] {
        run(&mut s, "floor.create", slab(-300., 6300., z));
    }
    for (floor, z, kind) in [(1, -180, "stairs"), (2, 2500, "other")] {
        run(
            &mut s,
            "floor.opening",
            json!({"floor":floor,"kind":kind,
            "from":[1000,1000,z],"to":[3000,3500,z]}),
        );
    }
    let loss = energy_of(&mut s, 2);
    // Deduct 5 × (.8 × 1.6 + .2) from the one-storey 163.93 W/K.
    assert_near(&loss["states"][0]["h_t"], 156.53, 0.01);
    let gaps = loss["missing"]["boundaries"].as_array().unwrap();
    assert_eq!(gaps.len(), 2);
    for gap in gaps {
        assert_eq!(gap["opening"], true);
        assert_eq!(gap["area_m2"], 5.);
        assert_eq!(gap["at"], json!([2000., 2250.]));
    }
}

#[test]
fn a_low_platform_is_not_a_ceiling_and_only_the_nearest_ground_deck_counts() {
    for degrees in [0., 23.] {
        let outside = [-200., -200., 6200., 4700.];
        for z in [0., 20., 100., 260., 400., 500.] {
            let (mut s, _) = survey_house(degrees, 6000., 3000., "panel 200 C24");
            deck(&mut s, degrees, 1, 0., 6000., -180.);
            deck(&mut s, degrees, 2, 0., 6000., z);
            deck_in(&mut s, degrees, 3, outside, 3000.);
            let loss = transmission(&mut s);
            assert_near(&loss["states"][0]["h_t"], 87.24483, 0.001);
            assert!(borders(&list(&mut s), "floor 1").is_empty());

            let (mut upper, _) = survey_house(degrees, 6000., 2500., "panel 200 C24");
            deck(&mut upper, degrees, 1, 0., 6000., -180.);
            deck_in(&mut upper, degrees, 2, outside, 2500.);
            walls(
                &mut upper,
                &inner([6000., 4500.], 0.).map(survey_point(degrees)),
                2680.,
                &json!({"height":3000,"layers":"panel 200 C24","storey":"OG"}),
            );
            deck(&mut upper, degrees, 3, 0., 6000., 2680. + z);
            deck_in(&mut upper, degrees, 4, outside, 5680.);
            run(&mut upper, SET, json!({"storey":"EG","heated":"no"}));
            // 39.68483 + 31.36 + (27 + 4.36 under the walls) × 0.6.
            assert_near(
                &transmission(&mut upper)["states"][0]["h_t"],
                89.86083,
                0.001,
            );
        }
        for (z, width) in [(249., 600.), (250., 3000.), (260., 5500.), (500., 3000.)] {
            let (mut s, _) = survey_house(degrees, 6000., 3000., "panel 200 C24");
            deck(&mut s, degrees, 1, 0., 6000., -180.);
            deck(&mut s, degrees, 2, 0., width, z);
            deck_in(&mut s, degrees, 3, [-200., -200., 6200., 4700.], 3000.);
            // 39.68483 walls + 31.36 ceiling + 27 × 0.6 slab; no platform loss.
            assert_near(&transmission(&mut s)["states"][0]["h_t"], 87.24483, 0.001);
        }
        for z in [0., 240., 260., 320., 400., 500., 501.] {
            let (mut s, _) = survey_house(degrees, 6000., 3000., "panel 200 C24");
            deck(&mut s, degrees, 1, 0., 6000., 3000.);
            deck(&mut s, degrees, 2, 0., 6000., z);
            let loss = transmission(&mut s);
            let state = &loss["states"][0];
            let row = state["parts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["part"] == "floor 2")
                .unwrap();
            if z <= 500. {
                // 22.6 × 3 m² of C24 plus 27 × (1 + 0.6) for the two decks.
                assert_eq!(row["borders"], "ground", "{degrees}°, {z}");
                assert_eq!(row["factor"], 0.6);
                assert_near(&state["h_t"], 82.88483, 0.001);
            } else {
                assert_eq!(row["borders"], "outside");
                assert_eq!(loss["missing"]["boundaries"][0]["side"], "below");
                assert!(state["h_t"].is_null());
            }
        }
    }

    for z in [360, 499, 500, 501] {
        let (mut s, slab) = survey_house(0., 6000., 3500., MASONRY);
        run(&mut s, "floor.create", slab(-300., 6300., -180.));
        run(
            &mut s,
            "floor.create",
            json!({"outline":[[0,0,z],[3000,0,z],[3000,4500,z],[0,4500,z]],
            "joist_height":180,"above":"none","lift_above":false}),
        );
        run(&mut s, "floor.create", slab(-300., 6300., 3500.));
        for (floor, u) in [(1, "0.3"), (2, "2.0"), (3, "0.8")] {
            run(&mut s, SET, json!({"floor":floor,"u_value":u}));
        }
        let own = list(&mut s);
        let ceiling = if z <= 500 { 33.66 } else { 16.83 };
        assert_eq!(borders(&own, "floor 3"), [("outside".to_owned(), ceiling)]);
        if z <= 500 {
            // 23.4 × 3.5 × (U + 0.1) walls + 33.66 × (0.3 × 0.6 + 0.8 + 0.2) decks.
            let loss = run(&mut s, "list.energy", json!({})).value;
            assert_near(&loss["states"][0]["h_t"], 199.47, 0.01);
        }
    }
    let (mut s, slab) = survey_house(0., 6000., 2500., MASONRY);
    for z in [-360., -180., 2500.] {
        run(&mut s, "floor.create", slab(-300., 6300., z));
    }
    let own = list(&mut s);
    assert!(borders(&own, "floor 1").is_empty());
    assert_eq!(borders(&own, "floor 2"), [("ground".to_owned(), 33.66)]);
}

/// A chimney is a deduction, not a window. Even after an edit or a file round trip
/// only a real 0.8 × 1.2 = 0.96 m² window can carry the typed 1.42 W/(m²K).
#[test]
fn a_chimney_never_passes_a_hidden_u_value_to_a_roof_window() {
    let mut s = session();
    let inside = inner([6000., 4000.], 0.);
    walls(
        &mut s,
        &inside,
        0.,
        &json!({"height":2700,"layers":"platte 160 Ziegel"}),
    );
    run(&mut s, "roof.create", json!({"pitch":45_f64.to_radians()}));
    // Keep testing the version-one/eight boundary with an older bare roof.
    reopened(&mut s, &|doc| {
        recipes(doc, "roof")[0]["rules"]
            .as_object_mut()
            .unwrap()
            .remove("trimmer_joint");
    });
    let chimney = json!({"opening":1,"kind":"chimney","width":500,"length":600});
    let window = json!({"opening":1,"kind":"window","width":800,"length":1200});
    run(
        &mut s,
        "roof.opening",
        json!({"at":[2500,1000,0],"kind":"chimney","width":500,"length":600}),
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("roof.frato");
    let save = |s: &mut Session| {
        run(s, "file.save", json!({"path":path}));
        newest().load::<Value>(&path).unwrap().source_version
    };
    let load = |s: &mut Session| run(s, "file.open", json!({"path":path}));
    let set = json!({"roof":1,"opening":1,"u_value":"1.42"});
    let err = run_err(&mut s, SET, set.clone());
    assert!(format!("{err:?}").contains("Schornstein"));
    assert_eq!(save(&mut s), 1);
    let read = load(&mut s);
    assert!(
        !says(&read, "Schornstein") && !says(&read, "unbrauchbar"),
        "{read:?}"
    );
    assert_eq!(save(&mut s), 1);
    run(&mut s, "roof.opening", window.clone());
    run(&mut s, SET, set);
    let change = run(&mut s, "roof.opening", chimney.clone());
    assert!(says(&change, "U-Wert des Fensters"), "{change:?}");
    assert_eq!(save(&mut s), 1);
    run(&mut s, "edit.undo", json!({}));
    let value = |s: &mut Session| {
        let own = list(s);
        let row = own["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["part"] == "roof 1 window 1")
            .unwrap();
        assert_eq!(row["net_m2"], 0.96);
        row["u_value"].clone()
    };
    assert_eq!(value(&mut s), 1.42);
    assert_eq!(save(&mut s), 8);
    run(&mut s, "roof.opening", chimney);
    // A previous writer could store a hidden value on that very chimney.
    let read = reopened(&mut s, &|doc| {
        recipes(doc, "roof")[0]["openings"][0]["u_value"] = json!(1.42);
    });
    let warnings = read
        .notes
        .iter()
        .filter(|n| n.en.contains("chimney") && n.de.contains("Schornstein"));
    assert_eq!(warnings.count(), 1, "{read:?}");
    assert_eq!(save(&mut s), 1);
    assert!(!says(&load(&mut s), "Schornstein"));
    run(&mut s, "roof.opening", window);
    assert!(value(&mut s).is_null());
}

/// Split 6 × 4 m at 4 m: the explicitly cold room keeps 16 m².
/// The 160 mm partition leaves (6 − 4 − 0.16) × 4 = 7.36 m² heated by preset.
#[test]
fn the_heating_preset_only_speaks_for_rooms_without_a_setting() {
    let mut s = session();
    let inside = inner([6000., 4000.], 0.);
    walls(
        &mut s,
        &inside,
        0.,
        &json!({"height":2700,"layers":"platte 160 Ziegel"}),
    );
    run(&mut s, SET, json!({"room":1,"heated":"no"}));
    run(
        &mut s,
        "wall.create",
        json!({"start":[4000,0,0],"end":[4000,4000,0],"height":2700,"layers":"platte 160 Ziegel"}),
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("split.frato");
    run(&mut s, "file.save", json!({"path":path}));
    run(&mut s, "file.open", json!({"path":path}));
    let csv = dir.path().join("split.csv");
    let out = run(&mut s, LIST, json!({"path":csv,"language":"en"}));
    let rooms = &out.value["rooms"];
    for (index, area, heated) in [(0, 16.0, false), (1, 7.36, true)] {
        assert_eq!(rooms[index]["area"], area);
        assert_eq!(rooms[index]["heated"], heated);
    }
    assert!(says(&out, "Räume ohne eigene Vorgabe"));
    let text = std::fs::read_to_string(csv).unwrap();
    assert!(text.contains("Rooms without an explicit setting count as heated"));
    assert!(text.contains("Set as not heated: Room 1"));
    assert!(!text.contains("all count as heated"));
}

/// The warm bend is at y=1840. At the top of 100 mm wool over
/// 36.5 mm lining it is 136.5 tan(22.5°) closer to the eaves.
#[test]
fn the_loft_in_the_envelope_ends_at_the_cold_face_of_the_wool() {
    let (mut s, _) = Fake::session();
    let corners = inner([9990., 8490.], 340.);
    walls(
        &mut s,
        &corners,
        0.,
        &json!({"height":600,"layers":"platte 340 Ziegel"}),
    );
    let z = 800. - 340. + 236.5 * 2_f64.sqrt();
    let outline = inner([9990., 8490.], 0.).map(|[x, y]| [x, y, z]);
    run(
        &mut s,
        "roof.create",
        json!({"outline":outline,"pitch":45_f64.to_radians(),"measure":"rafter"}),
    );
    run(
        &mut s,
        "roof.layers",
        json!({"ceiling":2300,"below":"lattung 24; platte 12.5 Gipsplatte","between":"dämmung 100 Mineralwolle"}),
    );
    let envelope = list(&mut s);
    assert_eq!(
        borders(&envelope, "roof 1 ceiling"),
        [("unheated".to_owned(), 49.18)]
    );
    let slopes = of_kind(&envelope, "roof");
    assert_eq!(slopes.len(), 2);
    for slope in slopes {
        assert_near(
            &slope["gross_m2"],
            9.99 * (1.84 - 0.1365 * (2_f64.sqrt() - 1.)) * 2_f64.sqrt(),
            0.011,
        );
    }
}

/// The thermal face is 200 mm below the roof, 3024 mm at the bend
/// (y = 2000). Each room has half of 10 x 4 m level and 10 x 2 sqrt(2) m
/// on the south slope. Heat them separately so the list cannot combine them.
/// The cheek lies between y and H + y tan(p), below the thermal top.
/// The tall front only leaves a triangle. On the lower front the sloping
/// edge removes another triangle from y = (top - H) / tan(p) onwards.
#[test]
fn the_loft_limits_the_heated_front_and_cheeks_of_a_dormer() {
    for (y, height, pitch) in [(700., 1500., 15_f64), (300., 1100., 10_f64)] {
        let mut s = session();
        walls(
            &mut s,
            &inner([10000., 8000.], 0.),
            0.,
            &json!({"height":900,"layers":"panel 200 Ziegel"}),
        );
        let z = 800. + 200. * 2_f64.sqrt();
        let outline = inner([10000., 8000.], -200.).map(|[x, y]| [x, y, z]);
        run(
            &mut s,
            "roof.create",
            json!({"outline":outline,"pitch":45_f64.to_radians(),"measure":"rafter","gables":"2;4"}),
        );
        run(
            &mut s,
            "roof.layers",
            json!({"between":"insulation 200 Mineral wool","below":"battens 24; panel 12.5 Gypsum board","ceiling":2500}),
        );
        let glass = if height > 1200. { 800. } else { 400. };
        run(
            &mut s,
            "roof.dormer",
            json!({"at":[5000,y,0],"width":2000,"height":height,"kind":"shed","pitch":pitch.to_radians(),
                "window_width":1000,"window_height":glass,"sill":150}),
        );
        let heated = 2736.5 - (z + 200. + y);
        let short = (heated - height).max(0.);
        let cheek = (heated.powi(2) - short.powi(2) / pitch.to_radians().tan()) / 2.;
        let result = run(&mut s, LIST, json!({}));
        // The opening number belongs to a roof light, never to the dormer.
        let note = result
            .notes
            .iter()
            .find(|n| {
                n.en.starts_with("Without a U-value: roof 1 dormer 1 window")
            })
            .unwrap();
        assert!(note.en.contains("separately") && !note.en.contains("envelopedata"));
        assert!(note.de.contains("gesondert") && !note.de.contains("hüllwerte"));
        let envelope = result.value;
        let window = 1000. * (heated - 150.).min(glass);
        let front = 2000. * height.min(heated);
        for (part, column, area) in [
            ("front", "gross_m2", front),
            ("front", "net_m2", front - window),
            ("window", "net_m2", window),
            ("cheeks", "net_m2", 2. * cheek),
        ] {
            let name = format!("roof 1 dormer 1 {part}");
            let actual: f64 = envelope["parts"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|r| r["part"] == name)
                .map(|r| r[column].as_f64().unwrap())
                .sum();
            assert!(
                (actual - area / 1e6).abs() < 0.011,
                "{name} {column}: {actual}, expected {}",
                area / 1e6
            );
        }
    }
}

#[test]
fn the_loft_deducts_only_the_opening_over_each_room_and_face() {
    let root = 2_f64.sqrt();
    for (kind, y, slope, ceiling) in [
        // 400 mm of the shaft on the slope, 200 on the level, then vice versa.
        ("chimney", 1900., 0.6 * 0.4 * root, 0.6 * 0.2),
        ("chimney", 2100., 0.6 * 0.2 * root, 0.6 * 0.4),
        ("chimney", 2700., 0., 0.36),
        // A window goes through square to the slope. Half reaches the
        // thermal face; the part in the cold loft never cuts the ceiling.
        ("window", 2000. - 200. / root, 0.18, 0.),
    ] {
        let mut s = session();
        walls(
            &mut s,
            &inner([10000., 8000.], 300.),
            0.,
            &json!({"height":900,"layers":"platte 300 Ziegel"}),
        );
        run(
            &mut s,
            "wall.create",
            json!({
                "start":[4900,300,0],"end":[4900,7700,0],"height":900,"layers":"platte 200 Ziegel"
            }),
        );
        let z = 3024. - 2000. + 200. * root;
        let outline = inner([10000., 8000.], 0.).map(|[x, y]| [x, y, z]);
        run(
            &mut s,
            "roof.create",
            json!({
                "outline":outline,"pitch":45_f64.to_radians(),"measure":"rafter","gables":"2;4"
            }),
        );
        run(
            &mut s,
            "roof.layers",
            json!({"ceiling":3000,"below":"battens 24"}),
        );
        run(
            &mut s,
            "roof.opening",
            json!({
                "at":[2500,y,0],"kind":kind,"width":600,"length":600
            }),
        );
        for room in [1, 2] {
            run(&mut s, SET, json!({"room":room,"heated":"yes"}));
            run(&mut s, SET, json!({"room":3-room,"heated":"no"}));
            let envelope = list(&mut s);
            let parts = envelope["parts"].as_array().unwrap();
            for (name, gross, cut) in [
                ("roof 1 side 1", 10. * root, slope),
                ("roof 1 ceiling", 20., ceiling),
            ] {
                let row = parts.iter().find(|r| r["part"] == name).unwrap();
                assert_near(&row["gross_m2"], gross, 0.006);
                let net = if room == 1 { gross - cut } else { gross };
                assert_near(&row["net_m2"], net, 0.006);
            }
            let window = parts.iter().find(|r| r["part"] == "roof 1 window 1");
            if kind == "window" && room == 1 {
                assert_near(&window.unwrap()["net_m2"], slope, 0.006);
            } else {
                assert!(window.is_none());
            }
        }
    }
}
