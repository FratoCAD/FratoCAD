//! Timbers of a roof as parts of the timber model, and what may be wrong with them.
#![allow(
    dead_code,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]

use std::collections::BTreeSet;

use frato_geom::{Cut, DVec2, DVec3, Shape};
use frato_roof::{
    Around, Connection, Covering, Dormer, End, Face, Framing, LaidOn, LayerSheet, LineKind, Member,
    Opening, Role, Roof, RoofLayers,
};
use frato_timber::{
    Birdsmouth, Element, ElementId, HalfLap, JointParams, Model, Notch, Part, PlaneCut, Recess,
    RecessSide, RidgeCut, Trim,
};
use frato_wall::{Layer, LayerRole};

fn end(end: End) -> frato_timber::End {
    match end {
        End::Start => frato_timber::End::Start,
        End::End => frato_timber::End::End,
    }
}

fn face(face: Face) -> frato_timber::Face {
    match face {
        Face::YMin => frato_timber::Face::YMin,
        Face::YMax => frato_timber::Face::YMax,
        Face::ZMin => frato_timber::Face::ZMin,
        Face::ZMax => frato_timber::Face::ZMax,
    }
}

pub fn around<'a>(openings: &'a [Opening], dormers: &'a [Dormer]) -> Around<'a> {
    Around {
        openings,
        dormers,
        ..Around::default()
    }
}

/// The timbers as elements and joints, the way the roof command makes them.
pub fn model(framing: &Framing) -> (Model, Vec<ElementId>) {
    let mut model = Model::new();
    let ids: Vec<ElementId> = framing
        .members
        .iter()
        .map(|member| {
            let section = frato_timber::Section::Rect {
                width: member.section.width,
                height: member.section.height,
            };
            let beam = Element::beam(member.frame, section, member.length).unwrap();
            model.add_element(beam).unwrap()
        })
        .collect();
    for connection in &framing.connections {
        let joint = match connection {
            Connection::Birdsmouth {
                rafter,
                purlin,
                seat,
                heel,
                ..
            } => JointParams::Birdsmouth(Birdsmouth {
                rafter: ids[*rafter],
                purlin: ids[*purlin],
                seat: face(*seat),
                heel: face(*heel),
                max_depth: None,
            }),
            Connection::RidgePair {
                first,
                first_end,
                second,
                second_end,
            } => JointParams::RidgeCut(RidgeCut::Pair {
                first: ids[*first],
                first_end: end(*first_end),
                second: ids[*second],
                second_end: end(*second_end),
                gap: 0.0,
            }),
            Connection::Trim {
                guest,
                guest_end,
                host,
                host_face,
            } => JointParams::Trim(Trim {
                guest: ids[*guest],
                guest_end: end(*guest_end),
                host: ids[*host],
                host_face: face(*host_face),
            }),
            Connection::PlaneCut { member, plane, .. } => {
                let frame = framing.members[*member].frame;
                let normal = frame.vector_to_local(plane.normal());
                let point = frame.point_to_local(plane.origin());
                JointParams::PlaneCut(PlaneCut {
                    element: ids[*member],
                    point,
                    normal,
                    keep: point - normal * 100.0,
                })
            }
            Connection::Notch { host, guests } => JointParams::Notch(Notch {
                hosts: vec![ids[*host]],
                guests: guests.iter().map(|guest| ids[*guest]).collect(),
                clearance: 0.0,
            }),
            Connection::HipFoot { member, sides } => JointParams::Recess(Recess {
                element: ids[*member],
                sides: sides.iter().map(RecessSide::from).collect(),
                counted: None,
            }),
            Connection::Lap { first, second } => JointParams::HalfLap(HalfLap {
                first: ids[*first],
                second: ids[*second],
                ratio: 0.5,
                clearance: 0.0,
                opposite: false,
                side_clearance: None,
                back_cut: None,
            }),
        };
        model.add_joint(joint).unwrap();
    }
    (model, ids)
}

