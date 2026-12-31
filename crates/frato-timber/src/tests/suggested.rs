//! Step joints, dovetails and splices with the measures that the program suggests.

use super::*;

// ---- step joint ----

/// What a joint between a host and a guest must come to, all by hand.
struct Fit {
    model: Model,
    host: ElementId,
    guest: ElementId,
    /// The box in the world that holds the joint, and the size of the sampling cells.
    low: [f64; 3],
    high: [f64; 3],
    cell: f64,
    /// Volume the host loses, the part of it that the guest leaves empty, the guest's blank length.
    lost: f64,
    empty: f64,
    length: f64,
}

/// Wood that is in both parts is wrong anywhere; what the host lost is filled by the guest, less
/// the room that was asked for.
fn assert_fits(name: &str, fit: &Fit) {
    let (host, guest) = (
        fit.model.part(fit.host).unwrap(),
        fit.model.part(fit.guest).unwrap(),
    );
    assert_eq!((&host.issues, &guest.issues), (&vec![], &vec![]), "{name}");
    let frame_of = |id| fit.model.element(id).unwrap().frame;
    let (in_host, in_guest) = (frame_of(fit.host), frame_of(fit.guest));
    let (both, neither) = (Cell::new(0_u32), Cell::new(0_u32));
    let lost = sample(fit.low, fit.high, fit.cell, |p| {
        let local = in_host.point_to_local(p);
        let (here, there) = (
            in_part(&host, local),
            in_part(&guest, in_guest.point_to_local(p)),
        );
        let lost = in_shape(&host.blank, local) && !here;
        both.set(both.get() + u32::from(here && there));
        neither.set(neither.get() + u32::from(lost && !there));
        lost
    });
    let empty = f64::from(neither.get()) * fit.cell.powi(3);
    assert_eq!(both.get(), 0, "{name}: the parts overlap");
    for (what, actual, expected) in [("lost", lost, fit.lost), ("empty", empty, fit.empty)] {
        assert!(
            (actual - expected).abs() <= 0.01 * fit.lost && (expected > 0.0 || actual == 0.0),
            "{name}: {what} is {actual}, by hand {expected}"
        );
    }
    assert!(
        (guest.gross_length() - fit.length).abs() < 1e-6,
        "{name}: length {} instead of {}",
        guest.gross_length(),
        fit.length
    );
}

/// The sill of `framing`, 3000 long.
fn sill(model: &mut Model) -> ElementId {
    let along = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    add(
        model,
        spec([0.0; 3], along.0, along.1, 120.0, 200.0, 3000.0),
    )
}

/// The sill with a strut whose axis meets its top at x = 1500.
fn strut_on_sill(degrees: f64, length: f64) -> (Model, ElementId, ElementId) {
    let mut model = Model::new();
    let sill = sill(&mut model);
    let strut = strut(&mut model, degrees, [1500.0, 60.0, 200.0], length);
    (model, sill, strut)
}

