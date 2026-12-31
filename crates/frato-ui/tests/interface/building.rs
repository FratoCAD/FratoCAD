//! Assemblies, walls, roofs, floors and stairs in the properties.

use super::*;

/// A frame of three timbers, and in it a pair.
#[test]
fn assemblies_are_chosen_changed_and_filled() {
    let mut stage = with_lists(Host::truss());
    for (elements, name) in [([2, 3].as_slice(), "Sparrenpaar"), (&[1, 2, 3], "Binder")] {
        let params = json!({"elements": elements, "name": name});
        stage.host().run("assembly.create", &params);
    }
    stage.host().select(&[]);
    stage.run();
    stage.tab("Baugruppen");
    let row = |stage: &Stage, name: &str| {
        let row = stage.harness.get_by_role_and_label(Role::Row, name);
        (row.rect().top(), row.accesskit_node().toggled())
    };
    // The outer one first, then what lies in it, although it was made earlier.
    assert!(row(&stage, "Binder").0 < row(&stage, "Sparrenpaar").0);
    let choose = |stage: &mut Stage, name: &str| {
        let rows = &stage.harness;
        rows.get_by_role_and_label(Role::Row, name).click();
        stage.run();
    };
    // All parts of one, chosen in the model, mean this one and not the one around it.
    stage.host().select(&[2, 3]);
    stage.run();
    assert_eq!(row(&stage, "Sparrenpaar").1, Some(Toggled::True));
    assert_eq!(row(&stage, "Binder").1, Some(Toggled::False));
    choose(&mut stage, "Binder");
    assert_eq!(stage.host().selection(), [1, 2, 3]);
    choose(&mut stage, "Sparrenpaar");
    assert_eq!(stage.host().selection(), [2, 3]);
    let assembly = stage.host().session.assemblies()[0].id;
    // What was typed counts for the one it was typed for, also if a click on another one ends it.
    rewrite(&mut stage, "Baugruppe: Name", "Paar");
    choose(&mut stage, "Binder");
    let renamed = json!({"assembly": assembly, "name": "Paar"});
    let edited = stage
        .host()
        .log
        .iter()
        .find(|(id, _)| id == "assembly.edit");
    assert_eq!(edited.map(|(_, params)| params), Some(&renamed));
    assert_eq!(stage.field("Baugruppe: Name").value().unwrap(), "Binder");
    choose(&mut stage, "Paar");
    // A part chosen in the model comes in, and the assembly stays the one that is changed.
    stage.host().select(&[4]);
    stage.run();
    assert_eq!(row(&stage, "Paar").1, Some(Toggled::True));
    stage.click("Auswahl aufnehmen");
    let taken = json!({"assembly": assembly, "elements": [4]});
    assert_eq!(stage.last(), ("assembly.add", taken));

    // A click on one of its parts answers which assembly is meant.
    stage.host().select(&[]);
    stage.write("auflösen\n");
    assert!(stage.pick(Pick::Element(5)));
    assert!(stage.shows("gehört zu keiner Baugruppe"));
    assert!(stage.pick(Pick::Element(4)));
    assert_eq!(
        stage.last(),
        ("assembly.dissolve", json!({"assembly": assembly}))
    );
    // Joined parts move together until the switch is off.
    stage.strike("Shift+J");
    assert_eq!(stage.last(), ("edit.join_mode", json!({"on": false})));
    stage.strike("Shift+J");
    assert_eq!(stage.last(), ("edit.join_mode", json!({"on": true})));
}

/// A wall of 5 m with a window that begins 1 m from its start, 1200 wide and 1000 high on a sill of
/// 900, and a second wall square to it.
fn with_walls() -> Host {
    let mut host = Host::default();
    for (id, params) in [
        (
            "wall.create",
            json!({"start": [0, 0, 0], "end": [5000, 0, 0], "name": "Nordwand"}),
        ),
        (
            "wall.create",
            json!({"start": [9000, 0, 0], "end": [9000, 3000, 0], "name": "Giebel"}),
        ),
        (
            "wall.opening",
            json!({"wall": 1, "position": 1000, "width": 1200, "height": 1000, "sill": 900}),
        ),
    ] {
        host.run(id, &params);
    }
    host.select(&[]);
    host
}

#[test]
fn a_part_links_to_its_wall_without_choosing_the_whole_wall() {
    let mut host = with_walls();
    let views = host.session.constructions();
    let north = views[0].elements[0];
    let gable = views[1].elements[0];
    host.select(&[gable]);
    let mut stage = Stage::with(host, workbench(), [1440.0, 1000.0], 1.0);
    stage.click("Wand 2 bearbeiten …");
    assert_eq!(stage.field("Wand: Name").value().as_deref(), Some("Giebel"));
    assert_eq!(stage.host().selection(), [gable]);
    stage.host().select(&[north, gable]);
    stage.run();
    assert!(!stage.shows("bearbeiten …"));
}

#[test]
fn the_wall_form_marks_the_parts_side_and_edits_its_length() {
    let mut host = Host::default();
    host.run(
        "timberwall.create",
        &json!({
            "points": [[0, 0, 0], [6000, 0, 0], [6000, 6400, 0]], "braces": "none"
        }),
    );
    let wall = &host.session.constructions()[0];
    let side = wall.params["side_parts"]["2"][0].as_u64().unwrap();
    host.select(&[side]);
    let mut stage = Stage::with(host, workbench(), [1440.0, 1000.0], 1.0);
    stage.click("Fachwerkwand 1 bearbeiten …");
    // The lines drawn run 6000 along X and 6400 along Y, regardless of the half-laps at the corner.
    for (side, length) in [(1, "6000"), (2, "6400")] {
        assert_eq!(
            stage
                .field(&format!("Seite {side}: Länge"))
                .value()
                .as_deref(),
            Some(length)
        );
    }
    assert!(stage.shows("Seite 2 (gewählt)") && !stage.shows("Seite 1 (gewählt)"));
    rewrite(&mut stage, "Seite 2: Länge", "40\n");
    assert_eq!(
        stage.field("Seite 2: Länge").value().as_deref(),
        Some("6400")
    );
    assert!(stage.shows("mindestens 400"));
    rewrite(&mut stage, "Seite 2: Länge", "6600\n");
    assert_eq!(
        stage.last(),
        (
            "timberwall.edit",
            json!({
                "timberwall": 1, "side": 2, "length": 6600.0
            })
        )
    );
    assert_eq!(
        stage.host().session.constructions()[0].params["points"][2],
        json!([6000.0, 6600.0])
    );
}