/// True if a point in the part's frame lies in its wood, at least `margin` under the sawn faces.
pub fn in_wood(part: &Part, point: DVec3, margin: f64) -> bool {
    let Shape::Block { frame, size } = &part.blank else {
        panic!("a rafter is a block");
    };
    let local = frame.point_to_local(point);
    let inside_blank =
        local.cmpge(DVec3::splat(margin)).all() && local.cmple(*size - DVec3::splat(margin)).all();
    inside_blank
        && part.cuts.iter().all(|cut| match &cut.cut {
            Cut::Trim(plane) => plane.signed_distance(point) <= -margin,
            Cut::Remove(shape) => !in_shape(shape, point),
        })
}

fn in_shape(shape: &Shape, point: DVec3) -> bool {
    let local = shape.frame().point_to_local(point);
    match shape {
        Shape::Block { size, .. } => local.cmpge(DVec3::ZERO).all() && local.cmple(*size).all(),
        Shape::Prism { region, height, .. } => {
            let corners = region.outer();
            let next = corners.iter().cycle().skip(1);
            // The tools of these joints are convex and run anticlockwise.
            (0.0..=*height).contains(&local.z)
                && corners
                    .iter()
                    .zip(next)
                    .all(|(a, b)| (*b - *a).perp_dot(local.truncate() - *a) >= 0.0)
        }
        // The three planes under a pair of mitred plates make a convex tool.
        Shape::Body { brep, .. } => brep.faces.iter().all(|face| {
            let frato_geom::brep::Surface::Plane(frame) = &face.surface else {
                panic!("only flat cuts here");
            };
            let z = frame.point_to_local(local).z;
            if face.forward { z <= 0.0 } else { z >= 0.0 }
        }),
        Shape::Cylinder { .. } => panic!("no bores here"),
    }
}

pub struct Wood {
    pub part: Part,
    pub frame: frato_geom::Frame,
    pub low: DVec3,
    pub high: DVec3,
    /// Points in the finished timber, in the world.
    pub points: Vec<DVec3>,
}

pub fn wood(framing: &Framing, name: &str) -> Vec<Wood> {
    let (model, ids) = model(framing);
    let issues = model.issues();
    for issue in &issues {
        let joint = model.joint(issue.joint).unwrap();
        println!("{name}: {} in {:?}", issue.kind, joint.params);
    }
    assert!(issues.is_empty(), "{name}: {} issues", issues.len());
    ids.iter()
        .map(|id| {
            let part = model.part(*id).unwrap();
            let (start, end) = part.extension;
            assert!(
                start < 0.6 && end < 0.6,
                "{name}: a joint makes the blank longer"
            );
            let Shape::Block { size, .. } = part.blank else {
                panic!("a rafter is a block");
            };
            let frame = model.element(*id).unwrap().frame;
            let count = (size / DVec3::new(40.0, 27.0, 27.0)).ceil();
            let mut points = Vec::new();
            for x in 0..count.x as usize {
                for y in 0..count.y as usize {
                    for z in 0..count.z as usize {
                        let share = (DVec3::new(x as f64, y as f64, z as f64) + 0.5) / count;
                        let point = size * share;
                        if in_wood(&part, point, 0.0) {
                            points.push(frame.point_to_world(point));
                        }
                    }
                }
            }
            let start = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
            let (low, high) = points
                .iter()
                .fold(start, |(low, high), p| (low.min(*p), high.max(*p)));
            Wood {
                part,
                frame,
                low,
                high,
                points,
            }
        })
        .collect()
}

pub fn in_ring(ring: &[DVec2], point: DVec2) -> bool {
    let next = ring.iter().cycle().skip(1);
    ring.iter().zip(next).fold(false, |inside, (a, b)| {
        let spans = (a.y > point.y) != (b.y > point.y);
        inside != (spans && point.x < (b.x - a.x) * (point.y - a.y) / (b.y - a.y) + a.x)
    })
}

