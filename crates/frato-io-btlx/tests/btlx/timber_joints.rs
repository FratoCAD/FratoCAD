//! The joints of a carpenter's frame: braces with tenons, rafters on purlins, step joints, dovetails,
//! splices and bridle joints. Each is built with its parts turned to all four sides and with both of their ends
//! at the joint; the wood is the same every time, so one volume derived by hand holds for all.

use super::*;

/// How the local frames of the parts lie in the wood: quarter turns about the length, and whether
/// they run the other way.
#[derive(Debug, Clone, Copy)]
struct Lying {
    quarter: u8,
    back: bool,
}

const LYINGS: [Lying; 8] = {
    let mut all = [Lying {
        quarter: 0,
        back: false,
    }; 8];
    let mut i = 0;
    while i < 8 {
        all[i] = Lying {
            quarter: (i % 4) as u8,
            back: i >= 4,
        };
        i += 1;
    }
    all
};

/// A timber by its wood: the middle of the section at one end, the way it runs from there, the
/// upper side, the extent across and upwards.
struct Timber {
    from: DVec3,
    along: DVec3,
    up: DVec3,
    across: f64,
    high: f64,
    length: f64,
}

struct Placed {
    id: ElementId,
    frame: Frame,
}

impl Placed {
    /// The face that looks in the given direction.
    fn face(&self, way: DVec3) -> Face {
        let f = &self.frame;
        [
            (f.x(), Face::XMax),
            (-f.x(), Face::XMin),
            (f.y(), Face::YMax),
            (-f.y(), Face::YMin),
            (f.z(), Face::ZMax),
            (-f.z(), Face::ZMin),
        ]
        .into_iter()
        .find(|(normal, _)| normal.dot(way) > 0.99)
        .unwrap()
        .1
    }
}

impl Timber {
    fn put(&self, model: &mut Model, lying: Lying) -> Placed {
        let (from, x) = if lying.back {
            (self.from + self.along * self.length, -self.along)
        } else {
            (self.from, self.along)
        };
        let mut y = self.up.cross(x);
        for _ in 0..lying.quarter {
            y = x.cross(y);
        }
        let z = x.cross(y);
        let upright = z.dot(self.up).abs() > 0.5;
        let (width, height) = if upright {
            (self.across, self.high)
        } else {
            (self.high, self.across)
        };
        let origin = from - y * (width / 2.0) - z * (height / 2.0);
        let frame = Frame::new(origin, x, y).unwrap();
        Placed {
            id: beam(model, frame, width, height, self.length),
            frame,
        }
    }

    /// The end that is far from `from`.
    fn far_end(lying: Lying) -> End {
        if lying.back { End::Start } else { End::End }
    }
}

/// A sill along X, 120 wide, 160 high and 2000 long, its top at z = 0.
fn sill(model: &mut Model, lying: Lying) -> Placed {
    Timber {
        from: v([0.0, 60.0, -80.0]),
        along: DVec3::X,
        up: DVec3::Z,
        across: 120.0,
        high: 160.0,
        length: 2000.0,
    }
    .put(model, lying)
}

/// A strut `across` wide and `high` high that comes down on the sill at (1000, 60) under `degrees`
/// and pushes towards +X. Its axis is 600 long down to the top of the sill.
fn strut(degrees: f64, across: f64, high: f64) -> Timber {
    let (s, c) = degrees.to_radians().sin_cos();
    let along = DVec3::new(c, 0.0, -s);
    Timber {
        from: v([1000.0, 60.0, 0.0]) - along * 600.0,
        along,
        up: DVec3::new(s, 0.0, c),
        across,
        high,
        length: 600.0,
    }
}

/// A brace at 45 degrees: tenon 40 x 60, 50 long, 5 above the middle and 10 to the side, play 1.
fn brace(lying: Lying) -> Model {
    tenoned(lying, 50.0, TenonDirection::Axis, TenonShape::Square)
}

/// The same, 60 long and square to the sill.
fn square_brace(lying: Lying) -> Model {
    tenoned(lying, 60.0, TenonDirection::Square, TenonShape::Square)
}

/// The same, 50 deep with a level mortise.
fn level_brace(lying: Lying) -> Model {
    tenoned(lying, 50.0, TenonDirection::Flat, TenonShape::Square)
}

/// The same with round edges, which make it stand square without being told to.
fn round_brace(lying: Lying) -> Model {
    tenoned(lying, 60.0, TenonDirection::Axis, TenonShape::Radius(10.0))
}

fn tenoned(lying: Lying, length: f64, direction: TenonDirection, shape: TenonShape) -> Model {
    let mut model = Model::new();
    let host = sill(&mut model, lying);
    let timber = strut(45.0, 100.0, 100.0);
    let guest = timber.put(&mut model, lying);
    let (y, z) = (guest.frame.y(), guest.frame.z());
    let moved = timber.up * 5.0 + DVec3::Y * 10.0;
    let upright = z.dot(timber.up).abs() > 0.5;
    let (thickness, width) = if upright { (40.0, 60.0) } else { (60.0, 40.0) };
    let tenon = Tenon {
        guest: guest.id,
        guest_end: Timber::far_end(lying),
        host: host.id,
        host_face: host.face(DVec3::Z),
        thickness,
        width,
        length,
        offset_y: moved.dot(y),
        offset_z: moved.dot(z),
        play: 1.0,
        direction,
        shape,
    };
    model.add_joint(JointParams::Tenon(tenon)).unwrap();
    model
}

fn step(kind: StepKind, gap: f64, full_width: bool) -> impl Fn(Lying) -> Model {
    move |lying| {
        let mut model = Model::new();
        let host = sill(&mut model, lying);
        let guest = strut(45.0, 100.0, 140.0).put(&mut model, lying);
        let step = Step {
            guest: guest.id,
            guest_end: Timber::far_end(lying),
            host: host.id,
            host_face: host.face(DVec3::Z),
            kind,
            depth: if kind == StepKind::Double { 24.0 } else { 30.0 },
            heel_depth: (kind == StepKind::Double).then_some(30.0),
            gap,
            full_width,
        };
        model.add_joint(JointParams::Step(step)).unwrap();
        model
    }
}

/// A joist, 100 wide and 160 high, hung into the side of the sill, level with its top. The dovetail
/// is 80 wide at its tip, 40 long, 120 high, its flanks stand off by 10 degrees. Seen from above the joist is
/// `turned` by so many degrees from square; its axis is 600 long to the side of the sill.
fn dovetail(turned: f64, clearance: f64) -> impl Fn(Lying) -> Model {
    move |lying| {
        let mut model = Model::new();
        let host = sill(&mut model, lying);
        let (sin, cos) = turned.to_radians().sin_cos();
        let along = v([sin, cos, 0.0]);
        let guest = Timber {
            from: v([1000.0, 0.0, -80.0]) - along * 600.0,
            along,
            up: DVec3::Z,
            across: 100.0,
            high: 160.0,
            length: 600.0,
        }
        .put(&mut model, lying);
        let dovetail = Dovetail {
            guest: guest.id,
            guest_end: Timber::far_end(lying),
            host: host.id,
            host_face: host.face(DVec3::NEG_Y),
            entry: host.face(DVec3::Z),
            length: 40.0,
            width: 80.0,
            height: 120.0,
            flank: 10f64.to_radians(),
            clearance,
        };
        model.add_joint(JointParams::Dovetail(dovetail)).unwrap();
        model
    }
}