#[test]
fn the_opening_under_the_pointer_has_its_own_editable_values() {
    let mut host = Host::default();
    host.run(
        "timberwall.create",
        &json!({
            "points": [[0, 0, 0], [6000, 0, 0], [6000, 6400, 0]], "braces": "none"
        }),
    );
    for (position, kind) in [(1200, "window"), (2540, "door")] {
        host.run(
            "timberwall.opening",
            &json!({"side": 2, "position": position, "kind": kind}),
        );
    }
    let parts = host.session.constructions()[0].elements.clone();
    host.select(&[]);
    let mut settings = workbench();
    settings
        .layout
        .areas
        .push(Area::new(Content::tools(&[ToolGroup::Wall]), Side::Left));
    let mut stage = Stage::with(host, settings, [1440.0, 1000.0], 1.0);
    let shift = DVec3::new(500.0, -345.0, 100.0);
    let angle = 23_f64.to_radians();
    for (turned, from_back) in [(false, false), (true, true)] {
        if turned {
            stage.host().run(
                "modify.rotate",
                &json!({
                    "elements": parts, "centre": [0, 0, 0], "axis": [0, 0, 1], "angle": angle
                }),
            );
            stage.host().run(
                "modify.move",
                &json!({"elements": parts, "by": shift.to_array()}),
            );
        }
        let carry = |point: DVec3| {
            if !turned {
                return point;
            }
            let (sin, cos) = angle.sin_cos();
            DVec3::new(
                cos * point.x - sin * point.y,
                sin * point.x + cos * point.y,
                point.z,
            ) + shift
        };
        // Side 2 runs in +Y at X=6000; its 140 mm thickness lies towards -X. The two
        // openings start 1200 and 2540 mm along this side, with a 140 mm post between.
        // Z=10 goes through the cut sill of the door, not through the window at Z=900.
        for (along, up, expected) in [(2390.0, 1100.0, "1200"), (2550.0, 10.0, "2540")] {
            let (x, way) = if from_back {
                (5500.0, 1.0)
            } else {
                (6500.0, -1.0)
            };
            let origin = carry(DVec3::new(x, along, up));
            let dir = carry(DVec3::new(x + way, along, up)) - origin;
            let scene = stage.harness.state_mut();
            scene.window.aim_timber_opening(
                &scene.host,
                (origin, dir),
                Some([0.0, f64::INFINITY]),
                None,
            );
            stage.run();
            stage.click("Öffnung in der Wand");
            assert_eq!(
                stage.field("Öffnung: Vom Anfang").value().as_deref(),
                Some(expected)
            );
        }
    }
    rewrite(&mut stage, "Öffnung: Höhe", "1950\n");
    assert_eq!(
        stage.last(),
        (
            "timberwall.opening",
            json!({
                "timberwall": 1, "opening": 2, "height": 1950.0
            })
        )
    );
    rewrite(&mut stage, "Öffnung: Breite", "6400\n");
    assert_eq!(
        stage.field("Öffnung: Breite").value().as_deref(),
        Some("885")
    );
    assert!(stage.shows("Fehler"));
}

#[test]
fn opening_picks_exclude_the_section_cut_and_a_hidden_side_before_ranking() {
    let mut host = Host::default();
    for (number, points, width) in [
        (1, json!([[0, 0, 0], [6000, 0, 0], [6000, 4000, 0]]), 1200),
        (2, json!([[0, 3000, 0], [6000, 3000, 0]]), 1000),
    ] {
        host.run(
            "timberwall.create",
            &json!({"points": points, "braces": "none"}),
        );
        host.run(
            "timberwall.opening",
            &json!({
                "timberwall": number, "side": 1, "position": 1200, "width": width
            }),
        );
    }
    let front = host.session.constructions()[0].params["side_parts"]["1"].clone();
    host.run(
        "roof.create",
        &json!({
            "outline": [[0, 6000, 0], [6000, 6000, 0], [6000, 10000, 0], [0, 10000, 0]],
            "height": 2500, "name": "Dach ohne Hölzer"
        }),
    );
    host.run("roof.frame", &json!({"roof": 1, "timbers": false}));
    let roof = host.session.scene().outlines.last().unwrap().construction;
    host.select(&[]);
    let mut settings = workbench();
    settings
        .layout
        .areas
        .push(Area::new(Content::tools(&[ToolGroup::Wall]), Side::Left));
    let mut stage = Stage::with(host, settings, [1440.0, 1000.0], 1.0);
    // The ray from Y=-1000 meets the openings at distances 1000 and 4000.
    // The section box starts at Y=2800: the nearer opening is outside its span.
    let ray = (DVec3::new(1750.0, -1000.0, 1450.0), DVec3::Y);
    for (span, hide_front, width) in [
        ([0.0, f64::INFINITY], false, "1200"),
        ([3800.0, 4340.0], false, "1000"),
        ([0.0, f64::INFINITY], true, "1000"),
    ] {
        if hide_front {
            stage
                .host()
                .run("edit.show", &json!({"elements": front, "mode": "hide"}));
        }
        let scene = stage.harness.state_mut();
        scene
            .window
            .aim_timber_opening(&scene.host, ray, Some(span), None);
        stage.run();
        stage.click("Öffnung in der Wand");
        assert_eq!(
            stage.field("Öffnung: Breite").value().as_deref(),
            Some(width)
        );
    }
    let scene = stage.harness.state_mut();
    scene.window.show_construction(&mut scene.host, roof);
    stage.run();
    assert_eq!(
        stage.field("Dach: Name").value().as_deref(),
        Some("Dach ohne Hölzer")
    );
    stage
        .harness
        .get_by_role_and_label(Role::ColumnHeader, "Länge, Breite")
        .click();
    stage.run();
    let rows = &stage.harness;
    let row = rows.get_by_role_and_label(Role::Row, "Fachwerkwand 2 · Fensteröffnung (Seite 1) 1");
    row.click();
    stage.run();
    stage.press(Key::Enter);
    // At 1200 + half the 1000-wide opening, 70 into the wall, and halfway from sill to head.
    let looked = stage
        .harness
        .state()
        .look_at
        .as_ref()
        .and_then(|own| own.place);
    assert_eq!(looked, Some((DVec3::new(1700.0, 3070.0, 1500.0), 1200.0)));
}