/// Places where a rafter or a hip or valley rafter ends before its surface or line does, and rafters
/// without a middle.
pub fn gaps(roof: &Roof, framing: &Framing, all: &[Wood]) -> Vec<String> {
    let mut faults = Vec::new();
    // The end cuts of hips, boards and purlins take less than this.
    let near = 400.0;
    for (member, wood) in framing.members.iter().zip(all) {
        let rafter = matches!(
            member.role,
            Role::Rafter | Role::HipJack | Role::ValleyJack | Role::CrippleJack
        );
        if !rafter {
            continue;
        }
        let surface = &roof.surfaces[member.surface];
        let polygon: Vec<DVec2> = surface.polygon.iter().map(|p| p.truncate()).collect();
        let to_border = |point: DVec2| {
            let nexts = polygon.iter().cycle().skip(1);
            let sides = polygon.iter().zip(nexts);
            sides.fold(f64::MAX, |least, (a, b)| {
                let share = (point - *a).dot(*b - *a) / (*b - *a).length_squared();
                least.min(point.distance(*a + (*b - *a) * share.clamp(0.0, 1.0)))
            })
        };
        let (width, height) = (member.section.width, member.section.height);
        let steps = (0..(member.length / 20.0) as usize).map(|step| 20.0 * step as f64);
        let points = steps.map(|x| DVec3::new(x, width / 2.0, height - 10.0));
        let full = points
            .filter(|point| in_wood(&wood.part, *point, 0.0))
            .count();
        if full < 10 {
            faults.push(format!("{:?} is a sliver", member.role));
        }
        let middle = DVec3::new(member.length / 2.0, width / 2.0, 0.0);
        let middle = member.frame.point_to_world(middle).truncate();
        for step in [-50.0, 50.0] {
            let mut point = middle;
            while in_ring(&polygon, point) {
                let top = point.extend(surface.height_at(point) - 30.0);
                let inside = in_wood(&wood.part, wood.frame.point_to_local(top), 0.0);
                if !inside && to_border(point) > near {
                    faults.push(format!("{:?} too short at {top:.0}", member.role));
                    break;
                }
                point += surface.uphill * step;
            }
        }
    }
    // A valley at another roof has a board under it, and no second surface.
    let lines = roof.lines.iter().filter(|line| line.other.is_some());
    let lines = lines.filter(|line| {
        matches!(
            line.kind,
            LineKind::Hip | LineKind::RidgeHip | LineKind::Valley
        ) && line.length() > 1000.0
    });
    for line in lines {
        let along = (line.end - line.start).normalize();
        for at in [1.5 * near, line.length() / 2.0, line.length() - near] {
            let point = line.start + along * at - DVec3::Z * 150.0;
            let mut hosts = all.iter();
            if !hosts.any(|w| in_wood(&w.part, w.frame.point_to_local(point), 0.0)) {
                faults.push(format!("no timber under the {:?} at {point:.0}", line.kind));
            }
        }
    }
    faults
}

/// Wood that is in the same place twice or stands out of the roof.
pub fn clashes(roof: &Roof, framing: &Framing, all: &[Wood]) -> Vec<String> {
    let mut faults = Vec::new();
    for (i, a) in all.iter().enumerate() {
        let role = framing.members[i].role;
        if a.points.is_empty() {
            faults.push(format!("nothing is left of {i} {role:?}"));
        }
        for (j, b) in all.iter().enumerate() {
            if i == j || a.low.cmpgt(b.high).any() || b.low.cmpgt(a.high).any() {
                continue;
            }
            let shared = a
                .points
                .iter()
                .filter(|point| in_wood(&b.part, b.frame.point_to_local(**point), 1.0));
            let count = shared.clone().count();
            if count > 0 {
                let other = framing.members[j].role;
                let place = shared.clone().next().unwrap();
                faults.push(format!(
                    "{i} {role:?} in {j} {other:?} at {place:.0}, {count}"
                ));
            }
        }
        let out = a.points.iter().filter(|point| {
            let plan = point.truncate();
            let edges = roof.edges.iter().filter(|ring| in_ring(ring, plan));
            // A dormer stands on the roof.
            let member = &framing.members[i];
            let above = role != Role::DormerRafter
                && member.key.dormer.is_none()
                && roof.height_at(plan).is_some_and(|z| point.z > z + 1.0);
            above || edges.count() != 1
        });
        if let Some(place) = out.clone().next() {
            let count = out.count();
            faults.push(format!("{i} {role:?} stands out at {place:.0}, {count}"));
        }
    }
    faults
}

