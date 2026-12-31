//! Beams of steel. Their volumes are measured with the kernel, in the tests of the session.

use serde_json::{Value, json};

use super::*;
use crate::spans::{Line, through_part};

fn steel(name: &str, frame: Frame, length: f64) -> Element {
    let body = SteelProfile::read(name).unwrap().body(length).unwrap();
    Element::body(frame, body).unwrap()
}

/// How much steel a plumb line meets at `y` in the frame of the element, in the middle of its length.
fn steel_at(model: &Model, id: ElementId, y: f64) -> f64 {
    let element = model.element(id).unwrap();
    let line = Line {
        origin: DVec3::new(element.length() / 2.0, y, -50.0),
        direction: DVec3::Z,
    };
    let spans = through_part(&model.part(id).unwrap().blank, &[], &line);
    spans.iter().map(|span| span.to - span.from).sum()
}

#[test]
fn a_profile_is_read_as_people_write_it_and_refused_with_a_reason() {
    // Width and height of the box, from the tables or as typed.
    let known = [
        ("IPE 200", "IPE 200", (100.0, 200.0)),
        ("hea160", "HEA 160", (160.0, 152.0)),
        ("HE 160 A", "HEA 160", (160.0, 152.0)),
        ("HE 160 B", "HEB 160", (160.0, 160.0)),
        ("UPE200", "UPE 200", (80.0, 200.0)),
        ("L 65x100x8", "L 100x65x8", (65.0, 100.0)),
        ("L80×80×8", "L 80x8", (80.0, 80.0)),
        ("RRO 120x80x5", "RHS 120x80x5", (80.0, 120.0)),
        ("QRO 100 x 5", "SHS 100x5", (100.0, 100.0)),
        ("RO 114,3x5", "CHS 114.3x5", (114.3, 114.3)),
    ];
    for (typed, name, size) in known {
        let profile = SteelProfile::read(typed).unwrap();
        assert_eq!((profile.to_string().as_str(), profile.size()), (name, size));
    }
    let near = |names: [&str; 2]| NoProfile::Size(names.map(str::to_owned).to_vec());
    let refused = [
        ("", NoProfile::Unknown),
        ("Holz", NoProfile::Unknown),
        ("120x240", NoProfile::Unknown),
        ("IPE 210", near(["IPE 200", "IPE 220"])),
        ("IPE", NoProfile::Numbers),
        ("IPE 200x100", NoProfile::Numbers),
        ("L 80", NoProfile::Numbers),
        ("L 100xNaNx8", NoProfile::Numbers),
        ("RHS 100xNaNx5", NoProfile::Numbers),
        // The wall leaves no hollow, the leg is as thick as it is long, and what a hostile file may hold.
        ("RHS 100x50x25", NoProfile::Measures),
        ("L 100x8x8", NoProfile::Measures),
        ("CHS 1e300x5", NoProfile::Measures),
        ("CHS 100x0", NoProfile::Measures),
    ];
    for (typed, why) in refused {
        assert_eq!(SteelProfile::read(typed), Err(why), "{typed}");
    }
}

#[test]
fn a_channel_opens_to_the_right_and_its_mirror_image_to_the_left_also_after_it_got_longer() {
    // UPE 200: 80 wide, web 6, flanges 11. The width grows to the left, so the web is at the far side.
    let mut model = Model::new();
    let id = model
        .add_element(steel("UPE 200", Frame::WORLD, 1000.0))
        .unwrap();
    let copies = model.mirror_elements(&[id], DVec3::ZERO, DVec3::Y, true);
    let (_, copy) = copies.unwrap().elements[0];
    for length in [1000.0, 1500.0] {
        for id in [id, copy] {
            let mut element = model.element(id).unwrap().clone();
            element.set_length(length).unwrap();
            model.replace_element(id, element).unwrap();
        }
        assert_eq!(model.element(copy).unwrap().length(), length);
        for (id, web, open) in [(id, 77.0, 10.0), (copy, 3.0, 70.0)] {
            assert!((steel_at(&model, id, web) - 200.0).abs() < 1e-9);
            assert!((steel_at(&model, id, open) - 22.0).abs() < 1e-9);
        }
    }
}

#[test]
fn a_file_keeps_the_profile_and_one_of_a_newer_version_leaves_a_plain_body() {
    let mut model = Model::new();
    let id = model
        .add_element(steel("HEB 160", Frame::WORLD, 3000.0))
        .unwrap();
    let text = serde_json::to_string(&model).unwrap();
    assert_eq!(serde_json::from_str::<Model>(&text).unwrap(), model);

    let good: Value = serde_json::from_str(&text).unwrap();
    for unknown in [json!({"name": "XYZ 7"}), json!(7), json!({"other": []})] {
        let mut newer = good.clone();
        *newer
            .pointer_mut("/elements/0/1/kind/body/profile")
            .unwrap() = unknown;
        let read: Model = serde_json::from_value(newer).unwrap();
        let element = read.element(id).unwrap();
        assert!(!element.has_free_length());
        assert_eq!(
            element.own_bounds(),
            model.element(id).unwrap().own_bounds()
        );
    }
}
