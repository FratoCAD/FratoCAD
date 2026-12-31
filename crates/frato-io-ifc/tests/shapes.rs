//! Bodies of all kinds that a file can describe: meshes, faceted B-reps, profiles that are drawn, turned
//! or run along a line, and mapped items.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use frato_geom::brep::{Loop, Surface};
use frato_geom::{Brep, DVec2, DVec3};
use frato_io_ifc::{IfcError, Import, ImportedElement, Limits, Section};

/// Without a geometry kernel. What needs one is tested in the session.
fn import_ifc_bytes(bytes: &[u8], limits: &Limits) -> Result<Import, IfcError> {
    frato_io_ifc::import_ifc_bytes(bytes, limits, None, &|_, _| Err(None))
}

/// Corners in the element's placement, which is moved by (10, 20, 30).
type Ring = Vec<[i32; 3]>;
/// Outlines with their holes, against the clock seen from outside.
type Faces = Vec<Vec<Ring>>;

fn list<T: ToString>(items: impl IntoIterator<Item = T>) -> String {
    let items: Vec<String> = items.into_iter().map(|item| item.to_string()).collect();
    format!("({})", items.join(","))
}

fn comma([x, y, z]: [i32; 3]) -> String {
    format!("({x}.,{y}.,{z}.)")
}

/// A file with one element that has the given body.
fn file(class: &str, body: &str) -> Vec<u8> {
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
         #1=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n#2=IFCUNITASSIGNMENT((#1,#93));\n\
         #90=IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);\n\
         #91=IFCMEASUREWITHUNIT(IFCPLANEANGLEMEASURE(0.017453292519943295),#90);\n\
         #93=IFCCONVERSIONBASEDUNIT($,.PLANEANGLEUNIT.,'DEGREE',#91);\n\
         #3=IFCPROJECT('p',$,'P',$,$,$,$,$,#2);\n#4=IFCCARTESIANPOINT((10.,20.,30.));\n\
         #5=IFCAXIS2PLACEMENT3D(#4,$,$);\n#6=IFCLOCALPLACEMENT($,#5);\n\
         #7=IFCSHAPEREPRESENTATION($,'Body','Tessellation',(#10));\n\
         #8=IFCPRODUCTDEFINITIONSHAPE($,$,(#7));\n\
         #9={class}('g',$,'Teil',$,$,#6,#8,'12',$);\n{body}\n\
         ENDSEC;\nEND-ISO-10303-21;\n"
    )
    .into_bytes()
}

/// The faces with every corner a point of its own, as many programs write them.
fn polygons(faces: &Faces) -> String {
    polygons_at(faces, &|corner| corner.map(f64::from))
}

/// The same with each corner at the place that it stands for.
fn polygons_at(faces: &Faces, place: &dyn Fn([i32; 3]) -> [f64; 3]) -> String {
    let point = |corner: &[i32; 3]| {
        let [x, y, z] = place(*corner);
        format!("({x:?},{y:?},{z:?})")
    };
    let points = faces.iter().flatten().flatten().map(point);
    let mut text = format!("#11=IFCCARTESIANPOINTLIST3D({});\n", list(points));
    let mut next = 1;
    for (number, face) in faces.iter().enumerate() {
        let mut rings = face.iter().map(|ring| {
            next += ring.len();
            list(next - ring.len()..next)
        });
        let outer = rings.next().unwrap();
        let holes: Vec<String> = rings.collect();
        text += &match holes.is_empty() {
            true => format!("#{}=IFCINDEXEDPOLYGONALFACE({outer});\n", 100 + number),
            false => format!(
                "#{}=IFCINDEXEDPOLYGONALFACEWITHVOIDS({outer},{});\n",
                100 + number,
                list(holes)
            ),
        };
    }
    let all = (0..faces.len()).map(|number| format!("#{}", 100 + number));
    text + &format!("#10=IFCPOLYGONALFACESET(#11,.T.,{},$);", list(all))
}

/// The same as triangles around the first corner of each face, which must have no holes. The
/// triangles name their points by a detour, which turns the list of points round.
fn triangles(faces: &Faces) -> String {
    let points: Vec<[i32; 3]> = faces.iter().flatten().flatten().copied().collect();
    let mut triangles = Vec::new();
    let mut next = 1;
    for ring in faces.iter().flatten() {
        for corner in 1..ring.len() - 1 {
            triangles.push(list([next, next + corner, next + corner + 1]));
        }
        next += ring.len();
    }
    format!(
        "#11=IFCCARTESIANPOINTLIST3D({});\n#10=IFCTRIANGULATEDFACESET(#11,$,.T.,{},{});",
        list(points.iter().rev().map(|p| comma(*p))),
        list(triangles),
        list((1..=points.len()).rev())
    )
}

/// The same as a faceted B-rep. Every second face is written backwards and says so.
fn faceted(faces: &Faces) -> String {
    let (mut text, mut next, mut all) = (String::new(), 100, Vec::new());
    let mut add = |entity: String| {
        next += 1;
        text += &format!("#{next}={entity};\n");
        format!("#{next}")
    };
    for (number, face) in faces.iter().enumerate() {
        let mut bounds = Vec::new();
        for ring in face {
            let points = ring.iter().map(|p| comma(*p));
            let mut points: Vec<String> = points
                .map(|p| add(format!("IFCCARTESIANPOINT({p})")))
                .collect();
            let forward = number % 2 == 0;
            if !forward {
                points.reverse();
            }
            let ring = add(format!("IFCPOLYLOOP({})", list(points)));
            let sense = if forward { "T" } else { "F" };
            bounds.push(add(format!("IFCFACEBOUND({ring},.{sense}.)")));
        }
        all.push(add(format!("IFCFACE({})", list(bounds))));
    }
    let shell = add(format!("IFCCLOSEDSHELL({})", list(all)));
    text + &format!("#10=IFCFACETEDBREP({shell});")
}

fn read(class: &str, body: &str) -> Import {
    import_ifc_bytes(&file(class, body), &Limits::default()).expect("import")
}

/// The volume by the theorem of Gauss. It is only right if every face looks outwards.
fn volume(brep: &Brep) -> f64 {
    let corner = |vertex: u32| brep.vertices[vertex as usize];
    let mut sum = 0.0;
    for face in &brep.faces {
        let Surface::Plane(plane) = &face.surface else {
            panic!("{face:?}")
        };
        let mut area = DVec3::ZERO;
        for ring in &face.loops {
            let Loop::Edges(ring) = ring else {
                panic!("{ring:?}")
            };
            for used in ring {
                let [a, b] = brep.edges[used.edge as usize].vertices;
                let (a, b) = if used.forward { (a, b) } else { (b, a) };
                area += corner(a).cross(corner(b)) / 2.0;
            }
        }
        assert!(area.dot(plane.z()) > 0.0 && face.forward);
        sum += area.dot(plane.origin()) / 3.0;
    }
    sum
}

/// A straight body over a ring in XZ, which runs against the clock seen from -Y, `deep` along Y.
fn prism(ring: &[[i32; 2]], deep: i32) -> Faces {
    let side = |y: i32| ring.iter().map(move |[x, z]| [*x, y, *z]);
    let mut faces = vec![
        vec![side(0).collect()],
        vec![side(deep).rev().collect::<Ring>()],
    ];
    for (at, [x, z]) in ring.iter().enumerate() {
        let [to_x, to_z] = ring[(at + 1) % ring.len()];
        let side = vec![
            [*x, 0, *z],
            [*x, deep, *z],
            [to_x, deep, to_z],
            [to_x, 0, to_z],
        ];
        faces.push(vec![side]);
    }
    faces
}

