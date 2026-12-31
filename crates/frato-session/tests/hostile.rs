//! Every command with missing, wrong and hostile parameters: no panic, a `BadParameter` that names
//! the key in both languages, and the document exactly as it was.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;
mod made3d;

use std::path::Path;
use std::sync::atomic::Ordering;

use common::plans;
use common::*;
use frato_command::{CommandError, CommandHost, Fallback, ObjectRef, ParamKind};
use frato_session::Session;
use serde_json::{Value, json};

struct Ids {
    tie: u64,
    left: u64,
    right: u64,
    post: u64,
    panel: u64,
    /// This panel and one that lies beside it.
    side_by_side: [u64; 2],
    /// A post and its sill, with a tenon whose width lies along the sill.
    on_sill: [u64; 2],
    joint: u64,
    tenon: u64,
    framing: Framing,
    /// A timber of timber-framed wall 1.
    timberwall: u64,
    /// From `beams_in_line`.
    weld: [u64; 2],
    /// Two beams across each other.
    across: [u64; 2],
    /// A part of wall 1, which has opening 1 and is construction 1.
    plate: u64,
    /// A timber of roof 1.
    rafter: u64,
    /// A timber of floor 1, which has opening 1.
    joist: u64,
    /// A string of stair 1.
    string: u64,
    /// The first part of guardrail 1.
    rail: u64,
    /// A part of window 1, which is in opening 2 of wall 2.
    window: u64,
    /// A timber of canopy 1.
    purlin: u64,
    /// A steel beam.
    steel: u64,
}

/// Where the roof stands.
const OUTLINE: [[f64; 3]; 4] = [
    [0.0, 80_000.0, 0.0],
    [4000.0, 80_000.0, 0.0],
    [4000.0, 83_000.0, 0.0],
    [0.0, 83_000.0, 0.0],
];

/// Where the floor lies.
const FLOOR: [[f64; 3]; 4] = [
    [0.0, 90_000.0, 2500.0],
    [4000.0, 90_000.0, 2500.0],
    [4000.0, 95_000.0, 2500.0],
    [0.0, 95_000.0, 2500.0],
];

/// A saved drawing with a truss, a panel, a wall, a roof, a floor, a stair, a window, a carport and a guardrail.
fn prepared(dir: &Path) -> (Session, Ids) {
    let (mut session, fake) = Fake::session();
    // The load plan wants to know what the elements weigh.
    fake.measures.store(true, Ordering::SeqCst);
    let truss = build_truss(&mut session);
    let panel = made(
        &run(
            &mut session,
            "panel.create",
            json!({"origin": [0, 5000, 0], "length": 1000, "width": 500, "material": "OSB/3"}),
        ),
        "element",
    );
    let steel = json!({"start": [0, 6000, 0], "end": [1000, 6000, 0], "profile": "HEB 160"});
    let steel = made(&run(&mut session, "beam.steel", steel), "element");
    let weld = beams_in_line(&mut session, 30_000.0);
    let across = [
        ([0.0, 35_000.0, 0.0], [1000.0, 35_000.0, 0.0]),
        ([500.0, 34_500.0, 200.0], [500.0, 35_500.0, 200.0]),
    ];
    let across = across.map(|(from, to)| beam(&mut session, from, to, 100.0, 200.0));
    let framing = framing_beams(&mut session);
    let framed = [framing.sill, framing.strut, framing.joist];
    run(
        &mut session,
        "modify.move",
        json!({"elements": framed, "by": [0, 40_000, 0]}),
    );
    // A printed plan that is out of date, because one of its two parts is gone.
    let spare = [0.0, 1000.0].map(|x| {
        beam(
            &mut session,
            [x, 45_000.0, 0.0],
            [x + 500.0, 45_000.0, 0.0],
            60.0,
            120.0,
        )
    });
    let print =
        json!({"path": dir.join("old.svg"), "elements": spare, "name": "Old", "views": ["top"]});
    run(&mut session, "sheet.plan", print);
    run(&mut session, "edit.delete", json!({"elements": [spare[1]]}));
    // One of each of the things that live beside the model, for the commands that take them away.
    run(
        &mut session,
        "assembly.create",
        json!({"elements": [truss.tie, truss.left], "name": "Truss"}),
    );
    run(
        &mut session,
        "edit.join",
        json!({"elements": [truss.right, truss.post]}),
    );
    for single in across {
        let own = json!({"elements": [single], "name": "Single"});
        run(&mut session, "assembly.create", own);
    }
    run(
        &mut session,
        "view.save",
        json!({"name": "W", "by": "name", "text": "x"}),
    );
    run(&mut session, "view.save", json!({"name": "All"}));
    run(
        &mut session,
        "aid.grid",
        json!({"x_distances": "4000", "y_distances": "3000", "origin": [0, 50_000, 0]}),
    );
    std::fs::write(dir.join("plan.dxf"), plans::house()).unwrap();
    run(
        &mut session,
        "file.import_dxf",
        json!({"path": dir.join("plan.dxf")}),
    );
    run(&mut session, "name.set", json!({"pattern": "Zz*"}));
    run(
        &mut session,
        "material.set",
        json!({"name": "Zz", "density": 500}),
    );
    run(&mut session, "project.change", json!({"text": "first"}));
    run(&mut session, "sheet.title", json!({"name": "T"}));
    run(
        &mut session,
        "file.export_titles",
        json!({"path": dir.join("t.json")}),
    );
    std::fs::write(
        dir.join("logo.svg"),
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 9 9\"><rect width=\"9\" height=\"9\"/></svg>",
    )
    .unwrap();
    std::fs::write(dir.join("logo.png"), red_png()).unwrap();
    run(
        &mut session,
        "sheet.logo",
        json!({"path": dir.join("logo.svg")}),
    );
    run(&mut session, "list.layout", json!({"name": "L"}));
    let list = json!({"name_de": "L", "columns": [{"field": "name"}]});
    let lists = json!({"fratocad_lists": 1, "lists": [list]});
    std::fs::write(dir.join("lists-in.json"), lists.to_string()).unwrap();
    let presets = json!({"fratocad_presets": 1, "presets": {"joint.tenon": {"P": {"play": 1}}}});
    std::fs::write(dir.join("presets-in.json"), presets.to_string()).unwrap();
    let names = json!({"fratocad_names": 1, "rows": [{"pattern": "Zange", "ifc": "beam"}]});
    std::fs::write(dir.join("names-in.json"), names.to_string()).unwrap();
    std::fs::write(dir.join("m.csv"), "Name (en),Density\r\nZy,510\r\n").unwrap();
    run(&mut session, "field.set", json!({"key": "k"}));
    let drawn = run(
        &mut session,
        "wall.create",
        json!({"start": [0, 60_000, 0], "end": [4000, 60_000, 0], "build_up": "frame"}),
    );
    let ObjectRef::Element(plate) = drawn.created[0] else {
        panic!("{drawn:?}");
    };
    let window = json!({"wall": 1, "position": 1000, "width": 800});
    run(&mut session, "wall.opening", window);
    let joint = json!({"wall": 1, "position": 2700});
    run(&mut session, "wall.joint", joint);
    // Groups of details of our own, one of them in a file.
    run(&mut session, "detail.save", json!({"name": "D", "wall": 1}));
    let second = json!({"name": "D", "situation": "door", "detail": "T", "kings": 2});
    run(&mut session, "detail.rule", second);
    run(
        &mut session,
        "file.export_details",
        json!({"path": dir.join("base.fratodetails")}),
    );
    let drawn = run(
        &mut session,
        "roof.create",
        json!({"outline": OUTLINE, "height": 2500, "spacing": 1000}),
    );
    let ObjectRef::Element(rafter) = drawn.created[0] else {
        panic!("{drawn:?}");
    };
    let chimney = json!({"at": [2000, 82_400, 3000], "kind": "chimney"});
    run(&mut session, "roof.opening", chimney);
    let dormer = json!({"side": 3, "position": 100, "width": 1000, "height": 400, "pitch": 0.15});
    run(&mut session, "roof.dormer", dormer);
    let joint = json!({"side": 1, "position": 1000});
    run(&mut session, "roof.joint", joint);
    // Roof 3 ends at roof 2.
    for outline in [
        [
            [0, 120_000, 0],
            [6000, 120_000, 0],
            [6000, 125_000, 0],
            [0, 125_000, 0],
        ],
        [
            [2000, 117_000, 0],
            [4000, 117_000, 0],
            [4000, 120_000, 0],
            [2000, 120_000, 0],
        ],
    ] {
        let roof = json!({"outline": outline, "height": 2500, "spacing": 1000});
        run(&mut session, "roof.create", roof);
    }
    run(&mut session, "roof.join", json!({"roof": 3, "main": 2}));
    let drawn = run(&mut session, "floor.create", json!({"outline": FLOOR}));
    let ObjectRef::Element(joist) = drawn.created[0] else {
        panic!("{drawn:?}");
    };
    // The studs of wall 2 are under the edge of the floor.
    let under = json!({"start": [0, 90_160, 0], "end": [4000, 90_160, 0], "build_up": "frame"});
    run(&mut session, "wall.create", under);
    let window = json!({"wall": 2, "position": 1500});
    run(&mut session, "windows.create", window);
    let constructions = session.constructions();
    let window = constructions.iter().find(|c| c.kind == "windows").unwrap();
    let window = window.elements[0];
    let chimney = json!({"at": [2000, 92_500, 2500], "kind": "chimney"});
    run(&mut session, "floor.opening", chimney);
    let girder = json!({"from": [0, 91_500, 0]});
    run(&mut session, "floor.girder", girder);
    let joint = json!({"floor": 1, "position": 3000});
    run(&mut session, "floor.joint", joint);
    let next = json!({"origin": [0, 5500, 0], "length": 1000, "width": 500});
    let beside = made(&run(&mut session, "panel.create", next), "element");
    let sill = beam(
        &mut session,
        [0.0, 120_000.0, 0.0],
        [0.0, 122_000.0, 0.0],
        140.0,
        140.0,
    );
    let foot = [-140.0, 121_000.0, 140.0];
    let on_foot = beam(&mut session, foot, [foot[0], foot[1], 1140.0], 140.0, 140.0);
    let tenon = json!({"guest": on_foot, "host": sill, "width": 100});
    run(&mut session, "joint.tenon", tenon);
    let up = json!({"start": [0, 110_000, 0], "to": [4000, 110_000, 0], "height": 2700});
    let drawn = run(&mut session, "stair.create", up);
    let ObjectRef::Element(string) = drawn.created[0] else {
        panic!("{drawn:?}");
    };
    let line = json!([[0, 131_000, 0], [4000, 131_000, 0], [4000, 134_000, 0]]);
    let drawn = run(&mut session, "railing.create", json!({"line": line}));
    let ObjectRef::Element(rail) = drawn.created[0] else {
        panic!("{drawn:?}");
    };
    let frame = json!({"points": [[0, 170_000, 0], [4000, 170_000, 0]], "infill": "Lehmstein"});
    let drawn = run(&mut session, "timberwall.create", frame);
    let ObjectRef::Element(timberwall) = drawn.created[0] else {
        panic!("{drawn:?}");
    };
    let gap = json!({"position": 1500, "timberwall": 1});
    run(&mut session, "timberwall.opening", gap);
    let called = json!({"elements": [truss.tie], "name": "Zerrbalken"});
    run(&mut session, "edit.attributes", called);
    let storey = json!({"elements": [truss.tie, panel], "name": "EG"});
    run(&mut session, "storey.name", storey);
    let walls = constructions.iter().find(|c| c.kind == "walls").unwrap();
    let storey = json!({"elements": [walls.elements[0]], "name": "OG"});
    run(&mut session, "storey.name", storey);
    // A detail of the group that is drawn, at a sample whose window has the number 3.
    let sample = json!({"name": "D", "situation": "window", "at": [0, 140_000, 0]});
    run(&mut session, "detail.sample", sample);
    let drawn = json!({"name": "D", "detail": "S", "usual": false});
    run(&mut session, "detail.draw", drawn);
    // A room, last of all, so that the walls above keep their numbers.
    let corners = [[0, 130_000], [4000, 130_000], [4000, 133_000], [0, 133_000]];
    for (start, end) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        let wall = json!({"start": [start[0], start[1], 0], "end": [end[0], end[1], 0]});
        run(&mut session, "wall.create", wall);
    }
    // One with insulation, for the list of it.
    let filled = json!({"start": [0, 170_000, 0], "end": [4000, 170_000, 0],
        "layers": "ständer 120 C24 + Mineralwolle"});
    let drawn = run(&mut session, "wall.create", filled);
    let ObjectRef::Element(plate_of_filled) = drawn.created[0] else {
        panic!("{drawn:?}");
    };
    let storey = json!({"elements": [plate_of_filled], "name": "OG"});
    run(&mut session, "storey.name", storey);
    let carport = json!({"start": [0, 150_000, 0], "to": [6000, 154_000, 0]});
    let drawn = run(&mut session, "canopy.create", carport);
    let ObjectRef::Element(purlin) = drawn.created[0] else {
        panic!("{drawn:?}");
    };
    run(&mut session, "load.plan", json!({}));
    // For every command that takes one, a preset "P" that says nothing `base` does not say.
    for spec in frato_session::SPECS.iter().filter(|s| takes_preset(s.id)) {
        let measure = match spec.id {
            "beam.create" | "panel.create" => json!({"width": 70}),
            "joint.end_cut" => json!({"turn": 0.2}),
            "joint.birdsmouth" => json!({"depth": 70}),
            "joint.drill" => json!({"diameter": 24}),
            "joint.recess" => json!({"depth": 25}),
            "joint.chamfer" => json!({"size": 15}),
            "joint.head" => json!({"depth": 25}),
            "joint.edge_profile" => json!({"size": 15}),
            "joint.brace" => json!({"leg": 650}),
            "joint.step" => json!({"gap": 3}),
            "joint.hanger" => json!({"depth": 70}),
            "joint.bracket" => json!({"width": 60}),
            "joint.tenon" => json!({"play": 3}),
            "fastener.create" => json!({"hole": 14}),
            "wall.create" => json!({"base": 7}),
            "wall.opening" => json!({"width": 810}),
            "windows.create" => json!({"depth": 80}),
            "windows.fit" => json!({"gap_sides": 11}),
            "windows.outside" | "windows.inside" => json!({"cover": 12}),
            "wall.frame" | "roof.frame" | "floor.frame" => json!({"spacing": 610}),
            "floor.create" => json!({"spacing": 700}),
            "floor.opening" | "roof.opening" => json!({"clear": 60}),
            "floor.girder" => json!({"spacing": 2900}),
            "roof.dormer" => json!({"overhang": 210}),
            "roof.create" => json!({"overhang": 510}),
            "roof.layers" => json!({"build_up": "insulated", "gauge": 330}),
            "stair.create" => json!({"width": 950}),
            "timberwall.create" => json!({"brace_gap": 90}),
            "stair.parts" => json!({"nosing": 50}),
            "canopy.create" => json!({"leg": 550}),
            "railing.create" => json!({"inset": 40}),
            "edit.inherit" => json!({"by": ["name", "group"]}),
            _ => json!({"clearance": 3}),
        };
        run(
            &mut session,
            "preset.save",
            json!({"kind": spec.id, "name": "P", "params": measure}),
        );
    }
    // A plan that is kept, with something moved and something hidden on it.
    let own = json!({"elements": [truss.tie, truss.post], "views": ["front", "top"], "bores": true, "name": "Own"});
    run(&mut session, "drawing.new", own);
    let hide = json!({"things": ["front/overall/width"]});
    run(&mut session, "drawing.hide", hide);
    let shift = json!({"things": ["front/overall/height"], "right": 2});
    run(&mut session, "drawing.move", shift);
    let chain = json!({"view": "front", "points": [[-1000, 0, 0], [0, 0, 0], [1000, 0, 0]],
        "through": [0, 0, -500], "along": "level"});
    run(&mut session, "drawing.dimension", chain);
    let face = json!({"points": [[-1000, 0, 0], [1000, 0, 0], [1000, 0, 900], [-1000, 0, 900]],
        "view": "front"});
    run(&mut session, "drawing.area", face);
    let symbol = json!({"name": "S", "things": ["own/2"]});
    run(&mut session, "drawing.symbol_save", symbol);
    let post = json!({"elements": [truss.post]});
    run(&mut session, "clipboard.copy", post);
    let (mut part, _) = Fake::session();
    beam(&mut part, [0.0, 0.0, 0.0], [1000.0, 0.0, 0.0], 80.0, 80.0);
    let path = dir.join("part.frato");
    run(&mut part, "file.save", json!({ "path": path }));
    let folder = dir.join("catalogue");
    session.set_catalog_folder(Some(folder));
    let post = json!({"name": "P", "group": "G", "elements": [truss.post], "replace": true});
    run(&mut session, "catalog.save", post);
    run(
        &mut session,
        "file.save",
        json!({"path": dir.join("x.frato")}),
    );
    run(
        &mut session,
        "file.export_ifc",
        json!({"path": dir.join("base.ifc")}),
    );
    std::fs::write(dir.join("base.step"), "whatever").unwrap();
    run(
        &mut session,
        "file.export_btlx",
        json!({"path": dir.join("base.btlx")}),
    );
    // Something to redo, with the saved state current again.
    beam(
        &mut session,
        [0.0, 0.0, 20_000.0],
        [1000.0, 0.0, 20_000.0],
        80.0,
        80.0,
    );
    run(&mut session, "edit.undo", json!({}));
    let ids = Ids {
        tie: truss.tie,
        left: truss.left,
        right: truss.right,
        post: truss.post,
        panel,
        side_by_side: [panel, beside],
        on_sill: [on_foot, sill],
        steel,
        joint: truss.joints[0],
        tenon: truss.joints[3],
        framing,
        timberwall,
        weld,
        across,
        plate,
        rafter,
        joist,
        string,
        purlin,
        rail,
        window,
    };
    (session, ids)
}

