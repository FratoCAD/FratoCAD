//! What STEP and IFC files hold.

use super::*;

/// A piece of steel with its volume and the box around it.
#[derive(Debug, Clone)]
struct Steel {
    name: String,
    volume: f64,
    low: DVec3,
    high: DVec3,
}

impl Steel {
    /// Takes this one out of those that were read.
    fn take_from(&self, read: &mut Vec<Self>) {
        let is_it = |found: &Self| {
            found.name == self.name
                && (found.low - self.low).length() < 1e-3
                && (found.high - self.high).length() < 1e-3
                && (found.volume / self.volume - 1.0).abs() < 1e-6
        };
        let place = read.iter().position(is_it);
        read.swap_remove(place.unwrap_or_else(|| panic!("no {self:?} in {read:#?}")));
    }
}

/// The volume of a cylinder.
fn round(diameter: f64, height: f64) -> f64 {
    std::f64::consts::PI * diameter * diameter / 4.0 * height
}

/// The volume of a prism with this distance across the flats of its hexagon.
fn hexagon(flats: f64, height: f64) -> f64 {
    flats * flats * 3.0_f64.sqrt() / 2.0 * height
}

/// Two posts between a pair of ties, each held by two bolts, a purlin screwed onto the front tie,
/// and a plate with two pins in the foot of the first post. Gives the hardware, piece by piece.
fn trestle(session: &mut Session) -> Vec<Vec<Steel>> {
    for (name, start, end, width, height) in [
        ("P1", [-50, -50, 0], [-50, -50, 3000], 100, 100),
        ("P2", [3950, -50, 0], [3950, -50, 3000], 100, 100),
        ("T1", [-500, -110, 2500], [4500, -110, 2500], 60, 200),
        ("T2", [-500, 50, 2500], [4500, 50, 2500], 60, 200),
        ("Purlin", [2000, -300, 2700], [2000, 300, 2700], 80, 100),
    ] {
        let beam = json!({"name": name, "start": start, "end": end, "width": width,
            "height": height});
        run(session, "beam.create", beam);
    }
    for fastener in [
        json!({"start": [0, -110, 2550], "direction": [0, 1, 0], "diameter": 16, "count": 2,
            "spacing": 100, "along": [0, 0, 1]}),
        json!({"start": [4000, -110, 2550], "direction": [0, 1, 0], "diameter": 16, "count": 2,
            "spacing": 100, "along": [0, 0, 1]}),
        json!({"kind": "dowel", "start": [0, -50, 100], "direction": [0, 1, 0], "diameter": 12,
            "count": 2, "spacing": 80, "along": [0, 0, 1], "plate": 8}),
        json!({"kind": "screw", "start": [1960, -80, 2800], "direction": [0, 0, -1],
            "diameter": 8, "length": 200}),
    ] {
        let made = run(session, "fastener.create", fastener);
        // A bolt through both ties and a post between them names the three.
        let names = |note: &Message| note.en.starts_with("It goes through 3 timbers: ");
        assert!(made.notes.iter().all(names), "{:?}", made.notes);
    }
    let around = |name: &str, volume, at: [f64; 3], half: [f64; 3]| Steel {
        name: name.to_owned(),
        volume,
        low: DVec3::from(at) - DVec3::from(half),
        high: DVec3::from(at) + DVec3::from(half),
    };
    // From corner to corner a hexagon is 2 / sqrt(3) times as wide as across its flats.
    let corner = |flats: f64| flats / 3.0_f64.sqrt();
    let mut all = Vec::new();
    // 60 + 100 + 60 of wood, two washers of 5, a nut of 14.8 and 2 for a turn of thread: 246.8.
    // From 160 on bolts come in steps of 20, so 260. The head of 10 lies on the washer in front of
    // the tie at y = -110.
    for (x, z) in [
        (0.0, 2550.0),
        (0.0, 2650.0),
        (4000.0, 2550.0),
        (4000.0, 2650.0),
    ] {
        let six = |height: f64| [12.0, height / 2.0, corner(24.0)];
        let ring = round(56.0, 5.0) - round(16.0, 5.0);
        let nut = hexagon(24.0, 14.8) - round(16.0, 14.8);
        let bolt = round(16.0, 260.0) + hexagon(24.0, 10.0);
        all.push(vec![
            around("Bolzen M16 x 260", bolt, [x, 10.0, z], six(270.0)),
            around(
                "Unterlegscheibe 56 x 5",
                ring,
                [x, -112.5, z],
                [28.0, 2.5, 28.0],
            ),
            around(
                "Unterlegscheibe 56 x 5",
                ring,
                [x, 112.5, z],
                [28.0, 2.5, 28.0],
            ),
            around("Mutter M16", nut, [x, 122.4, z], six(14.8)),
        ]);
    }
    for z in [100.0, 180.0] {
        let half = [6.0, 50.0, 6.0];
        let pin = around(
            "Stabdübel 12 x 100",
            round(12.0, 100.0),
            [0.0, 0.0, z],
            half,
        );
        all.push(vec![pin]);
    }
    // From the foot two diameters past the upper pin, 204, so 210; as wide as the post.
    all.push(vec![around(
        "Stahlblech 210 x 100 x 8",
        210.0 * 100.0 * 8.0 - 2.0 * round(12.0, 8.0),
        [0.0, 0.0, 105.0],
        [50.0, 4.0, 105.0],
    )]);
    // The head of 5.5 lies on the purlin at z = 2800.
    all.push(vec![around(
        "Holzschraube 8 x 200",
        round(8.0, 200.0) + hexagon(13.0, 5.5),
        [1960.0, -80.0, 2702.75],
        [6.5, corner(13.0), 102.75],
    )]);
    all
}

#[test]
fn a_step_file_holds_every_bolt_nut_washer_and_plate_in_its_place() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trestle.step");
    let mut session = real();
    let steel = trestle(&mut session);
    let outcome = run(&mut session, "file.export_step", json!({"path": path}));
    assert_eq!(outcome.value, json!({"parts": 5, "hardware": 8}));
    assert_eq!(outcome.notes, vec![]);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.contains("FILE_NAME('trestle.step','20"),
        "its name and the time"
    );
    let mut read = Vec::new();
    for (name, solid) in frato_kernel::from_step(&text).unwrap() {
        solid.check().unwrap();
        let bounds = solid.bounds().unwrap();
        read.push(Steel {
            name: name.unwrap(),
            volume: solid.volume().unwrap(),
            low: bounds.min,
            high: bounds.max,
        });
    }
    for piece in steel.iter().flatten() {
        piece.take_from(&mut read);
    }
    let mut timbers: Vec<_> = read.iter().map(|solid| solid.name.as_str()).collect();
    timbers.sort_unstable();
    assert_eq!(timbers, ["P1", "P2", "Purlin", "T1", "T2"]);
}

