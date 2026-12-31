//! Finished parts held against each other. The sizes of the differences follow from the cuts by hand.

use super::*;

/// A beam 3000 long, 100 wide and 200 high along X, or a panel with the outline of an L.
fn part(element: Element, cuts: &[JointParams]) -> (Element, Part) {
    let mut model = Model::new();
    let id = model.add_element(element.clone()).unwrap();
    for cut in cuts {
        model.add_joint(cut.remapped(&|_| id)).unwrap();
    }
    let part = model.part(id).unwrap();
    assert!(part.issues.is_empty(), "{:?}", part.issues);
    (element, part)
}

/// Cuts the end of the beam at `x` at its middle height, its top edge ahead by `lean` to 1.
fn end(x: f64, lean: f64) -> JointParams {
    JointParams::PlaneCut(PlaneCut {
        element: ElementId(1),
        point: v([x, 50.0, 100.0]),
        normal: v([1.0, 0.0, -lean]),
        keep: v([0.0, 50.0, 100.0]),
    })
}

/// A notch across the lower side, from 1000 to 1100.
fn notch(depth: f64) -> JointParams {
    let sides = [
        ([1000.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
        ([1100.0, 0.0, 0.0], [-1.0, 0.0, 0.0]),
        ([0.0, 0.0, depth], [0.0, 0.0, -1.0]),
    ];
    let sides = sides.map(|(point, away)| RecessSide {
        point: v(point),
        away: v(away),
    });
    JointParams::Recess(Recess {
        element: ElementId(1),
        sides: sides.to_vec(),
        counted: None,
    })
}

#[test]
fn finished_parts_differ_by_what_is_sawn() {
    let beam = |x: f64| {
        let mut beam = beam_element(100.0, 200.0, 3000.0);
        beam.frame = frame([x, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        beam
    };
    // With a corner to the inside; its other half goes 400 or a bit more far.
    let panel = |reach: f64| {
        let corners = [
            [0.0, 0.0],
            [1000.0, 0.0],
            [1000.0, 300.0],
            [reach, 300.0],
            [reach, 900.0],
            [0.0, 900.0],
        ];
        let outline = Region::new(corners.map(DVec2::from).to_vec(), Vec::new()).unwrap();
        Element::panel(
            frame([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            outline,
            18.0,
        )
        .unwrap()
    };
    let plumb = || end(2900.0, 0.0);
    let cases = [
        (
            "the same",
            part(beam(0.0), &[plumb()]),
            part(beam(0.0), &[plumb()]),
            false,
        ),
        (
            "a cut in the air",
            part(beam(0.0), &[plumb()]),
            part(beam(0.0), &[plumb(), end(2950.0, 0.1)]),
            false,
        ),
        (
            "a notch of 0.05",
            part(beam(0.0), &[]),
            part(beam(0.0), &[notch(0.05)]),
            false,
        ),
        (
            "shorter by 0.05",
            part(beam(0.0), &[plumb()]),
            part(beam(0.0), &[end(2899.95, 0.0)]),
            false,
        ),
        (
            "shorter by 0.2",
            part(beam(0.0), &[plumb()]),
            part(beam(0.0), &[end(2899.8, 0.0)]),
            true,
        ),
        (
            "another angle",
            part(beam(0.0), &[plumb()]),
            part(beam(0.0), &[end(2900.0, 0.002)]),
            true,
        ),
        (
            "a notch",
            part(beam(0.0), &[]),
            part(beam(0.0), &[notch(40.0)]),
            true,
        ),
        (
            "a deeper notch",
            part(beam(0.0), &[notch(40.0)]),
            part(beam(0.0), &[notch(40.2)]),
            true,
        ),
        (
            "moved by 0.2",
            part(beam(0.0), &[]),
            part(beam(0.2), &[]),
            true,
        ),
        (
            "the same panel",
            part(panel(400.0), &[]),
            part(panel(400.05), &[]),
            false,
        ),
        (
            "a wider panel",
            part(panel(400.0), &[]),
            part(panel(400.2), &[]),
            true,
        ),
    ];
    for (name, (one, was), (other, is), differs) in cases {
        let view = one.frame;
        let was = Finished::of(&was, &one.frame, &view).unwrap();
        let is = Finished::of(&is, &other.frame, &view).unwrap();
        assert_eq!(was.differs(&is, 0.1), differs, "{name}");
        assert_eq!(
            is.differs(&was, 0.1),
            differs,
            "{name}, the other way round"
        );
    }
    // Leaning by 0.5 to 1, the top edge is 100 / 2 = 50 ahead of the middle.
    let (element, leaning) = part(beam(0.0), &[end(2900.0, 0.5)]);
    let leaning = Finished::of(&leaning, &element.frame, &element.frame).unwrap();
    let (from, to) = leaning.reach(DVec3::X);
    assert!(
        from.abs() < 1e-6 && (to - 2950.0).abs() < 1e-6,
        "{from} {to}"
    );
}