fn cuboid([x, y, z]: [i32; 3], [dx, dy, dz]: [i32; 3]) -> Faces {
    let corners = [[x, z], [x + dx, z], [x + dx, z + dz], [x, z + dz]];
    let moved = |[a, b, c]: &[i32; 3]| [*a, b + y, *c];
    let faces = prism(&corners, dy);
    faces
        .iter()
        .map(|face| face.iter().map(|r| r.iter().map(moved).collect()).collect())
        .collect()
}

fn turned(faces: &Faces) -> Faces {
    let ring = |ring: &Ring| ring.iter().rev().copied().collect();
    let face = |face: &Vec<Ring>| face.iter().map(ring).collect();
    faces.iter().map(face).collect()
}

/// An L of 600 x 200, its legs 50 and 100 wide, 50 deep. Less than half of its box is left, so it is no
/// timber with a notch. Its two large faces come in two parts, so the left side has a corner in the
/// middle of an edge.
fn step() -> Faces {
    let mut faces = prism(
        &[
            [0, 0],
            [600, 0],
            [600, 50],
            [100, 50],
            [100, 200],
            [0, 200],
            [0, 50],
        ],
        50,
    );
    let front = |ring: &[[i32; 2]]| ring.iter().map(|[x, z]| [*x, 0, *z]).collect::<Ring>();
    let parts = [
        front(&[[0, 0], [600, 0], [600, 50], [100, 50], [0, 50]]),
        front(&[[0, 50], [100, 50], [100, 200], [0, 200]]),
    ];
    let back = |ring: &Ring| ring.iter().rev().map(|[x, _, z]| [*x, 50, *z]).collect();
    faces.splice(
        0..2,
        parts
            .iter()
            .map(|ring| vec![back(ring)])
            .chain(parts.iter().map(|ring| vec![ring.clone()]))
            .collect::<Vec<_>>(),
    );
    faces
}

#[test]
fn meshes_become_bodies_of_flat_faces_that_look_outwards() {
    let step = step();
    let mut confused = step.clone();
    for number in [1, 4, 6] {
        confused[number] = turned(&vec![confused[number].clone()]).remove(0);
    }
    let block = cuboid([0, 0, 0], [100, 100, 100]);
    let hollow = turned(&cuboid([20, 20, 20], [50, 50, 50]));
    let far = cuboid([300, 0, 0], [80, 80, 80]);
    let both = |a: &Faces, b: &Faces| a.iter().chain(b).cloned().collect::<Faces>();
    // A square hole of 100 through a plate of 400 x 300, 20 thick.
    let mut plate = cuboid([0, 0, 0], [400, 20, 300]);
    let inner = turned(&cuboid([150, 0, 100], [100, 20, 100]));
    plate[0].extend(inner[0].clone());
    plate[1].extend(inner[1].clone());
    plate.extend(inner[2..].iter().cloned());

    // Faces, edges, the shells of every piece, volume and size.
    let l = (8, 18, vec![1], 2_250_000.0, [600., 200., 50.]);
    let cases = [
        ("polygons", polygons(&step), l.clone()),
        ("triangles", triangles(&step), l.clone()),
        ("faceted", faceted(&step), l.clone()),
        ("inside out", polygons(&turned(&step)), l.clone()),
        ("confused", triangles(&confused), l),
        (
            "plate with a hole",
            polygons(&plate),
            (10, 24, vec![1], 2_200_000.0, [400., 300., 20.]),
        ),
        (
            "hollow",
            polygons(&both(&hollow, &block)),
            (12, 24, vec![2], 875_000.0, [100., 100., 100.]),
        ),
        (
            "two blocks, one turned",
            faceted(&both(&block, &turned(&far))),
            (12, 24, vec![1, 1], 1_512_000.0, [380., 100., 100.]),
        ),
    ];
    for (name, text, (faces, edges, shells, enclosed, size)) in cases {
        // A plate that is as thick everywhere is an outline, whichever way its thickness runs.
        let import = read("IFCPLATE", &text);
        let plate = &import.elements[0];
        match &plate.section {
            Section::Outline(outline) => {
                assert_eq!(shells, vec![1], "{name}");
                assert!(plate.shape.is_none() && (plate.length - size[2]).abs() < 1e-9);
                assert!((outline.area() * size[2] - enclosed).abs() < 1e-3, "{name}");
                assert_eq!(outline.holes().len(), usize::from(faces == 10), "{name}");
                assert!(plate.frame.x().dot(DVec3::Y).abs() > 1.0 - 1e-9, "{name}");
            }
            _ => assert!(plate.shape.is_some() && shells != vec![1], "{name}"),
        }

        let import = read("IFCBEAM", &text);
        let [element] = import.elements.as_slice() else {
            panic!("{name}: {:?}", import.notes)
        };
        assert_eq!(element.part_number, "12");
        if faces == 10 {
            // As a timber it has a square hole, which four planes go round.
            let planes: Vec<usize> = element.notches.iter().map(Vec::len).collect();
            assert!(planes == [4] && element.shape.is_none(), "{name}");
            assert!(import.notes[0].en.starts_with("1 notch of the file was"));
            continue;
        }
        assert_eq!(import.notes, vec![], "{name}");
        let brep = element.shape.as_ref().expect("a shape");
        brep.check().expect("sound");
        assert!(brep.is_closed(), "{name}");
        assert_eq!(
            (brep.faces.len(), brep.edges.len()),
            (faces, edges),
            "{name}"
        );
        let found: Vec<usize> = brep.pieces.iter().map(|p| p.shells.len()).collect();
        assert_eq!(found, shells, "{name}");
        assert!(
            (volume(brep) - enclosed).abs() < 1e-3,
            "{name}: {}",
            volume(brep)
        );
        // It lies in the box from the origin of its frame, and that lies where the file has it.
        let bounds = brep.bounds().unwrap();
        let [length, width, height] = size;
        assert!(bounds.min.length() < 1e-9, "{name}: {bounds:?}");
        assert!(
            (bounds.max - DVec3::from(size)).length() < 1e-9,
            "{name}: {bounds:?}"
        );
        assert!((element.length - length).abs() < 1e-9);
        let Section::Rect {
            width: w,
            height: h,
        } = element.section
        else {
            panic!("{name}")
        };
        assert!((w - width).abs() < 1e-9 && (h - height).abs() < 1e-9);
        let world = brep
            .vertices
            .iter()
            .map(|v| element.frame.point_to_world(*v));
        let low = world.reduce(DVec3::min).unwrap();
        assert!(
            (low - DVec3::new(10., 20., 30.)).length() < 1e-9,
            "{name}: {low}"
        );
    }
}