/// A valid set of parameters for every command, with every parameter given.
fn selection_base(name: &str) -> Option<Value> {
    match name {
        "filter" => Some(json!({"filter":"kind=timber"})),
        "rounds" => Some(json!({"rounds":{"items":[{"how":"add","where":{"kind":["timber"]}}]}})),
        _ => None,
    }
}

fn base(id: &str, ids: &Ids, dir: &Path) -> Value {
    let x = dir.join("x.frato");
    let mut params = match id {
        "file.new" => json!({"discard": true, "catalog":"Offer"}),
        "measure.angle" => {
            json!({"at": [0, 0, 0], "first": [1, 0, 0], "second": [0, 1, 0], "plane": "z"})
        }
        "file.open" => json!({"path": x, "discard": true}),
        "file.save" => json!({"path": dir.join("y.frato")}),
        "edit.undo" | "edit.redo" => json!({}),
        "list.number" => {
            json!({"purpose": "production", "start": 1, "keep": true, "by": "assembly",
            "block": 100, "parts": "visible", "storey": "EG", "view": "All", "single": true, "gapless": false})
        }
        "model.check" => json!({"elements": [ids.tie], "find": ["overlap", "double"],
            "limit": 1.0, "shortest": 50, "select": false}),
        "list.check" => json!({"elements": [ids.tie], "purpose": "production"}),
        "list.assign" => json!({"elements": [ids.tie, ids.post], "mode": "count", "number": 5,
            "step": 2, "from": ids.tie, "force": false, "purpose": "production", "by": 10, "last": 99,
            "start": [-9000, 0, 0], "end": [9000, 0, 0], "seen": [0, 1, 0]}),
        "edit.select" => {
            json!({"elements": [ids.tie], "mode": "add", "storey": "EG", "name": "zerr"})
        }
        "edit.delete" => json!({"elements": [ids.panel]}),
        "edit.attributes" => json!({"elements": [ids.tie], "name": "n", "group": "g",
            "subgroup": "s", "material": "m", "colour": "rot", "comment": "c", "auxiliary": false,
            "bought": false, "section": "120x200", "length": 3000, "width": 120, "height": 200,
            "at": [0, 0, 0]}),
        "edit.show" => {
            json!({"elements": [ids.tie], "mode": "hide", "storey": "EG", "by": "kind", "value": "beam"})
        }
        "beam.create" => json!({"start": [0, 0, 9000], "end": [1000, 0, 9000], "width": 50,
            "height": 60, "up": [0, 0, 1], "name": "n", "material": "m", "colour": "#a0522d", "pitch": 0.1,
            "like": ids.tie}),
        "beam.round" => json!({"start": [0, 0, 9000], "end": [1000, 0, 9000], "diameter": 90,
            "name": "n", "material": "m", "colour": "#a0522d"}),
        "beam.steel" => json!({"start": [0, 0, 9000], "end": [1000, 0, 9000], "profile": "HEB 160",
            "up": [0, 0, 1], "name": "n", "material": "m", "colour": "#a0522d"}),
        "modify.profile" => json!({"elements": [ids.steel], "profile": "IPE 200", "keep": "top"}),
        "panel.create" => json!({"origin": [0, 0, 9000], "length": 100, "width": 100,
            "thickness": 18, "name": "n", "material": "m", "colour": "#a0522d", "like": ids.panel}),
        "modify.move" => json!({"elements": [ids.panel], "way": "distance", "along": "x",
            "distance": 10, "axes_of": ids.tie, "take_along": false}),
        "modify.section" => json!({"elements": [ids.tie, ids.panel], "width": 130, "height": 210,
            "diameter": 100, "thickness": 20, "keep": "axis"}),
        "modify.convert" => json!({"elements": [ids.panel], "to": "beam"}),
        "modify.stretch" => json!({"elements": [ids.panel], "way": "box", "along": "y",
            "distance": 100, "axes_of": ids.tie, "corner": [-1000, 4000, 0], "opposite": [2000, 7000, 0], "keep": "ridge",
            "take_along": true}),
        "modify.copy" => json!({"elements": [ids.panel], "way": "distance", "along": "y",
            "distance": 1000, "count": 2, "axes_of": ids.tie}),
        "modify.transfer" => {
            json!({"elements": [ids.panel], "from": ids.tie, "to": [ids.post], "end": "middle"})
        }
        "modify.divide" => json!({"elements": [ids.panel], "along": "l", "axes_of": ids.tie,
            "distance": 1000, "parts": 4, "last": true}),
        "panel.rectangle" => {
            json!({"first": [0, 0, 9000], "second": [100, 0, 9000], "third": [0, 60, 9080],
            "thickness": 18, "name": "n", "material": "m", "colour": "#a0522d"})
        }
        "panel.outline" => {
            json!({"points": [[0, 0, 9000], [100, 0, 9000], [100, 100, 9000], [0, 100, 9000]],
            "holes": [[[10, 10, 9000], [20, 10, 9000], [20, 20, 9000]]], "thickness": 18,
            "name": "n", "material": "m", "colour": "#a0522d"})
        }
        "edit.select_like" => {
            json!({"elements": [ids.tie], "by": ["kind", "section"], "field": "k"})
        }
        "edit.inherit" => {
            json!({"from": ids.tie, "elements": [ids.post], "by": ["name", "section"]})
        }
        "modify.rotate" => json!({"elements": [ids.panel], "about": "l", "axes_of": ids.tie,
            "centre": [0, 0, 0], "angle": 0.5}),
        "modify.roll" => json!({"elements": [ids.tie, ids.panel], "angle": 0.5, "keep": "axis",
            "centre": [0, 0, 0]}),
        "modify.align" => {
            json!({"elements": [ids.tie, ids.panel], "side": "back", "with": ids.post,
            "place": "against", "distance": 5})
        }
        "modify.length" => {
            json!({"elements": [ids.tie], "end": "end", "by": 0.0, "visible": false})
        }
        "modify.reach" => json!({"elements": [ids.tie], "face": [1, 0, 0], "point": [9000, 0, 0]}),
        "modify.axes" => json!({"elements": [ids.tie], "rule": "wall"}),
        "joint.end_cut" => json!({"element": ids.post, "end": "end", "tilt": 0.2, "turn": 0.1}),
        "modify.mirror" => json!({"elements": [ids.panel], "along": "h", "axes_of": ids.tie,
            "point": [0, 0, 0], "copy": true}),
        "modify.split" => json!({"elements": [ids.tie], "point": [0, 0, 0], "normal": [1, 0, 0],
            "gap": 2}),
        "modify.cut_up" => json!({"elements": [ids.tie], "parts": 2, "kind": "cut", "gap": 2,
            "from": [-1000, 0, 0], "to": [1000, 0, 0], "ends": false}),
        "modify.merge" => json!({"elements": ids.weld}),
        "joint.plane_cut" => json!({"elements": [ids.tie], "point": [0, 0, 0],
            "normal": [1, 0, 0], "keep": [-1, 0, 0]}),
        "joint.notch" => json!({"hosts": [ids.tie], "guests": [ids.post], "clearance": 5}),
        "joint.recess" => json!({"elements": [ids.tie], "side": "top", "end": "end", "at": 700,
            "length": 90, "depth": 20, "corner": 30, "from": 10, "breadth": 40}),

        "joint.edge_profile" => {
            json!({"elements": [ids.tie], "edges": "bottom_back", "shape": "cove", "size": 12,
            "depth": 20, "from_start": 100, "from_end": 50})
        }
        "joint.chamfer" => json!({"elements": [ids.tie], "edges": "top_front", "size": 12,
            "angle": 0.7, "from_start": 100, "from_end": 50}),
        "joint.head" => json!({"elements": [ids.tie], "shape": "cove", "length": 60, "depth": 50,
            "end": "end", "side": "bottom"}),
        "joint.rebate" => {
            json!({"elements": ids.side_by_side, "width": 40, "depth": 8, "clearance": 1,
            "base": 1, "shift": 5, "swap": true})
        }
        "joint.tongue" => {
            json!({"elements": ids.side_by_side, "width": 60, "thickness": 10, "count": 1,
            "position": "top", "offset": 2, "clearance": 1, "inset": 5, "name": "n", "material": "m"})
        }
        "joint.brace" => json!({"elements": [ids.tie, ids.post], "leg": 600, "angle": 0.8,
            "width": 80, "height": 100, "sides": "both", "towards": [1, 0, 0], "measure": "axis",
            "tenon": 60, "thickness": 30, "play": 1, "tenon_direction": "square", "name": "n",
            "material": "m", "language": "en"}),
        "joint.pegs" => json!({"elements": ids.on_sill, "count": 1, "diameter": 12,
            "spacing": 40, "kind": "bore"}),
        "joint.trim" => json!({"guest": ids.post, "host": ids.tie, "near": [0, 0, 1000]}),
        "fastener.crossings" => json!({"elements": ids.across, "kind": "bolt",
            "diameter": 12, "length": 440, "direction": "plumb", "washers": "both",
            "head_depth": 1, "nut_depth": 1}),
        "joint.tenon" => json!({"guest": ids.post, "host": ids.tie, "thickness": 40, "width": 60,
            "length": 60, "play": 1, "tenon_direction": "square", "shape": "round",
            "radius": 10, "offset_y": 5, "offset_z": -5, "existing": "keep"}),
        "joint.step" => json!({"guest": ids.framing.strut, "host": ids.framing.sill,
            "kind": "double", "depth": 30, "heel_depth": 40, "gap": 1, "full_width": true}),
        "joint.dovetail" => json!({"guest": ids.framing.joist, "host": ids.framing.sill,
            "length": 28, "width": 60, "height": 100, "flank": 0.2, "clearance": 1,
            "entry": "top"}),
        "joint.hanger" => json!({"guest": ids.framing.joist, "host": ids.framing.sill, "width": 81,
            "height": 110, "depth": 75, "flange": 35, "sheet": 2.5, "flanges": "inside", "let_in": true,
            "nails_host": 12, "nails_guest": 8}),
        "joint.bracket" => {
            json!({"guest": ids.framing.joist, "host": ids.framing.sill, "side": "front",
            "leg_guest": 80, "leg_host": 70, "width": 60, "sheet": 3, "count": 2, "spacing": 70, "offset": 5,
            "both": true, "nails": 10})
        }
        "joint.splice" => json!({"first": ids.weld[0], "second": ids.weld[1], "kind": "hooked",
            "length": 400, "clearance": 1, "step": 40, "face_clearance": 2, "wedge": 30}),
        "joint.bridle" => {
            json!({"first": ids.left, "second": ids.right, "thickness": 25, "clearance": 1})
        }
        "joint.half_lap" => json!({"first": ids.left, "second": ids.right, "ratio": 0.5,
            "clearance": 1, "side_clearance": 2, "back_cut": 5}),
        "joint.birdsmouth" => json!({"rafter": ids.left, "purlin": ids.tie, "depth": 60}),
        "joint.ridge" => json!({"first": ids.left, "second": ids.right, "gap": 2}),
        "joint.drill" => json!({"elements": [ids.tie, ids.post], "start": [0, -100, 170],
            "direction": [0, 1, 0], "diameter": 20, "depth": 500}),
        "fastener.create" => json!({"start": [-1000, 0, 0], "direction": [0, 0, 1],
            "kind": "bolt", "diameter": 12, "length": 300, "count": 2, "spacing": 200, "rows": 2,
            "row_spacing": 30, "along": [1, 0, 0], "hole": 13, "thread_hole": 8, "washers": "both",
            "head_depth": 10, "head_diameter": 50, "nut_depth": 10, "nut_diameter": 50,
            "plate": 8, "plate_width": 300, "plate_depth": 100, "plate_at": 100, "slot_length": 60, "slot_in": "head", "slot_along": [1, 0, 0],
            "only_selected": false}),
        "list.hardware" => json!({"path": dir.join("h.csv")}),
        "list.sheathing_fasteners" => json!({"path": dir.join("f.csv")}),
        "list.element_screws" => json!({"path": dir.join("s.csv"), "group": "*", "storey": "EG",
            "view": "All", "parts": "visible", "language": "en"}),
        "joint.edit" => json!({"joint": ids.tenon, "params": {"thickness": 30}, "enabled": true}),
        "joint.delete" => json!({"joint": ids.joint}),
        "list.export" => {
            // No marks in this base: all visible work is new. Use the standard fallback layout.
            json!({"solid":"omit","state":"new","path": dir.join("l.xlsx"), "layout": "production", "group": "*",
            "own": "missing", "storey": "EG", "view": "All", "colour": true, "by_element": true,
            "by_assembly": true, "each": "storey", "parts": "visible", "language": "en"})
        }
        "list.cutting" => {
            json!({"stock": "6000 5x13000", "kerf": 4, "trim": 8, "trim_end": 6, "group": "*",
            "storey": "EG", "view": "All", "parts": "visible", "path": dir.join("c.csv"), "language": "de"})
        }
        "list.insulation" => {
            json!({"by": "bay", "roll": 1500, "overlap": 100, "oversize": 10, "waste": 10, "group": "*",
            "storey": "OG", "view": "All", "parts": "visible", "path": dir.join("i.csv"), "language": "de"})
        }
        "list.boards" => json!({"stock": "2500x1250 5x2800x1250", "kerf": 4, "group": "*",
            "storey": "EG", "view": "All", "parts": "visible", "path": dir.join("b.csv"), "language": "de"}),
        "file.export_step" => {
            json!({"path": dir.join("s.step"), "parts": "visible", "storey": "EG", "view": "All",
                "hardware": true, "auxiliary": true, "bores": false})
        }
        "file.export_ifc" => {
            json!({"path": dir.join("s.ifc"), "parts": "visible", "storey": "EG", "view": "All",
                "hardware": true, "auxiliary": true})
        }
        "file.export_mesh" => {
            json!({"path": dir.join("s.glb"), "scale": 50, "parts": "visible", "storey": "EG",
                "view": "All", "hardware": true, "auxiliary": true})
        }
        "file.export_btlx" => json!({"elements": [ids.tie, ids.plate], "path": dir.join("s.btlx"),
            "all": true, "material": "*", "name": "*", "element": "*", "language": "en"}),
        "sheet.renew" => json!({"path": dir.join("r.pdf"), "paper": "a1", "orientation": "auto"}),
        "sheet.part" => json!({"elements": [ids.tie, ids.post], "path": dir.join("s.pdf"),
            "paper": "a3", "orientation": "upright", "language": "en", "only_worked": true, "only_stale": false}),
        "sheet.plan" => json!({"elements": [ids.tie, ids.post], "path": dir.join("p.pdf"),
            "views": ["auto", "iso"], "section": {"at": [0, -60, 100], "toward": "front"},
            "depth": 500, "paper": "a2", "orientation": "auto", "layers": "framing", "hidden": true,
            "bores": true, "name": "n", "language": "en"}),
        "sheet.view" => json!({"path": dir.join("v.pdf"),
            "look": {"toward": [-1, -2, 1], "up": [0, 0, 1]}, "section": {"at": [0, 0, 100], "toward": "top"},
            "depth": 500, "paper": "a0", "orientation": "auto", "hidden": true, "name": "n", "language": "en"}),
        "sheet.plans" => {
            json!({"by": "assembly", "elements": [ids.tie, ids.post], "storey": "EG",
            "path": dir.join("q.pdf"), "views": ["truss"],
            "paper": "a3", "orientation": "landscape", "layers": "all", "hidden": false,
            "bores": true, "language": "en"})
        }
        "sheet.ground_plan" => {
            json!({"path": dir.join("g.pdf"), "storey": "OG", "cut": 1000, "stage":"change",
            "beams": true, "paper": "a1", "orientation": "auto", "units": "m", "language": "en"})
        }
        "sheet.permit" => {
            json!({"path": dir.join("b.pdf"), "views": ["elevations", "sections"], "scale": "50", "stage":"change",
            "paper": "a0", "orientation": "upright", "sheets": "single", "text": 2.5, "ground": -300, "walls": "built",
            "units": "m", "language": "en"})
        }
        "sheet.check" | "sheet.titles" | "sheet.logo_delete" => json!({}),
        "drawing.new" => json!({"elements": [ids.tie, ids.post], "views": ["auto", "iso"],
            "section": {"at": [0, -60, 100], "toward": "front"}, "depth": 500, "paper": "a2",
            "orientation": "auto", "layers": "framing", "hidden": true, "bores": true, "name": "n",
            "language": "en", "fasteners": "symbol", "fasteners_measured": "groups", "sheathing": "rows"}),
        "drawing.ground_plan" => {
            json!({"elements": [ids.tie], "storey": "OG", "cut": 1000, "stage":"change",
            "beams": true, "paper": "a1", "orientation": "auto", "units": "m", "language": "en"})
        }
        "drawing.keep" => json!({"plan": "Old", "paper": "a2", "orientation": "upright"}),
        "drawing.permit" => {
            json!({"name": "n", "views": ["elevations", "sections"], "scale": "50", "stage":"change",
            "paper": "a0", "orientation": "upright", "sheets": "single", "text": 2.5, "ground": -300,
            "walls": "built", "units": "m", "language": "en"})
        }
        "drawing.plan_set" => json!({"drawings": ["1"], "name": "n"}),
        "drawing.list" => json!({}),
        "drawing.things" => json!({"drawing": 1, "find": "front"}),
        "drawing.edit" => {
            json!({"drawing": 1, "scale": 20, "paper": "a2", "orientation": "upright",
            "arrange": true, "name": "n", "number": "7", "language": "en", "hidden": true, "round": 5, "unit": "cm",
            "fasteners": "symbol", "fasteners_measured": "groups", "sheathing": "rows"})
        }
        "drawing.copy" => json!({"drawing": 1, "name": "n"}),
        "drawing.delete" => json!({"drawing": 1}),
        "drawing.print" => json!({"path": dir.join("d.pdf"), "drawing": 1, "drawings": ["1"],
            "all": false}),
        "drawing.move" => json!({"drawing": 1, "things": ["front/overall/height"], "right": 3,
            "up": -2, "in_line": true}),
        "drawing.view_add" => {
            json!({"drawing": 1, "view": "section", "at": [0, -60, 100], "toward": [1, 0, 0],
            "depth": 500, "of": "front", "from": [0, 0, 0], "to": [100, 0, 100], "round": false,
            "saved": "V", "scale": 10, "name": "n", "layers": "framing", "selected": true,
            "elements": [ids.tie]})
        }
        "drawing.view_edit" => {
            json!({"drawing": 1, "view": "front", "name": "n", "scale": 7,
            "from": [-500, 0, -500], "to": [1500, 0, 900], "whole": false, "dimensions": "none",
            "numbers": false, "hidden": true, "hatching": false, "layers": "framing",
            "parts": "hide", "elements": [ids.tie]})
        }
        "drawing.view_delete" => json!({"drawing": 1, "view": "top"}),
        "drawing.arrange" => json!({"drawing": 1, "paper": "a2"}),
        "drawing.hide" => json!({"drawing": 1, "things": ["front/overall/height"]}),
        "drawing.show" => json!({"drawing": 1, "things": ["front/overall/width"]}),
        "drawing.reset" => json!({"drawing": 1, "things": ["front/overall/width"], "all": false,
            "lost": false}),
        "drawing.dimension" => json!({"drawing": 1, "view": "front",
            "points": [[-1000, 0, 0], [1000, 0, 0]], "through": [0, 0, -500], "kind": "chain",
            "along": "level", "show": "both", "before": "ca.", "after": "x", "round": 5, "unit": "cm"}),
        "drawing.angle" => json!({"drawing": 1, "view": "front",
            "points": [[-1000, 0, 0], [1000, 0, 100]], "through": [0, 0, 500], "against": "plumb",
            "before": "ca.", "after": "x"}),
        "drawing.diameter" => json!({"drawing": 1, "view": "front", "at": [0, 0, 170],
            "through": [300, 0, 400], "kind": "radius", "before": "ca.", "after": "x", "round": 5,
            "unit": "cm"}),
        "drawing.measure" => json!({"drawing": 1, "view": "front", "what": "heights"}),
        "drawing.level" => json!({"drawing": 1, "view": "front", "at": [0, 0, 1000],
            "through": [300, 0, 1000], "before": "ca.", "after": "x", "round": 5, "unit": "cm"}),
        "drawing.chain" => json!({"drawing": 1, "chain": "own/1", "add": [[500, 0, 0]],
            "drop": [[0, 0, 0]]}),
        "drawing.line" => json!({"drawing": 1, "view": "front", "on": "view", "closed": false,
            "points": [[-1000, 0, 0], [1000, 0, 0]], "arrows": "both", "like": "hidden", "pen": 0.5,
            "dash": "dotted"}),
        "drawing.shape" => json!({"drawing": 1, "view": "front", "on": "view", "form": "circle",
            "points": [[0, 0, 0], [300, 0, 0]], "arrows": "none", "like": "edge", "pen": 0.5,
            "dash": "dashed"}),
        "drawing.area" => json!({"drawing": 1, "view": "front", "on": "view",
            "points": [[0, 0, 100], [300, 0, 100], [0, 0, 400]], "fill": "cross",
            "spacing": 4, "slope": 0.5, "border": true, "like": "edge", "pen": 0.5, "dash": "full"}),
        "drawing.text" => json!({"drawing": 1, "view": "front", "on": "view", "at": [0, 0, 500],
            "text": "{Teil}", "height": 3, "bold": true, "side": "middle", "upright": true,
            "frame": true}),
        "drawing.note" => json!({"drawing": 1, "view": "front", "on": "view", "at": [0, 0, 500],
            "through": [300, 0, 700], "text": "{Teil}", "end": "dot", "height": 3, "bold": true,
            "frame": true}),
        "drawing.sign" => json!({"drawing": 1, "view": "front", "on": "view", "kind": "bolt",
            "at": [0, 0, -900], "to": [0, 0, -700], "diameter": 12, "text": "M12"}),
        "drawing.picture" => json!({"drawing": 1, "view": "front", "on": "view", "at": [0, 0, 0],
            "path": dir.join("logo.png"), "width": 400}),
        "drawing.group" => json!({"drawing": 1, "things": ["own/1", "own/2"], "apart": false}),
        "drawing.copy_things" => json!({"drawing": 1, "things": ["own/1"], "right": 5, "up": 5,
            "to": 1}),
        "drawing.order" => json!({"drawing": 1, "things": ["own/1"], "to": "front"}),
        "drawing.symbol_save" => json!({"drawing": 1, "name": "T", "things": ["own/2"],
            "remove": false}),
        "drawing.symbol_put" => json!({"drawing": 1, "view": "front", "on": "view", "name": "S",
            "at": [0, 0, 0]}),
        "drawing.set" => json!({"drawing": 1, "things": ["own/1"], "before": "ca.", "after": "x",
            "round": 10, "unit": "m", "show": "running", "kind": "chain", "along": "level",
            "through": [0, 0, -700], "point": 1, "to": [-900, 0, 0]}),
        "drawing.remove" => json!({"drawing": 1, "things": ["own/1"]}),
        "load.plan" => {
            json!({"elements": [ids.plate], "numbers": "1", "order": "1", "vehicle": "Trailer",
            "vehicles": "Trailer 13600x2480x1200 24000", "battens": 90, "frame": 500,
            "difference": 900, "keep": false})
        }
        "load.move" => json!({"element": 1, "load": 1, "side": "right", "place": 1}),
        "load.delete" => json!({"load": 1}),
        "load.sheets" => json!({"path": dir.join("loads.pdf"), "load": 1, "paper": "a4",
            "orientation": "landscape", "language": "en"}),
        "project.data" => json!({"name": "n", "number": "1", "client": "c", "site": "s",
            "drawn_by": "d", "checked_by": "k", "remark": "r", "lines": "Heading: text",
            "parcel": "f", "designer": "e", "north": "15"}),
        "project.change" => json!({"text": "t", "index": "B", "date": "2026-12-24"}),
        "project.change_delete" => json!({"index": "A"}),
        "sheet.firm" => json!({"name": "n", "address": "Street; Town"}),
        "sheet.logo" => json!({"path": dir.join("logo.svg")}),
        "sheet.setup" => json!({"title": "T", "punch": "left", "plans": "permit"}),
        "sheet.title" => json!({"name": "T", "from": "T", "part": "number 1, scale 2 @ 8",
            "plan": "name 1; scale 1 @ 7", "part_width": 120, "plan_width": 130,
            "permit": "site/parcel 1, scale 1 @ 20", "permit_width": 140, "new_name": "U", "use": true, "replace": true}),
        "sheet.title_delete" => json!({"name": "T"}),
        "file.export_titles" => json!({"path": dir.join("t.out.json"), "name": "T"}),
        "file.import_titles" => json!({"path": dir.join("t.json")}),
        "file.import_btlx" => json!({"path": dir.join("base.btlx"), "at": [0, 0, 0]}),
        "file.import_ifc" => json!({"path": dir.join("base.ifc")}),
        "file.import_step" => json!({"path": dir.join("base.step"), "at": [0, 0, 0]}),
        "file.import_cadwork" => json!({"path": made3d::write(dir), "at": [0, 0, 0]}),
        "assembly.create" => json!({"elements": [ids.panel, ids.framing.sill], "name": "n",
            "comment": "c", "joined": false}),
        "assembly.create_by" => {
            json!({"elements": [ids.framing.sill, ids.framing.strut], "by": "contact",
            "name": "n", "joined": false})
        }
        "assembly.add" => json!({"assembly": 1, "elements": [ids.framing.strut]}),
        "assembly.remove" => json!({"elements": [ids.tie]}),
        "assembly.dissolve" => json!({"assembly": 1, "elements": [ids.tie]}),
        "assembly.edit" => json!({"assembly": 1, "name": "n", "number": 900, "prefix": "B",
            "comment": "c", "joined": false}),
        "assembly.select" => json!({"assembly": 1, "elements": [ids.tie]}),
        "assembly.alike" => json!({"from": ids.across[0], "to": [ids.across[1]], "end": "start"}),
        "assembly.number" => json!({"start": 1, "renumber": true, "name": "*", "prefix": "B"}),
        "list.roof" => json!({"path": dir.join("r.csv"), "roof": 1, "language": "en"}),
        "list.windows" => json!({"path": dir.join("f.csv"), "storey": "EG", "language": "de"}),
        "list.u_value" => json!({"path": dir.join("u.csv"), "wall": 1, "floor": 1,
            "towards": "room", "flow": "down", "language": "en"}),
        "list.energy" => json!({"path": dir.join("heat.csv"), "language": "en"}),
        "list.envelope" => json!({"path": dir.join("e.csv"), "storey": "EG", "language": "en"}),
        "list.assemblies" => json!({"path": dir.join("a.csv")}),
        "edit.join" => json!({"elements": [ids.panel, ids.framing.sill]}),
        "edit.separate" => json!({"elements": [ids.right]}),
        "edit.join_mode" => json!({"on": false}),
        "view.save" => json!({"name": "V", "by": "material", "text": "m",
            "scene": {"camera": [1, 2, 3]}}),
        "view.sheathing" => json!({"show": "on"}),
        "view.labels" => json!({"text": "{number} {k}", "selected": true}),
        "view.save_each" => json!({"by": "name"}),
        "view.restore" => json!({"name": "W", "mode": "replace", "keep": "chosen"}),
        "view.rename" => json!({"name": "W", "to": "X"}),
        "view.delete" => json!({"name": "W"}),
        "aid.line" => json!({"from": [0, 0, 0], "to": [1000, 0, 0], "endless": true}),
        "aid.point" => json!({"at": [1, 2, 3]}),
        "aid.rectangle" => json!({"origin": [0, 0, 0], "along": [1000, 0, 0], "width": 500,
            "up": [0, 0, 1]}),
        "survey.outline" => json!({"sides": "5200; 4071; 5177; 3981",
            "diagonals": "1-3: 6555; 2-4: 6590", "inward": "0", "height": 2480, "build_up": "frame",
            "measured": "outside", "thickness": 200, "misfit": "keep", "at": [0, 400_000, 0],
            "direction": [1, 1, 0]}),
        "aid.grid" => json!({"x_distances": "6000; 2*4500", "y_distances": "3000",
            "origin": [0, 0, 0], "overhang": 500}),
        "aid.timber" => json!({"aid": 1, "width": 80, "height": 200, "axes": "A",
            "line": "top", "up": [0, 0, 1], "name": "n", "material": "m", "colour": "#a0522d",
            "like": ids.tie, "delete_aid": true}),
        "aid.dimension" => json!({"points": [[0, 0, 0], [1000, 0, 0]], "through": [0, 500, 0],
            "along": "x", "show": "both"}),
        "aid.delete" => json!({"aid": 1}),
        "aid.clear" => json!({}),
        "name.set" => json!({"pattern": "Sparren*", "role": "production", "ifc": "member",
            "lists": ["production", "order"], "colour": "#a0522d", "add_length": 50,
            "add_width": 5, "add_height": 5, "round_to": 100}),
        "name.delete" => json!({"pattern": "Zz*"}),
        "material.set" => json!({"name": "Zy", "name_de": "Zeh", "aliases": "Zx; Zw*",
            "kind": "sheet", "class": "C1", "density": 450.5,
            "lambda": 0.13, "mu": "20/50", "heat_capacity": 1600, "sd": "0,25/25", "sections": "60x120 80x160",
            "thicknesses": "12,5 15", "sheets": "2500x1250", "stock_lengths": "5000 13000", "price": 12,
            "unit": "m3", "clear_price": false, "colour": "#a0522d", "grain": "board",
            "source": "own"}),
        "material.delete" => json!({"name": "Zz", "kept": false}),
        "material.keep" => json!({"name": "Zz"}),
        "material.list" => json!({"shipped": true}),
        "file.export_materials" => json!({"path": dir.join("m.out.csv"), "language": "en"}),
        "file.import_materials" => json!({"path": dir.join("m.csv")}),
        "name.oversize" => json!({"elements": [ids.tie], "add_length": 20, "add_width": 0,
            "add_height": 0, "round_to": 50, "clear": false}),
        "field.set" => json!({"key": "Lieferant", "title_en": "Supplier", "title_de": "Lieferant",
            "kind": "text", "values": "", "fill": "{name} {k}"}),
        "field.value" => json!({"elements": [ids.tie], "key": "k", "value": "v"}),
        "field.delete" => json!({"key": "k"}),
        "wall.create" => json!({"start": [0, 70_000, 0], "end": [4000, 70_000, 0], "height": 2600,
            "core": 2, "build_up": "outer", "side": "left", "layers": "platte 15; ständer 160", "base": 5,
            "name": "n", "storey": "EG", "runs_through": true, "language": "de", "details": "D"}),
        "detail.choose" | "detail.delete" => json!({"name": "D"}),
        "detail.save" => json!({"name": "D", "elements": [ids.plate], "wall": 1, "new_name": "E",
            "note": "n", "layers": "platte 15; ständer 160", "inner_layers": "ständer 100"}),
        "detail.rule" => json!({"name": "D", "situation": "door", "detail": "T", "kings": 0,
            "jacks": 2, "lintel": "flat", "lintel_width": 80, "lintel_height": 200,
            "lintel_pieces": 2, "sill_thickness": 80, "cripples": false, "plate_through": true,
            "usual": true, "remove": false}),
        "detail.sample" => json!({"name": "D", "situation": "door", "detail": "T",
            "at": [0, 150_000, 0], "language": "de"}),
        "detail.draw" => json!({"name": "D", "situation": "window", "elements": [ids.plate],
            "opening": 3, "wall": 1, "detail": "N", "usual": false}),
        "detail.part" => json!({"name": "D", "situation": "window", "part": 1, "detail": "S",
            "along": "near", "up": "stretch", "across": "near", "repeat": "along", "every": 300,
            "new_name": "n", "remove": false}),
        "file.export_details" => json!({"path": dir.join("s.fratodetails"), "names": "D"}),
        "file.import_details" => json!({"path": dir.join("base.fratodetails")}),
        "building.mark" => json!({"mark":"existing","all":false,"elements":[ids.plate],
            "wall":1,"opening":1,"floor":1,"roof":1,"stair":1,"timberwall":1,"canopy":1,"railing":1}),
        "energy.set" => json!({"thermal_bridges": "0.12", "air_change": "0.6",
            "inside": "21", "outside": "-12", "volume": "240"}),
        "envelope.set" => {
            json!({"floor": 1, "u_value": "1.4", "mass": "500", "neighbour": "ground"})
        }
        "room.name" => json!({"room": 1, "name": "Bad"}),
        "storey.name" => json!({"elements": [ids.plate], "name": "EG"}),
        "house.settle" => json!({"wall": 1}),
        "wall.above" => json!({"elements": [ids.plate], "wall": 2, "height": 2600,
            "openings": true, "storey": "OG"}),
        "wall.opening" => json!({"at": [1500, 60_000, 0], "kind": "door", "width": 900,
            "height": 2000, "sill": 0, "measure": "middle", "position": 1100, "wall": 1,
            "opening": 1, "remove": false, "detail": "T"}),
        "wall.edit" => json!({"elements": [ids.plate], "wall": 1, "height": 2600,
            "core": 1, "build_up": "inner", "side": "left", "layers": "ständer 120", "base": 5, "name": "n",
            "start": [0, 60_100, 0], "end": [4000, 60_100, 0], "runs_through": false,
            "language": "en", "top": "level", "heights": " ", "level_plate": false, "roof": 1,
            "lift_above": true, "take_along": false, "details": "D", "start_detail": "none", "end_detail": "none"}),
        "wall.frame" => json!({"elements": [ids.plate], "wall": 1, "spacing": 600,
            "stud_width": 60, "stud_depth": 160, "grid_from": "line", "grid_line": 100,
            "plate_height": 60, "bottom_plate": true, "top_plates": 1, "end_studs": true,
            "king_studs": true, "jack_studs": true, "cripples": true, "lintel_width": 60,
            "lintel_height": 160, "lintel_flat": false, "lintel_pieces": 1, "sill_thickness": 60,
            "noggings": "1500", "noggings_at_joints": true, "corner_studs": true,
            "min_clear": 40, "too_close": "drop", "sheet_width": 1250, "sheet_length": 2500,
            "sheets_stand": true, "sheets_from": "line", "sheets_line": 10, "row_offset": 0,
            "smallest_strip": 0, "joints_on_studs": true, "batten_width": 60,
            "batten_spacing": 400, "counter_spacing": 600, "over_floor": true, "outer_below": 20,
            "storey_lap": 27, "storey_lap_on": "upper"}),
        "sheathing.fasten" => json!({"elements": [ids.panel], "layer": "1", "kind": "staple",
            "size": "1,8x50", "crown": 11, "edge": 150, "field": 300, "distance": "20", "rows": 2, "site": "70",
            "site_kind": "nail", "site_size": "2,1x50", "only": false}),
        "wall.divide" => json!({"elements": [ids.plate], "wall": 1, "longest": 2000,
            "heaviest": 500, "studs": 2, "gap": 10, "sheet_lap": 30, "sheet_lap_inside": 27, "plate_lap": 400,
            "windows": "site", "detail": "none", "remove": false}),
        "wall.screws" => json!({"elements": [ids.plate], "wall": 1, "situation": "corner",
            "screw": "8x110", "screw_head": "flange", "screw_spacing": 400, "screw_ends": 120,
            "screw_rows": 2, "screw_staggered": false, "screw_from": "other", "screw_bore": "both",
            "screw_made": "workshop", "follow": true, "joint": ids.tenon}),
        "wall.joint" => json!({"at": [2500, 60_000, 0], "wall": 1, "position": 2500, "joint": 1,
            "remove": false}),
        "wall.delete" => json!({"elements": [ids.plate], "wall": 1}),
        "windows.create" => json!({"at": [1400, 60_000, 1500], "width": 1000, "height": 1100,
            "sill": 950, "measure": "middle", "position": 1400, "wall": 1, "opening": 1,
            "all": false, "all_doors": false, "frame_width": 980, "frame_height": 1060, "depth": 78, "leaves": 1,
            "opens": "turn", "hinge": "right", "place": "middle", "material": "m", "remark": "r",
            "threshold": 20, "bars": "2x3", "bar_width": 25,
            "bar_kind": "glued", "glass": "g", "ug": 0.5, "uw": 0.8, "safety": true,
            "colour_outside": "c", "colour_inside": "c",
            "like": ids.window, "name": "n", "language": "de"}),
        "windows.edit" => json!({"elements": [ids.window], "windows": 2, "frame_width": 1180,
            "frame_height": 1150, "width": 1210, "height": 1200, "hold": "frame", "depth": 78,
            "leaves": 2, "opens": "tilt_turn", "hinge": "left", "material": "m", "remark": "r",
            "threshold": 0, "bars": "180/400", "bar_width": 30, "bar_kind": "dividing",
            "glass": "g", "ug": 0.5, "uw": 0.8, "safety": false, "colour_outside": "c",
            "colour_inside": "c",
            "name": "n", "language": "en"}),
        "windows.fit" => json!({"elements": [ids.window], "windows": 2, "gap_sides": 12,
            "gap_top": 12, "gap_bottom": 40, "place": "middle", "support": "rail",
            "support_length": 120, "surround": "yes", "surround_width": 60, "box_height": 200,
            "box_depth": 100, "box_place": "over_frame", "like": ids.window}),
        "windows.outside" => json!({"elements": [ids.window], "windows": 2, "cover": 25,
            "reveal": 18, "sill": 2, "slope": 0.1, "overhang": 30, "tuck": 15, "ends": "plain",
            "wedge": "no", "clear": 4, "sheets": 5, "facade": -5, "reveal_material": "m",
            "sill_material": "m", "by_wall": true, "like": ids.window}),
        "windows.inside" => json!({"elements": [ids.window], "windows": 2, "cover": 8,
            "reveal": 18, "sill": 20, "overhang": 30, "ears": 25, "sheets": 5, "lining": -5,
            "reveal_material": "m", "sill_material": "m", "by_wall": false,
            "like": ids.window}),
        "windows.delete" => json!({"elements": [ids.window], "windows": 2}),
        "roof.create" => {
            json!({"trimmer_joint": "none", "outline": OUTLINE, "elements": [ids.plate], "shape": "gable",
            "pitch": 0.7, "overhang": 400, "verge": 300, "height": 2600, "measure": "plate",
            "above_plate": 140, "rafter_width": 80, "rafter_height": 180, "spacing": 900,
            "plate_width": 140, "plate_height": 160, "middle_purlins": "50%", "ridge": "purlin",
            "ridge_width": 140, "ridge_height": 200,
            "gables": "2; 4", "gable_walls": "plate", "details": "D", "name": "n",
            "language": "de"})
        }
        "roof.edit" => json!({"elements": [ids.rafter], "roof": 1, "pitch": 0.7, "overhang": 400,
            "verge": 300, "height": 2600, "measure": "rafter", "above_plate": 140,
            "at": [2000, 80_000, 0], "side": 1, "kind": "eaves", "break_height": 400,
            "break_pitch": 0.4, "straight": false, "length": 4100, "width": 3100, "end": "both", "from_walls": false,
            "gable_walls": "roof", "details": "D", "name": "n", "language": "en"}),
        "roof.frame" => {
            json!({"trimmer_joint": "none", "elements": [ids.rafter], "roof": 1, "rafter_width": 80,
            "rafter_height": 200, "spacing": 900, "spacing_from": "left", "birdsmouth": 40,
            "eaves_cut": "plumb_level", "eaves_face": 80, "plate": true, "plate_width": 120,
            "plate_height": 100, "ridge": "purlin", "ridge_width": 120, "ridge_height": 200,
            "middle_purlins": "50%", "purlin_width": 100, "purlin_height": 160, "hip_width": 120,
            "hip_height": 240, "backed_hips": true, "valley_width": 120, "valley_height": 240,
            "tie": "pair", "every": 2, "bolts": 1, "setback": 20, "diameter": 12,
            "collar_ties": true, "collar_height": 3000, "collar_width": 60, "collar_depth": 140,
            "shortest": 200, "material": "C24", "timbers": true, "double": ["headers"]})
        }
        "roof.layers" => json!({"elements": [ids.rafter], "roof": 1, "build_up": "insulated",
            "above": "schalung 24; konterlattung 30; lattung 30", "between": "dämmung 160",
            "below": "lattung 30; platte 12.5", "gauge": 330, "first_batten": 300, "last_batten": 30,
            "batten_width": 48, "counter_width": 48, "batten_length": 4000, "batten_spacing": 400,
            "board_width": 140, "board_length": 4000, "sheet_width": 1250, "sheet_length": 2500,
            "sheets_along": true, "row_offset": 500, "smallest_strip": 80,
            "joints_on_rafters": false, "ceiling": "ridge"}),
        "roof.opening" => {
            json!({"trimmer_joint": "none", "from": [1800, 82_200, 0], "to": [2300, 82_600, 0],
            "at": [2000, 82_400, 0], "kind": "window", "length": 600, "width": 500, "clear": 10,
            "side": 3, "position": 1700, "up": 700, "opening": 1, "roof": 1, "remove": false})
        }
        "roof.dormer" => {
            json!({"trimmer_joint": "none", "from": [1300, 80_100, 0], "to": [2700, 80_100, 0],
            "at": [2000, 80_100, 0], "width": 1400, "height": 800, "pitch": 0.1, "overhang": 100,
            "kind": "gable", "side_overhang": 100,
            "side": 1, "position": 1300, "up": 700, "window": true, "window_width": 600,
            "window_height": 300, "sill": 120, "layers": "ständer 120; platte 15",
            "rafter_width": 60, "rafter_height": 120, "double": true, "dormer": 1, "roof": 1,
            "remove": false})
        }
        "roof.join" => json!({"elements": [ids.rafter], "thickness": 50, "width": 200, "roof": 3,
            "main": 2, "side": 3, "remove": false}),
        "roof.divide" => json!({"elements": [ids.rafter], "roof": 1, "widest": 1500,
            "longest": 6000, "heaviest": 800, "widths": "full", "rafters": "shared",
            "detail": "none", "remove": false}),
        "roof.joint" => json!({"at": [1000, 80_400, 0], "roof": 1, "side": 1, "position": 1000,
            "joint": 1, "rafters": "between", "alone": true, "remove": false}),
        "roof.delete" => json!({"elements": [ids.rafter], "roof": 1}),
        "floor.create" => {
            json!({"trimmer_joint": "none", "outline": FLOOR, "elements": [ids.plate], "height": 2600,
            "measure": "top", "edge": "inside", "rest": 80, "along": [0, 1, 0],
            "joist_width": 60, "joist_height": 200, "spacing": 600, "above": "platte 18",
            "lift_above": true, "lift_roof": true,
            "name": "n", "storey": "EG", "language": "de"})
        }
        "floor.opening" => {
            json!({"trimmer_joint": "none", "from": [1000, 92_000, 0], "to": [3000, 93_000, 0],
            "at": [2000, 92_500, 0], "kind": "stairs", "length": 2000, "width": 900, "clear": 10,
            "opening": 1, "floor": 1, "take_along": false, "remove": false})
        }
        "floor.girder" => json!({"from": [0, 91_300, 0], "to": [4000, 91_300, 0],
            "place": "under", "width": 140, "height": 260, "posts": true, "spacing": 2000,
            "post_width": 120, "post_depth": 140, "foot": 100, "material": "GL24h", "girder": 1,
            "floor": 1, "remove": false}),
        "floor.divide" => json!({"elements": [ids.joist], "floor": 1, "widest": 1500,
            "longest": 6000, "heaviest": 800, "widths": "full", "joists": "shared",
            "sheet_lap": 40, "remove": false}),
        "floor.joint" => json!({"at": [3000, 92_000, 0], "floor": 1, "position": 2900,
            "joint": 1, "remove": false}),
        "element.lift" => json!({"at": [3000, 92_000, 2600], "point": 1, "remove": true}),
        "floor.edit" => json!({"elements": [ids.joist], "floor": 1, "height": 2600,
            "measure": "top", "along": [0, 1, 0], "length": 5100, "width": 4100, "end": "both", "from_walls": false,
            "edge": "outside", "rest": 80, "lift_above": true, "name": "n", "language": "en"}),
        "floor.frame" => {
            json!({"trimmer_joint": "none", "elements": [ids.joist], "floor": 1, "joist_width": 60,
            "joist_height": 200, "spacing": 600, "spacing_from": "line", "line": [0, 91_000, 0],
            "edge_joists": true, "double": ["trimmers", "headers"], "header_width": 80,
            "joint": "tenon", "along_walls": "beside", "longest": 6000, "split": true, "rim": true,
            "joist_joint": "scarf", "overlap": 320, "joist_splice": "upright",
            "rim_width": 60, "blocking": ["ends", "rows"], "blocking_spacing": 1500,
            "blocking_width": 60, "below": "lattung 24; platte 12", "between": "dämmung 100", "batten_width": 50,
            "batten_spacing": 400,
            "min_clear": 40, "shortest": 200, "above": "platte 18; folie 1", "sheet_width": 625,
            "sheet_length": 2050, "sheets_along": false, "row_offset": 500, "smallest_strip": 80,
            "joints_on_joists": true, "material": "C24", "lift_above": true})
        }
        "floor.delete" => json!({"elements": [ids.joist], "floor": 1}),
        "stair.create" => json!({"start": [0, 120_000, 0], "to": [4000, 120_000, 2800],
            "height": 2700, "width": 900, "steps": 15, "going": 260, "side": "left",
            "risers": true, "railing": "left", "material": "C24", "name": "n", "language": "de",
            "form": "quarter_landing", "turn": "right", "first": 7, "gap": 200,
            "strings": "cut", "storey": "EG"}),
        "stair.edit" => json!({"elements": [ids.string], "stair": 1, "height": 2800,
            "width": 1000, "steps": 16, "going": 270, "by_rule": true,
            "start": [0, 111_000, 0], "to": [4000, 111_000, 2800], "side": "right",
            "form": "half_landing", "turn": "left", "first": 6, "gap": 180,
            "name": "n", "language": "en"}),
        "stair.parts" => json!({"elements": [ids.string], "stair": 1, "string_thickness": 60,
            "string_width": 320, "margin_above": 50, "margin_below": 30, "housing": 20,
            "tread_thickness": 40, "nosing": 30, "risers": true, "riser_thickness": 18,
            "groove": 8, "exit_tread": true, "exit_rest": 20, "material": "C24",
            "most_rise": 190, "least_rise": 150, "least_going": 240, "least_stride": 600,
            "most_stride": 640, "least_width": 850, "least_headroom": 2100, "ceiling": 250,
            "post": 120, "post_above": 900, "beam_width": 80, "beam_height": 180,
            "most_flight": 12, "least_inner": 90, "railing": "both", "rail_height": 950,
            "rail_width": 50, "rail_thickness": 45, "baluster": 25, "baluster_gap": 100, "strings": "cut", "rest": 120, "overhang": 30}),
        "stair.delete" => json!({"elements": [ids.string], "stair": 1}),
        "canopy.create" => json!({"stand": "free", "start": [0, 160_000, 0],
            "to": [6000, 164_000, 0], "angle": 0, "length": 6000, "depth": 4000, "height": 2300,
            "storey": "EG", "post_width": 120, "post_depth": 120,
            "purlin_width": 120, "purlin_height": 200, "ledger_width": 60, "ledger_height": 180,
            "rafter_width": 60, "rafter_height": 180, "brace_width": 80, "brace_height": 80,
            "edge": 30, "birdsmouth": 25, "tenon": 60, "tenon_thickness": 30, "tenon_direction": "flat", "gap": 50,
            "spacing": 700, "overhang": 650, "overhang_front": 300, "overhang_back": 200,
            "leg": 500, "fixing": "bolt", "diameter": 12, "posts": 3, "pitch": 0.1,
            "material": "C24", "name": "n", "language": "de"}),
        "canopy.edit" => json!({"elements": [ids.purlin], "canopy": 1, "stand": "free",
            "start": [0, 150_000, 0], "to": [6000, 155_000, 0], "angle": 0, "length": 6100,
            "depth": 5000, "height": 2400, "post_width": 120, "post_depth": 120,
            "purlin_width": 120, "purlin_height": 200, "ledger_width": 60, "ledger_height": 180,
            "rafter_width": 60, "rafter_height": 180, "brace_width": 80, "brace_height": 80,
            "edge": 30, "birdsmouth": 25, "tenon": 60, "tenon_thickness": 30, "tenon_direction": "flat", "gap": 50,
            "spacing": 700, "overhang": 650, "overhang_front": 300, "overhang_back": 200,
            "leg": 500, "fixing": "bolt", "diameter": 12, "posts": 3, "pitch": 0.1,
            "material": "C24", "name": "n", "language": "de"}),
        "canopy.delete" => json!({"elements": [ids.purlin], "canopy": 1}),
        "railing.create" => {
            json!({"line": [[0, 130_000, 0], [4000, 130_000, 0], [4000, 133_000, 0]],
            "gaps": "1000;1900", "side": "left", "closed": false, "rail_height": 950, "infill": "balusters",
            "inset": 30, "post": 90, "spacing": 1400, "rail_width": 70, "rail_thickness": 45, "longest": 5000,
            "lower_rail": 50, "lower_width": 45, "lower_gap": 70, "baluster": 25, "baluster_gap": 110,
            "board_width": 100, "board_thickness": 22, "board_gap": 15, "bar_height": 50, "bar_width": 25,
            "material": "C24", "name": "n", "storey": "EG", "language": "de"})
        }
        "railing.edit" => json!({"elements": [ids.rail], "railing": 1,
            "line": [[0, 131_000, 0], [4000, 131_000, 0], [4000, 134_000, 0]],
            "gaps": "1000;1900", "side": "left", "closed": false, "level": 100, "rail_height": 950, "infill": "boards",
            "inset": 30, "post": 90, "posts": 0, "rail_width": 70, "rail_thickness": 45, "longest": 5000,
            "lower_rail": 50, "lower_width": 45, "lower_gap": 70, "baluster": 25, "baluster_gap": 110,
            "board_width": 100, "board_thickness": 22, "board_gap": 15, "bar_height": 50, "bar_width": 25,
            "material": "C24", "name": "n", "language": "en"}),
        "railing.delete" => json!({"elements": [ids.rail], "railing": 1}),
        "timberwall.create" => json!({"points": [[0, 180_000, 0], [4000, 180_000, 0]],
            "closed": false, "inside": "left", "height": 2600, "rails": 1, "braces": "ends",
            "storey": "EG", "base": 10, "post_spacing": 1000,
            "rail_spacing": 1000, "brace_joint": "step", "door_sill": "through", "kind": "brace",
            "thickness": 120, "sill_height": 140, "plate_height": 140, "post_width": 120,
            "corner_width": 140, "rail_height": 100, "brace_width": 120, "brace_gap": 80,
            "tenon": 50, "tenon_thickness": 30, "tenon_direction": "flat", "pins": 18, "longest": 6000,
            "infill": "Lehmstein", "infill_thickness": 100, "infill_inset": 10,
            "material": "C24", "name": "n", "language": "de"}),
        "timberwall.edit" => json!({"elements": [ids.timberwall], "timberwall": 1,
            "points": [[0, 170_000, 0], [4000, 170_000, 0]], "closed": false, "inside": "left",
            "height": 2600, "rails": 1, "braces": "ends", "base": 10, "post_spacing": 1000, "side": 1, "length": 4100,
            "rail_spacing": 1000, "brace_joint": "step", "door_sill": "through", "kind": "brace",
            "thickness": 120, "sill_height": 140, "plate_height": 140, "post_width": 120,
            "corner_width": 140, "rail_height": 100, "brace_width": 120, "brace_gap": 80,
            "tenon": 50, "tenon_thickness": 30, "tenon_direction": "flat", "pins": 18, "longest": 6000,
            "infill": "Lehmstein", "infill_thickness": 100, "infill_inset": 10,
            "material": "C24", "name": "n", "language": "de"}),
        "timberwall.opening" => json!({"elements": [ids.timberwall], "timberwall": 1,
            "opening": 1, "side": 1, "position": 1600, "measure": "start", "kind": "window",
            "width": 900, "height": 1000, "sill": 850, "remove": false}),
        "timberwall.delete" => json!({"elements": [ids.timberwall], "timberwall": 1}),
        "construction.reset" => {
            json!({"elements": [ids.plate], "construction": 1, "rules": true})
        }
        "construction.dissolve" => {
            json!({"elements": [ids.plate], "construction": 1})
        }
        "file.import_dxf" => json!({"path": dir.join("plan.dxf"), "unit": "mm", "origin": "keep",
            "layers": "A-WALL; A-SLAB", "hidden": true, "texts": true, "height": -50,
            "plane": "wall", "plane_origin": [0, 0, 0], "plane_x": [1, 0, 0],
            "plane_y": [0, 0, 1], "name": "P", "encoding": "windows1252",
            "curve_tolerance": 0.5}),
        "plan.move" => json!({"plan": 1, "from": [0, 0, 0], "to": [10, 10, 0], "turn": 0.1}),
        "plan.edit" => json!({"plan": 1, "visible": true, "layers": "A-WALL", "height": 50,
            "name": "n"}),
        "plan.delete" => json!({"plan": 1}),
        "plan.outline" => json!({"plan": 1, "layer": "A-SLAB", "at": [2500, 3000, 0],
            "thickness": 20, "join_tolerance": 1, "name": "n", "material": "m"}),
        "clipboard.copy" => json!({"elements": [ids.post], "base": [0, 0, 0]}),
        "clipboard.paste" => json!({"to": [0, 200_000, 0], "turn": 0.5, "base": [0, 0, 0]}),
        "file.insert" => json!({"path": dir.join("part.frato"), "to": [0, 200_000, 0], "turn": 0.5,
            "base": [0, 0, 0]}),
        "file.part" => json!({"base": [0, 0, 0], "remark": "r"}),
        "catalog.save" => json!({"name": "Q", "group": "G", "remark": "r", "elements": [ids.post],
            "base": [0, 0, 0], "replace": true}),
        "catalog.insert" => json!({"part": "G/P", "to": [0, 200_000, 0], "turn": 0.5,
            "base": [0, 0, 0]}),
        "catalog.edit" => json!({"part": "G/P", "name": "R", "group": "H", "remark": "r"}),
        "catalog.delete" => json!({"part": "G/P"}),
        "catalog.list" => json!({"search": "p","kind":"template","name":"Offer"}),
        "catalog.put_materials" => json!({"name":"Offer","revision":"inspection","prices":true}),
        "catalog.get_materials" => json!({"name":"Offer","prices":true}),
        "catalog.put_details" => json!({"name":"Offer","group":"D","revision":"inspection"}),
        "catalog.get_details" | "catalog.get_presets" => json!({"name":"Offer"}),
        "catalog.put_presets" | "catalog.put_template" => {
            json!({"name":"Offer","revision":"inspection"})
        }
        "catalog.folder" => json!({"path": dir}),
        "preset.save" => json!({"kind": "joint.tenon", "name": "Q", "params": {"play": 2}}),
        "list.layout" => json!({"name": "L", "from": "order", "columns": "name; length:m:2:L",
            "sort": "length down", "subtotals": "name", "only_names": "*", "only_groups": "*",
            "only_materials": "*", "only_sections": ["rect"], "merge": true, "total": true,
            "new_name": "L"}),
        "list.layout_delete" => json!({"name": "L"}),
        "list.layouts" => json!({}),
        "file.export_layouts" => json!({"path": dir.join("lists.json"), "name": "L"}),
        "file.import_layouts" => json!({"path": dir.join("lists-in.json")}),
        "file.export_presets" => json!({"path": dir.join("presets.json")}),
        "file.export_names" => json!({"path": dir.join("names.json")}),
        "file.import_names" => json!({"path": dir.join("names-in.json")}),
        "file.import_presets" => json!({"path": dir.join("presets-in.json")}),
        "preset.delete" => json!({"kind": "joint.tenon", "name": "P"}),
        other => panic!("no base for {other}"),
    };
    if takes_preset(id) {
        params["preset"] = json!("P");
    }
    params
}

