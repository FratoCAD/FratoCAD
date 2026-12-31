//! IFC files of other programs, written here by hand, read with the real kernel.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;
#[path = "ifc/own_files.rs"]
mod own_files;

use std::f64::consts::PI;
use std::sync::Arc;

use common::*;
use frato_command::{Cell, CommandHost, ElementKind, Outcome};
use frato_geom::DVec3;
use frato_session::{KernelGeometry, Session};
use serde_json::json;

fn real() -> Session {
    Session::new(Arc::new(KernelGeometry))
}

fn list(items: &[String]) -> String {
    format!("({})", items.join(","))
}

/// A file in millimetres that grows by one entity after the other. What a function makes is named by
/// its number, `#12`.
struct Ifc {
    text: String,
    next: usize,
}

impl Ifc {
    fn new() -> Self {
        let mut ifc = Self {
            text: String::new(),
            next: 1,
        };
        let unit = ifc.add("IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)");
        let units = ifc.add(&format!("IFCUNITASSIGNMENT(({unit}))"));
        ifc.add(&format!("IFCPROJECT('p',$,'P',$,$,$,$,$,{units})"));
        ifc
    }

    fn add(&mut self, entity: &str) -> String {
        let number = format!("#{}", self.next);
        self.next += 1;
        self.text += &format!("{number}={entity};\n");
        number
    }

    fn point(&mut self, at: &[f64]) -> String {
        let numbers: Vec<String> = at.iter().map(|x| format!("{x:?}")).collect();
        self.add(&format!("IFCCARTESIANPOINT({})", list(&numbers)))
    }

    /// A place with the axes of its parent.
    fn place(&mut self, at: [f64; 3]) -> String {
        self.axes(at, [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])
    }

    fn axes(&mut self, at: [f64; 3], z: [f64; 3], x: [f64; 3]) -> String {
        let at = self.point(&at);
        let [z, x] =
            [z, x].map(|[a, b, c]| self.add(&format!("IFCDIRECTION(({a:?},{b:?},{c:?}))")));
        self.add(&format!("IFCAXIS2PLACEMENT3D({at},{z},{x})"))
    }

    fn outline(&mut self, corners: &[[f64; 2]]) -> String {
        let mut points: Vec<String> = corners.iter().map(|corner| self.point(corner)).collect();
        points.push(points[0].clone());
        self.add(&format!("IFCPOLYLINE({})", list(&points)))
    }

    /// The profile drawn along Z of a place.
    fn drawn(&mut self, profile: &str, place: &str, depth: f64) -> String {
        let up = self.add("IFCDIRECTION((0.,0.,1.))");
        let solid = format!("IFCEXTRUDEDAREASOLID({profile},{place},{up},{depth:?})");
        self.add(&solid)
    }

    /// The same with another profile at its end.
    fn thinner(&mut self, body: &str, profile: &str) -> String {
        let is_it = |line: &&str| line.starts_with(&format!("{body}="));
        let line = self.text.lines().find(is_it).unwrap();
        let (_, body) = line.split_once('=').unwrap();
        let body = body.replace("SOLID(", "SOLIDTAPERED(");
        let body = body.replace(");", &format!(",{profile})"));
        self.add(&body)
    }

    /// From one corner to the other.
    fn block(&mut self, at: [f64; 3], size: [f64; 3]) -> String {
        let [x, y, z] = size;
        let profile = format!("IFCRECTANGLEPROFILEDEF(.AREA.,$,$,{x:?},{y:?})");
        let profile = self.add(&profile);
        let place = self.place([at[0] + x / 2.0, at[1] + y / 2.0, at[2]]);
        self.drawn(&profile, &place, z)
    }

    /// Along Z of the given axes.
    fn rod(&mut self, axes: &str, radius: f64, length: f64) -> String {
        let profile = self.add(&format!("IFCCIRCLEPROFILEDEF(.AREA.,$,$,{radius:?})"));
        self.drawn(&profile, axes, length)
    }

    fn boolean(&mut self, how: &str, first: &str, second: &str) -> String {
        self.add(&format!("IFCBOOLEANRESULT(.{how}.,{first},{second})"))
    }

    /// An element or an opening in a placement, with solids for a body.
    fn part(&mut self, class: &str, placement: &str, solids: &[String]) -> String {
        let solids = list(solids);
        let shape = self.add(&format!("IFCSHAPEREPRESENTATION($,'Body','CSG',{solids})"));
        let shape = self.add(&format!("IFCPRODUCTDEFINITIONSHAPE($,$,({shape}))"));
        self.add(&format!(
            "{class}('g',$,'{class}',$,$,{placement},{shape},$,$)"
        ))
    }

    fn placed(&mut self, parent: &str, axes: &str) -> String {
        self.add(&format!("IFCLOCALPLACEMENT({parent},{axes})"))
    }

    fn opening(&mut self, element: &str, placement: &str, solid: String) {
        let opening = self.part("IFCOPENINGELEMENT", placement, &[solid]);
        self.add(&format!(
            "IFCRELVOIDSELEMENT('r',$,$,$,{element},{opening})"
        ));
    }

    /// Writes down how much wood an element is.
    fn state(&mut self, element: &str, mm3: f64) {
        let unit = self.add("IFCSIUNIT(*,.VOLUMEUNIT.,.MILLI.,.CUBIC_METRE.)");
        let volume = self.add(&format!(
            "IFCQUANTITYVOLUME('NetVolume',$,{unit},{mm3:?},$)"
        ));
        let all = self.add(&format!("IFCELEMENTQUANTITY('q',$,$,$,$,({volume}))"));
        self.add(&format!(
            "IFCRELDEFINESBYPROPERTIES('r',$,$,$,({element}),{all})"
        ));
    }

    fn file(&self) -> String {
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n{}ENDSEC;\nEND-ISO-10303-21;\n",
            self.text
        )
    }

    fn read(&self) -> (Session, Outcome) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.ifc");
        let text = self.file();
        std::fs::write(&path, text).unwrap();
        let mut session = real();
        let outcome = run(&mut session, "file.import_ifc", json!({"path": path}));
        put_in_lists(&mut session);
        (session, outcome)
    }
}

/// Walls and slabs of others are in no list until someone wants them there.
fn put_in_lists(session: &mut Session) {
    let all: Vec<u64> = session.elements().iter().map(|view| view.id).collect();
    let listed = json!({"elements": all, "auxiliary": false});
    run(session, "edit.attributes", listed);
    session.wait_idle();
}

/// The exact volume in mm3 of each part of the list, the largest first.
fn volumes(session: &Session) -> Vec<f64> {
    let table = session.list("production", None).unwrap();
    let place = |key: &str| table.columns.iter().position(|c| c.key == key).unwrap();
    let (count, volume) = (place("count"), place("volume_each"));
    let mut all = Vec::new();
    for row in &table.rows {
        match (&row.cells[count], &row.cells[volume]) {
            (Cell::Integer(count), Cell::Number { value, .. }) => {
                all.extend((0..*count).map(|_| value * 1e9));
            }
            other => panic!("{other:?}"),
        }
    }
    all.sort_by(|a, b| b.total_cmp(a));
    all
}

/// What is said of a part that is as large as the file states.
const SAME: &str = "Der Rauminhalt von 1 Teil stimmt";

fn told(outcome: &Outcome, words: &str) -> bool {
    outcome.details.iter().any(|note| note.de.contains(words))
}