#[test]
fn an_open_or_damaged_mesh_is_a_surface_or_a_note() {
    // Without the lower half of the left side the upper half is a face of its own.
    let mut open = step();
    open.pop();
    let import = read("IFCBEAM", &polygons(&open));
    let brep = import.elements[0].shape.as_ref().unwrap();
    assert!(!brep.is_closed() && brep.faces.len() == 8);

    let points = "#11=IFCCARTESIANPOINTLIST3D(((0.,0.,0.),(1.,0.,0.),(0.,1.,0.),(1.,1.,5.)));\n";
    let with = |face: &str, detour: &str| {
        format!("{points}#10=IFCTRIANGULATEDFACESET(#11,$,.T.,({face}),{detour});")
    };
    let cases = [
        ("no such point", with("(1,2,5)", "$")),
        ("point zero", with("(0,1,2)", "$")),
        ("the lowest number", with("(1,2,-9223372036854775808)", "$")),
        ("a short detour", with("(1,2,3)", "(1,2)")),
        ("a flat triangle has no height", with("(1,2,3)", "$")),
        ("no area", with("(1,1,2)", "$")),
        ("one triangle twice", with("(1,2,3),(1,2,3),(1,2,4)", "$")),
        (
            "another kind",
            "#10=IFCREVOLVEDAREASOLID($,$,$,$);".to_owned(),
        ),
    ];
    for (name, text) in cases {
        let import = read("IFCBEAM", &text);
        // One triangle, or two in one place, enclose nothing, but they are there.
        let shown = name.contains("twice") || name.contains("flat");
        assert_eq!(import.elements.len(), usize::from(shown), "{name}");
        let [note] = import.notes.as_slice() else {
            panic!("{name}: {:?}", import.notes)
        };
        let told = ["encloses nothing", "without a thickness"].map(|text| note.en.contains(text));
        let flat = name.contains("flat");
        assert_eq!(told, [shown && !flat, shown && flat], "{name}");
    }

    // Nothing is missing of what is empty, even if it lies nowhere.
    let text = String::from_utf8(file("IFCBEAM", &with("", "$"))).unwrap();
    let text = text.replace("PLACEMENT3D(#4,$,$)", "PLACEMENT3D(#4,#12,#12)");
    let text = text.replace("#10=", "#12=IFCDIRECTION((0.,0.,0.));\n#10=");
    let import = import_ifc_bytes(text.as_bytes(), &Limits::default()).unwrap();
    assert!(import.elements.is_empty() && import.gaps.left_out == 0);
    assert!(import.notes[0].en.contains("they have no body"));

    // A body is one whatever its name, but the room in front of a door is none.
    for (name, count) in [("'Body-FallBack'", 1), ("$", 1), ("'Clearance'", 0)] {
        let text = String::from_utf8(file("IFCDOOR", &polygons(&step()))).unwrap();
        let text = text.replace("'Body'", name);
        let import = import_ifc_bytes(text.as_bytes(), &Limits::default()).unwrap();
        assert_eq!(import.elements.len(), count, "{name}");
    }

    let few = Limits {
        max_faces: 5,
        ..Limits::default()
    };
    let import = import_ifc_bytes(&file("IFCBEAM", &polygons(&step())), &few).unwrap();
    assert!(import.elements.is_empty() && import.notes[0].en.contains("too many faces"));

    // The kernel would need minutes for a surface of 51 x 100 points, and that whenever the drawing is
    // opened.
    let knots = |count: usize| {
        let inner = "1,".repeat(count - 2);
        (format!("(2,{inner}2)"), list(0..count))
    };
    let ((u, along), (v, across)) = (knots(51), knots(100));
    let body = format!(
        "#20=IFCVERTEXPOINT(#4);\n#21=IFCCIRCLE(#5,9.);\n#22=IFCEDGECURVE(#20,#20,#21,.T.);\n\
         #23=IFCORIENTEDEDGE(*,*,#22,.T.);\n#24=IFCEDGELOOP((#23));\n#25=IFCFACEOUTERBOUND(#24,.T.);\n\
         #26=IFCBSPLINESURFACEWITHKNOTS(1,1,{},.UNSPECIFIED.,.F.,.F.,.F.,{u},{v},{along},{across},$);\n\
         #27=IFCADVANCEDFACE((#25),#26,.T.);\n#28=IFCCLOSEDSHELL((#27,#27));\n#10=IFCADVANCEDBREP(#28);\n",
        list(vec![list(vec!["#4"; 100]); 51])
    );
    let import = read("IFCBEAM", &body);
    assert!(import.elements.is_empty() && import.notes[0].en.contains("too many faces"));
}

/// Where the placement of the element lies.
const PLACE: DVec3 = DVec3::new(10.0, 20.0, 30.0);

fn only(import: &Import) -> &ImportedElement {
    let [element] = import.elements.as_slice() else {
        panic!("{:?}", import.notes)
    };
    element
}

/// The outlines at the top of a body that is drawn along Z, as the file has them.
fn section(element: &ImportedElement) -> Vec<Vec<DVec2>> {
    let brep = element.shape.as_ref().expect("a shape");
    let place = |vertex: u32| {
        let corner = brep.vertices[vertex as usize];
        element.frame.point_to_world(corner) - PLACE
    };
    let mut tops = brep.faces.iter().filter(|face| match &face.surface {
        Surface::Plane(plane) => element.frame.vector_to_world(plane.z()).z > 0.9,
        _ => panic!("{face:?}"),
    });
    let top = tops.next().expect("a top");
    assert!(tops.next().is_none());
    let rings = top.loops.iter().map(|ring| match ring {
        Loop::Edges(uses) => uses
            .iter()
            .map(|used| {
                let [a, b] = brep.edges[used.edge as usize].vertices;
                place(if used.forward { a } else { b }).truncate()
            })
            .collect(),
        Loop::Vertex(_) => panic!("{ring:?}"),
    });
    rings.collect()
}

/// Whether a point lies between outlines: a line from it to the right crosses them an odd number of
/// times.
fn is_inside(rings: &[Vec<DVec2>], point: DVec2) -> bool {
    let steps = rings
        .iter()
        .flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1)));
    let crossed = steps.filter(|(a, b)| {
        (a.y > point.y) != (b.y > point.y)
            && a.x + (point.y - a.y) / (b.y - a.y) * (b.x - a.x) > point.x
    });
    crossed.count() % 2 == 1
}

/// Profile #11 and what it is made of, drawn 1000 along Z.
fn drawn(profile: &str) -> String {
    format!("{profile}#12=IFCDIRECTION((0.,0.,1.));\n#10=IFCEXTRUDEDAREASOLID(#11,$,#12,1000.);")
}