fn takes_preset(id: &str) -> bool {
    let spec = frato_session::SPECS.iter().find(|s| s.id == id).unwrap();
    spec.params.iter().any(|p| p.name == "preset")
}

fn hostile(kind: &ParamKind, command: &str, name: &str) -> Vec<Value> {
    let mut values: Vec<Value> = vec![json!(null)];
    // A list with an empty list in it is a well-formed list of holes; the outline refuses it later.
    if !matches!(kind, ParamKind::PointLists) {
        values.push(json!([[]]));
    }
    // Valid for some kinds, so only wrong for the others.
    if !matches!(kind, ParamKind::Object | ParamKind::Text | ParamKind::Path) {
        values.push(json!({"a": 1}));
    }
    if !matches!(kind, ParamKind::Text | ParamKind::Path) {
        values.push(json!("bogus"));
    }
    if !matches!(kind, ParamKind::Flag) {
        values.push(json!(true));
    }
    match kind {
        ParamKind::Length => {
            values.extend([json!(1e300), json!(-1e300), json!([1.0])]);
            let negative_ok = matches!(
                (command, name),
                ("modify.length", "by")
                    | (
                        "modify.move"
                            | "modify.copy"
                            | "modify.stretch"
                            | "modify.divide"
                            | "modify.mirror"
                            | "modify.align",
                        "distance"
                    )
                    | ("modify.stretch", "change")
                    | ("joint.recess", "at" | "corner")
                    | ("joint.tenon", "offset_y" | "offset_z")
                    | ("joint.rebate", "shift")
                    | ("joint.bracket", "offset")
                    | (
                        "wall.create" | "wall.edit" | "timberwall.create" | "timberwall.edit",
                        "base"
                    )
                    | ("wall.frame", "grid_line" | "sheets_line" | "outer_below")
                    | ("roof.create" | "roof.edit", "height")
                    | ("floor.create" | "floor.edit", "height")
                    | ("floor.girder", "foot")
                    | ("sheet.permit" | "drawing.permit", "ground")
                    | ("drawing.move", "right" | "up")
                    | ("file.import_dxf" | "plan.edit", "height")
                    | ("windows.create" | "windows.fit", "setback")
                    | ("railing.create" | "railing.edit", "inset" | "level")
                    | (
                        "windows.outside" | "windows.inside",
                        "sheets" | "facade" | "lining"
                    )
            );
            let zero_ok = negative_ok
                || (command, name) == ("roof.frame", "setback")
                || matches!(command, "windows.outside" | "windows.inside")
                || matches!(
                    name,
                    "gap_sides" | "gap_top" | "gap_bottom" | "box_height" | "threshold"
                )
                || matches!(
                    name,
                    "play"
                        | "clearance"
                        | "gap"
                        | "kerf"
                        | "trim"
                        | "trim_end"
                        | "hole"
                        | "thread_hole"
                        | "overlap"
                        | "oversize"
                )
                || matches!(name, "head_depth" | "nut_depth")
                || matches!(name, "face_clearance" | "wedge")
                || matches!(name, "side_clearance" | "back_cut")
                || matches!(name, "add_length" | "add_width" | "add_height" | "round_to")
                || matches!(name, "position" | "sill" | "min_clear" | "row_offset")
                || matches!(
                    name,
                    "smallest_strip"
                        | "overhang"
                        | "side_overhang"
                        | "verge"
                        | "high_overhang"
                        | "shortest"
                )
                || matches!(command, "floor.opening" | "roof.opening") && name == "clear"
                || matches!(command, "roof.opening" | "roof.dormer") && name == "up"
                || (command, name) == ("joint.recess", "from")
                || command == "joint.chamfer" && name != "size"
                || command == "joint.edge_profile" && name.starts_with("from_")
                || (command, name) == ("detail.rule", "reach")
                || matches!((command, name), ("load.plan", "battens" | "frame"))
                || matches!(
                    (command, name),
                    ("roof.join", "thickness") | ("roof.layers", "last_batten")
                )
                || matches!(
                    name,
                    "longest"
                        | "widest"
                        | "sheet_lap"
                        | "sheet_lap_inside"
                        | "plate_lap"
                        | "storey_lap"
                )
                || (command, name) == ("joint.brace", "tenon")
                || command == "joint.tongue" && matches!(name, "offset" | "inset")
                || (command, name) == ("joint.rebate", "base")
                || matches!(
                    name,
                    "string_width" | "margin_above" | "margin_below" | "nosing"
                )
                || matches!(
                    name,
                    "groove"
                        | "exit_rest"
                        | "post_above"
                        | "baluster"
                        | "lower_rail"
                        | "lower_gap"
                        | "least_rise"
                        | "least_going"
                )
                || matches!(name, "least_stride" | "least_width")
                || matches!(command, "canopy.create" | "canopy.edit")
                    && matches!(
                        name,
                        "overhang_front" | "overhang_back" | "leg" | "tenon" | "edge"
                    )
                || matches!(name, "brace_gap" | "pins" | "infill_inset");
            if !negative_ok {
                values.push(json!(-1.0));
            }
            if !zero_ok {
                values.push(json!(0.0));
            }
            if !negative_ok {
                values.push(json!(1e8));
            }
        }
        ParamKind::Angle => {
            values.extend([json!(1e300), json!(1e4), json!([1.0])]);
            if matches!(command, "joint.end_cut" | "joint.dovetail" | "joint.brace") {
                values.push(json!(1.5));
                values.push(json!(-1.5));
            }
        }
        ParamKind::Amount => {
            values.extend([
                json!(1e300),
                json!("1.2.3"),
                json!("."),
                json!("1e3"),
                json!("-1"),
            ]);
            values.push(json!("9".repeat(400)));
        }
        ParamKind::Number => {
            values.extend([json!(1e300), json!(-1e300)]);
            if name == "ratio" {
                values.extend([json!(-0.1), json!(1.1)]);
            }
        }
        ParamKind::Counts => {
            let many: Vec<u32> = (1..=10_002).collect();
            values.extend([
                json!(0),
                json!(-1),
                json!(1.5),
                json!(1e300),
                json!([]),
                json!([0]),
                json!([1, "2"]),
                json!([[1]]),
                json!(many),
            ]);
        }
        ParamKind::Count | ParamKind::CountFromZero => {
            values.extend([
                json!(-1),
                json!(1.5),
                json!(10001),
                json!(1e300),
                json!([2]),
            ]);
            if *kind == ParamKind::Count {
                values.push(json!(0));
            }
        }
        ParamKind::Text
            if matches!(
                (command, name),
                ("roof.frame", "collar_height") | ("roof.layers", "ceiling")
            ) =>
        {
            values.extend([
                json!(1e300),
                json!("NaN"),
                json!("inf"),
                json!("wrong"),
                json!([]),
            ]);
        }
        ParamKind::Text => values.extend([
            json!(5),
            json!([]),
            json!("a\u{0}b"),
            json!("x".repeat(5000)),
        ]),
        ParamKind::Flag => values.extend([json!("true"), json!(1), json!(0), json!([])]),
        ParamKind::Choice(_) => values.extend([json!(""), json!(1), json!("Replace"), json!([])]),
        ParamKind::Point | ParamKind::Direction => {
            values.extend([
                json!([1]),
                json!([1, 2]),
                json!([1, 2, 3, 4]),
                json!([1e300, 0]),
                json!(["a", 1, 2]),
                json!([1e300, 0, 0]),
                json!([null, 0, 0]),
                json!([[], 0, 0]),
                json!({}),
            ]);
            if matches!(kind, ParamKind::Direction) {
                values.push(json!([0, 0, 0]));
                values.push(json!([0, 0, 1e-12]));
            }
        }
        ParamKind::Element | ParamKind::Joint => values.extend([
            json!(-1),
            json!(1.5),
            json!(99999),
            json!(1e300),
            json!([1]),
            json!(0),
        ]),
        ParamKind::Elements => values.extend([
            json!(5),
            json!([]),
            json!(["x"]),
            json!([99999]),
            json!([-1]),
            json!([1.5]),
            json!([null]),
            json!([1, 99999]),
            // Sheathing alone accepts exactly "all", not prefixes of it.
            json!(if command == "sheathing.fasten" {
                "all!"
            } else {
                "all"
            }),
        ]),
        ParamKind::Path => values.extend([
            json!(""),
            json!("   "),
            json!(5),
            json!([]),
            json!("a\u{0}b"),
            json!("x".repeat(5000)),
        ]),
        ParamKind::Object => values.extend([json!([]), json!(5), json!("x")]),
        ParamKind::Keys => values.extend([
            json!([]),
            json!([5]),
            json!([""]),
            json!(["a\u{0}b"]),
            json!(["x".repeat(201)]),
            json!(vec!["a/b"; 10_001]),
        ]),
        ParamKind::Points => values.extend([
            json!(5),
            json!([[1, 2]]),
            json!([[1, 2, 3], "x"]),
            json!([[1e300, 0, 0]]),
            json!([[null, 0, 0]]),
            json!((0..10_001).map(|_| json!([0, 0, 0])).collect::<Vec<_>>()),
        ]),
        ParamKind::PointLists => values.extend([
            json!(5),
            json!([5]),
            json!([[[1, 2]]]),
            json!([[[1e300, 0, 0]]]),
            json!([[1, 2, 3]]),
        ]),
        ParamKind::Choices(_) => values.extend([
            json!(5),
            json!(["bogus"]),
            json!([1]),
            json!("kind"),
            json!([["kind"]]),
        ]),
    }
    values
}