#[test]
fn walls_and_openings_are_measured_moved_and_taken_away() {
    let mut stage = with_lists(with_walls());
    stage.tab("Konstruktionen");
    let choose = |stage: &mut Stage, name: &str| {
        let rows = &stage.harness;
        rows.get_by_role_and_label(Role::Row, name).click();
        stage.run();
    };
    let opening = {
        let view = &stage.host().session.constructions()[0];
        view.params["openings"][0]["id"].as_u64().unwrap()
    };
    let window = format!("Fensteröffnung {opening}");
    let field = |stage: &Stage, name: &str| stage.field(name).value().unwrap();
    choose(&mut stage, &window);
    let has = ["Vom Anfang", "Breite", "Höhe", "Brüstung"]
        .map(|name| field(&stage, &format!("Öffnung: {name}")));
    assert_eq!(has, ["1000", "1200", "1000", "900"]);
    rewrite(&mut stage, "Öffnung: Vom Anfang", "2,5m\n");
    let moved = json!({"opening": opening, "position": 2500.0});
    assert_eq!(stage.last(), ("wall.opening", moved));
    // The view goes to its middle: 2500 + 1200 / 2 along the wall, 900 + 1000 / 2 above its foot.
    stage.host().select(&[1]);
    stage.run();
    choose(&mut stage, &window);
    assert_eq!(stage.host().selection(), [0; 0]);
    stage.press(Key::Enter);
    let place = stage.harness.state().look_at.clone().unwrap().place;
    assert_eq!(place, Some((DVec3::new(3100.0, 0.0, 1400.0), 1200.0)));

    // What cannot be read changes nothing and is said.
    let count = stage.commands().len();
    rewrite(&mut stage, "Öffnung: Breite", "breit\n");
    assert_eq!(stage.commands().len(), count);
    assert_eq!(field(&stage, "Öffnung: Breite"), "1200");
    assert!(stage.shows("Breite"));
    stage.click("Öffnung entfernen");
    let removed = json!({"opening": opening, "remove": true});
    assert_eq!(stage.last(), ("wall.opening", removed));

    // A wall stands for its timbers, and one of them, chosen in the model, leads back to the wall.
    choose(&mut stage, "Giebel");
    let timbers = stage.host().selection();
    assert!(timbers.len() > 3, "{timbers:?}");
    choose(&mut stage, "Nordwand");
    assert!(!stage.host().selection().contains(&timbers[0]));
    stage.host().select(&timbers[..1]);
    stage.run();
    assert_eq!(field(&stage, "Wand: Name"), "Giebel");
    rewrite(&mut stage, "Wand: Höhe", "2700\n");
    assert_eq!(
        stage.last(),
        ("wall.edit", json!({"wall": 2, "height": 2700.0}))
    );
    // An intermediate low point and two different ends: no one editable height.
    stage.host().run(
        "wall.edit",
        &json!({"wall": 2, "heights": "2310; 2304; 2342"}),
    );
    stage.run();
    choose(&mut stage, "Giebel");
    assert!(stage.shows("Wand: Name") && !stage.shows("Wand: Höhe"));
    // A separate gable sits on a real, editable level plate.
    stage.host().run(
        "wall.edit",
        &json!({"wall":2, "heights":"2700; 4000; 2700", "level_plate":true}),
    );
    stage.run();
    choose(&mut stage, "Giebel");
    assert_eq!(field(&stage, "Wand: Höhe"), "2700");
    rewrite(&mut stage, "Wand: Höhe", "2300\n");
    assert_eq!(
        stage.last(),
        ("wall.edit", json!({"wall":2, "height":2300.0}))
    );
    stage.click("Wand löschen");
    assert_eq!(stage.last(), ("wall.delete", json!({"wall": 2})));
    assert!(stage.shows("Nordwand") && !stage.shows("Giebel"));
}

/// The lap at the joint of two storeys has fields where the wall stands directly on another one, or where it is set.
#[test]
fn the_lap_of_storeys_is_set_at_a_wall_on_a_wall() {
    let mut host = with_walls();
    let upper =
        json!({"start": [0, 0, 2500], "end": [5000, 0, 2500], "height": 2500, "name": "Oben"});
    host.run("wall.create", &upper);
    host.select(&[]);
    let mut stage = with_lists(host);
    stage.tab("Konstruktionen");
    click_row(&mut stage, "Nordwand");
    assert!(stage.shows("Aufbau") && !stage.shows("Überstand Geschossstoß"));
    click_row(&mut stage, "Oben");
    let field = |stage: &Stage, name: &str| stage.field(name).value().unwrap();
    assert_eq!(field(&stage, "Wand: Überstand Geschossstoß"), "0");
    assert_eq!(field(&stage, "Wand: Überstand an"), "Untere Wand");
    rewrite(&mut stage, "Wand: Überstand Geschossstoß", "27\n");
    let told = json!({"wall": 3, "storey_lap": 27.0});
    assert_eq!(stage.last(), ("wall.frame", told));
    rewrite(&mut stage, "Wand: Überstand an", "Obere Wand\n");
    let told = json!({"wall": 3, "storey_lap_on": "upper"});
    assert_eq!(stage.last(), ("wall.frame", told));
    assert_eq!(field(&stage, "Wand: Überstand an"), "Obere Wand");
    // It no longer stands on it, but the value is still set.
    stage
        .host()
        .run("wall.edit", &json!({"wall": 3, "base": 2600}));
    stage.run();
    assert_eq!(field(&stage, "Wand: Überstand Geschossstoß"), "27");
}

#[test]
fn the_sheets_of_a_wall_are_fastened_below_the_list() {
    let mut stage = with_lists(with_walls());
    stage.tab("Konstruktionen");
    click_row(&mut stage, "Nordwand");
    let wall = {
        let view = &stage.host().session.constructions()[0];
        view.params["walls"][0].clone()
    };
    let layer = wall["sheet_layers"][0]["layer"].clone();
    assert!(!stage.shows("Durchmesser x Länge"));
    choose_in_box(&mut stage, "Befestigung", "Klammern");
    let told = |key: &str, value: serde_json::Value| {
        let mut params = json!({"elements": wall["elements"], "layer": layer});
        params[key] = value;
        ("sheathing.fasten", params)
    };
    assert_eq!(stage.last(), told("kind", json!("staple")));
    rewrite(&mut stage, "Befestigung: Abstand am Rand", "75\n");
    assert_eq!(stage.last(), told("edge", json!(75.0)));
    rewrite(&mut stage, "Befestigung: Durchmesser x Länge", "1,8x65\n");
    assert_eq!(stage.last(), told("size", json!("1,8x65")));
    let size = stage.field("Befestigung: Durchmesser x Länge").value();
    assert_eq!(size.unwrap(), "1,8x65");
    choose_in_box(&mut stage, "Befestigung", "Nicht befestigt");
    assert_eq!(stage.last(), told("kind", json!("none")));
    assert!(!stage.shows("Durchmesser x Länge"));
}