/// The volume within the triangles of a binary STL file, and its lowest and highest corner.
fn stl(bytes: &[u8]) -> (f64, DVec3, DVec3) {
    let number = |at: &[u8]| f64::from(f32::from_le_bytes(at.try_into().unwrap()));
    let corner = |at: &[u8]| DVec3::new(number(&at[..4]), number(&at[4..8]), number(&at[8..12]));
    let (mut volume, mut low, mut high) = (0.0, DVec3::MAX, DVec3::MIN);
    for own in bytes[84..].chunks(50) {
        let [a, b, c] = [12, 24, 36].map(|at| corner(&own[at..at + 12]));
        volume += a.dot(b.cross(c)) / 6.0;
        (low, high) = [a, b, c]
            .iter()
            .fold((low, high), |(low, high), p| (low.min(*p), high.max(*p)));
    }
    (volume, low, high)
}

/// Two posts of 100 x 100 x 2000, 5000 and 8000 along X, one of them with a notch of 200 x 100 x 60.
#[test]
fn a_mesh_file_holds_what_is_seen_to_scale() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = real();
    for x in [5000.0, 8000.0] {
        beam(&mut session, [x, 0.0, 0.0], [x, 0.0, 2000.0], 100.0, 100.0);
    }
    let notch = json!({"elements": [1], "side": "top", "end": "start", "at": 300, "length": 200, "depth": 60});
    run(&mut session, "joint.recess", notch);
    let path = dir.path().join("Posts.STL");
    let outcome = run(
        &mut session,
        "file.export_mesh",
        json!({"path": path, "scale": 50}),
    );
    assert_eq!(outcome.value, json!({"parts": 2, "hardware": 0}));
    let (volume, low, high) = stl(&std::fs::read(&path).unwrap());
    // From corner to corner: 5000 to 8100 along X, 0 to 100 along Y and 0 to 2000 upwards.
    let by_hand = (2.0 * 2e7 - 1.2e6) / f64::powi(50.0, 3);
    assert!((volume / by_hand - 1.0).abs() < 1e-4, "{volume}");
    assert!((low - DVec3::new(100.0, 0.0, 0.0)).length() < 1e-3, "{low}");
    assert!(
        (high - DVec3::new(162.0, 2.0, 40.0)).length() < 1e-3,
        "{high}"
    );

    let named = json!({"elements": [1], "name": "Stiel", "colour": "#ff0000"});
    run(&mut session, "edit.attributes", named);
    run(&mut session, "list.number", json!({}));
    let path = dir.path().join("posts.glb");
    run(&mut session, "file.export_mesh", json!({"path": path}));
    let file = std::fs::read(&path).unwrap();
    assert_eq!(&file[..4], b"glTF");
    let length = u32::from_le_bytes(file[12..16].try_into().unwrap()) as usize;
    let tree: Value = serde_json::from_slice(&file[20..20 + length]).unwrap();
    let post = &tree["nodes"][1];
    assert_eq!(post["name"], json!("Stiel"));
    assert!(post["extras"]["number"].is_string(), "{post}");
    // Its colour is its own, that of the other one comes from the material.
    let look = |node: &Value| {
        let mesh = &tree["meshes"][node["mesh"].as_u64().unwrap() as usize];
        let look = mesh["primitives"][0]["material"].as_u64().unwrap() as usize;
        tree["materials"][look]["pbrMetallicRoughness"]["baseColorFactor"].clone()
    };
    assert_eq!(look(post), json!([1.0, 0.0, 0.0, 1.0]));
    assert_ne!(look(&tree["nodes"][2]), look(post));

    for (wrong, name) in [
        (json!({"path": dir.path().join("a.obj")}), "path"),
        (json!({"path": path, "scale": 0.5}), "scale"),
    ] {
        let error = run_err(&mut session, "file.export_mesh", wrong);
        assert!(
            matches!(&error, CommandError::BadParameter { name: own, .. } if own == name),
            "{error:?}"
        );
    }
}

/// The trestle written, read into another drawing one metre further along X, and written from there.
#[test]
fn a_step_file_comes_back_as_bodies_in_their_exact_shape() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trestle.step");
    let mut first = real();
    let steel = trestle(&mut first);
    run(&mut first, "file.export_step", json!({"path": path}));

    let mut session = real();
    let outcome = run(
        &mut session,
        "file.import_step",
        json!({"path": path, "at": [1000, 0, 0]}),
    );
    let pieces = steel.iter().flatten().count();
    let expected = json!({"bodies": 5 + pieces, "surfaces": 0, "missing": 0, "assemblies": 1});
    assert_eq!(outcome.value, expected);
    session.wait_idle();
    // A post of 100 x 100 x 3000: the longest side is its length, however it stands in the file.
    let elements = session.elements();
    let post = elements.iter().find(|one| one.name == "P1").unwrap();
    assert!((post.length - 3000.0).abs() < 1e-6, "{post:?}");

    let again = dir.path().join("again.step");
    run(&mut session, "file.export_step", json!({"path": again}));
    let text = std::fs::read_to_string(&again).unwrap();
    let mut read = Vec::new();
    for (name, solid) in frato_kernel::from_step(&text).unwrap() {
        let bounds = solid.bounds().unwrap();
        read.push(Steel {
            name: name.unwrap(),
            volume: solid.volume().unwrap(),
            low: bounds.min - DVec3::X * 1000.0,
            high: bounds.max - DVec3::X * 1000.0,
        });
    }
    for piece in steel.iter().flatten() {
        piece.take_from(&mut read);
    }
    assert_eq!(read.len(), 5, "{read:?}");
    run(&mut session, "edit.undo", json!({}));
    assert!(session.elements().is_empty());

    // Half a file is refused, and the drawing stays as it is.
    std::fs::write(&again, &text[..text.len() / 2]).unwrap();
    let error = session.execute("file.import_step", &json!({"path": again}));
    let said = error.unwrap_err().to_string();
    assert!(
        said.contains("STEP") && !said.contains("no STEP file"),
        "{said}"
    );
    assert!(session.elements().is_empty());
    std::fs::write(&again, "A letter with the ending of a drawing").unwrap();
    let error = session.execute("file.import_step", &json!({"path": again}));
    let said = error.unwrap_err().to_string();
    assert!(said.contains("is no STEP file"), "{said}");
}