/// A rafter, 80 x 160 and 3000 long, at `pitch` degrees. The purlin, 120 wide, runs along Y; the
/// rafter crosses it at `turned` degrees from square. In the middle of the rafter the notch is `depth`
/// deep, 1000 from its foot.
fn rafter(pitch: f64, turned: f64, depth: f64) -> impl Fn(Lying) -> Model {
    move |lying| {
        let mut model = Model::new();
        let (s, c) = pitch.to_radians().sin_cos();
        let plan = turned.to_radians();
        let ahead = DVec3::new(plan.cos(), plan.sin(), 0.0);
        let timber = Timber {
            from: DVec3::ZERO,
            along: ahead * c + DVec3::Z * s,
            up: DVec3::Z * c - ahead * s,
            across: 80.0,
            high: 160.0,
            length: 3000.0,
        };
        let rafter = timber.put(&mut model, lying);
        let edge = timber.along * 1000.0 - timber.up * (80.0 - depth);
        let purlin = Timber {
            from: edge + v([60.0, -500.0, -80.0]),
            along: DVec3::Y,
            up: DVec3::Z,
            across: 120.0,
            high: 160.0,
            length: 1000.0,
        }
        .put(&mut model, lying);
        let notch = Birdsmouth {
            rafter: rafter.id,
            purlin: purlin.id,
            seat: purlin.face(DVec3::Z),
            heel: purlin.face(DVec3::NEG_X),
            max_depth: None,
        };
        model.add_joint(JointParams::Birdsmouth(notch)).unwrap();
        model
    }
}

/// Two beams, 80 wide, 160 high and 1500 long, 20 apart, with 300 of overlap and 1 of clearance. With room the blunt ends and
/// the hook are 30 high, 4 are between the faces and, if there is a hook, 20 at it.
fn splice(kind: SpliceKind, has_room: bool) -> impl Fn(Lying) -> Model {
    move |lying| {
        let mut model = Model::new();
        let at = |x: f64| Timber {
            from: v([x, 0.0, 0.0]),
            along: DVec3::X,
            up: DVec3::Z,
            across: 80.0,
            high: 160.0,
            length: 1500.0,
        };
        let first = at(0.0).put(&mut model, lying);
        let second = at(1520.0).put(&mut model, lying);
        let far = Timber::far_end(lying);
        let splice = Splice {
            first: first.id,
            first_end: far,
            second: second.id,
            second_end: if far == End::End {
                End::Start
            } else {
                End::End
            },
            open: first.face(DVec3::Z),
            kind,
            length: 300.0,
            clearance: 1.0,
            step: has_room.then_some(30.0),
            face_clearance: if has_room { 4.0 } else { 0.0 },
            wedge: if has_room && kind.has_hook() {
                20.0
            } else {
                0.0
            },
        };
        model.add_joint(JointParams::Splice(splice)).unwrap();
        model
    }
}

/// Two rafters of this pitch in degrees, 80 wide and 160 high, whose axes are 1500 long to where they meet, with a tenon
/// of 26 and 1 of clearance.
fn bridle(pitch: f64) -> impl Fn(Lying) -> Model {
    move |lying| {
        let mut model = Model::new();
        let (s, c) = pitch.to_radians().sin_cos();
        let [first, second] = [1.0, -1.0].map(|side| {
            let along = v([side * c, 0.0, s]);
            let rafter = Timber {
                from: along * -1500.0,
                along,
                up: v([-side * s, 0.0, c]),
                across: 80.0,
                high: 160.0,
                length: 1500.0,
            };
            rafter.put(&mut model, lying).id
        });
        let end = Timber::far_end(lying);
        let bridle = Bridle {
            first,
            first_end: end,
            second,
            second_end: end,
            thickness: 26.0,
            clearance: 1.0,
        };
        model.add_joint(JointParams::Bridle(bridle)).unwrap();
        model
    }
}

/// A bar, 60 x 60, goes through the sill from side to side, askew in plan and in elevation.
fn slanting_bar(lying: Lying) -> Model {
    let mut model = Model::new();
    let host = sill(&mut model, lying);
    let along = v([0.3, 1.0, 0.2]).normalize();
    let guest = Timber {
        from: v([1000.0, 60.0, -80.0]) - along * 400.0,
        along,
        up: DVec3::Z.reject_from_normalized(along).normalize(),
        across: 60.0,
        high: 60.0,
        length: 800.0,
    }
    .put(&mut model, lying);
    let notch = Notch {
        hosts: vec![host.id],
        guests: vec![guest.id],
        clearance: 0.0,
    };
    model.add_joint(JointParams::Notch(notch)).unwrap();
    model
}

type Scene = Box<dyn Fn(Lying) -> Model>;
type Kinds = &'static [(&'static str, usize)];

/// The sill with 20 off its top and both edges there broken: 30 across by 50 down at one side, 40 by
/// 30 at the other. From a second one only the lower corner stays, 60 across and 80 high.
fn bevels(lying: Lying) -> Model {
    let mut model = Model::new();
    let (first, second) = (sill(&mut model, lying), sill(&mut model, lying));
    let inside = [1000.0, 10.0, -150.0];
    for (part, point, normal) in [
        (&first, [0.0, 60.0, -20.0], [0.0, 0.0, 1.0]),
        (&first, [0.0, 120.0, -70.0], [0.0, 50.0, 30.0]),
        (&first, [0.0, 0.0, -50.0], [0.0, -30.0, 40.0]),
        (&second, [0.0, 60.0, -160.0], [0.0, 80.0, 60.0]),
    ] {
        let cut = PlaneCut {
            element: part.id,
            point: part.frame.point_to_local(v(point)),
            normal: part.frame.vector_to_local(v(normal)),
            keep: part.frame.point_to_local(v(inside)),
        };
        model.add_joint(JointParams::PlaneCut(cut)).unwrap();
    }
    model
}