/// Small English words that no German text of the program has. Words in quotation marks
/// are names of parameters and commands, or what somebody typed, and are not looked at.
const ENGLISH: &[&str] = &[
    "the", "is", "are", "not", "must", "does", "cannot", "with", "and", "has", "have", "from",
    "this", "that", "of", "or", "be", "been", "needs", "can", "could", "at", "by", "but", "to",
    "none", "belongs", "found", "given", "give", "try", "again", "than", "which", "only", "each",
    "both", "any", "no", "nothing", "there", "was", "were", "did", "now", "first",
];

/// The names of all parameters and the keys of all choices: they stay as they are in German text.
fn technical_words() -> &'static std::collections::BTreeSet<String> {
    static WORDS: std::sync::OnceLock<std::collections::BTreeSet<String>> =
        std::sync::OnceLock::new();
    WORDS.get_or_init(|| {
        let mut words = std::collections::BTreeSet::new();
        for spec in frato_session::SPECS.iter() {
            words.insert(spec.id.to_lowercase());
            for param in spec.params {
                words.insert(param.name.to_lowercase());
                if let ParamKind::Choice(list) | ParamKind::Choices(list) = &param.kind {
                    words.extend(list.iter().map(|choice| choice.key.to_lowercase()));
                }
            }
        }
        words
    })
}