/// Each profile with its area, points in it and points beside it. All are centred on their box, but
/// those that are drawn freely. (1 - pi / 4) = 0.2146 is what an arc of radius 1 takes from a corner.
#[test]
fn profiles_have_the_area_of_the_tables_and_lie_the_right_way_round() {
    let corner = 1.0 - std::f64::consts::FRAC_PI_4;
    let angle = "100.,60.,8.,8.,4.,$";
    let angle_area = 100.0 * 8.0 + 52.0 * 8.0 + corner * (64.0 - 2.0 * 16.0);
    // Two straight sides of 100 and two half circles of radius 20. One arc is given by angles, the
    // other one by points; one side is written backwards and says so.
    let stadium = |arc: &str, last: &str| {
        format!(
            "#20=IFCCARTESIANPOINT((-50.,-20.));\n#21=IFCCARTESIANPOINT((50.,-20.));\n\
             #22=IFCCARTESIANPOINT((50.,20.));\n#23=IFCCARTESIANPOINT((-50.,20.));\n\
             #24=IFCPOLYLINE((#20,#21));\n#25=IFCPOLYLINE((#23,#22));\n\
             #26=IFCCARTESIANPOINT((50.,0.));\n#27=IFCAXIS2PLACEMENT2D(#26,$);\n#28=IFCCIRCLE(#27,20.);\n\
             #29=IFCTRIMMEDCURVE(#28,(IFCPARAMETERVALUE(270.)),(IFCPARAMETERVALUE(90.)),.T.,.PARAMETER.);\n\
             #30=IFCCARTESIANPOINT((-50.,0.));\n#31=IFCAXIS2PLACEMENT2D(#30,$);\n#32=IFCCIRCLE(#31,20.);\n\
             #33=IFCTRIMMEDCURVE(#32,{arc},.CARTESIAN.);\n\
             #34=IFCCOMPOSITECURVESEGMENT(.CONTINUOUS.,.T.,#24);\n\
             #35=IFCCOMPOSITECURVESEGMENT(.CONTINUOUS.,.T.,#29);\n\
             #36=IFCCOMPOSITECURVESEGMENT(.CONTINUOUS.,.F.,#25);\n\
             #37=IFCCOMPOSITECURVESEGMENT(.CONTINUOUS.,.{last}.,#33);\n\
             #38=IFCCOMPOSITECURVE((#34,#35,#36,#37),.F.);\n\
             #11=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#38);\n"
        )
    };
    let stadium_area = 100.0 * 40.0 + 400.0 * std::f64::consts::PI;
    let named = |class: &str, measures: &str| format!("#11={class}(.AREA.,$,$,{measures});\n");
    type Case<'a> = (&'a str, String, f64, &'a [[f64; 2]], &'a [[f64; 2]], bool);
    let cases: [Case<'_>; 18] = [
        (
            "I, 5383 mm2 in the tables",
            named("IFCISHAPEPROFILEDEF", "200.,190.,6.5,10.,18.,$,$"),
            2.0 * 2000.0 + 170.0 * 6.5 + 4.0 * corner * 324.0,
            &[[90., 90.], [0., 0.], [-90., -90.]],
            &[[50., 0.], [-50., 0.], [10., 80.]],
            true,
        ),
        (
            // 14 % of slope: at its end the flange is 11.3 - 0.14 * 20.625 = 8.41 thick.
            "I with sloping flanges",
            named(
                "IFCISHAPEPROFILEDEF",
                "90.,200.,7.5,11.3,$,$,7.969610394249155",
            ),
            200.0 * 7.5 + 2.0 * 82.5 * 11.3,
            &[[44., -92.5], [-44., 92.5], [0., 0.]],
            &[[44., -90.5], [-44., 90.5]],
            false,
        ),
        (
            "I with a narrow top, as IFC2x3 has it",
            named(
                "IFCASYMMETRICISHAPEPROFILEDEF",
                "200.,300.,10.,20.,$,100.,10.,$,7.",
            ),
            200.0 * 20.0 + 270.0 * 10.0 + 100.0 * 10.0,
            &[[90., -140.], [0., 0.], [40., 146.]],
            &[[60., 146.], [90., -129.]],
            false,
        ),
        (
            // 8 % of slope: at its end the flange is 11.5 - 0.08 * 33.25 = 8.84 thick.
            "U with sloping flanges",
            named(
                "IFCUSHAPEPROFILEDEF",
                "200.,75.,8.5,11.5,$,$,4.573921259900861",
            ),
            200.0 * 8.5 + 2.0 * 66.5 * 11.5,
            &[[-36., 0.], [36., -95.], [36., 95.]],
            &[[36., -90.5], [36., 90.5], [30., 0.]],
            false,
        ),
        (
            "L",
            named("IFCLSHAPEPROFILEDEF", angle),
            angle_area,
            &[[-28., 48.], [28., -48.], [-21., -41.]],
            &[[28., 48.], [-22.2, 49.8]],
            true,
        ),
        (
            "T",
            named("IFCTSHAPEPROFILEDEF", "100.,80.,10.,12.,$,$,$,$,$"),
            80.0 * 12.0 + 88.0 * 10.0,
            &[[35., 45.], [-35., 45.], [0., -45.]],
            &[[35., -45.], [-35., -45.]],
            false,
        ),
        (
            "Z",
            named("IFCZSHAPEPROFILEDEF", "100.,50.,6.,8.,$,$"),
            100.0 * 6.0 + 2.0 * 44.0 * 8.0,
            &[[46., -46.], [-46., 46.], [0., 0.]],
            &[[46., 46.], [-46., -46.]],
            false,
        ),
        (
            "C with lips of 20",
            named("IFCCSHAPEPROFILEDEF", "200.,70.,2.,20.,3."),
            200.0 * 2.0 + 2.0 * 68.0 * 2.0 + 2.0 * 18.0 * 2.0 - 4.0 * corner * (25.0 - 9.0),
            &[[-34., 0.], [34., 85.], [34., -85.]],
            &[[34., 0.], [0., 0.], [-34.9, 99.9]],
            true,
        ),
        (
            "rounded rectangle",
            named("IFCROUNDEDRECTANGLEPROFILEDEF", "100.,60.,10."),
            6000.0 - 4.0 * corner * 100.0,
            &[[0., 0.], [49., 0.]],
            &[[49., 29.]],
            true,
        ),
        (
            "hollow rectangle",
            named("IFCRECTANGLEHOLLOWPROFILEDEF", "100.,60.,4.,4.,8."),
            (6000.0 - 4.0 * corner * 64.0) - (92.0 * 52.0 - 4.0 * corner * 16.0),
            &[[48., 0.], [0., -28.]],
            &[[0., 0.], [49., 29.]],
            true,
        ),
        (
            // At the height of 30 it reaches from -82.5 to 30.
            "trapezium",
            named("IFCTRAPEZIUMPROFILEDEF", "200.,100.,80.,20."),
            150.0 * 80.0,
            &[[-80., 30.], [28., 30.], [95., -39.]],
            &[[-85., 30.], [32., 30.]],
            false,
        ),
        (
            "ellipse",
            named("IFCELLIPSEPROFILEDEF", "50.,30."),
            1500.0 * std::f64::consts::PI,
            &[[45., 5.], [0., 29.]],
            &[[45., 25.]],
            true,
        ),
        (
            "lines and arcs",
            stadium("(#20),(#23),.F.", "F"),
            stadium_area,
            &[[68., 0.], [-68., 0.], [0., 19.]],
            &[[68., 15.], [-68., 15.]],
            true,
        ),
        (
            "an arc that runs the other way than it says",
            stadium("(#23),(#20),.T.", "F"),
            stadium_area,
            &[[-68., 0.]],
            &[[-68., 15.]],
            true,
        ),
        (
            "a quarter of a disk by three points",
            "#20=IFCCARTESIANPOINTLIST2D(((0.,0.),(100.,0.),(70.71067811865476,70.71067811865476),\
             (0.,100.)));\n#21=IFCINDEXEDPOLYCURVE(#20,(IFCLINEINDEX((4,1,2)),IFCARCINDEX((2,3,4))),.F.);\n\
             #11=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#21);\n"
                .to_owned(),
            2500.0 * std::f64::consts::PI,
            &[[60., 60.], [1., 98.]],
            &[[75., 75.]],
            true,
        ),
        (
            "mirrored L",
            format!(
                "#20=IFCLSHAPEPROFILEDEF(.AREA.,$,$,{angle});\n\
                 #11=IFCMIRROREDPROFILEDEF(.AREA.,$,#20,*,$);\n"
            ),
            angle_area,
            &[[28., 48.], [-28., -48.]],
            &[[-28., 48.]],
            true,
        ),
        (
            // X becomes Y and all is twice as large: (x, y) goes to (10 - 2 y, 2 x).
            "turned and larger L",
            format!(
                "#20=IFCLSHAPEPROFILEDEF(.AREA.,$,$,{angle});\n#21=IFCDIRECTION((0.,1.));\n\
                 #22=IFCCARTESIANPOINT((10.,0.));\n\
                 #23=IFCCARTESIANTRANSFORMATIONOPERATOR2D(#21,$,#22,2.);\n\
                 #11=IFCDERIVEDPROFILEDEF(.AREA.,$,#20,#23,$);\n"
            ),
            4.0 * angle_area,
            &[[-86., -56.], [106., 56.]],
            &[[-86., 56.]],
            true,
        ),
        (
            // A parabola through (0, 0), (50, 50) and (100, 0) encloses 2 / 3 of its box with the axis.
            "a spline",
            "#20=IFCCARTESIANPOINT((0.,0.));\n#21=IFCCARTESIANPOINT((50.,100.));\n\
             #22=IFCCARTESIANPOINT((100.,0.));\n\
             #23=IFCBSPLINECURVEWITHKNOTS(2,(#20,#21,#22),.UNSPECIFIED.,.F.,.F.,(3,3),(0.,1.),.UNSPECIFIED.);\n\
             #11=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#23);\n"
                .to_owned(),
            100.0 * 50.0 * 2.0 / 3.0,
            &[[50., 49.]],
            &[[20., 45.]],
            true,
        ),
    ];
    for (name, profile, area, inside, outside, is_round) in cases {
        let import = read("IFCBEAM", &drawn(&profile));
        let element = only(&import);
        assert!((element.length - 1000.0).abs() < 1e-9, "{name}");
        let found = volume(element.shape.as_ref().expect(name)) / 1000.0;
        // The flat strips of a round face lie a little off it.
        let slack = if is_round { 2.5e-3 } else { 1e-9 };
        assert!((found / area - 1.0).abs() < slack, "{name}: {found} {area}");
        let rings = section(element);
        for point in inside {
            assert!(is_inside(&rings, DVec2::from(*point)), "{name}: {point:?}");
        }
        for point in outside {
            assert!(!is_inside(&rings, DVec2::from(*point)), "{name}: {point:?}");
        }
        let told = import.notes.iter().map(|n| n.en.contains("flat strips"));
        assert_eq!(told.collect::<Vec<_>>(), vec![true; usize::from(is_round)]);
    }
}