/// Beams of 3000 x 100 x 100 in site coordinates, 12 and 500 km away, beside one at the origin. The kernel takes no shape
/// further out than 10 km: the shape stays near its own origin, and only its place in the file says how far it is.
#[test]
fn a_step_file_takes_timbers_far_from_the_origin() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("site.step");
    let mut session = real();
    for (x, height) in [(0.0, 200.0), (12e6, 100.0), (500e6, 100.0)] {
        beam(
            &mut session,
            [x, 0.0, 0.0],
            [x + 3000.0, 0.0, 0.0],
            100.0,
            height,
        );
    }
    let outcome = run(&mut session, "file.export_step", json!({"path": path}));
    assert_eq!(outcome.value["parts"], json!(3));
    let text = std::fs::read_to_string(&path).unwrap();
    let points = text
        .lines()
        .filter(|line| line.contains("CARTESIAN_POINT("));
    let points: Vec<_> = points.collect();
    for (begins, place) in [("(12", "(12000000."), ("(500", "(500000000.")] {
        let far: Vec<_> = points.iter().filter(|line| line.contains(begins)).collect();
        assert_eq!(far.len(), 1, "{far:?}");
        assert!(far[0].contains(place), "{far:?}");
    }
}

/// Three posts with one notch, at the bottom, at the top and in the side next to that, are one position in the list and
/// one product in the file, also without a name. Each stands where it was: the notch of the second is at its other end.
#[test]
fn one_number_is_one_product_in_a_step_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("1.step");
    for name in ["Stiel", ""] {
        let mut session = real();
        for (y, side, end) in [
            (0.0, "top", "start"),
            (500.0, "top", "end"),
            (900.0, "front", "start"),
        ] {
            let (from, to) = ([0.0, y, 0.0], [2000.0, y, 0.0]);
            let id = beam(&mut session, from, to, 100.0, 100.0);
            let named = json!({"elements": [id], "name": name});
            run(&mut session, "edit.attributes", named);
            let notch = json!({"elements": [id], "side": side, "end": end, "at": 300, "length": 200, "depth": 60});
            run(&mut session, "joint.recess", notch);
        }
        run(
            &mut session,
            "list.number",
            json!({"purpose": "production"}),
        );
        run(&mut session, "file.export_step", json!({"path": path}));
        let text = std::fs::read_to_string(&path).unwrap();
        let products = text.lines().filter(|line| line.contains("=PRODUCT("));
        assert_eq!(products.count(), 2, "{name}: the drawing and the post");
        assert_eq!(text.matches("NEXT_ASSEMBLY_USAGE_OCCURRENCE(").count(), 3);
        let read = frato_kernel::from_step(&text).unwrap();
        let mut middles: Vec<_> = (read.iter())
            .map(|(_, solid)| {
                // 100 x 100 x 2000 less 200 x 100 x 60.
                assert!((solid.volume().unwrap() - 18_800_000.0).abs() < 1.0);
                solid.centroid().unwrap().x
            })
            .collect();
        middles.sort_by(f64::total_cmp);
        // The missing 1 200 000 lie 600 before and behind the middle.
        let off = 600.0 * 1.2 / 18.8;
        for (found, by_hand) in middles
            .iter()
            .zip([1000.0 - off, 1000.0 + off, 1000.0 + off])
        {
            assert!((found - by_hand).abs() < 1e-3, "{name}: {middles:?}");
        }
    }
}

/// The entities of a STEP text by their number, each with its name and its values.
struct Entities(HashMap<u64, (String, Vec<String>)>);

/// Splits at the commas that are in no brackets and no text.
fn values(text: &str) -> Vec<String> {
    let (mut depth, mut is_text) = (0, false);
    let mut found = vec![String::new()];
    for c in text.chars() {
        match c {
            '\'' => is_text = !is_text,
            '(' if !is_text => depth += 1,
            ')' if !is_text => depth -= 1,
            ',' if !is_text && depth == 0 => {
                found.push(String::new());
                continue;
            }
            _ => {}
        }
        found.last_mut().unwrap().push(c);
    }
    found
}

impl Entities {
    fn read(text: &str) -> Self {
        let lines = text.lines().filter_map(|line| {
            let (id, rest) = line.strip_prefix('#')?.split_once('=')?;
            let (name, rest) = rest.strip_suffix(");")?.split_once('(')?;
            Some((id.parse().unwrap(), (name.to_owned(), values(rest))))
        });
        Self(lines.collect())
    }

    /// The values of the entity that this one refers to.
    fn at(&self, reference: &str) -> &(String, Vec<String>) {
        &self.0[&reference.trim_start_matches('#').parse().unwrap()]
    }

    fn list(text: &str) -> Vec<String> {
        values(text.strip_prefix('(').unwrap().strip_suffix(')').unwrap())
    }

    /// The numbers of a point or a direction.
    fn numbers(&self, reference: &str) -> Vec<f64> {
        let list = Self::list(&self.at(reference).1[0]);
        list.iter().map(|n| n.parse().unwrap()).collect()
    }

    fn vector(&self, reference: &str) -> DVec3 {
        DVec3::from_slice(&self.numbers(reference))
    }

    fn all(&self, name: &str) -> Vec<&Vec<String>> {
        let all = self.0.values().filter(|(n, _)| n == name);
        all.map(|(_, values)| values).collect()
    }

    /// The text of a name, with the only two letters outside ASCII that occur here.
    fn name(&self, product: &[String]) -> String {
        product[2]
            .trim_matches('\'')
            .replace("\\X2\\00FC\\X0\\", "ü")
    }

    /// The area of a profile and points around it.
    fn profile(&self, reference: &str) -> (f64, Vec<DVec2>) {
        let (name, values) = self.at(reference);
        let number = |i: usize| values[i].parse::<f64>().unwrap();
        let square = |r: f64| vec![DVec2::splat(-r), DVec2::splat(r)];
        match name.as_str() {
            "IFCCIRCLEPROFILEDEF" => (round(2.0 * number(3), 1.0), square(number(3))),
            "IFCCIRCLEHOLLOWPROFILEDEF" => {
                let hole = round(2.0 * (number(3) - number(4)), 1.0);
                (round(2.0 * number(3), 1.0) - hole, square(number(3)))
            }
            _ => {
                let points = Self::list(&self.at(&values[2]).1[0]);
                let points = points.iter().map(|p| DVec2::from_slice(&self.numbers(p)));
                let points: Vec<DVec2> = points.collect();
                let sides = points.windows(2).map(|p| p[0].perp_dot(p[1]) / 2.0);
                let holes = values.get(3).map_or(Vec::new(), |holes| Self::list(holes));
                let holes = holes.iter().map(|hole| {
                    let radius: f64 = self.at(hole).1[1].parse().unwrap();
                    round(2.0 * radius, 1.0)
                });
                (sides.sum::<f64>() - holes.sum::<f64>(), points)
            }
        }
    }