/// On a screen at 125 %, where a carpenter clicked it six times and could not write.
#[test]
fn a_field_takes_a_click_on_its_whole_width() {
    let mut settings = Settings::default();
    for area in &mut settings.layout.areas {
        if area.content == Content::Lists {
            (area.visible, area.size) = (true, 420.0);
        }
    }
    let mut stage = Stage::with(with_walls(), settings, [1536.0, 816.0], 1.25);
    stage.tab("Konstruktionen");
    click_row(&mut stage, "Nordwand");
    choose_in_box(&mut stage, "Befestigung", "Schrauben");
    for name in ["Durchmesser x Länge", "Abstand am Rand"] {
        let name = format!("Befestigung: {name}");
        stage.field(&name).scroll_to_me();
        stage.run();
        // What is written in stands in a frame that is 7 wider on each side, and behind it is the unit.
        let inside = stage.field(&name).rect();
        for x in [
            inside.left() - 5.0,
            inside.left() + 1.0,
            inside.center().x,
            inside.right() - 1.0,
            inside.right() + 5.0,
        ] {
            press(&mut stage, pos2(x, inside.center().y));
            let has_focus = stage.field(&name).is_focused();
            assert!(has_focus, "{name} at {x} of {inside:?}");
            stage.press(Key::Escape);
        }
    }
}

/// With all the fields of a wall in elements with staples. The row is between the head of the list and the first field.
#[test]
fn the_row_of_a_wall_stays_above_its_fields_in_a_small_window() {
    let german = ("Konstruktionen", "Wand: Name", "Befestigung: Randabstand");
    let english = ("Constructions", "Wall: Name", "Held by: Distance from edge");
    for size in [[1280.0, 800.0], [1067.0, 667.0]] {
        for (language, (tab, first, last)) in
            [(Language::German, german), (Language::English, english)]
        {
            let mut settings = Settings {
                language,
                ..Settings::default()
            };
            for area in &mut settings.layout.areas {
                area.visible |= area.content == Content::Lists;
            }
            let mut host = with_walls();
            let sheets = json!({"start": [0, 9000, 0], "end": [5000, 9000, 0], "name": "Nord", "layers": "platte 15 OSB; ständer 160"});
            host.run("wall.create", &sheets);
            host.run("wall.divide", &json!({"wall": 3, "longest": 2600}));
            let wall = host.session.constructions();
            let wall = wall
                .iter()
                .flat_map(|own| own.params["walls"].as_array().unwrap());
            let wall = wall.clone().find(|own| own["name"] == "Nord").unwrap();
            let staples = json!({"elements": wall["elements"], "kind": "staple"});
            host.run("sheathing.fasten", &staples);
            let ids = wall["elements"].as_array().unwrap().iter();
            let ids: Vec<u64> = ids.map(|id| id.as_u64().unwrap()).collect();
            host.select(&[]);
            let mut stage = Stage::with(host, settings, size, 1.0);
            stage.tab(tab);
            stage.host().select(&ids);
            stage.run();
            stage.run();
            let head = stage.harness.get_by_role_and_label(Role::Tab, tab).rect();
            let row = stage
                .harness
                .get_by_role_and_label(Role::Row, "Nord")
                .rect();
            let (first, last) = (stage.field(first).rect(), stage.field(last).rect());
            let is_between = head.bottom() <= row.top() && row.bottom() <= first.top();
            assert!(is_between, "{size:?} {language:?}: {head} {row} {first}");
            // With the keyboard one gets to the last field too.
            assert!(first.top() < last.top(), "{first} {last}");
        }
    }
}

#[test]
fn groups_of_details_are_seen_changed_and_given_to_walls() {
    let mut stage = with_lists(with_walls());
    stage.tab("Detailgruppen");
    click_row(&mut stage, "Holzrahmen 200");
    let own = "Holzrahmen 200";
    stage.click("Neue Wände damit bauen");
    assert_eq!(stage.last(), ("detail.choose", json!({"name": own})));

    // The values of a detail stand below its picture, and only the changed one is sent.
    find(&mut stage, "Ecke");
    let rule = |key: &str, value: serde_json::Value| {
        let mut rule = json!({"name": own, "situation": "corner"});
        rule[key] = value;
        ("detail.rule", rule)
    };
    rewrite(&mut stage, "Ecke: Überstand der Nagelbasis", "50\n");
    assert_eq!(stage.last(), rule("reach", json!(50.0)));
    choose_in_box(&mut stage, "Nagelbasis", "Keine");
    assert_eq!(stage.last(), rule("base", json!("none")));
    rewrite(&mut stage, "Ecke: Weiteres mit dem Namen", "Schmal\n");
    assert_eq!(stage.last(), rule("detail", json!("Schmal")));
    // What was made is open at once.
    choose_in_box(&mut stage, "Nagelbasis", "Ständer flach");
    let mut second = rule("base", json!("flat")).1;
    second["detail"] = json!("Schmal");
    assert_eq!(stage.last(), ("detail.rule", second));

    // A new wall is offered the chosen group, and which build-up it gets is left to the group.
    stage.press(Key::Escape);
    stage.write("wand\n0;6000;0\n4000;6000;0\r");
    let (command, params) = stage.last();
    assert_eq!((command, &params["details"]), ("wall.create", &json!(own)));
    assert_eq!(params.get("build_up"), None);

    // A wall that is there gets the group, and the detail of its end.
    stage.tab("Konstruktionen");
    click_row(&mut stage, "Nordwand");
    choose_in_box(&mut stage, "Detailgruppe", own);
    let told = json!({"wall": 1, "details": own});
    assert_eq!(stage.last(), ("wall.edit", told));
    choose_in_box(&mut stage, "Ende", "Schmal");
    let told = json!({"wall": 1, "end_detail": "Schmal"});
    assert_eq!(stage.last(), ("wall.edit", told));

    // A changed group: the walls that are older are said and brought along.
    stage.tab("Detailgruppen");
    find(&mut stage, "Tür");
    find(&mut stage, "Schwelle läuft durch");
    let door = json!({"name": own, "situation": "door", "plate_through": false});
    assert_eq!(stage.last(), ("detail.rule", door));
    find(&mut stage, "2 ältere Wände auf diesen Stand bringen");
    let (command, params) = stage.last();
    assert_eq!((command, &params["details"]), ("wall.edit", &json!(own)));
    assert!(!stage.shows("auf diesen Stand bringen"));
}