/// What is a full circle stays round: a hole is a drilling, however its outline is written.
#[test]
fn full_circles_are_round_timbers_and_drillings() {
    let circle = "#20=IFCCARTESIANPOINT((30.,0.));\n#21=IFCCARTESIANPOINT((-30.,0.));\n\
                  #22=IFCCARTESIANPOINT((0.,0.));\n#23=IFCAXIS2PLACEMENT2D(#22,$);\n#24=IFCCIRCLE(#23,30.);\n\
                  #25=IFCTRIMMEDCURVE(#24,(#20),(#21),.T.,.CARTESIAN.);\n\
                  #26=IFCTRIMMEDCURVE(#24,(#21),(#20),.T.,.CARTESIAN.);\n\
                  #27=IFCCOMPOSITECURVESEGMENT(.CONTINUOUS.,.T.,#25);\n\
                  #28=IFCCOMPOSITECURVESEGMENT(.CONTINUOUS.,.T.,#26);\n\
                  #29=IFCCOMPOSITECURVE((#27,#28),.F.);\n";
    let halves = format!("{circle}#11=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#29);\n");
    let pipe = "#11=IFCCIRCLEHOLLOWPROFILEDEF(.AREA.,$,$,30.,5.);\n".to_owned();
    let plate = "#20=IFCCARTESIANPOINT((50.,20.));\n#21=IFCAXIS2PLACEMENT2D(#20,$);\n\
                 #22=IFCCIRCLE(#21,11.);\n#23=IFCCARTESIANPOINTLIST2D(((0.,0.),(200.,0.),(200.,100.),(0.,100.)));\n\
                 #24=IFCINDEXEDPOLYCURVE(#23,$,.F.);\n\
                 #11=IFCARBITRARYPROFILEDEFWITHVOIDS(.AREA.,$,#24,(#22));\n"
        .to_owned();
    let cases = [
        ("two half circles", halves, "IFCBEAM", None),
        ("a pipe", pipe, "IFCBEAM", Some((50.0, [0.0, 0.0]))),
        ("a plate", plate, "IFCPLATE", Some((22.0, [50.0, 20.0]))),
    ];
    for (name, profile, class, bore) in cases {
        let import = read(class, &drawn(&profile));
        let element = only(&import);
        assert!(element.shape.is_none() && !element.is_lacking, "{name}");
        if class == "IFCBEAM" {
            assert_eq!(element.section, Section::Round { diameter: 60.0 });
        }
        let found = element.drills.iter().map(|drill| {
            assert!(drill.depth.is_none(), "{name}");
            let along = element.frame.vector_to_world(drill.direction);
            assert!(along.z.abs() > 1.0 - 1e-9, "{name}");
            let at = element.frame.point_to_world(drill.origin) - PLACE;
            (drill.diameter, at.truncate().to_array())
        });
        assert_eq!(found.collect::<Vec<_>>(), Vec::from_iter(bore), "{name}");
        assert!(import.notes.iter().all(|n| !n.en.contains("strips")));
    }
}

/// Corners at whole numbers around (x, z), all as far from it as the first one.
fn round(x: i32, z: i32, quarter: &[[i32; 2]]) -> Vec<[i32; 2]> {
    let turns = [[1, 0, 0, 1], [0, -1, 1, 0], [-1, 0, 0, -1], [0, 1, -1, 0]];
    let turned = turns.iter().flat_map(|[a, b, c, d]| {
        let corner = move |[u, v]: &[i32; 2]| [x + a * u + b * v, z + c * u + d * v];
        quarter.iter().map(corner)
    });
    turned.collect()
}

/// A hole in a body that runs from the face `mouth` along Y to `to`, where it ends in the face `end` or
/// has a bottom of its own.
fn bored(
    faces: &mut Faces,
    ring: &[[i32; 2]],
    (mouth, from): (usize, i32),
    to: (Option<usize>, i32),
) {
    // Like the walls of a prism that is seen from inside.
    let hole = turned(&prism(ring, to.1 - from));
    let moved = |face: &Vec<Ring>| -> Vec<Ring> {
        let ring = |ring: &Ring| ring.iter().map(|[x, y, z]| [*x, y + from, *z]).collect();
        face.iter().map(ring).collect()
    };
    let mut hole = hole.iter().map(moved);
    // Seen from outside the prism the outlines run against the clock, in its faces they are holes.
    faces[mouth].extend(hole.next().unwrap());
    let bottom = hole.next().unwrap();
    match to.0 {
        Some(face) => faces[face].extend(bottom),
        None => faces.push(bottom),
    }
    faces.extend(hole);
}