    /// A product measured by way of the shape that it shares.
    fn measured(&self, product: &[String]) -> Steel {
        let place = &self.at(&self.at(&product[5]).1[1]).1;
        let (origin, z) = (self.vector(&place[0]), self.vector(&place[1]));
        let x = self.vector(&place[2]);
        let frame = Frame::new(origin, x, z.cross(x)).unwrap();
        let shape = &Self::list(&self.at(&product[6]).1[2])[0];
        let item = &Self::list(&self.at(shape).1[3])[0];
        assert_eq!(self.at(item).0, "IFCMAPPEDITEM");
        let map = &self.at(&self.at(item).1[0]).1;
        let (mut volume, mut corners) = (0.0, Vec::new());
        for solid in Self::list(&self.at(&map[1]).1[3]) {
            let (name, values) = self.at(&solid);
            assert_eq!(name, "IFCEXTRUDEDAREASOLID");
            let (area, points) = self.profile(&values[0]);
            let from = self.vector(&self.at(&values[1]).1[0]);
            let height: f64 = values[3].parse().unwrap();
            volume += area * height;
            for z in [0.0, height] {
                let points = points.iter().map(|p| from + p.extend(z));
                corners.extend(points.map(|p| frame.point_to_world(p)));
            }
        }
        let bounds = Aabb::around(corners).unwrap();
        Steel {
            name: self.name(product),
            volume,
            low: bounds.min,
            high: bounds.max,
        }
    }
}

#[test]
fn an_ifc_file_holds_the_hardware_and_what_it_ties_together() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trestle.ifc");
    let mut session = real();
    let steel = trestle(&mut session);
    let outcome = run(&mut session, "file.export_ifc", json!({"path": path}));
    assert_eq!(
        outcome.value,
        json!({"parts": 5, "hardware": 8, "assemblies": 0})
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let file = Entities::read(&text);

    let mut products = file.all("IFCMECHANICALFASTENER");
    products.extend(file.all("IFCDISCRETEACCESSORY"));
    let mut read: Vec<Steel> = products.iter().map(|p| file.measured(p)).collect();
    for pieces in &steel {
        let whole = Steel {
            name: pieces[0].name.clone(),
            volume: pieces.iter().map(|piece| piece.volume).sum(),
            low: pieces.iter().map(|p| p.low).reduce(DVec3::min).unwrap(),
            high: pieces.iter().map(|p| p.high).reduce(DVec3::max).unwrap(),
        };
        whole.take_from(&mut read);
    }
    assert_eq!(read.len(), 0, "{read:?}");
    // Equal ones share one shape and one type.
    let mut kinds: Vec<_> = file
        .all("IFCRELDEFINESBYTYPE")
        .iter()
        .map(|rel| {
            let (entity, of_type) = file.at(&rel[5]);
            let name = file.name(of_type);
            let count = Entities::list(&rel[4]).len();
            (name, entity.as_str(), of_type[9..].join(","), count)
        })
        .collect();
    kinds.sort();
    let kinds: Vec<_> = kinds
        .iter()
        .map(|(name, entity, sizes, count)| (name.as_str(), *entity, sizes.as_str(), *count))
        .collect();
    let fastener = "IFCMECHANICALFASTENERTYPE";
    assert_eq!(
        kinds,
        [
            ("Bolzen M16 x 260", fastener, ".BOLT.,16.,260.", 4),
            ("Holzschraube 8 x 200", fastener, ".SCREW.,8.,200.", 1),
            ("Stabdübel 12 x 100", fastener, ".DOWEL.,12.,100.", 2),
            (
                "Stahlblech 210 x 100 x 8",
                "IFCDISCRETEACCESSORYTYPE",
                ".NOTDEFINED.",
                1
            ),
        ]
    );
    assert_eq!(file.all("IFCREPRESENTATIONMAP").len(), 4);

    let mut ties: Vec<_> = file
        .all("IFCRELCONNECTSWITHREALIZINGELEMENTS")
        .iter()
        .map(|rel| {
            let name = |reference: &str| file.name(&file.at(reference).1);
            let by = Entities::list(&rel[7]);
            (name(&rel[5]), name(&rel[6]), name(&by[0]), by.len())
        })
        .collect();
    ties.sort();
    let ties: Vec<_> = ties
        .iter()
        .map(|(a, b, by, count)| (a.as_str(), b.as_str(), by.as_str(), *count))
        .collect();
    assert_eq!(
        ties,
        [
            ("P1", "Stahlblech 210 x 100 x 8", "Stabdübel 12 x 100", 2),
            ("P1", "T2", "Bolzen M16 x 260", 2),
            ("P2", "T2", "Bolzen M16 x 260", 2),
            ("Purlin", "T1", "Holzschraube 8 x 200", 1),
            ("T1", "P1", "Bolzen M16 x 260", 2),
            ("T1", "P2", "Bolzen M16 x 260", 2),
        ]
    );
    let first = file.0.values().map(|(_, values)| values[0].as_str());
    let mut ids: Vec<&str> = first
        .filter(|v| v.starts_with('\'') && v.len() == 24)
        .collect();
    ids.sort_unstable();
    let twice: Vec<_> = ids.windows(2).filter(|pair| pair[0] == pair[1]).collect();
    assert!(twice.is_empty() && ids.len() > 20, "{ids:?}");

    // Steel does not come back as timber, and the reader says that it is not there.
    let mut again = real();
    let read = run(&mut again, "file.import_ifc", json!({"path": path}));
    assert_eq!(again.elements().len(), 5);
    let messages = read.notes.iter().chain(&read.details);
    let mut words = messages.map(|message| message.de.as_str());
    assert!(
        words.any(|w| w.contains("Verbindungsmittel und Kleinteile (8)")),
        "{read:?}"
    );
}

