//! Tests with values derived by hand. There is no kernel here, so a small evaluator decides by
//! sampling: a point belongs to a part if it is in the blank and in no cut.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;

use frato_geom::brep::Surface;
use frato_geom::{Cut, DVec2, DVec3, Frame, Region, Shape};

use crate::suggest::{self, BridleOptions, DovetailOptions, SpliceOptions, StepOptions};
use crate::*;

mod bodies;
mod braces;
mod changes;
mod crossings;
mod finished;
mod joints;
mod screw_rows;
mod steel;
mod stretch;
mod suggested;

const PITCH: f64 = PI / 6.0;

fn v(a: [f64; 3]) -> DVec3 {
    DVec3::new(a[0], a[1], a[2])
}

fn frame(origin: [f64; 3], x: [f64; 3], y: [f64; 3]) -> Frame {
    Frame::new(v(origin), v(x), v(y)).unwrap()
}

struct Spec {
    origin: [f64; 3],
    x: [f64; 3],
    y: [f64; 3],
    width: f64,
    height: f64,
    length: f64,
}

fn spec(origin: [f64; 3], x: [f64; 3], y: [f64; 3], width: f64, height: f64, length: f64) -> Spec {
    Spec {
        origin,
        x,
        y,
        width,
        height,
        length,
    }
}

fn add(model: &mut Model, s: Spec) -> ElementId {
    let section = Section::Rect {
        width: s.width,
        height: s.height,
    };
    let element = Element::beam(frame(s.origin, s.x, s.y), section, s.length).unwrap();
    model.add_element(element).unwrap()
}

fn beam_element(width: f64, height: f64, length: f64) -> Element {
    let section = Section::Rect { width, height };
    Element::beam(Frame::WORLD, section, length).unwrap()
}

// ---- the evaluator ----

fn in_region(region: &Region, p: DVec2) -> bool {
    let loops = std::iter::once(region.outer()).chain(region.holes().iter().map(|h| h.as_slice()));
    let mut inside = false;
    for corners in loops {
        for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
                inside = !inside;
            }
        }
    }
    inside
}

fn in_shape(shape: &Shape, point: DVec3) -> bool {
    let q = shape.frame().point_to_local(point);
    match shape {
        Shape::Block { size, .. } => {
            q.x >= 0.0
                && q.y >= 0.0
                && q.z >= 0.0
                && q.x <= size.x
                && q.y <= size.y
                && q.z <= size.z
        }
        Shape::Prism { region, height, .. } => {
            q.z >= 0.0 && q.z <= *height && in_region(region, DVec2::new(q.x, q.y))
        }
        Shape::Cylinder { radius, height, .. } => {
            q.z >= 0.0 && q.z <= *height && q.x * q.x + q.y * q.y <= radius * radius
        }
        // Right for bodies whose faces, thought endless, only cut away what is outside.
        Shape::Body { brep, .. } => brep.faces.iter().all(|face| match &face.surface {
            Surface::Plane(on) => {
                let height = on.point_to_local(q).z;
                if face.forward {
                    height <= 0.0
                } else {
                    height >= 0.0
                }
            }
            Surface::Cylinder { frame, radius } => {
                let p = frame.point_to_local(q);
                (p.x * p.x + p.y * p.y <= radius * radius) == face.forward
            }
            other => panic!("{other:?}"),
        }),
    }
}

fn in_cut(cut: &Cut, p: DVec3) -> bool {
    match cut {
        Cut::Remove(shape) => in_shape(shape, p),
        Cut::Trim(plane) => plane.signed_distance(p) > 0.0,
    }
}

fn in_part(part: &Part, p: DVec3) -> bool {
    in_shape(&part.blank, p) && !part.cuts.iter().any(|c| in_cut(&c.cut, p))
}

/// A repeatable pseudo-random number in [0, 1) for a cell and an axis.
fn jitter(i: u32, j: u32, k: u32, axis: u64) -> f64 {
    let mut h = (u64::from(i) << 40) ^ (u64::from(j) << 20) ^ u64::from(k) ^ (axis << 60);
    h = h
        .wrapping_add(0x9E37_79B9_7F4A_7C15)
        .wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 31;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 29;
    (h >> 11) as f64 / (1_u64 << 53) as f64
}

/// Volume of the grid cells in the box where `pred` holds, each cell judged at a random point
/// inside it. Cells that lie on one side of every face are judged exactly.
fn sample(lo: [f64; 3], hi: [f64; 3], step: f64, pred: impl Fn(DVec3) -> bool) -> f64 {
    let (lo, hi) = (v(lo), v(hi));
    let n = ((hi - lo) / step).round();
    let mut count = 0_u64;
    for i in 0..n.x as u32 {
        for j in 0..n.y as u32 {
            for k in 0..n.z as u32 {
                let at = |axis, index: u32| f64::from(index) + jitter(i, j, k, axis);
                let p = lo + DVec3::new(at(0, i), at(1, j), at(2, k)) * step;
                if pred(p) {
                    count += 1;
                }
            }
        }
    }
    count as f64 * step * step * step
}

/// What the cuts take out of the blank inside the box.
fn removed(part: &Part, lo: [f64; 3], hi: [f64; 3], step: f64) -> f64 {
    sample(lo, hi, step, |p| {
        in_shape(&part.blank, p) && part.cuts.iter().any(|c| in_cut(&c.cut, p))
    })
}

fn near(actual: f64, expected: f64, relative: f64) {
    assert!(
        (actual - expected).abs() <= expected.abs() * relative,
        "{actual} is not within {relative} of {expected}"
    );
}

fn joint_cuts(part: &Part, joint: JointId) -> usize {
    part.cuts.iter().filter(|c| c.joint == joint).count()
}

// ---- comparing cuts ----

fn vclose(a: DVec3, b: DVec3) -> bool {
    (a - b).abs().max_element() < 1e-9
}

fn fclose(a: &Frame, b: &Frame) -> bool {
    vclose(a.origin(), b.origin()) && vclose(a.x(), b.x()) && vclose(a.y(), b.y())
}

fn shape_close(a: &Shape, b: &Shape) -> bool {
    match (a, b) {
        (
            Shape::Block {
                frame: fa,
                size: sa,
            },
            Shape::Block {
                frame: fb,
                size: sb,
            },
        ) => fclose(fa, fb) && vclose(*sa, *sb),
        (
            Shape::Prism {
                frame: fa,
                region: ra,
                height: ha,
            },
            Shape::Prism {
                frame: fb,
                region: rb,
                height: hb,
            },
        ) => {
            fclose(fa, fb)
                && (ha - hb).abs() < 1e-9
                && ra.outer().len() == rb.outer().len()
                && ra
                    .outer()
                    .iter()
                    .zip(rb.outer())
                    .all(|(p, q)| (*p - *q).abs().max_element() < 1e-9)
        }
        (
            Shape::Cylinder {
                frame: fa,
                radius: ra,
                height: ha,
            },
            Shape::Cylinder {
                frame: fb,
                radius: rb,
                height: hb,
            },
        ) => fclose(fa, fb) && (ra - rb).abs() < 1e-9 && (ha - hb).abs() < 1e-9,
        (
            Shape::Body {
                frame: fa,
                brep: ba,
            },
            Shape::Body {
                frame: fb,
                brep: bb,
            },
        ) => fclose(fa, fb) && ba.is_like(bb, 1e-9),
        _ => false,
    }
}