pub fn close(value: f64, expected: f64, what: &str) {
    assert!(
        (value - expected).abs() < 1e-3,
        "{what}: {value} instead of {expected}"
    );
}

/// The corners of a timber after its plane cuts, in the world: exact, where the points of [`Wood`] are a grid.
pub fn corners(framing: &Framing, index: usize) -> Vec<DVec3> {
    let member = &framing.members[index];
    let size = DVec3::new(member.length, member.section.width, member.section.height);
    let axes = [member.frame.x(), member.frame.y(), member.frame.z()];
    let origin = member.frame.origin();
    let mut planes: Vec<(DVec3, f64)> = Vec::new();
    for (axis, size) in axes.into_iter().zip(size.to_array()) {
        planes.push((-axis, -axis.dot(origin)));
        planes.push((axis, axis.dot(origin) + size));
    }
    for connection in &framing.connections {
        if let Connection::PlaneCut { member, plane, .. } = connection
            && *member == index
        {
            planes.push((plane.normal(), plane.normal().dot(plane.origin())));
        }
    }
    let mut out = Vec::new();
    for (i, a) in planes.iter().enumerate() {
        for (j, b) in planes.iter().enumerate().skip(i + 1) {
            for c in &planes[j + 1..] {
                let det = a.0.dot(b.0.cross(c.0));
                if det.abs() < 1e-9 {
                    continue;
                }
                let corner =
                    (b.0.cross(c.0) * a.1 + c.0.cross(a.0) * b.1 + a.0.cross(b.0) * c.1) / det;
                if planes.iter().all(|(n, at)| n.dot(corner) <= at + 1e-6) {
                    out.push(corner);
                }
            }
        }
    }
    out
}

/// The members of one role, sorted by length.
pub fn of(framing: &Framing, role: Role) -> Vec<&Member> {
    let members = framing.members.iter().filter(|member| member.role == role);
    let mut members: Vec<&Member> = members.collect();
    members.sort_by(|a, b| a.length.total_cmp(&b.length));
    members
}

pub fn keys(framing: &Framing) -> BTreeSet<String> {
    let members = framing.members.iter();
    members
        .map(|member| member.key.text(|side| side as u32 + 1))
        .collect()
}

/// Layers that are thicker than usual, so that nothing slips through between the points.
pub fn thick_layers() -> RoofLayers {
    let layer = |role, thickness| Layer::new("", thickness, "", role);
    RoofLayers {
        above: vec![
            layer(LayerRole::Boards, 80.0),
            layer(LayerRole::Panel, 80.0),
        ],
        below: vec![layer(LayerRole::Panel, 60.0)],
        inside: vec![150.0; 100],
        ..RoofLayers::default()
    }
}

/// The layers of a roof, its timbers and their wood.
pub type Laid<'a> = (&'a Covering, &'a Framing, &'a [Wood]);

/// The number of a roof, one of its surfaces and an element on that.
type Piece = (usize, LaidOn, Option<usize>);

/// Whether an outline runs out and back again on nearly the same way. No saw makes that.
fn has_needle(ring: &[DVec2]) -> bool {
    let nexts = |by: usize| ring.iter().cycle().skip(by);
    let mut corners = ring.iter().zip(nexts(1)).zip(nexts(2));
    corners.any(|((from, tip), to)| {
        let (out, back) = ((*tip - *from).normalize(), (*to - *tip).normalize());
        out.perp_dot(back).abs() < 1e-3 && out.dot(back) < 0.0
    })
}

