//! What belongs to a drawing and what to the firm: project and changes go with the file, firm and title blocks do not, and
//! a sheet shows both. How a block is drawn is tested in `frato-drawing`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::path::Path;
use std::sync::Arc;

use common::*;
use frato_command::CommandHost;
use frato_session::{KernelGeometry, Session, SheetProfile};
use serde_json::{Value, json};

const LOGO: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 30 10"><rect width="30" height="10" fill="#7a3b12"/></svg>"##;

fn project() -> Value {
    json!({
        "name": "Carport Lindenallee", "number": "2026-114", "client": "Familie Beispiel",
        "site": "Lindenallee 12, 99999 Musterstadt", "drawn_by": "A. Beispiel", "checked_by": "B. Muster",
        "remark": "Holz trocken", "lines": "Statik: Büro Muster; Windzone: 2",
        "parcel": "Flur 3, Flurstück 120/4", "designer": "C. Entwurf", "north": "-7,5 °"
    })
}

fn svg(session: &mut Session, dir: &Path) -> String {
    let path = json!({"path": dir.join("sheet.svg")});
    let outcome = run(session, "sheet.part", path);
    std::fs::read_to_string(outcome.value["files"][0].as_str().unwrap()).unwrap()
}

#[test]
fn a_drawing_carries_its_project_and_a_sheet_the_firm_as_well() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 80.0, 200.0);
    run(
        &mut session,
        "list.number",
        json!({"purpose": "production"}),
    );
    run(&mut session, "project.data", project());
    let first = json!({"text": "Erste Ausgabe", "date": "24.12.2026"});
    run(&mut session, "project.change", first);
    let firm = json!({"name": "Zimmerei Holzwurm", "address": "Sägeweg 7; 99999 Musterstadt"});
    run(&mut session, "sheet.firm", firm);
    let logo = dir.path().join("logo.svg");
    std::fs::write(&logo, LOGO).unwrap();
    run(&mut session, "sheet.logo", json!({"path": logo}));

    let sheet = svg(&mut session, dir.path());
    for text in [
        "Carport Lindenallee",
        "2026-114",
        "Familie Beispiel",
        "Erste Ausgabe",
        "24.12.2026",
        "Zimmerei Holzwurm",
        "Sägeweg 7",
        "data:image/png",
    ] {
        assert!(sheet.contains(text), "no {text} on the sheet");
    }
    // A change of profile is not a change of the drawing. The project is.
    run(&mut session, "sheet.firm", json!({"name": "Other"}));
    let check = run(&mut session, "sheet.check", json!({}));
    assert_eq!(check.value["out_of_date"], json!([]));
    run(&mut session, "project.data", json!({"client": "Other"}));
    let check = run(&mut session, "sheet.check", json!({}));
    assert_eq!(check.value["out_of_date"], json!([1]));
    run(&mut session, "edit.undo", json!({}));

    // The file is an archive: what is in it is seen by opening it at somebody else's place.
    let file = dir.path().join("a.frato");
    run(&mut session, "file.save", json!({"path": file}));
    let (mut other, _) = Fake::session();
    run(&mut other, "file.open", json!({"path": file}));
    let view = other.sheet_view();
    assert_eq!(view.project, session.sheet_view().project);
    assert_eq!(view.project.client, "Familie Beispiel");
    assert_eq!(view.project.parcel, "Flur 3, Flurstück 120/4");
    assert_eq!(view.project.north, Some(352.5));
    assert_eq!(view.project.lines[0], ["Statik", "Büro Muster"]);
    assert_eq!(view.project.changes[0].index, "A");
    assert_eq!((view.firm.as_str(), view.logo), ("", None));
    let whole = std::fs::read(&file).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(whole)).unwrap();
    for at in 0..archive.len() {
        let mut text = Vec::new();
        std::io::Read::read_to_end(&mut archive.by_index(at).unwrap(), &mut text).unwrap();
        let text = String::from_utf8_lossy(&text);
        assert!(!text.contains("Holzwurm") && !text.contains("Other"));
    }

    // A new drawing begins with nothing of the project of its template, but with the headings of the own lines.
    other.set_template(Some(file.clone()));
    run(&mut other, "file.new", json!({}));
    let view = other.sheet_view().project;
    assert_eq!(
        [
            &*view.name,
            &view.number,
            &view.client,
            &view.site,
            &view.parcel
        ],
        [""; 5]
    );
    assert_eq!(view.north, None);
    assert_eq!(view.designer, "C. Entwurf");
    assert!(view.changes.is_empty());
    assert_eq!(view.lines[0], ["Statik", ""]);
    assert_eq!(view.drawn_by, "A. Beispiel");

    // One step for each command, and an empty text takes a value away.
    run(
        &mut session,
        "project.data",
        json!({"client": "", "name": "New"}),
    );
    let now = |session: &Session| {
        let project = session.sheet_view().project;
        (project.name, project.client)
    };
    assert_eq!(now(&session), ("New".into(), String::new()));
    run(&mut session, "edit.undo", json!({}));
    let before = ("Carport Lindenallee".into(), "Familie Beispiel".into());
    assert_eq!(now(&session), before);
}

