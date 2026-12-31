//! Tests of the suggestions: every function in three orientations, the ends and faces it must
//! find, the cases it must refuse.

use std::f64::consts::PI;

use frato_command::{Language, Message};
use frato_geom::{DVec3, Frame, GeomError, Region};

use crate::suggest::{self, TenonOptions};
use crate::*;

const PITCH: f64 = PI / 6.0;

fn v(a: [f64; 3]) -> DVec3 {
    DVec3::new(a[0], a[1], a[2])
}

fn put(
    model: &mut Model,
    origin: [f64; 3],
    x: [f64; 3],
    y: [f64; 3],
    (width, height, length): (f64, f64, f64),
) -> ElementId {
    let frame = Frame::new(v(origin), v(x), v(y)).unwrap();
    let element = Element::beam(frame, Section::Rect { width, height }, length).unwrap();
    model.add_element(element).unwrap()
}

fn lap(ratio: f64) -> suggest::LapOptions {
    suggest::LapOptions {
        ratio,
        clearance: 0.0,
        side_clearance: None,
        back_cut: None,
    }
}

fn all_ids(model: &Model) -> Vec<ElementId> {
    model.elements().map(|(id, _)| id).collect()
}

/// The model as built, turned about Z and X and moved, and turned about Z only.
fn variants(model: &Model) -> Vec<Model> {
    let ids = all_ids(model);
    let mut turned = model.clone();
    turned
        .rotate_elements(&ids, DVec3::ZERO, DVec3::Z, 30.0_f64.to_radians())
        .unwrap();
    turned
        .rotate_elements(
            &ids,
            DVec3::new(100.0, 0.0, 0.0),
            DVec3::X,
            40.0_f64.to_radians(),
        )
        .unwrap();
    turned
        .move_elements(&ids, DVec3::new(12_345.0, -6_789.0, 4_321.0))
        .unwrap();
    vec![model.clone(), turned, level_variants(model).remove(2)]
}

/// Variants that keep world up: as built, turned about Z and moved, turned about Z by 200 degrees.
fn level_variants(model: &Model) -> Vec<Model> {
    let ids = all_ids(model);
    let mut a = model.clone();
    a.rotate_elements(
        &ids,
        DVec3::new(0.0, 7.0, 0.0),
        DVec3::Z,
        30.0_f64.to_radians(),
    )
    .unwrap();
    a.move_elements(&ids, DVec3::new(-3_000.0, 500.0, 25.0))
        .unwrap();
    let mut b = model.clone();
    b.rotate_elements(
        &ids,
        DVec3::new(5.0, 5.0, 0.0),
        DVec3::Z,
        200.0_f64.to_radians(),
    )
    .unwrap();
    vec![model.clone(), a, b]
}

// ---- trim and tenon ----

