//! The buttons of messages: the way on that a command offers, and the parts that a message names.

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod host;
mod stage;

use egui::{Event, Key, Modifiers};
use egui_kittest::kittest::Queryable;
use frato_command::{CommandHost, Message, Next, Text};
use host::Host;
use serde_json::json;
use stage::Stage;

/// The Enter behind a typed line is let go first; a key that is held down answers nothing.
fn press_alt_enter(stage: &mut Stage) {
    stage.harness.event(Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    stage.run();
    stage.press_with(Modifiers::ALT, Key::Enter);
}

/// A wall goes out from under its floor and its roof, by a line without `take_along`. The button brings them along in one
/// step; taken back, it is there again.
#[test]
fn a_button_goes_the_way_that_a_message_offers() {
    let mut stage = Stage::new(Host::default());
    for line in [
        "wand 0;0 10000;0",
        "wand 10000;0 10000;8000",
        "wand 10000;8000 0;8000",
        "wand 0;8000 0;0",
        "decke alle",
        "wanddaten 1 start=0;300 end=10000;300",
    ] {
        stage.write_at_once(&format!("{line}\n"));
    }
    let refused = stage.host().refusals.clone();
    assert!(
        stage.shows("Zum Nachziehen: „nachziehen wand=1“."),
        "{refused:?}"
    );
    // The text of the message has the word as well, among others.
    let has_button = |stage: &Stage| stage.harness.query_all_by_label("Nachziehen").count() > 0;
    let steps = |stage: &mut Stage| stage.host().document().undo;
    let moved = steps(&mut stage);
    press_alt_enter(&mut stage);
    assert_eq!(stage.last(), ("house.settle", json!({"wall": 1})));
    assert!(stage.shows("Erledigt."));
    assert!(!has_button(&stage));
    assert_ne!(steps(&mut stage), moved);

    // One step back, and the way is open once more: on the screen and in the list.
    stage.write_at_once("rückgängig\n");
    assert_eq!(steps(&mut stage), moved);
    assert!(!stage.shows("Erledigt."));
    stage.harness.run_steps(400);
    assert!(!stage.shows("Zum Nachziehen"));
    stage.press(Key::F7);
    stage.click("Nachziehen");
    assert_eq!(stage.last(), ("house.settle", json!({"wall": 1})));
    assert!(stage.shows("Erledigt."));
}

/// The button is there only while the drawing is exactly as it was when the message came, or after another button of the
/// same command. `!` presses a button.
#[test]
fn a_way_is_open_only_in_the_state_that_the_message_is_about() {
    #[derive(Debug, PartialEq)]
    enum Way {
        Open,
        Done,
        Gone,
    }
    let house = "wand 0;0 10000;0 | wand 10000;0 10000;8000 | wand 10000;8000 0;8000 | wand 0;8000 0;0 | decke alle";
    let beam = "balken 0;-5000 3000;-5000";
    let cases = [
        ("alles".to_owned(), Way::Open),
        (beam.to_owned(), Way::Gone),
        (format!("{beam} | rückgängig"), Way::Open),
        (format!("{beam} | rückgängig | rückgängig"), Way::Gone),
        ("rückgängig | wieder".to_owned(), Way::Open),
        ("!Nachziehen".to_owned(), Way::Done),
        ("!Nachziehen | rückgängig".to_owned(), Way::Open),
        ("!Nachziehen | rückgängig | wieder".to_owned(), Way::Done),
        (format!("!Nachziehen | rückgängig | {beam}"), Way::Gone),
        // Moved back by hand.
        ("wanddaten 4 start=0;8000 end=0;0".to_owned(), Way::Gone),
        // The new wall gets the number 4 again.
        ("wandweg 4 | wand 0;8000 0;0".to_owned(), Way::Gone),
        ("!Nebenwand".to_owned(), Way::Open),
        ("!Nebenwand | !Nachziehen".to_owned(), Way::Done),
        ("!Nebenwand | rückgängig".to_owned(), Way::Open),
        (format!("!Nebenwand | {beam}"), Way::Gone),
        (format!("neu discard=ja | {house}"), Way::Gone),
    ];
    let mut failures = Vec::new();
    for (between, expected) in cases {
        let mut stage = Stage::new(Host::default());
        let go = |stage: &mut Stage, lines: &str| {
            for line in lines.split(" | ") {
                match line.strip_prefix('!') {
                    Some(label) => stage.click(label),
                    None => stage.write_at_once(&format!("{line}\n")),
                };
            }
        };
        go(&mut stage, house);
        // A second way of the same command.
        let params = json!({"start": [20000, 0, 0], "end": [25000, 0, 0]});
        let other = Next {
            id: "wall.create",
            label: Text::new("Wall beside", "Nebenwand"),
            params: params.as_object().cloned().unwrap(),
        };
        let note = Message::new("There is room beside it.", "Daneben ist Platz.");
        stage.host().notes.push(note.going_on(other));
        go(&mut stage, "wanddaten 4 start=300;8000 end=300;0");
        go(&mut stage, &between);
        let refused = stage.host().refusals.clone();
        let has_button = stage.harness.query_all_by_label("Nachziehen").count() > 0;
        // Without the other one, only its own message says what became of it.
        let text = stage.harness.query_all_by_label("Erledigt.").count();
        let is_beside = between.contains("Nebenwand") && !between.ends_with("rückgängig");
        let way = match (has_button, text > usize::from(is_beside)) {
            (true, _) => Way::Open,
            (false, true) => Way::Done,
            (false, false) => Way::Gone,
        };
        if way != expected || !refused.is_empty() {
            failures.push(format!("{between}: {way:?}, not {expected:?}; {refused:?}"));
        }
    }
    assert!(failures.is_empty(), "\n{}\n", failures.join("\n"));
}

/// A line that a message gives for this very case has a button, but not an example, not one that takes something away and
/// not one that cannot run. No key runs it, it makes one step, and it is gone with its message.
#[test]
fn a_recommended_line_runs_by_click_only() {
    let mut stage = Stage::new(Host::default());
    stage.write_at_once("wand 0;0 5000;0\n");
    let text = "Höher: „wanddaten 1 höhe=2800“. Oder „wandweg 1“.";
    let lines = [
        ("walldata 1 height=2800", "wanddaten 1 höhe=2800", true),
        (
            "walldata 1 name=\"South wall\"",
            "wanddaten 1 name=\"Wand Süd\"",
            true,
        ),
        ("removewall 1", "wandweg 1", false),
        ("walldata 1 height=", "wanddaten 1 höhe=…", false),
    ];
    let buttons = |stage: &Stage| {
        let all = stage.harness.query_all_by_label_contains("Ausführen: ");
        all.count()
    };
    stage.window().remark(Message::new(text, text));
    stage.run();
    assert_eq!(buttons(&stage), 0, "examples only");
    for (en, de, has_button) in lines {
        let before = stage.host().document();
        stage
            .window()
            .remark(Message::new(text, text).with_line(en, de));
        stage.run();
        assert_eq!(buttons(&stage), usize::from(has_button), "{de}");
        press_alt_enter(&mut stage);
        let state = |stage: &mut Stage| stage.host().document().state;
        assert_eq!(state(&mut stage), before.state, "{de} ran by a key");
        if !has_button {
            continue;
        }
        let button = stage.harness.get_by_label_contains("Ausführen: ");
        button.click();
        stage.run();
        assert_eq!(stage.last().0, "wall.edit", "{de}");
        assert_ne!(state(&mut stage), before.state, "{de}");
        assert_eq!(buttons(&stage), 0, "{de}");
        if de.contains("name") {
            assert_eq!(stage.last().1["name"], json!("Wand Süd"));
        }
        stage.write_at_once("zurück\n");
        assert_eq!(state(&mut stage), before.state, "{de} is one step");
        // Off the screen it is only to be read, in the list of messages as well.
        stage.press(Key::Escape);
        assert_eq!(buttons(&stage), 0, "{de}");
    }
    assert!(stage.host().refusals.is_empty());
}

/// What has the number of a wall later, or its title as a name, is not what the message is about.
#[test]
fn another_part_with_the_same_number_or_name_is_not_shown() {
    let mut stage = Stage::new(Host::default());
    for line in [
        "wand 0;0 5000;0",
        "wand 0;3000 5000;3000",
        "wand 0;6000 5000;6000",
    ] {
        stage.write_at_once(&format!("{line}\n"));
    }
    stage.write_at_once("wanddaten 1 name=\"Wand 2\"\n");
    assert!(stage.host().refusals.is_empty());
    let say = |stage: &mut Stage, text: &str| {
        stage.window().remark(Message::new(text, text));
        stage.run();
    };
    say(&mut stage, "Über Wand 2 bleibt alles.");
    assert!(!stage.shows("Zeigen"));
    say(&mut stage, "Über Wand 3 bleibt alles.");
    assert!(stage.shows("Zeigen"));
    stage.write_at_once("wandweg 3\n");
    stage.write_at_once("wand 9000;0 9000;5000\n");
    assert!(!stage.shows("Zeigen"));
    say(&mut stage, "Das ist die neue Wand 3.");
    assert!(stage.shows("Zeigen"), "the number is in use again");
}

#[test]
fn parts_that_a_message_names_are_shown_as_long_as_they_are_there() {
    let mut stage = Stage::new(Host::truss());
    // A joint that goes with its beam would be a newer message, about others.
    let joints = stage.host().session.joints();
    for joint in joints {
        stage.write_at_once(&format!("lösen {}\n", joint.id));
    }
    let elements = stage.host().session.elements();
    let [first, second] = [elements[0].id, elements[1].id];
    let text = format!("#{first} Riegel stößt an #{second}, #999 fehlt.");
    let before = stage.host().document();
    stage
        .window()
        .remark(Message::new(text.clone(), text.clone()));
    stage.run();
    stage.click("Zeigen");
    let mut both = vec![first, second];
    both.sort_unstable();
    let shown = json!({"mode": "replace", "elements": both});
    assert_eq!(stage.last(), ("edit.select", shown));
    let place = stage.harness.state().look_at.clone().unwrap();
    assert_eq!(place.elements, both);
    let after = stage.host().document();
    assert_eq!((after.state, after.undo), (before.state, before.undo));

    // What is left can be shown, and then nothing is left.
    stage.write_at_once(&format!("löschen #{first}\n"));
    press_alt_enter(&mut stage);
    let shown = json!({"mode": "replace", "elements": [second]});
    assert_eq!(stage.last(), ("edit.select", shown));
    stage.write_at_once(&format!("löschen #{second}\n"));
    assert!(!stage.shows("Zeigen"));
    assert!(stage.shows("Was hier genannt ist, steht nicht mehr in der Zeichnung."));
}