#[test]
fn a_change_has_the_next_index_and_the_same_index_corrects() {
    let (mut session, _) = Fake::session();
    let add = |session: &mut Session, params: Value| run(session, "project.change", params);
    let list = |session: &Session| -> Vec<(String, String)> {
        let changes = session.sheet_view().project.changes.into_iter();
        changes.map(|change| (change.index, change.text)).collect()
    };
    let entry = |index: &str, text: &str| (index.to_owned(), text.to_owned());
    add(&mut session, json!({"text": "first"}));
    add(&mut session, json!({"text": "second"}));
    add(&mut session, json!({"text": "longer", "index": "a"}));
    assert_eq!(list(&session), [entry("B", "second"), entry("A", "longer")]);
    run(&mut session, "project.change_delete", json!({"index": "B"}));
    assert_eq!(list(&session), [entry("A", "longer")]);
    for (name, params) in [
        ("no text", json!({"text": "  "})),
        ("no date", json!({"text": "x", "date": "31.02.2026"})),
        ("long index", json!({"text": "x", "index": "A".repeat(50)})),
        ("long text", json!({"text": "x".repeat(5000)})),
    ] {
        run_err(&mut session, "project.change", params);
        assert_eq!(list(&session).len(), 1, "{name}");
    }
    run_err(&mut session, "project.change_delete", json!({"index": "Z"}));
}