fn host_of(model: &mut Model) -> ElementId {
    put(
        model,
        [1000.0, -1000.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        (200.0, 120.0, 2000.0),
    )
}

/// A guest ending `length` along +X from the origin (its end near the face at x = 1000), or one
/// that starts at `x` and runs towards -X.
fn guest_at_end(model: &mut Model, length: f64, height: f64) -> ElementId {
    put(
        model,
        [0.0, -60.0, 100.0 - height / 2.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        (120.0, height, length),
    )
}

fn guest_at_start(model: &mut Model, start_x: f64) -> ElementId {
    put(
        model,
        [start_x, -60.0, 200.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        (120.0, 200.0, 1000.0),
    )
}

#[test]
fn trim_and_tenon_find_the_end_and_the_face() {
    // (guest builder, expected end): too short, exact, too long, deep inside, at the start.
    type Build = fn(&mut Model) -> ElementId;
    let cases: Vec<(&str, Build, End)> = vec![
        ("short", |m| guest_at_end(m, 980.0, 200.0), End::End),
        ("exact", |m| guest_at_end(m, 1000.0, 200.0), End::End),
        ("long", |m| guest_at_end(m, 1030.0, 200.0), End::End),
        ("inside", |m| guest_at_end(m, 1100.0, 200.0), End::End),
        ("start exact", |m| guest_at_start(m, 1000.0), End::Start),
        ("start short", |m| guest_at_start(m, 980.0), End::Start),
        ("start inside", |m| guest_at_start(m, 1070.0), End::Start),
    ];
    for (name, build, end) in cases {
        let mut model = Model::new();
        let host = host_of(&mut model);
        let guest = build(&mut model);
        for m in variants(&model) {
            let trim = Trim {
                guest,
                guest_end: end,
                host,
                host_face: Face::ZMin,
            };
            assert_eq!(
                suggest::trim(&m, guest, host),
                Ok(JointParams::Trim(trim)),
                "{name}"
            );
            let tenon = Tenon {
                guest,
                guest_end: end,
                host,
                host_face: Face::ZMin,
                thickness: 40.0,
                width: 140.0,
                length: 80.0,
                offset_y: 0.0,
                offset_z: 0.0,
                play: 0.0,
                direction: TenonDirection::Flat,
                shape: TenonShape::Square,
            };
            let found = suggest::tenon(&m, guest, host, TenonOptions::default());
            assert_eq!(found, Ok(JointParams::Tenon(tenon)), "{name}");
        }
    }
}

#[test]
fn tenon_width_defaults_to_seventy_percent_in_whole_tens() {
    let mut model = Model::new();
    let host = host_of(&mut model);
    let width_for = |height: f64| {
        let mut m = model.clone();
        let guest = guest_at_end(&mut m, 1000.0, height);
        match suggest::tenon(&m, guest, host, TenonOptions::default()) {
            Ok(JointParams::Tenon(t)) => t.width,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(width_for(200.0), 140.0);
    assert_eq!(width_for(100.0), 70.0);
    assert_eq!(width_for(205.0), 140.0);
    assert_eq!(width_for(80.0), 50.0);
    let guest = guest_at_end(&mut model, 1000.0, 120.0);
    let wide = TenonOptions {
        width: Some(500.0),
        ..TenonOptions::default()
    };
    match suggest::tenon(&model, guest, host, wide) {
        // Wider than the post: it stays as given, and what the post has room for is built.
        Ok(JointParams::Tenon(t)) => {
            assert_eq!((t.width, model.built_tenon(&t).width), (500.0, 120.0));
        }
        other => panic!("{other:?}"),
    }
    let thick = TenonOptions {
        thickness: 500.0,
        ..TenonOptions::default()
    };
    assert_eq!(
        suggest::tenon(&model, guest, host, thick),
        Err(IssueKind::TenonOutsideSection)
    );
}

#[test]
fn a_tenon_goes_along_a_timber_that_leans_to_both_of_its_sides() {
    // Only that way it goes there, so it is taken if nobody chose, and another one is refused.
    let mut model = Model::new();
    let host = host_of(&mut model);
    let guest = guest_at_end(&mut model, 1000.0, 200.0);
    let at = model.element(guest).unwrap().frame;
    let end = at.point_to_world(DVec3::new(1000.0, 50.0, 100.0));
    let mut tried = Vec::new();
    for about in [at.y(), at.z(), (at.y() - at.z()).normalize()] {
        let mut m = model.clone();
        m.rotate_elements(&[guest], end, about, 0.3).unwrap();
        let of = |direction| {
            let options = TenonOptions {
                direction,
                width: Some(60.0),
                length: Some(40.0),
                ..TenonOptions::default()
            };
            suggest::tenon(&m, guest, host, options).map(|params| match params {
                JointParams::Tenon(tenon) => tenon.direction,
                other => panic!("{other:?}"),
            })
        };
        tried.push((of(None), of(Some(TenonDirection::Flat))));
    }
    let (flat, axis) = (Ok(TenonDirection::Flat), Ok(TenonDirection::Axis));
    assert_eq!(
        tried,
        [
            (flat.clone(), flat.clone()),
            (flat.clone(), flat),
            (axis, Err(IssueKind::Askew))
        ]
    );
}

#[test]
fn trim_and_tenon_refusals() {
    let mut model = Model::new();
    let host = host_of(&mut model);
    let guest = guest_at_end(&mut model, 1000.0, 200.0);
    let beside = put(
        &mut model,
        [1100.0, 100.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        (50.0, 50.0, 800.0),
    );
    let round = model
        .add_element(
            Element::beam(Frame::WORLD, Section::Round { diameter: 100.0 }, 500.0).unwrap(),
        )
        .unwrap();
    let panel_outline = Region::rectangle(100.0, 100.0).unwrap();
    let panel = model
        .add_element(Element::panel(Frame::WORLD, panel_outline, 20.0).unwrap())
        .unwrap();
    for m in variants(&model) {
        assert_eq!(suggest::trim(&m, beside, host), Err(IssueKind::DoNotMeet));
        assert_eq!(
            suggest::trim(&m, guest, round),
            Err(IssueKind::UnsupportedSection)
        );
        assert_eq!(
            suggest::trim(&m, panel, host),
            Err(IssueKind::NotABeam(panel))
        );
        assert_eq!(
            suggest::trim(&m, ElementId(99), host),
            Err(IssueKind::MissingElement(ElementId(99)))
        );
        assert_eq!(
            suggest::trim(&m, guest, ElementId(98)),
            Err(IssueKind::MissingElement(ElementId(98)))
        );
        let tenon = suggest::tenon(&m, beside, host, TenonOptions::default());
        assert_eq!(tenon, Err(IssueKind::DoNotMeet));
    }
    let mut far = model.clone();
    far.move_elements(&[guest], DVec3::new(0.0, 5000.0, 0.0))
        .unwrap();
    assert_eq!(suggest::trim(&far, guest, host), Err(IssueKind::DoNotMeet));
    let mut gap = model.clone();
    gap.move_elements(&[guest], DVec3::new(-1500.0, 0.0, 0.0))
        .unwrap();
    let end = End::End;
    assert_eq!(
        suggest::trim(&gap, guest, host),
        Err(IssueKind::EndsBefore { end, gap: 1500.0 })
    );
}

// ---- birdsmouth ----

/// The purlin 160 x 160 along Y with its eaves-side wall at x = 0 and its top at z = 0, and the
/// rafter rising towards +X, as in the model tests.
fn roof(layout: usize) -> (Model, ElementId, ElementId, Face, Face) {
    let mut model = Model::new();
    let (s, c) = PITCH.sin_cos();
    let size = (160.0, 160.0, 2000.0);
    let rafter_size = (80.0, 180.0, 4000.0);
    match layout {
        // The purlin as built in the model tests.
        0 => {
            let purlin = put(
                &mut model,
                [160.0, -1000.0, -160.0],
                [0.0, 1.0, 0.0],
                [-1.0, 0.0, 0.0],
                size,
            );
            let rafter = put(
                &mut model,
                [-1500.0 * c, -40.0, -50.0 - 1500.0 * s],
                [c, 0.0, s],
                [0.0, 1.0, 0.0],
                rafter_size,
            );
            (model, rafter, purlin, Face::ZMax, Face::YMax)
        }
        // Mirrored: the rafter rises towards -X and the eaves side is +X.
        1 => {
            let purlin = put(
                &mut model,
                [-160.0, 1000.0, -160.0],
                [0.0, -1.0, 0.0],
                [1.0, 0.0, 0.0],
                size,
            );
            let rafter = put(
                &mut model,
                [1500.0 * c, 40.0, -50.0 - 1500.0 * s],
                [-c, 0.0, s],
                [0.0, -1.0, 0.0],
                rafter_size,
            );
            (model, rafter, purlin, Face::ZMax, Face::YMax)
        }
        // The purlin rolled a quarter turn about its axis: its faces are named differently.
        _ => {
            let purlin = put(
                &mut model,
                [0.0, -1000.0, -160.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
                size,
            );
            let rafter = put(
                &mut model,
                [-1500.0 * c, -40.0, -50.0 - 1500.0 * s],
                [c, 0.0, s],
                [0.0, 1.0, 0.0],
                rafter_size,
            );
            (model, rafter, purlin, Face::YMax, Face::ZMin)
        }
    }
}

#[test]
fn birdsmouth_finds_seat_and_heel() {
    for layout in 0..3 {
        let (model, rafter, purlin, seat, heel) = roof(layout);
        for m in level_variants(&model) {
            let expected = Birdsmouth {
                rafter,
                purlin,
                seat,
                heel,
                max_depth: None,
            };
            let found = suggest::birdsmouth(&m, rafter, purlin, None);
            assert_eq!(
                found,
                Ok(JointParams::Birdsmouth(expected)),
                "layout {layout}"
            );
            let limited = suggest::birdsmouth(&m, rafter, purlin, Some(60.0));
            assert_eq!(
                limited,
                Ok(JointParams::Birdsmouth(Birdsmouth {
                    max_depth: Some(60.0),
                    ..expected
                }))
            );
            match suggest::birdsmouth(&m, rafter, purlin, Some(40.0)) {
                Err(IssueKind::DepthLimitExceeded { depth, limit }) => {
                    assert!((depth - 50.0 * PITCH.cos()).abs() < 1e-6);
                    assert_eq!(limit, 40.0);
                }
                other => panic!("{other:?}"),
            }
        }
    }
}

#[test]
fn birdsmouth_of_a_hip_rafter_takes_the_side_of_the_purlin_and_not_its_far_end() {
    // The purlin of layout 0 reaches 1000 to either side of the crossing. In plan the rafter turns
    // towards its length: at 45 degrees side and end look downhill alike, at 60 the end does more
    // (0.87 against 0.5). The lowest line passes the outer edge 50 under the seat, as in layout 0.
    for degrees in [45.0_f64, 60.0] {
        let (mut model, _, purlin, seat, heel) = roof(0);
        let (s, c) = PITCH.sin_cos();
        let (across, along) = degrees.to_radians().sin_cos();
        let axis = DVec3::new(along * c, across * c, s);
        let side = DVec3::new(-across, along, 0.0);
        let origin = DVec3::new(0.0, 0.0, -50.0) - axis * 1500.0 - side * 40.0;
        let hip = put(
            &mut model,
            origin.to_array(),
            axis.to_array(),
            side.to_array(),
            (80.0, 180.0, 4000.0),
        );
        for m in level_variants(&model) {
            let expected = Birdsmouth {
                rafter: hip,
                purlin,
                seat,
                heel,
                max_depth: None,
            };
            assert_eq!(
                suggest::birdsmouth(&m, hip, purlin, None),
                Ok(JointParams::Birdsmouth(expected)),
                "{degrees} degrees"
            );
        }
    }
}

#[test]
fn birdsmouth_refusals() {
    let (mut model, rafter, purlin, _, _) = roof(0);
    let level = put(
        &mut model,
        [-500.0, -40.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        (80.0, 180.0, 1000.0),
    );
    let plumb = put(
        &mut model,
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
        (80.0, 180.0, 1000.0),
    );
    for m in level_variants(&model) {
        assert_eq!(
            suggest::birdsmouth(&m, level, purlin, None),
            Err(IssueKind::NoPitch)
        );
        assert_eq!(
            suggest::birdsmouth(&m, plumb, purlin, None),
            Err(IssueKind::NoPitch)
        );
        assert!(suggest::birdsmouth(&m, rafter, ElementId(99), None).is_err());
        let mut lifted = m.clone();
        lifted
            .move_elements(&[rafter], DVec3::new(0.0, 0.0, 500.0))
            .unwrap();
        assert!(suggest::birdsmouth(&lifted, rafter, purlin, None).is_err());
    }
}

// ---- ridge ----

fn rafters(flipped: bool) -> (Model, ElementId, ElementId) {
    let mut model = Model::new();
    let (s, c) = PITCH.sin_cos();
    let apex = DVec3::new(0.0, 0.0, 3000.0 * PITCH.tan());
    let (length, h) = (3600.0, 180.0);
    let o2 = apex - length * DVec3::new(-c, 0.0, s) - h * DVec3::new(s, 0.0, c) + 40.0 * DVec3::Y;
    let first = if flipped {
        // The same rafter, but starting at the apex.
        let o = apex - h * DVec3::new(-s, 0.0, c) + 40.0 * DVec3::Y;
        put(
            &mut model,
            o.to_array(),
            [-c, 0.0, -s],
            [0.0, -1.0, 0.0],
            (80.0, h, length),
        )
    } else {
        let o =
            apex - length * DVec3::new(c, 0.0, s) - h * DVec3::new(-s, 0.0, c) - 40.0 * DVec3::Y;
        put(
            &mut model,
            o.to_array(),
            [c, 0.0, s],
            [0.0, 1.0, 0.0],
            (80.0, h, length),
        )
    };
    let second = put(
        &mut model,
        o2.to_array(),
        [-c, 0.0, s],
        [0.0, -1.0, 0.0],
        (80.0, h, length),
    );
    (model, first, second)
}

#[test]
fn ridge_picks_the_ends_that_meet() {
    for (flipped, first_end) in [(false, End::End), (true, End::Start)] {
        let (model, first, second) = rafters(flipped);
        for m in variants(&model) {
            let expected = RidgeCut::Pair {
                first,
                first_end,
                second,
                second_end: End::End,
                gap: 0.0,
            };
            assert_eq!(
                suggest::ridge(&m, first, second, 0.0),
                Ok(JointParams::RidgeCut(expected))
            );
            // The order of naming does not change which ends are found.
            let swapped = RidgeCut::Pair {
                first: second,
                first_end: End::End,
                second: first,
                second_end: first_end,
                gap: 0.0,
            };
            assert_eq!(
                suggest::ridge(&m, second, first, 0.0),
                Ok(JointParams::RidgeCut(swapped))
            );
        }
    }
    let (mut model, first, second) = rafters(false);
    model
        .move_elements(&[second], DVec3::new(0.0, 3000.0, 0.0))
        .unwrap();
    assert!(suggest::ridge(&model, first, second, 0.0).is_err());
    assert_eq!(
        suggest::ridge(&model, first, first, 0.0),
        Err(IssueKind::Degenerate)
    );
    assert_eq!(
        suggest::ridge(&model, first, ElementId(77), 0.0),
        Err(IssueKind::MissingElement(ElementId(77)))
    );
}

// ---- half lap ----

fn crossing() -> (Model, ElementId, ElementId) {
    let mut model = Model::new();
    let a = put(
        &mut model,
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        (120.0, 200.0, 2000.0),
    );
    let b = put(
        &mut model,
        [1060.0, -1000.0, 0.0],
        [0.0, 1.0, 0.0],
        [-1.0, 0.0, 0.0],
        (120.0, 200.0, 2000.0),
    );
    (model, a, b)
}

#[test]
fn half_lap_checks_that_the_beams_cross() {
    let (model, a, b) = crossing();
    for m in variants(&model) {
        let expected = HalfLap {
            first: a,
            second: b,
            ratio: 0.5,
            clearance: 0.0,
            opposite: false,
            side_clearance: None,
            back_cut: None,
        };
        assert_eq!(
            suggest::half_lap(&m, a, b, lap(0.5)),
            Ok(JointParams::HalfLap(expected))
        );
        assert_eq!(
            suggest::half_lap(&m, a, b, lap(1.5)),
            Err(IssueKind::Degenerate)
        );
        assert_eq!(
            suggest::half_lap(&m, a, a, lap(0.5)),
            Err(IssueKind::Degenerate)
        );
        let mut apart = m.clone();
        let along = apart.element(b).unwrap().frame.y() * 3000.0;
        apart.move_elements(&[b], along).unwrap();
        assert_eq!(
            suggest::half_lap(&apart, a, b, lap(0.5)),
            Err(IssueKind::DoNotMeet)
        );
        let mut raised = m.clone();
        let up = raised.element(b).unwrap().frame.z() * 500.0;
        raised.move_elements(&[b], up).unwrap();
        assert_eq!(
            suggest::half_lap(&raised, a, b, lap(0.5)),
            Err(IssueKind::NoOverlap)
        );
    }
    let mut parallel = model.clone();
    let c = put(
        &mut parallel,
        [0.0, 300.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        (120.0, 200.0, 2000.0),
    );
    assert_eq!(
        suggest::half_lap(&parallel, a, c, lap(0.5)),
        Err(IssueKind::ParallelAxes)
    );
}

// ---- drilling and ends ----

#[test]
fn drilling_is_taken_as_given_and_checked() {
    let mut model = Model::new();
    let a = put(
        &mut model,
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        (120.0, 200.0, 1000.0),
    );
    let b = put(
        &mut model,
        [0.0, 0.0, 300.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        (120.0, 200.0, 1000.0),
    );
    for m in variants(&model) {
        let frame = m.element(a).unwrap().frame;
        let start = frame.point_to_world(DVec3::new(500.0, 60.0, 600.0));
        let down = frame.vector_to_world(DVec3::NEG_Z);
        let found = suggest::drilling(&m, &[a, b], start, down, 16.0, None);
        let expected = Drilling {
            elements: vec![a, b],
            origin: start,
            direction: down,
            diameter: 16.0,
            depth: None,
            anchor: None,
        };
        assert_eq!(found, Ok(JointParams::Drilling(expected)));
        let blind = suggest::drilling(&m, &[b], start, down, 16.0, Some(150.0));
        assert!(blind.is_ok());
        let off = frame.point_to_world(DVec3::new(500.0, 900.0, 600.0));
        assert_eq!(
            suggest::drilling(&m, &[a], off, down, 16.0, None),
            Err(IssueKind::BoreMisses(a))
        );
        assert_eq!(
            suggest::drilling(&m, &[], start, down, 16.0, None),
            Err(IssueKind::Degenerate)
        );
        assert_eq!(
            suggest::drilling(&m, &[a], start, down, 0.0, None),
            Err(IssueKind::Degenerate)
        );
        assert_eq!(
            suggest::drilling(&m, &[a, ElementId(55)], start, down, 16.0, None),
            Err(IssueKind::MissingElement(ElementId(55)))
        );
    }
}

#[test]
fn end_at_takes_the_nearer_end() {
    let mut model = Model::new();
    let a = put(
        &mut model,
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        (100.0, 100.0, 1000.0),
    );
    let outline = Region::rectangle(100.0, 100.0).unwrap();
    let panel = model
        .add_element(Element::panel(Frame::WORLD, outline, 20.0).unwrap())
        .unwrap();
    for m in variants(&model) {
        let frame = m.element(a).unwrap().frame;
        let at = |x: f64| frame.point_to_world(DVec3::new(x, 200.0, -50.0));
        assert_eq!(suggest::end_at(&m, a, at(100.0)), Ok(End::Start));
        assert_eq!(suggest::end_at(&m, a, at(900.0)), Ok(End::End));
        assert_eq!(suggest::end_at(&m, a, at(1500.0)), Ok(End::End));
        assert_eq!(suggest::end_at(&m, a, at(-300.0)), Ok(End::Start));
        assert_eq!(suggest::end_at(&m, a, at(500.0)), Ok(End::Start));
        assert_eq!(
            suggest::end_at(&m, panel, DVec3::ZERO),
            Err(IssueKind::NotABeam(panel))
        );
        assert_eq!(
            suggest::end_at(&m, ElementId(9), DVec3::ZERO),
            Err(IssueKind::MissingElement(ElementId(9)))
        );
    }
}

// ---- the truss from ids only ----

fn truss_elements() -> (Model, [ElementId; 4]) {
    let mut model = Model::new();
    let (s, c) = PITCH.sin_cos();
    let h = 180.0;
    let apex = DVec3::new(0.0, 0.0, 150.0 + 3000.0 * PITCH.tan() + h / c);
    let length = 4000.0;
    let tie = put(
        &mut model,
        [-3000.0, -60.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        (120.0, 200.0, 6000.0),
    );
    let o1 = apex - length * DVec3::new(c, 0.0, s) - h * DVec3::new(-s, 0.0, c) - 40.0 * DVec3::Y;
    let o2 = apex - length * DVec3::new(-c, 0.0, s) - h * DVec3::new(s, 0.0, c) + 40.0 * DVec3::Y;
    let left = put(
        &mut model,
        o1.to_array(),
        [c, 0.0, s],
        [0.0, 1.0, 0.0],
        (80.0, h, length),
    );
    let right = put(
        &mut model,
        o2.to_array(),
        [-c, 0.0, s],
        [0.0, -1.0, 0.0],
        (80.0, h, length),
    );
    let post = put(
        &mut model,
        [-50.0, -50.0, 200.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
        (100.0, 100.0, 1500.0),
    );
    (model, [tie, left, right, post])
}

#[test]
fn a_gable_truss_from_element_ids_only() {
    let (base, [tie, left, right, post]) = truss_elements();
    for mut model in level_variants(&base) {
        let birds = |rafter| suggest::birdsmouth(&model, rafter, tie, Some(60.0)).unwrap();
        let (jl, jr) = (birds(left), birds(right));
        match (&jl, &jr) {
            (JointParams::Birdsmouth(l), JointParams::Birdsmouth(r)) => {
                assert_eq!((l.seat, l.heel), (Face::ZMax, Face::XMin));
                assert_eq!((r.seat, r.heel), (Face::ZMax, Face::XMax));
            }
            other => panic!("{other:?}"),
        }
        let ridge = suggest::ridge(&model, left, right, 0.0).unwrap();
        let options = TenonOptions {
            width: Some(60.0),
            length: Some(60.0),
            play: 1.0,
            ..TenonOptions::default()
        };
        let tenon = suggest::tenon(&model, post, tie, options).unwrap();
        match &tenon {
            JointParams::Tenon(t) => {
                assert_eq!((t.guest_end, t.host_face), (End::Start, Face::ZMax))
            }
            other => panic!("{other:?}"),
        }
        let mut joints = Vec::new();
        for params in [jl, jr, ridge, tenon] {
            joints.push(model.add_joint(params).unwrap());
        }
        // The peg goes through the tie and the post's tenon.
        let frame = model.element(tie).unwrap().frame;
        let start = frame.point_to_world(DVec3::new(3000.0, -40.0, 170.0));
        let along = frame.vector_to_world(DVec3::Y);
        let peg = suggest::drilling(&model, &[tie, post], start, along, 20.0, None).unwrap();
        joints.push(model.add_joint(peg).unwrap());
        assert!(model.issues().is_empty(), "{:?}", model.issues());
        for joint in joints {
            let cuts: usize = model
                .joint(joint)
                .unwrap()
                .params
                .elements()
                .iter()
                .map(|e| {
                    model
                        .part(*e)
                        .unwrap()
                        .cuts
                        .iter()
                        .filter(|c| c.joint == joint)
                        .count()
                })
                .sum();
            assert!(cuts > 0, "{joint} gives no cut");
        }
    }
}

// ---- texts ----

#[test]
fn every_issue_and_error_has_a_german_text() {
    let id = ElementId(3);
    let issues = vec![
        IssueKind::MissingElement(id),
        IssueKind::NotABeam(id),
        IssueKind::UnsupportedSection,
        IssueKind::DoNotMeet,
        IssueKind::EndsBefore {
            end: End::End,
            gap: 1250.0,
        },
        IssueKind::GoesPast {
            end: End::Start,
            by: 1345.0,
        },
        IssueKind::ParallelAxes,
        IssueKind::AngleTooSteep,
        IssueKind::DovetailTooWide {
            width: 50.0,
            length: 30.0,
        },
        IssueKind::EntryClosed,
        IssueKind::FarFromEnd,
        IssueKind::CutsAwayPart,
        IssueKind::TenonOutsideSection,
        IssueKind::TenonNarrower {
            width: 60.0,
            wanted: 90.0,
        },
        IssueKind::PlateLeavesSlot {
            id,
            missing: 1,
            of: 2,
        },
        IssueKind::NoOverlap,
        IssueKind::NoContact,
        IssueKind::BoreMisses(id),
        IssueKind::DepthLimitExceeded {
            depth: 43.3,
            limit: 40.0,
        },
        IssueKind::Degenerate,
        IssueKind::NoPitch,
        IssueKind::PlaneMissesPart,
        IssueKind::RecessMissesPart,
        IssueKind::RecessCutsThrough,
        IssueKind::Askew,
        IssueKind::StepAngle { degrees: 85.0 },
        IssueKind::TooDeep {
            depth: 90.0,
            limit: 80.0,
        },
        IssueKind::NoBearingWood,
        IssueKind::NotInLine,
    ];
    for issue in &issues {
        let message = Message::from(issue);
        assert_eq!(message.get(Language::English), issue.to_string());
        assert!(message.get(Language::German).ends_with('.'), "{issue:?}");
        assert_ne!(
            message.get(Language::German),
            message.get(Language::English)
        );
    }
    let depth = Message::from(&IssueKind::DepthLimitExceeded {
        depth: 43.3,
        limit: 40.0,
    });
    assert_eq!(
        depth.get(Language::German),
        "Die Kerve ist 43,3 mm tief, erlaubt sind 40,0 mm."
    );
    let errors = vec![
        ModelError::UnknownElement(id),
        ModelError::UnknownJoint(JointId(2)),
        ModelError::Geometry(GeomError::NotFinite("x")),
        ModelError::Geometry(GeomError::NotPositive("x")),
        ModelError::Geometry(GeomError::DegenerateFrame),
        ModelError::Geometry(GeomError::DegenerateProfile),
        ModelError::Geometry(GeomError::SelfIntersecting),
        ModelError::Geometry(GeomError::TooIntricate),
        ModelError::Geometry(GeomError::MisplacedHole),
        ModelError::OutOfRange("tenon width"),
        ModelError::Limits {
            name: "length",
            value: 0.0,
            low: 0.0,
            high: 1.0e7,
            low_open: true,
        },
        ModelError::Invalid("nothing is selected"),
        ModelError::TooManyNew { made: 9, most: 8 },
        ModelError::IdsExhausted,
        ModelError::Inconsistent("element ids"),
    ];
    for error in &errors {
        let message = Message::from(error);
        assert_eq!(message.get(Language::English), error.to_string());
        assert!(message.get(Language::German).ends_with('.'), "{error:?}");
        assert_ne!(
            message.get(Language::German),
            message.get(Language::English)
        );
    }
    // A refused limit names what was given and what is allowed, in the unit of the thing.
    for (error, german) in [
        (
            ModelError::Limits {
                name: "length",
                value: 99_999_999.0,
                low: 0.0,
                high: 1.0e7,
                low_open: true,
            },
            "Die Länge ist 99999999 mm; erlaubt ist mehr als 0 bis 10000000 mm.",
        ),
        (
            ModelError::Limits {
                name: "mitre",
                value: 90.0_f64.to_radians(),
                low: -80.0_f64.to_radians(),
                high: 80.0_f64.to_radians(),
                low_open: false,
            },
            "Der Gehrungswinkel ist 90 Grad; erlaubt ist von -80 bis 80 Grad.",
        ),
    ] {
        assert_eq!(Message::from(&error).get(Language::German), german);
    }
}
