//! The list of recent files, the folders of the file dialogs and the question after a crash.

mod host;
mod stage;

use std::path::Path;

use egui::{Key, Modifiers, OutputCommand};
use egui_kittest::kittest::{NodeT, Queryable};
use frato_command::Message;
use frato_ui::{FileReply, Notice, Recovered, RecoveryAnswer, Settings};
use host::Host;
use serde_json::json;
use stage::Stage;

/// Two saved drawings, and the folder they lie in.
fn two_files() -> (std::path::PathBuf, std::path::PathBuf) {
    let folder = host::folder();
    let mut host = Host::truss();
    let (first, second) = (folder.join("Halle.frato"), folder.join("Scheune.frato"));
    host.run("file.save", &json!({"path": first}));
    host.run("file.save", &json!({"path": second}));
    (first, second)
}

#[test]
fn recent_files_open_through_the_command_and_a_missing_one_cannot_be_chosen() {
    let (first, second) = two_files();
    let gone = first.with_file_name("Weg.frato");
    let settings = Settings {
        recent: vec![gone.clone(), second.clone()],
        ..Settings::default()
    };
    let mut stage = Stage::with(Host::default(), settings, [1280.0, 800.0], 1.0);
    stage.harness.get_by_label("Zuletzt benutzt").click();
    stage.run();
    assert!(stage.shows("nicht mehr vorhanden"));
    stage.harness.get_by_label_contains("Weg.frato").click();
    stage.run();
    assert!(stage.commands().is_empty(), "a missing file is not opened");

    stage.harness.get_by_label("Zuletzt benutzt").click();
    stage.run();
    stage.harness.get_by_label_contains("Scheune.frato").click();
    stage.run();
    assert_eq!(stage.last(), ("file.open", json!({"path": second})));
    // Timbers and joints are not added up. The post holds a tenon and a trimmed brace.
    assert!(stage.shows("Öffnen: 8 Hölzer, 4 Verbindungen"));
    stage.write("löschen #4\n");
    assert!(stage.shows("1 Holz und 2 Verbindungen entfernt"));
    // It is the drawing's file now, so it is at the top, once, and the list is still ten at most.
    let recent = &stage.window().settings().recent;
    assert_eq!(recent, &[second.clone(), gone]);
    stage.host().run("file.save", &json!({"path": first}));
    stage.run();
    assert_eq!(stage.window().settings().recent[..2], [first, second]);
}

#[test]
fn a_recent_file_asks_before_it_replaces_unsaved_work() {
    let (_, second) = two_files();
    let settings = Settings {
        recent: vec![second.clone()],
        ..Settings::default()
    };
    let mut stage = Stage::with(Host::default(), settings, [1280.0, 800.0], 1.0);
    stage.write("balken 0;0;0 5000;0;0 80 200\n");
    stage.harness.get_by_label("Zuletzt benutzt").click();
    stage.run();
    stage.harness.get_by_label_contains("Scheune.frato").click();
    stage.run();
    assert!(stage.shows("Änderungen speichern?"));
    stage.press(Key::Escape);
    assert_eq!(stage.commands(), ["beam.create"]);
    stage.harness.get_by_label("Zuletzt benutzt").click();
    stage.run();
    stage.harness.get_by_label_contains("Scheune.frato").click();
    stage.run();
    stage.click("Nicht speichern");
    assert_eq!(
        stage.last(),
        ("file.open", json!({"path": second, "discard": true}))
    );
}

#[test]
fn a_file_dropped_on_the_window_is_opened_like_a_chosen_one() {
    let (first, _) = two_files();
    let mut stage = Stage::new(Host::default());
    let with = |ending: &str| first.with_extension(ending);
    for (path, command) in [
        (with("BTLx"), "file.import_btlx"),
        (with("ifc"), "file.import_ifc"),
        (with("STP"), "file.import_step"),
        (with("DXF"), "file.open"),
        (first.clone(), "file.open"),
    ] {
        let scene = stage.harness.state_mut();
        scene.window.open_path(&mut scene.host, path.clone());
        stage.run();
        assert_eq!(stage.last(), (command, json!({"path": path})));
    }
    // Only the last file is there; the view has to go to it.
    assert_eq!(stage.harness.state().opened, 1);
}