/// The ticks and fields for screws between elements, and the way back for a row somebody changed.
#[test]
fn elements_are_screwed_together_with_the_mouse() {
    let mut host = with_walls();
    // The stud before the joint ends 360 behind the heads, the driver needs 150 + 110.
    host.run("wall.joint", &json!({"wall": 1, "position": 4200}));
    host.select(&[]);
    let mut stage = with_lists(host);
    stage.tab("Detailgruppen");
    click_row(&mut stage, "Holzrahmen 200");
    find(&mut stage, "Elementstoß");
    find(&mut stage, "Verschrauben");
    let told = json!({"name": "Holzrahmen 200", "situation": "joint", "screw": "usual"});
    assert_eq!(stage.last(), ("detail.rule", told));

    // The timber beside the bottom plate goes and comes back with one tick, as the group had it.
    find(&mut stage, "Wandfuß");
    let foot = json!({"name": "Holzrahmen 200", "situation": "foot"});
    for (size, on) in [("none", None), ("60x60", Some("floor"))] {
        find(&mut stage, "Mit Anschlagholz");
        let mut told = foot.clone();
        told["foot_batten"] = json!(size);
        if let Some(on) = on {
            told["foot_batten_on"] = json!(on);
        }
        assert_eq!(stage.last(), ("detail.rule", told));
    }

    // The button of a wall asks for the values, for this wall alone.
    stage.tab("Konstruktionen");
    click_row(&mut stage, "Nordwand");
    find(&mut stage, "Elemente verschrauben");
    stage.write("Elementstoß\n8\r");
    let (command, params) = stage.last();
    assert_eq!(command, "wall.screws");
    assert_eq!(params["situation"], "joint");
    assert_eq!(params["screw"], "8");
    let done = stage.host().run("wall.screws", &json!({}));
    let of = done["rules"].as_array().unwrap().iter();
    let of: Vec<_> = of.map(|rule| rule["wall"].as_u64()).collect();
    assert_eq!(of, [Some(1)]);
    // From then on the wall has a field for it.
    rewrite(&mut stage, "Wand: Schrauben Elementstoß", "10x110\n");
    let told = json!({"wall": 1, "situation": "joint", "screw": "10x110"});
    assert_eq!(stage.last(), ("wall.screws", told));
    rewrite(&mut stage, "Wand: Schrauben Elementstoß", "breit\n");
    assert!(stage.shows("So schreiben wie 8 oder 8x110"));

    // A row changed by hand has a button that gives it back.
    let back = "Wieder der Regel folgen";
    let rows = stage.host().run("wall.screws", &json!({"wall": 1}));
    let joint = rows["rows"][0]["joint"].as_u64().unwrap();
    let joints = stage.host().session.joints();
    let row = joints.iter().find(|own| own.id == joint).unwrap();
    stage.host().select(&row.elements[..1]);
    stage.run();
    assert!(!stage.shows(back));
    let params = json!({"joint": joint, "params": {"count": 3}});
    stage.host().run("joint.edit", &params);
    stage.run();
    find(&mut stage, back);
    let told = json!({"joint": joint, "follow": true});
    assert_eq!(stage.last(), ("wall.screws", told));
    assert!(!stage.shows(back));
}

#[test]
fn a_detail_is_taken_from_a_sample_and_its_parts_are_held_otherwise() {
    let mut stage = with_lists(with_walls());
    stage.tab("Detailgruppen");
    click_row(&mut stage, "Holzrahmen 200");
    let own = |more: serde_json::Value| {
        let mut params = json!({"name": "Holzrahmen 200", "situation": "window"});
        let all = params.as_object_mut().unwrap();
        all.extend(more.as_object().unwrap().clone());
        params
    };
    // Only what can be drawn has the two buttons.
    find(&mut stage, "Wandfuß");
    assert!(!stage.shows("Muster aufstellen"));
    find(&mut stage, "Fenster");
    find(&mut stage, "Muster aufstellen");
    let plain = own(json!({}));
    assert_eq!(stage.last(), ("detail.sample", plain));
    // It is on the screen: a wall of 3000 by 2500 beside the others.
    let (middle, around) = stage
        .harness
        .state()
        .look_at
        .clone()
        .unwrap()
        .place
        .unwrap();
    assert_eq!((middle.z, around), (1250.0, 1500.0));
    find(&mut stage, "Gezeichnetes Detail übernehmen");
    let drawn = own(json!({"detail": "Gezeichnet"}));
    assert_eq!(stage.last(), ("detail.draw", drawn));

    // It is the usual one now and open, with a sentence and three choices for every part.
    assert!(stage.shows("Teil 1, Ständer: "));
    choose_in_box(&mut stage, "Längs der Wand (1)", "Bleibt oben oder rechts");
    let held = own(json!({"part": 1, "along": "far"}));
    assert_eq!(stage.last(), ("detail.part", held));
}

/// A wall of a wood that is in no list is not hung, and the button leads to where its density is entered.
#[test]
fn an_element_of_unknown_density_says_so_and_leads_to_the_materials() {
    let mut host = Host::default();
    let wall = json!({"start": [0, 0, 0], "end": [4000, 0, 0], "name": "Nordwand", "layers": "ständer 160 Eibe"});
    host.run("wall.create", &wall);
    host.run("wall.divide", &json!({"wall": 1, "longest": 3000.0}));
    host.select(&[]);
    let mut stage = with_lists(host);
    stage.tab("Konstruktionen");
    let rows = &stage.harness;
    rows.get_by_role_and_label(Role::Row, "Nordwand / 1")
        .click();
    stage.run();
    assert!(stage.shows("Am Kran (experimentell)"));
    assert!(stage.window().marks().tags.is_empty());
    // A tab has the same name.
    let buttons = &stage.harness;
    buttons
        .get_by_role_and_label(Role::Button, "Materialien")
        .click();
    stage.run();
    assert_eq!(stage.last().0, "material.list");
}

/// A wall of 5000 in elements of up to 3000: the joint is at the stud at 2500.
#[test]
fn elements_of_a_wall_stand_below_it_and_are_moved_there() {
    fn row(stage: &mut Stage, name: &str) {
        let rows = &stage.harness;
        rows.get_by_role_and_label(Role::Row, name).click();
        stage.run();
    }
    let mut stage = with_lists(with_walls());
    stage.tab("Konstruktionen");
    row(&mut stage, "Nordwand");
    stage.click("In Elemente teilen");
    let told = json!({"wall": 1, "remove": false});
    assert_eq!(stage.last(), ("wall.divide", told));
    rewrite(&mut stage, "Wand: Größte Elementlänge", "3m\n");
    let told = json!({"wall": 1, "longest": 3000.0});
    assert_eq!(stage.last(), ("wall.divide", told));

    // An element leads to its parts and they to it, and one part to the wall.
    row(&mut stage, "Nordwand / 2");
    let parts = stage.host().selection();
    let assembly = stage.host().session.assemblies().remove(1);
    let own: std::collections::BTreeSet<u64> = assembly.elements.into_iter().collect();
    assert_eq!(parts, own.into_iter().collect::<Vec<_>>());
    let begins = "Element: Vom Anfang";
    assert_eq!(stage.field(begins).value().unwrap(), "2500");
    stage.host().select(&parts[..1]);
    stage.run();
    assert_eq!(stage.field("Wand: Name").value().unwrap(), "Nordwand");

    // Moving the joint puts one there by hand, and only such a joint can be taken away.
    row(&mut stage, "Nordwand / 2");
    assert!(!stage.shows("Stoß entfernen"));
    rewrite(&mut stage, begins, "2700\n");
    let told = json!({"wall": 1, "position": 2700.0});
    assert_eq!(stage.last(), ("wall.joint", told));
    row(&mut stage, "Nordwand / 2");
    assert_eq!(stage.field(begins).value().unwrap(), "2700");
    stage.click("Stoß entfernen");
    let told = json!({"wall": 1, "joint": 1, "remove": true});
    assert_eq!(stage.last(), ("wall.joint", told));
    row(&mut stage, "Nordwand");
    stage.click("In Elemente teilen");
    assert_eq!(stage.last().1, json!({"wall": 1, "remove": true}));
    assert!(!stage.shows("Nordwand / 2"));
}