/// Files of flat faces write a round hole as a ring of strips. What has fewer than 16 sides or sides that are not equal
/// is a hole with corners. Whole numbers stand for the corners: twenty of them lie on a circle of radius 25, but not
/// evenly.
#[test]
fn round_holes_in_a_mesh_are_drillings() {
    let wide = |x: i32| round(x, 100, &[[25, 0], [24, 7], [20, 15], [15, 20], [7, 24]]);
    let narrow = round(500, 100, &[[5, 0], [4, 1], [3, 3], [1, 4]]);
    let few = round(1300, 100, &[[25, 0], [18, 18]]);
    let beam = || cuboid([0, 0, 0], [2000, 80, 200]);
    // The front is face 0 at y = 0, the back is face 1 at y = 80.
    let mut through = beam();
    bored(&mut through, &wide(500), (0, 0), (Some(1), 80));
    bored(&mut through, &wide(900), (0, 0), (Some(1), 80));
    let mut blind = beam();
    bored(&mut blind, &wide(500), (0, 0), (None, 30));
    let mut stepped = beam();
    bored(&mut stepped, &wide(500), (0, 0), (None, 30));
    let bottom = stepped
        .iter()
        .position(|face| face.iter().flatten().all(|c| c[1] == 30));
    bored(&mut stepped, &narrow, (bottom.unwrap(), 30), (Some(1), 80));
    // A slot of 20 along the whole beam leaves two cheeks of 30 on a foot of 40.
    let cheeks = || -> Faces {
        let ring = [
            [0, 0],
            [80, 0],
            [80, 200],
            [50, 200],
            [50, 40],
            [30, 40],
            [30, 200],
            [0, 200],
        ];
        // The prism runs along Y; turned about Z it runs along -X, so it begins at x = 2000.
        let turn = |[x, y, z]: &[i32; 3]| [2000 - y, *x, *z];
        let faces = prism(&ring, 2000);
        let faces = faces.iter().map(|face| {
            face.iter()
                .map(|ring| ring.iter().map(turn).collect())
                .collect()
        });
        faces.collect()
    };
    let at = |faces: &Faces, y: i32| {
        let mut all = faces.iter().enumerate();
        let found = all.find(|(_, face)| face[0].iter().all(|c| c[1] == y));
        found.unwrap().0
    };
    let mut both = cheeks();
    let sides = [0, 30, 50, 80].map(|y| at(&both, y));
    bored(&mut both, &wide(500), (sides[0], 0), (Some(sides[1]), 30));
    bored(&mut both, &wide(500), (sides[2], 50), (Some(sides[3]), 80));
    let mut one = cheeks();
    bored(&mut one, &wide(500), (sides[0], 0), (Some(sides[1]), 30));

    // A round peg of 20 on the back: its wall is that of a hole turned round.
    let mut peg = beam();
    let on = |face: &Vec<Ring>| -> Vec<Ring> {
        let ring = |ring: &Ring| ring.iter().map(|[x, y, z]| [*x, y + 80, *z]).collect();
        face.iter().map(ring).collect()
    };
    let solid: Faces = prism(&wide(500), 20).iter().map(on).collect();
    peg[1].extend(solid[0].clone());
    peg.extend(solid[1..].iter().cloned());

    // Round at both faces, but the one at the back is half as wide, or lies 60 further on: no drill makes those.
    let ending = |back: fn([i32; 2]) -> [i32; 2]| {
        let ring = wide(500).into_iter();
        let ring = ring.map(|[x, z]| [500 + 2 * (x - 500), 100 + 2 * (z - 100)]);
        let ring: Vec<[i32; 2]> = ring.collect();
        let mut faces = beam();
        bored(&mut faces, &ring, (0, 0), (Some(1), 80));
        for corner in faces.iter_mut().flatten().flatten() {
            if corner[1] == 80 && ring.contains(&[corner[0], corner[2]]) {
                let [x, z] = back([corner[0], corner[2]]);
                *corner = [x, 80, z];
            }
        }
        faces
    };
    let cone = ending(|[x, z]| [500 + (x - 500) / 2, 100 + (z - 100) / 2]);
    let oval = ending(|[x, z]| [x + 64, z]);
    let drilled = |ring: &[[i32; 2]]| {
        let mut faces = beam();
        bored(&mut faces, ring, (0, 0), (Some(1), 80));
        faces
    };
    let (eight, uneven) = (drilled(&few), drilled(&wide(1500)));

    // All rings but the last one run evenly around their middle.
    let double = |by: i32| -> Vec<[i32; 2]> {
        let ring = wide(500).into_iter();
        let ring = ring.map(|[x, z]| [500 + 2 * (x - 500) + by, 100 + 2 * (z - 100)]);
        ring.collect()
    };
    let rings = [
        (wide(500), 500.0, 25.0),
        (wide(900), 900.0, 25.0),
        (narrow.clone(), 500.0, 5.0),
        (few, 1300.0, 25.0),
        (double(0), 500.0, 50.0),
        (double(64), 564.0, 50.0),
    ];
    let mut even = std::collections::BTreeMap::new();
    for (ring, middle, radius) in &rings {
        for (at, corner) in ring.iter().enumerate() {
            let turn = std::f64::consts::TAU * at as f64 / ring.len() as f64;
            let place = [middle + radius * turn.cos(), 100.0 + radius * turn.sin()];
            even.insert(*corner, place);
        }
    }
    let place = |[x, y, z]: [i32; 3]| match even.get(&[x, z]) {
        Some([x, z]) => [*x, f64::from(y), *z],
        None => [x, y, z].map(f64::from),
    };

    // Diameter, depth and place of each hole, and how many notches there are.
    let hole = |diameter: f64, depth: Option<f64>, x: f64| (diameter, depth, x);
    let cases = [
        (
            "through",
            through,
            vec![hole(50.0, None, 500.0), hole(50.0, None, 900.0)],
            Some(0),
        ),
        ("blind", blind, vec![hole(50.0, Some(30.0), 500.0)], Some(0)),
        (
            "stepped",
            stepped,
            vec![hole(50.0, Some(30.0), 500.0), hole(10.0, None, 500.0)],
            Some(0),
        ),
        (
            "through both cheeks",
            both,
            vec![hole(50.0, None, 500.0)],
            Some(1),
        ),
        ("a peg", peg, vec![], None),
        ("a cone", cone, vec![], None),
        ("an oval one", oval, vec![], None),
        ("eight sides", eight, vec![], None),
        ("uneven sides", uneven, vec![], None),
        // A drilling that goes through would take the other cheek as well.
        ("through one cheek", one, vec![], None),
    ];
    for (name, faces, holes, notches) in cases {
        let import = read("IFCBEAM", &polygons_at(&faces, &place));
        let beam = only(&import);
        let mut found: Vec<_> = beam
            .drills
            .iter()
            .map(|drill| {
                let along = beam.frame.vector_to_world(drill.direction);
                assert!(along.y.abs() > 1.0 - 1e-9, "{name}");
                let at = beam.frame.point_to_world(drill.origin) - PLACE;
                assert!((at.z - 100.0).abs() < 1e-6, "{name}: {at}");
                // It begins at the mouth, and one with a bottom runs into the wood.
                assert!(
                    drill.depth.is_none() || (at.y.abs() < 1e-6 && along.y > 0.0),
                    "{name}: {at}"
                );
                hole(drill.diameter, drill.depth, (at.x * 1e6).round() / 1e6)
            })
            .collect();
        found.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.2.total_cmp(&b.2)));
        assert_eq!(found, holes, "{name}");
        let made = beam.shape.is_none().then_some(beam.notches.len());
        assert_eq!(made, notches, "{name}: {:?}", import.notes);
    }
}