#[test]
fn title_blocks_go_to_a_colleague_and_bad_files_are_refused_whole() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("blocks.json");
    let titles = |session: &Session| session.sheet_profile().clone();
    let (mut session, _) = Fake::session();
    beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 80.0, 200.0);
    run(
        &mut session,
        "list.number",
        json!({"purpose": "production"}),
    );
    let own = json!({"name": "Shop", "part": "Nummer 20, name 80 @ 11 groß; Bauort, scale @ 8", "part_width": 100});
    run(&mut session, "sheet.title", own);
    run(&mut session, "sheet.setup", json!({"title": "shop"}));
    run(&mut session, "project.data", json!({"site": "Mill Lane"}));
    let sheet = svg(&mut session, dir.path());
    assert!(sheet.contains("Mill Lane"));
    assert!(!sheet.contains("C24"), "the material is not in this block");
    run(&mut session, "file.export_titles", json!({"path": path}));

    let (mut other, _) = Fake::session();
    run(&mut other, "file.import_titles", json!({"path": path}));
    // The same once more changes nothing; another one of that name gets a number.
    run(&mut other, "file.import_titles", json!({"path": path}));
    assert_eq!(
        other.sheet_view().titles.len(),
        3,
        "the two delivered ones and this"
    );
    run(
        &mut other,
        "sheet.title",
        json!({"name": "Shop", "part_width": 150}),
    );
    run(&mut other, "file.import_titles", json!({"path": path}));
    // Once more, and it is known under the number it got.
    let again = run(&mut other, "file.import_titles", json!({"path": path}));
    assert!(again.notes.iter().any(|note| note.de.contains("schon da")));
    assert_eq!(names(&other), ["Shop", "Shop (2)"]);

    // Another space in the name, as only a file can have it, is no other name.
    let spaced = std::fs::read_to_string(&path).unwrap();
    let spaced = spaced.replace("\"Shop\"", "\"Our  Shop\"");
    let of_spaces = dir.path().join("spaces.json");
    std::fs::write(&of_spaces, spaced).unwrap();
    run(&mut other, "file.import_titles", json!({"path": of_spaces}));
    let wide = json!({"name": "Our Shop", "part_width": 120});
    run(&mut other, "sheet.title", wide);
    assert_eq!(names(&other), ["Shop", "Shop (2)", "Our Shop"]);

    let good: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let with = |change: &dyn Fn(&mut Value)| {
        let mut bad = good.clone();
        // A good one stands before it, and must not come in either.
        let block = bad["title_blocks"][0].clone();
        bad["title_blocks"].as_array_mut().unwrap().push(block);
        bad["title_blocks"][0]["name"] = json!("Good");
        change(&mut bad["title_blocks"][1]);
        serde_json::to_vec(&bad).unwrap()
    };
    let before = titles(&other);
    for (name, bytes) in [
        ("nothing", Vec::new()),
        ("no json", b"PK\x03\x04".to_vec()),
        ("other json", b"{\"a\": 1}".to_vec()),
        ("a later version", {
            let mut later = good.clone();
            later["fratocad_title_blocks"] = json!(99);
            serde_json::to_vec(&later).unwrap()
        }),
        ("no name", with(&|own| own["name"] = json!(" "))),
        (
            "a field that no plan for a permit has",
            with(&|own| own["permit"]["rows"][1]["cells"][0]["field"] = json!("state")),
        ),
        ("too wide", with(&|own| own["part"]["width"] = json!(1e300))),
        ("no rows", with(&|own| own["plan"]["rows"] = json!([]))),
        (
            "a million rows",
            with(&|own| {
                let row = own["part"]["rows"][0].clone();
                own["part"]["rows"] = json!(vec![row; 2000]);
            }),
        ),
        ("too large", vec![b' '; (1 << 20) + 1]),
        ("very deep", "[".repeat(100_000).into_bytes()),
    ] {
        std::fs::write(&path, bytes).unwrap();
        run_err(&mut other, "file.import_titles", json!({"path": path}));
        assert_eq!(titles(&other), before, "{name}");
    }

    // What the settings hold is read value by value, and a block in use goes away for the delivered one.
    let kept = serde_json::to_value(titles(&session)).unwrap();
    let mut broken = kept.clone();
    broken["punch"] = json!("sideways");
    broken["titles"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name": 5}));
    let (mut third, _) = Fake::session();
    third.set_sheet_profile(SheetProfile::read(&broken), Some(b"no picture"));
    assert_eq!(titles(&third), titles(&session));
    run(&mut third, "sheet.title_delete", json!({"name": "Shop"}));
    let view = third.sheet_view();
    assert!(view.titles.len() == 2 && view.titles[0].is_used);

    // Blocks from before a delivered one had their name are kept under another that is free, and stay on the sheets.
    let mut older = kept.clone();
    let block = &kept["titles"][0];
    let named = |name: &str| {
        let mut block = block.clone();
        block["name"] = json!(name);
        block
    };
    older["title"] = json!("mitgelieferter Streifen");
    older["titles"] = json!([
        named("Mitgelieferter Streifen"),
        named("Delivered strip"),
        named("Mitgelieferter Streifen (eigen)"),
    ]);
    let (mut fourth, _) = Fake::session();
    fourth.set_sheet_profile(SheetProfile::read(&older), None);
    let wanted = [
        "Mitgelieferter Streifen (eigen) (2)",
        "Delivered strip (own)",
        "Mitgelieferter Streifen (eigen)",
    ];
    assert_eq!(names(&fourth), wanted);
    assert!(fourth.sheet_view().titles[2].is_used);
}