/// A log of 220 by 4000, its end cut at 45 degrees, so that it loses half of a cylinder 220 long: pi 110^2 (4000 - 110)
/// stay. A circle of 84 corners lacks (2 pi / 84)^2 / 6 = 0.093 % of its area; its sides lie 110 (1 - cos(pi / 84)) =
/// 0.077 inside. A beam of 3000 by 120 by 200 with a bore of 40 across: sides 0.2 inside want pi / acos(1 - 0.2 / 20) =
/// 22.2, and 32 are the least. Each side is one face, beside two ends or the six faces of the beam.
#[test]
fn round_faces_are_few_flat_ones_in_an_ifc_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("round.ifc");
    let log = json!({"start": [0, 0, 0], "end": [4000, 0, 0], "diameter": 220});
    let sawn = PI * 110.0 * 110.0 * 3890.0;
    let bored = 72e6 - PI * 400.0 * 120.0;
    // Of a log sawn lengthwise 98 beside its axis a thin cap is left, in which the sides lack more than 0.1 %.
    let cap =
        110.0 * 110.0 * (98.0_f64 / 110.0).acos() - 98.0 * (110.0_f64.powi(2) - 98.0 * 98.0).sqrt();
    for (part, joint, faces, volume) in [
        (log.clone(), "joint.end_cut", 84 + 2, sawn),
        (log, "joint.plane_cut", 2 * 26 + 3, 4000.0 * cap),
        (
            json!({"start": [0, 0, 0], "end": [3000, 0, 0], "width": 120, "height": 200}),
            "joint.drill",
            32 + 6,
            bored,
        ),
        // 52 sides keep a bore of 200 within 0.2 of its round face.
        (
            json!({"start": [0, 0, 0], "end": [3000, 0, 0], "width": 120, "height": 400}),
            "joint.drill",
            52 + 6,
            144e6 - PI * 1e4 * 120.0,
        ),
    ] {
        let mut session = real();
        let command = if part["diameter"].is_null() {
            "beam.create"
        } else {
            "beam.round"
        };
        let id = made(&run(&mut session, command, part), "element");
        let params = match joint {
            "joint.drill" => {
                let (diameter, z) = if faces == 52 + 6 {
                    (200, 200)
                } else {
                    (40, 100)
                };
                json!({"elements": [id], "start": [1000, -70, z], "direction": [0, 1, 0], "diameter": diameter})
            }
            "joint.plane_cut" => {
                json!({"elements": [id], "point": [0, 208, 0], "normal": [0, 1, 0], "keep": [0, 215, 0]})
            }
            _ => json!({"element": id, "end": "end", "tilt": PI / 4.0}),
        };
        run(&mut session, joint, params);
        run(&mut session, "file.export_ifc", json!({"path": path}));
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            text.matches("=IFCINDEXEDPOLYGONALFACE").count(),
            faces,
            "{joint}"
        );
        let mut again = real();
        run(&mut again, "file.import_ifc", json!({"path": path}));
        again.wait_idle();
        let scene = again.scene();
        let read = scene.items[0].mesh.enclosed_volume();
        assert!(
            (read / volume - 1.0).abs() < 1e-3,
            "{joint}: {read} {volume}"
        );
    }
}

#[test]
fn hardware_stays_out_when_it_is_not_wanted_or_only_holds_auxiliary_solids() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = real();
    let mut pair = |y: f64| {
        let upper = beam(&mut session, [0.0, y, 0.0], [500.0, y, 0.0], 100.0, 60.0);
        let lower = beam(
            &mut session,
            [0.0, y, -60.0],
            [500.0, y, -60.0],
            100.0,
            60.0,
        );
        [upper, lower]
    };
    let aids = pair(0.0);
    let built = pair(1000.0);
    let bolts = json!({"start":[250,50,60], "direction":[0,0,-1], "count":2,
        "along":[0,1,0], "spacing":1000, "diameter":16});
    run(&mut session, "fastener.create", bolts);
    // Each bolt holds two 60 mm timbers. The first is at y=50,
    // the second at y=50+1000, regardless of which parts are written.
    let path = dir.path().join("both.ifc");
    run(&mut session, "file.export_ifc", json!({"path": path}));
    let file = Entities::read(&std::fs::read_to_string(path).unwrap());
    let id_at = |y: f64| {
        let bolts = file.all("IFCMECHANICALFASTENER");
        let bolt = bolts
            .iter()
            .find(|bolt| {
                let steel = file.measured(bolt);
                ((steel.low.y + steel.high.y) / 2. - y).abs() < 1e-6
            })
            .unwrap();
        bolt[0].clone()
    };
    let second = id_at(1050.);
    assert_ne!(second, id_at(50.));
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": aids, "auxiliary": true}),
    );
    for (more, parts, hardware) in [
        (json!({}), 2, 1),
        (json!({"auxiliary": true}), 4, 2),
        (json!({"hardware": false}), 2, 0),
        (json!({"parts":"selected"}), 1, 1),
    ] {
        if more.get("parts").is_some() {
            // First bolt: upper selected but auxiliary, lower built but
            // not selected. Only the second bolt has a timber in the file.
            let lower = json!({"elements":[aids[1]],"auxiliary":false});
            run(&mut session, "edit.attributes", lower);
            let chosen = json!({"elements":[aids[0],built[0]],"mode":"replace"});
            run(&mut session, "edit.select", chosen);
        }
        for (id, file) in [
            ("file.export_step", "a.step"),
            ("file.export_ifc", "a.ifc"),
            ("file.export_mesh", "a.glb"),
        ] {
            let mut params = more.clone();
            params["path"] = json!(dir.path().join(file));
            let outcome = run(&mut session, id, params);
            let written = [&outcome.value["parts"], &outcome.value["hardware"]];
            assert_eq!(written, [parts, hardware], "{id} {more}");
            let text = std::fs::read(dir.path().join(file)).unwrap();
            let text = String::from_utf8_lossy(&text);
            let bolts = match id {
                "file.export_ifc" => {
                    let file = Entities::read(&text);
                    let bolts = file.all("IFCMECHANICALFASTENER");
                    if more.get("parts").is_some() {
                        assert_eq!(bolts[0][0], second);
                    }
                    bolts.len()
                }
                "file.export_mesh" => text.matches(r#""name":"Bolzen"#).count(),
                _ => {
                    let solids = frato_kernel::from_step(&text).unwrap();
                    let names = solids.iter().filter_map(|(name, _)| name.as_deref());
                    names.filter(|name| name.starts_with("Bolzen")).count()
                }
            };
            assert_eq!(bolts, hardware, "{id} {more}");
        }
    }
}

