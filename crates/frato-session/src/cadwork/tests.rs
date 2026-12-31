//! What a part of a cadwork file becomes, from its shape and from what the database says.

use std::f64::consts::TAU;

use frato_geom::brep::{Edge, EdgeUse, Face, Piece};
use frato_io_cadwork::{
    Bore, Counterbore, Drilling as Hole, EndShape, EndType, EndTypeUse, Fastener as Steel,
    FastenerKind as Is, Frame as Axes, Parent, Project, Section as Stated,
};
use frato_lists::Direction;
use frato_timber::{Kind, Model};

use super::axes::Taken;
use super::*;

#[path = "../../../frato-geom/tests/bodies/mod.rs"]
mod made;

fn close(a: DVec3, b: DVec3, gap: f64) -> bool {
    (a - b).abs().max_element() <= gap
}

fn axis() -> Frame {
    // X looks up, Y back.
    Frame::new(DVec3::new(500.0, 20.0, 1000.0), DVec3::Z, DVec3::Y).unwrap()
}

fn given(shape: SectionShape, [length, width, height]: [f64; 3]) -> Given {
    let frame = axis();
    let vector = |v: DVec3| v.to_array();
    Given {
        id: 1,
        kind: ElementKind::Solid,
        raw_type: 0,
        raw_flags: 0,
        raw_envelope: 0,
        name: None,
        group: None,
        subgroup: None,
        comment: None,
        article: None,
        material: None,
        user_attributes: Vec::new(),
        other_attributes: Vec::new(),
        production_number: None,
        part_number: None,
        assembly_number: None,
        quantity: None,
        section: Some(Stated {
            shape,
            width,
            height,
        }),
        profile: None,
        length: Some(length),
        frame: Some(Axes {
            origin: vector(frame.origin()),
            x: vector(frame.x()),
            y: vector(frame.y()),
            z: vector(frame.z()),
        }),
        axis: None,
        points: Vec::new(),
        volume: None,
        centre_of_gravity: None,
        end_types: Vec::new(),
        drillings: Vec::new(),
        fasteners: Vec::new(),
        start_end_type: None,
        end_end_type: None,
        bore: None,
        auxiliary: None,
        text: None,
        colour: None,
        visibility: Visibility::Visible,
        parents: Vec::new(),
        joined: None,
        ifc_guid: None,
        body: Some(1),
    }
}

/// A shape with its origin at `corner` seen from the axis, as it stands in the model.
fn placed(brep: &Brep, corner: DVec3) -> Brep {
    let place = shifted(&axis(), corner).unwrap();
    brep.seen_from(&place.relative(&Frame::WORLD).unwrap())
        .unwrap()
}

/// A rod about the X axis.
fn rod(length: f64, radius: f64) -> Brep {
    let mut brep = Brep {
        tolerance: 1e-3,
        ..Brep::default()
    };
    let round = |x: f64| Frame::new(DVec3::X * x, DVec3::Y, DVec3::Z).unwrap();
    for x in [0.0, length] {
        let point = brep.vertices.len() as u32;
        brep.vertices.push(DVec3::new(x, radius, 0.0));
        brep.edges.push(Edge {
            curve: Curve::Circle {
                frame: round(x),
                radius,
            },
            range: [0.0, TAU],
            vertices: [point; 2],
        });
    }
    let ring = |edge, forward| Loop::Edges(vec![EdgeUse { edge, forward }]);
    let mut face = |surface, forward, loops| {
        brep.faces.push(Face {
            surface,
            forward,
            loops,
        });
    };
    let frame = round(0.0);
    let around = Surface::Cylinder { frame, radius };
    face(around, true, vec![ring(0, true), ring(1, false)]);
    face(Surface::Plane(round(0.0)), false, vec![ring(0, false)]);
    face(Surface::Plane(round(length)), true, vec![ring(1, true)]);
    brep.pieces.push(Piece {
        shells: vec![vec![0, 1, 2]],
    });
    brep
}