#[test]
fn a_drawing_made_from_another_file_goes_by_its_name_until_it_is_saved() {
    let folder = host::folder();
    let ifc = folder.join("Halle.ifc");
    Host::truss().run("file.export_ifc", &json!({"path": ifc}));
    let open = |stage: &mut Stage, path: &Path| {
        let scene = stage.harness.state_mut();
        scene.window.open_path(&mut scene.host, path.to_path_buf());
        stage.run();
    };
    let mut stage = Stage::new(Host::default());
    // Into an empty drawing, it is this drawing.
    open(&mut stage, &ifc);
    assert!(stage.shows("Halle · aus Halle.ifc"));
    stage.write("speichern\n");
    let name = stage.asked().and_then(|asked| asked.file_name);
    assert_eq!(name.as_deref(), Some("Halle.frato"));
    stage.reply(FileReply::Chosen(folder.join("Dach.frato")));
    assert!(stage.shows("Dach.frato") && !stage.shows("aus Halle.ifc"));
    // A drawing without a file is no part of the job before.
    let documents = host::folder();
    stage.window().set_documents(Some(documents.clone()));
    stage.write("neu\nspeichern\n");
    let place = stage.asked().and_then(|asked| asked.folder);
    assert_eq!(place, Some(documents));
    stage.reply(FileReply::Cancelled);
    stage.press(Key::Escape);

    // Among parts that are there, it is only an addition.
    stage.write("neu\nbalken 0;0 5000;0\n");
    open(&mut stage, &ifc);
    assert!(stage.shows("Neue Zeichnung"));

    // What is opened takes the place of the drawing, whatever was in it.
    let plan = folder.join("Grundriss.dxf");
    let line = "0\nLINE\n8\n0\n10\n0\n20\n0\n11\n6000\n21\n0";
    let entities = format!("0\nSECTION\n2\nENTITIES\n{line}\n0\nENDSEC\n0\nEOF\n");
    std::fs::write(&plan, entities).unwrap();
    open(&mut stage, &plan);
    stage.click("Nicht speichern");
    assert!(stage.shows("Grundriss · aus Grundriss.dxf"));
}

#[test]
fn file_dialogs_start_where_the_last_file_of_that_kind_was() {
    let remembered = host::folder();
    let settings = Settings {
        folders: [("step".to_owned(), remembered.clone())].into(),
        ..Settings::default()
    };
    let mut stage = Stage::with(Host::truss(), settings, [1280.0, 800.0], 1.0);
    stage.write("step\n");
    assert_eq!(
        stage.asked().and_then(|asked| asked.folder),
        Some(remembered)
    );
    let elsewhere = host::folder();
    stage.reply(FileReply::Chosen(elsewhere.join("Halle.step")));
    assert_eq!(
        stage.window().settings().folders.get("step"),
        Some(&elsewhere)
    );
}

/// Never where the program was started from. Everything here goes through one place for all commands.
#[test]
fn a_file_without_its_place_goes_beside_the_drawing_or_to_the_documents() {
    let (documents, beside, given) = (host::folder(), host::folder(), host::folder());
    std::fs::create_dir(beside.join("Listen")).unwrap();
    let whole = given.join("ganz.csv");
    // (is the drawing saved, the line, the file)
    let cases = [
        (
            false,
            "stückliste holz.csv".to_owned(),
            documents.join("holz.csv"),
        ),
        (
            false,
            "speichern haus.frato".to_owned(),
            documents.join("haus.frato"),
        ),
        (
            true,
            "stückliste holz.csv".to_owned(),
            beside.join("holz.csv"),
        ),
        (
            true,
            format!(
                "stückliste .{0}Listen{0}holz.csv",
                std::path::MAIN_SEPARATOR
            ),
            beside.join("Listen").join("holz.csv"),
        ),
        (true, "step haus.step".to_owned(), beside.join("haus.step")),
        (
            true,
            format!("stückliste {}", whole.display()),
            whole.clone(),
        ),
    ];
    for (is_saved, line, file) in cases {
        let mut host = Host::truss();
        if is_saved {
            host.run("file.save", &json!({"path": beside.join("Dach.frato")}));
        }
        let mut stage = Stage::new(host);
        stage.window().set_documents(Some(documents.clone()));
        stage.write(&format!("{line}\n"));
        assert!(file.is_file(), "{line}: no {}", file.display());
        assert!(
            stage.shows(&format!("Gespeichert in {}", file.display())),
            "{line}"
        );
        std::fs::remove_file(&file).unwrap();
    }
    // What is read lies beside the drawing or among the documents, whichever has it.
    Host::truss().run("file.save", &json!({"path": documents.join("Haus.frato")}));
    let mut host = Host::truss();
    host.run("file.save", &json!({"path": beside.join("Dach.frato")}));
    let mut stage = Stage::new(host);
    stage.window().set_documents(Some(documents.clone()));
    stage.write("öffnen Haus.frato\n");
    let opened = documents.join("Haus.frato");
    assert_eq!(stage.last(), ("file.open", json!({"path": opened})));
}