/// The German side of a failure, which must be German all through, down to the quotation marks.
fn assert_german(what: &str, german: &str) {
    let technical = technical_words();
    let mut quoted = false;
    let mut outside = String::new();
    for c in german.chars() {
        match c {
            '„' => quoted = true,
            '“' => quoted = false,
            _ if !quoted => outside.push(c),
            _ => {}
        }
    }
    assert!(
        !outside.contains(['"', '`', '\'']),
        "{what}: quotation marks are „…“ in German: {german}"
    );
    for word in outside.split(|c: char| !(c.is_alphabetic() || c == '_' || c == '.')) {
        assert!(
            technical.contains(&word.to_lowercase())
                || !ENGLISH.contains(&word.to_lowercase().as_str()),
            "{what}: the German text has the English word {word:?}: {german}"
        );
    }
    assert_ids(what, german);
}

fn german_of(error: &CommandError) -> Option<&str> {
    match error {
        CommandError::BadParameter { message, .. } => Some(&message.de),
        CommandError::NotAvailable(message) | CommandError::Refused(message) => Some(&message.de),
        CommandError::Unknown(_) => None,
    }
}

fn expect_bad(session: &mut Session, id: &str, params: Value, key: &str) {
    let before = session.document();
    match session.execute(id, &params) {
        Err(CommandError::BadParameter { name, message }) => {
            assert_eq!(name, key, "{id} {params}");
            assert!(
                !message.en.is_empty() && !message.de.is_empty(),
                "{id} {params}"
            );
            assert_german(&format!("{id} {params:.100}"), &message.de);
        }
        other => panic!("{id} {params:.200}: expected a bad parameter {key}, got {other:?}"),
    }
    let after = session.document();
    assert_eq!(before, after, "{id} {params:.200} changed the model");
}