/// Two gable roofs of 6 by 4 m at 45 degrees, the second one without timbers. With 400 mm over the
/// eaves and 300 and 250 mm over its gables a surface is 6550 mm long and 2400 * sqrt(2) = 3394.1 mm
/// high, so both together have 6.55 * 3.3941 * 2 = 44.46 m².
#[test]
fn roofs_are_measured_changed_and_taken_away() {
    let mut host = Host::default();
    for (y, name) in [(0, "Haupthaus"), (9000, "Anbau")] {
        let corners = [
            [0, y, 0],
            [6000, y, 0],
            [6000, y + 4000, 0],
            [0, y + 4000, 0],
        ];
        let roof = json!({"outline": corners, "height": 2500, "name": name, "overhang": 400,
            "verge": 300, "pitch": std::f64::consts::FRAC_PI_4});
        host.run("roof.create", &roof);
    }
    for (y, kind) in [(1000, "window"), (10_000, "chimney")] {
        let opening = json!({"at": [3000, y, 3500], "kind": kind});
        host.run("roof.opening", &opening);
    }
    let dormer = json!({"at": [3000, 3700, 2800], "width": 1200, "height": 700, "window": false});
    host.run("roof.dormer", &dormer);
    host.run("roof.frame", &json!({"roof": 2, "timbers": false}));
    host.run("roof.edit", &json!({"roof": 2, "side": 2, "overhang": 250}));
    host.select(&[]);
    let bare = host.session.scene().outlines.last().unwrap().construction;
    let mut stage = with_lists(host);
    stage.tab("Konstruktionen");
    // The timbers lead to their roof, and the edges of a roof without timbers do.
    stage.host().select(&[1]);
    stage.run();
    let field = |stage: &Stage, name: &str| stage.field(&format!("Dach: {name}")).value().unwrap();
    assert_eq!(field(&stage, "Name"), "Haupthaus");
    let scene = stage.harness.state_mut();
    scene.window.show_construction(&mut scene.host, bare);
    stage.run();
    assert_eq!(stage.host().selection(), [0; 0]);
    assert_eq!(stage.window().marks().construction, Some(bare));
    let has = ["Name", "Neigung", "Überstand", "Ortgang"].map(|name| field(&stage, name));
    // The gables have no overhang in common.
    assert_eq!(has, ["Anbau", "45", "400", ""]);
    assert!(stage.shows("Fläche: 44,46 m²") && stage.shows("First: 6,55 m"));
    rewrite(&mut stage, "Dach: Neigung", "30\n");
    let (id, params) = stage.last();
    let pitch = params["pitch"].as_f64().unwrap().to_degrees();
    assert_eq!((id, &params["roof"]), ("roof.edit", &json!(2)));
    assert!((pitch - 30.0).abs() < 1e-9);
    // Its outline is a rectangle, so it has a length and a width.
    let sizes = ["Länge", "Breite"].map(|name| field(&stage, name));
    assert_eq!(sizes, ["6000", "4000"]);
    rewrite(&mut stage, "Dach: Breite", "4,2m\n");
    let wider = json!({"roof": 2, "width": 4200.0});
    assert_eq!(stage.last(), ("roof.edit", wider));
    stage.host().run("edit.undo", &json!({}));
    stage.run();
    // Its opening has the number 1 as that of the main roof.
    let rows = &stage.harness;
    rows.get_by_role_and_label(Role::Row, "Schornstein 1")
        .click();
    stage.run();
    rewrite(&mut stage, "Dachöffnung: Ab Traufe", "700\n");
    let higher = json!({"roof": 2, "opening": 1, "up": 700.0});
    assert_eq!(stage.last(), ("roof.opening", higher));
    let up = stage.field("Dachöffnung: Ab Traufe").value().unwrap();
    assert_eq!(up, "700");
    stage.click("Öffnung entfernen");
    let removed = json!({"roof": 2, "opening": 1, "remove": true});
    assert_eq!(stage.last(), ("roof.opening", removed));
    assert!(stage.shows("Fenster 1") && !stage.shows("Schornstein 1"));
    // A dormer stands under its roof in the same way.
    let rows = &stage.harness;
    rows.get_by_role_and_label(Role::Row, "Gaube 1").click();
    stage.run();
    rewrite(&mut stage, "Gaube: Höhe", "650\n");
    let lower = json!({"roof": 1, "dormer": 1, "height": 650.0});
    assert_eq!(stage.last(), ("roof.dormer", lower));
    assert_eq!(stage.field("Gaube: Höhe").value().unwrap(), "650");
    // Its kind is changed by its word, and only a roof with a ridge reaches over the cheeks.
    assert_eq!(
        stage.field("Gaube: Dach der Gaube").value().unwrap(),
        "Schleppgaube"
    );
    assert!(!stage.shows("Überstand an den Wangen"));
    rewrite(&mut stage, "Gaube: Dach der Gaube", "satteldach\n");
    let gable = json!({"roof": 1, "dormer": 1, "kind": "gable"});
    assert_eq!(stage.last(), ("roof.dormer", gable));
    rewrite(&mut stage, "Gaube: Überstand an den Wangen", "120\n");
    let wide = json!({"roof": 1, "dormer": 1, "side_overhang": 120.0});
    assert_eq!(stage.last(), ("roof.dormer", wide));
    stage.click("Gaube entfernen");
    let removed = json!({"roof": 1, "dormer": 1, "remove": true});
    assert_eq!(stage.last(), ("roof.dormer", removed));
    // The earlier joint notices may still name the dormer. Its row must be gone.
    assert!(
        stage
            .harness
            .query_by_role_and_label(Role::Row, "Gaube 1")
            .is_none()
    );
    // So does the main roof that a porch ends at, beside the window.
    let porch = [
        [4000, -3000, 0],
        [5600, -3000, 0],
        [5600, 0, 0],
        [4000, 0, 0],
    ];
    let porch = json!({"outline": porch, "height": 2500, "pitch": std::f64::consts::FRAC_PI_4});
    stage.host().run("roof.create", &porch);
    stage
        .host()
        .run("roof.join", &json!({"roof": 3, "main": 1}));
    stage.run();
    let rows = &stage.harness;
    rows.get_by_role_and_label(Role::Row, "Endet an Dach 1")
        .click();
    stage.run();
    rewrite(&mut stage, "Endet an Dach: Dicke", "60\n");
    let thicker = json!({"roof": 3, "main": 1, "thickness": 60.0});
    assert_eq!(stage.last(), ("roof.join", thicker));
    let thickness = stage.field("Endet an Dach: Dicke").value().unwrap();
    assert_eq!(thickness, "60");
    // The command measures the solids. While these are being built the window says so instead of standing still. It goes on
    // only in the drawing that it was meant for, which an agent may change meanwhile, and only if nobody gave it up.
    for (thickness, is_changed, is_given_up) in
        [(70, false, true), (90, false, false), (80, true, false)]
    {
        let count = stage.commands().len();
        stage.host().is_working = true;
        rewrite(
            &mut stage,
            "Endet an Dach: Dicke",
            &format!("{thickness}\n"),
        );
        assert!(stage.shows("Die Hölzer werden noch berechnet"));
        assert_eq!(stage.commands().len(), count);
        if is_changed {
            let beam = json!({"start": [0, 0, 0], "end": [1000, 0, 0], "width": 60, "height": 60});
            stage.host().run("beam.create", &beam);
            stage.host().run("edit.undo", &json!({}));
        }
        if is_given_up {
            stage.press(Key::Escape);
        }
        stage.host().is_working = false;
        stage.run();
        assert!(!stage.shows("Die Hölzer werden noch berechnet"));
        assert_eq!(stage.shows("Der Befehl ist nicht gelaufen"), is_changed);
        let ran = usize::from(!is_changed && !is_given_up);
        assert_eq!(stage.commands().len(), count + ran);
    }
    let thicker = json!({"roof": 3, "main": 1, "thickness": 90.0});
    assert_eq!(stage.last(), ("roof.join", thicker));
    stage.click("Dächer trennen");
    let parted = json!({"roof": 3, "main": 1, "remove": true});
    assert_eq!(stage.last(), ("roof.join", parted));
    assert!(!stage.shows("Endet an Dach 1"));
    stage.host().run("roof.delete", &json!({"roof": 3}));
    stage.run();
    // A click on an edge says which roof is meant.
    stage.write("dachweg\n");
    assert!(stage.pick(Pick::Construction(bare)));
    assert_eq!(stage.last(), ("roof.delete", json!({"roof": 2})));
    stage
        .harness
        .get_by_role_and_label(Role::Row, "Haupthaus")
        .click();
    stage.run();
    assert!(stage.host().selection().len() > 10);
    // 6600 from verge to verge in elements of up to 4500: three on each side, as the window is in the way of a joint in
    // the middle. The second joint is moved from the left end of the side that the chosen element lies on.
    stage.click("Dach in Elemente teilen");
    let told = json!({"roof": 1, "remove": false});
    assert_eq!(stage.last(), ("roof.divide", told));
    rewrite(&mut stage, "Dach: Größte Elementbreite", "4,5m\n");
    let told = json!({"roof": 1, "widest": 4500.0});
    assert_eq!(stage.last(), ("roof.divide", told));
    let rows = &stage.harness;
    rows.get_by_role_and_label(Role::Row, "Haupthaus / 5")
        .click();
    stage.run();
    rewrite(&mut stage, "Element: Vom linken Ende", "1600\n");
    let told = json!({"roof": 1, "side": 3, "position": 1600.0});
    assert_eq!(stage.last(), ("roof.joint", told));
    stage
        .harness
        .get_by_role_and_label(Role::Row, "Haupthaus")
        .click();
    stage.run();
    let button = |stage: &Stage| {
        let buttons = &stage.harness;
        buttons
            .get_by_role_and_label(Role::Button, "Dach löschen")
            .click();
    };
    button(&stage);
    stage.run();
    assert_eq!(stage.last(), ("roof.delete", json!({"roof": 1})));
    assert!(stage.host().session.elements().is_empty());
}

