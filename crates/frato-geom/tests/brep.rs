//! Bodies in files, and the same body somewhere else.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod bodies;

use bodies::{cuboid, open_box, prism};
use frato_geom::{DVec3, Frame, Plane, SharedBrep};
use serde_json::{Value, json};

/// 200 x 100 x 20 with a hole of 30 in diameter, 60 and 40 from its corner.
fn plate() -> frato_geom::Brep {
    let outline = [[0.0, 0.0], [200.0, 0.0], [200.0, 100.0], [0.0, 100.0]];
    prism(&outline, &[([60.0, 40.0], 15.0)], 20.0)
}

#[test]
fn a_body_survives_the_file_and_nothing_broken_gets_in() {
    let body = SharedBrep::new(plate()).unwrap();
    let text = serde_json::to_string(&body).unwrap();
    let back: SharedBrep = serde_json::from_str(&text).unwrap();
    assert_eq!(*back, *body);
    assert_eq!(back.digest(), body.digest());

    let good: Value = serde_json::from_str(&text).unwrap();
    let hole = "/faces/4/surface/cylinder/radius";
    assert_eq!(good.pointer(hole), Some(&json!(15.0)));
    let cases = [
        ("/tolerance", json!(0.0)),
        ("/tolerance", json!(5.0)),
        ("/vertices/3", json!([1.0, null, 0.0])),
        ("/edges/0/vertices", json!([0, 10])),
        ("/edges/0/range", json!([200.0, 0.0])),
        ("/edges/0/curve/line/direction", json!([0.0, 0.0, 0.0])),
        (hole, json!(-15.0)),
        ("/faces/0/loops/0/edges/0", json!([14, true])),
        ("/pieces/0/shells/0/0", json!(7)),
        // The first face twice.
        ("/pieces/0/shells/0/1", json!(0)),
        ("/wires", json!([14])),
    ];
    for (place, value) in cases {
        let mut bad = good.clone();
        match bad.pointer_mut(place) {
            Some(found) => *found = value.clone(),
            None => bad[&place[1..]] = value.clone(),
        }
        let read = serde_json::from_value::<SharedBrep>(bad);
        assert!(read.is_err(), "{place} {value}");
    }
}

#[test]
fn a_body_is_known_again_and_its_mirror_image_is_another() {
    let body = plate();
    // As from another place in the model and back, with the rounding of both ways.
    let frame = Frame::new(
        DVec3::new(12_345.678, -987.6, 2_500.0),
        DVec3::new(1.0, 2.0, 0.5),
        DVec3::new(-2.0, 1.0, 0.0),
    )
    .unwrap();
    let there = body.seen_from(&frame).unwrap();
    let back = Frame::WORLD.relative(&Frame::WORLD).unwrap();
    let back = frame.relative(&back).unwrap();
    let again = there.seen_from(&back).unwrap();
    assert!(!there.is_like(&body, 1.0));
    assert!(again.is_like(&body, 1e-6) && !again.is_like(&cuboid([200.0, 100.0, 20.0]), 1e6));

    // Mirrored at X = 100, the middle: the box is the same, the hole is at 140 and not at 60.
    let plane = Plane::new(DVec3::X * 100.0, DVec3::X).unwrap();
    let mirrored = body.mirrored(&plane).unwrap();
    let bounds = mirrored.bounds().unwrap();
    assert!(bounds.min.length() < 1e-9);
    assert!(bounds.max.distance(DVec3::new(200.0, 100.0, 20.0)) < 1e-9);
    let middle = DVec3::new(100.0, 50.0, 10.0);
    for face in &mirrored.faces {
        match &face.surface {
            frato_geom::brep::Surface::Plane(frame) => {
                let outwards = frame.z().dot(frame.origin() - middle) > 0.0;
                assert_eq!(face.forward, outwards);
            }
            frato_geom::brep::Surface::Cylinder { frame, .. } => {
                assert!((frame.origin().x - 140.0).abs() < 1e-9 && !face.forward);
            }
            other => panic!("{other:?}"),
        }
    }
    assert!(!mirrored.is_like(&body, 1e-3));
    assert!(mirrored.mirrored(&plane).unwrap().is_like(&body, 1e-9));

    assert!(SharedBrep::new(body).unwrap().is_closed());
    let open = SharedBrep::new(open_box([1.0; 3])).unwrap();
    assert!(!open.is_closed());
}
