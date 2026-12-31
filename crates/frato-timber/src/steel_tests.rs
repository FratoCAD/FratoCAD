//! Hangers and brackets with places and volumes derived by hand.

use frato_geom::{Cut, DVec3, Frame, Region, Shape};

use crate::*;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn beam(model: &mut Model, frame: Frame, width: f64, height: f64, length: f64) -> ElementId {
    let section = Section::Rect { width, height };
    let beam = Element::beam(frame, section, length).unwrap();
    model.add_element(beam).unwrap()
}

/// A header along X with its side in the plane y = 0, 240 high from z = 0.
fn header(model: &mut Model) -> ElementId {
    let frame = Frame::new(DVec3::ZERO, DVec3::X, DVec3::Y).unwrap();
    beam(model, frame, 100.0, 240.0, 3000.0)
}

/// A joist of 80 x 240 whose axis meets that side at x = 1040, turned by `slant` in plan.
fn joist(model: &mut Model, slant: f64) -> ElementId {
    let along = v(slant.sin(), -slant.cos(), 0.0);
    let across = DVec3::Z.cross(along);
    let frame = Frame::new(v(1040.0, 0.0, 0.0) - across * 40.0, along, across).unwrap();
    beam(model, frame, 80.0, 240.0, 2000.0)
}

pub(crate) fn plain(guest: ElementId, host: ElementId) -> Hanger {
    Hanger {
        guest,
        guest_end: End::Start,
        host,
        host_face: Face::YMin,
        seat: Face::ZMin,
        is_inside: false,
        let_in: false,
        width: None,
        height: None,
        depth: None,
        flange: None,
        sheet: None,
        nails_host: None,
        nails_guest: None,
    }
}

fn hang(model: &mut Model, like: Hanger) -> JointId {
    let params = suggest::hanger(model, like).unwrap();
    model.add_joint(params).unwrap()
}

/// All corners of the steel in the world, and its volume.
fn steel(model: &Model, joint: JointId) -> (Vec<DVec3>, f64) {
    let (mut corners, mut volume) = (Vec::new(), 0.0);
    for one in model.fastener_group(joint).unwrap().steel {
        for fold in one.folds {
            for z in [fold.from, fold.to] {
                let world = fold
                    .outline
                    .iter()
                    .map(|c| one.frame.point_to_world(c.extend(z)));
                corners.extend(world);
            }
            // Fails for an outline that runs round the wrong way.
            let next = fold.outline.iter().cycle().skip(1);
            let twice: f64 = fold
                .outline
                .iter()
                .zip(next)
                .map(|(a, b)| a.perp_dot(*b))
                .sum();
            volume += twice / 2.0 * (fold.to - fold.from);
        }
    }
    (corners, volume)
}

fn bounds(corners: &[DVec3]) -> (DVec3, DVec3) {
    let low = corners.iter().copied().reduce(DVec3::min).unwrap();
    (low, corners.iter().copied().reduce(DVec3::max).unwrap())
}

#[track_caller]
fn same(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-6, "{a} is not {b}");
}

/// Whether both have their corners in the same places, in any order.
#[track_caller]
fn same_corners(found: &[DVec3], wanted: &[DVec3]) {
    assert_eq!(found.len(), wanted.len());
    for corner in wanted {
        let near = found.iter().any(|own| own.distance(*corner) < 1e-6);
        assert!(near, "{corner} is missing in {found:?}");
    }
}

