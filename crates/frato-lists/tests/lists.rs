#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

#[allow(dead_code)]
#[path = "../../frato-geom/tests/bodies/mod.rs"]
mod bodies;

use std::collections::BTreeSet;

use frato_command::{Cell, Column, Language, Table, Text};
use frato_geom::{Cut, DVec3, Frame, Plane, Shape, SharedBrep};
use frato_lists::*;
use frato_materials::Materials;

fn part(id: u64, name: &str, w: f64, h: f64, len: f64, cuts: Vec<Cut>) -> PartInput {
    PartInput {
        id,
        name: name.into(),
        group: "Binder".into(),
        subgroup: String::new(),
        material: "C24".into(),
        comment: String::new(),
        profile: String::new(),
        section: Section::Rect {
            width: w,
            height: h,
        },
        length: len,
        blank: Shape::block(Frame::WORLD, DVec3::new(len, w, h)).unwrap(),
        cuts,
        net_volume: None,
        part_number: None,
    }
}

fn void(min: [f64; 3], size: [f64; 3]) -> Cut {
    let frame = Frame::WORLD.moved(DVec3::from_array(min)).unwrap();
    Cut::Remove(Shape::block(frame, DVec3::from_array(size)).unwrap())
}

fn trim(origin: [f64; 3], normal: [f64; 3]) -> Cut {
    Cut::Trim(Plane::new(DVec3::from_array(origin), DVec3::from_array(normal)).unwrap())
}

/// Maps a cut by `p -> c + s * p` with signs `s` (a proper rotation by half turn) for axis-aligned
/// blocks and planes.
fn flip(cut: &Cut, s: [f64; 3], c: [f64; 3]) -> Cut {
    match cut {
        Cut::Remove(Shape::Block { frame, size }) => {
            let o = frame.origin().to_array();
            let z = size.to_array();
            let min = [0, 1, 2].map(|i| if s[i] < 0.0 { c[i] - o[i] - z[i] } else { o[i] });
            void(min, z)
        }
        Cut::Trim(plane) => {
            let o = plane.origin().to_array();
            let n = plane.normal().to_array();
            trim(
                [0, 1, 2].map(|i| c[i] + s[i] * o[i]),
                [0, 1, 2].map(|i| s[i] * n[i]),
            )
        }
        other => other.clone(),
    }
}

/// End for end: half turn about Z.
fn turned_z(p: &PartInput, id: u64) -> PartInput {
    let (w, _) = rect(p);
    PartInput {
        id,
        cuts: p
            .cuts
            .iter()
            .map(|c| flip(c, [-1.0, -1.0, 1.0], [p.length, w, 0.0]))
            .collect(),
        ..p.clone()
    }
}

/// Half turn about the member's axis.
fn turned_x(p: &PartInput, id: u64) -> PartInput {
    let (w, h) = rect(p);
    PartInput {
        id,
        cuts: p
            .cuts
            .iter()
            .map(|c| flip(c, [1.0, -1.0, -1.0], [0.0, w, h]))
            .collect(),
        ..p.clone()
    }
}

/// Mirror in Y: not a rotation.
fn mirrored_y(p: &PartInput, id: u64) -> PartInput {
    let (w, _) = rect(p);
    PartInput {
        id,
        cuts: p
            .cuts
            .iter()
            .map(|c| flip(c, [1.0, -1.0, 1.0], [0.0, w, 0.0]))
            .collect(),
        ..p.clone()
    }
}

fn rect(p: &PartInput) -> (f64, f64) {
    match p.section {
        Section::Rect { width, height } => (width, height),
        _ => (0.0, 0.0),
    }
}

fn shuffled<T: Clone>(items: &[T], mut seed: u64) -> Vec<T> {
    let mut v = items.to_vec();
    for i in (1..v.len()).rev() {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let j = (seed >> 33) as usize % (i + 1);
        v.swap(i, j);
    }
    v
}

fn with_volume(mut p: PartInput, mm3: f64) -> PartInput {
    p.net_volume = Some(mm3);
    p
}

const COS30: f64 = 0.866_025_403_784_438_6;

fn rafter(id: u64) -> PartInput {
    with_volume(
        part(
            id,
            "Sparren",
            60.0,
            160.0,
            3464.1,
            vec![
                trim([3464.1, 0.0, 0.0], [COS30, 0.0, -0.5]),
                trim([0.0, 0.0, 0.0], [-COS30, 0.0, -0.5]),
                void([300.0, 0.0, 0.0], [140.0, 60.0, 50.0]),
            ],
        ),
        33_000_000.0,
    )
}

fn truss() -> Vec<PartInput> {
    let left = rafter(1);
    let right = turned_z(&left, 2);
    let tie = with_volume(
        part(3, "Zugband", 60.0, 160.0, 6000.0, vec![]),
        57_600_000.0,
    );
    let king = with_volume(
        part(4, "Hängesäule", 60.0, 160.0, 1500.0, vec![]),
        14_400_000.0,
    );
    vec![left, right, tie, king]
}