/// Two sills with notches in their tops that no other timber fills: a birdsmouth from x = 1000 to
/// 1120, 40 deep at 1090, and a corner 40 deep from x = 900 to 1100 and from y = 30 to the side,
/// whose first wall leans in by 0.2 and whose long one leans out by 0.3 for each 1 of height.
fn recesses(lying: Lying) -> Model {
    let mut model = Model::new();
    let rows: [&[([f64; 3], [f64; 3])]; 2] = [
        &[
            ([1000.0, 0.0, 0.0], [40.0, 0.0, 90.0]),
            ([1120.0, 0.0, 0.0], [-40.0, 0.0, 30.0]),
        ],
        &[
            ([0.0, 0.0, -40.0], [0.0, 0.0, 1.0]),
            ([900.0, 0.0, -40.0], [1.0, 0.0, -0.2]),
            ([1100.0, 0.0, -40.0], [-1.0, 0.0, 0.0]),
            ([0.0, 30.0, -40.0], [0.0, 1.0, 0.3]),
        ],
    ];
    for sides in rows {
        let part = sill(&mut model, lying);
        let sides = sides.iter().map(|(point, away)| RecessSide {
            point: part.frame.point_to_local(v(*point)),
            away: part.frame.vector_to_local(v(*away)),
        });
        let recess = Recess {
            element: part.id,
            sides: sides.collect(),
            counted: None,
        };
        model.add_joint(JointParams::Recess(recess)).unwrap();
    }
    model
}

/// One of each for the check against the schema.
pub(super) fn samples() -> Vec<(&'static str, Model)> {
    let lying = LYINGS[6];
    vec![
        ("brace", brace(lying)),
        ("square-brace", square_brace(lying)),
        ("round-brace", round_brace(lying)),
        ("level-brace", level_brace(lying)),
        ("step-toe", step(StepKind::Toe, 2.0, true)(lying)),
        ("step-heel", step(StepKind::Heel, 0.0, false)(lying)),
        ("step-double", step(StepKind::Double, 0.0, false)(lying)),
        ("dovetail", dovetail(0.0, 1.5)(lying)),
        ("rafter", rafter(30.0, 0.0, 30.0)(lying)),
        ("hip-rafter", rafter(30.0, 45.0, 40.0)(lying)),
        ("flat-rafter", rafter(5.0, 0.0, 40.0)(lying)),
        ("flat-hip-rafter", rafter(5.0, 45.0, 40.0)(lying)),
        ("hooked-splice", splice(SpliceKind::Hooked, false)(lying)),
        ("slanting-splice", splice(SpliceKind::Scarf, false)(lying)),
        ("bridle", bridle(30.0)(lying)),
        ("slanting-bar", slanting_bar(lying)),
        ("bevels", bevels(lying)),
        ("recesses", recesses(lying)),
    ]
}

/// Checks the scene in every lying as drawn, and in one of them turned and mirrored.
fn check(name: &str, build: &Scene, volumes: [Option<f64>; 2], kinds: Kinds) {
    for lying in LYINGS {
        let what = format!("{name} {lying:?}");
        let model = build(lying);
        let exported = export(&model);
        assert!(exported.notes.is_empty(), "{what}: {:?}", exported.notes);
        let wanted: Vec<(String, usize)> =
            kinds.iter().map(|(k, n)| ((*k).to_owned(), *n)).collect();
        assert_eq!(kinds_of(&exported), wanted, "{what}: processings written");
        let found = assert_same_solids(&model, &exported, &what);
        assert_eq!(found.len(), volumes.len(), "{what}");
        for ((id, volume), by_hand) in found.into_iter().zip(volumes) {
            let is_right = by_hand.is_none_or(|by_hand| close(volume, by_hand, 1e-6, 1e-3));
            assert!(is_right, "{what} #{id}: {volume}, by hand {by_hand:?}");
        }
    }
    let moved = ["turned", "mirrored"];
    check_ways(&moved, name, || build(LYINGS[6]), 0, kinds);
}

const SILL: f64 = 120.0 * 160.0 * 2000.0;

/// The tenon is 60 √2 = 84.853 long at the shoulder and 50 less at its end. With a play of 1 its mortise is √2 + 1 longer at the
/// face and 51 less at the floor, which is level: a pocket with only its heel aslant, 180 - 45 degrees from floor to wall.
#[test]
fn a_brace_with_a_level_mortise() {
    let long = 60.0 * 2f64.sqrt();
    let mouth = long + 1.0 + 2f64.sqrt();
    check(
        "level brace",
        &(Box::new(level_brace) as Scene),
        [
            Some(SILL - 42.0 * 51.0 * (mouth - 25.5)),
            Some(100.0 * 100.0 * 600.0 + 40.0 * 50.0 * (long - 25.0)),
        ],
        &[
            ("DoubleCut", 1),
            ("JackRafterCut", 1),
            ("Lap", 2),
            ("Pocket", 2),
        ],
    );
    let exported = export(&level_brace(LYINGS[0]));
    let parts = exported.root.kid("Project").kid("Parts");
    let host = parts.all("Part").find(|p| p.a("Length") == "2000").unwrap();
    let mortise = host.kid("Processings").kid("Pocket");
    let floor = mouth - 51.0;
    for (name, by_hand) in [
        ("StartDepth", 51.0),
        ("Length", floor),
        ("Width", 42.0),
        ("Inclination", 0.0),
        ("Slope", 0.0),
    ] {
        assert!((mortise.f(name) - by_hand).abs() < 1e-3, "{name}");
    }
    let mut tilts = ["TiltRefSide", "TiltEndSide", "TiltOppSide", "TiltStartSide"]
        .map(|name| mortise.f(name).round());
    tilts.sort_by(f64::total_cmp);
    assert_eq!(tilts, [90.0, 90.0, 90.0, 135.0]);
}

/// The brace. Its axis is 600 long to the shoulder, which cuts it at 45 degrees through the middle,
/// so without the tenon it holds 100 x 100 x 600. The tenon ends square to the axis, 50 from the
/// shoulder in the middle of the brace; its own middle lies 5 higher, where the shoulder is reached
/// 5 x cot 45 = 5 later, so it is 45 long there: 40 x 60 x 45. The mortise is 1 larger all round and
/// at its end: 42 x 62 x 46.
#[test]
fn braces_with_tenons() {
    let brace_wood = 100.0 * 100.0 * 600.0 + 40.0 * 60.0 * 45.0;
    check(
        "brace",
        &(Box::new(brace) as Scene),
        [Some(SILL - 42.0 * 62.0 * 46.0), Some(brace_wood)],
        &[("Lap", 2), ("Mortise", 1), ("Pocket", 2)],
    );

    // Where it lies, for the sill whose frame is the world's: its top is side 3. The mortise goes
    // down at 45 degrees towards +X. Across, its middle is 60 + 10. Its lower edge lies 5 - 31 =
    // -26 from the axis of the brace; it comes to the top 26 before the axis does, which is
    // (26 + 26) x cos 45 = 36.770 before x = 1000. From there to the end of the mortise it is
    // 26 + 50 + 1 along the brace. The mouth rises at 45 degrees from the lower edge.
    let exported = export(&brace(LYINGS[0]));
    let parts = exported.root.kid("Project").kid("Parts");
    let host = parts.all("Part").find(|p| p.a("Length") == "2000").unwrap();
    let mortise = host.kid("Processings").kid("Mortise");
    assert_eq!(mortise.a("ReferencePlaneID"), "3");
    for (name, by_hand) in [
        ("StartX", 963.230_447),
        ("StartY", 70.0),
        ("Angle", 0.0),
        ("Inclination", 90.0),
        ("Slope", 135.0),
        ("Length", 62.0),
        ("Width", 42.0),
        ("Depth", 77.0),
    ] {
        assert!((mortise.f(name) - by_hand).abs() < 1e-5, "{name}");
    }
}

