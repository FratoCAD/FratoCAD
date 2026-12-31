//! Inspector, lists, files, messages, and the arrangement of the window.

#[path = "interface/arrangement.rs"]
mod arrangement;
#[path = "interface/attributes.rs"]
mod attributes;
#[path = "interface/building.rs"]
mod building;
#[path = "interface/drawings.rs"]
mod drawings;
#[path = "interface/foam.rs"]
mod foam;
mod host;
#[path = "interface/lists.rs"]
mod lists;
#[path = "interface/properties.rs"]
mod properties;
mod stage;

use std::collections::HashMap;

use egui::{
    Event, Key, Modifiers, Pos2, Rect,
    accesskit::{Role, Toggled},
    epaint::text::MissingGlyphPolicy,
    pos2, vec2,
};
use egui_kittest::kittest::{NodeT, Queryable};
use frato_command::{CommandGroup, CommandHost, CommandSpec, Language, Message, Text};
use frato_geom::DVec3;
use frato_ui::{
    Area, Buttons, Choose, Content, FileKind, FileReply, Layout, Marks, Pick, Settings, Side,
    ToolGroup,
};
use host::Host;
use serde_json::json;
use stage::{Stage, chosen, struck};

/// Command bar and tools at the top, more tools on the left, lists on the right, properties below
/// the model.
fn workbench() -> Settings {
    let upper = [
        ToolGroup::File,
        ToolGroup::Edit,
        ToolGroup::Create,
        ToolGroup::Move,
        ToolGroup::Change,
    ];
    let side = [
        ToolGroup::View,
        ToolGroup::Cut,
        ToolGroup::Joint,
        ToolGroup::List,
    ];
    let areas = vec![
        Area::new(Content::CommandBar, Side::Top),
        Area::new(Content::tools(&upper), Side::Top),
        Area::new(Content::Status, Side::Bottom),
        Area::new(Content::Lists, Side::Right),
        Area::new(Content::tools(&side), Side::Left),
        Area::new(Content::Inspector, Side::Bottom),
    ];
    Settings {
        layout: Layout { areas },
        ..Settings::default()
    }
}

/// With room for all rows.
fn with_lists(host: Host) -> Stage {
    let mut settings = Settings::default();
    for area in &mut settings.layout.areas {
        if area.content == Content::Lists {
            (area.visible, area.size) = (true, 420.0);
        }
    }
    Stage::with(host, settings, [1280.0, 1000.0], 1.0)
}

fn selecting(ids: &[u64]) -> Stage {
    let mut stage = Stage::new(Host::truss());
    stage.host().select(ids);
    stage.run();
    stage
}

fn rewrite(stage: &mut Stage, field: &str, text: &str) {
    stage.field(field).scroll_to_me();
    stage.run();
    stage.field(field).click();
    stage.run();
    stage.press_with(Modifiers::COMMAND, Key::A);
    stage.write(text);
}

/// Chooses an entry of a box in a list.
fn choose_in_box(stage: &mut Stage, list: &str, entry: &str) {
    let of = |stage: &Stage, act: fn(egui_kittest::Node<'_>)| {
        act(stage.harness.get_by_role_and_label(Role::ComboBox, list));
    };
    of(stage, |list| list.scroll_to_me());
    stage.run();
    // Other places may have the same words: the entry is the one that comes with the open box.
    let places = |stage: &Stage| -> Vec<egui::Rect> {
        let named = stage.harness.query_all_by_label(entry);
        named.map(|node| node.rect()).collect()
    };
    let before = places(stage);
    of(stage, |list| list.click());
    stage.run();
    // A long box has to be scrolled to it.
    for act in [
        |node: &egui_kittest::Node<'_>| node.scroll_to_me(),
        |node: &egui_kittest::Node<'_>| node.click(),
    ] {
        let mut named = stage.harness.query_all_by_label(entry);
        let new = named.find(|node| !before.contains(&node.rect()));
        assert!(new.is_some(), "no {entry} in {list}");
        new.iter().for_each(act);
        drop(named);
        stage.run();
    }
}

fn click_row(stage: &mut Stage, name: &str) {
    let rows = &stage.harness;
    rows.get_by_role_and_label(Role::Row, name).click();
    stage.run();
}