#[test]
fn gable_truss_has_two_identical_rafters() {
    let parts = truss();
    let numbering = number(&parts, &NumberingSettings::default()).unwrap();
    // Order: group, section, length: king post 1500 < rafter 3464.1 < tie 6000.
    let by_id = |id| numbering.number_of(id).unwrap();
    assert_eq!((by_id(4), by_id(1), by_id(2), by_id(3)), (1, 2, 2, 3));
    assert!(numbering.conflicts.is_empty());
}

fn tenon_beam(id: u64) -> PartInput {
    // A notch in the top face (z 130..160) at the side y 0..20, 100 mm from the start.
    part(
        id,
        "Stiel",
        60.0,
        160.0,
        2000.0,
        vec![void([0.0, 0.0, 130.0], [100.0, 20.0, 30.0])],
    )
}

/// How a part lies does not matter, nor in which order its cuts were made; its mirror image is another
/// part.
#[test]
fn a_part_turned_over_is_the_same_and_a_mirrored_one_is_not() {
    let same = |id, cuts: &[Cut]| PartInput {
        id,
        cuts: cuts.to_vec(),
        ..rafter(1)
    };
    let cuts = rafter(1).cuts;
    let backwards: Vec<Cut> = cuts.iter().rev().cloned().collect();
    let beam = tenon_beam(1);
    let end_for_end = turned_z(&beam, 2);
    let half_turn = turned_x(&beam, 3);
    let both = turned_x(&end_for_end, 4);
    let panel = |id, groove| PartInput {
        section: Section::Panel {
            thickness: 40.0,
            width: 1000.0,
        },
        ..part(id, "Platte", 1000.0, 40.0, 2000.0, vec![groove])
    };
    let post = |id, h, notch| part(id, "Pfosten", 100.0, h, 1000.0, vec![notch]);
    let notch = || void([0.0, 0.0, 0.0], [50.0, 20.0, 10.0]);
    let cases = [
        (
            "cuts in another order",
            vec![same(1, &cuts), same(2, &backwards)],
            vec![vec![1, 2]],
        ),
        (
            "turned about its axes",
            vec![beam.clone(), end_for_end, half_turn, both],
            vec![vec![1, 2, 3, 4]],
        ),
        (
            "mirrored",
            vec![beam.clone(), mirrored_y(&beam, 2)],
            vec![vec![1], vec![2]],
        ),
        // A groove in the top face, and in the bottom face after half a turn about X.
        (
            "a panel turned over",
            vec![
                panel(1, void([0.0, 100.0, 30.0], [2000.0, 20.0, 10.0])),
                panel(2, void([0.0, 880.0, 0.0], [2000.0, 20.0, 10.0])),
            ],
            vec![vec![1, 2]],
        ),
        // A quarter about X, (y, z) -> (100 - z, y): the notch moves to y 90..100, z 0..20.
        (
            "a square post turned a quarter",
            vec![
                post(1, 100.0, notch()),
                post(2, 100.0, void([0.0, 90.0, 0.0], [50.0, 10.0, 20.0])),
            ],
            vec![vec![1, 2]],
        ),
        // The notch at the other edge of the same face, which only a mirror would bring there.
        (
            "a post that is not square",
            vec![
                post(1, 120.0, notch()),
                post(2, 120.0, void([0.0, 80.0, 0.0], [50.0, 20.0, 10.0])),
            ],
            vec![vec![1], vec![2]],
        ),
    ];
    for (what, parts, groups) in cases {
        let found = identical_groups(&parts, &IdentitySettings::default()).unwrap();
        assert_eq!(found, groups, "{what}");
    }
}

#[test]
fn bodies_are_one_part_if_shape_and_cuts_are_the_same() {
    // Two plates of 200 x 100 x 20 whose holes differ by 2 mm in place.
    let plate = |x: f64| {
        let outline = [[0.0, 0.0], [200.0, 0.0], [200.0, 100.0], [0.0, 100.0]];
        SharedBrep::new(bodies::prism(&outline, &[([x, 40.0], 15.0)], 20.0)).unwrap()
    };
    let shape = |brep: SharedBrep, at: f64| Shape::Body {
        frame: Frame::WORLD.moved(DVec3::X * at).unwrap(),
        brep,
    };
    let body = |id, x, cuts| PartInput {
        blank: shape(plate(x), 0.0),
        ..part(id, "Platte", 100.0, 20.0, 200.0, cuts)
    };
    let end = |x: f64| trim([x, 0.0, 0.0], [1.0, 0.0, 0.0]);
    // A beam notched by such a plate, once 5 mm farther on.
    let notched = |id, at| {
        part(
            id,
            "Balken",
            80.0,
            80.0,
            900.0,
            vec![Cut::Remove(shape(plate(60.0), at))],
        )
    };
    let parts = [
        body(1, 60.0, vec![]),
        body(2, 60.0, vec![]),
        body(3, 62.0, vec![]),
        body(4, 60.0, vec![end(150.0)]),
        body(5, 60.0, vec![end(150.0)]),
        body(6, 60.0, vec![end(140.0)]),
        // The box of the first two without a hole, made here.
        part(7, "Platte", 100.0, 20.0, 200.0, vec![]),
        notched(8, 100.0),
        notched(9, 100.0),
        notched(10, 105.0),
    ];
    let groups = identical_groups(&parts, &IdentitySettings::default()).unwrap();
    let expected: [&[u64]; 7] = [&[1, 2], &[3], &[4, 5], &[6], &[7], &[8, 9], &[10]];
    assert_eq!(groups, expected.map(<[u64]>::to_vec));
}