/// A joist of 80 x 240 at a header, and a post of 100 x 100 with brackets on both sides on a sill, all turned by 23 degrees
/// around the origin. Gives the steel as it has to come out.
fn hung(session: &mut Session) -> Vec<Steel> {
    let header = beam(session, [0.0; 3], [3000.0, 0.0, 0.0], 100.0, 240.0);
    let joist = beam(
        session,
        [1000.0, 0.0, 0.0],
        [1000.0, -2000.0, 0.0],
        80.0,
        240.0,
    );
    let (left, right) = ([0.0, 3000.0, -100.0], [3000.0, 3000.0, -100.0]);
    let sill = beam(session, left, right, 100.0, 100.0);
    let post = beam(
        session,
        [1000.0, 3000.0, 0.0],
        [1000.0, 3000.0, 2000.0],
        100.0,
        100.0,
    );
    run(
        session,
        "joint.hanger",
        json!({"guest": joist, "host": header}),
    );
    let both = json!({"guest": post, "host": sill, "both": true});
    run(session, "joint.bracket", both);
    let angle = 23_f64.to_radians();
    let turn = json!({"elements": [header, joist, sill, post], "centre": [0, 0, 0], "axis": [0, 0, 1],
        "angle": angle});
    run(session, "modify.rotate", turn);
    session.wait_idle();
    assert!(session.joints().iter().all(|joint| joint.issue.is_none()));

    // Around a box after the turn: with its near and far corners in x and y.
    let (sin, cos) = angle.sin_cos();
    let around = |boxes: &[[f64; 6]]| {
        let corners = boxes.iter().flat_map(|[x, y, z, to_x, to_y, to_z]| {
            [(x, y, z), (to_x, y, z), (x, to_y, to_z), (to_x, to_y, to_z)]
        });
        let corners = corners.map(|(x, y, z)| DVec3::new(x * cos - y * sin, x * sin + y * cos, *z));
        Aabb::around(corners).unwrap()
    };
    // The joist is 1000 to 1080, so the cheeks stand outside of that and the flanges reach to 960 and 1120. The
    // volume: 84 x 80 x 2 + 2 x 80 x 2 x 180 + 2 x 38 x 2 x 180.
    let hanger = around(&[
        [998.0, -80.0, -2.0, 1082.0, 0.0, 0.0],
        [998.0, -80.0, 0.0, 1082.0, 0.0, 180.0],
        [960.0, -2.0, 0.0, 1120.0, 0.0, 180.0],
    ]);
    let mut all = vec![("Balkenschuh 80 x 180", 98_400.0, hanger)];
    // 65 wide in the middle of the sill, (90 + 90 - 2.5) x 2.5 x 65.
    for (foot, leg) in [
        ([910.0, 1000.0], [997.5, 1000.0]),
        ([1100.0, 1190.0], [1100.0, 1102.5]),
    ] {
        let bracket = around(&[
            [foot[0], 3017.5, 0.0, foot[1], 3082.5, 2.5],
            [leg[0], 3017.5, 0.0, leg[1], 3082.5, 90.0],
        ]);
        all.push(("Winkelverbinder 90 x 90 x 65 x 2,5", 28_843.75, bracket));
    }
    let steel = all.into_iter().map(|(name, volume, bounds)| Steel {
        name: name.to_owned(),
        volume,
        low: bounds.min,
        high: bounds.max,
    });
    steel.collect()
}

#[test]
fn hangers_and_brackets_reach_other_programs_in_their_places() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = real();
    let steel = hung(&mut session);
    let path = dir.path().join("hung.step");
    let outcome = run(&mut session, "file.export_step", json!({"path": path}));
    assert_eq!(outcome.value, json!({"parts": 4, "hardware": 3}));
    let text = std::fs::read_to_string(&path).unwrap();
    let mut read = Vec::new();
    for (name, solid) in frato_kernel::from_step(&text).unwrap() {
        solid.check().unwrap();
        let bounds = solid.bounds().unwrap();
        read.push(Steel {
            name: name.unwrap(),
            volume: solid.volume().unwrap(),
            low: bounds.min,
            high: bounds.max,
        });
    }
    for piece in &steel {
        piece.take_from(&mut read);
    }
    assert_eq!(read.len(), 4, "the timbers: {read:?}");

    let path = dir.path().join("hung.ifc");
    let outcome = run(&mut session, "file.export_ifc", json!({"path": path}));
    assert_eq!(
        outcome.value,
        json!({"parts": 4, "hardware": 3, "assemblies": 0})
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let file = Entities::read(&text);
    let products = file.all("IFCDISCRETEACCESSORY");
    let mut read: Vec<Steel> = products.iter().map(|p| file.measured(p)).collect();
    for piece in &steel {
        piece.take_from(&mut read);
    }
    assert_eq!(read.len(), 0, "{read:?}");
    let mut kinds: Vec<&str> = file
        .all("IFCDISCRETEACCESSORYTYPE")
        .iter()
        .map(|of_type| of_type[9].as_str())
        .collect();
    kinds.sort_unstable();
    assert_eq!(kinds, [".BRACKET.", ".SHOE."]);
}

/// A post of 60 x 60 stands beside the joist from x = 1090 on, in the flange that reaches to 1120. The two timbers of the
/// hanger itself touch the steel and are no finding.
#[test]
fn a_timber_in_the_steel_of_a_hanger_is_found() {
    let mut session = real();
    hung(&mut session);
    let check = |session: &mut Session| {
        let check = run(session, "model.check", json!({}));
        let mut findings = check.value["findings"].as_array().unwrap().clone();
        // The timbers have neither names nor materials.
        findings.retain(|finding| finding["kind"] == "joint");
        findings
    };
    assert_eq!(check(&mut session), Vec::<Value>::new());
    let turn = 23_f64.to_radians();
    let post = beam(
        &mut session,
        [1090.0, -60.0, -50.0],
        [1090.0, -60.0, 900.0],
        60.0,
        60.0,
    );
    let turn = json!({"elements": [post], "centre": [0, 0, 0], "axis": [0, 0, 1], "angle": turn});
    run(&mut session, "modify.rotate", turn);
    let found = check(&mut session);
    let text = found[0].to_string();
    assert!(
        found.len() == 1 && text.contains("Der Balkenschuh der Verbindung #1 steckt in"),
        "{found:?}"
    );
}