#[test]
fn step_joints_have_the_notches_derived_by_hand() {
    // Side view, angle a, strut 160 high: it covers 160 / sin a of the sill.
    // Toe: triangle under all of it, depth t: t * cover / 2. Its lowest point is t * tan(a / 2)
    // behind the front corner, so the blank ends 80 / tan a + t * tan(a / 2) beyond the axis point.
    // Heel: a right angle at the bottom with the legs t / sin a and t / cos a: t^2 / sin 2a on a
    // stretch of t / (sin a * cos a); the rest of the strut stands on the sill.
    type Case = (&'static str, f64, StepOptions, f64, f64, f64);
    let (toe, heel, double) = (StepKind::Toe, StepKind::Heel, StepKind::Double);
    let cover = |a: f64| 160.0 / a.sin();
    let toe_area = |a: f64, t: f64| t * cover(a) / 2.0;
    let heel_area = |a: f64, t: f64| t * t / (2.0 * a).sin();
    let toe_end = |a: f64, t: f64| 80.0 / a.tan() + t * (a / 2.0).tan();
    let (a45, a60) = (PI / 4.0, PI / 3.0);
    // The gap of 4 takes a strip off the triangle along its long side, 209.71 by 40 across.
    let seat = (cover(a45) - 40.0 * (a45 / 2.0).tan()).hypot(40.0);
    let left = 1.0 - 4.0 / (2.0 * toe_area(a45, 40.0) / seat);
    // Behind a heel of 50 at 45 degrees, 100 of the cover is taken; at 60 degrees 115.47.
    let double_area =
        |a: f64| heel_area(a, 50.0) + 40.0 * (cover(a) - 50.0 / (a.sin() * a.cos())) / 2.0;
    let cases: Vec<Case> = vec![
        // The default depth is a fifth of the sill's 200, the heel of a double step 1.25 of it.
        (
            "toe",
            45.0,
            step_options(toe),
            toe_area(a45, 40.0) * 100.0,
            0.0,
            toe_end(a45, 40.0),
        ),
        (
            "toe 60",
            60.0,
            step_options(toe),
            toe_area(a60, 40.0) * 100.0,
            0.0,
            toe_end(a60, 40.0),
        ),
        (
            "toe, whole width",
            45.0,
            StepOptions {
                full_width: true,
                ..step_options(toe)
            },
            toe_area(a45, 40.0) * 120.0,
            toe_area(a45, 40.0) * 20.0,
            toe_end(a45, 40.0),
        ),
        (
            "toe with a gap under the seat",
            45.0,
            StepOptions {
                gap: 4.0,
                ..step_options(toe)
            },
            toe_area(a45, 40.0) * 100.0,
            toe_area(a45, 40.0) * 100.0 * (1.0 - left * left),
            // The tip moves up the front face, 40 / cos 22.5 long, by the same share.
            toe_end(a45, 40.0) - 40.0 * (1.0 - left) * (a45 / 2.0).tan(),
        ),
        ("heel", 45.0, step_options(heel), 160_000.0, 0.0, 80.0),
        (
            "heel 60, 30 deep, held 4 off the sill",
            60.0,
            StepOptions {
                depth: Some(30.0),
                gap: 4.0,
                ..step_options(heel)
            },
            heel_area(a60, 30.0) * 100.0,
            0.0,
            (80.0 - 4.0 / a60.cos()) / a60.tan(),
        ),
        (
            "double",
            45.0,
            step_options(double),
            double_area(a45) * 100.0,
            0.0,
            toe_end(a45, 40.0),
        ),
        (
            "double 60",
            60.0,
            step_options(double),
            double_area(a60) * 100.0,
            0.0,
            toe_end(a60, 40.0),
        ),
    ];
    // The strut is drawn into the sill, up to it, and short of it.
    let drawn = [1050.0, 1000.0, 970.0].into_iter().cycle();
    for ((name, degrees, options, lost, empty, beyond), drawn) in cases.into_iter().zip(drawn) {
        let (mut model, sill, strut) = strut_on_sill(degrees, 1000.0);
        let mut element = model.element(strut).unwrap().clone();
        if let Kind::Beam { length, .. } = &mut element.kind {
            *length = drawn;
        }
        model.replace_element(strut, element).unwrap();
        let params = suggest::step(&model, strut, sill, options).unwrap();
        model.add_joint(params).unwrap();
        let fit = Fit {
            model,
            host: sill,
            guest: strut,
            low: [1350.0, 0.0, 130.0],
            high: [1650.0, 120.0, 230.0],
            cell: 2.0,
            lost,
            empty,
            length: 1000.0 + beyond,
        };
        assert_fits(&format!("{name}, drawn {drawn}"), &fit);
    }
}

#[test]
fn step_joints_that_cannot_work_are_refused_with_the_reason() {
    let options = step_options(StepKind::Toe);
    let depth = |kind, depth| StepOptions {
        depth: Some(depth),
        ..step_options(kind)
    };
    let refusal = |degrees: f64, options: StepOptions| {
        let (model, sill, strut) = strut_on_sill(degrees, 1000.0);
        suggest::step(&model, strut, sill, options).unwrap_err()
    };
    let too_deep = |degrees, options, expected: f64| match refusal(degrees, options) {
        IssueKind::TooDeep { limit, .. } => near(limit, expected, 1e-9),
        other => panic!("{other:?}"),
    };
    assert_eq!(refusal(0.0, options), IssueKind::ParallelAxes);
    for degrees in [4.0, 9.0, 81.0, 90.0] {
        match refusal(degrees, options) {
            IssueKind::StepAngle { degrees: found } => near(found, degrees, 1e-6),
            other => panic!("{degrees}: {other:?}"),
        }
    }
    // The toe may be as deep as the strut is high, 160; the heel ends where the strut does, at
    // 160 * cos 60 = 80; the sill itself is 200 high.
    too_deep(45.0, depth(StepKind::Toe, 160.0), 160.0);
    too_deep(60.0, depth(StepKind::Heel, 80.0), 80.0);
    too_deep(
        20.0,
        depth(StepKind::Double, 170.0),
        160.0 * 20.0_f64.to_radians().cos(),
    );
    // A heel of 110 takes 220 of the 226.27; the front of the toe leans back by tan 22.5 on the rest.
    let crowded = StepOptions {
        heel_depth: Some(110.0),
        ..depth(StepKind::Double, 20.0)
    };
    let rest = 160.0 * 2.0_f64.sqrt() - 220.0;
    too_deep(45.0, crowded, rest / 22.5_f64.to_radians().tan());
    let (mut model, sill, strut) = strut_on_sill(45.0, 1000.0);
    // At 105 from the end of the sill the front corner, 113.14 ahead of the axis, is off it.
    model
        .move_elements(&[strut], v([-1395.0, 0.0, 0.0]))
        .unwrap();
    assert_eq!(
        suggest::step(&model, strut, sill, options),
        Err(IssueKind::NoBearingWood)
    );
    // A strut turned about its own axis does not stand flat in the notch.
    let (mut model, sill, strut) = strut_on_sill(45.0, 1000.0);
    let axis = model.element(strut).unwrap().frame.x();
    model
        .rotate_elements(&[strut], v([1500.0, 60.0, 200.0]), axis, 0.2)
        .unwrap();
    assert_eq!(
        suggest::step(&model, strut, sill, options),
        Err(IssueKind::Askew)
    );
}

// ---- dovetail ----

/// The sill with a joist that ends in the middle of its side at x = 1500, its top at `top`.
fn joist_at_sill(degrees: f64, top: f64) -> (Model, ElementId, ElementId) {
    let mut model = Model::new();
    let sill = sill(&mut model);
    let joist = joist(&mut model, degrees, [1500.0, 120.0, top], 1000.0);
    (model, sill, joist)
}

#[test]
fn a_dovetail_fills_its_mortise_which_is_open_to_the_top() {
    // By default the tip is 70 wide (70 percent of 100) and the dovetail 120 high (3/4 of 160). The
    // neck is 2 * 30 * tan 15 narrower than the tip.
    let (t, c) = (15.0_f64.to_radians().tan(), 15.0_f64.to_radians().cos());
    let neck = 70.0 - 60.0 * t;
    let plan = 30.0 * (neck + 70.0) / 2.0;
    // With a clearance of 2 it is 32 deep, and each flank moves out by 2 / cos 15.
    let roomy = 32.0 * (neck + 4.0 / c + 32.0 * t);
    // At 60 degrees the face turns about the middle of the neck. By k = cot 60 for each mm to the
    // side it takes a triangle from one half and gives a smaller one to the other.
    let turned = |degrees: f64| {
        let k = 1.0 / degrees.to_radians().tan();
        120.0 * (plan - (neck / 2.0).powi(2) * t * k * k / (1.0 - (t * k).powi(2)))
    };
    // At 55 degrees the far edge of the shoulder lies 50 * cot 55 = 35.01 beyond the axis, more than the 30
    // of the dovetail: the joist has to be that long, and its tip still ends at 30.
    let toe = 50.0 / 55.0_f64.to_radians().tan();
    let cases = [
        ("square", 90.0, 200.0, 0.0, plan * 120.0, 0.0),
        (
            "roomy",
            90.0,
            200.0,
            2.0,
            roomy * 120.0,
            (roomy - plan) * 120.0,
        ),
        // The mortise of a lower joist stays open above it.
        ("lower", 90.0, 170.0, 0.0, plan * 150.0, plan * 30.0),
        ("turned", 60.0, 200.0, 0.0, turned(60.0), 0.0),
        ("toe beyond the tip", 55.0, 200.0, 0.0, turned(55.0), 0.0),
        ("turned the other way", 120.0, 200.0, 0.0, turned(60.0), 0.0),
    ];
    for (name, degrees, top, clearance, lost, empty) in cases {
        let (mut model, host, guest) = joist_at_sill(degrees, top);
        let options = DovetailOptions {
            clearance,
            ..dovetail_options()
        };
        let params = suggest::dovetail(&model, guest, host, options).unwrap();
        model.add_joint(params).unwrap();
        let fit = Fit {
            model,
            host,
            guest,
            low: [1440.0, 70.0, 40.0],
            high: [1560.0, 130.0, 210.0],
            cell: 1.25,
            lost,
            empty,
            length: if degrees < 56.0 { 1000.0 + toe } else { 1030.0 },
        };
        assert_fits(name, &fit);
    }
}

#[test]
fn dovetails_that_cannot_work_are_refused_with_the_reason() {
    let base = dovetail_options();
    let with = |change: &dyn Fn(&mut DovetailOptions)| {
        let mut options = base;
        change(&mut options);
        options
    };
    let outside = IssueKind::TenonOutsideSection;
    let cases = [
        (
            "wider than the joist",
            90.0,
            200.0,
            with(&|o| o.width = Some(101.0)),
            outside.clone(),
        ),
        (
            "higher than the joist",
            90.0,
            200.0,
            with(&|o| o.height = Some(161.0)),
            outside.clone(),
        ),
        // The flanks meet before they reach the sill: 40 - 2 * 30 * tan 45 is below zero.
        (
            "without a neck",
            90.0,
            200.0,
            with(&|o| (o.width, o.flank) = (Some(40.0), PI / 4.0)),
            outside,
        ),
        (
            "through the sill",
            90.0,
            200.0,
            with(&|o| (o.length, o.clearance) = (118.0, 3.0)),
            IssueKind::TooDeep {
                depth: 121.0,
                limit: 120.0,
            },
        ),
        // The foot, 120 below the top of the joist, is level with the underside of the sill.
        ("nothing below", 90.0, 120.0, base, IssueKind::NoBearingWood),
        ("too slanted", 20.0, 200.0, base, IssueKind::AngleTooSteep),
        // The tip, 70 wide, has to lie 1 mm deep at both corners: at 45 degrees half of it is less than 30 - 1.4.
        (
            "too wide at 45 degrees",
            45.0,
            200.0,
            base,
            IssueKind::DovetailTooWide {
                width: 50.0,
                length: 30.0,
            },
        ),
        // At 35 degrees that is (30 sin 35 - 1) / cos 35 = 19.8, less than a sixth of the joist, and 26.8 with 40.
        (
            "too wide at 35 degrees",
            35.0,
            200.0,
            base,
            IssueKind::DovetailTooWide {
                width: 50.0,
                length: 40.0,
            },
        ),
        ("above the sill", 90.0, 500.0, base, IssueKind::DoNotMeet),
    ];
    for (name, degrees, top, options, expected) in cases {
        let (model, host, guest) = joist_at_sill(degrees, top);
        let found = suggest::dovetail(&model, guest, host, options);
        assert_eq!(found, Err(expected), "{name}");
    }
    // A joist that slopes cannot come in from straight above.
    let (mut model, host, guest) = joist_at_sill(90.0, 200.0);
    model
        .rotate_elements(&[guest], v([1500.0, 120.0, 120.0]), DVec3::X, 0.2)
        .unwrap();
    assert_eq!(
        suggest::dovetail(&model, guest, host, base),
        Err(IssueKind::Askew)
    );
}

// ---- splice ----

/// Two beams 100 x 200 x 1000 along X, the second one `gap` behind the first and, if `turned`, drawn
/// from its far end.
fn two_in_line(gap: f64, turned: bool) -> (Model, ElementId, ElementId) {
    let mut model = Model::new();
    let beam = |x: f64, sign: f64| {
        let side = 50.0 * (1.0 - sign);
        let (along, across) = ([sign, 0.0, 0.0], [0.0, sign, 0.0]);
        spec([x, side, 0.0], along, across, 100.0, 200.0, 1000.0)
    };
    let first = add(&mut model, beam(0.0, 1.0));
    let second = if turned {
        beam(2000.0 + gap, -1.0)
    } else {
        beam(1000.0 + gap, 1.0)
    };
    let second = add(&mut model, second);
    (model, first, second)
}

#[test]
fn spliced_beams_share_the_overlap() {
    // 400 of overlap, 100 wide and 200 high: every kind takes half of it, 4 000 000, from each beam.
    // The clearance of 20 lies in front of the tip of the second one, as high as that tip is: 100,
    // a sixth of 200, or half of 200 and of the hook.
    let half = 400.0 * 100.0 * 200.0 / 2.0;
    let sixth = 200.0 / 6.0;
    let (lap, scarf, hooked) = (SpliceKind::HalfLap, SpliceKind::Scarf, SpliceKind::Hooked);
    let room = |tip: f64| 20.0 * 100.0 * tip;
    let cases = [
        ("touching", 0.0, false, lap, 0.0, half, 1200.0),
        ("turned", 0.0, true, scarf, 0.0, half, 1200.0),
        ("apart", 60.0, false, hooked, 0.0, half, 1230.0),
        ("overlapping", -100.0, true, lap, 0.0, half, 1150.0),
        // Beams that lap by 500 are cut back by 50 each; blanks are sawn as long as drawn.
        ("too long", -500.0, false, scarf, 0.0, half + 1.0e6, 1000.0),
        ("roomy lap", 0.0, false, lap, room(100.0), half, 1200.0),
        ("roomy scarf", 0.0, false, scarf, room(sixth), half, 1200.0),
        (
            "roomy hook",
            0.0,
            true,
            hooked,
            room((200.0 + sixth) / 2.0),
            half,
            1200.0,
        ),
    ];
    for (name, gap, turned, kind, empty, lost, length) in cases {
        let (mut model, host, guest) = two_in_line(gap, turned);
        let clearance = if empty > 0.0 { 20.0 } else { 0.0 };
        let params = suggest::splice(&model, host, guest, splice_options(kind, clearance)).unwrap();
        let JointParams::Splice(found) = &params else {
            panic!("{name}: {params:?}");
        };
        assert_eq!((found.first_end, found.open), (End::End, Face::ZMax));
        model.add_joint(params).unwrap();
        let middle = 1000.0 + gap / 2.0;
        let fit = Fit {
            model,
            host,
            guest,
            low: [middle - 250.0, -10.0, -10.0],
            high: [middle + 250.0, 110.0, 210.0],
            cell: 5.0,
            lost: lost + empty,
            empty,
            length,
        };
        assert_fits(name, &fit);
    }
}

#[test]
fn splices_that_cannot_work_are_refused_with_the_reason() {
    let move_by = |by: [f64; 3]| {
        let (mut model, first, second) = two_in_line(0.0, false);
        model.move_elements(&[second], v(by)).unwrap();
        (model, first, second)
    };
    let mut higher = Model::new();
    let along = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let ends = [(0.0, 200.0), (1000.0, 202.0)].map(|(x, height)| {
        let beam = spec([x, 0.0, 0.0], along.0, along.1, 100.0, height, 1000.0);
        add(&mut higher, beam)
    });
    let mut bent = two_in_line(0.0, false);
    bent.0
        .rotate_elements(&[bent.2], v([1000.0, 50.0, 100.0]), DVec3::Y, 0.01)
        .unwrap();
    let cases = [
        (
            "beside",
            move_by([0.0, 2.0, 0.0]),
            400.0,
            IssueKind::NotInLine,
        ),
        (
            "another section",
            (higher, ends[0], ends[1]),
            400.0,
            IssueKind::NotInLine,
        ),
        ("bent", bent, 400.0, IssueKind::NotInLine),
        // Each would have to grow by (1700 + 400) / 2.
        (
            "too far",
            move_by([1700.0, 0.0, 0.0]),
            400.0,
            IssueKind::FarFromEnd,
        ),
        // Half of 1990 and the clearance of 10 reach beyond the far end of either beam.
        (
            "longer than the beams",
            move_by([0.0; 3]),
            1990.0,
            IssueKind::CutsAwayPart,
        ),
    ];
    for (name, (model, first, second), length, expected) in cases {
        let options = SpliceOptions {
            length: Some(length),
            ..splice_options(SpliceKind::HalfLap, 10.0)
        };
        assert_eq!(
            suggest::splice(&model, first, second, options),
            Err(expected),
            "{name}"
        );
    }
}

// ---- bridle joint ----

/// A lying timber along X that ends `to` behind the axis of one along Y, which ends `past` behind the axis of the
/// first; both 1000 long up to there. The sections are across times up; the second one starts at `raised`.
fn corner(
    (first, to): ([f64; 2], f64),
    (second, past, raised): ([f64; 2], f64, f64),
) -> (Model, ElementId, ElementId) {
    let mut model = Model::new();
    let along_x = spec(
        [-1000.0, -first[0] / 2.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        first[0],
        first[1],
        1000.0 + to,
    );
    // Drawn from the corner, so that the joint is at its start.
    let along_y = spec(
        [-second[0] / 2.0, past, raised],
        [0.0, -1.0, 0.0],
        [1.0, 0.0, 0.0],
        second[0],
        second[1],
        1000.0 + past,
    );
    let (a, b) = (add(&mut model, along_x), add(&mut model, along_y));
    (model, a, b)
}

/// Two rafters 90 x 200 at 30 degrees whose axes meet at their ends in the origin.
fn rafters() -> (Model, ElementId, ElementId) {
    let mut model = Model::new();
    let (s, c) = PITCH.sin_cos();
    let rafter = |sign: f64| {
        let (along, across) = (DVec3::new(sign * c, 0.0, s), DVec3::Y * sign);
        let up = along.cross(across);
        let origin = -along * 1000.0 - across * 45.0 - up * 100.0;
        spec(
            origin.into(),
            along.into(),
            across.into(),
            90.0,
            200.0,
            1000.0,
        )
    };
    let (a, b) = (add(&mut model, rafter(1.0)), add(&mut model, rafter(-1.0)));
    (model, a, b)
}

fn bridle_options(thickness: Option<f64>, clearance: f64) -> BridleOptions {
    BridleOptions {
        thickness,
        clearance,
    }
}

/// The rafters with their joint.
pub(super) fn bridled() -> Model {
    let (mut model, first, second) = rafters();
    let options = bridle_options(None, 1.0);
    let params = suggest::bridle(&model, first, second, options).unwrap();
    model.add_joint(params).unwrap();
    model
}

#[test]
fn a_bridle_joint_fills_its_slot() {
    // At the ridge the wood that both have in common is a rhombus of 200 x 200 / sin 60 seen from the side. The blank of
    // each rafter ends square, 200 cos 30 behind the axis; the triangle above the far side of the other goes there.
    let rhombus = 200.0 * 200.0 / (PI / 3.0).sin();
    let above = 200.0 * 200.0 / (PI / 3.0).tan() / 2.0 * 90.0;
    let tenon = 50.0 * 120.0 * 120.0;
    let slot = 70.0 * 120.0 * 130.0;
    let square = [120.0, 150.0];
    let cases = [
        (
            "corner",
            corner((square, 0.0), (square, 0.0, 0.0)),
            (0.0, 50.0),
            [tenon, 0.0, 1060.0],
        ),
        (
            "with clearance",
            corner((square, 0.0), (square, 0.0, 0.0)),
            (10.0, 50.0),
            [slot, slot - tenon, 1060.0],
        ),
        // In common is what lies between 30 and 150, so the tenon is there from 70 to 110. The first one is drawn 20
        // too long, the second 300 too short.
        (
            "two sections",
            corner(([120.0, 150.0], 100.0), ([160.0, 180.0], -300.0, 30.0)),
            (0.0, 40.0),
            [40.0 * 160.0 * 120.0, 0.0, 1100.0],
        ),
        (
            "ridge",
            rafters(),
            (0.0, 30.0),
            [30.0 * rhombus + above, above, 1000.0 + 200.0 * PITCH.cos()],
        ),
    ];
    for (name, (mut model, first, second), (clearance, thickness), [lost, empty, length]) in cases {
        let options = bridle_options(None, clearance);
        let params = suggest::bridle(&model, first, second, options).unwrap();
        let JointParams::Bridle(found) = &params else {
            panic!("{name}: {params:?}");
        };
        assert!((found.thickness - thickness).abs() < 1e-9, "{name}");
        assert!(model.meets_at_ends(found), "{name}");
        model.add_joint(params).unwrap();
        let is_ridge = name == "ridge";
        let (low, high) = if is_ridge {
            ([-250.0, -50.0, -250.0], [250.0, 50.0, 250.0])
        } else {
            ([-200.0, -200.0, -10.0], [200.0, 200.0, 220.0])
        };
        let fit = Fit {
            model,
            host: second,
            guest: first,
            low,
            high,
            cell: if is_ridge { 4.0 } else { 10.0 },
            lost,
            empty,
            length,
        };
        assert_fits(name, &fit);
    }
}

#[test]
fn bridle_joints_that_cannot_work_are_refused_with_the_reason() {
    let square = [120.0, 150.0];
    let plain = || corner((square, 0.0), (square, 0.0, 0.0));
    let turned = |axis: DVec3, angle: f64| {
        let (mut model, first, second) = plain();
        let end = v([0.0, 0.0, 75.0]);
        model.rotate_elements(&[second], end, axis, angle).unwrap();
        (model, first, second)
    };
    let raised = |by: f64| corner((square, 0.0), (square, 0.0, by));
    let mut too_far = plain();
    let away = v([0.0, -1100.0, 0.0]);
    too_far.0.move_elements(&[too_far.2], away).unwrap();
    let cases = [
        (
            "one line",
            turned(DVec3::Z, PI / 2.0),
            None,
            IssueKind::ParallelAxes,
        ),
        (
            "5 degrees",
            turned(DVec3::Z, PI / 2.0 - 0.09),
            None,
            IssueKind::AngleTooSteep,
        ),
        ("leaning", turned(DVec3::Y, 0.1), None, IssueKind::Askew),
        (
            "one above the other",
            raised(150.0),
            None,
            IssueKind::NoOverlap,
        ),
        (
            "no cheeks",
            plain(),
            Some(150.0),
            IssueKind::TenonOutsideSection,
        ),
        ("too far", too_far, None, IssueKind::FarFromEnd),
    ];
    for (name, (model, first, second), thickness, expected) in cases {
        assert_eq!(
            suggest::bridle(&model, first, second, bridle_options(thickness, 0.0)),
            Err(expected),
            "{name}"
        );
    }
    // The second goes on for 300 behind the first: the joint would saw that off.
    let (model, first, second) = corner((square, 0.0), (square, 300.0, 0.0));
    let params = suggest::bridle(&model, first, second, bridle_options(None, 0.0)).unwrap();
    assert!(matches!(params, JointParams::Bridle(p) if !model.meets_at_ends(&p)));
}