/// Two floors with an opening each. Both openings have the number 1.
#[test]
fn floors_and_their_openings_are_changed_and_taken_away() {
    let mut host = Host::default();
    for (y, name, kind) in [(0, "Erdgeschoss", "stairs"), (9000, "Anbau", "chimney")] {
        let corners = [
            [0, y, 0],
            [6000, y, 0],
            [6000, y + 4000, 0],
            [0, y + 4000, 0],
        ];
        let floor = json!({"outline": corners, "height": 2500, "name": name});
        host.run("floor.create", &floor);
        let opening = json!({"at": [3000, y + 2000, 2700], "kind": kind});
        host.run("floor.opening", &opening);
    }
    host.run("floor.girder", &json!({"from": [3000, 12_000, 0]}));
    host.select(&[]);
    let mut stage = with_lists(host);
    stage.tab("Konstruktionen");
    // The timbers lead to their floor.
    stage.host().select(&[1]);
    stage.run();
    let field = |stage: &Stage, name: &str| stage.field(name).value().unwrap();
    let has = ["Name", "Unterkante Balken", "Abstand"].map(|name| format!("Decke: {name}"));
    let has = has.map(|name| field(&stage, &name));
    assert_eq!(has, ["Erdgeschoss", "2500", "625"]);
    rewrite(&mut stage, "Decke: Unterkante Balken", "2600\n");
    let raised = json!({"floor": 1, "height": 2600.0});
    assert_eq!(stage.last(), ("floor.edit", raised));
    rewrite(&mut stage, "Decke: Abstand", "500\n");
    let closer = json!({"floor": 1, "spacing": 500.0});
    assert_eq!(stage.last(), ("floor.frame", closer));

    // 6 m of joists in elements of up to 3 m: two, and the joint between them is moved in the list.
    stage.click("Decke in Elemente teilen");
    let told = json!({"floor": 1, "remove": false});
    assert_eq!(stage.last(), ("floor.divide", told));
    rewrite(&mut stage, "Decke: Größte Elementbreite", "3,1m\n");
    let told = json!({"floor": 1, "widest": 3100.0});
    assert_eq!(stage.last(), ("floor.divide", told));
    let rows = &stage.harness;
    rows.get_by_role_and_label(Role::Row, "Erdgeschoss / 2")
        .click();
    stage.run();
    rewrite(&mut stage, "Element: Vom ersten Rand", "2800\n");
    let told = json!({"floor": 1, "position": 2800.0});
    assert_eq!(stage.last(), ("floor.joint", told));
    // How it hangs stands in words below the list, and in the view at its four slings and its centre of gravity. The last
    // mark is where one measures from.
    let rows = &stage.harness;
    rows.get_by_role_and_label(Role::Row, "Erdgeschoss / 2")
        .click();
    stage.run();
    assert!(stage.shows("Am Kran (experimentell)"));
    let tags = stage.window().marks().tags;
    assert_eq!(tags.len(), 6);
    // The floors were 1 and 2. This one had three elements first, 1, 3 and 4, and has two now.
    assert!(tags[4].text.starts_with("Nr. 3, S "), "{tags:?}");
    assert_eq!(tags[5].text, "0");

    let rows = &stage.harness;
    rows.get_by_role_and_label(Role::Row, "Schornstein 1")
        .click();
    stage.run();
    rewrite(&mut stage, "Deckenöffnung: Abstand ringsum", "80\n");
    let wider = json!({"floor": 2, "opening": 1, "clear": 80.0});
    assert_eq!(stage.last(), ("floor.opening", wider));
    stage.click("Öffnung entfernen");
    let removed = json!({"floor": 2, "opening": 1, "remove": true});
    assert_eq!(stage.last(), ("floor.opening", removed));
    assert!(stage.shows("Treppenloch 1") && !stage.shows("Schornstein 1"));

    let rows = &stage.harness;
    rows.get_by_role_and_label(Role::Row, "Unterzug 1").click();
    stage.run();
    rewrite(&mut stage, "Unterzug: Stützenabstand", "2500\n");
    let closer = json!({"floor": 2, "girder": 1, "spacing": 2500.0});
    assert_eq!(stage.last(), ("floor.girder", closer));
    stage.click("Unterzug entfernen");
    let removed = json!({"floor": 2, "girder": 1, "remove": true});
    assert_eq!(stage.last(), ("floor.girder", removed));
    let rows = &stage.harness;
    rows.get_by_role_and_label(Role::Row, "Anbau").click();
    stage.run();
    let buttons = &stage.harness;
    buttons
        .get_by_role_and_label(Role::Button, "Decke löschen")
        .click();
    stage.run();
    assert_eq!(stage.last(), ("floor.delete", json!({"floor": 2})));
}