#[test]
fn the_copy_from_before_a_crash_is_asked_about_and_the_answer_is_given_back() {
    let found = |id: &str| Recovered {
        id: id.to_owned(),
        name: Some("Dach Süd".to_owned()),
        when: frato_command::Message::new("2026-12-22 14:32", "22.12.2026 um 14:32 Uhr"),
        original: None,
    };
    for (press, expected) in [
        (None, RecoveryAnswer::Restore("a".into())),
        (Some(Key::Escape), RecoveryAnswer::Later("a".into())),
    ] {
        let mut stage = Stage::new(Host::default());
        stage.window().offer_recovery(vec![found("a"), found("b")]);
        stage.run();
        assert!(stage.shows("Arbeit wieder aufnehmen?"));
        assert!(stage.shows("Dach Süd"));
        assert!(stage.shows("22.12.2026 um 14:32 Uhr"));
        // What is typed does not reach the command line behind the question.
        stage.write_at_once("balken");
        assert_eq!(stage.line(), "");
        match press {
            Some(key) => stage.press(key),
            None => stage.press(Key::Enter),
        };
        assert_eq!(stage.window().take_recovery_answers(), [expected]);
        // The second copy follows, now the only one.
        assert!(stage.shows("Arbeit wieder aufnehmen?"));
        assert!(!stage.shows("Danach noch"));
    }
    let mut stage = Stage::new(Host::default());
    stage.window().offer_recovery(vec![found("a")]);
    stage.run();
    let delete = stage
        .harness
        .query_all_by_label("Löschen")
        .find(|node| !node.accesskit_node().is_disabled());
    delete.unwrap().click();
    stage.run();
    assert_eq!(
        stage.window().take_recovery_answers(),
        [RecoveryAnswer::Delete("a".into())]
    );
    stage.press_with(Modifiers::NONE, Key::Enter);
    assert!(!stage.shows("Arbeit wieder aufnehmen?"));
}

#[test]
fn a_note_about_a_crash_opens_when_asked_and_can_be_copied() {
    let note = Notice {
        title: Message::new("It ended by accident", "Unerwartet beendet"),
        said: Message::new("There is a note.", "Es gibt eine Notiz."),
        text: Message::new("Place: engine.rs:12", "Stelle: engine.rs:12"),
        is_folded: true,
    };
    let mut stage = Stage::new(Host::default());
    stage.window().show_notice(note.clone());
    stage.run();
    assert!(stage.shows("Es gibt eine Notiz."));
    assert!(!stage.shows("Stelle: engine.rs:12"), "only when asked for");
    stage.press(Key::Enter);
    assert!(stage.shows("Stelle: engine.rs:12"));
    // The button of the command that copies timbers cannot be pressed now.
    let copy = stage
        .harness
        .query_all_by_label("Kopieren")
        .find(|node| !node.accesskit_node().is_disabled());
    copy.unwrap().click();
    let is_copied = (0..4).any(|_| {
        stage.harness.step();
        let done = &stage.harness.output().platform_output.commands;
        done.contains(&OutputCommand::CopyText("Stelle: engine.rs:12".to_owned()))
    });
    assert!(is_copied);
    assert!(stage.shows("Es gibt eine Notiz."), "copying leaves it open");
    stage.press(Key::Escape);
    assert!(!stage.shows("Es gibt eine Notiz."));

    // Who does not want to see it is rid of it, and works on.
    stage.window().show_notice(note);
    stage.run();
    stage.press(Key::Escape);
    assert!(!stage.shows("Es gibt eine Notiz."));
    stage.write_at_once("balken");
    assert_eq!(stage.line(), "balken");
}
