//! `measure.angle` between edges and faces of real solids, against angles worked out by hand.

use super::*;

/// What is clicked: a place near the edge or the face of a part.
type Side = (u64, DVec3);

struct Bench {
    session: Session,
    /// Everything stands turned about Z by this.
    turn: f64,
}

impl Bench {
    fn place(&self, at: [f64; 3]) -> DVec3 {
        let (sin, cos) = self.turn.sin_cos();
        let [x, y, z] = at;
        DVec3::new(x * cos - y * sin, x * sin + y * cos, z)
    }

    fn beam(&mut self, start: [f64; 3], end: [f64; 3], height: f64) -> u64 {
        let [start, end] = [start, end].map(|at| self.place(at).to_array());
        beam(&mut self.session, start, end, 80.0, height)
    }

    fn panel(&mut self, corners: [[f64; 3]; 3]) -> u64 {
        let corners = corners.map(|at| self.place(at).to_array());
        let panel = json!({"points": corners, "thickness": 18});
        made(&run(&mut self.session, "panel.outline", panel), "element")
    }

    fn ask(&self, first: Side, second: Option<Side>, seen_along: Option<[f64; 3]>) -> Value {
        let mut ask = json!({"first": first.1.to_array(), "first_element": first.0});
        if let Some((element, at)) = second {
            ask["second"] = json!(at.to_array());
            ask["second_element"] = json!(element);
        }
        if let Some(way) = seen_along {
            // The model as it was drawn takes the short words, the turned one the same direction.
            let axis = way.iter().position(|part| *part == 1.0).unwrap();
            if self.turn == 0.0 {
                ask["plane"] = json!(["x", "y", "z"][axis]);
            } else {
                ask["direction"] = json!(self.place(way).to_array());
            }
        }
        ask
    }
}

fn close(value: &Value, wanted: f64, what: &str) {
    let own = value.as_f64().unwrap_or_else(|| panic!("{what}: {value}"));
    assert!((own - wanted).abs() < 1e-6, "{what}: {own}, not {wanted}");
}

const X: Option<[f64; 3]> = Some([1.0, 0.0, 0.0]);
const Y: Option<[f64; 3]> = Some([0.0, 1.0, 0.0]);
const Z: Option<[f64; 3]> = Some([0.0, 0.0, 1.0]);