/// The brace with a tenon square to the sill, 40 x 60 x 60 and all of it wood. The wood goes 60 along the
/// sill over its length, so its middle is 30 before the axis, and 5 more as it was set.
#[test]
fn braces_with_square_tenons() {
    let brace_wood = 100.0 * 100.0 * 600.0 + 40.0 * 60.0 * 60.0;
    check(
        "square brace",
        &(Box::new(square_brace) as Scene),
        [Some(SILL - 42.0 * 62.0 * 61.0), Some(brace_wood)],
        &[("Mortise", 1), ("Tenon", 1)],
    );
    // Four quarters in eight strokes each are a shape of 32 equal sides: 16 r² sin 11.25°, of the four squares 4 r².
    let lost = |radius: f64| radius * radius * (4.0 - 16.0 * 11.25f64.to_radians().sin());
    check(
        "round brace",
        &(Box::new(round_brace) as Scene),
        [
            Some(SILL - (42.0 * 62.0 - lost(11.0)) * 61.0),
            Some(brace_wood - lost(10.0) * 60.0),
        ],
        &[("Mortise", 1), ("Tenon", 1)],
    );

    // The brace is written on side 1, its lower side. Its axis comes to the shoulder at 600 and in
    // the middle of its depth. The upper edge of the tenon, on the shoulder at 35 - 30 = 5 beyond it, lies
    // 5 x cos 45 further along and deeper. The wood and the shoulder make 90 + 45 degrees there.
    let exported = export(&square_brace(LYINGS[0]));
    let parts = exported.root.kid("Project").kid("Parts");
    let processing = |name: &'static str| {
        let mut found = parts
            .all("Part")
            .flat_map(|part| part.kid("Processings").all(name));
        found.next().unwrap()
    };
    let (tenon, mortise) = (processing("Tenon"), processing("Mortise"));
    assert_eq!(tenon.a("ReferencePlaneID"), "1");
    assert_eq!(mortise.a("ReferencePlaneID"), "3");
    let by_hand = [
        (tenon, "StartX", 603.535_534),
        (tenon, "StartY", 40.0),
        (tenon, "StartDepth", 53.535_534),
        (tenon, "Angle", 90.0),
        (tenon, "Inclination", 135.0),
        (tenon, "Length", 60.0),
        (tenon, "Width", 40.0),
        (tenon, "Height", 60.0),
        (mortise, "StartX", 1035.0 - 31.0),
        (mortise, "StartY", 70.0),
        (mortise, "Slope", 90.0),
        (mortise, "Length", 62.0),
        (mortise, "Width", 42.0),
        (mortise, "Depth", 61.0),
    ];
    for (of, name, by_hand) in by_hand {
        assert!((of.f(name) - by_hand).abs() < 1e-5, "{name} {}", of.f(name));
    }
}

/// A strut 100 wide and 140 high at 45 degrees stands on 140 / sin 45 = 197.990 of the sill. The
/// toe is a triangle over all of it, 30 deep. The heel has a right angle at its bottom, 30 deep,
/// and sides at 45 degrees, so it is 60 long. In the double step the toe, 24 deep, has the rest of
/// the length. Without a gap the strut fills the notch.
#[test]
fn step_joints() {
    let strut_wood = 100.0 * 140.0 * 600.0;
    let stands_on = 140.0 * std::f64::consts::SQRT_2;
    let toe = stands_on * 30.0 / 2.0 * 100.0;
    let heel = 60.0 * 30.0 / 2.0 * 100.0;
    let double = heel + (stands_on - 60.0) * 24.0 / 2.0 * 100.0;
    let rows: [(&str, StepKind, f64, Kinds); 3] = [
        (
            "toe",
            StepKind::Toe,
            toe,
            &[("JackRafterCut", 2), ("StepJointNotch", 1)],
        ),
        (
            "heel",
            StepKind::Heel,
            heel,
            &[("DoubleCut", 1), ("StepJointNotch", 1)],
        ),
        (
            "double",
            StepKind::Double,
            double,
            &[
                ("DoubleCut", 1),
                ("JackRafterCut", 1),
                ("StepJointNotch", 1),
            ],
        ),
    ];
    for (name, kind, notch, kinds) in rows {
        check(
            name,
            &(Box::new(step(kind, 0.0, false)) as Scene),
            [Some(SILL - notch), Some(strut_wood + notch)],
            kinds,
        );
        // With a gap the strut is cut back; a notch across the whole sill is 120 wide.
        let whole = [Some(SILL - notch * 1.2), None];
        check(
            name,
            &(Box::new(step(kind, 2.0, true)) as Scene),
            whole,
            kinds,
        );
    }
}

/// The dovetail is 80 wide at its tip and 80 - 2 x 40 x tan 10 at the shoulder, 40 long and 120
/// high; without clearance the mortise is the same.
#[test]
fn dovetails() {
    let mean = 80.0 - 40.0 * 10f64.to_radians().tan();
    let tail = mean * 40.0 * 120.0;
    let kinds: Kinds = &[("BirdsMouth", 2), ("Lap", 1), ("Pocket", 1)];
    let volumes = [Some(SILL - tail), Some(100.0 * 160.0 * 600.0 + tail)];
    check(
        "dovetail",
        &(Box::new(dovetail(0.0, 0.0)) as Scene),
        volumes,
        kinds,
    );
    // At 40 degrees the far edge of the shoulder lies 50 * tan 40 = 42 beyond the axis, the tip only 40. For each
    // mm to the side the shoulder goes k = tan 40 further: it takes a triangle from one half of the dovetail and
    // gives a smaller one to the other.
    let (t, k) = (10f64.to_radians().tan(), 40f64.to_radians().tan());
    let neck = 80.0 - 80.0 * t;
    let oblique = tail - 120.0 * (neck / 2.0).powi(2) * t * k * k / (1.0 - (t * k).powi(2));
    check(
        "oblique dovetail",
        &(Box::new(dovetail(40.0, 0.0)) as Scene),
        [Some(SILL - oblique), Some(100.0 * 160.0 * 600.0 + oblique)],
        &[
            ("BirdsMouth", 2),
            ("DoubleCut", 1),
            ("Lap", 1),
            ("Pocket", 1),
        ],
    );
    let loose = [None, volumes[1]];
    check(
        "loose dovetail",
        &(Box::new(dovetail(0.0, 1.5)) as Scene),
        loose,
        kinds,
    );
}