/// Where sheets do not cover their layer or run out into a needle, where those of two surfaces or elements lie in each other,
/// and timbers that stand in one. Several roofs may stand beside each other.
pub fn layer_faults(laid: &[Laid]) -> Vec<String> {
    let mut faults = Vec::new();
    for (covering, _, _) in laid {
        for sum in &covering.sums {
            let own = covering.sheets.iter();
            let own = own.filter(|sheet| sheet.on == sum.on && sheet.layer == sum.layer);
            let laid: f64 = own.map(|sheet| sheet.outline.area()).sum();
            // Corners below 400 mm² are dust.
            if (sum.area - laid).abs() > 1e-3 * sum.area + 1e4 {
                faults.push(format!("{laid:.0} of {sum:?}"));
            }
        }
    }
    let sheets = laid.iter().enumerate();
    let sheets = sheets.flat_map(|(roof, (covering, _, _))| {
        let own = covering.sheets.iter();
        own.map(move |sheet| ((roof, sheet.on, sheet.element), sheet))
    });
    let sheets: Vec<(Piece, &LayerSheet)> = sheets.collect();
    for (on, sheet) in &sheets {
        let holes = sheet.outline.holes().iter().map(Vec::as_slice);
        if holes.chain([sheet.outline.outer()]).any(has_needle) {
            faults.push(format!("a needle on {} of {on:?}", sheet.key));
        }
    }
    // The space around a sheet, to pass over quickly what lies apart.
    let around = |(_, sheet): &(Piece, &LayerSheet)| {
        let corners = sheet.outline.outer().iter().flat_map(|corner| {
            [0.0, sheet.thickness].map(|z| sheet.frame.point_to_world(corner.extend(z)))
        });
        corners.fold((DVec3::MAX, DVec3::MIN), |(low, high), corner| {
            (low.min(corner), high.max(corner))
        })
    };
    let spaces: Vec<(DVec3, DVec3)> = sheets.iter().map(around).collect();
    let holds = |index: usize, point: DVec3| {
        let ((low, high), (_, sheet)) = (spaces[index], &sheets[index]);
        if point.cmplt(low).any() || point.cmpgt(high).any() {
            return false;
        }
        let local = sheet.frame.point_to_local(point);
        let flat = local.truncate();
        (0.5..sheet.thickness - 0.5).contains(&local.z)
            && in_ring(sheet.outline.outer(), flat)
            && !sheet.outline.holes().iter().any(|hole| in_ring(hole, flat))
            && sheet
                .cuts
                .iter()
                .all(|cut| cut.signed_distance(point) < -0.5)
    };
    for (own, (on, sheet)) in sheets.iter().enumerate() {
        let outer = sheet.outline.outer();
        let middle = outer.iter().sum::<DVec2>() / outer.len() as f64;
        for corner in outer {
            for height in [1.0, sheet.thickness - 1.0] {
                let inwards = (middle - *corner).normalize() * 3.0;
                let point = (*corner + inwards).extend(height);
                let point = sheet.frame.point_to_world(point);
                // Beside a notch the way to the middle may lead out of it.
                if !holds(own, point) {
                    continue;
                }
                let mut others = sheets.iter().enumerate();
                let other = others.find(|(index, (other, _))| other != on && holds(*index, point));
                if let Some((_, (other_on, other))) = other {
                    let (a, b) = (&sheet.key, &other.key);
                    faults.push(format!("{on:?} {a} in {other_on:?} {b} at {point:.0}"));
                }
            }
        }
    }
    for (roof, (_, framing, all)) in laid.iter().enumerate() {
        for (index, timber) in all.iter().enumerate() {
            let role = framing.members[index].role;
            for (at, (on, sheet)) in sheets.iter().enumerate() {
                let (low, high) = spaces[at];
                if low.cmpgt(timber.high).any() || timber.low.cmpgt(high).any() {
                    continue;
                }
                let mut points = timber.points.iter().filter(|point| holds(at, **point));
                if let Some(first) = points.next() {
                    let (count, key) = (points.count() + 1, &sheet.key);
                    faults.push(format!(
                        "{role:?} {index} of roof {roof} in {on:?} {key} at {first:.0}: {count}"
                    ));
                }
            }
        }
    }
    faults
}