/// Start and end of a beam are a corner of its section, so the line between them is one of its edges.
#[test]
fn angles_between_edges_and_faces_are_those_of_the_drawing() {
    for turn in [0.0, 23f64.to_radians()] {
        let mut b = Bench {
            session: real(),
            turn,
        };
        // A rafter that rises 3 on 4 over a level tie beam: 5000 long.
        let rafter = b.beam([0.0; 3], [4000.0, 0.0, 3000.0], 160.0);
        let rafter = (rafter, b.place([2000.0, 0.0, 1500.0]));
        let tie = b.beam([0.0; 3], [5000.0, 0.0, 0.0], 160.0);
        let tie = (tie, b.place([2500.0, 0.0, 0.0]));
        let steep = (3f64 / 4.0).atan().to_degrees();
        // Its side at x = 0 stands plumb, and the edge of the rafter comes out of it at the bottom.
        let upright = b.beam([0.0, -1000.0, 0.0], [0.0, 1000.0, 0.0], 1000.0);
        let upright = (upright, b.place([0.0, 100.0, 700.0]));
        // Two rafters of 40 degrees to a ridge at (13000, 0, 3000 tan 40). What is missing to 180 is 40 + 40.
        let cos = 40f64.to_radians().cos();
        let up = 40f64.to_radians().tan();
        let left = b.beam([10000.0, 0.0, 0.0], [13000.0, 0.0, 3000.0 * up], 160.0);
        let left = (left, b.place([11500.0, 0.0, 1500.0 * up]));
        let right = b.beam([16000.0, 0.0, 0.0], [13000.0, 0.0, 3000.0 * up], 160.0);
        let right = (right, b.place([14500.0, 0.0, 1500.0 * up]));
        // The two faces of a roof of 40 degrees that meet over a square corner at (20000, 0, 0): one rises along Y, the
        // other along X, and the hip runs over the diagonal of the plan.
        let top = 2000.0 * up;
        let at = |x: f64, y: f64, z: f64| [20000.0 + x, y, z];
        let hip = [at(0.0, 0.0, 0.0), at(2000.0, 2000.0, top)];
        let along_x = b.panel([hip[0], at(4000.0, 0.0, 0.0), hip[1]]);
        let along_y = b.panel([hip[0], hip[1], at(0.0, 4000.0, 0.0)]);
        let hip = (along_x, b.place(at(1000.0, 1000.0, top / 2.0)));
        let along_x = (along_x, b.place(at(2000.0, 600.0, 600.0 * up)));
        let along_y = (along_y, b.place(at(600.0, 1500.0, 600.0 * up)));
        // In plan 1 along both axes and up by tan 40: over a way of root 2.
        let hip_slope = (up / 2f64.sqrt()).atan().to_degrees();
        assert!((hip_slope - 30.68).abs() < 0.005);
        // Out of the faces point (0, -sin, cos) and (-sin, 0, cos), with cos² between them. The roof is what is missing
        // to 180 of that: acos(0.5868) = 54.07, so 125.93.
        let dihedral = 180.0 - (cos * cos).acos().to_degrees();
        assert!((dihedral - 125.93).abs() < 0.005);
        // Two that pass each other 500 apart, one along X and one at 45 degrees to it.
        let low = b.beam([30000.0, 0.0, 0.0], [34000.0, 0.0, 0.0], 160.0);
        let low = (low, b.place([33000.0, 0.0, 0.0]));
        let high = b.beam([30000.0, 0.0, 500.0], [33000.0, 3000.0, 500.0], 160.0);
        let high = (high, b.place([32000.0, 2000.0, 500.0]));

        // (what, first, second, seen along, angle, slopes)
        let cases = [
            (
                "rafter and tie beam",
                rafter,
                tie,
                None,
                steep,
                [steep, 0.0],
            ),
            (
                "the same from the front",
                rafter,
                tie,
                Y,
                steep,
                [steep, 0.0],
            ),
            // The side goes on upwards from where the rafter meets it: 90 - 36.87.
            (
                "rafter and plumb side",
                rafter,
                upright,
                None,
                90.0 - steep,
                [steep, 90.0],
            ),
            ("ridge", left, right, None, 100.0, [40.0, 40.0]),
            ("roof faces", along_x, along_y, None, dihedral, [40.0, 40.0]),
            // Each eaves runs along one side of the square corner.
            (
                "roof faces in plan",
                along_x,
                along_y,
                Z,
                90.0,
                [40.0, 40.0],
            ),
            // Looking along the eaves, one face is its pitch and the other a level line. Both places lie on the side of the
            // eaves, below where the level line meets the slope.
            (
                "roof faces along the eaves",
                along_x,
                along_y,
                X,
                40.0,
                [40.0, 40.0],
            ),
            ("passing each other", low, high, None, 45.0, [0.0, 0.0]),
            ("the same in plan", low, high, Z, 45.0, [0.0, 0.0]),
        ];
        for (what, first, second, seen, angle, slopes) in cases {
            let ask = b.ask(first, Some(second), seen);
            let value = run(&mut b.session, "measure.angle", ask).value;
            let what = format!("{what}, turned by {turn}");
            close(&value["angle"], angle, &what);
            close(&value["supplement"], 180.0 - angle, &what);
            close(&value["slopes"][0], slopes[0], &what);
            close(&value["slopes"][1], slopes[1], &what);
        }

        // One alone: the edge of the rafter is as long as the rafter.
        let alone = [
            ("rafter", rafter, "edge", steep, Some((5000.0, 0.0))),
            // From (0, 0, 0) to (2000, 2000, top): root of 2 * 2000² + top².
            (
                "hip",
                hip,
                "edge",
                hip_slope,
                Some(((8e6 + top * top).sqrt(), 45.0)),
            ),
            ("roof face", along_x, "face", 40.0, None),
        ];
        for (what, side, kind, slope, line) in alone {
            let ask = b.ask(side, None, None);
            let own = run(&mut b.session, "measure.angle", ask).value["first"].clone();
            assert_eq!(own["kind"], kind, "{what}");
            close(&own["slope"], slope, what);
            if let Some((length, in_plan)) = line {
                close(&own["length"], length, what);
                close(&own["in_plan"], in_plan + turn.to_degrees(), what);
            }
        }

        // Along the tie beam nothing is left of it but a point.
        let ask = b.ask(rafter, Some(tie), X);
        let error = run_err(&mut b.session, "measure.angle", ask);
        let CommandError::Refused(told) = error else {
            panic!("{error:?}")
        };
        assert!(told.de.starts_with("Die zweite Kante steht senkrecht"));
    }
}