/// The L of [`step`] in a mapped item whose own origin is (100, 0, 0) and that lies at (1000, 0, 0):
/// how much larger it is, and where the corners go that were (100, 50, 50) and (600, 50, 0).
#[test]
fn mapped_items_may_be_larger_mirrored_and_stretched() {
    let map = |item: &str, operator: &str| {
        format!(
            "{}\n#13=IFCREPRESENTATIONMAP(#15,#16);\n#15=IFCAXIS2PLACEMENT3D(#17,$,$);\n\
             #16=IFCSHAPEREPRESENTATION($,'Body','Tessellation',(#12));\n\
             #17=IFCCARTESIANPOINT((100.,0.,0.));\n#18=IFCCARTESIANPOINT((1000.,0.,0.));\n\
             #19=IFCDIRECTION((0.,-1.,0.));\n#20=IFCDIRECTION((0.,0.,1.));\n\
             #14=IFCCARTESIANTRANSFORMATIONOPERATOR3D{operator};\n#10=IFCMAPPEDITEM(#13,#14);",
            item.replace("#10=", "#12=")
        )
    };
    let cases = [
        (
            "as it is",
            "($,$,#18,$,$)",
            1.0,
            [1000., 50., 50.],
            [1500., 50., 0.],
        ),
        (
            "larger",
            "($,$,#18,2.,$)",
            8.0,
            [1000., 100., 100.],
            [2000., 100., 0.],
        ),
        (
            "mirrored",
            "($,#19,#18,$,#20)",
            1.0,
            [1000., -50., 50.],
            [1500., -50., 0.],
        ),
        // Without a third axis Z stays what it is.
        (
            "mirrored in the plane",
            "($,#19,#18,$,$)",
            1.0,
            [1000., -50., 50.],
            [1500., -50., 0.],
        ),
        (
            "stretched",
            "NONUNIFORM($,$,#18,1.,$,2.,3.)",
            6.0,
            [1000., 100., 150.],
            [1500., 100., 0.],
        ),
        (
            "all at once",
            "NONUNIFORM($,#19,#18,2.,#20,1.,1.)",
            2.0,
            [1000., -50., 50.],
            [2000., -50., 0.],
        ),
    ];
    for (name, operator, factor, inner, outer) in cases {
        let import = read("IFCBEAM", &map(&polygons(&step()), operator));
        let element = only(&import);
        assert_eq!(import.notes, vec![], "{name}");
        let brep = element.shape.as_ref().expect(name);
        assert!(
            (volume(brep) / (2.25e6 * factor) - 1.0).abs() < 1e-9,
            "{name}"
        );
        for corner in [inner, outer] {
            let mut corners = brep.vertices.iter();
            let is_it = |v: &DVec3| {
                let there = element.frame.point_to_world(*v) - PLACE;
                there.distance(DVec3::from(corner)) < 1e-6
            };
            assert!(corners.any(is_it), "{name}: {corner:?}");
        }
    }

    // A plate of 200 x 100 x 10 with a bore at (150, 20), and a bar that a plane X + Z = 1000 cuts. Both
    // are drawn straight, and what is square and round stays so.
    let plate = "#30=IFCCARTESIANPOINT((150.,20.));\n#31=IFCAXIS2PLACEMENT2D(#30,$);\n#32=IFCCIRCLE(#31,11.);\n\
                 #33=IFCCARTESIANPOINTLIST2D(((0.,0.),(200.,0.),(200.,100.),(0.,100.)));\n\
                 #34=IFCINDEXEDPOLYCURVE(#33,$,.F.);\n\
                 #35=IFCARBITRARYPROFILEDEFWITHVOIDS(.AREA.,$,#34,(#32));\n#36=IFCDIRECTION((0.,0.,1.));\n\
                 #10=IFCEXTRUDEDAREASOLID(#35,$,#36,10.);";
    let import = read("IFCPLATE", &map(plate, "($,#19,#18,3.,#20)"));
    let element = only(&import);
    let [bore] = element.drills.as_slice() else {
        panic!("{:?}", import.notes)
    };
    let at = element.frame.point_to_world(bore.origin) - PLACE;
    assert!(at.truncate().distance(DVec2::new(1150.0, -60.0)) < 1e-9);
    assert!((bore.diameter - 66.0).abs() < 1e-9 && element.shape.is_none());

    let bar = "#30=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,200.,100.);\n#31=IFCDIRECTION((0.,0.,1.));\n\
               #32=IFCEXTRUDEDAREASOLID(#30,$,#31,2000.);\n#33=IFCCARTESIANPOINT((0.,0.,1000.));\n\
               #34=IFCDIRECTION((1.,0.,1.));\n#35=IFCAXIS2PLACEMENT3D(#33,#34,$);\n#36=IFCPLANE(#35);\n\
               #37=IFCHALFSPACESOLID(#36,.F.);\n#10=IFCBOOLEANCLIPPINGRESULT(.DIFFERENCE.,#32,#37);";
    let import = read("IFCBEAM", &map(bar, "NONUNIFORM($,$,#18,2.,$,1.,1.)"));
    let element = only(&import);
    let [cut] = element.cuts.as_slice() else {
        panic!("{:?}", import.notes)
    };
    // X is twice as long now: X / 2 + Z = 1000 in the coordinates of the bar.
    let normal = element.frame.vector_to_world(cut.normal());
    assert!(normal.distance(DVec3::new(0.5, 0.0, 1.0).normalize()) < 1e-9);
    assert!((element.length - 1100.0).abs() < 1e-6 && element.shape.is_none());
}

/// By the rule of Pappus a body that a profile leaves on its way is as large as the profile times the
/// way of its middle. The strips of a pipe of 20 take 1.6 % off its circle.
#[test]
fn pipes_and_turned_profiles_have_the_volume_of_their_way() {
    let points = "#20=IFCCARTESIANPOINT((0.,0.,0.));\n#21=IFCCARTESIANPOINT((1000.,0.,0.));\n\
                  #22=IFCCARTESIANPOINT((1000.,500.,0.));\n#23=IFCCARTESIANPOINT((0.,500.,0.));\n";
    let disk = std::f64::consts::PI * 400.0;
    let ring = std::f64::consts::PI * (400.0 - 225.0);
    let turned = "#20=IFCCARTESIANPOINT((1050.,0.));\n#21=IFCAXIS2PLACEMENT2D(#20,$);\n\
                  #11=IFCRECTANGLEPROFILEDEF(.AREA.,$,#21,100.,50.);\n#22=IFCCARTESIANPOINT((0.,0.,0.));\n\
                  #23=IFCDIRECTION((0.,1.,0.));\n#24=IFCAXIS1PLACEMENT(#22,#23);\n";
    let way = std::f64::consts::TAU * 1050.0;
    let cases = [
        (
            "a rail with a corner",
            format!(
                "{points}#24=IFCPOLYLINE((#20,#21,#22));\n#10=IFCSWEPTDISKSOLID(#24,20.,$,$,$);"
            ),
            disk * 1500.0,
            [1020., 520., 40.],
        ),
        (
            "a frame of pipe",
            format!(
                "{points}#24=IFCPOLYLINE((#20,#21,#22,#23,#20));\n#10=IFCSWEPTDISKSOLID(#24,20.,15.,$,$);"
            ),
            ring * 3000.0,
            [1040., 540., 40.],
        ),
        (
            "a quarter turn",
            format!("{turned}#10=IFCREVOLVEDAREASOLID(#11,$,#24,90.);"),
            5000.0 * way / 4.0,
            [1100., 50., 1100.],
        ),
        (
            "a whole turn",
            format!("{turned}#10=IFCREVOLVEDAREASOLID(#11,$,#24,360.);"),
            5000.0 * way,
            [2200., 50., 2200.],
        ),
    ];
    for (name, body, wanted, size) in cases {
        let import = read("IFCBEAM", &body);
        let element = only(&import);
        let brep = element.shape.as_ref().expect(name);
        assert!(brep.is_closed(), "{name}");
        let found = volume(brep) / wanted;
        assert!((0.98..1.0001).contains(&found), "{name}: {found}");
        let corners = brep.vertices.iter();
        let corners = corners.map(|v| element.frame.point_to_world(*v));
        let low = corners.clone().reduce(DVec3::min).unwrap();
        let high = corners.reduce(DVec3::max).unwrap();
        let off = high - low - DVec3::from(size);
        assert!(off.abs().max_element() < 3.0, "{name}: {}", high - low);
        assert!(import.notes[0].en.contains("flat strips"), "{name}");
    }

    // A straight one is a round timber.
    let body =
        format!("{points}#24=IFCPOLYLINE((#20,#21));\n#10=IFCSWEPTDISKSOLID(#24,20.,$,$,$);");
    let import = read("IFCMEMBER", &body);
    let element = only(&import);
    assert_eq!(element.section, Section::Round { diameter: 40.0 });
    assert!((element.length - 1000.0).abs() < 1e-9 && import.notes.is_empty());
}