/// Seen from the side the notch is a triangle with a right angle; its long side lies on the underside
/// and is met by the level seat at 30 and by the plumb heel at 60 degrees. With `d` square to the
/// underside its area is d x d / (2 x sin 30 x cos 30). A rafter that crosses at 45 degrees meets the
/// purlin's edge 80 further on at one side than at the other, seen from above; there the notch is
/// 80 x sin 30 = 40 deeper: from 20 to 60 with 40 in the middle. The mean of d x d is then
/// 40 x 40 + 20 x 20 / 3.
#[test]
fn birdsmouths() {
    let across = 2.0 * 0.5 * 0.75f64.sqrt();
    let wood = 80.0 * 160.0 * 3000.0;
    let purlin = Some(120.0 * 160.0 * 1000.0);
    let kinds: Kinds = &[("BirdsMouth", 1)];
    let square = wood - 80.0 * 30.0 * 30.0 / across;
    check(
        "rafter",
        &(Box::new(rafter(30.0, 0.0, 30.0)) as Scene),
        [Some(square), purlin],
        kinds,
    );
    let hip = wood - 80.0 * (1600.0 + 400.0 / 3.0) / across;
    check(
        "hip rafter",
        &(Box::new(rafter(30.0, 45.0, 40.0)) as Scene),
        [Some(hip), purlin],
        kinds,
    );
    // At 5 degrees the seat would run 460 on, but the purlin is 120 wide: seen from above the notch is
    // the parallelogram that the rafter covers of it, 80 x 120 / cos of the turn. Plumb it is 40 / cos 5
    // deep at the heel. The middle of the parallelogram lies 60 / cos of the turn further along the
    // rafter, which has risen by tan 5 of that there.
    for turned in [0.0, 45.0_f64] {
        let (pitch, across) = (5f64.to_radians(), turned.to_radians().cos());
        let middle = 40.0 / pitch.cos() - 60.0 / across * pitch.tan();
        let flat = wood - 80.0 * 120.0 / across * middle;
        check(
            &format!("flat rafter turned by {turned}"),
            &(Box::new(rafter(5.0, turned, 40.0)) as Scene),
            [Some(flat), purlin],
            kinds,
        );
    }

    // The underside is side 1. The edge of the purlin lies 1000 from the foot and 30 deep. Seen from the
    // underside, the seat leaves it at the pitch towards the ridge, the heel at 90 more. On a steep
    // rafter the seat stays the first face, though the heel is the flatter one there.
    for pitch in [30.0, 60.0] {
        let exported = export(&rafter(pitch, 0.0, 30.0)(LYINGS[0]));
        let parts = exported.root.kid("Project").kid("Parts");
        let part = parts.all("Part").find(|p| p.a("Length") == "3000").unwrap();
        let notch = part.kid("Processings").kid("BirdsMouth");
        assert_eq!(notch.a("ReferencePlaneID"), "1");
        assert_eq!(notch.t("Orientation"), "start");
        for (name, by_hand) in [
            ("StartX", 1000.0),
            ("StartY", 0.0),
            ("StartDepth", 30.0),
            ("Angle", 90.0),
            ("Inclination1", pitch),
            ("Inclination2", pitch + 90.0),
            ("Depth", 30.0),
            ("Width", 80.0),
        ] {
            assert!((notch.f(name) - by_hand).abs() < 1e-5, "{pitch}: {name}");
        }
    }
}

/// Both beams grow by half of the overlap and of the space between them, 160, to 1660. Hooked, a
/// beam loses 160 - (160 - 160 / 6) / 2 = 93.333 of its height over the first half of the overlap and
/// the clearance, 151, and 66.667 over the second half, 150. Slanting, it loses 26.667 over the
/// clearance and on average half of its height over the overlap.
#[test]
fn hooked_and_slanting_splices() {
    let left = |lost: f64| Some(80.0 * (160.0 * 1660.0 - lost));
    let hooked = left(280.0 / 3.0 * 151.0 + 200.0 / 3.0 * 150.0);
    let slanting = left(80.0 / 3.0 + 80.0 * 300.0);
    check(
        "hooked",
        &(Box::new(splice(SpliceKind::Hooked, false)) as Scene),
        [hooked; 2],
        &[("Lap", 4)],
    );
    check(
        "slanting",
        &(Box::new(splice(SpliceKind::Scarf, false)) as Scene),
        [slanting; 2],
        &[("Lap", 2), ("SimpleScarf", 2)],
    );

    // With room each beam gives 2 more over the whole joint. A slanting one loses 32 of its height over the clearance; the hook
    // takes 30 of it over another 10.
    let slanting = 32.0 + 82.0 * 300.0;
    check(
        "slanting with room",
        &(Box::new(splice(SpliceKind::Scarf, true)) as Scene),
        [left(slanting); 2],
        &[("Lap", 2), ("SimpleScarf", 2)],
    );
    check(
        "slanting and hooked with room",
        &(Box::new(splice(SpliceKind::HookedScarf, true)) as Scene),
        [left(slanting + 300.0); 2],
        &[("Lap", 2), ("Pocket", 4)],
    );
}

/// The sides of one rafter cut the axis of the other 80 / sin a before and behind the place where both meet, a being the
/// angle between them, 60 or 90 degrees, and halve the wood there. The tenon goes on to the far one and the cheeks
/// beside it, 54 together, end at the near one. In the other rafter 28 end 1 / sin a before that and 52 at the far one.
#[test]
fn bridle_joints() {
    let steep: Kinds = &[("JackRafterCut", 2), ("Lap", 2), ("Mortise", 1)];
    for (pitch, kinds) in [(30.0, steep), (45.0, &[("Lap", 3)])] {
        let sine = (2.0_f64 * pitch).to_radians().sin();
        let to = |past: f64| 160.0 * (1500.0 + past / sine);
        let volumes = [
            Some(54.0 * to(-80.0) + 26.0 * to(80.0)),
            Some(28.0 * to(-81.0) + 52.0 * to(80.0)),
        ];
        let name = format!("bridle {pitch}");
        check(&name, &(Box::new(bridle(pitch)) as Scene), volumes, kinds);
    }
}

/// Splits a timber square to its axis and gives its joint both pieces. The one with the end of a guest is that at its place.
fn split(model: &mut Model, id: ElementId, at: f64, is_second: bool) {
    let mut first = model.element(id).unwrap().clone();
    let mut second = first.clone();
    if let (Kind::Beam { length: low, .. }, Kind::Beam { length: high, .. }) =
        (&mut first.kind, &mut second.kind)
    {
        (*low, *high) = (at, *high - at);
    }
    second.frame = second.frame.moved(second.frame.x() * at).unwrap();
    model.replace_element(id, first).unwrap();
    let new = model.add_element(second).unwrap();
    let joint = model.joints().next().unwrap();
    let joint = joint.split([id, new], [true; 2], is_second);
    model.rename_joint(joint).unwrap();
}