/// The drawing as undo has to bring it back.
fn whole(session: &Session) -> String {
    let state = session.document();
    format!(
        "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
        drawn(session),
        session.joints(),
        session.constructions(),
        session.assemblies(),
        session.saved_views(),
        (state.path, state.modified, state.undo),
        session.selection()
    )
}

/// How many tests share the commands, side by side.
const SHARES: usize = 4;

#[test]
fn every_base_is_valid_1() {
    bases_are_valid(0);
}

#[test]
fn every_base_is_valid_2() {
    bases_are_valid(1);
}

#[test]
fn every_base_is_valid_3() {
    bases_are_valid(2);
}

#[test]
fn every_base_is_valid_4() {
    bases_are_valid(3);
}

fn bases_are_valid(share: usize) {
    let dir = tempfile::tempdir().unwrap();
    // Making the drawing takes most of the time. The next command gets the same one if the last one changed nothing or
    // undo takes all of it back; a preset, a file or a list is not taken back, and then there is a new one.
    let (mut kept, mut made) = (None, 0);
    for spec in frato_session::SPECS.iter().skip(share).step_by(SHARES) {
        // The program says "du": the polite forms of address are not in any text of a command.
        let texts = [spec.label.de, spec.help.de]
            .into_iter()
            .chain(spec.params.iter().map(|param| param.label.de));
        for text in texts {
            let polite = text
                .split(|c: char| !c.is_alphabetic())
                .find(|word| matches!(*word, "Ihrem" | "Ihrer" | "Ihren" | "Ihnen" | "Ihres"));
            assert!(
                polite.is_none(),
                "{}: say \"du\", not {polite:?}: {text}",
                spec.id
            );
        }
        let (mut session, ids, before) = kept.take().unwrap_or_else(|| {
            made += 1;
            let (session, ids) = prepared(dir.path());
            let before = whole(&session);
            (session, ids, before)
        });
        // The shared plan shows only two selected parts. The valid case for building dimensions
        // needs a whole elevation instead, without changing the plan for the other commands.
        if spec.id == "drawing.measure" {
            session = Fake::session().0;
            let carport = json!({"start":[0,0,0],"length":6000,"depth":5000,"height":2250});
            run(&mut session, "canopy.create", carport);
            run(
                &mut session,
                "drawing.new",
                json!({"views":["front"],"paper":"a2"}),
            );
        }
        // The same joint at the same place is refused, so the one that is there goes first.
        let mut steps = 0;
        for joint in session.joints() {
            if joint.edit_command == spec.id {
                run(&mut session, "joint.delete", json!({"joint": joint.id}));
                steps += 1;
            }
        }
        let revision = session.document().revision;
        if spec.id == "edit.select" {
            for key in ["filter", "rounds"] {
                let outcome = run(&mut session, spec.id, selection_base(key).unwrap());
                assert_all_ids(spec.id, &outcome);
            }
        }
        let mut params = base(spec.id, &ids, dir.path());
        // A valid revision must come from this session and this exact destination.
        let kind = spec
            .id
            .strip_prefix("catalog.put_")
            .or_else(|| spec.id.strip_prefix("catalog.get_"))
            .or_else(|| (spec.id == "file.new").then_some("template"));
        let profile = kind.map(|_| tempfile::tempdir_in(dir.path()).unwrap());
        if let Some((kind, profile)) = kind.zip(profile.as_ref()) {
            let root = profile.path().join("catalogue");
            session.set_catalog_folder(Some(root));
            session.set_material_file(Some(profile.path().join("settings.json")));
            std::fs::copy(
                dir.path().join("base.fratodetails"),
                profile.path().join("D.fratodetails"),
            )
            .unwrap();
            session.set_detail_folder(Some(profile.path().to_owned()));
            run(&mut session, "material.keep", json!({"name":"Zz"}));
            let mut offer = json!({"name":"Offer"});
            if kind == "details" {
                offer["group"] = json!("D");
            }
            run(&mut session, &format!("catalog.put_{kind}"), offer);
            if params.get("revision").is_some() {
                let read = run(
                    &mut session,
                    "catalog.list",
                    json!({"kind":kind,"name":"Offer"}),
                );
                params["revision"] = read.value["revision"].clone();
            }
        }
        if matches!(spec.id, "floor.create" | "floor.edit") {
            // Validate both alternatives to a single height, each on the same drawing.
            for survey in [json!({"points":FLOOR}), json!({"heights":"2600","room":1})] {
                let mut measured = params.clone();
                let fields = measured.as_object_mut().unwrap();
                fields.remove("height");
                fields.extend(survey.as_object().unwrap().clone());
                run(&mut session, spec.id, measured);
                run(&mut session, "edit.undo", json!({}));
            }
        }
        // Every parameter of the spec is in the base, so that the hostile tests below hit the key
        // they mean.
        for param in spec.params {
            // Move and copy take a distance, or `by`, or `from` and `to`, or an axis and an angle; divide takes a distance or `from`
            // and `to`, and `parts` or `spacing`; mirror takes a direction or `normal`, and a point or a distance; the joints
            // take their pair or `elements`; a fastener takes `end` or `direction`; a length `by` or `to`; a stair takes `steps`
            // or `rise`, and `going` or `run`, and winding steps `at` or `before` instead of `first`; a section
            // keeps something by its name or the side towards `at`; a notch takes its measures, `points` or
            // `planes`; a wall takes `base` or `on_floor`; a gable roof has no high side; a window takes `place` or
            // `setback`; a detail has the values of its situation, and a part of it `every` or `pieces`.
            let alternative = matches!(spec.id, "modify.move" | "modify.copy" | "modify.stretch")
                && matches!(
                    param.name,
                    "by" | "from" | "to" | "stop_short" | "about" | "centre" | "axis" | "angle"
                        | "facing"
                        | "towards"
                        | "onto"
                )
                || spec.id == "modify.stretch"
                    && matches!(param.name, "change" | "measure" | "end" | "stays" | "near")
                || spec.id == "modify.rotate"
                    && matches!(
                        param.name,
                        "from" | "to" | "axis" | "facing" | "towards" | "onto"
                    )
                || matches!(
                    (spec.id, param.name),
                    ("fastener.create", "end")
                        // One by its number, several, or all of a kind between timbers.
                        | ("joint.delete", "joints" | "elements" | "kind")
                        | ("joint.edit", "joints")
                        | ("modify.length", "to" | "length" | "near")
                        | ("modify.divide", "from" | "to")
                        | ("modify.mirror", "distance" | "normal")
                        | ("modify.section" | "modify.align", "at")
                        | ("joint.recess", "points" | "planes")
                        // Only on a line of a wall, floor or roof, see `line_ends.rs`; these timbers are loose.
                        | ("joint.recess" | "joint.drill" | "fastener.create", "tied")
                        | ("joint.recess" | "joint.chamfer", "tied_start" | "tied_end")
                        | ("wall.create" | "wall.edit", "on_floor")
                        | ("roof.frame", "tie_joint")
                        | ("roof.create" | "roof.edit", "high_overhang")
                        // The length and the width say it. When it is drawn it has all its corners.
                        | ("roof.edit" | "floor.edit", "outline")
                        // A survey replaces the single height, never accompanies it.
                        | ("floor.create" | "floor.edit", "heights" | "room" | "points")
                        | ("windows.create" | "windows.fit", "setback")
                        | ("detail.part", "pieces")
                        // The line says the order.
                        | ("list.assign", "along")
                        // The number of the opening or that of a window in it.
                        | ("wall.opening", "window")
                        // A point in the room instead of its number.
                        | ("room.name", "at")
                        // One target, and what a floor can have.
                        | (
                            "envelope.set",
                            "room" | "storey" | "wall" | "roof" | "opening" | "elements" | "heated"
                        )
                        // The roof here has no layers.
                        | ("list.u_value", "roof")
                        // Always refused: the number is that of the model.
                        | ("drawing.set", "value")
                        // Values of lines, faces, texts, signs and pictures; the thing here is a dimension.
                        | (
                            "drawing.set",
                            "like" | "pen" | "dash" | "arrows" | "fill" | "grey" | "spacing" | "slope"
                                | "border" | "text" | "height" | "bold" | "upright" | "side" | "frame"
                                | "end" | "size" | "width" | "sign" | "diameter"
                        )
                        // A bolt has a diameter instead.
                        | ("drawing.sign", "size")
                        // A hole in a face has no filling, and a hatching no grey.
                        | ("drawing.area", "into" | "grey")
                        // The sheets of single parts instead of a plan.
                        | ("drawing.new", "parts")
                        // One view, or the whole plan with its paper.
                        | ("drawing.edit", "view" | "things")
                        // A new set, that of a permit too; the others change one that is there.
                        | ("drawing.permit" | "drawing.print", "set")
                        | ("drawing.plan_set", "set" | "add" | "take" | "delete" | "plans" | "by_number" | "update")
                        // The view stands in line with no other, and in the plan it stays alone.
                        | ("drawing.view_edit", "in_line")
                )
                // One of them says it instead of the other.
                || matches!(spec.id, "timberwall.create" | "timberwall.edit")
                    && matches!(
                        param.name,
                        "to_floor" | "on_floor" | "posts" | "rail_heights" | "fields"
                    )
                || (spec.id, param.name) == ("timberwall.opening", "at")
                || matches!(spec.id, "stair.create" | "stair.edit")
                    && matches!(param.name, "rise" | "run" | "at" | "before")
                // One says it instead of the other, and what stands free has no wall.
                || matches!(spec.id, "canopy.create" | "canopy.edit")
                    && matches!(param.name, "top" | "at_house" | "post_spacing" | "wall")
                || (spec.id, param.name) == ("canopy.create", "elements")
                || matches!(spec.id, "railing.create" | "railing.edit")
                    && matches!(param.name, "stair" | "from_stair")
                || matches!((spec.id, param.name), ("railing.create", "posts") | ("railing.edit", "spacing"))
                || spec.id == "detail.rule"
                    && matches!(
                        param.name,
                        "runs"
                            | "studs"
                            | "gap"
                            | "base"
                            | "reach"
                            | "every"
                            | "pieces"
                            | "thickness"
                            | "material"
                            | "longest"
                            | "heaviest"
                            | "sheet_lap"
                            | "sheet_lap_inside"
                            | "plate_lap"
                            | "windows"
                            | "widest"
                            | "widths"
                            | "rafters"
                            | "screw"
                            | "screw_head"
                            | "screw_spacing"
                            | "screw_ends"
                            | "screw_rows"
                            | "screw_staggered"
                            | "screw_from"
                            | "screw_bore"
                            | "screw_made"
                            | "foot_batten"
                            | "foot_batten_longest"
                            | "foot_batten_on"
                            | "foot_batten_screw"
                            | "foot_batten_head"
                            | "foot_batten_spacing"
                            | "foot_batten_ends"
                    );
            let either = (matches!(spec.id, "modify.divide" | "modify.cut_up")
                && param.name == "spacing")
                // For bores and fasteners only, see `bores.rs`.
                || (spec.id == "joint.edit" && param.name == "add")
                // Instead of a corner and of a named plane, see `kernel/angles.rs`.
                || (spec.id == "measure.angle"
                    && matches!(param.name, "first_element" | "second_element" | "direction"))
                // A bolt has no head to choose.
                || (spec.id == "fastener.create" && param.name == "screw_head")
                || (spec.id == "modify.cut_up" && matches!(param.name, "length" | "clearance"))
                || (param.name == "elements"
                    && matches!(
                        spec.id,
                        "joint.trim"
                            | "joint.tenon"
                            | "joint.step"
                            | "joint.dovetail"
                            | "joint.hanger"
                            | "joint.bracket"
                            | "joint.splice"
                            | "joint.bridle"
                            | "joint.half_lap"
                            | "joint.birdsmouth"
                            | "joint.ridge"
                    ));
            if !(alternative
                || either
                || spec.id == "edit.select" && selection_base(param.name).is_some())
            {
                assert!(
                    params.get(param.name).is_some(),
                    "{} lacks {}",
                    spec.id,
                    param.name
                );
            }
        }
        if spec.id == "roof.opening" {
            // The base carries all keys for mutation. Run each placement method separately.
            let mut other = params.clone();
            for key in ["side", "position", "up"] {
                other.as_object_mut().unwrap().remove(key);
            }
            for keys in [&["at"][..], &["from", "to"][..]] {
                let mut one = other.clone();
                for key in keys {
                    one.as_object_mut().unwrap().remove(*key);
                }
                run(&mut session, spec.id, one);
                run(&mut session, "edit.undo", json!({}));
            }
            for key in ["from", "to", "at"] {
                params.as_object_mut().unwrap().remove(key);
            }
        }
        match session.execute(spec.id, &params) {
            Ok(outcome) => assert_all_ids(spec.id, &outcome),
            Err(error) => panic!("{} {params} failed: {error:?}", spec.id),
        }
        steps += usize::from(session.document().revision != revision);
        let undone = (0..steps).all(|_| session.execute("edit.undo", &json!({})).is_ok());
        if profile.is_none() && undone && whole(&session) == before {
            kept = Some((session, ids, before));
        }
    }
    eprintln!(
        "{made} drawings for a share of {} commands",
        frato_session::SPECS.len()
    );
}

#[test]
fn wrong_and_hostile_values_are_refused_naming_the_key() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, ids) = prepared(dir.path());
    let specs: Vec<_> = session.specs().to_vec();
    let mut tried = 0;
    let before = fingerprint(&session);
    for spec in &specs {
        let good = base(spec.id, &ids, dir.path());
        for param in spec.params {
            // A place without a height is one where something is that has a height already.
            let is_open = matches!(param.kind, ParamKind::Point)
                && matches!(param.fallback, Fallback::Optional)
                && param.name != "by";
            let values = hostile(&param.kind, spec.id, param.name);
            for value in values
                .into_iter()
                .filter(|value| !is_open || *value != json!([1, 2]))
                // No element here stands for every storey, whatever is selected.
                .filter(|value| {
                    !matches!(spec.id, "drawing.ground_plan" | "drawing.new") || *value != json!([])
                })
            {
                let mut params = if spec.id == "edit.select" {
                    selection_base(param.name).unwrap_or_else(|| good.clone())
                } else {
                    good.clone()
                };
                if matches!(spec.id, "floor.create" | "floor.edit")
                    && matches!(param.name, "heights" | "room" | "points")
                {
                    params.as_object_mut().unwrap().remove("height");
                    if param.name == "room" {
                        params["heights"] = json!("2600");
                    }
                }
                if (spec.id, param.name) == ("roof.frame", "tie_joint") {
                    for key in ["setback", "diameter", "bolts"] {
                        params.as_object_mut().unwrap().remove(key);
                    }
                    params["tie"] = json!("between");
                    params["tie_joint"] = json!("none");
                }
                params[param.name] = value;
                expect_bad(&mut session, spec.id, params, param.name);
                tried += 1;
            }
            // Left out: refused if required, so as not to guess.
            if matches!(param.fallback, Fallback::Required) {
                let mut params = good.clone();
                params.as_object_mut().unwrap().remove(param.name);
                expect_bad(&mut session, spec.id, params, param.name);
                tried += 1;
            }
        }
        // Unknown keys, also with a hostile name.
        for key in ["zzz", "Width", "elements ", "ä\u{7}x"] {
            if spec.params.iter().any(|p| p.name == key) {
                continue;
            }
            let mut params = good.clone();
            params[key] = json!(1);
            let shown: String = key
                .chars()
                .map(|c| if c.is_control() { '?' } else { c })
                .collect();
            expect_bad(&mut session, spec.id, params, &shown);
            tried += 1;
        }
        // Not an object.
        for params in [json!([1]), json!("x"), json!(3), json!(true)] {
            expect_bad(&mut session, spec.id, params, "params");
            tried += 1;
        }
        // Once for a command, because it writes the whole model down.
        assert_eq!(before, fingerprint(&session), "{}", spec.id);
    }
    let mut both = base("railing.edit", &ids, dir.path());
    both["spacing"] = json!(1400);
    expect_bad(&mut session, "railing.edit", both, "posts");
    assert_eq!(before, fingerprint(&session), "railing.edit");
    assert!(tried > 1000, "{tried}");
}