fn cut_close(a: &Cut, b: &Cut) -> bool {
    match (a, b) {
        (Cut::Remove(x), Cut::Remove(y)) => shape_close(x, y),
        (Cut::Trim(x), Cut::Trim(y)) => {
            vclose(x.origin(), y.origin()) && vclose(x.normal(), y.normal())
        }
        _ => false,
    }
}

fn parts_close(a: &Part, b: &Part) -> bool {
    a.cuts.len() == b.cuts.len()
        && a.cuts
            .iter()
            .zip(&b.cuts)
            .all(|(x, y)| x.joint == y.joint && cut_close(&x.cut, &y.cut))
        && shape_close(&a.blank, &b.blank)
        && (a.extension.0 - b.extension.0).abs() < 1e-9
        && (a.extension.1 - b.extension.1).abs() < 1e-9
        && a.issues == b.issues
}

// ---- scenes ----

struct TenonScene {
    model: Model,
    host: ElementId,
    guest: ElementId,
    joint: JointId,
}

/// Host 200 wide, 120 high, along world Y with its face ZMin at world x = 1000; guest 120 x 200
/// along world X ending at that face.
fn tenon_scene(play: f64) -> TenonScene {
    let mut model = Model::new();
    let host = add(
        &mut model,
        spec(
            [1000.0, -1000.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            200.0,
            120.0,
            2000.0,
        ),
    );
    let guest = add(
        &mut model,
        spec(
            [0.0, -60.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            120.0,
            200.0,
            1000.0,
        ),
    );
    let joint = model
        .add_joint(JointParams::Tenon(Tenon {
            guest,
            guest_end: End::End,
            host,
            host_face: Face::ZMin,
            thickness: 40.0,
            width: 140.0,
            length: 80.0,
            offset_y: 0.0,
            offset_z: 0.0,
            play,
            direction: TenonDirection::Axis,
            shape: TenonShape::Square,
        }))
        .unwrap();
    TenonScene {
        model,
        host,
        guest,
        joint,
    }
}

fn lap_scene(ratio: f64) -> (Model, ElementId, ElementId, JointId) {
    let mut model = Model::new();
    let a = add(
        &mut model,
        spec(
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            120.0,
            200.0,
            2000.0,
        ),
    );
    let b = add(
        &mut model,
        spec(
            [1060.0, -1000.0, 0.0],
            [0.0, 1.0, 0.0],
            [-1.0, 0.0, 0.0],
            120.0,
            200.0,
            2000.0,
        ),
    );
    let joint = model
        .add_joint(JointParams::HalfLap(HalfLap {
            first: a,
            second: b,
            ratio,
            clearance: 0.0,
            opposite: false,
            side_clearance: None,
            back_cut: None,
        }))
        .unwrap();
    (model, a, b, joint)
}

struct Roof {
    model: Model,
    rafter: ElementId,
    purlin: ElementId,
}

/// Purlin 160 x 160 along Y with its top at world z = 0 and its eave-side face at x = 0; rafter
/// 80 x 180 rising at 30 degrees whose underside crosses x = 0 at z = -50.
fn birdsmouth_scene(max_depth: Option<f64>) -> (Roof, JointId) {
    rafter_on_purlin(PITCH, 50.0, 160.0, max_depth)
}

/// The same with a pitch, a plumb depth at the heel and a width of the purlin.
fn rafter_on_purlin(pitch: f64, heel: f64, width: f64, max_depth: Option<f64>) -> (Roof, JointId) {
    let mut model = Model::new();
    let purlin = add(
        &mut model,
        spec(
            [width, -1000.0, -160.0],
            [0.0, 1.0, 0.0],
            [-1.0, 0.0, 0.0],
            width,
            160.0,
            2000.0,
        ),
    );
    let (s, c) = pitch.sin_cos();
    let rafter = add(
        &mut model,
        spec(
            [-1500.0 * c, -40.0, -heel - 1500.0 * s],
            [c, 0.0, s],
            [0.0, 1.0, 0.0],
            80.0,
            180.0,
            4000.0,
        ),
    );
    let joint = model
        .add_joint(JointParams::Birdsmouth(Birdsmouth {
            rafter,
            purlin,
            seat: Face::ZMax,
            heel: Face::YMax,
            max_depth,
        }))
        .unwrap();
    (
        Roof {
            model,
            rafter,
            purlin,
        },
        joint,
    )
}

/// Two rafters 80 x 180 whose upper edges meet at (0, 0, 1732.05); each ends there.
fn ridge_scene() -> (Model, ElementId, ElementId, JointId) {
    let mut model = Model::new();
    let (s, c) = PITCH.sin_cos();
    let apex = DVec3::new(0.0, 0.0, 3000.0 * PITCH.tan());
    let length = 3600.0;
    let h = 180.0;
    // Rafter 1: x = (c, 0, s), y = +Y, z = (-s, 0, c). Rafter 2 is its mirror image.
    let o1 = apex - length * DVec3::new(c, 0.0, s) - h * DVec3::new(-s, 0.0, c) - 40.0 * DVec3::Y;
    let o2 = apex - length * DVec3::new(-c, 0.0, s) - h * DVec3::new(s, 0.0, c) + 40.0 * DVec3::Y;
    let first = add(
        &mut model,
        spec(o1.to_array(), [c, 0.0, s], [0.0, 1.0, 0.0], 80.0, h, length),
    );
    let second = add(
        &mut model,
        spec(
            o2.to_array(),
            [-c, 0.0, s],
            [0.0, -1.0, 0.0],
            80.0,
            h,
            length,
        ),
    );
    let joint = model
        .add_joint(JointParams::RidgeCut(RidgeCut::Pair {
            first,
            first_end: End::End,
            second,
            second_end: End::End,
            gap: 0.0,
        }))
        .unwrap();
    (model, first, second, joint)
}

fn drilling_scene() -> (Model, ElementId, ElementId, JointId) {
    let mut model = Model::new();
    let a = add(
        &mut model,
        spec(
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            120.0,
            200.0,
            1000.0,
        ),
    );
    let b = add(
        &mut model,
        spec(
            [0.0, 0.0, 300.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            120.0,
            200.0,
            1000.0,
        ),
    );
    let joint = model
        .add_joint(JointParams::Drilling(Drilling {
            elements: vec![a, b],
            origin: DVec3::new(500.0, 60.0, 600.0),
            direction: DVec3::new(0.0, 0.0, -2.0),
            diameter: 20.0,
            depth: None,
            anchor: None,
        }))
        .unwrap();
    (model, a, b, joint)
}

/// A gable truss: tie, two rafters, king post. Span 6000 between the outer tie ends, pitch 30
/// degrees, rafters sitting in birdsmouths on the tie ends with a plumb heel of 50 mm.
fn truss() -> (Model, Vec<ElementId>) {
    let mut model = Model::new();
    let (s, c) = PITCH.sin_cos();
    let h = 180.0;
    let apex = DVec3::new(0.0, 0.0, 150.0 + 3000.0 * PITCH.tan() + h / c);
    let length = 4000.0;
    let tie = add(
        &mut model,
        spec(
            [-3000.0, -60.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            120.0,
            200.0,
            6000.0,
        ),
    );
    let o1 = apex - length * DVec3::new(c, 0.0, s) - h * DVec3::new(-s, 0.0, c) - 40.0 * DVec3::Y;
    let o2 = apex - length * DVec3::new(-c, 0.0, s) - h * DVec3::new(s, 0.0, c) + 40.0 * DVec3::Y;
    let left = add(
        &mut model,
        spec(o1.to_array(), [c, 0.0, s], [0.0, 1.0, 0.0], 80.0, h, length),
    );
    let right = add(
        &mut model,
        spec(
            o2.to_array(),
            [-c, 0.0, s],
            [0.0, -1.0, 0.0],
            80.0,
            h,
            length,
        ),
    );
    let post = add(
        &mut model,
        spec(
            [-50.0, -50.0, 200.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0],
            100.0,
            100.0,
            1500.0,
        ),
    );
    let joints = [
        JointParams::Birdsmouth(Birdsmouth {
            rafter: left,
            purlin: tie,
            seat: Face::ZMax,
            heel: Face::XMin,
            max_depth: Some(60.0),
        }),
        JointParams::Birdsmouth(Birdsmouth {
            rafter: right,
            purlin: tie,
            seat: Face::ZMax,
            heel: Face::XMax,
            max_depth: Some(60.0),
        }),
        JointParams::RidgeCut(RidgeCut::Pair {
            first: left,
            first_end: End::End,
            second: right,
            second_end: End::End,
            gap: 0.0,
        }),
        JointParams::Tenon(Tenon {
            guest: post,
            guest_end: End::Start,
            host: tie,
            host_face: Face::ZMax,
            thickness: 40.0,
            width: 60.0,
            length: 60.0,
            offset_y: 0.0,
            offset_z: 0.0,
            play: 1.0,
            direction: TenonDirection::Axis,
            shape: TenonShape::Square,
        }),
        JointParams::Drilling(Drilling {
            elements: vec![tie, post],
            origin: DVec3::new(0.0, -100.0, 170.0),
            direction: DVec3::Y,
            diameter: 20.0,
            depth: None,
            anchor: None,
        }),
    ];
    for params in joints {
        model.add_joint(params).unwrap();
    }
    (model, vec![tie, left, right, post])
}

/// Adds the elements and joints of `scene` to `model` through the public operations.
fn import(model: &mut Model, scene: &Model) {
    let mut map = BTreeMap::new();
    for (id, element) in scene.elements() {
        map.insert(id, model.add_element(element.clone()).unwrap());
    }
    for joint in scene.joints() {
        let params = joint.params.remapped(&|e| map[&e]);
        model.add_joint(params).unwrap();
    }
}

/// A sill of 120 x 200 along X with its top at z = 200, and what is framed into it.
fn framing() -> (Model, Vec<ElementId>) {
    let mut model = Model::new();
    let along = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let sill = add(
        &mut model,
        spec([0.0; 3], along.0, along.1, 120.0, 200.0, 2000.0),
    );
    let strut = strut(&mut model, 45.0, [900.0, 60.0, 200.0], 600.0);
    let options = StepOptions {
        gap: 2.0,
        ..step_options(StepKind::Double)
    };
    let joist = joist(&mut model, 70.0, [1500.0, 120.0, 190.0], 500.0);
    let hung = DovetailOptions {
        clearance: 1.0,
        ..dovetail_options()
    };
    let next = add(
        &mut model,
        spec([2000.0, 0.0, 0.0], along.0, along.1, 120.0, 200.0, 800.0),
    );
    let joints = [
        suggest::step(&model, strut, sill, options).unwrap(),
        suggest::dovetail(&model, joist, sill, hung).unwrap(),
        suggest::splice(&model, sill, next, splice_options(SpliceKind::Hooked, 1.0)).unwrap(),
    ];
    for params in joints {
        model.add_joint(params).unwrap();
    }
    (model, vec![sill, strut, joist, next])
}

/// 400 long.
fn splice_options(kind: SpliceKind, clearance: f64) -> SpliceOptions {
    SpliceOptions {
        kind,
        length: Some(400.0),
        clearance,
        step: None,
        face_clearance: 0.0,
        wedge: 0.0,
    }
}

fn step_options(kind: StepKind) -> StepOptions {
    StepOptions {
        kind,
        depth: None,
        heel_depth: None,
        gap: 0.0,
        full_width: false,
    }
}

fn dovetail_options() -> DovetailOptions {
    DovetailOptions {
        length: 30.0,
        width: None,
        height: None,
        flank: 15.0_f64.to_radians(),
        clearance: 0.0,
        entry: None,
    }
}

/// A level joist 100 x 160 that runs towards -Y, at `degrees` to the X axis; `top` is the middle of
/// its upper side at the end.
fn joist(model: &mut Model, degrees: f64, top: [f64; 3], length: f64) -> ElementId {
    let (s, c) = degrees.to_radians().sin_cos();
    let along = DVec3::new(-c, -s, 0.0);
    let y = DVec3::Z.cross(along);
    let origin = v(top) - along * length - y * 50.0 - DVec3::Z * 160.0;
    let frame = Frame::new(origin, along, y).unwrap();
    let section = Section::Rect {
        width: 100.0,
        height: 160.0,
    };
    model
        .add_element(Element::beam(frame, section, length).unwrap())
        .unwrap()
}

/// A strut 100 x 160 that comes down towards -X at `degrees` to the level; its axis ends at `foot`.
fn strut(model: &mut Model, degrees: f64, foot: [f64; 3], length: f64) -> ElementId {
    let (s, c) = degrees.to_radians().sin_cos();
    let down = DVec3::new(-c, 0.0, -s);
    let up = down.cross(DVec3::NEG_Y);
    let origin = v(foot) - down * length + DVec3::Y * 50.0 - up * 80.0;
    let frame = Frame::new(origin, down, DVec3::NEG_Y).unwrap();
    let section = Section::Rect {
        width: 100.0,
        height: 160.0,
    };
    model
        .add_element(Element::beam(frame, section, length).unwrap())
        .unwrap()
}

/// Every joint kind in one model.
fn mixed() -> Model {
    let mut model = Model::new();
    import(&mut model, &framing().0);
    import(&mut model, &tenon_scene(1.0).model);
    import(&mut model, &lap_scene(0.4).0);
    import(&mut model, &birdsmouth_scene(None).0.model);
    import(&mut model, &ridge_scene().0);
    import(&mut model, &drilling_scene().0);
    import(&mut model, &truss().0);
    import(&mut model, &suggested::bridled());
    let (first, _) = model.elements().next().map(|(id, _)| (id, ())).unwrap();
    let extra = [JointParams::EndCut(EndCut {
        element: first,
        end: End::Start,
        mitre: 0.3,
        plumb: -0.2,
        inset: 5.0,
    })];
    for params in extra {
        model.add_joint(params).unwrap();
    }
    model
}

fn all_ids(model: &Model) -> Vec<ElementId> {
    model.elements().map(|(id, _)| id).collect()
}

// ---- joints, by hand ----

// ---- the whole model turned ----

#[test]
fn turned_and_moved_models_give_the_same_local_cuts() {
    let before = mixed();
    let mut after = before.clone();
    let ids = all_ids(&after);
    after
        .rotate_elements(&ids, DVec3::ZERO, DVec3::Z, 30.0_f64.to_radians())
        .unwrap();
    after
        .rotate_elements(
            &ids,
            DVec3::new(100.0, 0.0, 0.0),
            DVec3::X,
            40.0_f64.to_radians(),
        )
        .unwrap();
    after
        .move_elements(&ids, DVec3::new(12_345.0, -6_789.0, 4_321.0))
        .unwrap();
    let mut cuts = 0;
    for id in &ids {
        let (a, b) = (before.part(*id).unwrap(), after.part(*id).unwrap());
        assert!(parts_close(&a, &b), "element {id} differs");
        cuts += a.cuts.len();
    }
    assert!(cuts > 20, "{cuts}");
    assert_ne!(
        before.element(ids[0]).unwrap().frame,
        after.element(ids[0]).unwrap().frame
    );
}

#[test]
fn plumb_follows_the_world_vertical_only() {
    // A plumb cut is vertical in the world: turning about Z and moving keeps the local cut,
    // tipping the model does not.
    let (model, first, _, _) = ridge_scene();
    let mut model = model;
    let joint = model
        .add_joint(JointParams::RidgeCut(RidgeCut::Plumb {
            element: first,
            end: End::Start,
        }))
        .unwrap();
    let ids = all_ids(&model);
    let mut turned = model.clone();
    turned
        .rotate_elements(&ids, DVec3::new(5.0, 6.0, 7.0), DVec3::Z, 1.1)
        .unwrap();
    turned
        .move_elements(&ids, DVec3::new(-900.0, 400.0, 50.0))
        .unwrap();
    assert!(parts_close(
        &model.part(first).unwrap(),
        &turned.part(first).unwrap()
    ));
    let mut tipped = model.clone();
    tipped
        .rotate_elements(&ids, DVec3::ZERO, DVec3::X, 0.4)
        .unwrap();
    let (a, b) = (model.part(first).unwrap(), tipped.part(first).unwrap());
    let cut_of = |part: &Part| {
        part.cuts
            .iter()
            .find(|c| c.joint == joint)
            .map(|c| c.cut.clone())
    };
    assert!(!cut_close(&cut_of(&a).unwrap(), &cut_of(&b).unwrap()));
}

#[test]
fn moving_one_element_changes_the_result_without_editing_the_joint() {
    let scene = tenon_scene(0.0);
    let mut model = scene.model;
    let joint_before = model.joint(scene.joint).unwrap().clone();
    let before = model.part(scene.guest).unwrap();
    // Slide the host 40 mm away from the guest: the shoulder follows, the blank grows by 40 more.
    model
        .move_elements(&[scene.host], DVec3::new(40.0, 0.0, 0.0))
        .unwrap();
    let after = model.part(scene.guest).unwrap();
    assert_eq!(model.joint(scene.joint).unwrap(), &joint_before);
    assert_eq!(before.extension.1, 80.0);
    assert_eq!(after.extension.1, 120.0);
    assert!(after.issues.is_empty());
    near(
        removed(&after, [990.0, 0.0, 0.0], [1130.0, 120.0, 200.0], 2.0),
        1_472_000.0,
        1e-9,
    );
}

#[test]
fn a_drilling_goes_with_the_timber_where_it_begins() {
    let (mut model, a, b, joint) = drilling_scene();
    let original = model.joint(joint).unwrap().clone();
    model
        .move_elements(&[a], DVec3::new(0.0, 1.0, 0.0))
        .unwrap();
    model.place_bores().unwrap();
    assert_eq!(model.joint(joint).unwrap(), &original);
    // It comes from above, and `b` is the upper one.
    for (ids, z) in [(&[a, b][..], 607.0), (&[b], 614.0)] {
        model.move_elements(ids, DVec3::new(0.0, 0.0, 7.0)).unwrap();
        model.place_bores().unwrap();
        match &model.joint(joint).unwrap().params {
            JointParams::Drilling(d) => assert_eq!(d.origin, DVec3::new(500.0, 60.0, z)),
            other => panic!("{other:?}"),
        }
    }
}

// ---- warnings ----

#[test]
fn a_joint_that_no_longer_meets_is_a_warning() {
    let scene = tenon_scene(0.0);
    let mut model = scene.model;
    model
        .move_elements(&[scene.guest], DVec3::new(0.0, 5000.0, 0.0))
        .unwrap();
    let issue = JointIssue {
        joint: scene.joint,
        kind: IssueKind::DoNotMeet,
    };
    for id in [scene.guest, scene.host] {
        let part = model.part(id).unwrap();
        assert!(part.cuts.is_empty());
        assert_eq!(part.extension, (0.0, 0.0));
        assert_eq!(part.issues, vec![issue.clone()]);
    }
    assert_eq!(model.issues(), vec![issue]);
    model
        .move_elements(&[scene.guest], DVec3::new(0.0, -5000.0, 0.0))
        .unwrap();
    assert!(model.issues().is_empty());
    model.set_joint_enabled(scene.joint, false).unwrap();
    assert!(model.part(scene.guest).unwrap().cuts.is_empty());
    assert!(model.issues().is_empty());
}

#[test]
fn joints_on_the_wrong_kind_of_element_are_warnings() {
    let mut model = Model::new();
    let outline = Region::rectangle(1000.0, 500.0).unwrap();
    let panel = model
        .add_element(Element::panel(Frame::WORLD, outline, 60.0).unwrap())
        .unwrap();
    let round_beam =
        |frame: Frame| Element::beam(frame, Section::Round { diameter: 100.0 }, 1000.0).unwrap();
    let round = model.add_element(round_beam(Frame::WORLD)).unwrap();
    let twin_frame = Frame::new(DVec3::new(0.0, 0.0, 500.0), DVec3::Y, DVec3::X).unwrap();
    let twin = model.add_element(round_beam(twin_frame)).unwrap();
    let j = model
        .add_joint(JointParams::EndCut(EndCut {
            element: panel,
            end: End::End,
            mitre: 0.0,
            plumb: 0.1,
            inset: 0.0,
        }))
        .unwrap();
    let issue = |joint, kind| vec![JointIssue { joint, kind }];
    assert_eq!(
        model.part(panel).unwrap().issues,
        issue(j, IssueKind::NotABeam(panel))
    );
    let j = model
        .add_joint(JointParams::HalfLap(HalfLap {
            first: round,
            second: twin,
            ratio: 0.5,
            clearance: 0.0,
            opposite: false,
            side_clearance: None,
            back_cut: None,
        }))
        .unwrap();
    assert_eq!(
        model.part(round).unwrap().issues,
        issue(j, IssueKind::UnsupportedSection)
    );
    // A drilling goes through a panel and a round beam.
    let d = model
        .add_joint(JointParams::Drilling(Drilling {
            elements: vec![panel, round],
            origin: DVec3::new(50.0, 50.0, 100.0),
            direction: DVec3::NEG_Z,
            diameter: 16.0,
            depth: None,
            anchor: None,
        }))
        .unwrap();
    assert_eq!(joint_cuts(&model.part(panel).unwrap(), d), 1);
    assert_eq!(joint_cuts(&model.part(round).unwrap(), d), 1);
    // The panel is 60 thick: pi * 8^2 * 60 = 12,063.7.
    near(
        removed(
            &model.part(panel).unwrap(),
            [30.0, 30.0, -5.0],
            [70.0, 70.0, 65.0],
            0.5,
        ),
        12_063.7,
        5e-3,
    );
}

// ---- the model ----

#[test]
fn ids_are_never_reused() {
    let mut model = Model::new();
    let a = model
        .add_element(beam_element(100.0, 100.0, 1000.0))
        .unwrap();
    let b = model
        .add_element(beam_element(100.0, 100.0, 1000.0))
        .unwrap();
    let c = model
        .add_element(beam_element(100.0, 100.0, 1000.0))
        .unwrap();
    assert_eq!((a, b, c), (ElementId(1), ElementId(2), ElementId(3)));
    model.remove_element(c).unwrap();
    assert_eq!(
        model
            .add_element(beam_element(100.0, 100.0, 1000.0))
            .unwrap(),
        ElementId(4)
    );
    let end_cut = |element, end| {
        JointParams::EndCut(EndCut {
            element,
            end,
            mitre: 0.0,
            plumb: 0.0,
            inset: 0.0,
        })
    };
    let j1 = model.add_joint(end_cut(a, End::End)).unwrap();
    let j2 = model.add_joint(end_cut(b, End::End)).unwrap();
    assert_eq!((j1, j2), (JointId(1), JointId(2)));
    model.remove_joint(j2).unwrap();
    assert_eq!(model.add_joint(end_cut(a, End::Start)).unwrap(), JointId(3));
    // The counters survive saving and loading.
    model.remove_element(ElementId(4)).unwrap();
    let json = serde_json::to_string(&model).unwrap();
    let mut loaded: Model = serde_json::from_str(&json).unwrap();
    assert_eq!(
        loaded
            .add_element(beam_element(100.0, 100.0, 1000.0))
            .unwrap(),
        ElementId(5)
    );
    assert_eq!(loaded.add_joint(end_cut(a, End::End)).unwrap(), JointId(4));
}

#[test]
fn removing_an_element_removes_and_reports_its_joints() {
    let scene = tenon_scene(0.0);
    let mut model = scene.model;
    let other = model
        .add_joint(JointParams::EndCut(EndCut {
            element: scene.guest,
            end: End::Start,
            mitre: 0.0,
            plumb: 0.0,
            inset: 0.0,
        }))
        .unwrap();
    let gone = model.remove_element(scene.host).unwrap();
    assert_eq!(gone.joints.len(), 1);
    assert_eq!(gone.joints[0].id, scene.joint);
    assert!(model.joint(scene.joint).is_none());
    assert!(model.joint(other).is_some());
    assert_eq!(
        model.remove_element(scene.host),
        Err(ModelError::UnknownElement(scene.host))
    );
}

#[test]
fn failed_operations_leave_the_model_unchanged() {
    let (model, a, b, _) = lap_scene(0.5);
    let mut work = model.clone();
    let beam = beam_element(10.0, 10.0, 100.0);
    let nan = f64::NAN;
    let results = [
        work.move_elements(&[a], DVec3::new(nan, 0.0, 0.0)).is_err(),
        work.move_elements(&[a], DVec3::new(1e300, 0.0, 0.0))
            .is_err(),
        work.move_elements(&[a, ElementId(99)], DVec3::X).is_err(),
        work.move_elements(&[], DVec3::X).is_err(),
        work.rotate_elements(&[a], DVec3::ZERO, DVec3::ZERO, 1.0)
            .is_err(),
        work.rotate_elements(&[a, b], DVec3::ZERO, DVec3::Z, nan)
            .is_err(),
        work.rotate_elements(&[a], DVec3::new(1e300, 0.0, 0.0), DVec3::Z, 1.0)
            .is_err(),
        work.copy_elements(&[a], DVec3::X, 0).is_err(),
        work.copy_elements(&[a], DVec3::X, 10_001).is_err(),
        work.copy_elements(&[a, b], DVec3::new(1e300, 0.0, 0.0), 3)
            .is_err(),
        work.copy_elements(&[a, b], DVec3::new(f64::INFINITY, 0.0, 0.0), 3)
            .is_err(),
        work.remove_element(ElementId(99)).is_err(),
        work.replace_element(ElementId(99), beam).is_err(),
        work.remove_joint(JointId(99)).is_err(),
        work.set_joint_enabled(JointId(99), false).is_err(),
        work.part(ElementId(99)).is_err(),
    ];
    assert!(results.iter().all(|r| *r), "{results:?}");
    assert_eq!(work, model);
}

#[test]
fn hostile_numbers_are_refused() {
    let frame = Frame::WORLD;
    let rect = |w, h| Section::Rect {
        width: w,
        height: h,
    };
    for bad in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        0.0,
        -1.0,
        1e300,
        1.0e8,
    ] {
        assert!(
            Element::beam(frame, rect(100.0, 100.0), bad).is_err(),
            "length {bad}"
        );
        assert!(
            Element::beam(frame, rect(bad, 100.0), 1000.0).is_err(),
            "width {bad}"
        );
        assert!(
            Element::beam(frame, rect(100.0, bad), 1000.0).is_err(),
            "height {bad}"
        );
        assert!(Element::beam(frame, Section::Round { diameter: bad }, 1000.0).is_err());
        assert!(Element::panel(frame, Region::rectangle(10.0, 10.0).unwrap(), bad).is_err());
    }
    assert!(Element::panel(frame, Region::rectangle(1.0e8, 10.0).unwrap(), 10.0).is_err());
    let moved = Frame::WORLD.moved(DVec3::new(2.0e9, 0.0, 0.0)).unwrap();
    assert!(Element::beam(moved, rect(1.0, 1.0), 1.0).is_err());

    let (mut model, a, b, _) = lap_scene(0.5);
    let before = model.clone();
    let end_cut = |mitre, plumb, inset| {
        JointParams::EndCut(EndCut {
            element: a,
            end: End::End,
            mitre,
            plumb,
            inset,
        })
    };
    let tenon = |t: f64, w: f64, l: f64, o: f64, play: f64| {
        JointParams::Tenon(Tenon {
            guest: a,
            guest_end: End::End,
            host: b,
            host_face: Face::ZMin,
            thickness: t,
            width: w,
            length: l,
            offset_y: o,
            offset_z: 0.0,
            play,
            direction: TenonDirection::Axis,
            shape: TenonShape::Square,
        })
    };
    let drilling = |dir: DVec3, d: f64, depth: Option<f64>, elements: Vec<ElementId>| {
        JointParams::Drilling(Drilling {
            elements,
            origin: DVec3::ZERO,
            direction: dir,
            diameter: d,
            depth,
            anchor: None,
        })
    };
    let bad_joints = vec![
        end_cut(f64::NAN, 0.0, 0.0),
        end_cut(0.0, 2.0, 0.0),
        end_cut(0.0, 0.0, -1.0),
        end_cut(0.0, 0.0, f64::INFINITY),
        tenon(f64::NAN, 40.0, 80.0, 0.0, 0.0),
        tenon(40.0, 0.0, 80.0, 0.0, 0.0),
        tenon(40.0, 40.0, -80.0, 0.0, 0.0),
        tenon(40.0, 40.0, 80.0, f64::NAN, 0.0),
        tenon(40.0, 40.0, 80.0, 0.0, -1.0),
        tenon(40.0, 40.0, 80.0, 0.0, 1e9),
        JointParams::HalfLap(HalfLap {
            first: a,
            second: b,
            ratio: 1.5,
            clearance: 0.0,
            opposite: false,
            side_clearance: None,
            back_cut: None,
        }),
        JointParams::HalfLap(HalfLap {
            first: a,
            second: b,
            ratio: f64::NAN,
            clearance: 0.0,
            opposite: false,
            side_clearance: None,
            back_cut: None,
        }),
        JointParams::HalfLap(HalfLap {
            first: a,
            second: a,
            ratio: 0.5,
            clearance: 0.0,
            opposite: false,
            side_clearance: None,
            back_cut: None,
        }),
        JointParams::Trim(Trim {
            guest: a,
            guest_end: End::End,
            host: a,
            host_face: Face::YMin,
        }),
        JointParams::Birdsmouth(Birdsmouth {
            rafter: a,
            purlin: b,
            seat: Face::ZMax,
            heel: Face::ZMin,
            max_depth: None,
        }),
        JointParams::Birdsmouth(Birdsmouth {
            rafter: a,
            purlin: b,
            seat: Face::ZMax,
            heel: Face::YMin,
            max_depth: Some(-1.0),
        }),
        JointParams::RidgeCut(RidgeCut::Pair {
            first: a,
            first_end: End::End,
            second: a,
            second_end: End::End,
            gap: 0.0,
        }),
        JointParams::RidgeCut(RidgeCut::Plumb {
            element: ElementId(99),
            end: End::End,
        }),
        drilling(DVec3::ZERO, 10.0, None, vec![a]),
        drilling(DVec3::NAN, 10.0, None, vec![a]),
        drilling(DVec3::Z, f64::NAN, None, vec![a]),
        drilling(DVec3::Z, 10.0, Some(0.0), vec![a]),
        drilling(DVec3::Z, 10.0, None, vec![]),
        drilling(DVec3::Z, 10.0, None, vec![a, a]),
        drilling(DVec3::Z, 10.0, None, vec![ElementId(77)]),
        JointParams::Dovetail(Dovetail {
            guest: a,
            guest_end: End::End,
            host: b,
            host_face: Face::YMin,
            entry: Face::YMax,
            length: 30.0,
            width: 70.0,
            height: 120.0,
            flank: 0.2,
            clearance: 0.0,
        }),
        JointParams::Splice(Splice {
            first: a,
            first_end: End::End,
            second: b,
            second_end: End::Start,
            open: Face::XMax,
            kind: SpliceKind::Scarf,
            length: 400.0,
            clearance: 0.0,
            step: None,
            face_clearance: 0.0,
            wedge: 0.0,
        }),
    ];
    for params in bad_joints {
        assert!(model.add_joint(params.clone()).is_err(), "{params:?}");
    }
    assert_eq!(model, before);
}

#[test]
fn hostile_files_are_refused() {
    let (model, _, _, _) = lap_scene(0.5);
    let good = serde_json::to_value(&model).unwrap();
    assert!(serde_json::from_value::<Model>(good.clone()).is_ok());
    let broken = |edit: &dyn Fn(&mut serde_json::Value)| {
        let mut value = good.clone();
        edit(&mut value);
        serde_json::from_value::<Model>(value).is_err()
    };
    assert!(broken(&|v| v["next_element"] = 1.into()));
    assert!(broken(&|v| v["next_joint"] = 1.into()));
    assert!(broken(&|v| v["elements"][1][0] = 1.into()));
    assert!(broken(
        &|v| v["elements"][0][1]["kind"]["beam"]["length"] = (-5.0).into()
    ));
    assert!(broken(
        &|v| v["elements"][0][1]["kind"]["beam"]["section"]["rect"]["width"] = 0.0.into()
    ));
    assert!(broken(
        &|v| v["joints"][0]["params"]["half_lap"]["second"] = 42.into()
    ));
    assert!(broken(
        &|v| v["joints"][0]["params"]["half_lap"]["ratio"] = 7.0.into()
    ));
    assert!(broken(
        &|v| v["elements"][0][1]["frame"]["origin"] = serde_json::json!([1e300, 0.0, 0.0])
    ));

    // The further pieces of a joint: another timber that is there, once, of one that the joint names.
    let mut model = Model::new();
    let ids: Vec<u64> = (0..12)
        .map(|_| {
            let id = model
                .add_element(beam_element(80.0, 200.0, 1000.0))
                .unwrap();
            id.0
        })
        .collect();
    let trim = JointParams::Trim(Trim {
        guest: ElementId(ids[0]),
        guest_end: End::End,
        host: ElementId(ids[1]),
        host_face: Face::YMin,
    });
    model.add_joint(trim).unwrap();
    let good = serde_json::to_value(&model).unwrap();
    let with = |pieces: &[(u64, u64)]| {
        let mut value = good.clone();
        let pieces = pieces
            .iter()
            .map(|(of, id)| serde_json::json!({"of": of, "id": id}));
        value["joints"][0]["pieces"] = pieces.collect();
        serde_json::from_value::<Model>(value)
    };
    assert!(with(&[(ids[1], ids[2]), (ids[0], ids[3])]).is_ok());
    let many: Vec<(u64, u64)> = ids[2..].iter().map(|id| (ids[1], *id)).collect();
    for pieces in [
        &[(ids[1], 42)][..],
        &[(ids[1], ids[0])],
        &[(ids[1], ids[1])],
        &[(ids[1], ids[2]), (ids[1], ids[2])],
        &[(ids[2], ids[3])],
        &many,
    ] {
        assert!(with(pieces).is_err(), "{pieces:?}");
    }
    assert!(broken(
        &|v| v["joints"][0]["pieces"] = serde_json::json!([{"of": 1, "id": 1}])
    ));
}

#[test]
fn json_round_trip_is_byte_for_byte() {
    let model = mixed();
    let first = serde_json::to_string(&model).unwrap();
    let loaded: Model = serde_json::from_str(&first).unwrap();
    assert_eq!(loaded, model);
    assert_eq!(serde_json::to_string(&loaded).unwrap(), first);
    // A half lap from before there was a clearance has none.
    let older = first.replace(",\"clearance\":0.0}", "}");
    assert!(older.contains("\"ratio\":0.4}"));
    assert_eq!(serde_json::from_str::<Model>(&older).unwrap(), model);
    // The same model built again gives the same bytes, and user attributes are sorted.
    assert_eq!(serde_json::to_string(&mixed()).unwrap(), first);
    let mut tagged = Model::new();
    let diameter = 123.456;
    let mut element =
        Element::beam(Frame::WORLD, Section::Round { diameter }, 1000.0 / 3.0).unwrap();
    element.attributes.name = "Pfosten".into();
    element.attributes.user.insert("zeta".into(), "1".into());
    element.attributes.user.insert("alpha".into(), "2".into());
    element.role = Role::Auxiliary;
    element.cut_priority = -3;
    tagged.add_element(element).unwrap();
    let text = serde_json::to_string(&tagged).unwrap();
    assert!(text.find("alpha").unwrap() < text.find("zeta").unwrap());
    let again: Model = serde_json::from_str(&text).unwrap();
    assert_eq!(again, tagged);
    assert_eq!(serde_json::to_string(&again).unwrap(), text);
    // Panels round-trip too.
    let square = |x: f64, y: f64, size: f64| {
        vec![
            DVec2::new(x, y),
            DVec2::new(x + size, y),
            DVec2::new(x + size, y + size),
            DVec2::new(x, y + size),
        ]
    };
    let region = Region::new(square(0.0, 0.0, 1000.0), vec![square(100.0, 100.0, 100.0)]).unwrap();
    let mut panels = Model::new();
    panels
        .add_element(Element::panel(Frame::WORLD, region, 60.0).unwrap())
        .unwrap();
    let text = serde_json::to_string(&panels).unwrap();
    let back: Model = serde_json::from_str(&text).unwrap();
    assert_eq!(back, panels);
    assert_eq!(serde_json::to_string(&back).unwrap(), text);
}

#[test]
fn copying_a_rafter_pair_copies_the_joints_between_them() {
    let (model, ids) = truss();
    let (left, right) = (ids[1], ids[2]);
    let mut work = model.clone();
    let joints_before = work.joints().count();
    let copies = work
        .copy_elements(&[left, right], DVec3::new(0.0, 1000.0, 0.0), 2)
        .unwrap();
    assert_eq!(copies.elements.len(), 4);
    // Only the ridge cut lies between the two rafters. The birdsmouths touch the tie, which was
    // not copied.
    assert_eq!(copies.joints.len(), 2);
    assert_eq!(work.joints().count(), joints_before + 2);
    assert_eq!(work.elements().count(), 8);
    let (source, copy) = copies.joints[0];
    let ridge_of = |element: ElementId, joint: JointId| {
        work.part(element)
            .unwrap()
            .cuts
            .into_iter()
            .find(|c| c.joint == joint)
            .unwrap()
            .cut
    };
    let (copy_left, copy_right) = (copies.elements[0].1, copies.elements[1].1);
    match &work.joint(copy).unwrap().params {
        JointParams::RidgeCut(RidgeCut::Pair { first, second, .. }) => {
            assert_eq!((*first, *second), (copy_left, copy_right));
        }
        other => panic!("{other:?}"),
    }
    assert!(cut_close(
        &ridge_of(left, source),
        &ridge_of(copy_left, copy)
    ));
    assert!(work.part(copy_left).unwrap().issues.is_empty());
    let shift = |element: ElementId| {
        work.element(element).unwrap().frame.origin() - work.element(left).unwrap().frame.origin()
    };
    assert_eq!(shift(copy_left), DVec3::new(0.0, 1000.0, 0.0));
    assert_eq!(shift(copies.elements[2].1), DVec3::new(0.0, 2000.0, 0.0));
    // The original is untouched, ids continue.
    assert!(parts_close(
        &model.part(left).unwrap(),
        &work.part(left).unwrap()
    ));
    assert_eq!(copy_left, ElementId(5));
}

#[test]
fn gable_truss_6000_span_30_degrees() {
    let (model, ids) = truss();
    assert!(model.issues().is_empty(), "{:?}", model.issues());
    for joint in model.joints() {
        let produced: usize = joint
            .params
            .elements()
            .iter()
            .map(|e| joint_cuts(&model.part(*e).unwrap(), joint.id))
            .sum();
        assert!(produced > 0, "{} gives no cut", joint.id);
    }
    let (tie, left, right, post) = (ids[0], ids[1], ids[2], ids[3]);
    // The post's tenon grows its blank by 60 at the start.
    let post_part = model.part(post).unwrap();
    assert_eq!(post_part.extension, (60.0, 0.0));
    assert!((post_part.gross_length() - 1560.0).abs() < 1e-9);
    // Each rafter has its birdsmouth and its ridge cut.
    for rafter in [left, right] {
        let part = model.part(rafter).unwrap();
        assert_eq!(part.cuts.len(), 2);
        assert!(part.extension.0.abs() < 1e-9 && part.extension.1.abs() < 1e-9);
        // Plumb heel 50: the same notch as before, 173,205, from each rafter.
        let notch = sample([380.0, 0.0, 0.0], [620.0, 80.0, 100.0], 1.0, |p| {
            in_shape(&part.blank, p)
                && part
                    .cuts
                    .iter()
                    .any(|c| matches!(c.cut, Cut::Remove(_)) && in_cut(&c.cut, p))
        });
        near(notch, 173_205.0, 5e-3);
    }
    // The mortise and the peg.
    assert_eq!(model.part(tie).unwrap().cuts.len(), 2);
}

#[test]
fn blanks_of_panels_and_round_beams_have_length_and_volume() {
    let mut model = Model::new();
    let outline = Region::rectangle(2000.0, 1000.0).unwrap();
    let panel = model
        .add_element(Element::panel(Frame::WORLD, outline, 40.0).unwrap())
        .unwrap();
    let part = model.part(panel).unwrap();
    assert_eq!(part.gross_length(), 2000.0);
    assert_eq!(part.section(), None);
    assert_eq!(part.blank_volume(), 80_000_000.0);
    let round = Element::beam(Frame::WORLD, Section::Round { diameter: 200.0 }, 3000.0).unwrap();
    let round = model.add_element(round).unwrap();
    let part = model.part(round).unwrap();
    near(part.blank_volume(), PI * 100.0 * 100.0 * 3000.0, 1e-12);
    assert_eq!(part.gross_length(), 3000.0);
}

#[test]
fn parts_agree_with_single_evaluation() {
    let mut model = Model::new();
    let section = Section::Rect {
        width: 100.0,
        height: 200.0,
    };
    let first = Element::beam(Frame::WORLD, section, 3000.0).unwrap();
    let mut second = first.clone();
    second.frame = Frame::new(v([1500.0, -1000.0, 100.0]), DVec3::Y, DVec3::NEG_X).unwrap();
    let first = model.add_element(first).unwrap();
    let second = model.add_element(second).unwrap();
    model
        .add_joint(JointParams::HalfLap(HalfLap {
            first,
            second,
            ratio: 0.5,
            clearance: 0.0,
            opposite: false,
            side_clearance: None,
            back_cut: None,
        }))
        .unwrap();
    let parts = model.parts();
    assert_eq!(parts.len(), 2);
    for (id, part) in parts {
        let part = part.unwrap();
        assert_eq!(part.cuts.len(), 1);
        assert_eq!(part, model.part(id).unwrap());
    }
}

#[test]
fn a_cloned_model_shares_what_did_not_change() {
    let beam = |x: f64| {
        Element::beam(
            frame([x, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            Section::Rect {
                width: 80.0,
                height: 200.0,
            },
            1000.0,
        )
        .unwrap()
    };
    let mut model = Model::new();
    let a = model.add_element(beam(0.0)).unwrap();
    let b = model.add_element(beam(5000.0)).unwrap();
    let snapshot = model.clone();
    model
        .move_elements(&[a], DVec3::new(0.0, 100.0, 0.0))
        .unwrap();
    let same = |id| std::ptr::eq(model.element(id).unwrap(), snapshot.element(id).unwrap());
    assert!(same(b));
    assert!(!same(a));
    assert_ne!(model, snapshot);
}

// ---- plane cut and notch ----

#[test]
fn a_plane_cut_keeps_the_side_of_the_given_point_and_follows_the_element() {
    // A beam 1000 x 100 x 100 at the origin; what is removed, by hand.
    type Case = (
        [f64; 3],
        [f64; 3],
        [f64; 3],
        std::result::Result<f64, IssueKind>,
    );
    let cases: [Case; 6] = [
        // x > 600 goes: 400 x 100 x 100.
        (
            [600.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 50.0, 50.0],
            Ok(4.0e6),
        ),
        // The same plane with the normal turned round: no difference.
        (
            [600.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, 50.0, 50.0],
            Ok(4.0e6),
        ),
        // Keeping the far side removes the near 600.
        (
            [600.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [900.0, 50.0, 50.0],
            Ok(6.0e6),
        ),
        // A slanted plane x + y = 500, origin side kept: the integral of (500 + y) over y 0..100.
        (
            [500.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 0.0, 50.0],
            Ok(5.5e6),
        ),
        (
            [2000.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 50.0, 50.0],
            Err(IssueKind::PlaneMissesPart),
        ),
        (
            [-100.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [-200.0, 50.0, 50.0],
            Err(IssueKind::CutsAwayPart),
        ),
    ];
    for (point, normal, keep, expected) in cases {
        let mut model = Model::new();
        let id = model
            .add_element(beam_element(100.0, 100.0, 1000.0))
            .unwrap();
        let joint = model
            .add_joint(JointParams::PlaneCut(PlaneCut {
                element: id,
                point: v(point),
                normal: v(normal),
                keep: v(keep),
            }))
            .unwrap();
        let part = model.part(id).unwrap();
        match expected {
            Ok(volume) => {
                assert!(
                    part.issues.is_empty(),
                    "{point:?} {normal:?}: {:?}",
                    part.issues
                );
                near(
                    removed(&part, [0.0; 3], [1000.0, 100.0, 100.0], 10.0),
                    volume,
                    0.03,
                );
            }
            Err(issue) => {
                assert_eq!(part.issues, vec![JointIssue { joint, kind: issue }]);
                assert!(part.cuts.is_empty());
            }
        }
    }
    // The plane is in the element's frame: turning the element turns the cut with it.
    let mut model = Model::new();
    let id = model
        .add_element(beam_element(100.0, 100.0, 1000.0))
        .unwrap();
    model
        .add_joint(JointParams::PlaneCut(PlaneCut {
            element: id,
            point: v([600.0, 0.0, 0.0]),
            normal: DVec3::X,
            keep: DVec3::ZERO,
        }))
        .unwrap();
    model
        .rotate_elements(&[id], DVec3::ZERO, DVec3::Z, PI / 2.0)
        .unwrap();
    let part = model.part(id).unwrap();
    near(
        removed(&part, [0.0; 3], [1000.0, 100.0, 100.0], 10.0),
        4.0e6,
        0.03,
    );
    // Keeping a point in the plane, or a zero normal, is refused.
    for (normal, keep) in [
        (DVec3::X, v([600.0, 30.0, 30.0])),
        (DVec3::ZERO, DVec3::ZERO),
    ] {
        assert!(
            model
                .add_joint(JointParams::PlaneCut(PlaneCut {
                    element: id,
                    point: v([600.0, 0.0, 0.0]),
                    normal,
                    keep,
                }))
                .is_err()
        );
    }
}

#[test]
fn a_notch_takes_the_shape_of_the_guest_with_clearance_and_follows_it() {
    // Host 2000 x 200 x 200; the guest, 50 x 50, crosses it along Y at x 975..1025, z 75..125.
    let build = |clearance: f64| {
        let mut model = Model::new();
        let host = add(
            &mut model,
            spec(
                [0.0; 3],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                200.0,
                200.0,
                2000.0,
            ),
        );
        let guest = add(
            &mut model,
            spec(
                [1025.0, -100.0, 75.0],
                [0.0, 1.0, 0.0],
                [-1.0, 0.0, 0.0],
                50.0,
                50.0,
                400.0,
            ),
        );
        let joint = model
            .add_joint(JointParams::Notch(Notch {
                hosts: vec![host],
                guests: vec![guest],
                clearance,
            }))
            .unwrap();
        (model, host, guest, joint)
    };
    // 50 x 50 through 200 of host, then 60 x 60 with 5 mm clearance.
    for (clearance, volume) in [(0.0, 500_000.0), (5.0, 720_000.0)] {
        let (model, host, guest, _) = build(clearance);
        let part = model.part(host).unwrap();
        assert!(part.issues.is_empty(), "{:?}", part.issues);
        near(
            removed(&part, [900.0, 0.0, 0.0], [1100.0, 200.0, 200.0], 5.0),
            volume,
            0.03,
        );
        // The guest itself is not cut.
        assert!(model.part(guest).unwrap().cuts.is_empty());
    }
    // Moving the guest along X by 300 moves the hole with it, without touching the joint.
    let (mut model, host, guest, joint) = build(0.0);
    model.move_elements(&[guest], v([300.0, 0.0, 0.0])).unwrap();
    let part = model.part(host).unwrap();
    assert!(!in_part(&part, v([1300.0, 100.0, 100.0])));
    assert!(in_part(&part, v([1000.0, 100.0, 100.0])));
    // A guest that has moved away leaves the joint without effect, and says so.
    model
        .move_elements(&[guest], v([5000.0, 0.0, 0.0]))
        .unwrap();
    assert_eq!(
        model.part(host).unwrap().issues,
        vec![JointIssue {
            joint,
            kind: IssueKind::DoNotMeet
        }]
    );
    // Deleting the guest takes the joint with it; copying both copies the joint between the copies.
    let (mut model, host, guest, _) = build(0.0);
    let copies = model
        .copy_elements(&[host, guest], v([0.0, 1000.0, 0.0]), 1)
        .unwrap();
    assert_eq!(copies.joints.len(), 1);
    assert_eq!(model.joints().count(), 2);
    model.remove_element(guest).unwrap();
    assert_eq!(model.joints().count(), 1);
}

#[test]
fn a_mirrored_copy_is_the_mirror_image_with_all_its_joints() {
    let lap = || {
        let (model, a, b, _) = lap_scene(0.4);
        (model, vec![a, b])
    };
    // Between them the first two scenes hold every joint kind that has parameters tied to the local frame.
    // A vertical plane, a horizontal one that turns every beam upside down, and a slanted one.
    let planes = [
        (DVec3::new(7000.0, 0.0, 0.0), DVec3::X),
        (DVec3::new(0.0, 0.0, -500.0), DVec3::Z),
        (DVec3::new(1000.0, 300.0, -200.0), DVec3::new(1.0, 2.0, 3.0)),
    ];
    let scenes = [
        (truss(), [-3200.0, -300.0, -100.0], [3250.0, 300.0, 2400.0]),
        (framing(), [-50.0, -50.0, -50.0], [3150.0, 650.0, 750.0]),
        // Two timbers at the same height: which one is cut above must not change either.
        (lap(), [900.0, -50.0, -20.0], [1100.0, 170.0, 220.0]),
    ];
    for ((scene, ids), low, high) in scenes {
        let cell = (v(high) - v(low)) / DVec3::new(60.0, 16.0, 40.0);
        for (point, normal) in planes {
            let mut model = scene.clone();
            let n = normal.normalize();
            let mirror = |p: DVec3| p - n * (2.0 * n.dot(p - point));
            let copies = model.mirror_elements(&ids, point, normal, true).unwrap();
            assert_eq!(copies.elements.len(), ids.len());
            assert_eq!(copies.joints.len(), scene.joints().count());
            for (old, new) in &copies.elements {
                let (a, b) = (model.part(*old).unwrap(), model.part(*new).unwrap());
                assert_eq!((&a.issues, &b.issues), (&Vec::new(), &Vec::new()));
                // Parts live in the frame of their element.
                let (fa, fb) = (
                    model.element(*old).unwrap().frame,
                    model.element(*new).unwrap().frame,
                );
                let mut inside = 0;
                let mut differ = 0;
                for i in 0..60_u32 {
                    for j in 0..16_u32 {
                        for k in 0..40_u32 {
                            let at = |axis, index: u32| f64::from(index) + jitter(i, j, k, axis);
                            let p = v(low) + DVec3::new(at(0, i), at(1, j), at(2, k)) * cell;
                            let here = in_part(&a, fa.point_to_local(p));
                            inside += usize::from(here);
                            differ +=
                                usize::from(here != in_part(&b, fb.point_to_local(mirror(p))));
                        }
                    }
                }
                assert!(inside > 40, "{old} was sampled too thinly: {inside}");
                assert_eq!(differ, 0, "{old} -> {new}, plane normal {normal}");
            }
        }
    }
}