/// A groove 20 wide and 10 deep in the underside, from timbers that reach down 145 and 190. Only what is
/// cut out of the wood counts, but there every measure does.
#[test]
fn how_far_a_notching_timber_goes_on_makes_no_other_part() {
    let tread = |id, low: f64, depth: f64| {
        let groove = void([-15.0, 40.0, low], [960.0, 20.0, depth - low]);
        part(id, "Trittstufe", 280.0, 45.0, 930.0, vec![groove])
    };
    let parts = [
        tread(1, -135.0, 10.0),
        tread(2, -180.0, 10.0),
        tread(3, -180.0, 11.0),
    ];
    let groups = identical_groups(&parts, &IdentitySettings::default()).unwrap();
    assert_eq!(groups, [vec![1, 2], vec![3]]);
}

#[test]
fn tolerance_instead_of_rounding() {
    // 2000.049 and 2000.051 round differently to 0.1 mm but are 0.002 mm apart.
    let mk = |id, d: f64| {
        part(
            id,
            "Pfette",
            80.0,
            120.0,
            2000.05 + d,
            vec![
                void([500.05 + d, 0.0, 0.0], [100.0, 40.0, 30.0]),
                trim([2000.05 + d, 0.0, 0.0], [1.0, 0.0, 0.0]),
            ],
        )
    };
    let settings = IdentitySettings::default();
    assert_eq!(
        identical_groups(&[mk(1, -0.001), mk(2, 0.001)], &settings).unwrap(),
        vec![vec![1, 2]]
    );
    // 0.3 mm off is a different part.
    assert_eq!(
        identical_groups(&[mk(1, 0.0), mk(2, 0.3)], &settings)
            .unwrap()
            .len(),
        2
    );
    // A cut that moved by 0.3 mm while the length stayed.
    let mut c = mk(3, 0.0);
    c.cuts[0] = void([500.35, 0.0, 0.0], [100.0, 40.0, 30.0]);
    assert_eq!(
        identical_groups(&[mk(1, 0.0), c], &settings).unwrap().len(),
        2
    );
    // Over 120 mm the end moves by 120 * (tan(b) - tan(a)):
    // about 0.014 mm for 0.005 degrees and 0.14 mm for 0.05 degrees.
    let angled = |id, deg: f64| {
        let a = deg.to_radians();
        part(
            id,
            "S",
            80.0,
            120.0,
            1000.0,
            vec![trim([1000.0, 0.0, 0.0], [a.cos(), 0.0, a.sin()])],
        )
    };
    assert_eq!(
        identical_groups(&[angled(1, 30.0), angled(2, 30.005)], &settings)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        identical_groups(&[angled(1, 30.0), angled(2, 30.05)], &settings)
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn tapers_match_at_both_ends_of_the_finished_face() {
    // A short end x = 50 + y with the two edges moved apart by d each.
    // The angle alone rejects 0.05; normal distance alone accepts 0.12.
    let end = |id, d: f64| {
        part(
            id,
            "S",
            100.,
            180.,
            1200.,
            vec![trim([100., 50., 0.], [-1., 1. + d / 50., 0.])],
        )
    };
    for (d, same) in [(0.05, true), (0.1, true), (0.12, false)] {
        let numbers = number(&[end(1, 0.), end(2, d)], &NumberingSettings::default()).unwrap();
        assert_eq!(numbers.number_of(1) == numbers.number_of(2), same, "{d}");
    }
    // At x=0 and 12000 the widths are 20-d and 80+d. All taper volumes
    // are 12000 * 50 * 180. A small off-centre notch distinguishes hands.
    let taper = |id, d: f64| {
        let slope = (30.0 + d) / 6000.0;
        let cuts = vec![
            trim([6000., 50., 0.], [-slope, 1., 0.]),
            void([500., 0., 0.], [50., 10., 20.]),
        ];
        let mut piece = part(id, "S", 100., 180., 12000., cuts);
        piece.net_volume = Some(108_000_000. - 10_000.);
        piece
    };
    let a = taper(1, 0.);
    for (name, b, same) in [
        ("equal", taper(2, 0.), true),
        ("just within", taper(2, 0.1), true),
        ("just beyond", taper(2, 0.101), false),
        ("19.1 / 80.9", taper(2, 0.9), false),
        ("mirrored", mirrored_y(&a, 2), false),
        ("end for end", turned_z(&a, 2), true),
    ] {
        for mut pair in [[a.clone(), b.clone()], [b, a.clone()]] {
            // It is the lower id that the others are compared with.
            pair[0].id = 1;
            pair[1].id = 2;
            let numbers = number(&pair, &NumberingSettings::default()).unwrap();
            assert_eq!(numbers.number_of(1) == numbers.number_of(2), same, "{name}");
        }
    }
}

#[test]
fn the_middle_size_cannot_join_two_parts_outside_tolerance() {
    // 999.91 and 1000.09 differ by 0.18, even when both fit 1000.
    // Change which one was drawn first and reverse the input order.
    for [short, middle, long] in [[2, 1, 3], [3, 2, 1], [1, 3, 2]] {
        let b = |id, len| part(id, "S", 100., 200., len, vec![]);
        let mut parts = [b(short, 999.91), b(middle, 1000.), b(long, 1000.09)];
        for _ in 0..2 {
            let groups = identical_twins(&parts, &IdentitySettings::default()).unwrap();
            let pair = groups.iter().find(|g| g.len() == 2).unwrap();
            assert_eq!(groups.len(), 2);
            assert_eq!(pair[0].id, short.min(middle));
            assert_eq!(pair[0].frame, Frame::WORLD);
            assert_eq!(pair[1].id, short.max(middle));
            parts.reverse();
        }
    }
}

#[test]
fn only_the_bore_in_the_blank_counts() {
    // A flat-ended vertical drill through 180 leaves a cap of 180-depth.
    // The low notch fixes the hand; turning end for end moves it too.
    let drilled = |id, x, y, depth: f64, notch| {
        let frame = Frame::new(DVec3::new(x, y, 190.), DVec3::X, DVec3::NEG_Y).unwrap();
        let drill = Cut::Remove(Shape::cylinder(frame, 8., 10. + depth).unwrap());
        part(id, "S", 100., 180., 1200., vec![notch, drill])
    };
    let notch = void([50., 0., 0.], [50., 10., 20.]);
    let a = drilled(1, 300., 32., 190., notch.clone());
    for (name, b, same) in [
        ("flush", drilled(2, 300., 32., 180., notch.clone()), true),
        ("beyond", drilled(2, 300., 32., 185., notch.clone()), true),
        (
            "just within",
            drilled(2, 300., 32., 179.9, notch.clone()),
            true,
        ),
        (
            "just beyond",
            drilled(2, 300., 32., 179.899, notch.clone()),
            false,
        ),
        (
            "mirror",
            drilled(2, 300., 68., 180., void([50., 90., 0.], [50., 10., 20.])),
            false,
        ),
        (
            "turned",
            drilled(2, 900., 68., 180., void([1100., 90., 0.], [50., 10., 20.])),
            true,
        ),
    ] {
        let numbers = number(&[a.clone(), b], &NumberingSettings::default()).unwrap();
        assert_eq!(numbers.number_of(1) == numbers.number_of(2), same, "{name}");
    }
    // Across 20 mm, moving each end by 0.08 mm gives atan(0.16/20)
    // = 0.458 degrees, though both ends are within 0.1 mm. A change of
    // 0.09 mm on the radius means 0.18 mm at the drill size.
    let thin = |id, x: f64, diameter, shift| {
        let start = DVec3::new(x - shift, 50., 20.);
        let frame = Frame::new(start, DVec3::Y, DVec3::new(20., 0., 2. * shift)).unwrap();
        let drill = Shape::cylinder(frame, diameter / 2., 30.).unwrap();
        part(id, "S", 100., 20., 1000., vec![Cut::Remove(drill)])
    };
    for (diameter, change, shift, count) in [
        (16., 0.18, 0., 2),
        (16., 0.1, 0., 1),
        (6., 0., 0.08, 2),
        (6., 0.09, 0.001, 1), // atan(0.002/20) = 0.0057 degrees
    ] {
        let pair = [
            thin(1, 500., diameter, 0.),
            thin(2, 500., diameter + change, shift),
        ];
        let groups = identical_groups(&pair, &IdentitySettings::default()).unwrap();
        assert_eq!(groups.len(), count, "{change} {shift}");
    }
    // The narrowest hole is first by size, but midway in position.
    // The outer two are 0.18 mm apart and cannot both join it.
    let field = [
        thin(1, 300., 6., 0.),
        thin(2, 299.91, 6.02, 0.),
        thin(3, 300.09, 6.04, 0.),
    ];
    let groups = identical_groups(&field, &IdentitySettings::default()).unwrap();
    assert_eq!(groups, vec![vec![1, 2], vec![3]]);
    // At 45 degrees from vertical the last point of the disk clears the
    // bottom 8 mm after the centre. Stopping at the centre leaves a lip.
    let slant = |id, extra| {
        let frame = Frame::new(DVec3::new(300., 32., 200.), DVec3::Y, DVec3::X + DVec3::Z).unwrap();
        let drill = Shape::cylinder(frame, 8., 200. * 2_f64.sqrt() + extra).unwrap();
        part(id, "S", 100., 180., 1200., vec![Cut::Remove(drill)])
    };
    let groups = identical_groups(
        &[slant(1, 0.), slant(2, 8.), slant(3, 18.)],
        &IdentitySettings::default(),
    )
    .unwrap();
    assert_eq!(groups, vec![vec![1], vec![2, 3]]);
    // At x = 50 + y both disks clear the slant after 318 mm from x=400.
    // In the finished blank (origin shifted by 50), only 370 clears x=0.
    // Keep distinct marks: BTLx cannot yet write the shorter one in reverse.
    let end = |id, depth| {
        let frame = Frame::new(DVec3::new(350., 40., 90.), DVec3::Y, DVec3::NEG_Z).unwrap();
        let drill = Shape::cylinder(frame, 8., depth).unwrap();
        part(
            id,
            "S",
            100.,
            180.,
            1200.,
            vec![trim([0., 0., 0.], [-1., 1., 0.]), Cut::Remove(drill)],
        )
    };
    let groups =
        identical_groups(&[end(1, 330.), end(2, 370.)], &IdentitySettings::default()).unwrap();
    assert_eq!(groups, vec![vec![1], vec![2]]);
}

#[test]
fn names_matter_by_setting() {
    let a = rafter(1);
    let mut b = rafter(2);
    b.name = "Bundsparren".into();
    assert_eq!(
        identical_groups(&[a.clone(), b.clone()], &IdentitySettings::default())
            .unwrap()
            .len(),
        2
    );
    let ignore = IdentitySettings {
        compare_names: false,
        ..IdentitySettings::default()
    };
    assert_eq!(identical_groups(&[a, b], &ignore).unwrap().len(), 1);
}

#[test]
fn material_section_and_volume_must_agree() {
    let a = rafter(1);
    let mut material = rafter(2);
    material.material = "GL24h".into();
    let mut section = rafter(3);
    section.section = Section::Rect {
        width: 60.0,
        height: 180.0,
    };
    let mut volume = rafter(4);
    volume.net_volume = Some(30_000_000.0);
    let mut unknown = rafter(5);
    unknown.net_volume = None;
    let groups = identical_groups(
        &[a, material, section, volume, unknown],
        &IdentitySettings::default(),
    )
    .unwrap();
    assert_eq!(groups, vec![vec![1, 5], vec![2], vec![3], vec![4]]);
    // Two battens of 15 mm whose heights differ by 0.08 mm, less than the tolerance of 0.1 mm. Their
    // volumes differ by 15 * 0.08 * 1000 = 1200 of 155 100 mm3, 0.8 percent, for that reason only.
    let batten = |id, height: f64| {
        let volume = 15.0 * height * 1000.0;
        with_volume(part(id, "Leiste", 15.0, height, 1000.0, vec![]), volume)
    };
    let groups = identical_groups(
        &[batten(1, 10.26), batten(2, 10.34)],
        &IdentitySettings::default(),
    )
    .unwrap();
    assert_eq!(groups, vec![vec![1, 2]]);
}

#[test]
fn round_beams_match_up_to_a_turn_about_the_axis() {
    // A cylinder runs along the Z axis of its frame, here the X axis of the world.
    let along_x = Frame::new(DVec3::ZERO, DVec3::Y, DVec3::Z).unwrap();
    assert!((along_x.z() - DVec3::X).length() < 1e-12);
    let round = |id, cuts| PartInput {
        section: Section::Round { diameter: 200.0 },
        blank: Shape::cylinder(along_x, 100.0, 4000.0).unwrap(),
        length: 4000.0,
        ..part(id, "Rundholz", 1.0, 1.0, 4000.0, cuts)
    };
    // Flat on top (normal +Z at z = 80) and a bore along Z through the axis at x = 1000.
    let bore_z = Cut::Remove(
        Shape::cylinder(
            Frame::WORLD.moved(DVec3::new(1000.0, 0.0, -150.0)).unwrap(),
            10.0,
            300.0,
        )
        .unwrap(),
    );
    let a = round(1, vec![trim([0.0, 0.0, 80.0], [0.0, 0.0, 1.0]), bore_z]);
    // Turned 90 degrees about X: (y, z) -> (-z, y): flat normal -Y at y = -80, bore along Y.
    let frame_y = Frame::new(DVec3::new(1000.0, 150.0, 0.0), DVec3::X, DVec3::Z).unwrap();
    assert!((frame_y.z() - DVec3::NEG_Y).length() < 1e-12);
    let b = round(
        2,
        vec![
            Cut::Remove(Shape::cylinder(frame_y, 10.0, 300.0).unwrap()),
            trim([0.0, -80.0, 0.0], [0.0, -1.0, 0.0]),
        ],
    );
    // Same bore, flat on the side the bore does not point to: different part.
    let c = round(
        3,
        vec![
            Cut::Remove(
                Shape::cylinder(
                    Frame::WORLD.moved(DVec3::new(1000.0, 0.0, -150.0)).unwrap(),
                    10.0,
                    300.0,
                )
                .unwrap(),
            ),
            trim([0.0, -80.0, 0.0], [0.0, -1.0, 0.0]),
        ],
    );
    let groups = identical_groups(&[a, b, c], &IdentitySettings::default()).unwrap();
    assert_eq!(groups, vec![vec![1, 2], vec![3]]);
}

#[test]
fn result_does_not_depend_on_input_order() {
    let mut parts = Vec::new();
    for i in 0..6u64 {
        let base = tenon_beam(10 * i + 1);
        parts.push(base.clone());
        parts.push(turned_z(&base, 10 * i + 2));
        parts.push(mirrored_y(&base, 10 * i + 3));
        let mut longer = tenon_beam(10 * i + 4);
        longer.length += (i % 3) as f64 * 50.0;
        longer.blank = Shape::block(Frame::WORLD, DVec3::new(longer.length, 60.0, 160.0)).unwrap();
        parts.push(longer);
    }
    let expected = number(&parts, &NumberingSettings::default()).unwrap();
    for seed in 1..20 {
        let got = number(&shuffled(&parts, seed), &NumberingSettings::default()).unwrap();
        assert_eq!(got, expected);
    }
    assert_eq!(expected.assignments.len(), parts.len());
}

#[test]
fn numbers_are_kept_and_new_parts_take_free_numbers() {
    let mut parts = vec![
        part(1, "A", 60.0, 120.0, 1000.0, vec![]),
        part(2, "B", 60.0, 120.0, 2000.0, vec![]),
        part(3, "C", 60.0, 120.0, 3000.0, vec![]),
        part(4, "C", 60.0, 120.0, 3000.0, vec![]),
    ];
    let first = number(&parts, &NumberingSettings::default()).unwrap();
    assert_eq!(
        first
            .assignments
            .iter()
            .map(|a| a.number)
            .collect::<Vec<_>>(),
        vec![1, 2, 3, 3]
    );
    for p in &mut parts {
        p.part_number = first.number_of(p.id);
    }
    // Delete part 2 and add D (shorter than all, no number yet).
    parts.remove(1);
    parts.push(part(9, "D", 60.0, 120.0, 500.0, vec![]));
    let second = number(&parts, &NumberingSettings::default()).unwrap();
    assert_eq!(second.number_of(1), Some(1));
    assert_eq!(second.number_of(3), Some(3));
    assert_eq!(second.number_of(4), Some(3));
    assert_eq!(second.number_of(9), Some(2)); // the gap, though D sorts first
    assert!(second.conflicts.is_empty());
    let after = NumberingSettings {
        fill_gaps: false,
        ..NumberingSettings::default()
    };
    assert_eq!(number(&parts, &after).unwrap().number_of(9), Some(4));
    let from_ten = NumberingSettings {
        start: 10,
        ..NumberingSettings::default()
    };
    // Old numbers below the start are no longer valid.
    let third = number(&parts, &from_ten).unwrap();
    assert_eq!(
        [1, 3, 9].map(|id| third.number_of(id).unwrap()),
        [11, 12, 10] // order by length: D(500) < A(1000) < C(3000)
    );
}

#[test]
fn restart_per_group_and_sort_order() {
    let mut a = part(1, "Y", 60.0, 120.0, 1000.0, vec![]);
    a.group = "B-Gruppe".into();
    let mut b = part(2, "X", 60.0, 120.0, 1000.0, vec![]);
    b.group = "A-Gruppe".into();
    let mut c = part(3, "Z", 80.0, 80.0, 500.0, vec![]);
    c.group = "A-Gruppe".into();
    let parts = [a, b, c];
    let plain = number(&parts, &NumberingSettings::default()).unwrap();
    // Group A first; within it section 60x120 before 80x80 (width, then height).
    assert_eq!([2, 3, 1].map(|id| plain.number_of(id).unwrap()), [1, 2, 3]);
    let restart = NumberingSettings {
        restart_per_group: true,
        ..NumberingSettings::default()
    };
    let r = number(&parts, &restart).unwrap();
    assert_eq!([1, 2, 3].map(|id| r.number_of(id).unwrap()), [1, 1, 2]);
    let by_id = NumberingSettings {
        order: NumberOrder::ElementId,
        ..NumberingSettings::default()
    };
    let i = number(&parts, &by_id).unwrap();
    assert_eq!([1, 2, 3].map(|id| i.number_of(id).unwrap()), [1, 2, 3]);
}

#[test]
fn conflicts_are_reported_and_resolved() {
    // Number 5 on three identical parts and on one other part: the group of three keeps it.
    let mut parts = vec![
        part(10, "A", 60.0, 120.0, 1000.0, vec![]),
        part(11, "A", 60.0, 120.0, 1000.0, vec![]),
        part(12, "A", 60.0, 120.0, 1000.0, vec![]),
        part(1, "B", 60.0, 120.0, 2000.0, vec![]),
    ];
    for p in &mut parts {
        p.part_number = Some(5);
    }
    let n = number(&parts, &NumberingSettings::default()).unwrap();
    assert_eq!(n.number_of(10), Some(5));
    assert_eq!(n.number_of(1), Some(1));
    assert_eq!(
        n.conflicts,
        vec![Conflict::NumberOnDifferentParts {
            group: String::new(),
            number: 5,
            kept: vec![10, 11, 12],
            renumbered: vec![1],
        }]
    );

    // Tie: the lowest element id keeps the number.
    let mut tie = vec![
        part(7, "A", 60.0, 120.0, 1000.0, vec![]),
        part(3, "B", 60.0, 120.0, 2000.0, vec![]),
    ];
    for p in &mut tie {
        p.part_number = Some(2);
    }
    let n = number(&tie, &NumberingSettings::default()).unwrap();
    assert_eq!((n.number_of(3), n.number_of(7)), (Some(2), Some(1)));

    // Identical parts with different numbers: the lower number wins the tie, the other is freed.
    let mut same = vec![
        part(1, "A", 60.0, 120.0, 1000.0, vec![]),
        part(2, "A", 60.0, 120.0, 1000.0, vec![]),
    ];
    same[0].part_number = Some(4);
    same[1].part_number = Some(3);
    let n = number(&same, &NumberingSettings::default()).unwrap();
    assert_eq!((n.number_of(1), n.number_of(2)), (Some(3), Some(3)));
    assert_eq!(
        n.conflicts,
        vec![Conflict::IdenticalPartsDiffer {
            group: String::new(),
            number: 3,
            renumbered: vec![1],
        }]
    );
}

#[test]
fn numbers_by_hand_are_no_conflict_but_push_others_off_them() {
    // 5 was given by hand to two parts that differ, and sits on a third one that the program numbered.
    // It goes from that one only. 9 was given to a part that is in no list now, so nobody else gets it.
    let mut parts = vec![
        part(1, "A", 60.0, 120.0, 1000.0, vec![]),
        part(2, "B", 60.0, 120.0, 2000.0, vec![]),
        part(3, "C", 60.0, 120.0, 3000.0, vec![]),
    ];
    for p in &mut parts {
        p.part_number = Some(5);
    }
    let settings = NumberingSettings {
        start: 9,
        by_hand: [(1, 5), (2, 5), (77, 9)].into(),
        ..NumberingSettings::default()
    };
    let n = number(&parts, &settings).unwrap();
    assert_eq!(
        [1, 2, 3].map(|id| n.number_of(id).unwrap()),
        [5, 5, 10],
        "{n:?}"
    );
    let from_one = NumberingSettings {
        start: 1,
        ..settings
    };
    let n = number(&parts, &from_one).unwrap();
    assert_eq!(n.number_of(3), Some(1));
    assert_eq!(
        n.conflicts,
        vec![Conflict::NumberOnDifferentParts {
            group: String::new(),
            number: 5,
            kept: vec![1],
            renumbered: vec![3],
        }]
    );
}

#[test]
fn empty_input() {
    let n = number(&[], &NumberingSettings::default()).unwrap();
    assert_eq!(n, Numbering::default());
    assert!(
        identical_groups(&[], &IdentitySettings::default())
            .unwrap()
            .is_empty()
    );
    let context = ListContext {
        numbering: Some(&n),
        materials: &Materials::default(),
        oversize: &OversizeRules::default(),
        missing_volume: MissingVolume::Gross,
        numbers: &BTreeSet::new(),
        language: Language::German,
    };
    for layout in builtin_layouts() {
        let table = build_list(&[], &layout, &context).unwrap().table;
        assert!(table.rows.is_empty());
        assert_eq!(table.totals.len(), table.columns.len());
        assert!(list_to_csv(&table, &CsvSettings::german()).is_ok());
    }
}

#[test]
fn bad_input_is_an_error() {
    let a = rafter(1);
    let b = rafter(1);
    assert_eq!(
        number(&[a.clone(), b], &NumberingSettings::default()),
        Err(ListError::DuplicateId(1))
    );
    let mut bad = rafter(2);
    bad.length = f64::NAN;
    assert!(matches!(
        number(&[bad], &NumberingSettings::default()),
        Err(ListError::BadValue { id: 2, .. })
    ));
    let mut settings = NumberingSettings::default();
    settings.identity.length_tolerance = -1.0;
    assert!(number(&[a], &settings).is_err());
}

fn sample_table() -> Table {
    let col = |key, en, de, unit| Column {
        key,
        label: Text::new(en, de),
        unit,
    };
    Table {
        columns: vec![
            col("name", "Name", "Name", ""),
            col("length", "Length", "Länge", "mm"),
            col("mass", "Mass", "Masse", "kg"),
        ],
        rows: vec![
            vec![
                Cell::Text("Sparren; \"links\"".into()),
                Cell::Number {
                    value: 3464.1,
                    decimals: 1,
                },
                Cell::Number {
                    value: 12.5,
                    decimals: 3,
                },
            ],
            vec![
                Cell::Text("=SUM(A1)".into()),
                Cell::Number {
                    value: -0.0004,
                    decimals: 3,
                },
                Cell::Integer(7),
            ],
        ],
        totals: vec![
            Cell::Text("Σ".into()),
            Cell::Empty,
            Cell::Number {
                value: 12.5,
                decimals: 3,
            },
        ],
    }
}

/// Another program may separate at another sign than the file does.
#[test]
fn csv_text_is_quoted_and_guarded_for_every_separator() {
    for (text, cell) in [
        ("Sparren 1.2", "Sparren 1.2"),
        ("a,b", "\"a,b\""),
        ("a;b", "\"a;b\""),
        ("a\tb", "\"a\tb\""),
        ("a\nb", "\"a\nb\""),
        ("a=1", "a=1"),
        ("a,=1", "\"a,'=1\""),
        ("a; @1;b", "\"a;' @1;b\""),
        ("=1\t+f(2)", "\"'=1\t'+f(2)\""),
        ("EG, +2,80 m", "\"EG, +2,80 m\""),
        ("Riegel, -20 mm", "\"Riegel, -20 mm\""),
    ] {
        let table = Table {
            rows: vec![vec![Cell::Text(text.into()), Cell::Empty, Cell::Empty]],
            ..sample_table()
        };
        for (settings, end) in [
            (CsvSettings::german(), ";;\r\n"),
            (CsvSettings::international(), ",,\r\n"),
        ] {
            let file = String::from_utf8(to_csv(&table, &settings).unwrap()).unwrap();
            assert!(file.contains(&format!("\r\n{cell}{end}")), "{file:?}");
        }
    }
}

#[test]
fn csv_bytes_german_and_international() {
    let table = sample_table();
    let german = to_csv(&table, &CsvSettings::german()).unwrap();
    let expected = "\u{feff}Name;Länge [mm];Masse [kg]\r\n\"Sparren; \"\"links\"\"\";3464,1;12,500\r\n'=SUM(A1);0,000;7\r\nΣ;;12,500\r\n";
    assert_eq!(german, expected.as_bytes());
    assert_eq!(&german[..3], &[0xEF, 0xBB, 0xBF]);

    let international = to_csv(&table, &CsvSettings::international()).unwrap();
    let expected = "\u{feff}Name,Length [mm],Mass [kg]\r\n\"Sparren; \"\"links\"\"\",3464.1,12.500\r\n'=SUM(A1),0.000,7\r\nΣ,,12.500\r\n";
    assert_eq!(international, expected.as_bytes());

    let plain = CsvSettings {
        bom: false,
        crlf: false,
        language: Language::English,
        ..CsvSettings::german()
    };
    let bytes = to_csv(&table, &plain).unwrap();
    assert!(bytes.starts_with(b"Name;Length [mm];Mass [kg]\n"));
    assert!(!bytes.contains(&b'\r'));
}

#[test]
fn csv_settings_are_checked() {
    let table = sample_table();
    let same = CsvSettings {
        decimal: ';',
        ..CsvSettings::german()
    };
    assert!(to_csv(&table, &same).is_err());
    let quote = CsvSettings {
        separator: '"',
        ..CsvSettings::german()
    };
    assert!(to_csv(&table, &quote).is_err());
}

#[test]
fn csv_text_is_not_a_formula_but_numbers_stay_numbers() {
    let cells = [
        "=1+1",
        "+1",
        "-1",
        "@SUM(A1)",
        "\tx",
        "\rx",
        "  =1",
        "=cmd|' /C calc'!A0",
    ];
    let table = Table {
        columns: vec![Column {
            key: "t",
            label: Text::new("T", "T"),
            unit: "",
        }],
        rows: cells
            .iter()
            .map(|c| vec![Cell::Text((*c).into())])
            .chain([
                vec![Cell::Number {
                    value: -5.0,
                    decimals: 1,
                }],
                vec![Cell::Integer(-3)],
                vec![Cell::Text("plain".into())],
                vec![Cell::Text("a-b=c".into())],
            ])
            .collect(),
        totals: vec![],
    };
    let out = String::from_utf8(to_csv(&table, &CsvSettings::international()).unwrap()).unwrap();
    let lines: Vec<&str> = out.trim_start_matches('\u{feff}').split("\r\n").collect();
    assert_eq!(lines[1], "'=1+1");
    assert_eq!(lines[2], "'+1");
    assert_eq!(lines[3], "'-1");
    assert_eq!(lines[4], "'@SUM(A1)");
    assert_eq!(lines[5], "\"'\tx\"");
    assert!(out.contains("\"'\rx\""));
    assert!(out.contains("'  =1"));
    assert!(out.contains("'=cmd|' /C calc'!A0"));
    assert!(out.ends_with("-5.0\r\n-3\r\nplain\r\na-b=c\r\n"));
}

#[test]
#[ignore = "timing; run with --release -- --ignored --nocapture"]
fn five_thousand_parts() {
    let mut parts = Vec::new();
    for i in 0..5000u64 {
        let kind = i % 100;
        let base = part(
            i + 1,
            "Sparren",
            60.0,
            160.0,
            3000.0 + kind as f64 * 10.0,
            vec![
                void([100.0 + kind as f64, 0.0, 0.0], [80.0, 30.0, 20.0]),
                trim([3000.0 + kind as f64 * 10.0, 0.0, 0.0], [COS30, 0.0, -0.5]),
            ],
        );
        parts.push(if i % 2 == 0 {
            turned_z(&base, i + 1)
        } else {
            base
        });
    }
    let parts = shuffled(&parts, 7);
    let start = std::time::Instant::now();
    let n = number(&parts, &NumberingSettings::default()).unwrap();
    println!("5000 parts: numbering in {:?}", start.elapsed());
    assert_eq!(n.classes.len(), 100);
}