/// The foot of a plan for a building permit: as one's own it goes to a colleague, a file from before there was one gets the
/// delivered one, and the plans that exist show it when somebody says so.
#[test]
fn a_foot_for_a_permit_is_made_handed_on_and_put_under_the_plans() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("blocks.json");
    let (mut session, _) = Fake::session();
    beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 80.0, 200.0);
    let foot = |session: &mut Session, name: &str| {
        let all = run(session, "sheet.titles", json!({})).value;
        let titles = all["titles"].as_array().unwrap();
        let own = titles.iter().find(|own| own["name"] == name).unwrap();
        own["permit"].as_str().unwrap().to_owned()
    };
    // Two fields below each other have twice the height of one, 10 for a permit.
    let typed = "Projekt/Planinhalt 60, scale/date 40; Flurstück 30, Unterschrift Bauherr";
    let written = "project/content 60, scale/date 40 @ 20; parcel 30, client_signature 70 @ 10";
    let own = json!({"name": "Office", "from": "Mitgelieferter Streifen", "permit": typed});
    run(&mut session, "sheet.title", own);
    assert_eq!(foot(&mut session, "Office"), written);
    // What is written reads as the same.
    let strip = foot(&mut session, "Delivered strip");
    let copy = json!({"name": "Copy", "permit": strip});
    run(&mut session, "sheet.title", copy);
    assert_eq!(foot(&mut session, "Copy"), strip);
    for bad in [
        "date/",
        "date/nonsense 5",
        "date/scale/state/parcel/site",
        "name",
        // Never printed there: refused by name, also beside others.
        "date, Stand 20",
        "date, dimensions",
        "remark, date",
        // Left out while the drawing has no file, and with it the whole foot.
        "file",
    ] {
        let own = json!({"name": "Office", "permit": bad});
        run_err(&mut session, "sheet.title", own);
        assert_eq!(foot(&mut session, "Office"), written, "{bad}");
    }

    let only = json!({"path": path, "name": "Office"});
    run(&mut session, "file.export_titles", only);
    let (mut other, _) = Fake::session();
    run(&mut other, "file.import_titles", json!({"path": path}));
    assert_eq!(foot(&mut other, "Office"), written);
    let mut old: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let block = old["title_blocks"][0].as_object_mut().unwrap();
    block.remove("permit").unwrap();
    block.insert("name".into(), json!("Old"));
    std::fs::write(&path, old.to_string()).unwrap();
    run(&mut other, "file.import_titles", json!({"path": path}));
    assert_eq!(foot(&mut other, "Old"), foot(&mut session, ""));

    let mut plan = |params: Value| {
        run(&mut session, "sheet.setup", params);
        let path = json!({"path": dir.path().join("plan.svg"), "language": "en"});
        let drawn = run(&mut session, "sheet.plan", path).value;
        std::fs::read_to_string(drawn["files"][0].as_str().unwrap()).unwrap()
    };
    let heading = "Signature of the client";
    assert!(!plan(json!({"title": "Office"})).contains(heading));
    assert!(plan(json!({"plans": "permit"})).contains(heading));
    assert!(!plan(json!({"title": "Delivered strip"})).contains(heading));
    assert!(plan(json!({"title": ""})).contains(heading));
    assert!(!plan(json!({"plans": "plan"})).contains(heading));
}

/// Degrees clockwise from the top of a plan, from 0 to 360. An empty text takes them away.
#[test]
fn north_is_an_angle() {
    let (mut session, _) = Fake::session();
    let north = |session: &Session| session.sheet_view().project.north;
    for (typed, wanted) in [
        ("15", Some(15.0)),
        ("-7,5 °", Some(352.5)),
        ("360", Some(0.0)),
        ("-1e-300", Some(0.0)),
        ("", None),
    ] {
        run(&mut session, "project.data", json!({"north": typed}));
        assert_eq!(north(&session), wanted, "{typed:?}");
    }
    run(&mut session, "project.data", json!({"north": "15"}));
    for bad in ["oben", "NaN", "1e999"] {
        run_err(&mut session, "project.data", json!({"north": bad}));
        assert_eq!(north(&session), Some(15.0), "{bad}");
    }
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(north(&session), None);
}

fn names(session: &Session) -> Vec<String> {
    let titles = session.sheet_view().titles.into_iter();
    titles.skip(2).map(|own| own.name.en).collect()
}

/// The rows of a block as `sheet.titles` writes them.
fn rows_of(session: &mut Session, name: &str) -> String {
    let all = run(session, "sheet.titles", json!({})).value;
    let mut titles = all["titles"].as_array().unwrap().iter();
    let own = titles.find(|own| own["name"] == name).unwrap();
    own["part"].as_str().unwrap().to_owned()
}

