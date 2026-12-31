//! Bodies from other programs in the model.

use frato_geom::{Brep, SharedBrep};
use serde_json::{Value, json};

use super::*;
use crate::spans::{Line, through_part};

#[path = "../../../frato-geom/tests/bodies/mod.rs"]
mod made;

fn body(frame: Frame, section: Section, length: f64, brep: Brep) -> Element {
    let body = Body {
        section,
        length,
        brep: SharedBrep::new(brep).unwrap(),
        source: "by hand".into(),
        profile: None,
    };
    Element::body(frame, body).unwrap()
}

/// 200 x 100 x 20 in a frame, with one slanted side and a hole of 30 in diameter near one corner,
/// so that it is not its own mirror image.
fn wedge(frame: Frame) -> Element {
    let outline = [[0.0, 0.0], [200.0, 0.0], [150.0, 100.0], [0.0, 100.0]];
    let brep = made::prism(&outline, &[([60.0, 40.0], 15.0)], 20.0);
    let section = Section::Rect {
        width: 100.0,
        height: 20.0,
    };
    body(frame, section, 200.0, brep)
}

/// The same 120 by 200 timber gets its old top as its new side. Keep the cuts with a place in
/// space; a joint that names the old side or end must be reported or prevent the turn altogether.
#[test]
fn converting_and_turning_axes_account_for_every_joint() {
    let mut scene = Model::new();
    let timber = beam_element(120.0, 200.0, 1000.0);
    let id = scene.add_element(timber.clone()).unwrap();
    let host = scene
        .add_element(beam_element(100.0, 100.0, 500.0))
        .unwrap();
    let chamfer = Chamfer {
        edge: [Face::ZMax, Face::YMin],
        size: 12.0,
        angle: PI / 4.0,
        stops: [10.0, 30.0],
    };
    let mut cases = vec![
        JointParams::Recess(chamfer.recess(id, &timber).unwrap()),
        JointParams::PlaneCut(PlaneCut {
            element: id,
            point: v([95.0, 20.0, 5.0]),
            normal: v([1.0, 0.3, 0.4]),
            keep: DVec3::ZERO,
        }),
        JointParams::Notch(Notch {
            hosts: vec![host],
            guests: vec![id],
            clearance: 0.0,
        }),
        JointParams::Trim(Trim {
            guest: id,
            guest_end: End::End,
            host,
            host_face: Face::ZMin,
        }),
        JointParams::Head(Head {
            element: id,
            end: End::Start,
            side: Face::ZMin,
            shape: HeadShape::Round,
            length: 60.0,
            depth: 60.0,
            face: HeadFace::Square,
            inset: 0.0,
        }),
        JointParams::Hanger(crate::steel_tests::plain(id, host)),
        JointParams::Bracket(crate::steel_tests::bracket(id, host)),
    ];
    for joint in mixed().joints() {
        let first = joint.params.elements()[0];
        let mut params = joint
            .params
            .remapped(&|old| if old == first { id } else { host });
        if let JointParams::Tenon(p) = &mut params {
            p.shape = TenonShape::Round;
        }
        cases.push(params);
    }
    // A peg and a slotted bore are both carried by the first timber.
    for kind in [FastenerKind::Dowel, FastenerKind::Bore] {
        let mut parts = FastenerParts::new(kind, 14.0);
        let mut axes = Axes {
            start: v([350.0, 60.0, 200.0]),
            direction: DVec3::NEG_Z,
            reach: None,
            step: DVec3::ZERO,
            count: 1,
            row_step: DVec3::ZERO,
            rows: 1,
            slot: None,
        };
        if kind == FastenerKind::Bore {
            parts.slot = Some(Slot {
                length: 40.0,
                timbers: SlotIn::All,
            });
            axes.slot = Some(DVec3::Y);
        }
        cases.push(JointParams::Fastener(Box::new(Fastener {
            elements: vec![id],
            axes,
            parts,
            least: 1,
            limited: true,
        })));
    }
    let section = timber.section().unwrap();
    let solid = body(
        Frame::WORLD,
        section,
        1000.0,
        made::cuboid([1000.0, 120.0, 200.0]),
    );
    let turned = solid.with_axes(DVec3::X, DVec3::Z).unwrap().unwrap();
    for params in cases {
        let keep = matches!(
            params,
            JointParams::PlaneCut(_)
                | JointParams::Recess(_)
                | JointParams::Drilling(_)
                | JointParams::Notch(_)
                | JointParams::Fastener(_)
        );
        for turn in [false, true] {
            let mut model = scene.clone();
            if turn {
                model.replace_element(id, solid.clone()).unwrap();
            }
            let key = model.add_joint(params.clone()).unwrap();
            let original = model.joint(key).unwrap().clone();
            if turn {
                let result = model.turn_axes(id, turned.clone());
                if !keep {
                    assert!(result.is_err(), "{params:?}");
                    assert_eq!(model.element(id), Some(&solid));
                    assert_eq!(model.joint(key), Some(&original));
                    continue;
                }
                result.unwrap();
            } else {
                let gone = model
                    .convert_element(id, timber.as_panel().unwrap())
                    .unwrap();
                if !keep {
                    assert_eq!(gone, [original]);
                    assert!(model.joint(key).is_none());
                    continue;
                }
                assert!(gone.is_empty());
            }
            let frame = model.element(id).unwrap().frame;
            let now = &model.joint(key).unwrap().params;
            match (&params, now) {
                (JointParams::Fastener(old), JointParams::Fastener(new)) => {
                    assert_eq!(old.axes, new.world_axes(&model).unwrap());
                }
                (JointParams::PlaneCut(old), JointParams::PlaneCut(new)) => {
                    assert!(vclose(old.point, frame.point_to_world(new.point)));
                    assert!(vclose(old.normal, frame.vector_to_world(new.normal)));
                    assert!(vclose(old.keep, frame.point_to_world(new.keep)));
                }
                (JointParams::Recess(old), JointParams::Recess(new)) => {
                    assert_eq!(old.sides.len(), new.sides.len());
                    for (a, b) in old.sides.iter().zip(&new.sides) {
                        assert!(vclose(a.point, frame.point_to_world(b.point)));
                        assert!(vclose(a.away, frame.vector_to_world(b.away)));
                    }
                }
                (JointParams::Drilling(old), JointParams::Drilling(new)) => {
                    assert!(vclose(old.origin, new.origin));
                    assert!(vclose(old.direction, new.direction));
                }
                _ => assert_eq!(&params, now),
            }
        }
    }
}