/// Without their bores the timbers are whole but for the slot of the plate and the notch for a round timber, which are
/// no bores.
#[test]
fn a_step_file_leaves_the_bores_out_when_asked() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("whole.step");
    let mut session = real();
    trestle(&mut session);
    let sill = json!({"name": "Sill", "start": [0, 3000, 0], "end": [1000, 3000, 0], "width": 100,
        "height": 100});
    let sill = made(&run(&mut session, "beam.create", sill), "element");
    // Its axis lies in the top of the sill.
    let log =
        json!({"name": "Log", "start": [500, 2800, 70], "end": [500, 3300, 70], "diameter": 60});
    let log = made(&run(&mut session, "beam.round", log), "element");
    let notch = json!({"hosts": [sill], "guests": [log], "clearance": 0});
    run(&mut session, "joint.notch", notch);
    let slot = json!({"kind": "bore", "start": [200, 3050, 100], "direction": [0, 0, -1],
        "diameter": 14, "slot_length": 40, "slot_along": [1, 0, 0]});
    run(&mut session, "fastener.create", slot);
    let given = json!({"path": path, "bores": false, "hardware": false});
    let outcome = run(&mut session, "file.export_step", given);
    // Four bolts through three timbers each, a screw through two, two pins in the first post and a slot in the sill.
    let line = "Not in the file, as you asked: bores (17).";
    assert!(
        outcome.details.iter().any(|said| said.en == line),
        "{outcome:?}"
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let mut read = frato_kernel::from_step(&text).unwrap();
    read.sort_by(|a, b| a.0.cmp(&b.0));
    let by_hand = [
        ("Log", round(60.0, 500.0)),
        ("P1", 100.0 * 100.0 * 3000.0 - 210.0 * 100.0 * 8.0),
        ("P2", 100.0 * 100.0 * 3000.0),
        ("Purlin", 80.0 * 100.0 * 600.0),
        ("Sill", 100.0 * 100.0 * 1000.0 - round(60.0, 100.0) / 2.0),
        ("T1", 60.0 * 200.0 * 5000.0),
        ("T2", 60.0 * 200.0 * 5000.0),
    ];
    assert_eq!(read.len(), by_hand.len());
    for ((name, solid), (expected, volume)) in read.iter().zip(by_hand) {
        assert_eq!(name.as_deref(), Some(expected));
        let found = solid.volume().unwrap();
        assert!((found - volume).abs() < 1.0, "{expected}: {found}");
    }
}

/// Each part as it is seen: its number, name and material, its volume and the box around it.
fn seen(session: &mut Session) -> Vec<(Option<u32>, [String; 2], f64, Aabb)> {
    session.wait_idle();
    let place = |item: &frato_session::SceneItem| {
        let corners = item.mesh.positions.iter();
        Aabb::around(corners.map(|p| item.frame.point_to_world(*p))).unwrap()
    };
    let scene = session.scene();
    let parts = session.elements().into_iter();
    parts
        .map(|own| {
            let item = scene.items.iter().find(|item| item.id == own.id).unwrap();
            let volume = volume(session, own.id);
            (
                own.part_number,
                [own.name, own.material],
                volume,
                place(item),
            )
        })
        .collect()
}

#[test]
fn a_btlx_file_brings_the_same_timbers_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("truss.btlx");
    let mut session = real();
    build_truss(&mut session);
    run(
        &mut session,
        "panel.outline",
        json!({"points": [[0, 900, 0], [2000, 900, 0], [2000, 900, 1500], [0, 900, 1500]],
            "holes": [[[500, 900, 500], [900, 900, 500], [900, 900, 900]]], "thickness": 22,
            "name": "Gable", "material": "OSB/3"}),
    );
    let round = json!({"start": [0, 3000, 0], "end": [0, 3000, 700], "diameter": 90});
    run(&mut session, "beam.round", round);
    run(&mut session, "list.number", json!({}));
    run(&mut session, "file.export_btlx", json!({"path": path}));

    let mut other = real();
    let at = DVec3::new(500.0, -2000.0, 0.0);
    let outcome = run(
        &mut other,
        "file.import_btlx",
        json!({"path": path, "at": at.to_array()}),
    );
    let counts = ["beams", "panels", "unread", "partly", "impossible", "loose"];
    let counts = counts.map(|key| outcome.value[key].as_u64().unwrap());
    assert_eq!(counts, [5, 1, 0, 0, 0, 0], "{outcome:?}");
    let (before, after) = (seen(&mut session), seen(&mut other));
    assert_eq!((before.len(), after.len()), (6, 6));
    for (number, words, volume, bounds) in &before {
        let is_it = |found: &&(Option<u32>, [String; 2], f64, Aabb)| {
            found.0 == *number
                && found.1 == *words
                && (found.2 / volume - 1.0).abs() < 1e-6
                && (found.3.min - bounds.min - at).length() < 1e-2
                && (found.3.max - bounds.max - at).length() < 1e-2
        };
        assert_eq!(
            after.iter().filter(is_it).count(),
            1,
            "{number:?} {words:?} {volume} {bounds:?} in {after:#?}"
        );
    }
    // The numbers of the drawing stay as they are.
    run(&mut other, "file.import_btlx", json!({"path": path}));
    let numbered = other.elements();
    let numbered = numbered.iter().filter(|own| own.part_number.is_some());
    assert_eq!(numbered.count(), 6);
    run(&mut other, "edit.undo", json!({}));
    run(&mut other, "edit.undo", json!({}));
    assert!(other.elements().is_empty(), "reading a file is one step");
}

/// What we wrote up to 0.6.0 beside slanting tenons is wrong in the file. Whoever opens one has to hear it.
#[test]
fn an_old_btlx_file_of_ours_is_not_for_the_saw() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.btlx");
    let text = r#"<BTLx Version="2.1.0"><FileHistory><InitialExportProgram ProgramName="FratoCAD" ProgramVersion="0.6.0"/>
        </FileHistory><Project Name="p"><Parts><Part Length="1000" Width="100" Height="100" Count="2"><Processings>
        <Lap ReferencePlaneID="1"><Orientation>start</Orientation><StartX>900</StartX><Inclination>135</Inclination>
        <Length>200</Length><Width>100</Width><Depth>20</Depth></Lap></Processings></Part></Parts></Project></BTLx>"#;
    std::fs::write(&path, text).unwrap();
    let outcome = run(&mut real(), "file.import_btlx", json!({"path": path}));
    let told = |words: &str| {
        let mut notes = outcome.notes.iter();
        notes.any(|note| note.de.contains(words) || note.en.contains(words))
    };
    assert!(
        told("Nicht nach dieser Datei sägen: 2 Hölzer"),
        "{outcome:?}"
    );
    assert!(told("Do not saw from this file: 2 timbers"), "{outcome:?}");
}