#[test]
fn blobs_that_are_nothing_like_parameters_do_not_crash_anything() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = prepared(dir.path());
    let mut deep = json!(1);
    for _ in 0..300 {
        deep = json!([deep]);
    }
    let blobs = vec![
        deep.clone(),
        json!({"elements": deep, "by": deep}),
        json!({"elements": (0..100_000).collect::<Vec<u64>>()}),
        json!({"path": "x".repeat(1 << 20)}),
        json!({"name": "x".repeat(1 << 20)}),
        json!(
            (0..2000)
                .map(|i| (format!("k{i}"), json!(i)))
                .collect::<serde_json::Map<_, _>>()
        ),
    ];
    let specs: Vec<_> = session.specs().to_vec();
    let before = fingerprint(&session);
    for spec in &specs {
        for blob in &blobs {
            let result = session.execute(spec.id, blob);
            assert!(result.is_err(), "{} accepted a blob", spec.id);
        }
        assert_eq!(before, fingerprint(&session), "{}", spec.id);
    }
    assert!(matches!(
        session.execute("nonsense.command", &json!({})),
        Err(CommandError::Unknown(_))
    ));
    assert!(matches!(
        session.available("nonsense"),
        Err(CommandError::Unknown(_))
    ));
}

#[test]
fn extreme_but_well_typed_values_end_in_a_refusal_not_a_crash() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, ids) = prepared(dir.path());
    let count = session.elements().len();
    let cases = [
        (
            "beam.create",
            json!({"start": [-1e9, -1e9, -1e9], "end": [1e9, 1e9, 1e9]}),
        ),
        (
            "beam.create",
            json!({"start": [0, 0, 0], "end": [1e-9, 0, 0]}),
        ),
        (
            "beam.create",
            json!({"start": [0, 0, 0], "end": [1000, 0, 0], "width": 1e7, "height": 1e7}),
        ),
        (
            "beam.round",
            json!({"start": [0, 0, 0], "end": [1e9, 0, 0], "diameter": 1e7}),
        ),
        (
            "panel.create",
            json!({"origin": [0, 0, 0], "length": 1e7, "width": 1e-300}),
        ),
        (
            "modify.move",
            json!({"elements": [ids.tie], "by": [1e9, 1e9, 1e9]}),
        ),
        (
            "modify.section",
            json!({"elements": [ids.tie, ids.post], "width": 1e7, "height": 1e-300}),
        ),
        (
            "modify.section",
            json!({"elements": [ids.tie, ids.plate], "width": 1e-3, "height": 1e5,
                "at": [1e9, -1e9, 1e9]}),
        ),
        (
            "modify.stretch",
            json!({"corner": [-1e9, -1e9, -1e9], "opposite": [1e9, 1e9, 1e9], "by": [1e9, 1e9, 1e9]}),
        ),
        (
            "modify.stretch",
            json!({"corner": [0, 0, 0], "opposite": [1e-3, 1e9, 1e-300], "by": [1e6, 1.0, 1e-9],
                "keep": "ridge"}),
        ),
        (
            "modify.stretch",
            json!({"elements": [ids.right, ids.plate, ids.rafter, ids.joist], "by": [-1e8, 1e7, 1e8]}),
        ),
        (
            "modify.stretch",
            json!({"elements": [ids.tie, ids.panel], "change": -1e9, "near": [1e9, -1e9, 1e-300]}),
        ),
        (
            "modify.stretch",
            json!({"elements": [ids.tie, ids.panel], "way": "width", "measure": 1e300}),
        ),
        (
            "modify.mirror",
            json!({"elements": [ids.tie, ids.panel], "along": "h", "distance": -1e9}),
        ),
        (
            "modify.divide",
            json!({"elements": [ids.tie], "along": "l", "distance": 1e9, "spacing": 1e-3}),
        ),
        (
            "modify.length",
            json!({"elements": [ids.tie], "end": "start", "by": -1e9}),
        ),
        (
            "modify.length",
            json!({"elements": [ids.tie, ids.rafter], "end": "end", "length": 1e9}),
        ),
        (
            "modify.length",
            json!({"elements": [ids.tie], "end": "start", "by": 1e9}),
        ),
        (
            "modify.copy",
            json!({"elements": [ids.tie], "by": [1e9, 0, 0], "count": 10000}),
        ),
        (
            "modify.rotate",
            json!({"elements": [ids.tie], "centre": [1e9, 0, 0], "axis": [1e-300, 0, 0], "angle": 1.0}),
        ),
        (
            "joint.drill",
            json!({"elements": [ids.tie], "start": [1e9, 0, 0], "direction": [1e-9, 0, 0], "diameter": 1e7}),
        ),
        (
            "joint.end_cut",
            json!({"element": ids.panel, "end": "start", "tilt": 0.1}),
        ),
        (
            "fastener.create",
            json!({"start": [0, 0, 0], "end": [1e9, 1e9, 1e9], "diameter": 1e-300}),
        ),
        (
            "fastener.create",
            json!({"start": [0, 0, 0], "direction": [0, 0, 1e-300], "count": 10000, "rows": 10000}),
        ),
        (
            "fastener.create",
            json!({"start": [0, 0, 0], "direction": [0, 0, 1], "diameter": 1e7, "plate": 1e7,
                "head_depth": 1e7, "nut_depth": 1e7}),
        ),
        (
            "fastener.create",
            json!({"start": [0, 0, 0], "direction": [0, 0, 1], "diameter": 900, "hole": 0.001,
                "count": 500, "spacing": 0.2}),
        ),
        (
            "wall.create",
            json!({"start": [0, 0, 0], "end": [0, 0, 5000]}),
        ),
        (
            "wall.create",
            json!({"start": [-1e9, 0, 1e9], "end": [1e9, 0, 0], "height": 1e7}),
        ),
        (
            "wall.create",
            json!({"start": [0, 0, 0], "end": [9e4, 0, 0], "height": 2e4,
                "layers": "ständer 160;".repeat(300)}),
        ),
        ("wall.frame", json!({"spacing": 1e-9, "stud_width": 1e-300})),
        (
            "wall.frame",
            json!({"sheet_width": 1e-3, "noggings": "1 ".repeat(2000)}),
        ),
        (
            "wall.edit",
            json!({"wall": 1, "heights": "0: 2500; 1e-300: 1e300; 5000: -1e9"}),
        ),
        (
            "wall.edit",
            json!({"wall": 1, "heights": "2500; 2600; ".repeat(1000), "level_plate": true}),
        ),
        ("wall.opening", json!({"wall": 1, "position": 1e7})),
        ("wall.opening", json!({"at": [1e9, 1e9, -1e9]})),
        (
            "windows.create",
            json!({"wall": 1, "position": 2500, "frame_width": 1e7, "frame_height": 1e-9}),
        ),
        (
            "windows.create",
            json!({"wall": 1, "position": 1e7, "leaves": 10000, "depth": 1e7}),
        ),
        (
            "windows.create",
            json!({"all": true, "width": 1e7, "sill": 1e7}),
        ),
        (
            "windows.edit",
            json!({"width": 1e-9, "height": 1e7, "leaves": 10000, "depth": 1e-300}),
        ),
        (
            "windows.fit",
            json!({"gap_sides": 1e7, "gap_top": 599.9, "setback": -1e9, "support_length": 1e7}),
        ),
        (
            "windows.fit",
            json!({"box_height": 1e7, "box_depth": 1e-9, "surround": "yes", "surround_width": 1e7}),
        ),
        (
            "windows.outside",
            json!({"cover": 1e7, "sheets": -1e9, "facade": 1e9, "slope": 1.57, "tuck": 1e7}),
        ),
        (
            "windows.inside",
            json!({"reveal": 1e7, "sill": 1e7, "overhang": 1e7, "ears": 1e7, "lining": -1e9}),
        ),
        (
            "roof.create",
            json!({"outline": [[-1e9, -1e9, 0], [1e9, -1e9, 0], [1e9, 1e9, 0]], "height": 1e9}),
        ),
        (
            "roof.create",
            json!({"outline": OUTLINE, "height": 2500, "spacing": 1e-9, "rafter_width": 1e-300}),
        ),
        (
            "roof.create",
            json!({"outline": OUTLINE, "height": 2500, "pitch": 1.57, "overhang": 1e7}),
        ),
        ("roof.edit", json!({"pitch": -3.0, "verge": 1e7})),
        (
            "roof.edit",
            json!({"side": 1, "break_height": 1e-9, "break_pitch": 1.5}),
        ),
        (
            "roof.frame",
            json!({"middle_purlins": "50% ".repeat(1000), "collar_height": -1e9}),
        ),
        (
            "floor.create",
            json!({"outline": [[-1e9, -1e9, 1e9], [1e9, -1e9, 1e9], [1e9, 1e9, 1e9]]}),
        ),
        (
            "floor.create",
            json!({"outline": [[0, 0, 1], [9e4, 0, 1], [9e4, 9e4, 1], [0, 9e4, 1]],
                "spacing": 90, "above": "platte 1;".repeat(300)}),
        ),
        (
            "floor.create",
            json!({"outline": FLOOR, "along": [0, 0, 1]}),
        ),
        (
            "floor.create",
            json!({"outline": [FLOOR[0], FLOOR[2], FLOOR[1], FLOOR[3]]}),
        ),
        (
            "floor.opening",
            json!({"at": [2000, 92_500, 0], "length": 1e7, "width": 1e-9}),
        ),
        ("floor.opening", json!({"at": [1e9, 1e9, -1e9]})),
        ("floor.girder", json!({"from": [1e9, 1e9, -1e9]})),
        (
            "floor.girder",
            json!({"from": [0, 91_300, 0], "to": [1e9, 91_300, 0], "spacing": 1e-9, "foot": -1e9}),
        ),
        (
            "floor.divide",
            json!({"widest": 1e-9, "heaviest": 1e300, "sheet_lap": 1e9}),
        ),
        (
            "floor.joint",
            json!({"floor": 1, "position": 1e9, "at": [1e9, -1e9, 1e9]}),
        ),
        (
            "roof.divide",
            json!({"widest": 1e-9, "heaviest": 1e300, "longest": 1e9}),
        ),
        (
            "roof.joint",
            json!({"roof": 1, "side": 1, "position": 1e9, "at": [1e9, -1e9, 1e9]}),
        ),
        ("element.lift", json!({"at": [1e9, -1e9, 1e9], "point": 0})),
        (
            "roof.opening",
            json!({"at": [2000, 82_400, 0], "length": 1e7, "width": 1e-9}),
        ),
        ("roof.opening", json!({"at": [1e9, 1e9, -1e9]})),
        (
            "roof.opening",
            json!({"side": 3, "position": 1e9, "up": 1e300, "clear": 1e300}),
        ),
        (
            "roof.dormer",
            json!({"side": 1, "width": 1e9, "height": 1e300, "pitch": 1.5, "overhang": 1e300}),
        ),
        (
            "roof.dormer",
            json!({"dormer": 1, "layers": "ständer 1;".repeat(300), "sill": 1e300}),
        ),
        (
            "roof.dormer",
            json!({"dormer": 1, "kind": "hip", "pitch": 1.3, "side_overhang": 1e300}),
        ),
        (
            "roof.dormer",
            json!({"at": [2000, 80_100, 0], "rafter_width": 1e-9, "rafter_height": 1e-300,
                "window_width": 1e-9}),
        ),
        (
            "floor.frame",
            json!({"sheet_width": 1e-3, "spacing_from": "line", "line": [1e9, 1e9, 0]}),
        ),
        (
            "roof.layers",
            json!({"roof": 1, "gauge": 1e-9, "board_width": 1e-300, "batten_length": 1e7}),
        ),
        (
            "roof.layers",
            json!({"roof": 1, "above": "schalung 1;".repeat(300), "between": "dämmung 1e300"}),
        ),
        (
            "roof.join",
            json!({"thickness": 1e300, "width": 1e-9, "roof": 3, "main": 2}),
        ),
        ("roof.join", json!({"roof": 2, "main": 2, "side": 1e9})),
        ("floor.frame", json!({"above": "ständer 100"})),
        (
            "floor.frame",
            json!({"joist_width": 1e7, "spacing": 1e-300, "double": []}),
        ),
        (
            "floor.frame",
            json!({"rim_width": 1e7, "blocking_spacing": 1e-9, "longest": 1e-300,
                "below": "konterlattung 1;".repeat(300)}),
        ),
        ("floor.edit", json!({"height": 1e9, "along": [1, 1e-9, 0]})),
        ("floor.edit", json!({"along": [1, 1, 0]})),
        (
            "stair.create",
            json!({"start": [1e9, 1e9, -1e9], "to": [-1e9, 1e9, 1e9]}),
        ),
        (
            "stair.create",
            json!({"start": [0, 0, 0], "to": [1, 0, 0], "height": 1e7, "steps": 10_000}),
        ),
        (
            "stair.create",
            json!({"start": [0, 0, 0], "to": [1, 0, 0], "height": 2700, "rise": 1e-300,
                "run": 1e7}),
        ),
        (
            "stair.create",
            json!({"start": [0, 0, 0], "to": [1e-9, 0, 2700]}),
        ),
        ("stair.edit", json!({"height": 1e-9, "going": 1e-300})),
        (
            "stair.edit",
            json!({"steps": 100, "going": 50, "width": 1e7}),
        ),
        ("stair.edit", json!({"start": [1e9, 1e9, 1e9]})),
        (
            "canopy.create",
            json!({"start": [0, 0, 0], "to": [1e9, 1e9, 0]}),
        ),
        (
            "canopy.create",
            json!({"start": [0, 0, 0], "to": [1e5, 1e5, 0], "spacing": 1e-9, "posts": 10_000}),
        ),
        (
            "canopy.create",
            json!({"start": [0, 0, 0], "length": 1e5, "depth": 1e5, "spacing": 50}),
        ),
        ("canopy.edit", json!({"length": 1e-9, "depth": 1e-300})),
        ("canopy.edit", json!({"stand": "wall", "at_house": 1e7})),
        (
            "canopy.edit",
            json!({"overhang": 5000, "leg": 5000, "gap": 1000}),
        ),
        ("canopy.edit", json!({"edge": 5000, "rafter_width": 1e7})),
        (
            "canopy.edit",
            json!({"tenon": 500, "tenon_thickness": 500, "fixing": "bolt"}),
        ),
        ("canopy.edit", json!({"fixing": "screw", "diameter": 1e7})),
        (
            "timberwall.create",
            json!({"points": [[0, 0, 0], [1e9, 0, 0]], "post_spacing": 200}),
        ),
        (
            "timberwall.create",
            json!({"points": [[0, 0, 0], [1e5, 0, 0]], "height": 1e5, "post_spacing": 200,
                "rail_spacing": 200, "braces": "all", "kind": "cross"}),
        ),
        (
            "timberwall.create",
            json!({"points": [[0, 0, 0], [0, 0, 0], [1e-9, 0, 0]], "closed": true}),
        ),
        (
            "timberwall.create",
            json!({"points": [[0, 0, 0], [5000, 0, 0]], "posts": "1/".repeat(1500)}),
        ),
        ("timberwall.edit", json!({"height": 1e-9, "base": -1e9})),
        (
            "timberwall.edit",
            json!({"rail_heights": "1e300/-1e300/nan"}),
        ),
        (
            "timberwall.edit",
            json!({"posts": "1e9/-1e9/0/0", "side": 1}),
        ),
        ("timberwall.edit", json!({"fields": "0/-1/1e30"})),
        (
            "timberwall.edit",
            json!({"tenon": 500, "tenon_thickness": 1000, "pins": 60}),
        ),
        ("timberwall.edit", json!({"side": 1, "length": 1e-9})),
        ("timberwall.edit", json!({"longest": 1e-300})),
        (
            "timberwall.edit",
            json!({"infill": "x", "infill_thickness": 1e7, "infill_inset": 1e7}),
        ),
        (
            "timberwall.opening",
            json!({"position": 1e7, "width": 1e-9, "height": 1e7, "sill": 1e7}),
        ),
        ("stair.parts", json!({"housing": 1e6, "nosing": 1e6})),
        (
            "railing.create",
            json!({"line": [[-1e9, 0, 0], [1e9, 0, 0]], "spacing": 1e-9, "baluster": 1e-9}),
        ),
        (
            "railing.create",
            json!({"line": [[0, 0, 1e300], [1e300, 0, 1e300]]}),
        ),
        (
            "railing.edit",
            json!({"posts": 4_000_000_000_u32, "gaps": "1;2 ".repeat(5000)}),
        ),
        (
            "railing.edit",
            json!({"baluster": 1e-300, "baluster_gap": 1e-300, "longest": 1e-300}),
        ),
        ("railing.edit", json!({"inset": -1e9})),
        ("railing.edit", json!({"post": 1e7, "rail_thickness": 1e7})),
        ("railing.edit", json!({"gaps": "1e308;-1e308 NaN;inf"})),
        (
            "stair.parts",
            json!({"margin_above": 0, "margin_below": 0, "string_width": 1e-3}),
        ),
        (
            "stair.edit",
            json!({"form": "half_landing", "first": 4_000_000_000_u32, "gap": 1e7}),
        ),
        (
            "stair.edit",
            json!({"form": "quarter_landing", "steps": 5, "first": 2}),
        ),
        ("stair.parts", json!({"post": 1e7, "beam_width": 1e-9})),
        (
            "stair.parts",
            json!({"nosing": 0, "groove": 0, "exit_rest": 0, "exit_tread": false,
                "risers": false}),
        ),
        (
            "stair.parts",
            json!({"strings": "cut", "rest": 1e-9, "overhang": 1e7}),
        ),
        ("stair.parts", json!({"strings": "cut", "overhang": 0})),
        ("stair.edit", json!({"form": "quarter_winding"})),
        ("stair.parts", json!({"strings": "closed"})),
        (
            "stair.edit",
            json!({"form": "half_winding", "at": "end", "gap": 5000, "width": 5000}),
        ),
        (
            "stair.edit",
            json!({"form": "half_winding", "before": -1e7, "steps": 4}),
        ),
        ("stair.parts", json!({"least_inner": 1e-300})),
        (
            "stair.parts",
            json!({"railing": "both", "rail_height": 200, "margin_above": 1000}),
        ),
        (
            "stair.parts",
            json!({"railing": "both", "baluster": 10, "baluster_gap": 50}),
        ),
        (
            "stair.edit",
            json!({"form": "quarter_winding", "going": 1000, "width": 300}),
        ),
    ];
    for (id, params) in cases {
        let before = fingerprint(&session);
        let result = session.execute(id, &params);
        if let Err(error) = &result {
            assert_eq!(before, fingerprint(&session), "{id} {params}");
            if let Some(german) = german_of(error) {
                assert_german(&format!("{id} {params:.100}"), german);
            }
        } else {
            // Allowed if sound, but then it is one undo step away from the start.
            assert!(session.execute("edit.undo", &json!({})).is_ok(), "{id}");
            assert_eq!(session.elements().len(), count, "{id}");
        }
        session.wait_idle();
    }
}