fn press(stage: &mut Stage, at: egui::Pos2) {
    stage.harness.hover_at(at);
    stage.run();
    for pressed in [true, false] {
        stage.harness.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    stage.run();
}

/// The values of a group are longer than the list is high.
fn find(stage: &mut Stage, label: &str) {
    stage.harness.get_by_label(label).scroll_to_me();
    stage.run();
    stage.click(label);
}

// Inspector

#[test]
fn own_rows_of_the_table_of_names_can_go_and_those_of_the_program_stay() {
    let mut host = Host::default();
    host.run(
        "name.set",
        &json!({"pattern": "Kehlbohle", "ifc": "member", "colour": "#2060a0"}),
    );
    let mut stage = with_lists(host);
    let rows = stage.host().session.names();
    let built_in = rows.iter().find(|name| name.built_in).unwrap();
    let built_in = built_in.pattern.clone();
    stage.tab("Namen");
    let choose = |stage: &mut Stage, name: &str| {
        let row = stage.harness.get_by_role_and_label(Role::Row, name);
        row.scroll_to_me();
        stage.run();
        let row = stage.harness.get_by_role_and_label(Role::Row, name);
        row.click();
        stage.run();
    };
    choose(&mut stage, &built_in);
    assert!(!stage.shows("Zeile löschen"));
    choose(&mut stage, "Kehlbohle");
    stage.click("Zeile löschen");
    let gone = json!({"pattern": "Kehlbohle"});
    assert_eq!(stage.last(), ("name.delete", gone));
    assert!(!stage.shows("Kehlbohle"));
}

#[test]
fn own_fields_are_filled_in_like_the_others() {
    let mut host = Host::truss();
    for params in [
        json!({"key": "bemerkung", "title_de": "Oberfläche", "title_en": "Surface"}),
        json!({"key": "los", "title_de": "Los", "title_en": "Lot", "values": "A;B"}),
    ] {
        host.run("field.set", &params);
    }
    host.select(&[2, 3]);
    let mut stage = Stage::with(host, Settings::default(), [1280.0, 1400.0], 1.0);
    rewrite(&mut stage, "Oberfläche", "gehobelt\n");
    let typed = json!({"elements": [2, 3], "key": "bemerkung", "value": "gehobelt"});
    assert_eq!(stage.last(), ("field.value", typed));
    assert_eq!(
        stage.field("Oberfläche").value().as_deref(),
        Some("gehobelt")
    );
    for (entry, chosen) in [
        ("B", json!({"elements": [2, 3], "key": "los", "value": "B"})),
        ("kein Wert", json!({"elements": [2, 3], "key": "los"})),
    ] {
        let boxes = &stage.harness;
        boxes.get_by_role_and_label(Role::ComboBox, "Los").click();
        stage.run();
        stage.click(entry);
        assert_eq!(stage.last(), ("field.value", chosen));
    }
}

/// Every part stands once in the tree: in its storey, there in its construction or group, there under its name.
#[test]
fn the_structure_opens_selects_and_hides() {
    let mut host = Host::truss();
    let wall = json!({"start": [0, 9000, 0], "end": [5000, 9000, 0], "name": "Nordwand"});
    host.run("wall.create", &wall);
    let parts = host.session.elements().into_iter();
    let parts: Vec<u64> = parts.map(|own| own.id).filter(|id| *id > 8).collect();
    host.run("storey.name", &json!({"elements": parts, "name": "EG"}));
    let count = |stage: &mut Stage| {
        let elements = stage.host().session.elements();
        let seen = elements.iter().filter(|own| own.visible).count();
        (seen, elements.len())
    };
    let mut stage = with_lists(host);
    stage.tab("Baugruppen");
    stage.click("Gliederung");
    let rows = |stage: &Stage| {
        let rows = stage.harness.query_all_by_role(Role::Row);
        let rows = rows.filter_map(|row| row.accesskit_node().label());
        rows.collect::<Vec<String>>()
    };
    let closed = rows(&stage);
    let below = ["Binder 1", "Pfetten", "ohne Gruppe"];
    assert_eq!(closed[..2], ["EG", "Nordwand"]);
    assert_eq!(
        (closed[2].as_str(), &closed[3..]),
        ("ohne Geschoss", &below.map(String::from)[..])
    );
    let row = |stage: &Stage, name: &str| {
        let row = stage.harness.get_by_role_and_label(Role::Row, name);
        row.rect().center()
    };
    // The eye of the group hides its two purlins and shows them again, and leaves the rest as it is.
    let (_, all) = count(&mut stage);
    stage
        .host()
        .run("edit.show", &json!({"elements": [1], "mode": "hide"}));
    stage.run();
    let head = stage
        .harness
        .get_by_role_and_label(Role::ColumnHeader, "Sichtbar");
    let eye = egui::pos2(head.rect().center().x, row(&stage, "Pfetten").y);
    press(&mut stage, eye);
    assert_eq!(count(&mut stage), (all - 3, all));
    press(&mut stage, eye);
    assert_eq!(count(&mut stage), (all - 1, all));
    // A click selects, the arrow keys with Ctrl open and close.
    click_row(&mut stage, "Pfetten");
    assert_eq!(stage.host().session.selection(), [5, 6]);
    stage.press_with(Modifiers::COMMAND, Key::ArrowRight);
    let mut opened = closed.clone();
    let at = closed.iter().position(|name| name == "Pfetten").unwrap();
    opened.insert(at + 1, "Pfette".to_owned());
    assert_eq!(rows(&stage), opened);
    stage.press_with(Modifiers::COMMAND, Key::ArrowLeft);
    assert_eq!(rows(&stage), closed);
}

/// Two layers in a plan of 6 by 4 m, laid at 2800 mm.
#[test]
fn a_plan_and_its_layers_are_switched_and_lead_to_their_place() {
    let line = |layer: &str, [x, y]: [i32; 2]| {
        format!("0\nLINE\n8\n{layer}\n10\n0\n20\n0\n11\n{x}\n21\n{y}\n")
    };
    let plan = host::folder().join("Obergeschoss.dxf");
    let lines = line("Wand", [6000, 0]) + &line("Bett", [0, 4000]);
    let text = format!("0\nSECTION\n2\nENTITIES\n{lines}0\nENDSEC\n0\nEOF\n");
    std::fs::write(&plan, text).unwrap();
    let mut host = Host::default();
    let laid = json!({"path": plan, "height": 2800, "unit": "mm"});
    host.run("file.import_dxf", &laid);
    host.run("aid.point", &json!({"at": [0, 0, 0]}));
    let mut stage = with_lists(host);
    stage.tab("Hilfen");
    let shown = |stage: &mut Stage| {
        let plan = stage.host().session.plans().remove(0);
        let layers = plan.layers.into_iter().filter(|layer| layer.shown);
        let layers: Vec<String> = layers.map(|layer| layer.name).collect();
        (plan.visible, layers)
    };
    let all = ["Wand", "Bett"].map(str::to_owned).to_vec();
    assert_eq!(shown(&mut stage), (true, all.clone()));

    // The eye is a switch; a click beside it only chooses the row.
    let row = |stage: &Stage, name: &str| {
        let row = stage.harness.get_by_role_and_label(Role::Row, name);
        row.rect()
    };
    let head = |stage: &Stage| {
        let head = stage
            .harness
            .get_by_role_and_label(Role::ColumnHeader, "Sichtbar");
        head.rect().center().x
    };
    let furniture = row(&stage, "Ebene Bett");
    let count = stage.commands().len();
    press(&mut stage, furniture.center());
    assert_eq!(stage.commands().len(), count);
    let eye = egui::pos2(head(&stage), furniture.center().y);
    press(&mut stage, eye);
    assert_eq!(shown(&mut stage), (true, vec!["Wand".to_owned()]));
    press(&mut stage, eye);
    assert_eq!(shown(&mut stage), (true, all.clone()));
    // The same with the space bar.
    stage.press(Key::Space);
    assert_eq!(shown(&mut stage).1, ["Wand"]);
    stage.click("Alle Ebenen zeigen");
    stage.click("Nur diese Ebene");
    assert_eq!(shown(&mut stage).1, ["Bett"]);

    let plan = row(&stage, "Plan Obergeschoss");
    press(&mut stage, plan.center());
    rewrite(&mut stage, "Plan: Höhe (Z)", "-300\n");
    let changed = &stage.host().session.plans()[0];
    assert_eq!(changed.origin[2], -300.0);
    // The middle of 6000 by 4000, and half of the longer side around it.
    press(&mut stage, plan.center());
    stage.press(Key::Enter);
    let place = stage.harness.state().look_at.clone().unwrap().place;
    assert_eq!(place, Some((DVec3::new(3000.0, 2000.0, -300.0), 3000.0)));
    stage.click("Alle Ebenen verbergen");
    assert_eq!(shown(&mut stage), (true, Vec::new()));
    press(&mut stage, plan.center());
    stage.press(Key::Space);
    let (id, params) = stage.last();
    assert_eq!(
        (id, params["visible"].as_bool()),
        ("plan.edit", Some(false))
    );
    stage.click("Plan löschen");
    assert_eq!(stage.last().0, "plan.delete");
    assert!(!stage.shows("Obergeschoss"));
}

/// The caller's switches for the points one snaps to.
#[test]
fn snapping_is_switched_in_the_status_line() {
    const ENDS: CommandSpec = CommandSpec {
        id: "snap.end",
        word: Text::new("corners", "ecken"),
        label: Text::new("Snap to corners", "Ecken fangen"),
        help: Text::new("Corners.", "Ecken."),
        group: CommandGroup::Edit,
        shortcut: None,
        params: &[],
    };
    let mut stage = Stage::new(Host::truss());
    stage.window().add_command(ENDS);
    stage.run();
    let state = |stage: &Stage| {
        stage
            .harness
            .get_by_label("Ecken fangen")
            .accesskit_node()
            .toggled()
    };
    assert_eq!(state(&stage), Some(Toggled::False));
    stage.window().set_switched(&["snap.end"]);
    stage.run();
    assert_eq!(state(&stage), Some(Toggled::True));
    stage.click("Ecken fangen").write("ecken\n");
    assert_eq!(stage.harness.state().invoked, ["snap.end", "snap.end"]);
}

#[test]
fn a_sheet_of_the_view_shows_what_the_viewport_shows() {
    let mut stage = Stage::new(Host::truss());
    let section = json!({"at": [1000, 0, 0], "toward": "left"});
    let mut look = json!({"look": {"toward": "left"}, "section": section, "depth": 200});
    stage.window().set_look(look.clone());
    // What is typed goes before what the viewport gives.
    stage.write("ansichtsplan a.svg depth=500\n");
    look["path"] = json!("a.svg");
    look["depth"] = json!(500.0);
    assert_eq!(stage.last(), ("sheet.view", look));
}

#[test]
fn a_saved_view_comes_back_with_what_the_viewport_gave() {
    let mut stage = with_lists(Host::truss());
    stage.tab("Ansichten");
    let camera = json!({"yaw": 0.5});
    stage.window().set_view(camera.clone());
    stage
        .host()
        .run("edit.show", &json!({"elements": [1, 2], "mode": "hide"}));
    stage.run();
    rewrite(&mut stage, "Name der Ansicht", "Dachstuhl\n");
    // Without a name it gets the first one that is free.
    stage.window().set_view(json!(null));
    stage.click("Diese Ansicht merken");
    stage.host().run("edit.show", &json!({"mode": "all"}));
    stage.run();
    assert_eq!(stage.host().session.saved_views()[1].name, "Ansicht 1");

    let row = stage.harness.get_by_role_and_label(Role::Row, "Dachstuhl");
    row.click();
    stage.run();
    stage.press(Key::Enter);
    let hidden = stage.host().session.elements().into_iter();
    let hidden = hidden.filter(|element| !element.visible).count();
    assert_eq!(hidden, 2);
    assert_eq!(stage.harness.state_mut().view.take(), Some(camera));
    stage.click("Ansicht löschen");
    assert_eq!(stage.last(), ("view.delete", json!({"name": "Dachstuhl"})));
}

#[test]
fn the_values_of_an_attribute_are_counted_and_their_elements_hidden() {
    let mut host = Host::truss();
    host.run(
        "edit.attributes",
        &json!({"elements": [1, 2], "material": "Eiche"}),
    );
    let mut stage = with_lists(host);
    stage.tab("Ansichten");
    stage.click("Material");
    let rows = |stage: &Stage| {
        let rows = stage.harness.query_all_by_role(Role::Row);
        let rows = rows.filter_map(|row| row.accesskit_node().label());
        rows.collect::<Vec<String>>()
    };
    let before = rows(&stage);
    assert_eq!(before.iter().filter(|label| *label == "Eiche").count(), 1);
    let visible = |stage: &mut Stage| {
        let elements = stage.host().session.elements().into_iter();
        elements.filter(|own| own.visible).count()
    };
    let all = visible(&mut stage);
    let place = |stage: &Stage| {
        let row = stage.harness.get_by_role_and_label(Role::Row, "Eiche");
        let head = stage
            .harness
            .get_by_role_and_label(Role::ColumnHeader, "Sichtbar");
        egui::pos2(head.rect().center().x, row.rect().center().y)
    };
    let eye = place(&stage);
    press(&mut stage, eye);
    assert_eq!(visible(&mut stage), all - 2);
    // One of the two comes back: the eye shows the other one as well.
    let one = json!({"elements": [1], "mode": "show"});
    stage.host().run("edit.show", &one);
    stage.run();
    press(&mut stage, eye);
    assert_eq!(visible(&mut stage), all);
    // The line itself selects.
    stage
        .harness
        .get_by_role_and_label(Role::Row, "Eiche")
        .click();
    stage.run();
    assert_eq!(stage.host().session.selection(), [1, 2]);
    stage.press(Key::Enter);
    assert_eq!(visible(&mut stage), 2);
}

/// The window goes on while a large drawing is checked. The check keeps to the parts it was meant for, follows the
/// drawing, and shows what it has found by itself.
#[test]
fn a_check_goes_on_beside_the_work() {
    for (selected, after_choice, after_deleting) in [
        (
            vec![],
            vec![1, 2, 3, 4, 5, 6, 7, 8],
            vec![1, 2, 3, 4, 5, 6, 7],
        ),
        (vec![4, 7, 8], vec![4, 7, 8], vec![4, 7]),
    ] {
        let mut stage = Stage::new(Host::truss());
        stage.host().select(&selected);
        stage.host().is_checking = true;
        stage.write("kollision\n");
        assert!(stage.shows("Wird geprüft"));
        // Another choice does not change what is checked.
        stage.host().select(&[1]);
        stage.run();
        assert_eq!(stage.host().beside["elements"], json!(after_choice));
        stage.host().run("edit.delete", &json!({"elements": [8]}));
        stage.run();
        assert_eq!(stage.host().beside["elements"], json!(after_deleting));
        let finding = "Die Hölzer treffen sich nicht";
        assert!(stage.commands().is_empty(), "nobody has waited");
        assert!(stage.window().is_checking() && !stage.shows("seitdem geändert"));
        assert!(!stage.shows(finding));
        stage.host().is_checking = false;
        stage.harness.run_steps(2);
        assert_eq!(
            stage.last(),
            ("model.check", json!({"elements": after_deleting}))
        );
        assert!(stage.shows(finding) && !stage.shows("Wird geprüft"));
    }
    // Esc and the button end it, but Esc leaves the command that asks something first. What an earlier check has found is
    // not taken for the answer.
    for by_key in [true, false] {
        let mut stage = Stage::new(Host::truss());
        let finding = "Die Hölzer treffen sich nicht";
        stage.host().run("edit.delete", &json!({"elements": [8]}));
        stage.write("kollision\n");
        assert!(stage.shows(finding));
        stage.host().is_checking = true;
        stage.write("kollision\n");
        assert!(stage.window().is_checking());
        let said = Message::new("A message", "Eine Meldung").warning();
        stage.window().remark(said);
        if by_key {
            stage.write("schieben\n");
            for _ in 0..9 {
                let is_asking = stage.window().running().is_some();
                stage.press(Key::Escape);
                assert_eq!(stage.window().is_checking(), is_asking);
                assert!(stage.shows("Eine Meldung"), "the check comes first");
                if !is_asking {
                    break;
                }
            }
            stage.press(Key::Escape);
            assert!(!stage.shows("Eine Meldung"));
        } else {
            stage.click("Abbrechen");
        }
        assert!(!stage.host().is_checking && !stage.window().is_checking());
        assert!(stage.shows("Prüfung wurde vor dem Ende abgebrochen"));
        assert!(!stage.shows("Wird geprüft") && !stage.shows(finding));
        stage.write("neu discard=ja\n");
        assert_eq!(stage.last().0, "file.new");
        assert!(!stage.shows("Prüfung wurde vor dem Ende abgebrochen"));
    }
    // Nothing is left of what was meant.
    let mut stage = Stage::new(Host::truss());
    stage.host().is_checking = true;
    stage.host().select(&[8]);
    stage.write("kollision\n");
    stage.press(Key::Delete);
    assert_eq!(stage.last().0, "edit.delete");
    assert!(!stage.host().is_checking && !stage.shows("Wird geprüft"));
}

/// What a check finds may choose parts and is shown at once, but not under the hands of somebody who has
/// gone on to something else.
#[test]
fn a_check_that_ends_leaves_the_user_alone() {
    // The brace (7) misses its post (4). The geometry here cuts nothing, so the tenon of the post lies in the
    // tie beam (1), and the check says of these two that it could not compare them.
    type Meanwhile = fn(&mut Stage);
    let cases: [(&str, Meanwhile, &[u64], bool); 4] = [
        ("nothing", |_| {}, &[1, 4, 7], true),
        (
            "another list",
            |stage| {
                stage.tab("Stücklisten");
            },
            &[1, 4, 7],
            false,
        ),
        (
            "another choice",
            |stage| stage.host().select(&[1]),
            &[1],
            true,
        ),
        (
            "another command",
            |stage| {
                stage.write("schieben\n");
            },
            &[4, 7, 8],
            true,
        ),
    ];
    let finding = "Die Hölzer treffen sich nicht";
    for (name, meanwhile, selected, is_in_front) in cases {
        let mut stage = with_lists(Host::truss());
        stage.host().select(&[4, 7, 8]);
        stage.host().is_checking = true;
        stage.write("kollision select=ja\n");
        meanwhile(&mut stage);
        stage.run();
        assert!(stage.window().is_checking(), "{name}");
        stage.host().is_checking = false;
        stage.harness.run_steps(3);
        assert_eq!(stage.host().selection(), selected, "{name}");
        assert_eq!(stage.shows(finding), is_in_front, "{name}");
        assert!(stage.tab("Funde").shows(finding), "{name}");
        assert!(stage.shows("ließen sich nicht vergleichen"), "{name}");
    }
    // Another drawing has parts with the same numbers, but nobody asked about them.
    let mut stage = with_lists(Host::truss());
    let path = host::folder().join("other.frato");
    stage.host().run("file.save", &json!({"path": path}));
    stage.host().select(&[4, 7, 8]);
    stage.host().is_checking = true;
    stage.write("kollision\n");
    stage.host().run("file.open", &json!({"path": path}));
    stage.run();
    assert!(!stage.window().is_checking() && stage.commands().is_empty());
}

/// The brace was moved away from its post, which the check of the model finds, at the place where
/// the two should meet.
#[test]
fn findings_lead_to_the_place_until_they_are_old() {
    let mut stage = with_lists(Host::truss());
    stage.tab("Funde").click("Auf Kollisionen prüfen");
    let finding = "Die Hölzer treffen sich nicht";
    let marks = stage.window().marks();
    assert_eq!(marks.found, [4, 7]);
    let numbers: Vec<usize> = marks.spots.iter().map(|spot| spot.number).collect();
    assert_eq!(numbers, [1], "as in the first column of the list");
    let look_at = |stage: &mut Stage| stage.harness.state_mut().look_at.take();
    assert_eq!(look_at(&mut stage), None, "nobody chose one yet");
    stage.harness.get_by_label_contains(finding).click();
    stage.run();
    assert_eq!(stage.host().selection(), [4, 7]);
    let (place, _) = look_at(&mut stage).unwrap().place.unwrap();
    assert_eq!(place, marks.spots[0].place);
    // The number beside the place in the view does the same.
    stage.host().select(&[]);
    let scene = stage.harness.state_mut();
    scene
        .window
        .choose_finding(&mut scene.host, marks.spots[0].number);
    stage.run();
    assert_eq!(stage.host().selection(), [4, 7]);
    assert!(look_at(&mut stage).is_some());

    // Checking again covers the whole model, not only the two that are selected now.
    stage.click("Auf Kollisionen prüfen");
    let checked = stage.last().1["elements"].as_array().map(Vec::len);
    assert_eq!(checked, Some(8));
    // A selection alone changes nothing about the findings, deleting does.
    let old = "seitdem geändert";
    assert!(!stage.shows(old));
    stage.press(Key::Delete);
    assert_eq!(stage.last().0, "edit.delete");
    assert!(stage.shows(old) && stage.shows(finding));
    // Its parts are gone, but where it was can still be seen.
    look_at(&mut stage);
    stage.harness.get_by_label_contains(finding).click();
    stage.run();
    assert!(look_at(&mut stage).is_some());
    assert_eq!(stage.last().0, "edit.delete");
    // Letters go to the command bar, although a row was clicked last. There no elements mean all.
    stage.write("kollision\n");
    stage.press_with(Modifiers::COMMAND, Key::Enter);
    assert!(!stage.shows(old) && !stage.shows(finding));
    stage.tab("Hölzer");
    assert_eq!(stage.window().marks(), Marks::default());
}

// Files and messages

#[test]
fn unsaved_work_is_never_lost_without_asking() {
    let drawn = || {
        let mut stage = Stage::new(Host::default());
        stage.write("balken 0;0;0 5000;0;0 80 200\n");
        stage.press_with(Modifiers::COMMAND, Key::N);
        assert!(stage.shows("Änderungen speichern?"));
        stage
    };
    let mut stage = drawn();
    stage.press(Key::Escape);
    assert_eq!(stage.commands(), ["beam.create"]);

    let mut stage = drawn();
    stage.press(Key::Enter);
    let asked = stage.asked().unwrap();
    assert!(asked.save && asked.kind == FileKind::Model);
    stage.reply(FileReply::Cancelled);
    assert_eq!(
        stage.commands(),
        ["beam.create"],
        "without a name nothing was saved"
    );
    assert!(stage.bar_has_focus(), "the window is free again");

    let mut stage = drawn();
    stage.press(Key::Enter);
    let path = host::folder().join("Haus");
    stage.reply(FileReply::Chosen(path.clone()));
    assert_eq!(stage.commands(), ["beam.create", "file.save", "file.new"]);
    let saved = &stage.harness.state().host.log[1].1;
    assert_eq!(saved["path"], json!(path.with_extension("frato")));

    let mut stage = drawn();
    stage.click("Nicht speichern");
    assert_eq!(stage.last(), ("file.new", json!({"discard": true})));
    assert!(stage.host().elements().is_empty());
}

/// The caller starts the installer of a new version once the window has closed, so it has to know whether it still does.
#[test]
fn a_window_told_to_close_asks_first_and_says_whether_it_still_closes() {
    let told = || {
        let mut stage = Stage::new(Host::default());
        stage.write("balken 0;0;0 5000;0;0 80 200\n");
        let scene = stage.harness.state_mut();
        scene.window.close(&scene.host);
        stage.run();
        assert!(stage.shows("Änderungen speichern?") && stage.window().is_closing());
        stage
    };
    let mut stage = told();
    stage.press(Key::Escape);
    assert!(!stage.window().is_closing());

    let mut stage = told();
    stage.press(Key::Enter);
    assert!(stage.window().is_closing(), "the file has no name yet");
    stage.reply(FileReply::Cancelled);
    assert!(!stage.window().is_closing());
    assert_eq!(stage.commands(), ["beam.create"]);

    let mut stage = told();
    stage.press(Key::Enter);
    stage.reply(FileReply::Chosen(host::folder().join("Haus")));
    assert_eq!(stage.commands(), ["beam.create", "file.save"]);
    assert!(stage.window().is_closing());

    // Before it is told to, the caller waits for a file that somebody is choosing. Its answer still counts.
    let mut stage = Stage::new(Host::default());
    stage.write("balken 0;0;0 5000;0;0 80 200\n");
    stage.press_with(Modifiers::COMMAND, Key::S);
    assert!(stage.window().is_waiting() && !stage.window().is_closing());
    stage.reply(FileReply::Chosen(host::folder().join("Haus")));
    assert_eq!(stage.commands(), ["beam.create", "file.save"]);
    assert!(!stage.window().is_waiting());

    // An agent draws after the decision: first with nothing to save, then after the changes were given up.
    let mut stage = Stage::new(Host::default());
    let scene = stage.harness.state_mut();
    scene.window.close(&scene.host);
    for start in [0, 1000] {
        assert!(stage.window().is_decided_to_close());
        let beam = json!({"start": [0, start, 0], "end": [5000, start, 0]});
        stage.host().session.execute("beam.create", &beam).unwrap();
        stage.run();
        assert!(stage.shows("Änderungen speichern?"), "{start}");
        assert!(!stage.window().is_decided_to_close());
        stage.click("Nicht speichern");
    }
    stage.run();
    assert!(stage.window().is_decided_to_close());
}

#[test]
fn files_are_asked_for_the_way_the_command_uses_them() {
    // Nothing here loses the changes that are not saved yet.
    let mut stage = Stage::new(Host::truss());
    for (word, kind, save) in [
        ("einlesen", FileKind::Ifc, false),
        ("dxf", FileKind::Dxf, false),
        ("cadwork", FileKind::Cadwork, false),
        ("detailseinlesen", FileKind::Details, false),
        ("btlxeinlesen", FileKind::Btlx, false),
        ("ifc", FileKind::Ifc, true),
        ("step", FileKind::Step, true),
        ("stepeinlesen", FileKind::Step, false),
        ("liste", FileKind::Table, true),
        ("speichern", FileKind::Model, true),
    ] {
        stage.write(&format!("{word}\n"));
        // The list first asks which one it is to be, and the parts of a file where they are to lie.
        if matches!(word, "liste" | "cadwork" | "stepeinlesen" | "btlxeinlesen") {
            stage.press_with(Modifiers::COMMAND, Key::Enter);
        }
        let asked = stage.asked().unwrap();
        assert_eq!((asked.kind, asked.save), (kind, save), "{word}");
        stage.reply(FileReply::Cancelled);
    }
    assert!(stage.commands().is_empty());
    // Plans and files of cadwork can be opened like a drawing.
    let mut stage = Stage::new(Host::default());
    stage.press_with(Modifiers::COMMAND, Key::O);
    let endings = ["frato", "dxf", "3d", "3dc", "2d"];
    assert_eq!(stage.asked().unwrap().extensions, endings);

    // The name of the file is known, unless a new one is wanted.
    let mut stage = Stage::new(Host::saved_truss());
    stage.press_with(Modifiers::COMMAND, Key::S);
    assert_eq!(stage.last(), ("file.save", json!({})));
    stage.press_with(Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
    let path = host::folder().join("Kopie.frato");
    stage.reply(FileReply::Chosen(path.clone()));
    assert_eq!(stage.last(), ("file.save", json!({"path": path})));
}

/// The word alone opens the dialog, every change in it is a command, and what is still being written when it closes
/// counts too.
#[test]
fn project_firm_and_title_block_are_filled_in_a_dialog() {
    let mut stage = Stage::new(Host::truss());
    let before = stage.commands().len();
    stage.write("projekt\n");
    assert_eq!(stage.commands().len(), before, "nothing has happened yet");
    rewrite(&mut stage, "Auftraggeber", "Familie Beispiel");
    stage.field("Bauort").click();
    stage.run();
    let expected = json!({"client": "Familie Beispiel"});
    assert_eq!(stage.last(), ("project.data", expected));
    stage.write("Musterstadt");
    stage.click("Fertig");
    assert_eq!(
        stage.last(),
        ("project.data", json!({"site": "Musterstadt"}))
    );

    // An own block begins with the one in use and is used at once. A field of it goes to the left.
    stage.write("schriftfeld\n");
    rewrite(&mut stage, "Name des neuen", "Werkstatt");
    stage.click("Kopie anlegen");
    let expected = json!({"name": "Werkstatt", "from": "Mitgeliefert", "use": true});
    assert_eq!(stage.last(), ("sheet.title", expected));
    assert!(stage.shows("Auf den Blättern"));
    for label in ["Maßstab", "Nach links"] {
        stage.harness.get_by_label(label).scroll_to_me();
        stage.run();
        stage.click(label);
    }
    let (id, params) = stage.last();
    assert_eq!((id, &params["name"]), ("sheet.title", &json!("Werkstatt")));
    let rows = params["part"].as_str().unwrap();
    assert!(rows.contains("; scale 32, date 40, state 28 @ 7"), "{rows}");

    // The foot for a building permit has places with several fields. The rows above say what each click makes of them; a
    // field that leaves its place takes half of the width, 21 of 42, and brings it along below another. In large letters two of them need 2 x 10 mm.
    stage.tab("Bauantrag");
    let place = "client/designer 40, scale/date 18 @ 20";
    let rest = "content 36, number 18 @";
    for (label, wanted) in [
        ("↳ Flurstück", None),
        ("Nach rechts", Some(format!("site 21, parcel 21, {place}"))),
        // Back again, and the place is as wide as before.
        (
            "Unter das linke Feld",
            Some(format!("site/parcel 42, {place}")),
        ),
        ("Nach rechts", Some(format!("site 21, parcel 21, {place}"))),
        (
            "Feld nach oben",
            Some(format!(
                "project 46, parcel 21, {rest} 16 large; site 21, {place}"
            )),
        ),
        (
            "Unter das linke Feld",
            Some(format!("project/parcel 67, {rest} 20 large")),
        ),
        (
            "Feld nach oben",
            Some(format!("parcel/project 67, {rest} 20 large")),
        ),
        (
            "Feld entfernen",
            Some(format!("; project 67, {rest} 20 large")),
        ),
    ] {
        stage.harness.get_by_label(label).scroll_to_me();
        stage.run();
        stage.click(label);
        if let Some(wanted) = wanted {
            let (id, params) = stage.last();
            assert_eq!((id, &params["name"]), ("sheet.title", &json!("Werkstatt")));
            let rows = params["permit"].as_str().unwrap();
            assert!(rows.contains(&wanted), "{label}: {rows}");
        }
    }
    let label = "Fuß für den Bauantrag unter alle Pläne setzen";
    stage.harness.get_by_label(label).scroll_to_me();
    stage.run();
    stage.click(label);
    assert_eq!(stage.last(), ("sheet.setup", json!({"plans": "permit"})));

    // The logo comes from a file; the dialog is there again when that is chosen.
    stage.tab("Firma");
    stage.click("Datei wählen …");
    let asked = stage.asked().unwrap();
    assert_eq!((asked.kind, asked.save), (FileKind::Logo, false));
    stage.reply(chosen(r"C:\fehlt.png"));
    let told = stage
        .harness
        .query_all_by_label_contains("fehlt.png")
        .count();
    assert_eq!(told, 2, "in the dialog and among the messages behind it");
    assert!(stage.shows("Anschrift"));
}

/// The host refuses; the dialog says why and gives back what was typed. Nothing goes away with one click.
#[test]
fn the_dialog_for_sheets_keeps_what_was_refused_and_asks_before_it_deletes() {
    let mut stage = Stage::new(Host::truss());
    let long = "zu langer index";
    stage.write("planindex\n");
    rewrite(&mut stage, "Index", long);
    rewrite(&mut stage, "Was sich geändert hat", "Pfosten länger\n");
    assert_eq!(stage.field("Index").value().as_deref(), Some(long));
    let text = stage.field("Was sich geändert hat").value();
    assert_eq!(text.as_deref(), Some("Pfosten länger"));
    // Closed with a text that is too long: it is there again with the reason.
    stage.tab("Projekt");
    let long = "x".repeat(201);
    rewrite(&mut stage, "Auftraggeber", &long);
    stage.click("Fertig");
    assert_eq!(stage.field("Auftraggeber").value().as_deref(), Some(&*long));

    stage.tab("Schriftfeld");
    for (name, block) in [
        ("Mitgeliefert", None),
        ("Erstes", Some("Erstes")),
        ("Zweites", Some("Zweites")),
    ] {
        rewrite(&mut stage, "Name des neuen", name);
        stage.click("Kopie anlegen");
        let used = stage
            .host()
            .sheet_view()
            .titles
            .into_iter()
            .find(|own| own.is_used);
        let used = used.filter(|own| own.is_own).map(|own| own.name.de);
        // The second copy is one of the first, so it is not used at once.
        let wanted = block.map(|_| "Erstes".to_owned());
        assert_eq!(used, wanted, "{name}");
        // Among the messages behind the dialog, and in it until something works.
        let told = stage
            .harness
            .query_all_by_label_contains("mitgelieferten Schriftfelds");
        assert_eq!(told.count(), if block.is_none() { 2 } else { 1 }, "{name}");
    }
    rewrite(&mut stage, "Name des neuen", "Erstes");
    let titles = |stage: &mut Stage| stage.host().sheet_view().titles;
    let before = titles(&mut stage);
    stage.click("Kopie anlegen");
    assert_eq!(titles(&mut stage), before);
    assert_eq!(
        stage.field("Name des neuen").value().as_deref(),
        Some("Erstes")
    );
    stage.click("Das andere ersetzen");
    assert_eq!(stage.last().1["replace"], json!(true));

    // A tool of the window behind it has the same name.
    let buttons = stage.harness.query_all_by_label("Löschen");
    buttons.last().unwrap().click();
    stage.run();
    assert_eq!(titles(&mut stage).len(), before.len());
    stage.click("Endgültig löschen");
    assert_eq!(titles(&mut stage).len(), before.len() - 1);
}

/// The smallest window that can be had, and one a little larger.
#[test]
fn a_low_window_has_room_for_the_whole_title_block() {
    for size in [[720.0, 440.0], [900.0, 500.0], [1280.0, 800.0]] {
        let mut stage = Stage::with(Host::truss(), Settings::default(), size, 1.0);
        stage.write("schriftfeld\n");
        rewrite(&mut stage, "Name des neuen", "Werkstatt");
        stage.click("Kopie anlegen");
        for label in [
            "Löschen",
            "In Datei …",
            "Aus Datei …",
            "oben",
            "Pläne",
            "+ Zeile",
            "Fertig",
        ] {
            let all = stage.harness.query_all_by_label(label);
            let node = all.last().unwrap();
            node.scroll_to_me();
            stage.run();
            let all = stage.harness.query_all_by_label(label);
            let rect = all.last().unwrap().rect();
            let screen = Rect::from_min_size(Pos2::ZERO, size.into());
            assert!(screen.contains_rect(rect), "{size:?}: {label} at {rect:?}");
        }
    }
}

#[test]
fn errors_stay_until_they_are_closed() {
    let mut stage = Stage::new(Host::default());
    stage.press_with(Modifiers::COMMAND, Key::O);
    stage.reply(chosen(r"C:\fehlt.frato"));
    // More than a minute, the longest that a remark stays.
    stage.harness.run_steps(400);
    assert!(stage.shows("fehlt.frato"));
    stage.click("Schließen");
    assert!(!stage.shows("fehlt.frato"));
}

#[test]
fn messages_are_shown_whole_and_never_cover_the_command_bar() {
    let long = "Die Verbindung hat ihr Gegenstück verloren. ".repeat(3);
    let is_whole = |stage: &Stage, number: usize| {
        let areas = |memory: &egui::Memory| memory.area_rect(egui::Id::unique("frato notices"));
        let area = stage.harness.ctx.memory(areas).unwrap();
        assert!(stage.viewport().contains_rect(area), "{area:?}");
        // There stand the names of the ways to show the model, for a moment.
        let signs = stage.viewport().top() + frato_ui::theme::size::SIGNS;
        let is_low = stage.viewport().height() < 224.0;
        assert!(is_low || area.top() >= signs, "{area:?} is above {signs}");
        let text = format!("Hinweis {number}");
        area.contains_rect(stage.harness.get_by_label_contains(&text).rect())
    };
    for (settings, size, roomy) in [
        (Settings::default(), [900.0, 560.0], true),
        (workbench(), [900.0, 560.0], false),
        (workbench(), [1280.0, 800.0], true),
    ] {
        let mut stage = Stage::with(Host::truss(), settings, size, 1.0);
        for number in 0..9 {
            let text = format!("Hinweis {number}: {long}");
            stage.window().remark(Message::new(text.clone(), text));
            stage.run();
            assert!(is_whole(&stage, number), "the newest one, {number}");
            assert!(!roomy || number != 1 || is_whole(&stage, 0), "both fit");
        }
    }
}

/// By the button or by Esc, and nothing that cannot be seen any more takes a click in the model.
#[test]
fn all_messages_close_at_once_and_leave_the_model_free() {
    let mut stage = Stage::with(Host::truss(), Settings::default(), [1280.0, 800.0], 1.25);
    let say = |stage: &mut Stage, count: usize| {
        for number in 1..=count {
            let text = format!("Meldung {number}");
            let said = Message::new(text.clone(), text).warning();
            stage.window().remark(said);
        }
        stage.run();
    };
    // Every place of the model on the right that does not belong to it.
    let taken = |stage: &Stage| -> Vec<Pos2> {
        let model = stage.viewport().shrink(4.0);
        let places = (0..60).flat_map(|row| [40.0, 200.0, 330.0].map(|x| (x, row as f32 * 10.0)));
        let places = places.map(|(x, y)| pos2(model.right() - x, model.bottom() - y));
        let is_taken = |at: &Pos2| {
            let layer = stage.harness.ctx.layer_id_at(*at);
            model.contains(*at) && layer.is_some_and(|own| own.order != egui::Order::Background)
        };
        places.filter(is_taken).collect()
    };
    say(&mut stage, 1);
    assert!(!stage.shows("Alle schließen"), "one has its cross");
    let card = stage.harness.get_by_label_contains("Meldung 1").rect();
    let beyond = |at: &Pos2| at.y > card.bottom() + 20.0 || at.y < card.top() - 40.0;
    assert_eq!(taken(&stage).into_iter().find(beyond), None);
    say(&mut stage, 6);
    assert!(!taken(&stage).is_empty());
    stage.click("Alle schließen");
    assert!(!stage.shows("Meldung") && taken(&stage).is_empty());

    // Esc ends what is chosen first, as ever.
    say(&mut stage, 6);
    stage.host().select(&[4]);
    stage.run();
    stage.press(Key::Escape);
    assert!(stage.host().selection().is_empty() && stage.shows("Meldung 6"));
    stage.write("balken");
    stage.press(Key::Escape);
    assert!(stage.shows("Meldung 6"), "the line was not empty");
    stage.press(Key::Escape);
    assert!(!stage.shows("Meldung 6") && taken(&stage).is_empty());
    stage.press(Key::F7);
    assert!(stage.shows("Meldung 2") && stage.shows("Meldung 6"));
}

/// A question can be answered as long as it stands there, so only its own cross takes it away.
#[test]
fn a_question_stays_when_all_messages_close() {
    let mut stage = Stage::new(Host::truss());
    let ask = Message::new("Always open them?", "Immer damit öffnen?");
    let label = frato_command::Text::new("Yes", "Ja, immer");
    let params = json!({"elements": [4]});
    stage.window().ask(ask, label, "edit.delete", params);
    let say = |stage: &mut Stage, texts: &[&str]| {
        for text in texts {
            let said = Message::new(*text, *text).warning();
            stage.window().remark(said);
        }
        stage.run();
    };
    say(&mut stage, &["Meldung 1"]);
    assert!(!stage.shows("Alle schließen"), "one has its cross");
    say(&mut stage, &["Meldung 2"]);
    stage.click("Alle schließen");
    assert!(!stage.shows("Meldung") && stage.shows("Immer damit öffnen?"));
    say(&mut stage, &["Meldung 3"]);
    for _ in 0..2 {
        stage.press(Key::Escape);
        assert!(!stage.shows("Meldung 3") && stage.shows("Immer damit öffnen?"));
    }
    stage.click("Ja, immer");
    assert_eq!(stage.last().0, "edit.delete");
}

/// Where everything lay that floats above the window, over ten frames without input.
fn floating(stage: &mut Stage) -> HashMap<egui::Id, Vec<Rect>> {
    let mut seen: HashMap<egui::Id, Vec<Rect>> = HashMap::new();
    // In the first frame a new one only measures itself.
    stage.harness.step();
    for _ in 0..10 {
        stage.harness.step();
        stage.harness.ctx.memory(|memory| {
            let layers = memory.areas().visible_layer_ids().into_iter();
            for layer in layers.filter(|own| own.order >= egui::Order::Foreground) {
                let rects = seen.entry(layer.id).or_default();
                rects.extend(memory.area_rect(layer.id));
            }
        });
    }
    seen
}

/// Nobody touches anything, and what floats above the window stays where it is. Seven messages need a scroll bar, whose
/// place is rounded to pixels: on a screen of 1920 pixels at 125 % the width of the messages changed with their place, and
/// their place with their width.
#[test]
fn what_floats_above_the_window_stands_still() {
    type Open = fn(&mut Stage);
    let boxes: [(&str, Open); 5] = [
        ("messages", |stage| {
            // Each has a button that shows the part it names.
            let text = "Die Verbindung #2 hat ihr Gegenstück verloren: #4 Stiel. Nicht in der Datei, weil nicht aus \
                Holz: 3 × OSB, 4 × Gipskarton.";
            for number in 0..7 {
                let text = format!("Meldung {number}: {text}");
                stage.window().remark(Message::new(text.clone(), text));
            }
        }),
        ("tooltip", |stage| {
            let buttons = stage.harness.query_all_by_role(Role::Button);
            let right = |button: &egui_kittest::Node<'_>| button.rect().right();
            let last = buttons.max_by(|a, b| right(a).total_cmp(&right(b)));
            last.unwrap().hover();
            stage.harness.run_steps(4);
        }),
        ("commands", |stage| {
            stage.write("p");
        }),
        ("materials", |stage| {
            stage.host().select(&[2, 3]);
            stage.run();
            rewrite(stage, "Material", "l");
        }),
        ("palette", |stage| {
            stage.strike("Ctrl+Space").write("holz");
        }),
    ];
    for scale in [1.0, 1.25, 1.5, 1.75] {
        // The second one puts the right edge between two pixels, as a panel does that somebody drew wider.
        for (width, boxes) in [(1536.0, &boxes[..1]), (1536.875, &boxes[..])] {
            for (name, open) in boxes {
                let size = [width, 816.0];
                let mut stage = Stage::with(Host::truss(), Settings::default(), size, scale);
                open(&mut stage);
                let seen = floating(&mut stage);
                assert!(!seen.is_empty(), "no {name}");
                for rects in seen.values() {
                    // Both edges: at 125 % only the right one tells that the contents jump.
                    let edges: Vec<_> = rects.iter().map(|rect| rect.x_range()).collect();
                    let stands = edges.iter().all(|own| *own == edges[0]);
                    assert!(stands, "{name}, {width} at {scale}: {edges:?}");
                }
            }
        }
    }
}

/// It waits longer than any other remark, and asks for its command once.
#[test]
fn a_question_with_a_button_waits_for_its_answer() {
    let mut stage = Stage::new(Host::truss());
    let ask = |stage: &mut Stage| {
        let text = Message::new("Really?", "Wirklich?");
        let label = Text::new("Yes", "Ja, machen");
        let params = json!({"elements": [4]});
        stage.window().ask(text, label, "edit.delete", params);
        stage.harness.run_steps(400);
        assert!(stage.shows("Wirklich?"));
    };
    ask(&mut stage);
    stage.click("Schließen");
    assert!(!stage.shows("Wirklich?"));
    assert_eq!(stage.last().0, "");
    ask(&mut stage);
    stage.click("Ja, machen");
    assert!(!stage.shows("Wirklich?"));
    assert_eq!(stage.last(), ("edit.delete", json!({"elements": [4]})));

    // With several buttons it stays until the caller takes it away, so that one can be pressed after the other.
    let text = Message::new("Something new", "Etwas Neues");
    let ways = [
        (Text::new("Look", "Ansehen"), "edit.undo", json!({})),
        (Text::new("Skip", "Überspringen"), "edit.redo", json!({})),
    ];
    for _ in 0..2 {
        stage.window().ask_among(text.clone(), ways.to_vec());
    }
    stage.run();
    for (label, id) in [("Ansehen", "edit.undo"), ("Überspringen", "edit.redo")] {
        stage.click(label);
        assert_eq!(stage.last().0, id);
        assert!(stage.shows("Etwas Neues"), "{label}");
    }
    // Out of the way for a while. What was closed does not come back with it.
    for (closes, is_back) in [(false, true), (true, false)] {
        if closes {
            stage.click("Schließen");
        }
        stage.window().set_aside(&text, true);
        stage.run();
        assert!(!stage.shows("Etwas Neues"));
        stage.window().set_aside(&text, false);
        stage.run();
        assert_eq!(stage.shows("Etwas Neues"), is_back);
    }
    stage.window().ask_among(text.clone(), ways.to_vec());
    stage.window().set_aside(&text, true);
    stage.window().answered(&text);
    stage.window().set_aside(&text, false);
    stage.run();
    assert!(!stage.shows("Etwas Neues"));
    stage.window().ask_among(text.clone(), ways.to_vec());
    // It comes back below a question that was put while it was away, and the key answers that one.
    stage.window().set_aside(&text, true);
    let newer = (
        Text::new("Keep", "Behalten"),
        "edit.select",
        json!({"elements": [2]}),
    );
    (stage.window()).ask_among(Message::new("Newer", "Neuer"), vec![newer.clone()]);
    stage.window().set_aside(&text, false);
    stage.run();
    stage.press_with(Modifiers::ALT, Key::Enter);
    assert_eq!(stage.last(), (newer.1, newer.2));
    assert!(stage.shows("Etwas Neues") && !stage.shows("Behalten"));
    // What goes on says how far it is, in the same place.
    let further = Message::new("Something newer", "Etwas Neueres");
    stage.window().reword(&text, &further);
    stage.run();
    assert!(stage.shows("Etwas Neueres") && !stage.shows("Etwas Neues"));
    stage.window().answered(&further);
    stage.run();
    assert!(!stage.shows("Etwas Neueres"));
}

/// Twenty-two groups are two plans more than are drawn without a word.
#[test]
fn very_many_plans_are_drawn_after_a_question() {
    let mut host = Host::with_count(22);
    for id in 1..=22 {
        let group = json!({"elements": [id], "group": format!("G{id}")});
        host.run("edit.attributes", &group);
    }
    host.select(&[]);
    let mut stage = Stage::new(host);
    let folder = host::folder();
    let file = |name: &str| folder.join(name).display().to_string();
    let click = |stage: &mut Stage, name: &str| {
        stage.strike("Ctrl+Space").write("alle pläne\n");
        assert_eq!(stage.question(), "Ein Plan je");
        stage.write("group\r");
        assert!(stage.asked().is_some());
        stage.reply(chosen(&file(name)));
    };
    let drawn = |stage: &mut Stage| -> Vec<String> {
        let all = std::mem::take(&mut stage.host().log).into_iter();
        let all = all.filter(|(id, _)| id == "sheet.plans");
        all.map(|(_, params)| params["path"].as_str().unwrap().to_owned())
            .collect()
    };
    let line = |name: &str| format!("pläne group \"{}\"\r", file(name));

    click(&mut stage, "a.pdf");
    assert!(stage.shows("Das werden 22 Pläne"));
    // The next question takes the place of the one before, and its button is not on what was said in between.
    let long = "Dazwischen steht etwas anderes. ".repeat(20);
    stage.window().remark(Message::new("Between", long));
    click(&mut stage, "b.pdf");
    assert!(drawn(&mut stage).is_empty());
    stage.click("Zeichnen");
    assert_eq!(drawn(&mut stage), [file("b.pdf")]);
    assert!(!stage.shows("Das werden 22 Pläne"));
    assert!(stage.shows("Dazwischen"));

    // Who types is not asked, and the same line answers a question that stands there.
    click(&mut stage, "a.pdf");
    assert!(stage.shows("Das werden 22 Pläne"));
    stage.write(&line("a.pdf"));
    assert_eq!(drawn(&mut stage), [file("a.pdf")]);
    assert!(!stage.shows("Das werden 22 Pläne"));

    // With another drawing the number is another one.
    click(&mut stage, "a.pdf");
    stage.write("löschen #1\r");
    assert!(!stage.shows("Das werden 22 Pläne"));
    click(&mut stage, "a.pdf");
    assert!(stage.shows("Das werden 21 Pläne"));
    // So it is when something is chosen, and the plans of one part need no question.
    stage.host().select(&[4]);
    stage.run();
    assert!(!stage.shows("Das werden 21 Pläne"));
    click(&mut stage, "a.pdf");
    assert_eq!(drawn(&mut stage), [file("a.pdf")]);
}

#[test]
fn messages_can_be_read_again_with_every_line() {
    let mut stage = Stage::new(Host::truss());
    let notes = (1..=5).map(|number| {
        let text = format!("Zeile {number}: `alles`");
        Message::new(text.clone(), text)
    });
    let warning = Message::new("Do not saw", "Nicht sägen").warning();
    stage.host().notes = notes.chain([warning]).collect();
    stage.host().details = vec![Message::new("Einzelheit", "Einzelheit")];
    stage.write("nummern\r");
    assert!(
        stage.shows("Zeile 3: „alles“") && !stage.shows("Zeile 5") && !stage.shows("Einzelheit"),
        "in short"
    );
    stage.host().notes = (1..=5)
        .map(|number| {
            let text = if number <= 3 {
                format!("Zeile {number}: `alles`")
            } else {
                format!("Nachtrag {number}")
            };
            Message::new(&text, &text)
        })
        .collect();
    stage.write("nummern\r");
    let before = stage.commands().len();
    let links: Vec<_> = stage
        .harness
        .query_all_by_label("… und 2 weitere · Alle Hinweise (F7)")
        .collect();
    assert_eq!(links.len(), 2, "same preview, different full texts");
    links
        .into_iter()
        .max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .unwrap()
        .click();
    stage.run();
    assert_eq!(stage.commands().len(), before);
    assert!(stage.shows("Zeile 5: „alles“") && stage.shows("Nachtrag 4"));
    assert!(stage.shows("Warnung: Nicht sägen"));
    stage.tab("Hölzer");
    // More than a minute, the longest that a remark stays.
    stage.harness.run_steps(400);
    assert!(!stage.shows("Zeile 3"));
    // Wood is lost if nobody reads a warning, so it waits until somebody closes it.
    assert!(stage.shows("Warnung") && stage.shows("Nicht sägen"));
    stage.click("Schließen");
    assert!(!stage.shows("Nicht sägen"));
    stage.press(Key::F7);
    assert!(stage.shows("Zeile 5: „alles“") && stage.shows("Einzelheit"));
    assert!(stage.shows("Nicht sägen"));
}

/// Nothing is on the screen then, so the line under the model says how many messages there are to read. Those without a
/// button are one together.
#[test]
fn what_stands_only_in_the_details_is_among_the_messages() {
    let mut stage = Stage::new(Host::truss());
    let [one, two] = ["Nebenbei", "Obendrein"].map(|text| Message::new(text, text));
    stage.host().details = vec![one, two];
    stage.write("nummern\r");
    assert!(stage.shows("1 Meldung") && !stage.shows("Nebenbei"));
    stage.press(Key::F7);
    assert!(stage.shows("Nebenbei\nObendrein"), "one message");
}

/// The folder of the catalogue is no drawing, and the file of a plan is one.
#[test]
fn an_empty_drawing_is_called_after_a_drawing_only() {
    let folder = tempfile::tempdir().unwrap();
    let plan = folder.path().join("Grundriss.dxf");
    std::fs::write(
        &plan,
        "0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n0\n20\n0\n11\n9\n21\n9\n0\nENDSEC\n0\nEOF\n",
    )
    .unwrap();
    let mut stage = Stage::new(Host::default());
    for (line, is_named) in [
        (
            format!("katalogordner {}\n", folder.path().display()),
            false,
        ),
        (format!("dxf {}\n", plan.display()), true),
    ] {
        stage.write_at_once(&line);
        assert_eq!(stage.shows("Neue Zeichnung"), !is_named, "{line}");
    }
}

#[test]
fn the_palette_finds_what_the_words_do_not_say() {
    let mut stage = Stage::new(Host::truss());
    stage.strike("Ctrl+Space");
    // Only the description of `platte` speaks of the floor.
    stage.write("grundfläche\n");
    assert_eq!(stage.window().running().unwrap().command, "panel.create");
    assert!(stage.bar_has_focus());
}

#[test]
fn the_sheet_word_reaches_the_setting_from_the_line_and_search() {
    let mut stage = Stage::new(Host::default());
    for word in ["heftrand", "lochrand"] {
        for search in [false, true] {
            stage.write("blatteinrichtung punch=none\n");
            assert_eq!(stage.host().sheet_view().punch, "none");
            if search {
                stage.strike("Ctrl+Space");
            }
            stage.write(&format!("{word}\n"));
            assert_eq!(stage.last(), ("sheet.setup", json!({"punch": "left"})));
            assert_eq!(stage.host().sheet_view().punch, "left");
        }
    }
}

/// Sheets of elements, the order in which they are put up and the list of what joins them are found by the words that
/// people have for them.
#[test]
fn what_is_needed_for_erection_is_found_by_its_usual_words() {
    let sheets = "Alle Pläne";
    let (order, screws) = ("Baugruppen nummerieren", "Montageliste");
    for (word, wanted) in [
        ("element", &[sheets, order, screws][..]),
        ("plan", &[sheets]),
        ("montage", &[sheets, order, screws]),
        ("zeichnung", &[sheets]),
    ] {
        let mut stage = Stage::new(Host::truss());
        stage.write(word);
        for label in wanted {
            let mut found = stage
                .harness
                .query_all_by_role_and_label(Role::ListBoxOption, label);
            assert!(found.next().is_some(), "{word}: {label}");
        }
    }
    let mut stage = Stage::new(Host::truss());
    stage.write("montagereihenfolge\n\r");
    assert_eq!(stage.last().0, "assembly.number");
    assert_eq!(stage.last().1["renumber"], json!(true));
}

/// `einfügen` is what Ctrl+V does. With nothing in the clipboard it brings in a drawing.
#[test]
fn the_word_for_pasting_means_the_clipboard_if_there_is_something_in_it() {
    let mut stage = Stage::new(Host::truss());
    stage.write("einfügen\n");
    let asked = stage.asked().map(|asked| asked.title);
    assert_eq!(asked.as_deref(), Some("Zeichnung einfügen"));
    stage.reply(FileReply::Cancelled);
    stage.press(Key::Escape);
    stage.press_with(Modifiers::COMMAND, Key::A);
    stage.write("merken\n");
    stage.write("einfügen");
    assert!(stage.shows("Einsetzen") && stage.shows("Zeichnung einfügen"));
    stage.write("\n");
    assert_eq!(stage.window().running().unwrap().command, "clipboard.paste");
    // The copy by a distance is what the word on its button says.
    stage.press(Key::Escape).press(Key::Escape);
    stage.press_with(Modifiers::COMMAND, Key::A);
    stage.write("kopieren\n");
    assert_eq!(stage.window().running().unwrap().command, "modify.copy");
}

/// The keys for the whole text stay in a field, also in one that is empty.
#[test]
fn the_question_for_a_wall_says_where_it_stands_and_keeps_the_keys_for_its_text() {
    let mut stage = Stage::new(Host::truss());
    stage.write("wand\n");
    let told = |stage: &Stage| {
        let hint = stage
            .bar()
            .accesskit_node()
            .placeholder()
            .map(str::to_owned);
        hint.unwrap_or_default()
    };
    assert!(told(&stage).contains("steht die Wand rechts"));
    stage.press_with(Modifiers::COMMAND, Key::A);
    assert!(stage.commands().is_empty());
    stage.press(Key::Escape);
    stage.write("wand seite=links\n");
    assert!(told(&stage).contains("steht die Wand links"));
    stage.press(Key::Escape).press(Key::Escape);
    // Where timbers are asked for, all of them are an answer.
    stage.write("schieben\n");
    stage.press_with(Modifiers::COMMAND, Key::A);
    assert_eq!(stage.last(), ("edit.select", json!({"mode": "all"})));
}

// Arrangement

#[test]
fn new_elements_get_what_the_strip_says() {
    const NAME: &str = "Neue Hölzer: Name";
    const SECTION: &str = "Neue Hölzer: Querschnitt";
    let mut stage = Stage::new(Host::default());
    rewrite(&mut stage, NAME, "Sparren\n");
    rewrite(&mut stage, SECTION, "10cm x 240\n");
    let get = |stage: &Stage, names: [&str; 3]| {
        let (_, params) = stage.last();
        names.map(|name| params[name].clone())
    };
    // What a line leaves out comes from the strip, what it says changes the strip.
    stage.write("balken 0;0;0 5000;0;0\n");
    let sizes = get(&stage, ["name", "width", "height"]);
    assert_eq!(sizes, [json!("Sparren"), json!(100.0), json!(240.0)]);
    // The name that a word fills in is that of one timber only; a name that is typed is kept.
    stage.write("pfette 0;0;0 5000;0;0\n");
    assert_eq!(get(&stage, ["name", "width", "height"])[0], json!("Pfette"));
    assert_eq!(stage.field(NAME).value().as_deref(), Some("Sparren"));
    stage.write("balken 0;0;0 5000;0;0\n");
    assert_eq!(get(&stage, ["name", "width", "height"]), sizes);
    stage.write("balken 0;0;0 5000;0;0 60 120\n");
    assert_eq!(stage.field(SECTION).value().as_deref(), Some("60 × 120"));
    // The width of a panel is no cross section.
    stage.write("platte 0;0;0 2500 1250\n");
    let sizes = get(&stage, ["name", "length", "width"]);
    assert_eq!(sizes, [json!("Sparren"), json!(2500.0), json!(1250.0)]);

    // They are there again after the next start.
    let saved = serde_json::to_string(stage.window().settings()).unwrap();
    let settings = serde_json::from_str(&saved).unwrap();
    let mut stage = Stage::with(Host::default(), settings, [1280.0, 800.0], 1.0);
    stage.write("balken 0;0;0 5000;0;0\n");
    let sizes = get(&stage, ["name", "width", "height"]);
    assert_eq!(sizes, [json!("Sparren"), json!(60.0), json!(120.0)]);

    // A command that is already asking offers the new values.
    stage.write("balken\n0;0;0\n5000;0;0\n");
    rewrite(&mut stage, SECTION, "80x160\n");
    stage.write("\r");
    let sizes = get(&stage, ["name", "width", "height"]);
    assert_eq!(sizes, [json!("Sparren"), json!(80.0), json!(160.0)]);

    // One click marks what stands there.
    stage.field(SECTION).click();
    stage.run();
    stage.write("60x140\n");
    assert_eq!(stage.field(SECTION).value().as_deref(), Some("60 × 140"));
    rewrite(&mut stage, SECTION, "1.200x80\n");
    assert!(stage.shows("1200 oder 1,2?"));
    rewrite(&mut stage, SECTION, "80x160\n");

    // What cannot be used stays in the field with the reason and changes nothing.
    for text in ["80", "0x200", "80x"] {
        rewrite(&mut stage, SECTION, &format!("{text}\n"));
        assert!(stage.shows("Breite und Höhe, zum Beispiel"), "{text}");
        assert_eq!(stage.field(SECTION).value().as_deref(), Some(text));
    }
    stage.write("balken 0;0;0 5000;0;0\n");
    assert_eq!(get(&stage, ["name", "width", "height"]), sizes);
    // Empty means: as the command itself has it.
    rewrite(&mut stage, SECTION, "\n");
    stage.field(SECTION).click();
    stage.run();
    stage
        .press_with(Modifiers::COMMAND, Key::A)
        .press(Key::Delete)
        .press(Key::Enter);
    assert_eq!(stage.field(SECTION).value().as_deref(), Some("80 × 200"));
}

/// Red is `#d32f2f`, green `#2e8b3d`. The free choice begins with the present colour.
#[test]
fn colours_are_chosen_for_the_selected_and_for_new_elements() {
    const NONE: &str = "Farbe: ohne eigene";
    let open = |stage: &mut Stage, label: &str| {
        stage.harness.get_by_label(label).scroll_to_me();
        stage.run();
        stage.click(label);
    };
    let mut stage = selecting(&[2, 3]);
    open(&mut stage, NONE);
    stage.click("Rot");
    let given = |colour: &str| json!({"elements": [2, 3], "colour": colour});
    assert_eq!(stage.last(), ("edit.attributes", given("#d32f2f")));
    assert!(!stage.shows("Hellgrün"), "the choices are gone");
    // One of the two gets another one.
    let green = json!({"elements": [2], "colour": "grün"});
    stage.host().run("edit.attributes", &green);
    stage.run();
    open(&mut stage, "Farbe: verschiedene Werte");
    stage.click("Ohne eigene Farbe");
    assert_eq!(stage.last(), ("edit.attributes", given("")));
    assert!(stage.shows(NONE));
    stage.host().run("edit.attributes", &given("#123456"));
    stage.run();
    open(&mut stage, "Farbe: #123456");
    stage.click("Diese Farbe nehmen");
    assert_eq!(stage.last(), ("edit.attributes", given("#123456")));
    // A free choice that was not taken is forgotten: the next opening begins with the present colour again.
    open(&mut stage, "Farbe: #123456");
    let hues = stage.harness.get_by_label("Farbton").rect();
    stage.harness.drag_at(hues.center());
    stage.run();
    stage.harness.drop_at(hues.center());
    stage.run();
    stage.press(Key::Escape);
    assert!(!stage.shows("Diese Farbe nehmen"), "the choices are gone");
    open(&mut stage, "Farbe: #123456");
    stage.click("Diese Farbe nehmen");
    assert_eq!(stage.last(), ("edit.attributes", given("#123456")));

    // The strip gives new elements the colour, also after the next start, until it is taken away.
    let mut stage = Stage::new(Host::default());
    stage.click("Neue Hölzer: Farbe: ohne").click("Grün");
    let saved = serde_json::to_string(stage.window().settings()).unwrap();
    let settings = serde_json::from_str(&saved).unwrap();
    let mut stage = Stage::with(Host::default(), settings, [1280.0, 800.0], 1.0);
    stage.write("balken 0;0;0 5000;0;0\n");
    assert_eq!(stage.last().1["colour"], json!("#2e8b3d"));
    stage
        .click("Neue Hölzer: Farbe: Grün")
        .click("Ohne eigene Farbe");
    stage.write("balken 0;0;0 5000;0;0\n");
    assert_eq!(stage.last().1.get("colour"), None);
}

#[test]
fn saved_settings_come_back_and_broken_ones_are_repaired() {
    let area = |content: &str, side: &str, size: &str, visible: bool| {
        format!(
            r#"{{"content": {content}, "side": "{side}", "size": {size}, "visible": {visible}}}"#
        )
    };
    let bar = area(r#""command_bar""#, "left", "68", false);
    let twice = area(r#""inspector""#, "right", "-5", true);
    let huge = area(r#""lists""#, "left", "9e9", true);
    let no_tools = area(r#"{"tools": {"groups": []}}"#, "left", "0", true);
    // As it was saved before there were groups for aids, checks and others.
    let old = area(
        r#"{"tools": {"groups": ["create", "move", "change", "cut", "joint", "group", "list"]}}"#,
        "right",
        "316",
        true,
    );
    let old = format!(r#"{{"layout": [{old}]}}"#);
    for text in [
        serde_json::to_string(&workbench()).unwrap(),
        old.clone(),
        "{}".to_owned(),
        r#"{"shade": "light", "layout": []}"#.to_owned(),
        r#"{"language": "klingon", "defaults": {"name": "Sparren", "width": -5, "height": "x",
            "material": "C24\u0000"}}"#
            .to_owned(),
        r#"{"layout": "gone"}"#.to_owned(),
        r#"{"layout": [7, {"content": "inspector"}, {"content": "later", "side": "top"}]}"#
            .to_owned(),
        format!(r#"{{"layout": [{bar}, {twice}, {twice}, {huge}, {no_tools}]}}"#),
    ] {
        let settings: Settings = serde_json::from_str(&text).unwrap();
        let mut stage = Stage::with(Host::truss(), settings, [1280.0, 800.0], 1.0);
        // Whatever was saved, one can work: the bar is there and the model has room.
        stage.write("balken 0;0;0 5000;0;0 80 200\n");
        assert_eq!(stage.last().0, "beam.create", "{text}");
        assert!(stage.viewport().width() >= 240.0, "{text}");
        let repaired = stage.window().settings().clone();
        if text.contains("defaults") && text.contains("klingon") {
            // One bad value does not cost the good ones.
            assert_eq!(stage.last().1["name"], json!("Sparren"));
            assert_eq!(repaired.defaults.material, None);
        }
        if !text.contains("visible") {
            assert_eq!(repaired.layout, Layout::default(), "{text}");
        }
        for content in [Content::Inspector, Content::Lists, Content::Defaults] {
            let same = |area: &&Area| area.content == content;
            assert_eq!(
                repaired.layout.areas.iter().filter(same).count(),
                1,
                "{text}"
            );
        }
        let tools = |layout: &Layout| {
            let mut areas = layout.areas.iter();
            areas.find_map(|area| match &area.content {
                Content::Tools { groups } if groups.contains(&ToolGroup::Joint) => {
                    Some(groups.clone())
                }
                _ => None,
            })
        };
        if text == old {
            assert_eq!(tools(&repaired.layout), tools(&Layout::default()));
        }
        // Saved again, nothing changes any more.
        let saved = serde_json::to_string(&repaired).unwrap();
        let again = Stage::with(
            Host::truss(),
            serde_json::from_str(&saved).unwrap(),
            [1280.0, 800.0],
            1.0,
        );
        assert_eq!(again.harness.state().window.settings(), &repaired);
    }
}

// Seeing

#[test]
fn what_is_shown_goes_back_and_forward() {
    let mut stage = selecting(&[7]);
    let hidden = |stage: &mut Stage| -> Vec<u64> {
        let elements = stage.host().elements().into_iter();
        let hidden = elements.filter(|element| !element.visible);
        hidden.map(|element| element.id).collect()
    };
    stage.click("Wie vorher gezeigt");
    assert!(stage.shows("Es gibt keinen früheren Zustand"));
    for (button, expected) in [
        ("Ausblenden", vec![7]),
        ("Wie vorher gezeigt", vec![]),
        ("Wie nachher gezeigt", vec![7]),
        ("Nur diese zeigen", vec![1, 2, 3, 4, 5, 6, 8]),
        ("Alles zeigen", vec![]),
    ] {
        stage.click(button);
        assert_eq!(hidden(&mut stage), expected, "{button}");
    }

    // An empty view says why it is empty.
    stage.host().select(&[1, 2, 3, 4, 5, 6, 7, 8]);
    stage.run();
    assert!(!stage.shows("alle ausgeblendet, „Alles zeigen“"));
    stage.click("Ausblenden");
    assert!(stage.shows("alle ausgeblendet, „Alles zeigen“"));
}

#[test]
fn a_command_says_everything_at_once_and_late_news_arrive() {
    let mut stage = selecting(&[1, 2, 3, 4]);
    stage.press(Key::Delete);
    // Four joints are gone.
    assert!(stage.shows("… und 1 weitere"));
    let messages = |stage: &Stage| stage.harness.query_all_by_label("Schließen").count();
    assert_eq!(messages(&stage), 1);
    stage.press_with(Modifiers::COMMAND, Key::Z);
    assert!(stage.shows("Zurückgenommen: Löschen"));
    assert_eq!(
        messages(&stage),
        0,
        "that is said in the status line, and the joints are back"
    );

    stage.host().select(&[1]);
    stage.run();
    let away = json!({"elements": [4], "by": [0, 900, 0]});
    stage.host().session.execute("modify.move", &away).unwrap();
    stage.run();
    assert!(!stage.shows("Die Hölzer treffen sich nicht"));
    stage.host().session.wait_idle();
    stage.window().model_changed();
    stage.run();
    assert!(stage.shows("Die Hölzer treffen sich nicht"));
}

#[test]
fn a_click_on_a_view_leaves_the_chosen_parts_there_and_a_second_one_does_not() {
    let mut stage = Stage::new(Host::truss());
    for (name, part) in [("Eins", 1), ("Zwei", 2)] {
        let only = json!({"elements": [part], "mode": "isolate"});
        stage.host().run("edit.show", &only);
        stage.host().run("view.save", &json!({"name": name}));
    }
    stage.host().run("edit.show", &json!({"mode": "all"}));
    stage.host().select(&[1]);
    stage.run();
    let visible = |stage: &mut Stage| {
        let parts = stage.host().session.elements().into_iter();
        let parts = parts.filter(|own| own.visible);
        parts.map(|own| own.id).collect::<Vec<_>>()
    };
    stage.click("Zwei");
    assert_eq!(visible(&mut stage), [1, 2]);
    let told = "1 gewähltes Teil bleibt eingeblendet.";
    assert!(stage.shows(told));
    stage.click("Zwei");
    assert_eq!(visible(&mut stage), [2]);
    assert!(!stage.shows(told), "it is hidden now");
    // With all others hidden for good, showing everything shows nothing new, and still it is another view.
    let others = stage.host().session.elements().into_iter();
    let others: Vec<u64> = others.map(|own| own.id).filter(|id| *id > 2).collect();
    stage
        .host()
        .run("edit.delete", &json!({"elements": others}));
    stage.write("zeigen mode=alle\n");
    stage.host().select(&[1]);
    stage.run();
    for _ in 0..2 {
        stage.click("Zwei");
        assert_eq!(visible(&mut stage), [1, 2]);
        stage.write("zeigen mode=alle\n");
    }
    stage.host().run("edit.undo", &json!({}));
    stage.run();
    // Whoever showed something else in between comes to the view anew, also to one that was just kept.
    for just_kept in [false, true] {
        if just_kept {
            stage.write("ansichtmerken Drei\n");
        }
        stage.write("zeigen mode=alle\n");
        stage.host().select(&[3]);
        stage.run();
        stage.click(if just_kept { "Drei" } else { "Zwei" });
        assert_eq!(visible(&mut stage), [2, 3], "{just_kept}");
        assert!(stage.shows(told));
        stage.click(if just_kept { "Drei" } else { "Zwei" });
        assert_eq!(visible(&mut stage), [2]);
    }
    stage.write("ansichtverwerfen Drei\n");
    // The prompt lists the views; the arrow keys and Enter take one, and the rest is as usual.
    stage.host().run("edit.show", &json!({"mode": "all"}));
    stage.host().select(&[3]);
    stage.write("ansichtholen\n");
    stage.press(Key::ArrowDown);
    stage.press(Key::Enter);
    stage.press(Key::Enter);
    assert_eq!(visible(&mut stage), [1, 3]);
    // Esc first, and nothing stays.
    stage.host().select(&[]);
    stage.run();
    stage.write("ansichtholen Zwei\n");
    assert_eq!(visible(&mut stage), [2]);

    // Thrown away is the one that is shown, if nobody says otherwise, and undo brings it back.
    stage.write("ansichtverwerfen\n");
    stage.press(Key::Enter);
    assert_eq!(stage.last(), ("view.delete", json!({"name": "Zwei"})));
    stage.host().run("edit.undo", &json!({}));
    stage.run();

    let menu = |stage: &mut Stage, entry: &str| {
        stage.harness.get_by_label("Zwei").click_secondary();
        stage.run();
        let entries = stage.harness.query_all_by_label(entry);
        entries.last().into_iter().for_each(|entry| entry.click());
        stage.run();
    };
    menu(&mut stage, "Neu merken");
    let (id, params) = stage.last();
    assert_eq!((id, &params["name"]), ("view.save", &json!("Zwei")));
    menu(&mut stage, "Löschen");
    assert_eq!(stage.last(), ("view.delete", json!({"name": "Zwei"})));
    stage.host().run("edit.undo", &json!({}));
    stage.run();
    stage.harness.get_by_label("Zwei").click_secondary();
    stage.run();
    // The old name is marked, and the new one takes its place.
    stage.write("Giebel\n");
    let renamed = json!({"name": "Zwei", "to": "Giebel"});
    assert_eq!(stage.last(), ("view.rename", renamed));
    // It is still the one that is shown.
    stage.write("ansichtverwerfen\n");
    stage.press(Key::Enter);
    assert_eq!(stage.last(), ("view.delete", json!({"name": "Giebel"})));
    stage.host().run("edit.undo", &json!({}));
    stage.run();
    // Also when it has its old name back.
    stage.host().run("edit.undo", &json!({}));
    stage.run();
    stage.write("ansichtverwerfen\n");
    stage.press(Key::Enter);
    assert_eq!(stage.last(), ("view.delete", json!({"name": "Zwei"})));
}

// Hostile use

struct Random(u64);

impl Random {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        usize::try_from(self.0 >> 33).unwrap_or(0) % below
    }
}

#[test]
fn wild_typing_and_clicking_never_panics() {
    wild_typing_and_clicking(1, Settings::default());
}

#[test]
fn the_saved_views_are_tabs_below_the_model() {
    let mut stage = Stage::new(Host::truss());
    let whole = stage.viewport();
    let keep = |stage: &mut Stage, name: &str| {
        let params = json!({"name": name, "scene": {"of": name}});
        stage.host().run("view.save", &params);
        stage.run();
    };
    keep(&mut stage, "Dach");
    // The model gives the row its room.
    let model = stage.viewport();
    assert!(model.height() < whole.height() && model.min == whole.min);
    stage.click("Dach");
    assert_eq!(stage.last(), ("view.restore", json!({"name": "Dach"})));
    let camera = stage.harness.state_mut().view.take();
    assert_eq!(camera, Some(json!({"of": "Dach"})));
    let is_marked = |stage: &Stage, name: &str| {
        let tab = stage.harness.get_by_label(name).accesskit_node();
        tab.toggled() == Some(Toggled::True)
    };
    keep(&mut stage, "Wand");
    assert!(is_marked(&stage, "Dach") && !is_marked(&stage, "Wand"));
    for mode in ["add", "camera"] {
        stage.write(&format!("ansichtholen Wand mode={mode}\n"));
        assert_eq!(
            stage.last(),
            ("view.restore", json!({"name": "Wand", "mode": mode}))
        );
        assert!(is_marked(&stage, "Dach") && !is_marked(&stage, "Wand"));
    }
    // The camera may have moved on: the marked one goes back too.
    stage.click("Dach");
    assert_eq!(stage.last(), ("view.restore", json!({"name": "Dach"})));

    // What is saved as it is seen is shown, but a property hides nothing before the view is restored.
    stage.write("ansichtmerken Stiele by=name text=Stiel\n");
    assert!(is_marked(&stage, "Dach") && !is_marked(&stage, "Stiele"));
    stage.write("ansichtmerken Jetzt\n");
    assert!(is_marked(&stage, "Jetzt"));

    // Those without room are counted, and the count leads to the list.
    for number in 1..=40 {
        keep(&mut stage, &format!("Ansicht {number}"));
    }
    assert!(!stage.shows("Ansicht 40"));
    stage.click("Alle gemerkten Ansichten in der Liste");
    assert!(stage.open_tabs().contains(&"Ansichten".to_owned()));

    let settings = Settings {
        hides_view_tabs: true,
        ..Settings::default()
    };
    let mut stage = Stage::with(Host::truss(), settings, [1280.0, 800.0], 1.0);
    keep(&mut stage, "Dach");
    assert_eq!(stage.viewport(), whole);
}

#[test]
fn wild_typing_and_clicking_on_a_workbench_never_panics() {
    wild_typing_and_clicking(2, workbench());
}

#[allow(clippy::indexing_slicing)]
fn wild_typing_and_clicking(seed: u64, settings: Settings) {
    const TEXTS: [&str; 20] = [
        "balken ",
        "zapfen",
        "ändern",
        "schieben ",
        "0;0;0",
        "@",
        "1e999",
        "\"",
        "#4",
        "🪵",
        "80x200",
        "länge",
        "_",
        "=",
        "((((",
        "\u{202e}",
        "\0",
        "anordnung",
        "neu",
        "nummern",
    ];
    const KEYS: [Key; 16] = [
        Key::Enter,
        Key::Enter,
        Key::Enter,
        Key::Escape,
        Key::Tab,
        Key::ArrowUp,
        Key::ArrowDown,
        Key::F6,
        Key::Delete,
        Key::Backspace,
        Key::Home,
        Key::End,
        Key::PageDown,
        Key::Space,
        Key::F3,
        Key::F4,
    ];
    const STRUCK: [&str; 16] = [
        "V", "L", "C", "S", "E", "D", "0", "1", "Alt+S", "Ctrl+A", "M", "/", "?", "Num*", "Space",
        "Enter",
    ];
    const WITH_CTRL: [Key; 6] = [Key::Z, Key::Y, Key::A, Key::K, Key::Enter, Key::N];
    let mut random = Random(seed);
    let mut stage = Stage::with(Host::truss(), settings, [800.0, 500.0], 1.0);
    // Nobody can stop people from typing signs that no font has.
    stage
        .harness
        .ctx
        .set_missing_glyph_policy(MissingGlyphPolicy::Tofu);
    for _ in 0..200 {
        match random.next(6) {
            0..=1 => stage
                .harness
                .event(Event::Text(TEXTS[random.next(TEXTS.len())].into())),
            2 => stage.harness.key_press(KEYS[random.next(KEYS.len())]),
            3 => {
                let events = struck(STRUCK[random.next(STRUCK.len())]);
                stage.harness.input_mut().events.extend(events);
            }
            4 => {
                let key = WITH_CTRL[random.next(WITH_CTRL.len())];
                stage.harness.key_press_modifiers(Modifiers::COMMAND, key);
            }
            _ => {
                #[expect(clippy::cast_precision_loss)]
                let at = pos2(random.next(800) as f32, random.next(500) as f32);
                stage.harness.drag_at(at);
                stage.harness.drop_at(at);
            }
        }
        stage.harness.run_steps(2);
        stage.harness.state().files.borrow_mut().reply = Some(FileReply::Cancelled);
    }
}