/// With the number of cuts and of the planes of notches, and the area of the outline: 400 and 350 by 100 are 37 500 mm2.
#[derive(Clone, Copy)]
enum Becomes {
    Beam(usize, usize),
    Panel(f64),
    Body,
    Surface,
}

#[test]
fn timber_with_straight_cuts_becomes_beams_and_panels() {
    use Becomes::{Beam as B, Body as K, Panel as P, Surface as S};
    use SectionShape::{Free, Rectangle, Round};
    let bar = [[0.0, 0.0], [400.0, 0.0], [400.0, 100.0], [0.0, 100.0]];
    let bevelled = [[0.0, 0.0], [400.0, 0.0], [350.0, 100.0], [0.0, 100.0]];
    let steep = [[0.0, 0.0], [400.0, 0.0], [300.0, 100.0], [100.0, 100.0]];
    // Two cuts that meet a little beyond the end of the timber, as the rounding of a file has it.
    let pointed = [
        [0.0, 0.0],
        [350.0, 0.0],
        [400.0001, 40.0],
        [350.0, 100.0],
        [0.0, 100.0],
    ];
    let notched = [
        [0.0, 0.0],
        [400.0, 0.0],
        [400.0, 50.0],
        [300.0, 50.0],
        [300.0, 100.0],
        [0.0, 100.0],
    ];
    let hooked = [
        [0.0, 0.0],
        [400.0, 0.0],
        [400.0, 100.0],
        [200.0, 100.0],
        [200.0, 40.0],
        [100.0, 40.0],
        [100.0, 60.0],
        [150.0, 60.0],
        [150.0, 100.0],
        [0.0, 100.0],
    ];
    let bore: &[_] = &[([60.0, 50.0], 10.0)];
    let long = [400.0, 100.0, 60.0];
    let flat = [400.0, 100.0, 18.0];
    let prism = |corners: &[[f64; 2]], holes: &[([f64; 2], f64)], size: [f64; 3]| {
        made::prism(corners, holes, size[2])
    };
    // Its section, its shape from the corner of the timber, and the size that the lists get.
    let cases = [
        (
            "uncut",
            Rectangle,
            long,
            prism(&bar, &[], long),
            B(0, 0),
            long,
        ),
        (
            "bevelled",
            Rectangle,
            long,
            prism(&bevelled, &[], long),
            B(1, 0),
            long,
        ),
        (
            "cut at both ends",
            Rectangle,
            long,
            prism(&steep, &[], long),
            B(2, 0),
            long,
        ),
        (
            "pointed",
            Rectangle,
            long,
            prism(&pointed, &[], long),
            B(2, 0),
            long,
        ),
        (
            "notched",
            Rectangle,
            long,
            prism(&notched, &[], long),
            B(0, 2),
            long,
        ),
        (
            "wider at the ground of its notch",
            Rectangle,
            long,
            prism(&hooked, &[], long),
            K,
            long,
        ),
        ("drilled", Rectangle, long, prism(&bar, bore, long), K, long),
        ("open", Rectangle, long, made::open_box(long), S, long),
        // A box that is shorter than its timber has been cut.
        (
            "cut off",
            Rectangle,
            [500.0, 100.0, 60.0],
            prism(&bar, &[], long),
            K,
            [500.0, 100.0, 60.0],
        ),
        // It sticks out of the stated timber, so the shape is right.
        (
            "larger than stated",
            Rectangle,
            [380.0, 100.0, 60.0],
            prism(&bar, &[], long),
            K,
            long,
        ),
        (
            "thick sheet",
            Free,
            long,
            prism(&bar, &[], long),
            P(40_000.0),
            long,
        ),
        (
            "sheet",
            Free,
            flat,
            prism(&bevelled, &[], flat),
            P(37_500.0),
            flat,
        ),
        (
            "drilled sheet",
            Free,
            flat,
            prism(&bar, bore, flat),
            K,
            flat,
        ),
        (
            "round",
            Round,
            [900.0, 80.0, 80.0],
            rod(900.0, 40.0),
            B(0, 0),
            [900.0, 80.0, 80.0],
        ),
        (
            "thinner than stated",
            Round,
            [900.0, 90.0, 90.0],
            rod(900.0, 40.0),
            K,
            [900.0, 90.0, 90.0],
        ),
    ];
    for (name, shape, stated, brep, expected, size) in cases {
        let given = given(shape, stated);
        // Its place in the drawing: the corner of a prism is the corner of the timber.
        let corner = if shape == Round {
            DVec3::ZERO
        } else {
            DVec3::new(0.0, -stated[1] / 2.0, -stated[2] / 2.0)
        };
        let standing = placed(&brep, corner);
        let found = element_of(&given, &standing, &mut Known::default(), "cadwork").unwrap();
        let (element, carving) = (found.element, found.carving);
        let (became, count) = match expected {
            B(cuts, sides) => (Became::Beam, (cuts, sides)),
            P(_) => (Became::Panel, (0, 0)),
            K => (Became::Body, (0, 0)),
            S => (Became::Surface, (0, 0)),
        };
        let there = (carving.cuts.len(), carving.notches.iter().flatten().count());
        assert_eq!((found.became, there), (became, count), "{name}");
        // A cut runs through four corners of the prism, and the others lie behind it.
        for cut in carving.cuts {
            let corners = brep.vertices.iter().map(|v| cut.signed_distance(*v));
            let (on, off): (Vec<_>, Vec<_>) = corners.partition(|gap| gap.abs() < 1e-3);
            assert!(on.len() == 4 && off.iter().all(|gap| *gap < 0.0), "{name}");
            // At the end itself, or a splinter of its face would be left.
            let tip = cut.signed_distance(DVec3::new(400.0, 40.0, 0.0));
            assert!(name != "pointed" || tip.abs() < 1e-9, "{tip}");
        }
        let (found, corners) = match &element.kind {
            Kind::Beam { section, length } => {
                let size = DVec3::new(*length, section.width(), section.height());
                (size, vec![DVec3::ZERO, size])
            }
            Kind::Panel { outline, thickness } => {
                let P(area) = expected else { panic!("{name}") };
                assert!((outline.area() - area).abs() < 1e-6, "{name}");
                let ring = outline.outer().iter();
                let corners: Vec<_> = ring
                    .flat_map(|p| [p.extend(0.0), p.extend(*thickness)])
                    .collect();
                (DVec3::from(size), corners)
            }
            Kind::Body(body) => {
                let bounds = body.brep.bounds().unwrap();
                (body.size(), vec![bounds.min, bounds.max])
            }
        };
        assert!(close(found, DVec3::from(size), 1e-9), "{name}: {found}");
        // It stands where the shape stands.
        let world = corners.iter().map(|p| element.frame.point_to_world(*p));
        let (low, high) = world.fold(
            (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
            |(low, high), p| (low.min(p), high.max(p)),
        );
        let real = standing.bounds().unwrap();
        assert!(
            close(low, real.min, 1e-3) && close(high, real.max, 1e-3),
            "{name}"
        );
    }
}

#[test]
fn a_wall_is_an_assembly_and_not_a_piece_of_wood() {
    use ElementKind::{
        AuxiliarySolid, ConnectorAxis, Node, Opening, Roof, Scene, Solid, Storey, Wall,
    };
    let member = |id| Parent {
        id,
        relation: Relation::Member,
    };
    // Number, kind, group and subgroup, wall that it names.
    let given = [
        (1, Wall, "EG W1", None),
        (2, Solid, "", Some(1)),
        (3, Solid, "EG W2", Some(1)),
        // Nobody names it, so the parts of the same group and subgroup belong to it.
        (4, Roof, "DG D1", None),
        (5, Solid, "DG D1", None),
        (6, Solid, "DG D2", None),
        // A wall without parts is solid timber.
        (7, Wall, "EG W3", None),
        (8, Opening, "EG W1", None),
        (9, AuxiliarySolid, "", None),
        (10, Scene, "", None),
        (11, Node, "", None),
        // It lies in all of them and says nothing about holes.
        (12, ConnectorAxis, "", None),
        (13, Storey, "", None),
    ];
    let size = [400.0, 100.0, 60.0];
    let elements = given.map(|(id, kind, group, parent)| {
        let mut words = group.split(' ').map(str::to_owned);
        Given {
            id,
            kind,
            group: words.next(),
            subgroup: words.next(),
            production_number: Some(40 + id as u32),
            parents: parent.map(member).into_iter().collect(),
            visibility: Visibility::Hidden,
            body: Some(id as i32),
            ..self::given(SectionShape::Rectangle, size)
        }
    });
    // One is cut from 400 below to 350 above, another has a step from 300 on above 50.
    let bevelled = [[0.0, 0.0], [400.0, 0.0], [350.0, 100.0], [0.0, 100.0]];
    let stepped = [
        [0.0, 0.0],
        [400.0, 0.0],
        [400.0, 50.0],
        [300.0, 50.0],
        [300.0, 100.0],
        [0.0, 100.0],
    ];
    let bodies = given.map(|(id, ..)| {
        let brep = match id {
            5 => made::prism(&stepped, &[], 60.0),
            6 => made::prism(&bevelled, &[], 60.0),
            _ => made::cuboid(size),
        };
        AcisBody {
            id: Some(id),
            brep: placed(&brep, DVec3::new(0.0, -50.0, -30.0)),
            ..AcisBody::default()
        }
    });
    let mut file = CadworkFile {
        program: None,
        database_version: Some((19, 47)),
        project: Project::default(),
        solids: None,
        elements: elements.to_vec(),
        materials: Vec::new(),
        notes: Vec::new(),
    };
    // Cut 30 longer at one end and 20 at the other; and a tenon, of which the shape says nothing.
    let used = |name: &str, shape, measures| EndTypeUse {
        end_type: EndType {
            shape,
            name: name.to_owned(),
        },
        measures,
        end: None,
        origin: [0.0; 3],
        direction: [0.0, 0.0, 1.0],
        counterparts: Vec::new(),
    };
    let longer = |by| {
        used(
            "Zugabe",
            EndShape::Lengthening,
            EndMeasures::Lengthening(by),
        )
    };
    file.elements[1].end_types = vec![longer(30.0), longer(20.0)];
    file.elements[1].parents.push(Parent {
        id: 13,
        relation: Relation::Storey,
    });
    file.elements[12].text = Some("Erdgeschoss".into());
    file.elements[2].end_types = vec![used("Zapfen", EndShape::Tenon, EndMeasures::Unknown)];
    let model = AcisModel {
        scale: 1.0,
        tolerance: 1e-3,
        bodies: bodies.to_vec(),
        notes: Vec::new(),
    };
    let mut import = take_over(&file, &model, Language::German);
    assert_eq!(import.source, "cadwork 19");
    let places = |import: &Import| [import.parts[0].element.frame.origin(), import.axes[0].start];
    let before = places(&import);
    let by = DVec3::new(10.0, 20.0, 30.0);
    import.shift(by).unwrap();
    assert_eq!(places(&import), before.map(|place| place + by));
    let listed = import.parts.iter().map(|part| {
        let auxiliary = part.element.role == frato_timber::Role::Auxiliary;
        (part.id, !auxiliary)
    });
    assert_eq!(
        listed.collect::<Vec<_>>(),
        [
            (1, false),
            (2, true),
            (3, true),
            (4, false),
            (5, true),
            (6, true),
            (7, true),
            (8, false),
            (9, false),
        ]
    );
    let told = |import: &Import, words: &str| {
        let mut details = import.details.iter();
        details.any(|note| note.de.contains(words))
    };
    assert!(told(&import, "Hilfsgeometrie (1)"), "{:?}", import.details);

    let mut doc = Doc::default();
    import.fill(&mut doc, &mut Outcome::default()).unwrap();
    let oversize = doc.names.oversize_rules().parts;
    let oversize: Vec<_> = oversize.iter().map(|(id, own)| (*id, own.length)).collect();
    assert_eq!(oversize, [(2, Direction::new(50.0, 0.0))]);
    assert!(told(&import, "nicht übernommen sind: Zapfen (1)."));
    let numbered: Vec<u64> = doc.numbers[PRODUCTION].keys().map(|id| id.0).collect();
    assert_eq!(numbered, [2, 3, 5, 6, 7]);
    let walls = doc.assemblies.iter().map(|assembly| {
        let parts: Vec<u64> = assembly.members.iter().map(|id| id.0).collect();
        (assembly.name.clone(), assembly.number, parts)
    });
    assert_eq!(
        walls.collect::<Vec<_>>(),
        [
            ("EG W1".to_owned(), Some(41), vec![1, 2, 3]),
            ("DG D1".to_owned(), Some(44), vec![4, 5]),
        ]
    );

    let elements = doc.model.elements();
    let storeys = elements.map(|(id, element)| (id.0, element.attributes.storey.as_str()));
    let storeys: Vec<_> = storeys.filter(|(_, name)| !name.is_empty()).collect();
    assert_eq!(storeys, [(2, "Erdgeschoss")]);

    let joints: Vec<_> = doc.model.joints().map(|joint| &joint.params).collect();
    let [JointParams::Recess(step), JointParams::PlaneCut(cut)] = joints.as_slice() else {
        panic!("{joints:?}");
    };
    assert_eq!((step.element, cut.element), (ElementId(5), ElementId(6)));
    let is_gone = |x: f64, y: f64| {
        let at = DVec3::new(x, y, 30.0);
        let mut sides = step.sides.iter();
        sides.all(|side| (at - side.point).dot(side.away) > 0.0)
    };
    let around = [(301.0, 51.0), (299.0, 51.0), (301.0, 49.0)];
    assert_eq!(around.map(|(x, y)| is_gone(x, y)), [true, false, false]);
    let ahead = |x: f64, y: f64| (DVec3::new(x, y, 30.0) - cut.point).dot(cut.normal);
    assert!(ahead(400.0, 0.0).abs() < 1e-6 && ahead(350.0, 100.0).abs() < 1e-6);
    let kept = (cut.keep - cut.point).dot(cut.normal);
    assert!(kept * ahead(0.0, 0.0) > 0.0, "the long side stays");

    // What is hidden in the file, what is hidden here, and what the second sentence says. The
    // numbers 1 and 4 are envelopes, 8 is an opening and 9 an auxiliary solid.
    let cases = [
        (
            &[][..],
            &[1, 4, 8, 9][..],
            "Ausgeblendet: 4 Hüllen, Öffnungen und Hilfskörper; „Alles zeigen“ blendet alles ein.",
        ),
        (
            &[3, 7],
            &[1, 3, 4, 7, 8, 9],
            "Ausgeblendet: 2 Bauteile wie in cadwork und 4 Hüllen, Öffnungen und Hilfskörper; „Alles zeigen“ blendet alles ein.",
        ),
        // The envelope whose parts are all hidden covers nothing.
        (
            &[2, 3, 4, 8, 9],
            &[2, 3, 4, 8, 9],
            "Ausgeblendet: 5 Bauteile; „Alles zeigen“ blendet alles ein.",
        ),
        // Nothing else is left to be seen.
        (
            &[1, 2, 3, 4, 5, 6, 7],
            &[1, 2, 3, 4, 5, 6, 7],
            "Ausgeblendet: 7 Bauteile; „Alles zeigen“ blendet alles ein.",
        ),
        (
            &[1, 2, 3, 4, 5, 6, 7, 8, 9],
            &[1, 4, 8, 9],
            "In cadwork sind alle Bauteile ausgeblendet, hier nur 4 Hüllen, Öffnungen und Hilfskörper.",
        ),
    ];
    for (there, here, sentence) in cases {
        for given in &mut file.elements {
            let is_hidden = there.contains(&given.id);
            given.visibility = if is_hidden {
                Visibility::Hidden
            } else {
                Visibility::Visible
            };
        }
        let import = take_over(&file, &model, Language::German);
        let mut outcome = Outcome::default();
        let hidden = import.fill(&mut Doc::default(), &mut outcome);
        let hidden: Vec<i64> = hidden.unwrap().iter().map(|id| id.0 as i64).collect();
        assert_eq!(hidden, here, "{there:?}");
        // Three sentences and no more; the axis and the tenon are what is missing.
        let notes: Vec<&str> = outcome.notes.iter().map(|note| note.de.as_str()).collect();
        assert_eq!(
            notes,
            [
                "Aus cadwork 19: 5 Balken und 4 Körper.",
                sentence,
                "Fehlt oder ist unsicher: 1 Bolzen oder Schraube, 1 Verbindung aus Endtypen und anderes; siehe Meldungen.",
            ]
        );
    }
}

/// A sill of 60 mm on 25 mm of mortar, 5 mm of sealing strip and a slab of 200 mm, whose top is at 10,
/// and in the sill the steel of a connector, which cadwork joined with the axis.
fn stack() -> (Model, Vec<(ElementId, Option<i64>)>) {
    let mut model = Model::new();
    let mut add = |low: f64, height: f64, joined| {
        let frame = Frame::WORLD.moved(DVec3::Z * low).unwrap();
        let section = Section::Rect {
            width: 300.0,
            height,
        };
        let element = Element::beam(frame, section, 400.0).unwrap();
        (model.add_element(element).unwrap(), joined)
    };
    let parts = vec![
        add(40.0, 60.0, None),
        add(15.0, 25.0, None),
        add(10.0, 5.0, None),
        add(-190.0, 200.0, None),
        add(40.0, 45.0, Some(7)),
    ];
    (model, parts)
}

#[test]
fn bolts_and_bores_find_their_parts() {
    let hole = |diameter: f64| Hole {
        diameter: (diameter > 0.0).then_some(diameter),
        counterbore_start: None,
        counterbore_end: None,
    };
    let pocket = |diameter, depth| {
        Some(Counterbore {
            diameter,
            depth,
            is_conical: false,
        })
    };
    let steel = |kind, name: &str, part| Steel {
        kind,
        name: name.to_owned(),
        norm: String::new(),
        strength: String::new(),
        part,
    };
    let bolt = |kind| vec![steel(kind, "Bolzen M12", None)];
    let nut = |part| [Is::Washer, Is::Nut].map(|kind| steel(kind, "", Some(part)));
    let anchor = [
        hole(40.0),
        Hole {
            counterbore_end: pocket(30.0, 12.5),
            ..hole(12.0)
        },
        hole(12.0),
    ];
    let taken = |whole, holes_only, guessed, loose, unfit| Taken {
        whole,
        holes_only,
        guessed,
        loose,
        unfit,
    };
    let (whole, holes, unfit) = (
        taken(1, 0, 0, 0, 0),
        taken(0, 1, 0, 0, 0),
        taken(0, 0, 0, 0, 1),
    );
    // The parts in the model, where the axis starts above the ground, and how long it runs down. The
    // sill reaches from 100 to 40, the slab from 10 to -190.
    let cases = [
        // The file knows the core of 5 mm, the name the size it is sold by.
        (
            "screw",
            &[1, 4][..],
            (100.0, 160.0, 5.0),
            vec![hole(0.0), hole(0.0)],
            vec![steel(Is::Screw, "Schraube TG Ø8", None)],
            whole,
            &["Screw 8 x 160, holes 0 and 0, head 0 None, nut 0 None in [1, 4]"][..],
        ),
        // It begins 20 mm below the top of the sill, inside the wide hole for the connector.
        (
            "hanger bolt",
            &[1, 4, 5],
            (80.0, 220.0, 12.0),
            vec![hole(40.0), hole(8.0)],
            bolt(Is::Screw),
            whole,
            &["Screw 12 x 220, holes 40 and 8, head 20 Some(40.0), nut 0 None in [1, 4]"],
        ),
        (
            "bolt",
            &[1, 4],
            (100.0, 320.0, 12.0),
            vec![
                hole(14.0),
                Hole {
                    counterbore_end: pocket(50.0, 21.0),
                    ..hole(14.0)
                },
            ],
            [bolt(Is::Bolt), nut(2).to_vec()].concat(),
            whole,
            &["Bolt 12 x 320, holes 14 and 0, head 0 None, nut 21 Some(50.0) in [1, 4]"],
        ),
        (
            "rod",
            &[1, 4],
            (100.0, 340.0, 12.0),
            vec![hole(13.0), hole(13.0)],
            [bolt(Is::Rod), nut(0).to_vec(), nut(2).to_vec()].concat(),
            whole,
            &["Rod 12 x 340, holes 13 and 0, head 0 None, nut 0 None in [1, 4]"],
        ),
        (
            "rod with a third nut between the parts",
            &[1, 4],
            (100.0, 340.0, 12.0),
            vec![hole(13.0), hole(13.0)],
            [bolt(Is::Rod), [0, 1, 2].map(nut).concat()].concat(),
            holes,
            &["13 down from 100 through [1, 4]"],
        ),
        // The nut sits between the parts, so it is none of ours. 150 less 60 and 25 are 65, of which
        // the first 5 are air.
        (
            "anchor",
            &[1, 2, 4, 5],
            (100.0, 150.0, 12.0),
            anchor.to_vec(),
            [bolt(Is::Bolt), nut(2).to_vec()].concat(),
            holes,
            &[
                "40 down from 100 through [1]",
                "12 down from 40 through [2]",
                "30 up from 15 by 12.5 in [2]",
                "12 down from 10 by 60 in [4]",
            ],
        ),
        // The file has no hole for the strip.
        (
            "anchor through a strip",
            &[1, 2, 3, 4, 5],
            (100.0, 150.0, 12.0),
            anchor.to_vec(),
            [bolt(Is::Bolt), nut(2).to_vec()].concat(),
            taken(0, 1, 1, 0, 0),
            &[
                "40 down from 100 through [1]",
                "12 down from 40 through [2, 3]",
                "12 down from 10 by 60 in [4]",
            ],
        ),
        (
            "bore",
            &[1, 4],
            (100.0, 290.0, 20.0),
            vec![hole(20.0), hole(20.0)],
            Vec::new(),
            whole,
            &["20 down from 100 through [1, 4]"],
        ),
        // The slab is 110 mm thick above the start: too far to put a bolt of 90 mm in from there.
        (
            "from inside",
            &[4],
            (-100.0, 90.0, 12.0),
            vec![hole(14.0)],
            bolt(Is::Rod),
            holes,
            &["14 up from -190 by 90 in [4]"],
        ),
        (
            "wholly inside",
            &[4],
            (-80.0, 60.0, 12.0),
            vec![hole(14.0)],
            bolt(Is::Rod),
            unfit,
            &[],
        ),
        // Only the timber of its own connector lies there, so it is meant.
        (
            "all joined",
            &[5],
            (85.0, 45.0, 20.0),
            vec![hole(20.0)],
            Vec::new(),
            whole,
            &["20 down from 85 through [5]"],
        ),
        (
            "one hole too few",
            &[1, 4],
            (100.0, 320.0, 12.0),
            vec![hole(14.0)],
            bolt(Is::Bolt),
            unfit,
            &[],
        ),
        (
            "beside the parts",
            &[],
            (100.0, 320.0, 12.0),
            vec![hole(14.0)],
            bolt(Is::Bolt),
            taken(0, 0, 0, 1, 0),
            &[],
        ),
    ];
    for (name, there, (start, length, diameter), drillings, fasteners, taken, expected) in cases {
        let (mut model, mut parts) = stack();
        parts.retain(|(id, _)| there.contains(&id.0));
        let axis = Axis::of(&Given {
            kind: ElementKind::ConnectorAxis,
            frame: Some(Axes {
                origin: [200.0, 150.0, start],
                x: [0.0, 0.0, -1.0],
                y: [0.0, 1.0, 0.0],
                z: [1.0, 0.0, 0.0],
            }),
            joined: Some(7),
            drillings,
            fasteners,
            bore: Some(Bore {
                diameter,
                fastener_length: Some(length),
            }),
            ..given(SectionShape::Round, [length, diameter, diameter])
        });
        let found = axes::add(&mut model, &[axis.unwrap()], &parts);
        assert_eq!(found, taken, "{name}");
        let joints = model.joints().map(|joint| match &joint.params {
            JointParams::Fastener(f) => {
                let p = &f.parts;
                let ids: Vec<u64> = f.elements.iter().map(|id| id.0).collect();
                format!(
                    "{:?} {} x {:.0}, holes {} and {}, head {:.0} {:?}, nut {:.0} {:?} in {ids:?}",
                    p.kind,
                    p.diameter,
                    p.length.unwrap(),
                    p.hole(),
                    p.thread_hole.unwrap_or(0.0),
                    p.head.depth,
                    p.head.diameter,
                    p.nut.depth,
                    p.nut.diameter,
                )
            }
            JointParams::Drilling(d) => {
                let ids: Vec<u64> = d.elements.iter().map(|id| id.0).collect();
                let way = if d.direction.z < 0.0 { "down" } else { "up" };
                let far = match d.depth {
                    Some(depth) => format!("by {:.4} in", depth)
                        .replace(".0000", "")
                        .replace(".5000", ".5"),
                    None => "through".to_owned(),
                };
                format!("{} {way} from {:.0} {far} {ids:?}", d.diameter, d.origin.z)
            }
            other => format!("{other:?}"),
        });
        assert_eq!(joints.collect::<Vec<_>>(), expected, "{name}");
    }
}

#[test]
fn equal_shapes_are_kept_once() {
    let mut known = Known::default();
    let shape = |length: f64| made::cuboid([length, 100.0, 60.0]);
    let first = known.shared(shape(400.0)).unwrap();
    // Off by less than a thousandth of a millimetre it is a copy.
    let copy = known.shared(shape(400.0005)).unwrap();
    let other = known.shared(shape(400.01)).unwrap();
    assert!(first == copy && first != other);
}

#[test]
fn a_message_names_three_things_and_no_more() {
    let found = [OPEN.counted(1), SHAPELESS.counted(2), BOLTS.counted(3)];
    let said = |items: &[Message]| what_lacks(items, false).unwrap().de;
    assert_eq!(
        said(&found),
        "Fehlt oder ist unsicher: 1 offener Körper, 2 Bauteile ohne Form und 3 Bolzen und Schrauben; siehe Meldungen."
    );
    let more = [&found[..], &[LINES.counted(4)]].concat();
    assert_eq!(
        said(&more),
        "Fehlt oder ist unsicher: 1 offener Körper, 2 Bauteile ohne Form, 3 Bolzen und Schrauben und anderes; siehe Meldungen."
    );
}
