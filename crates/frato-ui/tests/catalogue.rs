//! Parts that hang at the cursor, out of the clipboard and out of the catalogue, see
//! `docs/specs/catalogue.md`.

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod host;
mod stage;

use egui::{Event, Key, Modifiers, accesskit::Role};
use egui_kittest::kittest::{NodeT, Queryable};
use frato_command::CommandHost;
use frato_geom::DVec3;
use frato_ui::{ListTab, Pick, Wanted};
use host::Host;
use serde_json::json;
use stage::Stage;

fn point(x: f64) -> Pick {
    Pick::Point(DVec3::new(x, 0.0, 0.0))
}

fn count(stage: &mut Stage) -> usize {
    CommandHost::elements(&*stage.host()).len()
}

#[test]
fn copied_parts_hang_at_the_cursor_one_after_the_other_and_never_go_into_a_text() {
    let mut stage = Stage::new(Host::truss());
    let all = count(&mut stage);
    stage.host().select(&[1]);
    stage.window().model_changed();
    stage.run();

    // Somebody who writes means the text.
    stage.write("bal");
    stage.harness.event(Event::Copy);
    stage.run();
    assert_eq!(stage.host().clipboard(), None);
    stage.press(Key::Escape);
    stage.harness.event(Event::Copy);
    stage.run();
    let parts = stage.host().clipboard().unwrap();

    stage.harness.event(Event::Paste(parts.clone()));
    stage.run();
    let running = stage.window().running().unwrap();
    assert_eq!(
        (running.command, running.wanted),
        ("clipboard.paste", Wanted::Point)
    );
    assert!(stage.pick(point(10_000.0)));
    // The angle is said once, and holds for all that follow.
    stage.press_with(Modifiers::COMMAND, Key::ArrowDown);
    stage.write("Gedreht\n90\n");
    assert!(stage.pick(point(20_000.0)));
    assert!(stage.pick(point(30_000.0)));
    assert_eq!(count(&mut stage), all + 3);
    let (id, params) = stage.last();
    let turn = params["turn"].as_f64().unwrap();
    assert_eq!(id, "clipboard.paste");
    assert!((turn - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    stage.press(Key::Escape);
    assert!(stage.window().running().is_none());

    // In a field of the window they are no text, and nothing hangs.
    stage.window().set_settings(frato_ui::Settings {
        list_tab: ListTab::Catalog,
        ..frato_ui::Settings::default()
    });
    stage.run();
    stage.press(Key::F4);
    stage.field("Name suchen").click();
    stage.run();
    stage.harness.event(Event::Paste(parts));
    stage.run();
    assert!(stage.window().running().is_none());
    let field = stage.field("Name suchen").value();
    assert_eq!(field.unwrap_or_default(), "");

    // What is no part is said, and nothing begins.
    stage.press(Key::Escape);
    stage
        .harness
        .event(Event::Paste("FratoCAD 1\n???".to_owned()));
    stage.run();
    assert!(stage.window().running().is_none());
    assert!(stage.shows("Zwischenablage sind beschädigt"));
}

#[test]
fn a_catalogue_entry_from_the_window_uses_the_first_chosen_timbers_start() {
    let folder = tempfile::tempdir().unwrap();
    let mut host = Host::default();
    host.session
        .set_catalog_folder(Some(folder.path().to_path_buf()));
    let beam = |start, end| json!({"start": start, "end": end, "width": 80, "height": 100});
    host.run("beam.create", &beam([0, 0, 0], [1000, 0, 0]));
    host.run("beam.create", &beam([1000, 1000, 2000], [2000, 1000, 1000]));
    host.select(&[2]);
    host.run("edit.select", &json!({"elements": [1], "mode": "add"}));
    let mut stage = Stage::new(host);
    stage.write("inkatalog name=Rafter\n");

    // Element 2 was drawn from the higher end and chosen first. That end is at the pointer
    // both before and after placement, not the low corner of the assembly.
    let params = json!({"part": "Rafter"});
    let (_, base) = stage
        .host()
        .session
        .hanging("catalog.insert", &params)
        .unwrap();
    assert_eq!(base, DVec3::new(1000., 1000., 2000.));
    stage.write("katalogteil Rafter\n");
    assert!(stage.pick(point(10_000.0)));
    let placed = stage.host().place(4).unwrap();
    assert_eq!(placed.start, [10_000., 0., 0.]);
    assert!(DVec3::from_array(placed.end).distance(DVec3::new(11_000., 0., -1000.)) < 1e-9);
}

#[test]
fn a_click_on_a_part_of_the_catalogue_hangs_it_at_the_cursor() {
    let folder = tempfile::tempdir().unwrap();
    let mut host = Host::truss();
    host.session
        .set_catalog_folder(Some(folder.path().to_path_buf()));
    for (name, group) in [("Pfosten", "Rahmen"), ("Binder", "Dach")] {
        let part = json!({"name": name, "group": group, "elements": [1], "remark": "r"});
        host.run("catalog.save", &part);
    }
    let settings = frato_ui::Settings {
        list_tab: ListTab::Catalog,
        ..frato_ui::Settings::default()
    };
    let mut stage = Stage::with(host, settings, [1280.0, 900.0], 1.0);
    let all = count(&mut stage);
    stage.press(Key::F4);
    // The search goes through all groups.
    stage.field("Name suchen").click();
    stage.run();
    stage.write("pfo");
    assert!(!stage.shows("Dach/Binder"));
    stage.click("Rahmen/Pfosten");
    let running = stage.window().running().unwrap();
    assert_eq!(running.command, "catalog.insert");
    assert_eq!(running.params["part"], json!("Rahmen/Pfosten"));
    assert!(stage.pick(point(10_000.0)) && stage.pick(point(20_000.0)));
    assert_eq!(count(&mut stage), all + 2);
    // One step out, although the part was an answer too.
    stage.press(Key::Escape);
    assert!(stage.window().running().is_none());

    stage.host().run(
        "catalog.edit",
        &json!({"part": "Rahmen/Pfosten", "name": "Pfosten 12"}),
    );
    stage.window().model_changed();
    stage.run();
    stage.click("Rahmen/Pfosten 12");
    stage.press(Key::Escape);
    stage.click("Aus dem Katalog löschen");
    assert_eq!(stage.host().catalog().parts.len(), 1);
}

/// A host with these parts in its catalogue, the window on the tab with them.
fn with_catalogue(mut host: Host, folder: &std::path::Path, size: [f32; 2]) -> Stage {
    host.session.set_catalog_folder(Some(folder.to_path_buf()));
    for name in ["Pfosten", "Binder"] {
        let part = json!({"name": name, "group": "Dach", "elements": [1]});
        host.run("catalog.save", &part);
    }
    let settings = frato_ui::Settings {
        list_tab: ListTab::Catalog,
        ..frato_ui::Settings::default()
    };
    let mut stage = Stage::with(host, settings, size, 1.0);
    stage.press(Key::F4);
    stage
}

#[test]
fn the_question_for_a_part_lists_those_that_are_there() {
    let folder = tempfile::tempdir().unwrap();
    let mut stage = with_catalogue(Host::truss(), folder.path(), [1280.0, 900.0]);
    // With the lists closed nothing else shows them.
    stage.press(Key::F4);
    stage.write("katalogteil\n");
    let offered = |stage: &Stage| {
        let rows = stage.harness.query_all_by_role(Role::ListBoxOption);
        let names = rows.map(|row| row.accesskit_node().label().unwrap_or_default());
        names.collect::<Vec<_>>()
    };
    assert_eq!(offered(&stage), ["Dach/Binder", "Dach/Pfosten"]);
    // Any piece of the name, as in the tab.
    stage.write("fost");
    assert_eq!(offered(&stage), ["Dach/Pfosten"]);
    stage.press(Key::ArrowDown).press(Key::Enter);
    let running = stage.window().running().unwrap();
    assert_eq!(running.params["part"], json!("Dach/Pfosten"));
    assert_eq!(running.wanted, Wanted::Point);
}

#[test]
fn whoever_comes_back_to_the_window_sees_what_others_put_into_the_catalogue() {
    let folder = tempfile::tempdir().unwrap();
    let mut stage = with_catalogue(Host::truss(), folder.path(), [1280.0, 900.0]);
    let group = folder.path().join("Dach");
    let come = |stage: &mut Stage, name: &str| {
        std::thread::sleep(std::time::Duration::from_millis(40));
        std::fs::copy(group.join("Binder.frato"), group.join(name)).unwrap();
        stage.run();
    };
    come(&mut stage, "Eins.frato");
    assert!(!stage.shows("Dach/Eins"));
    stage.harness.event(Event::WindowFocused(true));
    stage.run();
    assert!(stage.shows("Dach/Eins"));
    // Or to the tab.
    stage.tab("Materialien");
    come(&mut stage, "Zwei.frato");
    stage.tab("Katalog");
    assert!(stage.shows("Dach/Zwei"));
}

/// The small screen of many laptops, with a drawing in which every tab says how much it has.
#[test]
fn on_a_small_screen_the_tabs_are_one_row_and_the_cards_are_whole() {
    let folder = tempfile::tempdir().unwrap();
    let mut host = Host::with_count(953);
    for n in 0..10 {
        let y = 9000 + n * 3000;
        let wall = json!({"start": [0, y, 0], "end": [3000, y, 0]});
        host.run("wall.create", &wall);
    }
    for id in 1..4 {
        let assembly = json!({"elements": [id], "name": format!("B{id}")});
        host.run("assembly.create", &assembly);
    }
    let mut stage = with_catalogue(host, folder.path(), [1366.0, 768.0]);
    let top = |tab: &str| {
        let tab = stage.harness.get_by_role_and_label(Role::Tab, tab);
        tab.rect().top()
    };
    assert_eq!(top("Hölzer"), top("Meldungen"));
    let bottom = |stage: &Stage| stage.harness.get_by_label("Dach/Binder").rect().bottom();
    assert!(bottom(&stage) <= stage.bar().rect().top());
    // With the fields of a part below them.
    stage.click("Dach/Binder");
    stage.press(Key::Escape);
    let fields = stage.harness.get_by_label_contains(": Bemerkung");
    assert!(bottom(&stage) <= fields.rect().top());
}