#[test]
fn what_is_parallel_has_a_distance_and_what_is_round_an_axis() {
    let mut s = real();
    // Joists 80 wide with 625 from one to the next: 545 are clear, whether faces or edges are clicked.
    let near = beam(&mut s, [0.0; 3], [4000.0, 0.0, 0.0], 80.0, 160.0);
    let far = beam(&mut s, [0.0, 625.0, 0.0], [4000.0, 625.0, 0.0], 80.0, 160.0);
    // The third pair lies up to 30 beside the edges, as somebody types it: the places on the edges count.
    let places = [
        ([500, 80, 80], [3000, 625, 80]),
        ([500, 80, 0], [3000, 625, 0]),
        ([500, 90, -28], [3000, 625, -1]),
    ];
    for (first, second) in places {
        let ask =
            json!({"first": first, "first_element": near, "second": second, "second_element": far});
        let done = run(&mut s, "measure.angle", ask);
        close(&done.value["angle"], 0.0, "joists");
        close(&done.value["distance"], 545.0, "joists");
        close(&done.value["first"]["point"][1], 80.0, "joists");
        assert!(done.notes[0].de.contains("ihr Abstand ist 545,0 mm"));
    }
    // One that is off by 0.1 over its 5000: at x = 500 its edge has come from y 1625 to 1625.01, that is 1545.01 from
    // the side at y 80. Off by 5 it has an angle: atan(5 / 5000) = 0.0573.
    for (off, name, wanted) in [(0.1, "distance", 1545.01), (5.0, "angle", 0.0573)] {
        let askew = beam(
            &mut s,
            [0.0, 1625.0, 0.0],
            [5000.0, 1625.0 + off, 0.0],
            80.0,
            160.0,
        );
        let ask = json!({"first": [500, 80, 0], "first_element": near, "second": [3000, 1625.0 + off * 0.6, 0], "second_element": askew});
        let value = run(&mut s, "measure.angle", ask).value;
        let own = value[name].as_f64().unwrap();
        assert!((own - wanted).abs() < 1e-4, "{name}: {own}");
        assert_eq!(value["parallel"], json!((off < 1.0).then_some(true)));
    }
    // A rafter over the first joist runs along it only in plan, where one covers the other: no distance of 0.
    let rafter = beam(&mut s, [0.0; 3], [4000.0, 0.0, 3000.0], 80.0, 160.0);
    let ask = json!({"first": [2000, 0, 1500], "first_element": rafter, "second": [2500, 0, 0], "second_element": near, "plane": "z"});
    let done = run(&mut s, "measure.angle", ask);
    assert_eq!(done.value.get("distance"), None);
    let note = &done.notes[0].de;
    assert!(
        note.starts_with("Beide sind in dieser Ebene parallel."),
        "{note}"
    );
    // Its axis lies 50 beside and over the corner that start and end are. The place is on the skin, not at its top or side.
    let round = json!({"start": [0, 3000, 0], "end": [2160, 3000, 0], "diameter": 100});
    let round = made(&run(&mut s, "beam.round", round), "element");
    let (sin, cos) = 130f64.to_radians().sin_cos();
    let skin = json!([1000, 3050.0 + 50.0 * cos, 50.0 + 50.0 * sin]);
    let own = json!({"first": skin, "first_element": round});
    let own = run(&mut s, "measure.angle", own).value["first"].clone();
    assert_eq!(own["kind"], "axis", "{own}");
    close(&own["length"], 2160.0, "round");
    close(&own["slope"], 0.0, "round");
    close(&own["ends"][0][1], 3050.0, "round");
    close(&own["ends"][1][2], 50.0, "round");
    // 200 beside it there is nothing.
    let beside = json!({"first": [1000, 3300, 50], "first_element": round});
    match run_err(&mut s, "measure.angle", beside) {
        CommandError::BadParameter { name, .. } => assert_eq!(name, "first"),
        other => panic!("{other:?}"),
    }
}