/// A beam of 4000 x 100 x 100 with a cube of 1 cut out of a corner. Along an edge of its top lies a triangle 0.0008
/// wide, which is larger than the faces of the notch: they are not lost behind it, or the body would stay open and the
/// blank that the file knows would stand for it.
#[test]
fn a_sliver_does_not_hide_smaller_faces() {
    let points = [
        "0,0,0",
        "4000,0,0",
        "4000,99,0",
        "3999,99,0",
        "3999,100,0",
        "0,100,0",
        "0,0,100",
        "4000,0,100",
        "4000,100,100",
        "0,100,100",
        "4000,99,1",
        "3999,99,1",
        "3999,100,1",
        "4000,100,1",
        "2000,0.0008,100",
    ];
    let real = |point: &str| {
        list(
            point
                .split(',')
                .map(|n| n.parse::<f64>().unwrap())
                .map(|n| format!("{n:?}")),
        )
    };
    let faces = [
        "1,6,5,4,3,2",
        "7,8,15",
        "7,15,8,9,10",
        "1,2,8,7",
        "6,10,9,14,13,5",
        "1,7,10,6",
        "2,3,11,14,9,8",
        "3,4,12,11",
        "4,5,13,12",
        "11,12,13,14",
    ];
    let mut body = format!("#11=IFCCARTESIANPOINTLIST3D({});\n", list(points.map(real)));
    for (number, face) in faces.iter().enumerate() {
        body += &format!("#{}=IFCINDEXEDPOLYGONALFACE(({face}));\n", 100 + number);
    }
    let all = (0..faces.len()).map(|number| format!("#{}", 100 + number));
    body += &format!("#10=IFCPOLYGONALFACESET(#11,.T.,{},$);\n", list(all));
    let own = [
        ("BlankLength", "IFCLENGTHMEASURE(4000.)"),
        ("SectionKind", "IFCLABEL('RECT')"),
        ("SectionWidth", "IFCLENGTHMEASURE(100.)"),
        ("SectionHeight", "IFCLENGTHMEASURE(100.)"),
        ("Cut", "IFCBOOLEAN(.T.)"),
    ];
    for (number, (name, value)) in own.iter().enumerate() {
        body += &format!(
            "#{}=IFCPROPERTYSINGLEVALUE('{name}',$,{value},$);\n",
            200 + number
        );
    }
    body += "#210=IFCPROPERTYSET('s',$,'FratoCAD',$,(#200,#201,#202,#203,#204));\n\
             #211=IFCRELDEFINESBYPROPERTIES('r',$,$,$,(#9),#210);";
    let import = read("IFCBEAM", &body);
    let beam = only(&import);
    assert!(!beam.is_lacking, "{:?}", import.notes);
    match &beam.shape {
        Some(shape) => {
            assert!(shape.is_closed());
            assert!(
                (volume(shape) - 39_999_999.0).abs() < 0.1,
                "{}",
                volume(shape)
            );
        }
        None => assert_eq!((beam.notches.len(), beam.length), (1, 4000.0)),
    }
}

/// A post of 200 x 100, 2000 long, that a plane X + Z = 1000 cuts, so its middle is 1000 long. Across it goes
/// a hole of 80 at the height of 500, and one that lies in what is cut off. What is left is
/// 200 x 100 x 1000 - 1600 pi x 100 = 19 497 345 mm3, 2.5 % less than without the hole.
#[test]
fn a_volume_that_the_file_states_is_held_against_the_body() {
    let body = "#30=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,200.,100.);\n#31=IFCDIRECTION((0.,0.,1.));\n\
                #32=IFCEXTRUDEDAREASOLID(#30,$,#31,2000.);\n#33=IFCCARTESIANPOINT((0.,0.,1000.));\n\
                #34=IFCDIRECTION((1.,0.,1.));\n#35=IFCAXIS2PLACEMENT3D(#33,#34,$);\n#36=IFCPLANE(#35);\n\
                #37=IFCHALFSPACESOLID(#36,.F.);\n#38=IFCCIRCLEPROFILEDEF(.AREA.,$,$,40.);\n\
                #39=IFCDIRECTION((0.,1.,0.));\n#40=IFCCARTESIANPOINT((0.,-60.,500.));\n\
                #41=IFCAXIS2PLACEMENT3D(#40,#39,$);\n#42=IFCEXTRUDEDAREASOLID(#38,#41,#31,120.);\n\
                #43=IFCCARTESIANPOINT((0.,-60.,1500.));\n#44=IFCAXIS2PLACEMENT3D(#43,#39,$);\n\
                #45=IFCEXTRUDEDAREASOLID(#38,#44,#31,120.);\n#46=IFCBOOLEANRESULT(.DIFFERENCE.,#32,#45);\n\
                #47=IFCBOOLEANRESULT(.DIFFERENCE.,#46,#42);\n#10=IFCBOOLEANRESULT(.DIFFERENCE.,#47,#37);\n";
    let cubic = "#94=IFCSIUNIT(*,.VOLUMEUNIT.,$,.CUBIC_METRE.);\n#95=IFCMEASUREWITHUNIT(IFCVOLUMEMEASURE(0.001),#94);\n\
                 #96=IFCCONVERSIONBASEDUNIT($,.VOLUMEUNIT.,'LITRE',#95);\n\
                 #97=IFCSIUNIT(*,.VOLUMEUNIT.,.DECI.,.CUBIC_METRE.);\n";
    let (same, other) = (Some(true), Some(false));
    // The unit of the project, the quantity with its own unit, and whether it is the volume.
    let cases = [
        ("cubic metres", ",#94", "'NetVolume',$,$,0.0195,$", same),
        ("without the hole", ",#94", "'NetVolume',$,$,0.02,$", other),
        ("litres", ",#96", "'NetVolume',$,$,19.5,$", same),
        ("cubic decimetres", ",#97", "'NetVolume',$,$,19.5,$", same),
        ("its own unit", ",#94", "'NetVolume',$,#97,19.5,$", same),
        ("no unit", "", "'NetVolume',$,$,19.5,$", None),
        ("nothing", ",#94", "'NetVolume',$,$,0.,$", None),
        (
            "the timber before",
            ",#94",
            "'GrossVolume',$,$,0.04,$",
            None,
        ),
    ];
    for (name, unit, quantity, wanted) in cases {
        let body = format!(
            "{body}{cubic}#50=IFCQUANTITYVOLUME({quantity});\n\
             #51=IFCELEMENTQUANTITY('q',$,'Qto_ColumnBaseQuantities',$,$,(#50));\n\
             #52=IFCRELDEFINESBYPROPERTIES('r',$,$,$,(#9),#51);"
        );
        let text = String::from_utf8(file("IFCCOLUMN", &body)).unwrap();
        let text = text.replace("((#1,#93))", &format!("((#1,#93{unit}))"));
        let import = import_ifc_bytes(text.as_bytes(), &Limits::default()).expect("import");
        assert!(only(&import).shape.is_none(), "{name}");
        let told = |words: &str| import.notes.iter().any(|note| note.en.contains(words));
        let found = match (told("is the one that the file"), told("has another volume")) {
            (false, false) => None,
            (is_same, _) => Some(is_same),
        };
        assert_eq!(found, wanted, "{name}: {:?}", import.notes);
        assert_eq!(import.gaps.other_volume, usize::from(wanted == other));
    }
}