/// Each piece of a split timber has in the file what the joint takes from it, and one that it does not reach has nothing. The sill
/// is split at 1035, in the middle of the mortise, and the strut 10 before its end, where the shoulder has begun.
#[test]
fn joints_of_split_timbers() {
    let scenes: [(&str, Scene); 4] = [
        ("brace", Box::new(square_brace)),
        ("heel", Box::new(step(StepKind::Heel, 0.0, true))),
        ("double", Box::new(step(StepKind::Double, 0.0, true))),
        ("dovetail", Box::new(dovetail(0.0, 1.0))),
    ];
    for (index, (name, build)) in scenes.into_iter().enumerate() {
        // Half of the ways to lie, for each scene the other half: whole timbers go through all of them above.
        for lying in LYINGS.into_iter().skip(index % 2).step_by(2) {
            let is_far = Timber::far_end(lying) == End::End;
            let at = |long: f64, from_start: f64| {
                if is_far {
                    from_start
                } else {
                    long - from_start
                }
            };
            let whole = build(lying);
            let [host, guest] = all_ids(&whole)[..] else {
                panic!("two timbers")
            };
            for id in [host, guest] {
                let mut model = build(lying);
                if id == host {
                    let place = if name == "dovetail" { 1000.0 } else { 1035.0 };
                    split(&mut model, host, at(2000.0, place), false);
                } else {
                    split(&mut model, guest, at(600.0, 590.0), is_far);
                }
                let what = format!("{name} {lying:?}, split {id}");
                let exported = export(&model);
                assert!(exported.notes.is_empty(), "{what}: {:?}", exported.notes);
                assert_same_solids(&model, &exported, &what);
            }
            let mut model = build(lying);
            split(&mut model, host, at(2000.0, 1500.0), false);
            let away = if is_far { ElementId(3) } else { host };
            let part = model.part(away).unwrap();
            assert!(part.cuts.is_empty(), "{name} {lying:?}");
        }
    }
}

/// The hole goes through the sill, 120 wide, along (0.3, 1, 0.2): 120 x the length of that vector.
#[test]
fn a_bar_askew_through_a_beam() {
    let through = 120.0 * 1.13f64.sqrt();
    check(
        "bar",
        &(Box::new(slanting_bar) as Scene),
        [
            Some(SILL - 60.0 * 60.0 * through),
            Some(60.0 * 60.0 * 800.0),
        ],
        &[("Pocket", 1)],
    );
}

/// The first bevel stands closer to square to the side at y = 120, which it meets 70 below the top:
/// its angle to that side has the tangent 30 / 50. The second one meets the old top at
/// 40 + 20 x 40 / 30 from the other edge; its angle to the top has the tangent 30 / 40.
#[test]
fn planes_along_the_beam() {
    let left = 120.0 * 140.0 - 30.0 * 50.0 / 2.0 - 40.0 * 30.0 / 2.0;
    let kinds: Kinds = &[("Lap", 1), ("LongitudinalCut", 3)];
    let volumes = [Some(left * 2000.0), Some(60.0 * 80.0 / 2.0 * 2000.0)];
    check("bevels", &(Box::new(bevels) as Scene), volumes, kinds);

    let exported = export(&bevels(LYINGS[0]));
    let parts = exported.root.kid("Project").kid("Parts");
    let cuts = parts.kid("Part").kid("Processings");
    let found: Vec<_> = cuts
        .all("LongitudinalCut")
        .map(|c| (c.a("ReferencePlaneID"), c.f("StartY"), c.f("Inclination")))
        .collect();
    for ((side, y, tilt), by_hand) in found
        .into_iter()
        .zip([("2", 70.0, 30.963_757), ("3", 200.0 / 3.0, 36.869_898)])
    {
        assert_eq!(side, by_hand.0);
        assert!((y - by_hand.1).abs() < 1e-5, "{y}");
        assert!((tilt - by_hand.2).abs() < 1e-5, "{tilt}");
    }
}

/// Two sills with a chamfer of 30 by 40 along an edge, one from end to end and one that stops 200 and 300 before them.
fn chamfers(lying: Lying) -> Model {
    let mut model = Model::new();
    for stops in [[0.0, 0.0], [200.0, 300.0]] {
        let part = sill(&mut model, lying);
        let chamfer = Chamfer {
            edge: [Face::ZMax, Face::YMin],
            size: 30.0,
            angle: (4.0_f64 / 3.0).atan(),
            stops,
        };
        let recess = chamfer.recess(part.id, model.element(part.id).unwrap());
        model
            .add_joint(JointParams::Recess(recess.unwrap()))
            .unwrap();
    }
    model
}

#[test]
fn chamfers_along_an_edge() {
    let gone = 30.0 * 40.0 / 2.0;
    let volumes = [
        Some(SILL - gone * 2000.0),
        Some(SILL - gone * (2000.0 - 200.0 - 300.0)),
    ];
    let kinds: Kinds = &[("LongitudinalCut", 1), ("Pocket", 1)];
    check("chamfers", &(Box::new(chamfers) as Scene), volumes, kinds);
}

/// Two sills with a rebate of 30 by 40 along an edge, one from end to end and one that stops 200 and 300 before them.
fn rebates(lying: Lying) -> Model {
    let mut model = Model::new();
    for stops in [[0.0, 0.0], [200.0, 300.0]] {
        let rebate = EdgeProfile {
            element: sill(&mut model, lying).id,
            edge: [Face::ZMax, Face::YMin],
            shape: HeadShape::Step,
            size: 30.0,
            depth: 40.0,
            stops,
        };
        model.add_joint(JointParams::EdgeProfile(rebate)).unwrap();
    }
    model
}

#[test]
fn rebates_along_an_edge() {
    let gone = 30.0 * 40.0;
    let volumes = [
        Some(SILL - gone * 2000.0),
        Some(SILL - gone * (2000.0 - 200.0 - 300.0)),
    ];
    let kinds: Kinds = &[("Lap", 2)];
    check("rebates", &(Box::new(rebates) as Scene), volumes, kinds);
}

/// The birdsmouth is a triangle 120 long and 40 deep. `h` above its floor the corner is 200 - 0.2 h
/// long and 90 + 0.3 h wide; over the 40 that adds up to 18000 x 40 + 42 x 40 x 40 / 2 -
/// 0.06 x 40 x 40 x 40 / 3.
#[test]
fn notches_without_a_partner() {
    let seat = 120.0 * 40.0 / 2.0 * 120.0;
    let corner = 720_000.0 + 33_600.0 - 1_280.0;
    let volumes = [Some(SILL - seat), Some(SILL - corner)];
    let kinds: Kinds = &[("BirdsMouth", 1), ("Pocket", 1)];
    check("recess", &(Box::new(recesses) as Scene), volumes, kinds);
}