/// Failures that are easy to provoke, with the values that provoke them, in the German text: no
/// English word may be left in it.
#[test]
fn refusals_that_are_easy_to_provoke_speak_german() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, ids) = prepared(dir.path());
    let cases = [
        ("assembly.dissolve", json!({"elements": [ids.panel]})),
        (
            "assembly.add",
            json!({"assembly": 99, "elements": [ids.panel]}),
        ),
        ("joint.trim", json!({"guest": ids.panel, "host": ids.tie})),
        ("joint.trim", json!({"guest": ids.panel})),
        (
            "joint.tenon",
            json!({"guest": ids.tie, "host": ids.tie, "thickness": 40, "width": 60,
            "length": 60, "play": 1}),
        ),
        ("joint.ridge", json!({"first": ids.tie, "second": ids.post})),
        (
            "modify.length",
            json!({"elements": [ids.panel], "end": "end", "by": 10}),
        ),
        (
            "modify.copy",
            json!({"elements": [ids.panel], "by": [0, 0, 0], "count": 1}),
        ),
        ("modify.merge", json!({"elements": [ids.tie, ids.post]})),
        (
            "modify.section",
            json!({"elements": [ids.panel], "diameter": 100}),
        ),
        ("modify.section", json!({"elements": [ids.panel]})),
        (
            "fastener.create",
            json!({"start": [5e5, 5e5, 5e5], "direction": [0, 0, 1]}),
        ),
        (
            "joint.drill",
            json!({"elements": [ids.tie], "start": [9e5, 0, 0],
            "direction": [0, 1, 0], "diameter": 20}),
        ),
        (
            "wall.opening",
            json!({"wall": 99, "position": 100, "width": 800}),
        ),
        ("view.restore", json!({"name": "nowhere"})),
        ("aid.delete", json!({"aid": 99})),
        ("aid.timber", json!({"aid": 99})),
        (
            "preset.delete",
            json!({"kind": "joint.tenon", "name": "nowhere"}),
        ),
        ("field.delete", json!({"key": "nowhere"})),
        ("name.delete", json!({"pattern": "Nowhere*"})),
        ("material.delete", json!({"name": "Nowhere"})),
        ("material.delete", json!({"name": "C24"})),
        ("material.delete", json!({"name": "C24", "kept": true})),
        ("material.keep", json!({"name": "Nowhere"})),
        ("material.set", json!({"name": "New"})),
        (
            "material.set",
            json!({"name": "New", "density": 500, "price": 5}),
        ),
        (
            "file.import_materials",
            json!({"path": "does-not-exist.csv"}),
        ),
        ("construction.reset", json!({"elements": [ids.tie]})),
        (
            "list.check",
            json!({"elements": [ids.tie, ids.tie], "purpose": "nowhere"}),
        ),
        (
            "joint.edit",
            json!({"joint": ids.joint, "params": {"nowhere": 1}}),
        ),
        ("plan.delete", json!({"plan": 99})),
        ("drawing.keep", json!({"plan": "nowhere"})),
        ("drawing.permit", json!({"set": "nowhere"})),
        ("drawing.plan_set", json!({"drawings": [99], "name": "n"})),
        ("drawing.plan_set", json!({"set": 99, "delete": true})),
        ("drawing.plan_set", json!({"set": 99, "update": true})),
        (
            "drawing.plan_set",
            json!({"drawings": [1], "by_number": true}),
        ),
        ("drawing.edit", json!({"view": "nowhere", "scale": 5})),
        ("drawing.edit", json!({"view": "front"})),
        ("drawing.edit", json!({"name": " "})),
        ("drawing.move", json!({"things": ["nowhere"], "up": 1})),
        ("drawing.move", json!({"things": ["front/overall/width"]})),
        (
            "drawing.move",
            json!({"things": ["front/overall/width"], "up": 20_000}),
        ),
        ("drawing.hide", json!({"things": ["sheet/title"]})),
        (
            "drawing.area",
            json!({"points": [[0, 0, 0], [900, 0, 900], [900, 0, 0], [0, 0, 900]]}),
        ),
        ("drawing.set", json!({"things": ["own/2"], "text": "x"})),
        (
            "drawing.set",
            json!({"things": ["own/2"], "point": 99, "to": [0, 0, 0]}),
        ),
        ("drawing.text", json!({"at": [0, 0, 0], "text": " "})),
        (
            "drawing.text",
            json!({"at": [90_000, 0, 0], "text": "x", "on": "sheet"}),
        ),
        (
            "drawing.picture",
            json!({"at": [0, 0, 0], "path": "nowhere.png"}),
        ),
        ("drawing.view_add", json!({"view": "section"})),
        ("drawing.view_add", json!({"view": "detail", "of": "front"})),
        (
            "drawing.view_add",
            json!({"view": "detail", "of": "front", "from": [0, 0, 0], "to": [1, 0, 1]}),
        ),
        (
            "drawing.view_add",
            json!({"view": "saved", "saved": "nowhere"}),
        ),
        ("drawing.view_edit", json!({"view": "front"})),
        ("drawing.view_edit", json!({"view": "nowhere"})),
        (
            "drawing.view_edit",
            json!({"view": "front", "from": [1e7, 0, 1e7], "to": [2e7, 0, 2e7]}),
        ),
        (
            "drawing.view_edit",
            json!({"view": "front", "parts": "hide"}),
        ),
        ("drawing.view_delete", json!({"view": "nowhere"})),
        ("drawing.show", json!({"things": ["front/overall/height"]})),
    ];
    let mut refused = 0;
    for (id, params) in cases {
        let before = fingerprint(&session);
        if let Err(error) = session.execute(id, &params) {
            assert_eq!(before, fingerprint(&session), "{id} {params}");
            if let Some(german) = german_of(&error) {
                assert_german(&format!("{id} {params:.100}"), german);
                refused += 1;
            }
        }
        session.wait_idle();
    }
    assert!(refused >= 12, "only {refused} of the cases were refused");
}

#[test]
fn filter_quotes_limits_and_refusals_keep_the_click_order() {
    let (mut s, _) = Fake::session();
    for (i, w) in [60.5, 60., 5.].into_iter().enumerate() {
        let y = 200 * i;
        run(
            &mut s,
            "beam.create",
            json!({"start":[0,y,0],"end":[2000,y,0],"width":w,"height":120,"name":"A;B,C=D"}),
        );
    }
    for (filter, want) in [
        ("name='A;B,C=D';width='60,5'", vec![1]),
        ("width=60,5", vec![2, 3]),
        ("width='6,05 cm'..70mm", vec![1]),
        ("width=60;section=5x120", vec![]),
    ] {
        run(&mut s, "edit.select", json!({"filter":filter}));
        assert_eq!(s.chosen(), want);
    }
    run(&mut s, "edit.show", json!({"mode":"hide","elements":[3]}));
    for (mode, id) in [("replace", 2), ("add", 1)] {
        run(&mut s, "edit.select", json!({"mode":mode,"elements":[id]}));
    }
    for input in [
        "art=Holz, farbe=gelb",
        "breite=60-160",
        "breite>100",
        "breite=80..60",
        "name='lost",
        "breite=60;",
        "FeLd.los=7",
        "",
    ] {
        let (en, de) = match input {
            "breite=60;" => ("Empty clause", "Leere Bedingung"),
            "FeLd.los=7" => ("FeLd.los", "FeLd.los"),
            "" => ("narrow", "nur davon"),
            _ => (input, input),
        };
        let params = if input.is_empty() {
            json!({"mode":"narrow"})
        } else {
            json!({"filter":format!("name='A;B,C=D';{input}")})
        };
        let err = run_err(&mut s, "edit.select", params);
        let CommandError::BadParameter { message, .. } = err else {
            panic!("{err:?}")
        };
        assert!(
            message.en.contains(en) && message.de.contains(de),
            "{message:?}"
        );
        assert_eq!(s.chosen(), [2, 1]);
    }
    let bad = |where_: Value| json!({"rounds":{"items":[{"how":"add","where":where_}]}});
    let valid = json!({"how":"add","where":{"width":[60]}});
    let mut cases = vec![
        json!({"filter":"width=60,5"}),
        json!({"filter":"stuff=x"}),
        json!({"filter":"field.Unknown=''" }),
        json!({"filter":"name='bad\\t'"}),
        json!({"filter":"name=bad\""}),
        json!({"filter":"width=60,"}),
        json!({"filter":"name=\u{0}"}),
        json!({"filter":"width=100..50"}),
        json!({"filter":"width=0..20001m"}),
        json!({"filter":"width=6e1"}),
        json!({"filter":"width=60.."}),
        json!({"filter":"width=60","elements":[1]}),
        json!({"filter":"width=60","mode":"all"}),
        json!({"filter":"width=60","name":"A"}),
        json!({"rounds":{"items":[valid]},"mode":"replace"}),
        json!({"rounds":{"items":[valid],"extra":true}}),
        json!({"rounds":{"items":[{"how":"remove","where":{"width":[60]}}]}}),
        json!({"rounds":{"items":vec![valid;33]}}),
        bad(json!({})),
        bad(json!({"width":[]})),
        bad(json!({"breite":[60]})),
        bad(json!({"width":["60"]})),
        bad(json!({"width":[[60]]})),
        bad(json!({"width":[{"min":10,"max":60,"extra":1}]})),
        bad(json!({"width":vec![60;1025]})),
        bad(json!({"name":vec!["a".repeat(4000);66]})),
        json!({"filter":"width=60;".repeat(129)+"width=60"}),
    ];
    cases.push(json!({"filter":format!("name={}","x".repeat(4000))}));
    for (i, params) in cases.into_iter().enumerate() {
        let err = run_err(&mut s, "edit.select", params);
        let CommandError::BadParameter { message, .. } = err else {
            panic!("{err:?}")
        };
        if i == 0 {
            assert!(
                message.en.ends_with("For 60.5 write '60,5'."),
                "{message:?}"
            );
            assert!(message.de.ends_with("Für 60,5 schreiben: '60,5'."));
        }
        if i == 1 {
            assert_eq!(message.de, "Unbekanntes Auswahlattribut „stuff“.")
        }
        assert_eq!(s.chosen(), [2, 1]);
    }
}

#[test]
fn only_a_notch_has_two_stops_and_no_stop_is_a_file_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stops.frato");
    let mut s = Session::new(std::sync::Arc::new(Fake::default()));
    run(
        &mut s,
        "wall.create",
        json!({"start":[0,0,0],"end":[6000,0,0],"build_up":"frame"}),
    );
    run(
        &mut s,
        "joint.chamfer",
        json!({"elements":[1],"edges":"bottom_front","size":12}),
    );
    run(
        &mut s,
        "joint.drill",
        json!({"elements":[1],"start":[500,-150,30],"direction":[0,1,0],"diameter":10}),
    );
    run(
        &mut s,
        "wall.create",
        json!({"start":[0,4000,0],"end":[6000,4000,0],"build_up":"frame"}),
    );
    run(
        &mut s,
        "wall.opening",
        json!({"wall":2,"kind":"door","position":1500,"width":1000,"height":2100}),
    );
    run(&mut s, "file.save", json!({"path":path}));
    let mut data = newest().load::<Value>(&path).unwrap().package;
    let joints = &mut data.document["model"]["joints"];
    assert_eq!(joints[1]["bound"], json!({"to":"free"}));
    let edge = joints[0]["bound"].clone();
    assert_eq!(edge, json!({"to":"line_start","far":"line_end"}));
    let mut opens_without = |i: usize, bad: Value| {
        let mut bad_file = data.clone();
        bad_file.document["model"]["joints"][i]["bound"] = bad;
        newest().save(&path, &bad_file).unwrap();
        let opened = run(&mut s, "file.open", json!({"path":path}));
        let named = format!("where it is: #{}.", i + 1);
        assert!(
            opened.notes.iter().any(|n| n.en.contains(&named)),
            "{i}: {:?}",
            opened.notes
        );
        assert_eq!(s.joints().len(), 2);
    };
    for (i, bad) in [
        (0, json!("guess")),
        (0, json!({"opening":{"number":0,"side":"after"}})),
        (
            0,
            json!({"opening":{"number":4294967296_u64,"side":"after"}}),
        ),
        (0, json!({"joint":{"name":"bad/name","side":"after"}})),
        (1, json!("line_start")),
    ] {
        opens_without(i, json!({"to":bad,"far":"line_end"}));
    }
    for bad in [
        json!({"to":"free","far":null}),
        json!({"to":"foot"}),
        json!({"to":{"opening":{"number":0,"side":"before"}}}),
    ] {
        opens_without(1, bad);
    }
    let cut = &mut data.document["model"]["joints"][0];
    cut["bound"]["to"] = json!({"opening":{"number":1,"side":"after"}});
    // A long list of inactive copies must not rebuild the recipe per joint.
    let mut copy = cut.clone();
    copy["enabled"] = json!(false);
    let list = data.document["model"]["joints"].as_array_mut().unwrap();
    for i in 1000..3000 {
        copy["id"] = json!(i);
        list.push(copy.clone());
    }
    data.document["model"]["next_joint"] = json!(3000);
    newest().save(&path, &data).unwrap();
    run(&mut s, "file.open", json!({"path":path}));
    let result = run(&mut s, "model.check", json!({}));
    assert!(
        result
            .notes
            .iter()
            .any(|n| n.en.contains("stop is missing"))
    );
}