/// The window knows of a stair only what the session says of it and what its commands take.
#[test]
fn a_stair_is_changed_by_the_values_that_the_session_says() {
    let mut host = Host::default();
    for y in [0, 5000] {
        let stair = json!({"start": [0, y, 0], "to": [4000, y, 0], "height": 2700});
        host.run("stair.create", &stair);
    }
    let wound = json!({"start": [0, 9000, 0], "to": [4000, 9000, 0], "height": 2700,
        "form": "quarter_winding"});
    host.run("stair.create", &wound);
    host.select(&[]);
    let mut stage = with_lists(host);
    stage.tab("Konstruktionen");
    // How narrow its steps get is no value to type, so it stands in its row only.
    let row = stage
        .harness
        .get_by_role_and_label(Role::Row, "Treppe 3")
        .rect();
    stage.harness.hover_at(row.center());
    for _ in 0..60 {
        stage.harness.step();
    }
    let narrow = stage.told("schmalste Stufe an der Innenwange");
    let is_told =
        narrow.contains("Innenwange 110,2 mm") && narrow.contains("neben dem Pfosten 89,7 mm");
    assert!(is_told, "{narrow}");
    let rows = &stage.harness;
    rows.get_by_role_and_label(Role::Row, "Treppe 2").click();
    stage.run();
    // Two strings, 14 treads and the last one, 15 risers.
    assert_eq!(stage.host().selection(), Vec::from_iter(33..=64));
    // 2700 are 15 rises of 180. A stride of 630 leaves 630 - 2 x 180 = 270 for the going, and up to
    // the last front edge there are 14 of them.
    let has = [
        ("Name", "Treppe 2"),
        ("Geschosshöhe", "2700"),
        ("Laufbreite", "900"),
        ("Anzahl der Steigungen", "15"),
        ("Steigung", "180"),
        ("Auftritt", "270"),
        ("Lauflänge", "3780"),
        ("Form", "Gerade"),
    ];
    for (label, value) in has {
        let label = format!("Treppe: {label}");
        assert_eq!(stage.field(&label).value().unwrap(), value, "{label}");
    }
    rewrite(&mut stage, "Treppe: Anzahl der Steigungen", "16\n");
    let more = json!({"stair": 2, "steps": 16});
    assert_eq!(stage.last(), ("stair.edit", more));
    rewrite(&mut stage, "Treppe: Form", "halbe\n");
    let turned = json!({"stair": 2, "form": "half_landing"});
    assert_eq!(stage.last(), ("stair.edit", turned));
    let buttons = &stage.harness;
    buttons
        .get_by_role_and_label(Role::Button, "Treppe löschen")
        .click();
    stage.run();
    assert_eq!(stage.last(), ("stair.delete", json!({"stair": 2})));
}

/// Its number of posts on each side is not that of all its posts, and its gaps are changed as they are typed.
#[test]
fn a_railing_is_changed_by_the_values_that_the_session_says() {
    let mut host = Host::default();
    let line = json!([[0, 0, 2700], [5000, 0, 2700], [5000, 3000, 2700]]);
    host.run(
        "railing.create",
        &json!({"line": line, "posts": 1, "gaps": "1000;1900"}),
    );
    host.select(&[]);
    let mut stage = with_lists(host);
    stage.tab("Konstruktionen");
    let rows = &stage.harness;
    rows.get_by_role_and_label(Role::Row, "Umwehrung 1").click();
    stage.run();
    for (label, value) in [
        ("Name", "Umwehrung 1"),
        ("Oberkante des Handlaufs über dem Boden", "900"),
        ("Pfosten dazwischen auf jedem geraden Stück", "1"),
        ("Füllung", "Senkrechte Stäbe"),
        ("Höhe des Bodens", "2700"),
    ] {
        let label = format!("Umwehrung: {label}");
        assert_eq!(stage.field(&label).value().unwrap(), value, "{label}");
    }
    let gaps = "Umwehrung: Lücken, je von und bis entlang der Linie, zum Beispiel 2000;2900";
    assert_eq!(stage.field(gaps).value().unwrap(), "1000;1900");
    rewrite(&mut stage, gaps, "1000;2000 5500;6500\n");
    let wider = json!({"railing": 1, "gaps": "1000;2000 5500;6500"});
    assert_eq!(stage.last(), ("railing.edit", wider));
    rewrite(&mut stage, "Umwehrung: Füllung", "liegende\n");
    let rails = json!({"railing": 1, "infill": "rails"});
    assert_eq!(stage.last(), ("railing.edit", rails));
}