/// Pockets in a beam 100 wide (y), 200 high (z) and 2000 long whose far face stands in the open: at the edge,
/// at the end, in the corner of both, all along the edge, and one that is closed all round. Its underside is
/// side 1, where StartY counts from y = 100 to y = 0, its top side 3, where it counts with y; side 2 is y = 100, where
/// it counts from the top down. The values are those of the wood that goes, and none of them lies outside of the part, but for the
/// 10 that an open end is longer.
#[test]
fn a_pocket_at_an_edge_is_a_lap() {
    // Where the wood goes, and side, StartX, StartY, Length, Width, Depth, with the walls in front and behind.
    type Lap = (&'static str, [f64; 5], [&'static str; 2]);
    let cases: [([[f64; 2]; 3], Option<Lap>); 9] = [
        (
            [[300.0, 500.0], [0.0, 40.0], [140.0, 200.0]],
            Some(("4", [300.0, 140.0, 200.0, 60.0, 40.0], ["yes", "no"])),
        ),
        (
            [[300.0, 500.0], [60.0, 100.0], [140.0, 200.0]],
            Some(("2", [300.0, 0.0, 200.0, 60.0, 40.0], ["no", "yes"])),
        ),
        (
            [[300.0, 500.0], [0.0, 40.0], [0.0, 60.0]],
            Some(("4", [300.0, 0.0, 200.0, 60.0, 40.0], ["no", "yes"])),
        ),
        // The side with the smaller depth, and of two equal ones the lower number.
        (
            [[300.0, 500.0], [0.0, 70.0], [170.0, 200.0]],
            Some(("3", [300.0, 0.0, 200.0, 70.0, 30.0], ["no", "yes"])),
        ),
        (
            [[300.0, 500.0], [0.0, 50.0], [0.0, 50.0]],
            Some(("1", [300.0, 50.0, 200.0, 50.0, 50.0], ["yes", "no"])),
        ),
        (
            [[1900.0, 2000.0], [30.0, 70.0], [150.0, 200.0]],
            Some(("3", [1900.0, 30.0, 110.0, 40.0, 50.0], ["yes", "yes"])),
        ),
        (
            [[0.0, 100.0], [0.0, 40.0], [140.0, 200.0]],
            Some(("4", [100.0, 140.0, 110.0, 60.0, 40.0], ["yes", "no"])),
        ),
        (
            [[0.0, 2000.0], [0.0, 40.0], [140.0, 200.0]],
            Some(("4", [0.0, 140.0, 2000.0, 60.0, 40.0], ["yes", "no"])),
        ),
        ([[300.0, 500.0], [30.0, 70.0], [140.0, 200.0]], None),
    ];
    for (gone, lap) in cases {
        let mut model = Model::new();
        let lying = frame([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let host = beam(&mut model, lying, 100.0, 200.0, 2000.0);
        let mut sides = Vec::new();
        for (axis, ([from, to], size)) in gone.into_iter().zip([2000.0, 100.0, 200.0]).enumerate() {
            let at = |level: f64| DVec3::AXES[axis] * level;
            let mut wall = |level: f64, away: DVec3| {
                let point = at(level);
                sides.push(RecessSide { point, away });
            };
            if from > 0.0 {
                wall(from, DVec3::AXES[axis]);
            }
            if to < size {
                wall(to, -DVec3::AXES[axis]);
            }
        }
        let recess = Recess {
            element: host,
            sides,
            counted: None,
        };
        model.add_joint(JointParams::Recess(recess)).unwrap();
        let exported = export(&model);
        assert_same_solids(&model, &exported, &format!("{gone:?}"));
        let Some((side, by_hand, walls)) = lap else {
            assert_eq!(kinds_of(&exported), [("Mortise".to_owned(), 1)], "{gone:?}");
            continue;
        };
        let part = exported.root.kid("Project").kid("Parts").kid("Part");
        let processing = &part.kid("Processings").kids[0];
        assert_eq!(processing.name, "Lap", "{gone:?}");
        assert_eq!(processing.a("ReferencePlaneID"), side, "{gone:?}");
        let names = ["StartX", "StartY", "Length", "Width", "Depth"];
        assert_eq!(names.map(|name| processing.f(name)), by_hand, "{gone:?}");
        let limits = processing.kid("MachiningLimits");
        let found = ["FaceLimitedFront", "FaceLimitedBack"].map(|name| limits.a(name));
        assert_eq!(found, walls, "{gone:?}");
    }
}

/// The end of a beam, stepped down by 40 from x = 1900 on, with a wall that leans over the step at 60 degrees. The floor stays level,
/// which a `Lap` with a leaning start face does not say. The end and both edges are open and count 10 further.
#[test]
fn a_leaning_wall_on_a_level_floor_is_a_pocket() {
    let step = |radians: f64| {
        let mut model = Model::new();
        let lying = frame([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let host = beam(&mut model, lying, 100.0, 200.0, 2000.0);
        let foot = v([1900.0, 0.0, 160.0]);
        let (sin, cos) = radians.sin_cos();
        let sides = [DVec3::Z, v([sin, 0.0, -cos])].map(|away| RecessSide { point: foot, away });
        let recess = Recess {
            element: host,
            sides: sides.to_vec(),
            counted: None,
        };
        model.add_joint(JointParams::Recess(recess)).unwrap();
        (model, host)
    };
    // A wall that leans by 0.0007 over 1000 is upright, and the file says so in full: no reader finds a slanting lap in it.
    let nearly = export(&step(FRAC_PI_2 - 7e-7).0);
    let part = nearly.root.kid("Project").kid("Parts").kid("Part");
    let [lap] = &part.kid("Processings").kids[..] else {
        panic!("one processing");
    };
    assert_eq!((&*lap.name, lap.f("Inclination")), ("Lap", 90.0));

    let (model, host) = step(60f64.to_radians());
    let exported = export(&model);
    let volumes = assert_same_solids(&model, &exported, "step");
    let gone = (100.0 * 40.0 - 40.0 * 40.0 / 60f64.to_radians().tan() / 2.0) * 100.0;
    assert!(close(volumes[&host.0], 4e7 - gone, 1e-8, 1e-3));
    let part = exported.root.kid("Project").kid("Parts").kid("Part");
    let [pocket] = &part.kid("Processings").kids[..] else {
        panic!("one processing");
    };
    assert_eq!(
        (&*pocket.name, pocket.a("ReferencePlaneID")),
        ("Pocket", "3")
    );
    for (name, by_hand) in [
        ("StartX", 1900.0),
        ("StartY", -10.0),
        ("StartDepth", 40.0),
        ("Angle", 0.0),
        ("Inclination", 0.0),
        ("Slope", 0.0),
        ("Length", 110.0),
        ("Width", 120.0),
        ("TiltStartSide", 60.0),
        ("TiltEndSide", 90.0),
        ("TiltRefSide", 90.0),
        ("TiltOppSide", 90.0),
    ] {
        assert!((pocket.f(name) - by_hand).abs() < 1e-5, "{name}");
    }
    let limits = pocket.kid("MachiningLimits");
    let open = ["Start", "End", "Front", "Back", "Bottom", "Top"]
        .map(|name| limits.a(&format!("FaceLimited{name}")));
    assert_eq!(open, ["yes", "no", "no", "no", "yes", "no"]);
}

/// A bar across the sill, 60 x 60, lies 0.005 below its top. No saw leaves wood that thin: it is a
/// groove open at the top and not a hole from side to side.
#[test]
fn a_skin_of_wood_does_not_count() {
    let mut model = Model::new();
    let host = sill(&mut model, LYINGS[0]);
    let guest = Timber {
        from: v([1000.0, -340.0, -30.005]),
        along: DVec3::Y,
        up: DVec3::Z,
        across: 60.0,
        high: 60.0,
        length: 800.0,
    }
    .put(&mut model, LYINGS[0]);
    let notch = Notch {
        hosts: vec![host.id],
        guests: vec![guest.id],
        clearance: 0.0,
    };
    model.add_joint(JointParams::Notch(notch)).unwrap();
    assert_eq!(kinds_of(&export(&model)), [("Lap".to_owned(), 1)]);
}

/// A post 140 x 140 along X whose middle is at `y`: a notch from x = 700 to 800 in the top, a hole
/// `hole` from its start and 40 above its middle, and its far end cut aslant. `hand` is 1, or -1 for
/// the mirror image, where the end leans to the other side.
fn notched_post(model: &mut Model, lying: Lying, y: f64, hole: f64, hand: f64) -> [JointId; 3] {
    let timber = Timber {
        from: v([0.0, y, 0.0]),
        along: DVec3::X,
        up: DVec3::Z,
        across: 140.0,
        high: 140.0,
        length: 1000.0,
    };
    let part = timber.put(model, lying);
    let sides = [
        ([700.0, y, 70.0], [1.0, 0.0, 0.0]),
        ([800.0, y, 70.0], [-1.0, 0.0, 0.0]),
        ([700.0, y, 30.0], [0.0, 0.0, 1.0]),
    ];
    let sides = sides.iter().map(|(point, away)| RecessSide {
        point: part.frame.point_to_local(v(*point)),
        away: part.frame.vector_to_local(v(*away)),
    });
    let notch = JointParams::Recess(Recess {
        element: part.id,
        sides: sides.collect(),
        counted: None,
    });
    let drill = JointParams::Drilling(Drilling {
        elements: vec![part.id],
        origin: v([hole, y - 100.0, 40.0]),
        direction: DVec3::Y,
        diameter: 20.0,
        depth: None,
        anchor: None,
    });
    let end = JointParams::PlaneCut(PlaneCut {
        element: part.id,
        point: part.frame.point_to_local(v([950.0, y, 0.0])),
        normal: part.frame.vector_to_local(v([1.0, 0.3 * hand, 0.0])),
        keep: part.frame.point_to_local(v([0.0, y, 0.0])),
    });
    // Every other one gets its joints the other way round.
    if lying.quarter.is_multiple_of(2) {
        [notch, drill, end].map(|joint| model.add_joint(joint).unwrap())
    } else {
        let [end, drill, notch] = [end, drill, notch].map(|joint| model.add_joint(joint).unwrap());
        [notch, drill, end]
    }
}

/// However a post lies in its frame and in whatever order it was cut, it is one part of the file with
/// a place for each. The mirror image and one with its hole half a millimetre further on are not.
#[test]
fn equal_timbers_are_one_part_however_they_lie() {
    let mut model = Model::new();
    let mut joints = Vec::new();
    for (i, lying) in (0..).zip(LYINGS) {
        let y = 500.0 * f64::from(i);
        joints.push(notched_post(&mut model, lying, y, 300.0, 1.0));
    }
    notched_post(&mut model, LYINGS[0], 5000.0, 300.5, 1.0);
    notched_post(&mut model, LYINGS[0], 5500.0, 300.0, -1.0);
    let ids = all_ids(&model);
    let numbered = |numbers: &[(usize, u32)]| {
        let numbers = numbers.iter().map(|(at, number)| (ids[*at], *number));
        export_numbered(&model, numbers.collect())
    };
    let listed = |exported: &Exported| -> Vec<(String, Option<String>)> {
        let parts = exported.root.kid("Project").kid("Parts");
        let number = |part: &El| part.attrs.get("SingleMemberNumber").cloned();
        let row = |part: &El| (part.a("Count").to_owned(), number(part));
        parts.all("Part").map(row).collect()
    };
    let rows = |rows: &[(&str, Option<&str>)]| -> Vec<(String, Option<String>)> {
        let row = |(count, number): &(&str, Option<&str>)| {
            ((*count).to_owned(), number.map(str::to_owned))
        };
        rows.iter().map(row).collect()
    };

    // Without numbers the id of the first element of each, which no other part has.
    let plain = export(&model);
    let first = [("8", Some("1")), ("1", Some("9")), ("1", Some("10"))];
    assert_eq!(listed(&plain), rows(&first));
    assert_same_solids(&model, &plain, "posts");
    // Each processing names the joint that made it in each of the posts.
    let parts = plain.root.kid("Project").kid("Parts");
    let processings = &parts.all("Part").next().unwrap().kid("Processings").kids;
    let named = processings.iter().map(|processing| {
        let joints = processing.kid("UserAttributes").kid("UserAttribute");
        joints.a("Value").to_owned()
    });
    let mut named: Vec<String> = named.collect();
    let of_kind = |kind: usize| {
        let codes: Vec<String> = joints.iter().map(|of_post| of_post[kind].code()).collect();
        codes.join(",")
    };
    let mut expected = [0, 1, 2].map(of_kind);
    named.sort_unstable();
    expected.sort_unstable();
    assert_eq!(named, expected);

    // With numbers it has these. A part without one gets none, for an id could be a number of another.
    let all: Vec<(usize, u32)> = (0..8).map(|at| (at, 7)).chain([(8, 1)]).collect();
    let with_numbers = [("8", Some("7")), ("1", Some("1")), ("1", None)];
    assert_eq!(listed(&numbered(&all)), rows(&with_numbers));
    // Numbers given by hand can keep equal parts apart, and never put different ones together.
    let odd = [(0, 2), (1, 2), (8, 2), (9, 2)];
    let by_hand = [
        ("2", Some("2")),
        ("6", None),
        ("1", Some("2")),
        ("1", Some("2")),
    ];
    assert_eq!(listed(&numbered(&odd)), rows(&by_hand));
    assert_same_solids(&model, &numbered(&odd), "posts numbered by hand");
}