/// The joist is 80 wide around x = 1040 and rests at z = 0. Three quarters of 240 are 180.
#[test]
fn a_hanger_fits_its_timber() {
    let own = |like: Hanger| Hanger {
        width: Some(84.0),
        height: Some(120.0),
        depth: Some(100.0),
        flange: Some(60.0),
        sheet: Some(3.0),
        ..like
    };
    type Case = (&'static str, fn(Hanger) -> Hanger, f64, DVec3, DVec3);
    let cases: [Case; 4] = [
        // 2 x (40 + 80 - 2) x 2 x 180 + 84 x 80 x 2, the flanges to 40 beside the timber.
        (
            "usual",
            |like| like,
            98_400.0,
            v(960.0, -80.0, -2.0),
            v(1120.0, 0.0, 180.0),
        ),
        // Between the flanges stay 5, so 35 each: 2 x (35 + 80) x 2 x 180 + 84 x 80 x 2.
        (
            "inside",
            |like| Hanger {
                is_inside: true,
                ..like
            },
            96_240.0,
            v(998.0, -80.0, -2.0),
            v(1082.0, 0.0, 180.0),
        ),
        (
            "let in",
            |like| Hanger {
                let_in: true,
                ..like
            },
            98_400.0,
            v(960.0, -80.0, 0.0),
            v(1120.0, 0.0, 182.0),
        ),
        // 2 x (60 + 100 - 3) x 3 x 120 + 90 x 100 x 3.
        (
            "typed",
            own,
            140_040.0,
            v(938.0, -100.0, -3.0),
            v(1142.0, 0.0, 120.0),
        ),
    ];
    for (name, change, volume, low, high) in cases {
        let mut model = Model::new();
        let (host, guest) = (header(&mut model), joist(&mut model, 0.0));
        let joint = hang(&mut model, change(plain(guest, host)));
        let (corners, found) = steel(&model, joint);
        assert!((found - volume).abs() < 1e-6, "{name}: {found}");
        let found = bounds(&corners);
        same(found.0, low);
        same(found.1, high);
        assert_eq!(model.issues(), [], "{name}");
        // Only a bottom that is let in takes wood: 80 of the length, 2 deep and over the whole width.
        assert!(model.part(host).unwrap().cuts.is_empty(), "{name}");
        let cuts = model.part(guest).unwrap().cuts;
        assert_eq!(cuts.len(), usize::from(name == "let in"), "{name}");
        for cut in cuts {
            let Cut::Remove(Shape::Block { frame, size }) = cut.cut else {
                panic!("{:?}", cut.cut)
            };
            let ends = [frame.origin(), frame.point_to_world(size)];
            let (low, high) = bounds(&ends);
            assert!((high.x - 80.0).abs() < 1e-6 && (high.z - 2.0).abs() < 1e-6);
            assert!(low.max_element() < 0.0 && high.y > 80.0, "{ends:?}");
        }
    }
}

/// At a slant of 30 degrees the bottom and both cheeks together stay as long as they are, for what one side gets longer the
/// other one gets shorter. Of the flanges the cheeks take 2 / cos 30 instead of 2 now.
#[test]
fn a_hanger_is_bent_to_the_slant() {
    let slant = 30_f64.to_radians();
    let mut model = Model::new();
    let (host, guest) = (header(&mut model), joist(&mut model, slant));
    let joint = hang(&mut model, plain(guest, host));
    let (corners, volume) = steel(&model, joint);
    let flanges = 4.0 * (40.0 - 2.0 / slant.cos());
    let wanted = (320.0 + flanges) * 180.0 + 13_440.0;
    assert!((volume - wanted).abs() < 1e-6, "{volume} is not {wanted}");
    // The bottom ends square to the timber, 80 from the face on its axis and 42 to both sides.
    let (along, across) = (
        v(slant.sin(), -slant.cos(), 0.0),
        v(slant.cos(), slant.sin(), 0.0),
    );
    for side in [-42.0, 42.0] {
        let corner = v(1040.0, 0.0, -2.0) + along * 80.0 + across * side;
        assert!(corners.iter().any(|own| own.distance(corner) < 1e-6));
    }
    assert_eq!(model.issues(), []);
}

/// A joist that is sawn along the face has wood behind both cheeks up to 45 degrees, to the left and to the right.
#[test]
fn cheeks_lie_on_a_slanting_timber() {
    for degrees in [10.0_f64, 30.0, 45.0] {
        for (width, hand) in [(80.0, 1.0), (80.0, -1.0), (120.0, 1.0), (120.0, -1.0)] {
            let slant = degrees.to_radians() * hand;
            let mut model = Model::new();
            let host = header(&mut model);
            let along = v(slant.sin(), -slant.cos(), 0.0);
            let across = DVec3::Z.cross(along);
            let start = v(1040.0, 0.0, 0.0) - across * (width / 2.0);
            let frame = Frame::new(start, along, across).unwrap();
            let guest = beam(&mut model, frame, width, 240.0, 2000.0);
            let trim = suggest::trim(&model, guest, host).unwrap();
            model.add_joint(trim).unwrap();
            hang(&mut model, plain(guest, host));
            assert_eq!(model.issues(), [], "{degrees} {width} {hand}");
        }
    }
}

/// Turned by 23 degrees, copied, mirrored, and with a sheet in the place of the header.
#[test]
fn a_hanger_goes_with_its_timbers() {
    let mut model = Model::new();
    let (host, guest) = (header(&mut model), joist(&mut model, 0.0));
    let joint = hang(&mut model, plain(guest, host));
    let (corners, _) = steel(&model, joint);

    let angle = 23_f64.to_radians();
    let mut turned = model.clone();
    let both = [host, guest];
    turned
        .rotate_elements(&both, DVec3::ZERO, DVec3::Z, angle)
        .unwrap();
    let (sin, cos) = angle.sin_cos();
    let turn = |c: &DVec3| v(c.x * cos - c.y * sin, c.x * sin + c.y * cos, c.z);
    let wanted: Vec<DVec3> = corners.iter().map(turn).collect();
    same_corners(&steel(&turned, joint).0, &wanted);

    for (normal, image) in [
        (DVec3::X, v(-1.0, 1.0, 1.0)),
        (DVec3::Y, v(1.0, -1.0, 1.0)),
        (DVec3::Z, v(1.0, 1.0, -1.0)),
    ] {
        let mut mirrored = model.clone();
        let copies = mirrored.mirror_elements(&both, DVec3::ZERO, normal, true);
        copies.unwrap();
        let new = mirrored.joints().last().unwrap().id;
        assert_ne!(new, joint);
        let wanted: Vec<DVec3> = corners.iter().map(|c| *c * image).collect();
        same_corners(&steel(&mirrored, new).0, &wanted);
    }

    // 100 wide and 300 high: three quarters are 225, so 220.
    let mut thicker = model.clone();
    let mut other = thicker.element(guest).unwrap().clone();
    other.kind = Kind::Beam {
        section: Section::Rect {
            width: 100.0,
            height: 300.0,
        },
        length: 2000.0,
    };
    let start = other.frame.origin().x;
    thicker.replace_element(guest, other).unwrap();
    let (low, high) = bounds(&steel(&thicker, joint).0);
    assert!((high.z - 220.0).abs() < 1e-6 && (high.x - low.x - 180.0).abs() < 1e-6);
    assert!((start - 1000.0).abs() < 1e-6);

    // A wall of 100 whose large face lies in the plane y = 0.
    let mut walled = Model::new();
    let wall = Frame::new(v(0.0, 100.0, -500.0), DVec3::X, DVec3::Z).unwrap();
    let outline = Region::rectangle(3000.0, 2000.0).unwrap();
    let wall = Element::panel(wall, outline, 100.0).unwrap();
    let wall = walled.add_element(wall).unwrap();
    let guest = joist(&mut walled, 0.0);
    let joint = hang(&mut walled, plain(guest, wall));
    same_corners(&steel(&walled, joint).0, &corners);
    assert_eq!(walled.issues(), []);
}

#[test]
fn what_does_not_fit_any_more_is_told() {
    type Change = fn(&mut Model, ElementId, ElementId, &mut Hanger);
    let cases: [(Change, &str); 10] = [
        (
            |model, _, guest, _| model.move_elements(&[guest], v(0.0, -12.0, 0.0)).unwrap(),
            "the beam ends 12 mm before the face its hanger is fixed to",
        ),
        (
            |_, _, _, hanger| hanger.width = Some(70.0),
            "the hanger is 70 mm wide inside, the beam 80 mm",
        ),
        (
            |_, _, _, hanger| hanger.width = Some(100.0),
            "the hanger is 100 mm wide inside, the beam 80 mm",
        ),
        // The flanges go from 130 to 310, the header only to 240: 61 %, looked at in ten rows of 18.
        (
            |model, _, guest, _| model.move_elements(&[guest], v(0.0, 0.0, 119.0)).unwrap(),
            "only 70 % of a side of the steel lies on element #1",
        ),
        (
            |model, _, guest, _| {
                let (at, axis) = (v(1040.0, 0.0, 120.0), DVec3::X);
                model.rotate_elements(&[guest], at, axis, 0.09).unwrap();
            },
            "the beam meets the face at a slope; a joist hanger needs it square to that in height",
        ),
        (
            |model, host, _, _| model.move_elements(&[host], v(4000.0, 0.0, 0.0)).unwrap(),
            "the elements no longer meet",
        ),
        (
            |model, _, guest, _| {
                let at = v(1040.0, 0.0, 0.0);
                model.rotate_elements(&[guest], at, DVec3::Z, 0.9).unwrap();
            },
            "the beam stands askew to the face by more than 45 degrees, the most there is a joist hanger for",
        ),
        // Turned about its own axis by half a turn and by a quarter, on which the 80 x 240 lie flat.
        (
            |model, _, guest, _| {
                let at = v(1040.0, 0.0, 120.0);
                let half = std::f64::consts::PI;
                model.rotate_elements(&[guest], at, DVec3::Y, half).unwrap();
            },
            "the bottom of the joist hanger does not point down, so it does not carry the beam",
        ),
        (
            |model, _, guest, _| {
                let at = v(1040.0, 0.0, 120.0);
                let quarter = std::f64::consts::FRAC_PI_2;
                model
                    .rotate_elements(&[guest], at, DVec3::Y, quarter)
                    .unwrap();
            },
            "the bottom of the joist hanger does not point down, so it does not carry the beam",
        ),
        (
            |_, _, _, hanger| hanger.height = Some(250.0),
            "the hanger is 250 mm high, more than the 240 mm of the beam",
        ),
    ];
    for (change, says) in cases {
        let mut model = Model::new();
        let (host, guest) = (header(&mut model), joist(&mut model, 0.0));
        let joint = hang(&mut model, plain(guest, host));
        let mut own = plain(guest, host);
        change(&mut model, host, guest, &mut own);
        model
            .replace_joint(joint, JointParams::Hanger(own))
            .unwrap();
        let issues: Vec<String> = model.issues().iter().map(|i| i.kind.to_string()).collect();
        assert_eq!(issues, [says]);
    }
}

pub(crate) fn bracket(guest: ElementId, host: ElementId) -> Bracket {
    Bracket {
        guest,
        guest_face: Face::YMin,
        host,
        host_face: Face::ZMax,
        leg_guest: 90.0,
        leg_host: 90.0,
        width: 65.0,
        sheet: 2.5,
        count: 1,
        spacing: None,
        offset: 0.0,
        both: false,
        nails: None,
    }
}

/// A sill along X, 100 x 100 with its top at z = 0.
fn sill(model: &mut Model) -> ElementId {
    let frame = Frame::new(v(0.0, 0.0, -100.0), DVec3::X, DVec3::Y).unwrap();
    beam(model, frame, 100.0, 100.0, 3000.0)
}

/// A post of 100 x 60 on the sill, from x = 1000 to 1100 and y = 20 to 80. In front of it and behind it only 20 of the
/// sill are left, so the bracket goes to the left of it, in the middle of its 60: from y = 17.5 to 82.5.
#[test]
fn a_bracket_sits_where_both_legs_have_wood() {
    let mut model = Model::new();
    let host = sill(&mut model);
    let frame = Frame::new(v(1000.0, 20.0, 0.0), DVec3::Z, DVec3::X).unwrap();
    let guest = beam(&mut model, frame, 100.0, 60.0, 2000.0);
    let both = Bracket {
        both: true,
        ..bracket(guest, host)
    };
    for (like, high) in [(bracket(guest, host), 1000.0), (both, 1190.0)] {
        let params = suggest::bracket(&model, like, None).unwrap();
        let joint = model.add_joint(params).unwrap();
        let (corners, volume) = steel(&model, joint);
        // (90 + 90 - 2.5) x 2.5 x 65.
        let count = if like.both { 2.0 } else { 1.0 };
        assert!((volume - count * 28_843.75).abs() < 1e-6, "{volume}");
        let found = bounds(&corners);
        same(found.0, v(910.0, 17.5, 0.0));
        same(found.1, v(high, 82.5, 90.0));
        assert_eq!(model.issues(), []);
        model.remove_joint(joint).unwrap();
    }
    let params = suggest::bracket(&model, bracket(guest, host), None).unwrap();
    model.add_joint(params).unwrap();
    model
        .rotate_elements(&[guest], v(1050.0, 50.0, 0.0), DVec3::Y, 0.1)
        .unwrap();
    let issues: Vec<IssueKind> = model.issues().into_iter().map(|i| i.kind).collect();
    assert_eq!(issues, [IssueKind::FacesNotSquare]);
}

/// A board from x = 1000 to 2000 stands on the sill, its front at y = 60. Four brackets have 250 each. With 300 between them
/// they reach 450 to both sides of the middle, and an offset runs along -Y x Z = -X.
#[test]
fn brackets_stand_in_a_row() {
    let mut model = Model::new();
    let host = sill(&mut model);
    let frame = Frame::new(v(1000.0, 60.0, 0.0), DVec3::X, DVec3::Y).unwrap();
    let guest = beam(&mut model, frame, 40.0, 200.0, 1000.0);
    let row = Bracket {
        count: 4,
        leg_host: 50.0,
        ..bracket(guest, host)
    };
    let shifted = Bracket {
        spacing: Some(300.0),
        offset: 50.0,
        ..row
    };
    for (like, wanted) in [
        (row, [1125.0, 1375.0, 1625.0, 1875.0]),
        (shifted, [1000.0, 1300.0, 1600.0, 1900.0]),
    ] {
        let params = suggest::bracket(&model, like, None).unwrap();
        let joint = model.add_joint(params).unwrap();
        let steel_at = model.fastener_group(joint).unwrap().steel;
        let mut middles: Vec<f64> = steel_at.iter().map(|one| one.frame.origin().x).collect();
        middles.sort_by(f64::total_cmp);
        let off = middles.iter().zip(wanted).map(|(a, b)| (a - b).abs());
        assert!(off.fold(0.0, f64::max) < 1e-6, "{middles:?}");

        let mut mirrored = model.clone();
        let ids = [host, guest];
        mirrored
            .mirror_elements(&ids, DVec3::ZERO, DVec3::X, true)
            .unwrap();
        let new = mirrored.joints().last().unwrap().id;
        let corners = steel(&model, joint).0.into_iter();
        let wanted: Vec<DVec3> = corners.map(|c| c * v(-1.0, 1.0, 1.0)).collect();
        same_corners(&steel(&mirrored, new).0, &wanted);
        model.remove_joint(joint).unwrap();
    }
}