#[test]
fn a_body_takes_cuts_like_the_beam_it_looks_like() {
    // Every joint there is, once between beams and once between bodies of the same size.
    let beams = mixed();
    let mut bodies = beams.clone();
    let mut count = 0;
    for (id, element) in beams.elements() {
        let Kind::Beam { section, length } = &element.kind else {
            continue;
        };
        let brep = made::cuboid([*length, section.width(), section.height()]);
        let body = body(element.frame, *section, *length, brep);
        bodies.replace_element(id, body).unwrap();
        count += 1;
    }
    let (mut cut, mut short) = (0, 0);
    for id in all_ids(&beams) {
        let (beam, body) = (beams.part(id).unwrap(), bodies.part(id).unwrap());
        let grows = beam.extension.0.max(beam.extension.1);
        if grows == 0.0 {
            assert_eq!(beam.issues, body.issues, "{id}");
            assert_eq!(beam.cuts.len(), body.cuts.len(), "{id}");
            for (a, b) in beam.cuts.iter().zip(&body.cuts) {
                assert!(cut_close(&a.cut, &b.cut), "{id}: {a:?} {b:?}");
            }
            cut += body.cuts.len();
        } else {
            // Its shape ends where it ends. The joints that need more are named, with how much. Others
            // may then find nothing to cut.
            assert_eq!(body.extension, (0.0, 0.0));
            let most = body.issues.iter().map(|issue| match issue.kind {
                IssueKind::CannotGrow { id: named, by } if named == id => by,
                _ => 0.0,
            });
            near(most.fold(0.0, f64::max), grows, 1e-9);
            short += 1;
        }
    }
    assert!(count > 10 && cut > 10 && short > 2, "{count} {cut} {short}");
}