/// One body each: what it becomes, how large it is, its volume, and how many joints hold its cuts.
#[test]
fn openings_and_booleans_come_in_with_their_exact_shape() {
    type Build = fn(&mut Ifc) -> String;
    type Case = (&'static str, Build, ElementKind, [f64; 3], f64, usize);
    let world = |ifc: &mut Ifc| {
        let place = ifc.place([0.0; 3]);
        ifc.placed("$", &place)
    };
    // A wall of 5000 x 300 x 2500, far from the origin and turned, with a window of 1000 x 1200 and a
    // door of 900 x 2100 that starts at its foot. Both are meant to be as deep as the wall. The door is
    // placed in the world, and its numbers are rounded; the window ends 0.005 before the wall does.
    let wall: Build = |ifc| {
        let far = ifc.axes([3e8, 5e8, 1e4], [0.0, 0.0, 1.0], [0.6, 0.8, 0.0]);
        let place = ifc.placed("$", &far);
        let body = ifc.block([0.0, 0.0, 0.0], [5000.0, 300.0, 2500.0]);
        let wall = ifc.part("IFCWALLSTANDARDCASE", &place, &[body]);
        let sill = ifc.place([500.0, 0.0, 900.0]);
        let inside = ifc.placed(&place, &sill);
        let window = ifc.block([0.0, 0.0, 0.0], [1000.0, 299.995, 1200.0]);
        ifc.opening(&wall, &inside, window);
        // 3000 along the wall: 1800 in X and 2400 in Y.
        let there = [3e8 + 1800.0000002, 5e8 + 2399.9999997, 1e4];
        let there = ifc.axes(there, [0.0, 0.0, 1.0], [0.6, 0.8, 0.0]);
        let outside = ifc.placed("$", &there);
        let door = ifc.block([0.0, 0.0, 0.0], [900.0, 300.0, 2100.0]);
        ifc.opening(&wall, &outside, door);
        wall
    };
    let cases: [Case; 17] = [
        (
            "window and door",
            wall,
            ElementKind::Panel,
            [5000.0, 2500.0, 300.0],
            300.0 * (5000.0 * 2500.0 - 1000.0 * 1200.0 - 900.0 * 2100.0),
            0,
        ),
        (
            "a niche 120 deep",
            |ifc| {
                let place = ifc.place([0.0; 3]);
                let place = ifc.placed("$", &place);
                let body = ifc.block([0.0; 3], [5000.0, 300.0, 2500.0]);
                let wall = ifc.part("IFCWALL", &place, &[body]);
                let niche = ifc.block([500.0, 0.0, 0.0], [500.0, 120.0, 1000.0]);
                ifc.opening(&wall, &place, niche);
                wall
            },
            ElementKind::Body,
            [5000.0, 2500.0, 300.0],
            5000.0 * 300.0 * 2500.0 - 500.0 * 120.0 * 1000.0,
            0,
        ),
        (
            "a beam with sixty notches, each cut from the one before",
            |ifc| {
                let mut body = ifc.block([0.0; 3], [120.0, 240.0, 4000.0]);
                for notch in 0..60 {
                    let along = 30.0 + 60.0 * f64::from(notch);
                    let notch = ifc.block([0.0, 230.0, along], [120.0, 10.0, 20.0]);
                    body = ifc.boolean("DIFFERENCE", &body, &notch);
                }
                body
            },
            ElementKind::Body,
            [4000.0, 120.0, 240.0],
            120.0 * 240.0 * 4000.0 - 60.0 * 120.0 * 10.0 * 20.0,
            0,
        ),
        (
            "round holes: through the 240, 80 deep from its far side, and one that misses",
            |ifc| {
                let body = ifc.block([0.0; 3], [120.0, 240.0, 4000.0]);
                let through = ifc.axes([60.0, -5.0, 500.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]);
                let through = ifc.rod(&through, 10.0, 250.0);
                let blind = ifc.axes([60.0, 160.0, 900.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]);
                let blind = ifc.rod(&blind, 8.0, 80.0);
                let missing = ifc.place([500.0, 0.0, 0.0]);
                let missing = ifc.rod(&missing, 8.0, 80.0);
                let body = ifc.boolean("DIFFERENCE", &body, &through);
                let body = ifc.boolean("DIFFERENCE", &body, &blind);
                ifc.boolean("DIFFERENCE", &body, &missing)
            },
            ElementKind::Beam,
            [4000.0, 120.0, 240.0],
            120.0 * 240.0 * 4000.0 - PI * 100.0 * 240.0 - PI * 64.0 * 80.0,
            2,
        ),
        (
            "two blocks that overlap make an L, which is a timber with a step",
            |ifc| {
                let long = ifc.block([0.0; 3], [600.0, 100.0, 50.0]);
                let wide = ifc.block([0.0; 3], [200.0, 200.0, 50.0]);
                ifc.boolean("UNION", &long, &wide)
            },
            ElementKind::Beam,
            [600.0, 200.0, 50.0],
            (600.0 * 100.0 + 200.0 * 100.0) * 50.0,
            1,
        ),
        (
            "what a flat and an upright timber share, cut at a slant",
            |ifc| {
                let flat = ifc.block([0.0; 3], [1000.0, 100.0, 80.0]);
                let upright = ifc.block([300.0, -50.0, -200.0], [400.0, 200.0, 1000.0]);
                let both = ifc.boolean("INTERSECTION", &flat, &upright);
                // X + Z < 380 goes, from an end of 400 x 100 x 80.
                let at = ifc.axes([300.0, 0.0, 80.0], [1.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
                let plane = ifc.add(&format!("IFCPLANE({at})"));
                let half = ifc.add(&format!("IFCHALFSPACESOLID({plane},.T.)"));
                ifc.boolean("DIFFERENCE", &both, &half)
            },
            ElementKind::Beam,
            [400.0, 100.0, 80.0],
            400.0 * 100.0 * 80.0 - 80.0 * 80.0 / 2.0 * 100.0,
            1,
        ),
        (
            "a half space within an outline takes the upper 500 of the first 2000",
            |ifc| {
                let body = ifc.block([0.0; 3], [5000.0, 300.0, 2500.0]);
                let at = ifc.place([0.0, 0.0, 2000.0]);
                let plane = ifc.add(&format!("IFCPLANE({at})"));
                let outline = [[0.0, 0.0], [2000.0, 0.0], [2000.0, 300.0], [0.0, 300.0]];
                let outline = ifc.outline(&outline);
                let within = ifc.place([0.0; 3]);
                let half = format!("{plane},.F.,{within},{outline}");
                let half = ifc.add(&format!("IFCPOLYGONALBOUNDEDHALFSPACE({half})"));
                let body = ifc.boolean("DIFFERENCE", &body, &half);
                let place = ifc.placed("$", &within);
                ifc.part("IFCWALL", &place, &[body])
            },
            ElementKind::Panel,
            [5000.0, 2500.0, 300.0],
            300.0 * (5000.0 * 2500.0 - 2000.0 * 500.0),
            0,
        ),
        (
            "a half space whose outline goes round the whole wall is a cut",
            |ifc| {
                let body = ifc.block([0.0; 3], [5000.0, 300.0, 2500.0]);
                // Above Z = 1500 + X, up to X = 1000.
                let at = ifc.axes([0.0, 0.0, 1500.0], [-1.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
                let plane = ifc.add(&format!("IFCPLANE({at})"));
                let outline = [[-9.0, -9.0], [6000.0, -9.0], [6000.0, 400.0], [-9.0, 400.0]];
                let outline = ifc.outline(&outline);
                let within = ifc.place([0.0; 3]);
                let half = format!("{plane},.F.,{within},{outline}");
                let half = ifc.add(&format!("IFCPOLYGONALBOUNDEDHALFSPACE({half})"));
                let body = ifc.boolean("DIFFERENCE", &body, &half);
                let place = ifc.placed("$", &within);
                ifc.part("IFCWALL", &place, &[body])
            },
            ElementKind::Panel,
            [5000.0, 2500.0, 300.0],
            300.0 * (5000.0 * 2500.0 - 1000.0 * 1000.0 / 2.0),
            1,
        ),
        (
            "three layers that lie on each other are one wall",
            |ifc| {
                let layers = [(0.0, 20.0), (20.0, 160.0), (180.0, 20.0)];
                let layers =
                    layers.map(|(at, deep)| ifc.block([0.0, at, 0.0], [3000.0, deep, 2500.0]));
                let place = ifc.place([0.0; 3]);
                let place = ifc.placed("$", &place);
                ifc.part("IFCWALL", &place, &layers)
            },
            ElementKind::Panel,
            [3000.0, 2500.0, 200.0],
            3000.0 * 200.0 * 2500.0,
            0,
        ),
        (
            // Half of the post goes over 1000. A prism of 72 strips has a section of 36 sin 5 degrees r2.
            "a round post with a flat side, in strips",
            |ifc| {
                let axis = ifc.place([0.0; 3]);
                let post = ifc.rod(&axis, 100.0, 3000.0);
                let half = ifc.block([0.0, -200.0, 500.0], [200.0, 400.0, 1000.0]);
                ifc.boolean("DIFFERENCE", &post, &half)
            },
            ElementKind::Body,
            [3000.0, 200.0, 200.0],
            36.0 * 5.0_f64.to_radians().sin() * 1e4 * (3000.0 - 500.0),
            0,
        ),
        (
            "a round hollow, in strips, for no drill gets there",
            |ifc| {
                let body = ifc.block([0.0; 3], [120.0, 240.0, 4000.0]);
                let hollow = ifc.place([60.0, 120.0, 500.0]);
                let hollow = ifc.rod(&hollow, 20.0, 1000.0);
                ifc.boolean("DIFFERENCE", &body, &hollow)
            },
            ElementKind::Body,
            [4000.0, 120.0, 240.0],
            120.0 * 240.0 * 4000.0 - 36.0 * 5.0_f64.to_radians().sin() * 400.0 * 1000.0,
            0,
        ),
        (
            "an angle profile, drawn downwards",
            |ifc| {
                let outline = [
                    [0.0, 0.0],
                    [80.0, 0.0],
                    [80.0, 8.0],
                    [8.0, 8.0],
                    [8.0, 60.0],
                    [0.0, 60.0],
                ];
                let outline = ifc.outline(&outline);
                let profile = format!("IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,{outline})");
                let profile = ifc.add(&profile);
                let place = ifc.place([0.0; 3]);
                let down = ifc.add("IFCDIRECTION((0.,0.,-1.))");
                let solid = format!("IFCEXTRUDEDAREASOLID({profile},{place},{down},1200.)");
                ifc.add(&solid)
            },
            ElementKind::Body,
            [1200.0, 80.0, 60.0],
            (80.0 * 8.0 + 8.0 * 52.0) * 1200.0,
            0,
        ),
        (
            "a steel tube is a round timber with a bore along it",
            |ifc| {
                let profile = ifc.add("IFCCIRCLEHOLLOWPROFILEDEF(.AREA.,$,$,30.,5.)");
                let place = ifc.place([0.0; 3]);
                ifc.drawn(&profile, &place, 3000.0)
            },
            ElementKind::RoundBeam,
            [3000.0, 60.0, 60.0],
            PI * (900.0 - 625.0) * 3000.0,
            1,
        ),
        (
            "a steel channel with a window of 100 x 50 in its web",
            |ifc| {
                let measures = "200.,75.,8.5,11.5,$,$,$";
                let profile = ifc.add(&format!("IFCUSHAPEPROFILEDEF(.AREA.,$,$,{measures})"));
                let place = ifc.place([0.0; 3]);
                let body = ifc.drawn(&profile, &place, 1000.0);
                let window = ifc.block([-50.0, -25.0, 400.0], [40.0, 50.0, 100.0]);
                ifc.boolean("DIFFERENCE", &body, &window)
            },
            ElementKind::Body,
            [1000.0, 75.0, 200.0],
            (200.0 * 8.5 + 2.0 * 66.5 * 11.5) * 1000.0 - 100.0 * 50.0 * 8.5,
            0,
        ),
        (
            // From 200 x 100 to 120 x 60: the sum over the height of (200 - 80 t)(100 - 40 t).
            "a column that gets thinner",
            |ifc| {
                let [low, high] = ["200.,100.", "120.,60."]
                    .map(|size| ifc.add(&format!("IFCRECTANGLEPROFILEDEF(.AREA.,$,$,{size})")));
                let place = ifc.place([0.0; 3]);
                let body = ifc.drawn(&low, &place, 1000.0);
                ifc.thinner(&body, &high)
            },
            ElementKind::Body,
            [1000.0, 200.0, 100.0],
            (20_000.0 - 16_000.0 / 2.0 + 3_200.0 / 3.0) * 1000.0,
            0,
        ),
        (
            // Polygons of 72 corners, measured from strip to strip.
            "a pole that gets thinner, in strips",
            |ifc| {
                let [low, high] = [100.0, 60.0].map(|radius: f64| {
                    ifc.add(&format!("IFCCIRCLEPROFILEDEF(.AREA.,$,$,{radius:?})"))
                });
                let place = ifc.place([0.0; 3]);
                let body = ifc.drawn(&low, &place, 3000.0);
                ifc.thinner(&body, &high)
            },
            ElementKind::Body,
            [3000.0, 200.0 * (PI / 72.0).cos(), 200.0 * (PI / 72.0).cos()],
            36.0 * (PI / 36.0).sin() * 1000.0 * (1e4 + 6e3 + 3.6e3),
            0,
        ),
        (
            "two angles back to back are one body",
            |ifc| {
                let at = ifc.point(&[20.0, 0.0]);
                let at = ifc.add(&format!("IFCAXIS2PLACEMENT2D({at},$)"));
                let measures = "60.,40.,6.,$,$,$";
                let one = format!("IFCLSHAPEPROFILEDEF(.AREA.,$,{at},{measures})");
                let one = ifc.add(&one);
                let other = ifc.add(&format!("IFCMIRROREDPROFILEDEF(.AREA.,$,{one},*,$)"));
                let both = format!("IFCCOMPOSITEPROFILEDEF(.AREA.,$,({one},{other}),$)");
                let both = ifc.add(&both);
                let place = ifc.place([0.0; 3]);
                ifc.drawn(&both, &place, 1000.0)
            },
            ElementKind::Body,
            [1000.0, 80.0, 60.0],
            2.0 * (60.0 * 6.0 + 34.0 * 6.0) * 1000.0,
            0,
        ),
    ];
    for (name, build, kind, size, volume, joints) in cases {
        let mut ifc = Ifc::new();
        let made = build(&mut ifc);
        // A bare solid is the body of a beam. How large it is stands beside it.
        let is_bare = !ifc.text.contains("('g',$");
        if is_bare {
            let place = world(&mut ifc);
            let beam = ifc.part("IFCBEAM", &place, &[made]);
            ifc.state(&beam, volume);
        }
        let (session, outcome) = ifc.read();
        let [element] = session.elements().try_into().unwrap();
        assert_eq!(element.kind, kind, "{name}: {:?}", outcome.notes);
        for (found, wanted) in [element.length, element.width, element.height]
            .iter()
            .zip(size)
        {
            assert!((found - wanted).abs() < 1e-3, "{name}: {element:?}");
        }
        let found = volumes(&session)[0];
        assert!(
            (found / volume - 1.0).abs() < 1e-6,
            "{name}: {found} {volume}"
        );
        assert_eq!(session.joints().len(), joints, "{name}");
        assert_eq!(session.evaluation_notes(), vec![], "{name}");
        let strips = outcome
            .details
            .iter()
            .any(|note| note.de.contains("Streifen"));
        assert_eq!(strips, name.contains("in strips"), "{name}");
        let lacking = outcome
            .details
            .iter()
            .any(|note| note.de.contains("nachsehen"));
        assert!(!lacking, "{name}: {:?}", outcome.notes);
        assert_eq!(told(&outcome, SAME), is_bare, "{name}");
    }
}

/// Arcs are not worked out from strips: the volumes are those of the formulas, and the note about flat
/// strips stays away.
#[test]
fn round_faces_come_in_as_they_are_meant() {
    type Build = fn(&mut Ifc) -> String;
    /// A bar whose middle line is made of these pieces of curves.
    fn rod(ifc: &mut Ifc, pieces: &[String], radii: &str) -> String {
        let segments = pieces.iter().map(|piece| {
            ifc.add(&format!(
                "IFCCOMPOSITECURVESEGMENT(.CONTINUOUS.,.T.,{piece})"
            ))
        });
        let segments: Vec<String> = segments.collect();
        let line = ifc.add(&format!("IFCCOMPOSITECURVE({},.F.)", list(&segments)));
        ifc.add(&format!("IFCSWEPTDISKSOLID({line},{radii},$,$)"))
    }
    fn line(ifc: &mut Ifc, points: &[[f64; 3]]) -> String {
        let points: Vec<String> = points.iter().map(|p| ifc.point(p)).collect();
        ifc.add(&format!("IFCPOLYLINE({})", list(&points)))
    }
    /// A profile turned round the Y axis.
    fn turned(ifc: &mut Ifc, profile: &str, angle: f64) -> String {
        let place = ifc.place([0.0; 3]);
        let origin = ifc.point(&[0.0; 3]);
        let up = ifc.add("IFCDIRECTION((0.,1.,0.))");
        let axis = ifc.add(&format!("IFCAXIS1PLACEMENT({origin},{up})"));
        ifc.add(&format!(
            "IFCREVOLVEDAREASOLID({profile},{place},{axis},{angle:?})"
        ))
    }
    let corner = 4.0 - PI;
    let cases: [(&str, Build, [f64; 3], f64); 8] = [
        (
            "a steel beam, 5383 mm2 in the tables",
            |ifc| {
                let profile = "IFCISHAPEPROFILEDEF(.AREA.,$,$,200.,190.,6.5,10.,18.,$,$)";
                let profile = ifc.add(profile);
                let place = ifc.place([0.0; 3]);
                ifc.drawn(&profile, &place, 1000.0)
            },
            [1000.0, 200.0, 190.0],
            (2.0 * 2000.0 + 170.0 * 6.5 + corner * 324.0) * 1000.0,
        ),
        (
            "a rounded hollow section",
            |ifc| {
                let profile = "IFCRECTANGLEHOLLOWPROFILEDEF(.AREA.,$,$,100.,60.,4.,4.,8.)";
                let profile = ifc.add(profile);
                let place = ifc.place([0.0; 3]);
                ifc.drawn(&profile, &place, 1000.0)
            },
            [1000.0, 100.0, 60.0],
            ((6000.0 - corner * 64.0) - (92.0 * 52.0 - corner * 16.0)) * 1000.0,
        ),
        (
            // Mirrored as a whole: its upright leg is on the right then.
            "a mirrored angle",
            |ifc| {
                let profile = "IFCLSHAPEPROFILEDEF(.AREA.,$,$,100.,60.,8.,8.,4.,$)";
                let profile = ifc.add(profile);
                let place = ifc.place([0.0; 3]);
                let body = ifc.drawn(&profile, &place, 1000.0);
                let shape = format!("IFCSHAPEREPRESENTATION($,'Body','SweptSolid',({body}))");
                let shape = ifc.add(&shape);
                let map = ifc.add(&format!("IFCREPRESENTATIONMAP({place},{shape})"));
                let [x, y] = ["-1.,0.,0.", "0.,1.,0."].map(|d| format!("IFCDIRECTION(({d}))"));
                let (x, y) = (ifc.add(&x), ifc.add(&y));
                let z = ifc.add("IFCDIRECTION((0.,0.,1.))");
                let to = ifc.point(&[0.0; 3]);
                let to = format!("IFCCARTESIANTRANSFORMATIONOPERATOR3D({x},{y},{to},$,{z})");
                let to = ifc.add(&to);
                ifc.add(&format!("IFCMAPPEDITEM({map},{to})"))
            },
            [1000.0, 100.0, 60.0],
            (100.0 * 8.0 + 52.0 * 8.0 + corner / 4.0 * (64.0 - 2.0 * 16.0)) * 1000.0,
        ),
        (
            // 1000 along X, a quarter of a circle of radius 100, 500 along Y.
            "a handrail, a tube with a bend",
            |ifc| {
                let first = line(ifc, &[[0.0; 3], [1000.0, 0.0, 0.0]]);
                let centre = ifc.place([1000.0, 100.0, 0.0]);
                let circle = ifc.add(&format!("IFCCIRCLE({centre},100.)"));
                let [a, b] = [[1000.0, 0.0, 0.0], [1100.0, 100.0, 0.0]].map(|p| ifc.point(&p));
                let bend = format!("IFCTRIMMEDCURVE({circle},({a}),({b}),.T.,.CARTESIAN.)");
                let bend = ifc.add(&bend);
                let last = line(ifc, &[[1100.0, 100.0, 0.0], [1100.0, 600.0, 0.0]]);
                rod(ifc, &[first, bend, last], "21.,18.")
            },
            [1121.0, 621.0, 42.0],
            PI * (441.0 - 324.0) * (1000.0 + 50.0 * PI + 500.0),
        ),
        (
            // Where two straight pieces meet in a mitre, one gets on its outside what it lacks inside.
            "a rod with a sharp corner",
            |ifc| {
                let points = [[0.0; 3], [1000.0, 0.0, 0.0], [1000.0, 500.0, 0.0]];
                let line = line(ifc, &points);
                rod(ifc, &[line], "20.,$")
            },
            [1020.0, 520.0, 40.0],
            PI * 400.0 * 1500.0,
        ),
        (
            // Guldin: the area times the way of its middle, a sixth of a turn at 3000.
            // It lies along its chord, which is as long as the outer radius.
            "a bent timber, 120 x 200",
            |ifc| {
                let at = ifc.point(&[3000.0, 0.0]);
                let at = ifc.add(&format!("IFCAXIS2PLACEMENT2D({at},$)"));
                let profile = format!("IFCRECTANGLEPROFILEDEF(.AREA.,$,{at},200.,120.)");
                let profile = ifc.add(&profile);
                turned(ifc, &profile, PI / 3.0)
            },
            [3100.0, 3100.0 - 2900.0 * 0.75_f64.sqrt(), 120.0],
            200.0 * 120.0 * 3000.0 * PI / 3.0,
        ),
        (
            // From 40 to 60 it is 10 high, and above that 20 more up to a slope from 60 to 50. Half of
            // r2 - 40 2, summed up over the height: 1000 x 10 and (2000 x 20 - 30 x 400 + 8000 / 12) / 2.
            "a ring with a slope",
            |ifc| {
                let corners = [
                    [40.0, 0.0],
                    [60.0, 0.0],
                    [60.0, 10.0],
                    [50.0, 30.0],
                    [40.0, 30.0],
                ];
                let outline = ifc.outline(&corners);
                let profile = format!("IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,{outline})");
                let profile = ifc.add(&profile);
                turned(ifc, &profile, 2.0 * PI)
            },
            [120.0, 120.0, 30.0],
            2.0 * PI * (10_000.0 + (40_000.0 - 12_000.0 + 8_000.0 / 12.0) / 2.0),
        ),
        (
            "a round ring",
            |ifc| {
                let at = ifc.point(&[100.0, 0.0]);
                let at = ifc.add(&format!("IFCAXIS2PLACEMENT2D({at},$)"));
                let profile = ifc.add(&format!("IFCCIRCLEPROFILEDEF(.AREA.,$,{at},10.)"));
                turned(ifc, &profile, 2.0 * PI)
            },
            [220.0, 220.0, 20.0],
            2.0 * PI * 100.0 * PI * 100.0,
        ),
    ];
    for (name, build, size, volume) in cases {
        let mut ifc = Ifc::new();
        let made = build(&mut ifc);
        let place = ifc.place([0.0; 3]);
        let place = ifc.placed("$", &place);
        let bar = ifc.part("IFCBEAM", &place, &[made]);
        ifc.state(&bar, volume);
        let (mut session, outcome) = ifc.read();
        assert_eq!(session.evaluation_notes(), vec![], "{name}");
        let [element] = session.elements().try_into().unwrap();
        let mut found = [element.length, element.width, element.height];
        found.sort_by(|a, b| b.total_cmp(a));
        let near = found.iter().zip(size).all(|(a, b)| (a - b).abs() < 1e-3);
        assert!(near, "{name}: {found:?}");
        let found = volumes(&session)[0];
        assert!(
            (found / volume - 1.0).abs() < 1e-6,
            "{name}: {found} {volume}"
        );
        assert!(!told(&outcome, "Streifen"), "{name}");
        assert!(told(&outcome, SAME), "{name}: {:?}", outcome.details);
        if name.contains("mirrored") {
            assert!(
                !has_corner(&mut session, -30.0, 50.0, 0.0)
                    && has_corner(&mut session, 30.0, 50.0, 0.0)
            );
        }
    }
}

/// How an outline goes from one corner to the next.
enum Side {
    Line,
    /// Centre, radius and whether it runs against the clock.
    Arc([f64; 2], f64, bool),
    /// A parabola with its tangents through this point.
    Bow([f64; 2]),
}

/// Bodies as CAD programs write them, from corners, edges on curves and faces on surfaces.
impl Ifc {
    fn vertex(&mut self, at: [f64; 3]) -> String {
        let at = self.point(&at);
        self.add(&format!("IFCVERTEXPOINT({at})"))
    }

    /// From one corner to another along a curve, or against its own direction.
    fn edge(&mut self, [from, to]: [&str; 2], curve: &str, same: bool) -> String {
        let same = if same { "T" } else { "F" };
        self.add(&format!("IFCEDGECURVE({from},{to},{curve},.{same}.)"))
    }

    /// An outline of edges, each forwards or backwards; with `same` false all of it is meant backwards.
    fn ring(&mut self, uses: &[(&str, bool)], same: bool) -> String {
        let letter = |is: bool| if is { "T" } else { "F" };
        let uses = uses.iter().map(|(edge, forward)| {
            let forward = letter(*forward);
            self.add(&format!("IFCORIENTEDEDGE(*,*,{edge},.{forward}.)"))
        });
        let uses: Vec<String> = uses.collect();
        let ring = self.add(&format!("IFCEDGELOOP({})", list(&uses)));
        self.add(&format!("IFCFACEOUTERBOUND({ring},.{}.)", letter(same)))
    }

    fn face(&mut self, rings: &[String], surface: &str, same: bool) -> String {
        let same = if same { "T" } else { "F" };
        self.add(&format!(
            "IFCADVANCEDFACE({},{surface},.{same}.)",
            list(rings)
        ))
    }

    fn shell(&mut self, faces: &[String]) -> String {
        self.add(&format!("IFCCLOSEDSHELL({})", list(faces)))
    }

    /// The outside, with hollows.
    fn brep(&mut self, shell: &str, hollows: &[String]) -> String {
        self.add(&if hollows.is_empty() {
            format!("IFCADVANCEDBREP({shell})")
        } else {
            format!("IFCADVANCEDBREPWITHVOIDS({shell},{})", list(hollows))
        })
    }

    fn line(&mut self, from: [f64; 3], way: [f64; 3]) -> String {
        let from = self.point(&from);
        let way = self.add(&format!("IFCDIRECTION({way:?})").replace(['[', ']'], ""));
        let way = self.add(&format!("IFCVECTOR({way},1.)"));
        self.add(&format!("IFCLINE({from},{way})"))
    }

    fn flat(&mut self, height: f64) -> String {
        let place = self.place([0.0, 0.0, height]);
        self.add(&format!("IFCPLANE({place})"))
    }

    /// A curve in the XY plane of its place that goes along a side from one corner to the other.
    fn side(&mut self, side: &Side, at: &str, ends: [[f64; 2]; 2]) -> String {
        match side {
            Side::Line => {
                let ends = ends.map(|p| self.point(&p));
                self.add(&format!("IFCPOLYLINE({})", list(&ends)))
            }
            Side::Arc(_, radius, forward) => {
                let circle = self.add(&format!("IFCCIRCLE({at},{radius:?})"));
                let [a, b] = ends.map(|p| self.point(&p));
                let sense = if *forward { "T" } else { "F" };
                self.add(&format!(
                    "IFCTRIMMEDCURVE({circle},({a}),({b}),.{sense}.,.CARTESIAN.)"
                ))
            }
            Side::Bow(by) => {
                let [a, b] = ends;
                let points = [a, *by, b].map(|p| self.point(&p));
                self.bow(&points)
            }
        }
    }

    fn bow(&mut self, points: &[String]) -> String {
        self.add(&format!(
            "IFCBSPLINECURVEWITHKNOTS(2,{},.UNSPECIFIED.,.F.,.F.,(3,3),(0.,1.),.UNSPECIFIED.)",
            list(points)
        ))
    }

    /// The faces of an outline, which runs against the clock, drawn upwards, with round holes from the top: centre,
    /// radius and how deep, or through all of it. Everything that a file may turn round is turned
    /// round somewhere.
    fn upright(
        &mut self,
        outline: &[([f64; 2], Side)],
        height: f64,
        holes: &[([f64; 2], f64, Option<f64>)],
    ) -> String {
        let count = outline.len();
        let mut levels = Vec::new();
        for z in [0.0, height] {
            let corners: Vec<String> = outline
                .iter()
                .map(|([x, y], _)| self.vertex([*x, *y, z]))
                .collect();
            let mut edges = Vec::new();
            for (at, (from, side)) in outline.iter().enumerate() {
                let to = outline[(at + 1) % count].0;
                let ends = [corners[at].as_str(), corners[(at + 1) % count].as_str()];
                let raised = |p: &[f64; 2]| [p[0], p[1], z];
                edges.push(match side {
                    Side::Line => {
                        let way = [to[0] - from[0], to[1] - from[1], 0.0];
                        let line = self.line(raised(from), way);
                        self.edge(ends, &line, true)
                    }
                    Side::Arc(centre, radius, forward) => {
                        let place = self.place(raised(centre));
                        let circle = self.add(&format!("IFCCIRCLE({place},{radius:?})"));
                        self.edge(ends, &circle, *forward)
                    }
                    Side::Bow(by) => {
                        let points = [from, by, &to].map(|p| self.point(&raised(p)));
                        let bow = self.bow(&points);
                        self.edge(ends, &bow, true)
                    }
                });
            }
            levels.push((corners, edges));
        }
        let [(low, below), (high, above)] = levels.try_into().unwrap();
        let mut posts = Vec::new();
        for (at, ([x, y], _)) in outline.iter().enumerate() {
            // Every second one is written from the top to the bottom.
            let line = self.line([*x, *y, 0.0], [0.0, 0.0, 1.0]);
            posts.push(if at % 2 == 0 {
                (self.edge([&low[at], &high[at]], &line, true), true)
            } else {
                (self.edge([&high[at], &low[at]], &line, false), false)
            });
        }
        let up = self.add("IFCDIRECTION((0.,0.,1.))");
        let mut faces = Vec::new();
        for (at, (from, side)) in outline.iter().enumerate() {
            let next = (at + 1) % count;
            let to = outline[next].0;
            let ring = self.ring(
                &[
                    (&below[at], true),
                    (&posts[next].0, posts[next].1),
                    (&above[at], false),
                    (&posts[at].0, !posts[at].1),
                ],
                true,
            );
            let (surface, same) = match side {
                Side::Line => {
                    let way = [to[0] - from[0], to[1] - from[1]];
                    let place = self.axes(
                        [from[0], from[1], 0.0],
                        [way[1], -way[0], 0.0],
                        [way[0], way[1], 0.0],
                    );
                    (self.add(&format!("IFCPLANE({place})")), true)
                }
                Side::Arc(centre, radius, forward) if at % 2 == 0 => {
                    let place = self.place([centre[0], centre[1], 0.0]);
                    let surface = format!("IFCCYLINDRICALSURFACE({place},{radius:?})");
                    (self.add(&surface), *forward)
                }
                side => {
                    let at = match side {
                        Side::Arc(centre, ..) => {
                            let centre = self.point(centre);
                            self.add(&format!("IFCAXIS2PLACEMENT2D({centre},$)"))
                        }
                        _ => String::new(),
                    };
                    let curve = self.side(side, &at, [*from, to]);
                    let profile = format!("IFCARBITRARYOPENPROFILEDEF(.CURVE.,$,{curve})");
                    let profile = self.add(&profile);
                    let surface =
                        format!("IFCSURFACEOFLINEAREXTRUSION({profile},$,{up},{height:?})");
                    (self.add(&surface), true)
                }
            };
            faces.push(self.face(&[ring], &surface, same));
        }
        let all = |edges: &[String]| -> Vec<(String, bool)> {
            edges.iter().map(|edge| (edge.clone(), true)).collect()
        };
        fn seen(uses: &[(String, bool)]) -> Vec<(&str, bool)> {
            uses.iter().map(|(edge, is)| (edge.as_str(), *is)).collect()
        }
        let mut floor = vec![self.ring(&seen(&all(&below)), false)];
        let mut roof = vec![self.ring(&seen(&all(&above)), true)];
        for (number, ([x, y], radius, deep)) in holes.iter().enumerate() {
            let bottom = deep.map_or(0.0, |deep| height - deep);
            // Every second one is made of two halves on a circle that is drawn upwards, the others have
            // one face with a seam.
            let is_drawn = number % 2 == 1;
            let angles: &[f64] = if is_drawn { &[0.0, PI] } else { &[0.0] };
            let wall = if is_drawn {
                let centre = self.point(&[*x, *y]);
                let place = self.add(&format!("IFCAXIS2PLACEMENT2D({centre},$)"));
                let circle = self.add(&format!("IFCCIRCLE({place},{radius:?})"));
                let profile = format!("IFCARBITRARYCLOSEDPROFILEDEF(.CURVE.,$,{circle})");
                let profile = self.add(&profile);
                format!("IFCSURFACEOFLINEAREXTRUSION({profile},$,{up},{height:?})")
            } else {
                let place = self.place([*x, *y, 0.0]);
                format!("IFCCYLINDRICALSURFACE({place},{radius:?})")
            };
            let wall = self.add(&wall);
            let mut rims = Vec::new();
            for z in [bottom, height] {
                let place = self.place([*x, *y, z]);
                let circle = self.add(&format!("IFCCIRCLE({place},{radius:?})"));
                let corners = angles.iter().map(|angle| {
                    self.vertex([x + radius * angle.cos(), y + radius * angle.sin(), z])
                });
                let corners: Vec<String> = corners.collect();
                let mut edges = Vec::new();
                for at in 0..corners.len() {
                    let to = &corners[(at + 1) % corners.len()];
                    edges.push(self.edge([&corners[at], to], &circle, true));
                }
                rims.push((corners, edges));
            }
            let [(low, below), (high, above)] = rims.try_into().unwrap();
            let mut seams = Vec::new();
            for (at, angle) in angles.iter().enumerate() {
                let line = self.line(
                    [x + radius * angle.cos(), y + radius * angle.sin(), 0.0],
                    [0.0, 0.0, 1.0],
                );
                seams.push(self.edge([&low[at], &high[at]], &line, true));
            }
            for at in 0..angles.len() {
                let next = (at + 1) % angles.len();
                let ring = [
                    (seams[at].as_str(), true),
                    (&above[at], true),
                    (&seams[next], false),
                    (&below[at], false),
                ];
                let ring = self.ring(&ring, true);
                faces.push(self.face(&[ring], &wall, false));
            }
            let back = |edges: &[String]| -> Vec<(String, bool)> {
                edges
                    .iter()
                    .rev()
                    .map(|edge| (edge.clone(), false))
                    .collect()
            };
            roof.push(self.ring(&seen(&back(&above)), true));
            let ring = self.ring(&seen(&all(&below)), true);
            if deep.is_some() {
                let flat = self.flat(bottom);
                faces.push(self.face(&[ring], &flat, true));
            } else {
                floor.push(ring);
            }
        }
        let flat = self.flat(0.0);
        faces.push(self.face(&floor, &flat, false));
        let flat = self.flat(height);
        faces.push(self.face(&roof, &flat, true));
        self.shell(&faces)
    }

    /// The faces round Z between circles, given by radius and height from the bottom to the top, with a straight or a round
    /// side from each to the next. The first and the last one may be points.
    fn lathed(&mut self, rings: &[([f64; 2], Side)]) -> String {
        let mut circles = Vec::new();
        for ([radius, z], _) in rings {
            let corner = self.vertex([*radius, 0.0, *z]);
            let edge = (*radius > 0.0).then(|| {
                let place = self.place([0.0, 0.0, *z]);
                let circle = self.add(&format!("IFCCIRCLE({place},{radius:?})"));
                self.edge([&corner, &corner], &circle, true)
            });
            circles.push((corner, edge));
        }
        // X points outwards and Y upwards.
        let place = self.axes([0.0; 3], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]);
        let origin = self.point(&[0.0; 3]);
        let up = self.add("IFCDIRECTION((0.,1.,0.))");
        let axis = self.add(&format!("IFCAXIS1PLACEMENT({origin},{up})"));
        let mut faces = Vec::new();
        for (at, pair) in rings.windows(2).enumerate() {
            let [(from, side), (to, _)] = pair else {
                unreachable!()
            };
            let ends = [circles[at].0.as_str(), circles[at + 1].0.as_str()];
            let (seam, curve) = match side {
                Side::Arc([out, z], radius, forward) => {
                    let place = self.axes([*out, 0.0, *z], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]);
                    let circle = self.add(&format!("IFCCIRCLE({place},{radius:?})"));
                    let centre = self.point(&[*out, *z]);
                    let place = self.add(&format!("IFCAXIS2PLACEMENT2D({centre},$)"));
                    let curve = self.side(side, &place, [*from, *to]);
                    (self.edge(ends, &circle, *forward), curve)
                }
                Side::Bow(by) => {
                    let points = [from, by, to].map(|[r, z]| self.point(&[*r, 0.0, *z]));
                    let bow = self.bow(&points);
                    let curve = self.side(side, "", [*from, *to]);
                    (self.edge(ends, &bow, true), curve)
                }
                Side::Line => {
                    let way = [to[0] - from[0], 0.0, to[1] - from[1]];
                    let line = self.line([from[0], 0.0, from[1]], way);
                    let curve = self.side(side, "", [*from, *to]);
                    (self.edge(ends, &line, true), curve)
                }
            };
            let below = circles[at].1.as_deref().map(|below| (below, true));
            let mut uses: Vec<(&str, bool)> = below.into_iter().collect();
            uses.push((&seam, true));
            uses.extend(circles[at + 1].1.as_deref().map(|above| (above, false)));
            uses.push((&seam, false));
            let ring = self.ring(&uses, true);
            let profile = format!("IFCARBITRARYOPENPROFILEDEF(.CURVE.,$,{curve})");
            let profile = self.add(&profile);
            let surface = format!("IFCSURFACEOFREVOLUTION({profile},{place},{axis})");
            let surface = self.add(&surface);
            faces.push(self.face(&[ring], &surface, true));
        }
        for (ring, is_top) in [(0, false), (rings.len() - 1, true)] {
            if let Some(edge) = circles[ring].1.clone() {
                let flat = self.flat(rings[ring].0[1]);
                let ring = self.ring(&[(&edge, true)], is_top);
                faces.push(self.face(&[ring], &flat, is_top));
            }
        }
        self.shell(&faces)
    }
}

/// Bodies whose faces name their surfaces, with volumes from the formulas. A timber with round holes is
/// a timber again, anything else keeps its shape.
#[test]
fn faces_on_surfaces_come_in_as_timbers_or_with_their_shape() {
    type Build = fn(&mut Ifc) -> String;
    type Case = (&'static str, Build, ElementKind, [f64; 3], f64, usize);
    let cases: Vec<Case> = vec![
        (
            "a beam with a slanted end",
            |ifc| {
                let outline = [[0.0, 0.0], [2000.0, 0.0], [1900.0, 200.0], [0.0, 200.0]];
                ifc.upright(&outline.map(|corner| (corner, Side::Line)), 80.0, &[])
            },
            ElementKind::Beam,
            [2000.0, 200.0, 80.0],
            1950.0 * 200.0 * 80.0,
            1,
        ),
        (
            // A bolt goes through, the other one is sunk 50.
            "a drilled timber",
            |ifc| {
                let outline = [[0.0, 0.0], [2000.0, 0.0], [2000.0, 80.0], [0.0, 80.0]];
                let holes = [
                    ([500.0, 40.0], 10.0, None),
                    ([900.0, 40.0], 20.0, Some(50.0)),
                ];
                ifc.upright(&outline.map(|corner| (corner, Side::Line)), 200.0, &holes)
            },
            ElementKind::Beam,
            [2000.0, 200.0, 80.0],
            2000.0 * 80.0 * 200.0 - PI * (100.0 * 200.0 + 400.0 * 50.0),
            2,
        ),
        (
            "a plate with round corners and a hole, 10 thick",
            |ifc| {
                let outline = [
                    ([20.0, 0.0], Side::Line),
                    ([180.0, 0.0], Side::Arc([180.0, 20.0], 20.0, true)),
                    ([200.0, 20.0], Side::Line),
                    ([200.0, 80.0], Side::Arc([200.0, 100.0], 20.0, false)),
                    ([180.0, 100.0], Side::Line),
                    ([0.0, 100.0], Side::Line),
                    ([0.0, 20.0], Side::Arc([20.0, 20.0], 20.0, true)),
                ];
                ifc.upright(&outline, 10.0, &[([100.0, 50.0], 15.0, None)])
            },
            ElementKind::Body,
            [200.0, 100.0, 10.0],
            // Two corners lose what a square has more than its circle, the third a quarter of one.
            (200.0 * 100.0 - 2.0 * (400.0 - PI * 100.0) - PI * 100.0 - PI * 225.0) * 10.0,
            0,
        ),
        (
            // Under the bow lies two thirds of 1000 x 100.
            "a board with a bow",
            |ifc| {
                let outline = [
                    ([0.0, 0.0], Side::Line),
                    ([1000.0, 0.0], Side::Line),
                    ([1000.0, 100.0], Side::Bow([500.0, 300.0])),
                    ([0.0, 100.0], Side::Line),
                ];
                ifc.upright(&outline, 30.0, &[])
            },
            ElementKind::Body,
            [1000.0, 200.0, 30.0],
            (1000.0 * 100.0 + 1000.0 * 100.0 * 2.0 / 3.0) * 30.0,
            0,
        ),
        (
            "a round post",
            |ifc| ifc.lathed(&[([100.0, 0.0], Side::Line), ([100.0, 2500.0], Side::Line)]),
            ElementKind::RoundBeam,
            [2500.0, 200.0, 200.0],
            PI * 1e4 * 2500.0,
            0,
        ),
        (
            // Pappus for the hollow: half a disk of 20 has its middle 80 / 3 pi inside its straight side.
            "a turned foot with a cone and a hollow",
            |ifc| {
                ifc.lathed(&[
                    ([50.0, 0.0], Side::Line),
                    ([80.0, 90.0], Side::Arc([80.0, 110.0], 20.0, false)),
                    ([80.0, 130.0], Side::Line),
                    ([80.0, 150.0], Side::Line),
                ])
            },
            ElementKind::Body,
            [160.0, 160.0, 150.0],
            PI * 30.0 * (2500.0 + 4000.0 + 6400.0) + PI * 6400.0 * 60.0
                - 2.0 * PI * (80.0 - 80.0 / (3.0 * PI)) * PI * 200.0,
            0,
        ),
        (
            "half a ball on a cylinder",
            |ifc| {
                ifc.lathed(&[
                    ([50.0, 0.0], Side::Line),
                    ([50.0, 100.0], Side::Arc([0.0, 100.0], 50.0, true)),
                    ([0.0, 150.0], Side::Line),
                ])
            },
            ElementKind::Body,
            [150.0, 100.0, 100.0],
            PI * 2500.0 * 100.0 + PI * 125_000.0 * 2.0 / 3.0,
            0,
        ),
        (
            // It reaches farther than all of its edges.
            "a disk with a round rim",
            |ifc| {
                ifc.lathed(&[
                    ([80.0, 0.0], Side::Arc([80.0, 20.0], 20.0, true)),
                    ([80.0, 40.0], Side::Line),
                ])
            },
            ElementKind::Body,
            [200.0, 200.0, 40.0],
            PI * 6400.0 * 40.0 + 2.0 * PI * (80.0 + 80.0 / (3.0 * PI)) * PI * 200.0,
            0,
        ),
        (
            // r = 100 - z / 2 + z2 / 400 from 0 to 100: r2 summed up over the height.
            "a spline that is turned",
            |ifc| {
                ifc.lathed(&[
                    ([100.0, 0.0], Side::Bow([75.0, 50.0])),
                    ([75.0, 100.0], Side::Line),
                ])
            },
            ElementKind::Body,
            [200.0, 200.0, 100.0],
            PI * (1e6 - 5e5 + (0.25 + 0.5) * 1e6 / 3.0 - 1e8 / 400.0 / 4.0
                + 1e10 / 160_000.0 / 5.0),
            0,
        ),
        (
            "a block with a hollow that is a ball",
            |ifc| {
                let outline = [
                    [-100.0, -60.0],
                    [100.0, -60.0],
                    [100.0, 60.0],
                    [-100.0, 60.0],
                ];
                let block = ifc.upright(&outline.map(|corner| (corner, Side::Line)), 110.0, &[]);
                let ball = ifc.lathed(&[
                    ([0.0, 5.0], Side::Arc([0.0, 55.0], 50.0, true)),
                    ([0.0, 105.0], Side::Line),
                ]);
                ifc.brep(&block, &[ball])
            },
            ElementKind::Body,
            [200.0, 120.0, 110.0],
            200.0 * 120.0 * 110.0 - PI * 125_000.0 * 4.0 / 3.0,
            0,
        ),
        (
            "a plate with a hollow corner and a notch, in strips",
            |ifc| {
                let outline = [
                    ([0.0, 0.0], Side::Line),
                    ([200.0, 0.0], Side::Line),
                    ([200.0, 80.0], Side::Arc([200.0, 100.0], 20.0, false)),
                    ([180.0, 100.0], Side::Line),
                    ([0.0, 100.0], Side::Line),
                ];
                let plate = ifc.upright(&outline, 10.0, &[]);
                let plate = ifc.brep(&plate, &[]);
                let notch = ifc.block([80.0, 60.0, -10.0], [40.0, 60.0, 30.0]);
                ifc.boolean("DIFFERENCE", &plate, &notch)
            },
            ElementKind::Body,
            [200.0, 100.0, 10.0],
            (200.0 * 100.0 - PI * 100.0 - 40.0 * 40.0) * 10.0,
            0,
        ),
    ];
    for (name, build, kind, size, volume, joints) in cases {
        let mut ifc = Ifc::new();
        let mut made = build(&mut ifc);
        if ifc.text.contains(&format!("{made}=IFCCLOSEDSHELL")) {
            made = ifc.brep(&made, &[]);
        }
        let place = ifc.axes([1000.0, 2000.0, 0.0], [0.0, 0.0, 1.0], [0.6, 0.8, 0.0]);
        let place = ifc.placed("$", &place);
        let part = ifc.part("IFCBEAM", &place, &[made]);
        ifc.state(&part, volume);
        let (session, outcome) = ifc.read();
        let [element] = session.elements().try_into().unwrap();
        assert_eq!(element.kind, kind, "{name}: {:?}", outcome.details);
        let mut found = [element.length, element.width, element.height];
        found.sort_by(|a, b| b.total_cmp(a));
        let near = found.iter().zip(size).all(|(a, b)| (a - b).abs() < 1e-3);
        assert!(near, "{name}: {found:?}");
        assert_eq!(session.joints().len(), joints, "{name}");
        let is_rough = name.contains("in strips");
        let slack = if is_rough { 1e-3 } else { 1e-6 };
        let found = volumes(&session)[0];
        assert!(
            (found / volume - 1.0).abs() < slack,
            "{name}: {found} {volume}"
        );
        assert_eq!(told(&outcome, "Streifen"), is_rough, "{name}");
        assert!(told(&outcome, SAME), "{name}: {:?}", outcome.details);
        assert!(
            !told(&outcome, "nachsehen"),
            "{name}: {:?}",
            outcome.details
        );
        assert_eq!(session.evaluation_notes(), vec![], "{name}");
    }
}

/// The round corner has edges of 20 and a surface of 25. Such a body is there to be seen, and it is named.
#[test]
fn faces_that_do_not_fit_together_are_shown() {
    let mut ifc = Ifc::new();
    let outline = [
        ([180.0, 0.0], Side::Arc([180.0, 20.0], 20.0, true)),
        ([200.0, 20.0], Side::Line),
        ([200.0, 100.0], Side::Line),
        ([0.0, 100.0], Side::Line),
        ([0.0, 0.0], Side::Line),
    ];
    let shell = ifc.upright(&outline, 10.0, &[]);
    let made = ifc.brep(&shell, &[]);
    let place = ifc.place([0.0; 3]);
    let place = ifc.placed("$", &place);
    ifc.part("IFCPLATE", &place, &[made]);
    let wall = ifc.text.split("IFCCYLINDRICALSURFACE").nth(1).unwrap();
    let wall = wall.split(';').next().unwrap();
    ifc.text = ifc.text.replace(wall, &wall.replace(",20.0)", ",25.0)"));
    let (mut session, outcome) = ifc.read();
    assert_eq!(session.elements().len(), 1);
    assert!(has_corner(&mut session, 200.0, 100.0, 10.0));
    assert!(told(&outcome, "nachsehen"), "{:?}", outcome.details);
    let [note] = session.evaluation_notes().try_into().unwrap();
    assert!(note.message.de.contains("Es wird nur gezeigt"), "{note:?}");
}

/// Plates and blocks whose thickness does not run along Z of the reader's row, turned in plan. Each loses
/// what lies beyond a plane; the volumes are worked out by hand in the coordinates of the file.
#[test]
fn cuts_go_where_the_file_has_them_however_a_plate_is_drawn() {
    type Build = fn(&mut Ifc) -> String;
    /// All that lies on the side of `normal`.
    fn beyond(ifc: &mut Ifc, at: [f64; 3], normal: [f64; 3]) -> String {
        let [a, b, _] = normal;
        let level = if a == 0.0 && b == 0.0 {
            [1.0, 0.0, 0.0]
        } else {
            [-b, a, 0.0]
        };
        let axes = ifc.axes(at, normal, level);
        let plane = ifc.add(&format!("IFCPLANE({axes})"));
        ifc.add(&format!("IFCHALFSPACESOLID({plane},.F.)"))
    }
    // 5000 x 3000 x 200 without a corner of 1000 x 1000: 14.5 m2. A bore of 100 at (1500, 1000).
    let plate: Build = |ifc| {
        let corners = [
            [0.0, 0.0],
            [5000.0, 0.0],
            [5000.0, 3000.0],
            [1000.0, 3000.0],
            [0.0, 2000.0],
        ];
        let outline = ifc.outline(&corners);
        let profile = ifc.add(&format!("IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,{outline})"));
        let place = ifc.place([0.0; 3]);
        let body = ifc.drawn(&profile, &place, 200.0);
        let axis = ifc.place([1500.0, 1000.0, -10.0]);
        let bore = ifc.rod(&axis, 50.0, 220.0);
        ifc.boolean("DIFFERENCE", &body, &bore)
    };
    // An L of 5000 x 1500 and 2500 x 1500 more, with the same bore: no fan of triangles covers it without
    // some that lie outside.
    let angled: Build = |ifc| {
        let corners = [
            [5000.0, 0.0],
            [5000.0, 1500.0],
            [2500.0, 1500.0],
            [2500.0, 3000.0],
            [0.0, 3000.0],
            [0.0, 0.0],
        ];
        let outline = ifc.outline(&corners);
        let profile = ifc.add(&format!("IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,{outline})"));
        let place = ifc.place([0.0; 3]);
        let body = ifc.drawn(&profile, &place, 200.0);
        let axis = ifc.place([1500.0, 1000.0, -10.0]);
        let bore = ifc.rod(&axis, 50.0, 220.0);
        ifc.boolean("DIFFERENCE", &body, &bore)
    };
    let low: Build = |ifc| ifc.block([0.0; 3], [1000.0, 600.0, 300.0]);
    let upright: Build = |ifc| ifc.block([0.0; 3], [200.0, 1000.0, 800.0]);
    let bore = PI * 2500.0;
    let along = [1.0, 0.0, 0.0];
    // Name, body, a point of the plane and its normal, the volume, and corners that are left.
    type Case = (&'static str, Build, [f64; 3], [f64; 3], f64, [[f64; 3]; 2]);
    let cases: [Case; 9] = [
        (
            "a plate like an L, cut across X",
            angled,
            [4000.0, 0.0, 0.0],
            along,
            200.0 * (4000.0 * 1500.0 + 2500.0 * 1500.0 - bore),
            [[4000.0, 1500.0, 0.0], [2500.0, 3000.0, 200.0]],
        ),
        (
            "a plate cut across X",
            plate,
            [2500.0, 0.0, 0.0],
            along,
            200.0 * (2500.0 * 3000.0 - 0.5e6 - bore),
            [[2500.0, 3000.0, 0.0], [1000.0, 3000.0, 200.0]],
        ),
        (
            "a plate cut across X, farther out than it is wide",
            plate,
            [4000.0, 0.0, 0.0],
            along,
            200.0 * (4000.0 * 3000.0 - 0.5e6 - bore),
            [[4000.0, 3000.0, 0.0], [4000.0, 0.0, 200.0]],
        ),
        (
            "a plate cut across Y, below the corner that it lacks",
            plate,
            [0.0, 1500.0, 0.0],
            [0.0, 1.0, 0.0],
            200.0 * (5000.0 * 1500.0 - bore),
            [[0.0, 1500.0, 0.0], [5000.0, 1500.0, 200.0]],
        ),
        (
            "a plate made thinner",
            plate,
            [0.0, 0.0, 120.0],
            [0.0, 0.0, 1.0],
            120.0 * (14.5e6 - bore),
            [[1000.0, 3000.0, 120.0], [5000.0, 0.0, 0.0]],
        ),
        (
            // Beyond X + Z = 5000: a prism with legs of 200, 3000 long.
            "a plate with a bevel",
            plate,
            [5000.0, 0.0, 0.0],
            [1.0, 0.0, 1.0],
            200.0 * (14.5e6 - bore) - 200.0 * 200.0 / 2.0 * 3000.0,
            [[4800.0, 0.0, 200.0], [5000.0, 3000.0, 0.0]],
        ),
        (
            // X + 2 Y + 2 Z is 11400 in the corner and 11100 in the plane: legs of 300, 150 and 150.
            "a plate that loses the tip of a corner",
            plate,
            [4700.0, 3000.0, 200.0],
            [1.0, 2.0, 2.0],
            200.0 * (14.5e6 - bore) - 300.0 * 150.0 * 150.0 / 6.0,
            [[5000.0, 2850.0, 200.0], [5000.0, 3000.0, 50.0]],
        ),
        (
            // Beyond X + Z = 1100, of 1300 in the edge: legs of 200, 600 long.
            "a low block, drawn along its thickness",
            low,
            [1000.0, 0.0, 100.0],
            [1.0, 0.0, 1.0],
            1000.0 * 600.0 * 300.0 - 200.0 * 200.0 / 2.0 * 600.0,
            [[800.0, 0.0, 300.0], [1000.0, 600.0, 100.0]],
        ),
        (
            // Beyond Y + Z = 1700, of 1800 in the edge: legs of 100, 200 long.
            "an upright block, drawn along its height",
            upright,
            [0.0, 1000.0, 700.0],
            [0.0, 1.0, 1.0],
            200.0 * 1000.0 * 800.0 - 100.0 * 100.0 / 2.0 * 200.0,
            [[0.0, 900.0, 800.0], [200.0, 1000.0, 700.0]],
        ),
    ];
    // X of the file's element runs along (0.6, 0.8) in the world.
    let origin = DVec3::new(1000.0, 2000.0, 300.0);
    let world = |[x, y, z]: [f64; 3]| origin + DVec3::new(0.6 * x - 0.8 * y, 0.8 * x + 0.6 * y, z);
    let read = |build: &dyn Fn(&mut Ifc) -> String, class: &str, volume: f64| {
        let mut ifc = Ifc::new();
        let axes = ifc.axes(origin.to_array(), [0.0, 0.0, 1.0], [0.6, 0.8, 0.0]);
        let place = ifc.placed("$", &axes);
        let body = build(&mut ifc);
        let part = ifc.part(class, &place, &[body]);
        ifc.state(&part, volume);
        ifc.read()
    };
    let check = |session: &mut Session, name: &str, volume: f64, corners: &[[f64; 3]]| {
        assert_eq!(session.elements()[0].kind, ElementKind::Panel, "{name}");
        let found = volumes(session)[0];
        assert!(
            (found / volume - 1.0).abs() < 1e-7,
            "{name}: {found} {volume}"
        );
        for corner in corners {
            let at = world(*corner);
            assert!(
                has_corner(session, at.x, at.y, at.z),
                "{name}: nothing at {corner:?}"
            );
        }
    };
    for (name, build, at, normal, volume, corners) in cases {
        let cut = |ifc: &mut Ifc| {
            let body = build(ifc);
            let gone = beyond(ifc, at, normal);
            ifc.boolean("DIFFERENCE", &body, &gone)
        };
        let is_plate = name.starts_with("a plate");
        let class = if is_plate { "IFCPLATE" } else { "IFCFOOTING" };
        let (mut session, outcome) = read(&cut, class, volume);
        check(&mut session, name, volume, &corners);
        assert_eq!(session.joints().len(), 1 + usize::from(is_plate), "{name}");
        if is_plate {
            assert!(told(&outcome, SAME), "{name}: {:?}", outcome.details);
            let (_, outcome) = read(&cut, class, 1.05 * volume);
            assert!(
                told(&outcome, "anderen Rauminhalt"),
                "{name}: {:?}",
                outcome.details
            );
            // The wall of the bore is still 50 away from its axis.
            let axis = world([1500.0, 1000.0, 0.0]).truncate();
            let on_the_wall = session.scene().items.iter().any(|item| {
                let mut points = item.mesh.positions.iter();
                points.any(|p| {
                    let p = item.frame.point_to_world(*p).truncate();
                    (p.distance(axis) - 50.0).abs() < 1e-3
                })
            });
            assert!(on_the_wall, "{name}");
        }
    }
    // A groove of 200 x 120 over the whole width of the low block.
    let grooved = |ifc: &mut Ifc| {
        let body = low(ifc);
        let groove = ifc.block([400.0, 0.0, 180.0], [200.0, 600.0, 120.0]);
        ifc.boolean("DIFFERENCE", &body, &groove)
    };
    let volume = 1000.0 * 600.0 * 300.0 - 200.0 * 120.0 * 600.0;
    let (mut session, _) = read(&grooved, "IFCFOOTING", volume);
    let corners = [[400.0, 0.0, 180.0], [600.0, 600.0, 300.0]];
    check(&mut session, "a groove", volume, &corners);
    assert_eq!(session.joints().len(), 1, "a groove");
}

/// A drawing holds a thousand assemblies. The slab takes one for the building, so of a
/// thousand walls with two studs each one is none.
#[test]
fn more_walls_than_assemblies_are_told() {
    let mut ifc = Ifc::new();
    let place = ifc.place([0.0; 3]);
    let place = ifc.placed("$", &place);
    let body = ifc.block([0.0; 3], [100.0; 3]);
    ifc.part("IFCSLAB", &place, std::slice::from_ref(&body));
    for _ in 0..1000 {
        let wall = ifc.add("IFCWALL('g',$,'W',$,$,$,$,$,$)");
        let studs = [0; 2].map(|_| ifc.part("IFCMEMBER", &place, std::slice::from_ref(&body)));
        let studs = list(&studs);
        ifc.add(&format!("IFCRELAGGREGATES('r',$,$,$,{wall},{studs})"));
    }
    let (session, outcome) = ifc.read();
    assert_eq!(
        (session.elements().len(), session.assemblies().len()),
        (2001, 1000)
    );
    assert_eq!(session.assemblies()[0].elements, [1]);
    assert!(
        told(&outcome, "Baugruppen: 1 fehlen"),
        "{:?}",
        outcome.details
    );
}

#[test]
fn what_cannot_be_cut_is_said_and_costs_only_itself() {
    let mut ifc = Ifc::new();
    let place = ifc.place([0.0; 3]);
    let place = ifc.placed("$", &place);
    // One opening is of a kind that is not read, one takes the wall away as a whole, one is sound.
    let body = ifc.block([0.0; 3], [5000.0, 300.0, 2500.0]);
    let wall = ifc.part("IFCWALL", &place, &[body]);
    let strange = ifc.add("IFCREVOLVEDAREASOLID($,$,$,$)");
    ifc.opening(&wall, &place, strange);
    let window = ifc.block([500.0, 0.0, 900.0], [1000.0, 300.0, 1200.0]);
    ifc.opening(&wall, &place, window);
    // The same wall again. Of one opening its own cut leaves nothing.
    let body = ifc.block([0.0; 3], [5000.0, 300.0, 2500.0]);
    let wall = ifc.part("IFCWALL", &place, &[body]);
    let window = ifc.block([500.0, 0.0, 900.0], [1000.0, 300.0, 1200.0]);
    ifc.opening(&wall, &place, window.clone());
    let round = ifc.block([400.0, -9.0, 800.0], [2000.0, 400.0, 1400.0]);
    let nothing = ifc.boolean("DIFFERENCE", &window, &round);
    ifc.opening(&wall, &place, nothing);
    // Parts of which nothing can be made are named and counted.
    let sheet = ifc.add("IFCADVANCEDBREP($)");
    ifc.part("IFCWALL", &place, &[sheet]);
    // A letter on a sign is a flat face, as thick as the reader takes for one plane: 90 x 90 x 0.001.
    let corners = ifc.add("IFCCARTESIANPOINTLIST3D(((0.,0.,0.),(90.,0.,0.),(0.,90.,0.)))");
    let letter = ifc.add(&format!(
        "IFCTRIANGULATEDFACESET({corners},$,.F.,((1,2,3)),$)"
    ));
    ifc.part("IFCBUILDINGELEMENTPROXY", &place, &[letter]);
    // A timber of 1 l that ought to be two.
    let block = ifc.block([0.0; 3], [100.0, 100.0, 100.0]);
    let beam = ifc.part("IFCBEAM", &place, &[block]);
    ifc.state(&beam, 2e6);
    let (mut session, outcome) = ifc.read();
    let volume = 300.0 * (5000.0 * 2500.0 - 1000.0 * 1200.0);
    let found = volumes(&session);
    let [first, second, beam, letter] = found.as_slice() else {
        panic!("{found:?}")
    };
    assert!(
        [first, second]
            .iter()
            .all(|v| (*v / volume - 1.0).abs() < 1e-6)
    );
    assert!((beam - 1e6).abs() < 1e-3 && (letter - 8.1).abs() < 1e-3);
    // Before someone put them there, neither the walls nor the letter were in a list.
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(volumes(&session).len(), 1);
    assert!(
        told(&outcome, "2 Elemente haben Schnitte, Öffnungen oder Teile")
            && told(&outcome, "1 Element(e) wurden nicht"),
        "{:?}",
        outcome.details
    );
    let [came_in, lacks] = outcome.notes.as_slice() else {
        panic!("{:?}", outcome.notes)
    };
    assert!(
        came_in.de.contains(": 1 Balken, 1 Fläche und 2 Teile"),
        "{came_in:?}"
    );
    assert_eq!(
        lacks.de,
        "Fehlt oder ist unsicher: 1 Bauteil ohne lesbare Form, 2 Bauteile mit fehlenden Schnitten und 1 Teil mit anderem Rauminhalt als in der Datei angegeben; siehe Meldungen."
    );
}

/// A file from `made_ifc`.
fn made(name: &str) -> std::path::PathBuf {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/made_ifc");
    folder.join(name)
}

fn read_made(name: &str) -> (Session, Outcome) {
    let mut session = real();
    let outcome = run(&mut session, "file.import_ifc", json!({"path": made(name)}));
    session.wait_idle();
    (session, outcome)
}

/// Whether some element has a corner at this place, to a thousandth.
fn has_corner(session: &mut Session, x: f64, y: f64, z: f64) -> bool {
    let corner = DVec3::new(x, y, z);
    session.scene().items.iter().any(|item| {
        let mut points = item.mesh.positions.iter();
        points.any(|p| item.frame.point_to_world(*p).distance(corner) < 1e-3)
    })
}

/// The names of the assemblies with the ids of their elements, and of those around them.
fn tree(session: &Session) -> Vec<(String, Vec<u64>, Option<String>)> {
    let all = session.assemblies();
    let name = |id: u64| all.iter().find(|one| one.id == id).unwrap().name.clone();
    let row = |one: &frato_command::AssemblyView| {
        (one.name.clone(), one.elements.clone(), one.parent.map(name))
    };
    all.iter().map(row).collect()
}

/// The house of an architect in the grid of the country. Everything in it is the building around: to
/// be seen, chosen by storey, and in no list.
#[test]
fn a_house_of_an_architect_comes_near_and_stands_in_storeys() {
    let (mut session, outcome) = read_made("architect_2x3.ifc");
    let notes: Vec<&str> = outcome.notes.iter().map(|note| note.de.as_str()).collect();
    assert_eq!(
        notes,
        [
            "Aus House Planner 5: 6 Teile des Gebäudes; an den Nullpunkt gerückt, um 3456789,5 m in X, 5645123,25 m in Y und 312,4 m in der Höhe.",
            "Was sonst fehlt oder unsicher ist, steht in den Meldungen."
        ]
    );
    assert!(told(&outcome, "Möbel (1)"), "{:?}", outcome.details);
    assert_eq!(volumes(&session), Vec::<f64>::new());

    // The site is the origin now. Its X axis still points to (0.8, 0.6), so the corner of the outer wall
    // at (0, -182.5) lies at (109.5, -146) and the one at (10000, 182.5) at (7890.5, 6146).
    let origin = outcome.value["origin"].as_array().unwrap();
    for (found, wanted) in origin
        .iter()
        .zip([3_456_789_500.0, 5_645_123_250.0, 312_400.0])
    {
        assert!((found.as_f64().unwrap() - wanted).abs() < 1e-5);
    }
    assert!(has_corner(&mut session, 109.5, -146.0, 0.0));
    assert!(has_corner(&mut session, 7890.5, 6146.0, 2500.0));
    // The ridge of the gable: 4000 along Y of the house and 4000 above the floor at 2750.
    assert!(has_corner(
        &mut session,
        -2400.0 - 96.0,
        3200.0 - 72.0,
        6750.0
    ));

    let views = session.elements();
    let row = |v: &frato_command::ElementView| (v.group.clone(), v.subgroup.clone(), v.kind);
    let mut rows: Vec<_> = views.iter().map(row).collect();
    rows.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    let (below, above, panel) = ("Erdgeschoss", "Obergeschoss", ElementKind::Panel);
    let wanted = [
        (below, "Fenster", ElementKind::Panel),
        (below, "Türen", panel),
        (below, "Wände", panel),
        (above, "Decken", panel),
        (above, "Decken", panel),
        (above, "Wände", panel),
    ];
    assert_eq!(
        rows,
        wanted.map(|(a, b, c)| (a.to_owned(), b.to_owned(), c))
    );
    assert!(views.iter().all(|view| view.auxiliary && view.visible));

    // The roof is the first in the file.
    let wall = &views[1];
    assert_eq!(wall.material, "Putz + Ziegel + Dämmung");
    // What the wall says of itself counts more than what its type says.
    for (title, value) in [
        ("Typ", "AW 36,5"),
        ("Aufbau", "Putz 15 | Ziegel 240 | Dämmung 102,5 | Putz 7,5"),
        ("Kennzeichen", "354321"),
        ("Pset_WallCommon.IsExternal", "true"),
        ("Pset_WallCommon.ThermalTransmittance", "0.21"),
    ] {
        assert_eq!(wall.user.get(title).map(String::as_str), Some(value));
    }
    assert_eq!(wall.part_number, None);

    // The lowest storey comes first, whatever the order in the file.
    let ids = |group: &str| -> Vec<u64> {
        let found = views.iter().filter(|view| view.group == group);
        found.map(|view| view.id).collect()
    };
    let building = "Gebäude aus architect_2x3".to_owned();
    assert_eq!(
        tree(&session),
        [
            (below.to_owned(), ids(below), Some(building.clone())),
            (above.to_owned(), ids(above), Some(building.clone())),
            (building, Vec::new(), None),
        ]
    );
    let comment = &session.assemblies()[2].comment;
    assert!(comment.contains("Der Punkt 3456789500;5645123250;312400 (mm)"));
    assert!(comment.contains("Norden liegt 30° rechts der Y-Achse"));

    // Once in the lists, every part has its volume: the wall without its window and door, the gable up
    // to the roof, the slab without the hole, the side of the roof, the frame and the leaf.
    put_in_lists(&mut session);
    let wanted = [
        200.0 * (10_000.0 * 8000.0 - 2500.0 * 1000.0),
        10_000.0 * 5000.0 * 200.0,
        365.0 * (10_000.0 * 2500.0 - 1010.0 * 1260.0 - 1010.0 * 2135.0),
        240.0 * (8000.0 * 1000.0 + 8000.0 * 3000.0 / 2.0),
        1010.0 * 2135.0 * 60.0,
        80.0 * (1010.0 * 1260.0 - 890.0 * 1140.0),
    ];
    let found = volumes(&session);
    assert_eq!(found.len(), wanted.len());
    for (found, wanted) in found.iter().zip(wanted) {
        assert!((found / wanted - 1.0).abs() < 1e-6, "{found} {wanted}");
    }
}

/// A wall of a timber program is an assembly of studs and sheets inside a hidden envelope. The slab
/// and the stair next to it are the building.
#[test]
fn a_timber_wall_is_an_assembly_in_its_envelope() {
    let (mut session, outcome) = read_made("timber_ifc4.ifc");
    let notes: Vec<&str> = outcome.notes.iter().map(|note| note.de.as_str()).collect();
    assert_eq!(
        notes,
        [
            "Aus Timber Writer: 3 Balken, 2 Platten und 3 Teile des Gebäudes.",
            "Ausgeblendet: 1 Hülle, Öffnung oder Hilfskörper; „Alles zeigen“ blendet alles ein."
        ]
    );
    let views = session.elements();
    let row = |v: &frato_command::ElementView| {
        let (name, group, inner) = (v.name.as_str(), v.group.as_str(), v.subgroup.as_str());
        (
            name.to_owned(),
            group.to_owned(),
            inner.to_owned(),
            v.auxiliary,
            v.visible,
        )
    };
    let rows: Vec<_> = views.iter().map(row).collect();
    let wanted = [
        ("W01", "W01", true, false),
        ("Stiel", "W01", false, true),
        ("Stiel", "W01", false, true),
        ("Stiel", "W01", false, true),
        ("OSB", "W01", false, true),
        ("OSB", "W01", false, true),
        ("Bodenplatte", "Decken", true, true),
        ("Lauf", "Treppen", true, true),
        ("Wange", "Stäbe", true, true),
    ];
    // Only the long name of the storey is given.
    let wanted = wanted.map(|(name, inner, auxiliary, visible)| {
        let words = (name.to_owned(), "EG".to_owned(), inner.to_owned());
        (words.0, words.1, words.2, auxiliary, visible)
    });
    assert_eq!(rows, wanted);
    assert_eq!(views[1].material, "KVH C24");
    assert_eq!(
        tree(&session),
        [
            ("Gebäude aus timber_ifc4".to_owned(), vec![7, 8, 9], None),
            ("W01".to_owned(), vec![1, 2, 3, 4, 5, 6], None),
        ]
    );
    // Three studs of 60 x 160 x 2600 and two sheets of 1250 x 15 x 2600.
    let (stud, sheet) = (60.0 * 160.0 * 2600.0, 1250.0 * 15.0 * 2600.0);
    for (found, wanted) in volumes(&session)
        .iter()
        .zip([sheet, sheet, stud, stud, stud])
    {
        assert!((found / wanted - 1.0).abs() < 1e-6);
    }
    assert!(has_corner(&mut session, 1000.0, 500.0, 0.0));
    let place =
        "Karte (EPSG:25832) liegt der Nullpunkt bei Ost 365000,5 m, Nord 5812000,25 m, Höhe 34,5 m";
    assert!(told(&outcome, place), "{:?}", outcome.details);
}

/// The site of the second file is 10 m farther east and 5 m farther south, and so is all that stands on it.
#[test]
fn a_second_file_of_the_same_house_fits_the_first() {
    let (mut session, _) = read_made("architect_2x3.ifc");
    let dir = tempfile::tempdir().unwrap();
    let (drawing, second) = (dir.path().join("a.frato"), dir.path().join("b.ifc"));
    let text = std::fs::read_to_string(made("architect_2x3.ifc")).unwrap();
    let moved = text.replace("(3456789.5,5645123.25,", "(3456799.5,5645118.25,");
    assert_ne!(text, moved);
    std::fs::write(&second, moved).unwrap();
    // The drawing knows the place the next day too.
    run(&mut session, "file.save", json!({"path": drawing}));
    let mut session = real();
    run(&mut session, "file.open", json!({"path": drawing}));
    run(&mut session, "file.import_ifc", json!({"path": second}));
    session.wait_idle();
    // The corner of the outer wall, see above.
    assert!(has_corner(&mut session, 109.5, -146.0, 0.0));
    assert!(has_corner(&mut session, 10_109.5, -5146.0, 0.0));
}

shares! { files_of_cadwork_come_in_with_the_volumes_that_they_state: files_of_cadwork_1 files_of_cadwork_2 files_of_cadwork_3 }

/// Private files that cadwork wrote. They say of every solid how much wood it is, to a tenth of a
/// litre, so each of these volumes must be among those of the drawing.
fn files_of_cadwork_come_in_with_the_volumes_that_they_state(share: Share) {
    let Some(root) = std::env::var_os("FRATOCAD_SAMPLES") else {
        eprintln!("skipped: FRATOCAD_SAMPLES is not set");
        return;
    };
    let mut files = files_in(std::path::Path::new(&root));
    files.retain(|path| path.extension().is_some_and(|extension| extension == "ifc"));
    assert!(!files.is_empty());
    for path in share.of(files) {
        let mut session = real();
        let start = std::time::Instant::now();
        let outcome = run(&mut session, "file.import_ifc", json!({"path": path}));
        let read = start.elapsed();
        session.wait_idle();
        let text = std::fs::read_to_string(&path).unwrap();
        let net = text.lines().filter(|line| line.contains("'NetVolume'"));
        let stated = net.map(|line| line.split(',').nth(3).unwrap().parse::<f64>().unwrap());
        let stated = stated.map(|volume| volume * 1e9);
        // A flat face has no wood.
        let mut stated: Vec<f64> = stated.filter(|volume| *volume > 0.0).collect();
        let mut found = volumes(&session);
        stated.sort_by(|a, b| b.total_cmp(a));
        let missing = stated.iter().filter(|stated| {
            let near = found.iter().position(|v| (v - *stated).abs() < 1e5);
            near.map(|place| found.remove(place)).is_none()
        });
        let missing: Vec<&f64> = missing.collect();
        let notes = outcome.notes.iter().chain(&outcome.details);
        let notes: Vec<&str> = notes.map(|note| note.de.as_str()).collect();
        eprintln!(
            "{} parts, {} volumes stated, read in {read:.0?}: {notes:?}",
            session.elements().len(),
            stated.len()
        );
        assert_eq!(missing, Vec::<&f64>::new());
        let same = format!("Der Rauminhalt von {} Teilen stimmt", stated.len());
        assert!(told(&outcome, &same));
        assert!(session.evaluation_notes().is_empty());
    }
}

#[test]
fn damaged_imports_leave_the_job_alone_on_refusal() {
    let mut ifc = Ifc::new();
    let axes = ifc.place([1234., 0., 0.]);
    let place = ifc.placed("$", &axes);
    let block = ifc.block([0.; 3], [1000., 80., 160.]);
    ifc.part("IFCBEAM", &place, &[block]);
    let ifc = ifc.file();
    let line = common::plans::Dxf::new(Some(4), &[])
        .line("0", (0., 0.), (1234., 0.))
        .finish();
    // A block A holds a line. B inserts A; the drawing inserts B.
    let insert = |name: &str| format!("0\nINSERT\n8\n0\n2\n{name}\n10\n0\n20\n0\n");
    let block = |name: &str, body: &str| {
        format!("0\nBLOCK\n8\n0\n2\n{name}\n70\n0\n10\n0\n20\n0\n{body}0\nENDBLK\n")
    };
    let body = line
        .split_once("2\nENTITIES\n")
        .unwrap()
        .1
        .split_once("0\nENDSEC")
        .unwrap()
        .0;
    let blocks = format!("{}{}", block("A", body), block("B", &insert("A")));
    let dxf = line.replace(body, &insert("B")).replace(
        "2\nENTITIES\n",
        &format!("2\nBLOCKS\n{blocks}0\nENDSEC\n0\nSECTION\n2\nENTITIES\n"),
    );
    let dir = tempfile::tempdir().unwrap();
    let saved = |s: &mut Session| {
        let path = dir.path().join("before.frato");
        run(s, "file.save", json!({"path":path}));
        newest()
            .load::<serde_json::Value>(&path)
            .unwrap()
            .package
            .document
    };
    for (ext, good, reference, cycle, missing) in [
        (
            "ifc",
            ifc,
            "IFCLOCALPLACEMENT($",
            format!("IFCLOCALPLACEMENT({place}"),
            "IFCLOCALPLACEMENT(#999",
        ),
        (
            "dxf",
            dxf,
            "INSERT\n8\n0\n2\nA",
            "INSERT\n8\n0\n2\nB".into(),
            "INSERT\n8\n0\n2\nX",
        ),
    ] {
        let path = dir.path().join(format!("part.{ext}"));
        let command = format!("file.import_{ext}");
        // Replace the entire token: IFC writes 1234.0, DXF writes 1234.
        let (token, number) = if ext == "ifc" {
            ("1234.0", "1.0E300")
        } else {
            ("1234", "NaN")
        };
        for (case, text) in [
            ("control", good.clone()),
            ("cut", good[..good.find("1234").unwrap() + 2].to_owned()),
            ("overflow", good.replace(token, "1.0E999")),
            ("out of range or NaN", good.replace(token, number)),
            ("missing", good.replace(reference, missing)),
            ("loop", good.replace(reference, &cycle)),
        ] {
            let control = case == "control";
            assert_eq!(text == good, control);
            std::fs::write(&path, text).unwrap();
            let (mut s, _) = Fake::session();
            beam(&mut s, [0.; 3], [500., 0., 0.], 80., 160.);
            let before = saved(&mut s);
            let result = s.execute(&command, &json!({"path":path}));
            s.wait_idle();
            if !control {
                assert!(result.is_err(), "{ext}: {case}: {result:?}");
                assert_eq!(saved(&mut s), before, "{ext}: {case}");
                continue;
            }
            result.unwrap();
            let scene = s.scene();
            let lines: usize = scene
                .plans
                .iter()
                .flat_map(|p| p.groups.iter())
                .map(|g| g.lines.len())
                .sum();
            assert_eq!(
                (s.elements().len(), lines),
                if ext == "ifc" { (2, 0) } else { (1, 1) }
            );
        }
    }
}

/// A 4 m IPE 200 has two flanges, the web and four fillets, not 4 m of 100 x 200.
/// IFC replaces the fillets with chords and loses the catalogue profile and the drawing's material row.
#[test]
fn an_imported_steel_order_does_not_silently_sell_the_box() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("beam.ifc");
    let mut original = real();
    run(
        &mut original,
        "material.set",
        json!({"name":"St","kind":"steel","density":7850}),
    );
    run(
        &mut original,
        "beam.steel",
        json!({"start":[0,0,0],"end":[4000,0,0],"profile":"IPE 200","material":"St"}),
    );
    original.wait_idle();
    run(&mut original, "file.export_ifc", json!({"path":path}));
    let mut s = real();
    run(&mut s, "file.import_ifc", json!({"path":path}));
    s.wait_idle();
    let hand = (1700.0 + 183.0 * 5.6 + (4.0 - PI) * 144.0) * 4000.0 * 1e-9;
    // The imported solid has straight facets, not the catalogue arcs. Check both
    // its scale against the true section and the order against the measured solid.
    let net = volumes(&s)[0] * 1e-9;
    assert!((net / hand - 1.0).abs() < 0.002, "{net}");
    let printed = format!("{net:.6}");
    let price = (net * 100_000.0).round() / 100.0;
    for known in [false, true] {
        if known {
            run(
                &mut s,
                "material.set",
                json!({"name":"St","kind":"steel","density":7850,"unit":"m3","price":1000}),
            );
        }
        let table = s.list("order", None).unwrap();
        if known {
            for (key, expected) in [("order_volume", net), ("order_price", price)] {
                let col = table.columns.iter().position(|c| c.key == key).unwrap();
                let Cell::Number { value, .. } = table.rows[0].cells[col] else {
                    panic!("{key}")
                };
                assert!((value - expected).abs() < 1e-10, "{key}: {value}");
            }
        } else {
            assert!(
                table.notes.iter().any(|n| n.en.contains("stock")
                    && n.de.contains("Rohling")
                    && n.en.contains("#1")
                    && n.de.contains("#1")
                    && !n.en.contains("price")
                    && n.en.contains(&printed)
                    && n.de.contains(&printed.replace('.', ","))),
                "{:?}",
                table.notes
            );
        }
    }

    // A bore leaves the stock section unknown. Only a price per volume uses the box.
    run(
        &mut s,
        "joint.drill",
        json!({"elements":[1],"start":[1000,35,250],"direction":[0,0,-1],"diameter":14}),
    );
    s.wait_idle();
    for (material, unit, warn) in [
        ("St", "m3", true),
        ("St", "m", false),
        ("St", "piece", false),
        ("C24", "m3", false),
    ] {
        run(
            &mut s,
            "material.set",
            json!({"name":material,"unit":unit,"price":1000}),
        );
        if material == "C24" {
            // The same shape cut from wood really does need the rectangular blank.
            run(
                &mut s,
                "edit.attributes",
                json!({"elements":[1],"material":material}),
            );
        }
        let table = s.list("order", None).unwrap();
        let warnings: Vec<_> = table
            .notes
            .iter()
            .filter(|n| n.en.contains("stock"))
            .collect();
        assert_eq!(
            warnings.len(),
            usize::from(warn),
            "{material}/{unit}: {:?}",
            table.notes
        );
        if warn {
            assert!(
                warnings[0].en.contains("#1")
                    && warnings[0].de.contains("#1")
                    && warnings[0].en.contains("price")
            );
        }
    }
}