/// A bar without a place, with a cut, an unknown processing and a hole beside the wood.
#[test]
fn a_btlx_file_says_what_is_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("other.btlx");
    let text = r#"<BTLx Version="2.0.0"><Project Name="p" LengthUnit="in"><Parts><Part Length="1000" Width="100" Height="100" Count="2">
        <Processings><JackRafterCut ReferencePlaneID="1"><Orientation>start</Orientation><StartX>200</StartX></JackRafterCut>
        <FreeContour ReferencePlaneID="1"/><Drilling ReferencePlaneID="1"><StartX>5000</StartX><StartY>50</StartY>
        <DepthLimited>no</DepthLimited><Diameter>20</Diameter></Drilling></Processings></Part>
        <Part Length="1000" Width="100" Height="100" Count="-5"/>
        <Part Length="1e300" Width="100" Height="200"/></Parts></Project></BTLx>"#;
    std::fs::write(&path, text).unwrap();
    let mut session = real();
    let outcome = run(&mut session, "file.import_btlx", json!({"path": path}));
    let counts = ["beams", "unread", "loose", "unread_parts", "impossible"]
        .map(|key| outcome.value[key].as_u64().unwrap());
    assert_eq!(counts, [2, 4, 2, 1, 1], "{outcome:?}");
    assert_eq!(session.joints().len(), 2, "only the cuts");
    for (_, _, volume, _) in seen(&mut session) {
        assert!((volume - 8e6).abs() < 1.0, "{volume}");
    }
    let messages = outcome.notes.iter().chain(&outcome.details);
    let messages: String = messages.map(|message| message.de.as_str()).collect();
    for words in [
        "4 Bearbeitungen",
        "2 der Teile liegen nebeneinander",
        "FreeContour (2)",
        "nicht zu ihrem Holz passen",
        "wegen ungültiger Stückzahl nicht gelesen werden können: 1",
        "BTLx-Maße werden als Millimeter gelesen",
    ] {
        assert!(messages.contains(words), "{words}: {messages}");
    }

    let before = fingerprint(&session);
    for (text, reason) in [
        ("[GENERAL]\nVERSION: \"BTL V10.6\"\n", "no BTLx file"),
        (
            r#"<BTLx><Project><Parts><Part Length="1000" Width="100" Height="100" Count="0"/></Parts></Project></BTLx>"#,
            "there are no timbers",
        ),
        (
            r#"<BTLx><Project><Parts><Part Length="1e300" Width="100" Height="200"/></Parts></Project></BTLx>"#,
            "there are no timbers",
        ),
    ] {
        std::fs::write(&path, text).unwrap();
        let error = run_err(&mut session, "file.import_btlx", json!({"path": path}));
        assert!(error.to_string().contains(reason), "{error}");
        assert_eq!(fingerprint(&session), before);
    }
}

/// Two cuts that are possible each and leave nothing between them: the import itself says which part has no solid, and why.
#[test]
fn a_part_that_a_btlx_file_does_not_let_us_build_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nothing.btlx");
    let text = r#"<BTLx Version="2.1.0"><Project Name="p"><Parts><Part Length="1000" Width="100" Height="100" Designation="Whole"/>
        <Part Length="1000" Width="100" Height="100" Designation="Post"><Processings>
        <JackRafterCut ReferencePlaneID="1"><Orientation>end</Orientation><StartX>400</StartX></JackRafterCut>
        <JackRafterCut ReferencePlaneID="1"><Orientation>start</Orientation><StartX>600</StartX></JackRafterCut>
        </Processings></Part></Parts></Project></BTLx>"#;
    std::fs::write(&path, text).unwrap();
    let outcome = run(&mut real(), "file.import_btlx", json!({"path": path}));
    assert_eq!(outcome.value["not_built"], 1, "{outcome:?}");
    assert_eq!(outcome.value["unfinished"], 0, "{outcome:?}");
    let told = |words: &str| outcome.notes.iter().any(|note| note.de.contains(words));
    assert!(
        told("nicht bilden: #2 Post (die Schnitte lassen davon nichts übrig)."),
        "{outcome:?}"
    );
}

/// Who hands over one truss or one storey wants just that, with the bolts that hold it. By default all goes along, also what is
/// hidden, and a choice that nothing fits writes no file.
#[test]
fn a_file_holds_the_parts_that_are_wanted() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = real();
    let mut row = |y: f64| {
        let low = [0.0, 1000.0].map(|x| {
            beam(
                &mut session,
                [x, y, -60.0],
                [x + 500.0, y, -60.0],
                100.0,
                60.0,
            )
        });
        let top = beam(&mut session, [0.0, y, 0.0], [1500.0, y, 0.0], 100.0, 60.0);
        for x in [250, 1250] {
            let bolt = json!({"start": [x, y + 50.0, 60], "direction": [0, 0, -1]});
            run(&mut session, "fastener.create", bolt);
        }
        [low[0], low[1], top]
    };
    let (ground, upper) = (row(0.0), row(1000.0));
    for (name, elements) in [("EG", ground), ("OG", upper)] {
        run(
            &mut session,
            "storey.name",
            json!({"elements": elements, "name": name}),
        );
    }
    run(&mut session, "edit.show", json!({"elements": upper}));
    // One of the lower timbers: its bolt goes along, the other one of that row does not.
    run(
        &mut session,
        "edit.select",
        json!({"elements": [ground[0]], "mode": "replace"}),
    );
    for (wanted, parts, hardware) in [
        (json!({}), 6, 4),
        (json!({"parts": "visible"}), 3, 2),
        (json!({"parts": "selected"}), 1, 1),
        (json!({"storey": "OG"}), 3, 2),
        (
            json!({"storey": "EG", "parts": "selected", "hardware": false}),
            1,
            0,
        ),
        (json!({"storey": "OG", "parts": "visible"}), 0, 0),
    ] {
        for (id, file) in [
            ("file.export_step", "a.step"),
            ("file.export_ifc", "a.ifc"),
            ("file.export_mesh", "a.glb"),
        ] {
            let path = dir.path().join(file);
            let mut params = wanted.clone();
            params["path"] = json!(path);
            if parts == 0 {
                assert!(session.execute(id, &params).is_err(), "{id} {wanted}");
                assert!(!path.exists());
                continue;
            }
            let outcome = run(&mut session, id, params);
            let written = [&outcome.value["parts"], &outcome.value["hardware"]];
            assert_eq!(written, [parts, hardware], "{id} {wanted}");
            let bytes = std::fs::read(&path).unwrap();
            let text = String::from_utf8_lossy(&bytes);
            let found = match id {
                "file.export_step" => frato_kernel::from_step(&text).unwrap().len(),
                "file.export_ifc" => {
                    let kinds = ["=IFCBEAM(", "=IFCMECHANICALFASTENER("];
                    kinds.iter().map(|kind| text.matches(kind).count()).sum()
                }
                _ => text.matches("\"mesh\":").count(),
            };
            // In STEP a bolt is four bodies, with its nut and two washers.
            let pieces = if id == "file.export_step" { 4 } else { 1 };
            assert_eq!(found, parts + hardware * pieces, "{id} {wanted}");
            std::fs::remove_file(&path).unwrap();
        }
    }
}