#[test]
fn an_open_body_is_not_cut_and_only_an_exact_notch_follows_a_body() {
    let mut model = Model::new();
    let host = model
        .add_element(beam_element(200.0, 200.0, 2000.0))
        .unwrap();
    let section = Section::Rect {
        width: 100.0,
        height: 100.0,
    };
    // 100 x 100 x 400 across the host, with its lower half in it.
    let place = frame([500.0, -100.0, 150.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]);
    let whole = body(place, section, 400.0, made::cuboid([400.0, 100.0, 100.0]));
    let open = body(place, section, 400.0, made::open_box([400.0, 100.0, 100.0]));
    let guest = model.add_element(whole).unwrap();
    let notch = |clearance| {
        JointParams::Notch(Notch {
            hosts: vec![host],
            guests: vec![guest],
            clearance,
        })
    };
    let joint = model.add_joint(notch(0.0)).unwrap();
    // It lies from X 400 to 500 and from Z 150 upwards: 100 x 200 x 50 of the host go.
    let part = model.part(host).unwrap();
    assert_eq!(part.issues, vec![]);
    let gone = removed(&part, [300.0, 0.0, 100.0], [600.0, 200.0, 200.0], 10.0);
    near(gone, 1_000_000.0, 1e-9);
    assert!(!in_part(&part, v([450.0, 100.0, 160.0])));

    let issue = |model: &Model, id| {
        let issues = model.part(id).unwrap().issues;
        assert_eq!(issues.len(), 1, "{issues:?}");
        issues[0].kind.clone()
    };
    model.replace_joint(joint, notch(2.0)).unwrap();
    assert_eq!(issue(&model, host), IssueKind::NoClearance(guest));
    model.replace_joint(joint, notch(0.0)).unwrap();
    model.replace_element(guest, open).unwrap();
    assert_eq!(issue(&model, host), IssueKind::NoSolid(guest));
    model.remove_joint(joint).unwrap();
    let cut = JointParams::PlaneCut(PlaneCut {
        element: guest,
        point: DVec3::X * 200.0,
        normal: DVec3::X,
        keep: DVec3::ZERO,
    });
    model.add_joint(cut).unwrap();
    assert_eq!(issue(&model, guest), IssueKind::NoSolid(guest));
    assert!(model.part(guest).unwrap().cuts.is_empty());
}

#[test]
fn cuts_reach_what_stands_out_of_the_timber_a_body_is_listed_as() {
    let mut model = Model::new();
    let section = Section::Rect {
        width: 100.0,
        height: 50.0,
    };
    // Listed as 200 x 100 x 50, but 80 high.
    let shape = made::cuboid([200.0, 100.0, 80.0]);
    let id = model
        .add_element(body(Frame::WORLD, section, 200.0, shape))
        .unwrap();
    let cut = JointParams::PlaneCut(PlaneCut {
        element: id,
        point: DVec3::Z * 60.0,
        normal: DVec3::Z,
        keep: DVec3::ZERO,
    });
    model.add_joint(cut).unwrap();
    let part = model.part(id).unwrap();
    assert_eq!(part.issues, vec![]);
    assert!(in_part(&part, v([100.0, 50.0, 55.0])));
    assert!(!in_part(&part, v([100.0, 50.0, 65.0])));
}

#[test]
fn a_line_runs_through_the_wood_of_a_body_and_not_through_its_hole() {
    let element = wedge(Frame::WORLD);
    let mut model = Model::new();
    let id = model.add_element(element).unwrap();
    let part = model.part(id).unwrap();
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let cases = [
        // Down the hole, and down beside it.
        ([60.0, 40.0, -5.0], [0.0, 0.0, 1.0], vec![]),
        ([60.0, 60.0, -5.0], [0.0, 0.0, 1.0], vec![(5.0, 25.0)]),
        // Along X through the middle of the hole: 0 to 45 and 75 to the slope, which is at
        // X = 200 - 40 / 2 = 180 there.
        (
            [-50.0, 40.0, 10.0],
            [1.0, 0.0, 0.0],
            vec![(50.0, 95.0), (125.0, 230.0)],
        ),
        // Rising by 45 degrees beside the hole: in at X = 0, Z = 5, out at Z = 20, X = 15.
        (
            [-10.0, 90.0, -5.0],
            [half, 0.0, half],
            vec![(10.0 / half, 25.0 / half)],
        ),
        ([-50.0, 150.0, 10.0], [1.0, 0.0, 0.0], vec![]),
    ];
    for (origin, direction, expected) in cases {
        let line = Line {
            origin: v(origin),
            direction: v(direction),
        };
        let spans = through_part(&part.blank, &[], &line);
        assert_eq!(spans.len(), expected.len(), "{origin:?}: {spans:?}");
        for (span, (from, to)) in spans.iter().zip(expected) {
            let off = (span.from - from).abs().max((span.to - to).abs());
            assert!(off < 1e-9, "{origin:?}: {spans:?}");
        }
    }
}