#[test]
fn a_name_that_is_taken_stays_with_its_block_until_somebody_says_replace() {
    let (mut session, _) = Fake::session();
    let first = json!({"name": "Shop", "part": "number, scale", "use": true});
    run(&mut session, "sheet.title", first);
    assert!(session.sheet_view().titles[2].is_used);
    run(
        &mut session,
        "sheet.title",
        json!({"name": "Second", "part": "name"}),
    );
    let shop = rows_of(&mut session, "Shop");
    run_err(
        &mut session,
        "sheet.title",
        json!({"name": "shop", "from": "Second"}),
    );
    run_err(
        &mut session,
        "sheet.title",
        json!({"name": "Second", "new_name": "Shop"}),
    );
    assert_eq!(rows_of(&mut session, "Shop"), shop);
    let replace = json!({"name": "Second", "new_name": "Shop", "replace": true});
    run(&mut session, "sheet.title", replace);
    assert_eq!(names(&session), ["Shop"]);
    assert_eq!(rows_of(&mut session, "Shop"), "name 1 @ 7");

    // What has no share takes equal parts of what the others leave of 100.
    for (typed, wanted) in [
        ("date, scale, state 40", "date 30, scale 30, state 40 @ 7"),
        (
            "number, name 80, count 20 @ 11 large",
            "number 1, name 80, count 20 @ 11 large",
        ),
        ("date, scale", "date 1, scale 1 @ 7"),
    ] {
        run(
            &mut session,
            "sheet.title",
            json!({"name": "Shop", "part": typed}),
        );
        assert_eq!(rows_of(&mut session, "Shop"), wanted);
    }
}

/// Everything that somebody can fill in, on A4 and A3. The drawing comes first: each sheet is there, shows as many
/// dimensions as without a word in the block, and is at most one scale smaller. The truss is the one of `fratocad --demo`.
#[test]
fn a_full_title_block_costs_no_sheet_no_dimension_and_at_most_one_scale() {
    const SCALES: [f64; 9] = [1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0];
    let dir = tempfile::tempdir().unwrap();
    let new = || Session::new(Arc::new(KernelGeometry));
    let mut truss = new();
    build_truss(&mut truss);
    // Two posts of a carport with a purlin and two braces.
    let mut carport = new();
    beam(
        &mut carport,
        [-600.0, -70.0, 2250.0],
        [3600.0, -70.0, 2250.0],
        140.0,
        240.0,
    );
    for x in [-70.0, 2930.0] {
        let (foot, head) = ([x, -70.0, 0.0], [x, -70.0, 2250.0]);
        beam(&mut carport, foot, head, 140.0, 140.0);
    }
    let braces = json!({"elements": [1, 2, 3], "leg": 600});
    run(&mut carport, "joint.brace", braces);
    let mut house = new();
    let corners = [[0, 0, 0], [8000, 0, 0], [8000, 6000, 0], [0, 6000, 0]];
    for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        run(&mut house, "wall.create", json!({"start": from, "end": to}));
    }
    let window = json!({"wall": 1, "position": 3000});
    run(&mut house, "wall.opening", window);
    run(&mut house, "floor.create", json!({}));
    run(&mut house, "roof.create", json!({"pitch": 0.75_f64.atan()}));
    let mut drawings = [("truss", truss), ("carport", carport), ("house", house)];
    for (name, session) in &mut drawings {
        let numbers = json!({"purpose": "production"});
        run(session, "list.number", numbers);
        // Name, place in the scales, and dimensions without room, of each sheet.
        let printed = |session: &mut Session| -> Vec<(String, usize, u64)> {
            let path = dir.path().join("a.pdf");
            let mut all = Vec::new();
            for paper in ["a4", "a3"] {
                let ask = json!({"path": path, "paper": paper});
                let mut asked = vec![("sheet.part", ask.clone()), ("sheet.plan", ask.clone())];
                if *name == "house" {
                    let mut walls = ask.clone();
                    walls["by"] = json!("construction");
                    asked.extend([("sheet.ground_plan", ask), ("sheet.plans", walls)]);
                }
                for (id, params) in asked {
                    let value = run(session, id, params).value;
                    let key = if id == "sheet.part" {
                        "sheets"
                    } else {
                        "plans"
                    };
                    for sheet in value[key].as_array().unwrap() {
                        let scale = sheet["scale"].as_f64().unwrap();
                        let at = SCALES.iter().position(|own| *own == scale).unwrap();
                        let what =
                            format!("{name} {paper} {id} {} {}", sheet["number"], sheet["name"]);
                        all.push((what, at, sheet["omitted"].as_u64().unwrap()));
                    }
                }
            }
            all
        };
        run(session, "sheet.setup", json!({"punch": "top"}));
        let before = printed(session);
        let mut project = project();
        let lines =
            "Statik: C; Windzone: 2; Brandschutz: F30; Holzschutz: GK 0; Schnee: 2; Klasse: 1";
        project["lines"] = json!(lines);
        run(session, "project.data", project);
        for change in [
            "Erste Ausgabe",
            "Pfosten länger",
            "Gaube",
            "Tür",
            "Dach",
            "Fenster",
        ] {
            run(session, "project.change", json!({"text": change}));
        }
        let address = "Sägeweg 7; 99999 Musterstadt; Tel. 0000 1234; post@holzwurm.example";
        let firm = json!({"name": "Zimmerei Holzwurm", "address": address});
        run(session, "sheet.firm", firm);
        let after = printed(session);
        assert_eq!(after.len(), before.len(), "{name}");
        for ((what, scale, lost), (same, scale_now, lost_now)) in before.iter().zip(&after) {
            assert_eq!(what, same);
            assert!(
                lost_now <= lost,
                "{what}: {lost_now} dimensions without room, not {lost}"
            );
            assert!(*scale_now <= scale + 1, "{what}: 1:{}", SCALES[*scale_now]);
        }
    }
}

/// An agent works in the drawing. What counts for all drawings belongs to the person.
#[test]
fn where_nothing_may_be_kept_the_firm_stays_as_it_is() {
    let (mut session, _) = Fake::session();
    run(&mut session, "sheet.firm", json!({"name": "Firm"}));
    session.allow_keeping_details(false);
    let before = session.sheet_profile().clone();
    for (id, params) in [
        ("sheet.firm", json!({"name": "x"})),
        ("sheet.logo", json!({"path": "x.png"})),
        ("sheet.logo_delete", json!({})),
        ("sheet.setup", json!({"punch": "left"})),
        ("sheet.title", json!({"name": "x"})),
        ("sheet.title_delete", json!({"name": "x"})),
        ("file.import_titles", json!({"path": "x.json"})),
    ] {
        let said = format!("{:?}", run_err(&mut session, id, params));
        assert!(
            !said.contains("x."),
            "{id} is refused before it looks at files: {said}"
        );
        assert_eq!(*session.sheet_profile(), before, "{id}");
    }
    run(&mut session, "project.data", json!({"name": "House"}));
}

#[test]
fn lists_and_models_name_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 80.0, 200.0);
    let csv = dir.path().join("a.csv");
    let list = json!({"path": csv, "layout": "production", "language": "de"});
    let read = || {
        std::fs::read_to_string(&csv)
            .unwrap()
            .trim_start_matches('\u{feff}')
            .to_owned()
    };
    run(&mut session, "list.export", list.clone());
    let without = read();
    run(&mut session, "project.data", project());
    std::fs::remove_file(&csv).unwrap();
    run(&mut session, "list.export", list);
    let with = read();
    // As many cells in each line as in the headings.
    let rest = ";".repeat(without.lines().next().unwrap().matches(';').count());
    let head = format!("Projekt: Carport Lindenallee{rest}\nProjekt-Nr.: 2026-114{rest}\n");
    assert_eq!(
        with.replace("\r\n", "\n"),
        format!("{head}{without}").replace("\r\n", "\n")
    );

    let ifc = dir.path().join("a.ifc");
    run(&mut session, "file.export_ifc", json!({"path": ifc}));
    let text = std::fs::read_to_string(&ifc).unwrap();
    let line = |start: &str| {
        text.lines()
            .find(|line| line.contains(start))
            .unwrap_or_default()
    };
    assert!(line("IFCPROJECT(").contains("'Carport Lindenallee'"));
    let address = line("IFCPOSTALADDRESS(");
    assert!(
        address.contains("Lindenallee 12, 99999 Musterstadt"),
        "{address}"
    );
    let number = address.split('=').next().unwrap().trim();
    for place in ["IFCSITE(", "IFCBUILDING("] {
        assert!(line(place).contains(number), "{place} has no address");
    }
}