#[test]
fn a_body_in_a_mirror_is_the_mirror_image() {
    let turned = frame([500.0, -300.0, 200.0], [1.0, 2.0, 0.5], [-2.0, 1.0, 0.0]);
    let planes = [
        (DVec3::new(700.0, 0.0, 0.0), DVec3::X),
        (DVec3::new(0.0, 0.0, -50.0), DVec3::Z),
        (DVec3::new(100.0, 300.0, -200.0), DVec3::new(1.0, 2.0, 3.0)),
    ];
    for (point, normal) in planes {
        let mut model = Model::new();
        let id = model.add_element(wedge(turned)).unwrap();
        let cut = JointParams::PlaneCut(PlaneCut {
            element: id,
            point: DVec3::new(30.0, 0.0, 0.0),
            normal: DVec3::new(3.0, 1.0, 0.0),
            keep: DVec3::new(100.0, 50.0, 10.0),
        });
        model.add_joint(cut).unwrap();
        let n = normal.normalize();
        let mirror = |p: DVec3| p - n * (2.0 * n.dot(p - point));
        let copies = model.mirror_elements(&[id], point, normal, true).unwrap();
        let (_, copy) = copies.elements[0];
        let (a, b) = (model.part(id).unwrap(), model.part(copy).unwrap());
        assert!(a.issues.is_empty() && b.issues.is_empty());
        let image = model.element(copy).unwrap().frame;
        let (mut inside, mut differ) = (0, 0);
        for i in 0..40_u32 {
            for j in 0..20_u32 {
                for k in 0..4_u32 {
                    let at = |axis, index: u32| f64::from(index) + jitter(i, j, k, axis);
                    let p = DVec3::new(at(0, i), at(1, j), at(2, k)) * v([5.5, 5.5, 5.5]);
                    let here = in_part(&a, p);
                    let there = image.point_to_local(mirror(turned.point_to_world(p)));
                    inside += usize::from(here);
                    differ += usize::from(here != in_part(&b, there));
                }
            }
        }
        assert!(inside > 1000, "{inside}");
        assert_eq!(differ, 0, "{normal}");
    }
}

#[test]
fn equal_bodies_share_one_shape_in_a_file_and_broken_ones_are_refused() {
    let mut model = Model::new();
    let moved = Frame::WORLD.moved(DVec3::Y * 500.0).unwrap();
    let section = Section::Round { diameter: 80.0 };
    let post = body(moved, section, 300.0, made::cuboid([300.0, 80.0, 80.0]));
    for element in [wedge(Frame::WORLD), wedge(moved), post] {
        model.add_element(element).unwrap();
    }
    let text = serde_json::to_string(&model).unwrap();
    let back: Model = serde_json::from_str(&text).unwrap();
    assert_eq!(back, model);
    assert_eq!(serde_json::to_string(&back).unwrap(), text);

    let good: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(good["shapes"].as_array().unwrap().len(), 2);
    assert_eq!(good["shapes"][0]["elements"], json!([1, 2]));
    let source = "/elements/0/1/kind/body/source";
    assert_eq!(good.pointer(source), Some(&json!("by hand")));
    let cases = [
        // A body without its shape.
        ("/shapes/0/elements", json!([1])),
        ("/shapes", json!([])),
        ("/shapes/0/brep/faces/0/loops/0/edges/0/0", json!(99)),
        ("/shapes/0/brep/vertices/0/0", json!(1e9)),
        ("/elements/0/1/kind/body/length", json!(0.0)),
        (source, json!("x".repeat(300))),
    ];
    for (place, value) in cases {
        let mut bad = good.clone();
        *bad.pointer_mut(place).unwrap() = value;
        assert!(serde_json::from_value::<Model>(bad).is_err(), "{place}");
    }
}
