//! The keys of the carpenter's set and of one's own, pressed as on a German keyboard. The rules stand in
//! `docs/specs/keys.md`.

mod host;
mod stage;

use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use frato_command::{CommandGroup, CommandSpec, Fallback, ParamKind, ParamSpec, Text};
use frato_ui::{KeySet, Pick, Settings};
use host::Host;
use serde_json::json;
use stage::{Stage, struck};

#[test]
fn attribute_rounds_own_tab_and_escape_only_while_focused() {
    let mut stage = stage(&[2], &[]);
    let before = stage.viewport();
    stage.strike("Ctrl+Space").write("nach attribut\n");
    assert!(stage.viewport().left() > before.left());
    // An empty Tab must not add all eight truss members. Escape backs out of values first.
    stage.strike("Tab ArrowRight ArrowDown Space Escape");
    assert!(stage.shows("Runde 1"));
    assert!(stage.window().marks().preview.is_some());
    stage.strike("Escape");
    assert!(stage.window().marks().preview.is_none());
    assert_eq!(stage.host().selection(), [2]);
    assert_eq!(stage.viewport(), before);
    stage
        .write("nachattribut\n")
        .strike("ArrowRight ArrowDown Space Tab Tab Shift+Tab");
    assert!(stage.shows("Runde 1"));
    stage.strike("Tab").write_at_once("nachattribut\n");
    assert!(stage.shows("Runde 2"));
    assert_eq!(stage.host().selection(), [2]);
    stage.strike("Enter");
    let (id, params) = stage.last();
    assert_eq!(id, "edit.select");
    assert_eq!(params["rounds"]["items"].as_array().unwrap().len(), 1);
}

#[test]
fn typing_beside_a_preview_starts_the_command_instead_of_applying() {
    for palette in [false, true] {
        let mut stage = stage(&[2], &[]);
        stage
            .write("nachattribut\n")
            .strike("ArrowRight ArrowDown Space");
        if palette {
            stage.strike("Ctrl+Space").write("balken\n");
        } else {
            stage.strike("B A L K E N Space");
            assert_eq!(stage.line(), "balken ");
            stage.press(Key::Enter);
        }
        assert_eq!(running(&mut stage), "beam.create", "palette: {palette}");
        assert!(stage.window().marks().preview.is_some());
        assert_eq!(stage.host().selection(), [2]);
    }
}

const fn of_the_caller(id: &'static str, en: &'static str, de: &'static str) -> CommandSpec {
    CommandSpec {
        id,
        word: Text::new(en, de),
        label: Text::new(en, de),
        help: Text::new(en, de),
        group: CommandGroup::Edit,
        shortcut: None,
        params: &[],
    }
}

/// With the commands of the caller that the keys are about, and with these elements selected.
fn stage(selection: &[u64], own: &[(&str, Option<&str>)]) -> Stage {
    let mut settings = Settings::default();
    let own = own
        .iter()
        .map(|(keys, job)| (*keys, job.map(str::to_owned)));
    settings.keys.own = own.map(|(keys, job)| (keys.to_owned(), job)).collect();
    let mut stage = Stage::with(Host::truss(), settings, [1280.0, 800.0], 1.0);
    for spec in [
        of_the_caller("view.measure", "measure", "messen"),
        of_the_caller("view.display", "showas", "anzeigeart"),
        of_the_caller("view.top", "top", "oben"),
        of_the_caller("view.fit", "whole", "alles"),
    ] {
        stage.window().add_command(spec);
    }
    stage.host().select(selection);
    stage.window().model_changed();
    stage.run();
    stage
}

fn running(stage: &mut Stage) -> &'static str {
    stage.window().running().map_or("", |run| run.command)
}

/// Selected elements, the keys, the command that asks then, what stands in the line, and the last
/// command that ran.
type Case<'a> = (&'a [u64], &'a str, &'a str, &'a str, &'a str);

#[test]
fn keys_start_their_command_and_letters_become_words() {
    let cases: [Case<'_>; 41] = [
        // One key, and one after the other.
        (&[1], "5", "modify.move", "", ""),
        (&[1], "Num5", "modify.move", "", ""),
        (&[], "L L", "beam.create", "", ""),
        (&[], "L Down Enter", "beam.round", "", ""),
        (&[], "L Down Up Up Enter", "beam.create", "", ""),
        (&[], "I Backspace L P", "panel.create", "", ""),
        (&[], "I Escape L P", "panel.create", "", ""),
        // A sign has no key on the number pad, and is another key on each keyboard.
        (&[1], "Num*", "", "", "edit.show"),
        (&[1], "*", "", "", "edit.show"),
        (&[1], "/", "", "", "edit.show"),
        // Digits and letters are the value as soon as a command asks.
        (&[1], "5 5 0 0", "modify.move", "500", ""),
        (&[], "L L X", "beam.create", "x", ""),
        // Free letters, and those that nothing in the list begins with, go on to a word.
        (&[], "B A L", "", "bal", ""),
        (&[], "L Ä N", "", "län", ""),
        (&[], "V E R T", "", "vert", ""),
        (&[1, 2], "V E R T", "", "vert", ""),
        (&[], "K O N", "", "kon", ""),
        // `a` and `e` could still be `alle` and `element`, and then they are not.
        (&[], "D A C H", "", "dach", ""),
        (&[], "D E C", "", "dec", ""),
        (&[], "A L L", "", "all", ""),
        (&[], "L - T R", "", "l-tr", ""),
        // What is chosen is tipped, and the letter alone turns it by 90° more.
        (&[1], "Shift+O O", "modify.roll", "", ""),
        // AltGr writes signs.
        (&[], "L L @ 5", "beam.create", "@5", ""),
        (&[], "L @", "", "l@", ""),
        // The command that a key began is gone without a trace.
        (&[], "V E", "joint.half_lap", "", ""),
        (&[], "D", "modify.merge", "", ""),
        // A command that would run at once waits for Enter, and any other key goes past it.
        (&[1, 2], "V E L L", "beam.create", "", ""),
        (&[1], "D 5", "modify.move", "", ""),
        // Digits that say nothing do nothing, so that a key by mistake leaves no trace.
        (&[], "3 2", "", "", ""),
        (&[], "3 L L", "beam.create", "", ""),
        (&[], "0 5 L", "aid.line", "", ""),
        // After the space bar there are only words.
        (&[1], "Space 5 L", "", "5l", ""),
        (&[1], "Space Escape 5", "modify.move", "", ""),
        (&[1], "Space L L", "", "ll", ""),
        // A key that is held down acts once.
        (&[1], "~5", "modify.move", "", ""),
        (&[], "~L", "", "", ""),
        // Esc closes, then goes back, and at last nothing is selected.
        (&[1], "5 Escape", "", "", ""),
        (&[1], "5 Escape Escape", "", "", "edit.select"),
        (&[1], "L Escape", "", "", ""),
        (&[1], "B Escape", "", "", ""),
        (&[], "Escape", "", "", ""),
    ];
    for (selection, keys, asks, line, ran) in cases {
        for at_once in [false, true] {
            let mut stage = stage(selection, &[]);
            if at_once {
                // As after a slow command, with all keys in one frame.
                let events = keys.split(' ').flat_map(struck);
                stage.harness.input_mut().events.extend(events);
                stage.run();
            } else {
                stage.strike(keys);
            }
            let got = (running(&mut stage), stage.line(), stage.last().0.to_owned());
            assert_eq!(
                got,
                (asks, line.to_owned(), ran.to_owned()),
                "{keys} {selection:?} {at_once}"
            );
        }
    }
}

/// Holding Ctrl+Z goes on step by step, as everywhere on Windows; what is switched over is not switched back.
#[test]
fn a_key_held_down_repeats_only_steps() {
    let mut stage = stage(&[1], &[]);
    // One press and two repetitions.
    stage.strike("Ctrl+~Z");
    let of = |stage: &Stage, id| stage.commands().iter().filter(|ran| **ran == id).count();
    assert_eq!(of(&stage, "edit.undo"), 3);
    stage.strike("Alt+~W");
    assert_eq!(stage.harness.state().invoked, ["view.display"]);
}

#[test]
fn keys_say_values_of_their_command() {
    for (selection, keys, expected) in [
        (
            &[1][..],
            "Ctrl+A Enter",
            ("edit.select", json!({"mode": "all"})),
        ),
        (&[], "Ctrl+A", ("edit.select", json!({"mode": "all"}))),
        (
            &[1],
            "Ctrl+A M",
            ("edit.select_like", json!({"by": ["material"]})),
        ),
        (&[1], "Escape", ("edit.select", json!({"mode": "none"}))),
        (&[1], "9", ("edit.select", json!({"mode": "last"}))),
        (
            &[],
            "Shift+Escape",
            ("edit.select", json!({"mode": "last"})),
        ),
        (&[1], "Num*", ("edit.show", json!({"mode": "hide"}))),
        // Turning, moving, copying and stretching take the direction and the value, without a point.
        (
            &[1],
            "4 Z Enter Enter 0 Enter",
            ("modify.rotate", json!({"about": "z", "angle": 0.0})),
        ),
        (
            &[1],
            "5 X Enter 3 5 0 Enter",
            (
                "modify.move",
                json!({"way": "distance", "along": "x", "distance": 350.0}),
            ),
        ),
        (
            &[1],
            "6 X Enter 6 2 5 Enter 4 Enter",
            (
                "modify.copy",
                json!({"way": "distance", "along": "x", "distance": 625.0, "count": 4}),
            ),
        ),
        (
            &[1],
            "7 5 0 0 Enter Enter",
            ("modify.stretch", json!({"way": "length", "change": 500.0})),
        ),
    ] {
        let mut stage = stage(selection, &[]);
        stage.strike(keys);
        assert_eq!(stage.last(), expected, "{keys}");
    }
    // The kind of the joint comes from the key; the other key asks for its measures as well.
    let mut stage = stage(&[], &[]);
    stage.strike("V Alt+S");
    assert_eq!(running(&mut stage), "joint.step");
    for element in [1, 2] {
        assert!(stage.pick(Pick::Element(element)));
    }
    let run = stage.window().running().unwrap();
    assert_eq!(run.params["kind"], json!("toe"));
    assert!(run.asked.is_some(), "the measures are still open");
    // A new beam like the one that is selected takes its section.
    let mut stage = self::stage(&[1], &[]);
    stage.strike("8");
    let run = stage.window().running().unwrap();
    assert_eq!(
        (run.command, &run.params["like"]),
        ("beam.create", &json!(1))
    );
}

#[test]
fn keys_with_alt_and_switches_leave_nothing_behind() {
    let invoked = |stage: &Stage| stage.harness.state().invoked.clone();
    let mut stage = stage(&[], &[("Alt+A", Some("view.display"))]);
    stage.strike("Alt+W");
    assert_eq!(
        (invoked(&stage), stage.line()),
        (vec!["view.display"], String::new())
    );
    // Also while something is typed, and Alt+A does not select the text.
    stage.write("bal").strike("Alt+A");
    assert_eq!((invoked(&stage).len(), stage.line()), (2, "bal".to_owned()));
    stage.press(Key::Escape);
    // Measuring begins at once, and ends again when the letter was the beginning of `oben`.
    stage.strike("O");
    assert_eq!(invoked(&stage)[2..], ["view.measure"]);
    stage.strike("B E");
    assert_eq!(invoked(&stage)[2..], ["view.measure", "view.measure"]);
    assert_eq!(stage.line(), "obe");
    // Another key goes on measuring.
    stage.press(Key::Escape).strike("O 3 B");
    assert_eq!((invoked(&stage).len(), stage.line()), (5, "b".to_owned()));
    // What a script or an agent writes is never a key.
    stage.press(Key::Escape).write("l").write("l");
    assert_eq!(stage.line(), "ll");
}

#[test]
fn own_keys_go_before_the_set_and_the_other_set_leaves_every_letter_to_the_line() {
    let own = [
        ("F9", Some("wall.create")),
        ("L S", None),
        ("5", Some("modify.copy")),
        ("X X", Some("model.check")),
        // From a newer version: kept, and without effect.
        ("L L", Some("beam.from_the_future")),
    ];
    for (keys, asks, line) in [
        ("F9", "wall.create", ""),
        ("5", "modify.copy", ""),
        ("L S", "", "ls"),
        ("L L", "beam.create", ""),
    ] {
        let mut stage = stage(&[1], &own);
        stage.strike(keys);
        assert_eq!(
            (running(&mut stage), stage.line()),
            (asks, line.to_owned()),
            "{keys}"
        );
    }
    // The first key of others opens their list also if these need no selection, and Enter does its own job.
    let family = [("F9", Some("view.display")), ("F9 F10", Some("view.fit"))];
    for (keys, ran) in [("F9 F10", "view.fit"), ("F9 Enter", "view.display")] {
        let mut stage = stage(&[], &family);
        stage.strike(keys);
        assert_eq!(stage.harness.state().invoked, [ran], "{keys}");
    }
    let mut stage = stage(&[1], &own);
    stage.strike("X X");
    assert_eq!(stage.last().0, "model.check");

    let mut settings = Settings::default();
    settings.keys.set = KeySet::Line;
    let mut stage = Stage::with(Host::truss(), settings, [1280.0, 800.0], 1.0);
    stage.strike("5 L Space *");
    assert_eq!(stage.line(), "5l *");
    // Esc leaves the line first, and the next one what is selected.
    stage.host().select(&[1]);
    stage.press(Key::Escape);
    assert_eq!((stage.line(), stage.last().0), ("".to_owned(), ""));
    stage.press(Key::Escape);
    let nothing = ("edit.select", json!({"mode": "none"}));
    assert_eq!(stage.last(), nothing);
    stage.press_with(Modifiers::COMMAND, Key::K);
    assert!(stage.shows("Was soll passieren?"));
}

/// Whatever somebody gives to `b` or `u`: the word that begins with it stands in the line, and nothing else
/// has happened.
#[test]
fn a_word_arrives_whole_whatever_its_letters_do() {
    const NAME: ParamSpec = ParamSpec {
        name: "name",
        label: Text::new("Name", "Name"),
        kind: ParamKind::Text,
        fallback: Fallback::Required,
    };
    const ASKS_FOR_A_NAME: CommandSpec = CommandSpec {
        params: &[NAME],
        ..of_the_caller("view.name", "christen", "taufen")
    };
    for (key, job, typed, line) in [
        ("B", "edit.select mode=none", "B A L", "bal"),
        ("B", "edit.delete", "B A L", "bal"),
        ("B", "edit.delete bogus=1", "B A L", "bal"),
        ("B", "view.name", "B A L", "bal"),
        ("B", "modify.length", "B A L", "bal"),
        ("U", "beam.create", "U - T R", "u-tr"),
        // What needs AltGr on a German keyboard is no key.
        ("@", "view.fit", "@ 5", "@5"),
    ] {
        let mut stage = stage(&[1], &[(key, Some(job))]);
        stage.window().add_command(ASKS_FOR_A_NAME);
        stage.strike(typed);
        let ran = stage.last().0.to_owned();
        assert_eq!(
            (running(&mut stage), stage.line(), ran),
            ("", line.to_owned(), String::new()),
            "{key} {job}"
        );
        assert_eq!(stage.host().selection(), [1], "{key} {job}");
        assert!(stage.harness.state().invoked.is_empty(), "{key} {job}");
    }
}

/// With parts selected the bare command would delete them.
#[test]
fn a_key_whose_values_make_no_sense_says_so_and_does_nothing() {
    let own = [
        ("F9", Some("edit.delete bogus=1")),
        // These need a selection, and that is no mistake.
        ("F10", Some("joint.notch guests=selection")),
        ("F11", Some("modify.length ende 500")),
    ];
    let mut stage = stage(&[1, 2], &own);
    stage.strike("F9");
    assert_eq!(running(&mut stage), "");
    assert_eq!(stage.last().0, "");
    assert!(stage.told("Das kennt der Befehl nicht").starts_with("F9: "));
    // Whoever takes keys from a file hears it at once.
    let keys = stage.window().settings().keys.clone();
    stage.host().select(&[]);
    stage.window().model_changed();
    stage.run();
    stage.window().set_keys(keys);
    stage.run();
    let told = stage.told("Diese Tasten tun nichts");
    assert!(told.ends_with(": F9"), "{told}");
}

#[test]
fn the_window_names_the_keys_that_are_valid_now() {
    let own = [
        ("Ctrl+Z", None),
        ("F9", Some("edit.undo")),
        ("V X", Some("joint.birdsmouth")),
    ];
    let mut stage = stage(&[], &own);
    stage.strike("V");
    stage.harness.get_by_label_contains("B, X Kerve").click();
    stage.run();
    assert_eq!(running(&mut stage), "joint.birdsmouth");
}

/// The settings change what a key does at once, and say who loses it.
#[test]
fn a_key_is_given_in_the_settings_and_given_back() {
    const FOR_A_LINE: &str = "Eine Taste für einen Befehl mit seinen Werten";
    let mut stage = stage(&[], &[]);
    stage.strike("?");
    stage.click("Befehl oder Taste suchen").write("rundholz");
    let own = |stage: &mut Stage| stage.window().settings().keys.own.clone();
    let has = |keys: &str, job: Option<&str>| (keys.to_owned(), job.map(str::to_owned));

    // F2 is free, and Esc leaves everything as it is.
    stage
        .click("Rundholz: Weitere Taste dafür")
        .strike("F2 Escape");
    assert!(own(&mut stage).is_empty());
    stage
        .click("Rundholz: Weitere Taste dafür")
        .strike("F2 Enter");
    assert_eq!(own(&mut stage), [has("F2", Some("beam.round"))].into());
    // Another key instead of that one. Its present job is named.
    stage.click("Rundholz: F2").strike("5");
    assert!(stage.shows("Bisher: Schieben"));
    stage.strike("Enter");
    assert_eq!(own(&mut stage), [has("5", Some("beam.round"))].into());
    // What belongs to texts and to Windows stays there.
    stage.click("Rundholz: 5").strike("Ctrl+C");
    assert!(stage.shows("Diese Taste brauchen Windows"));
    stage.strike("Escape");
    stage.click("Rundholz: zurücksetzen");
    assert!(own(&mut stage).is_empty());
    // A key of the set can go, and one can stand for a whole line.
    stage.click("Rundholz: L R").click("Ohne diese Taste");
    assert_eq!(own(&mut stage), [has("L R", None)].into());
    stage
        .click("Diese Seite zurücksetzen …")
        .click("Zurücksetzen");
    stage.field(FOR_A_LINE).click();
    stage.run();
    stage.write("wand xyzzy=5").click("Taste geben");
    assert!(own(&mut stage).is_empty(), "there is no such value");
    stage.field(FOR_A_LINE).click();
    stage.run();
    stage.press_with(Modifiers::COMMAND, Key::A);
    stage.write("balken  name=\"A  B\"").click("Taste geben");
    assert!(stage.shows("Neue Taste für Balken"));
    stage.strike("X W Enter");
    assert_eq!(
        own(&mut stage),
        [has("X W", Some("beam.create name=\"A  B\""))].into()
    );
    stage.press(Key::Escape).strike("X W");
    let run = stage.window().running().unwrap();
    assert_eq!(
        (run.command, &run.params["name"]),
        ("beam.create", &json!("A  B"))
    );
}

#[test]
fn a_key_taken_from_a_value_comes_back_and_no_more_keys_are_taken_than_are_kept() {
    let mut stage = stage(&[], &[("V S", None)]);
    stage.strike("?");
    stage
        .click("Befehl oder Taste suchen")
        .write("stirnversatz");
    stage.click("Versatz, Stirnversatz: zurücksetzen");
    assert!(stage.window().settings().keys.own.is_empty());

    let letters = || 'A'..='Z';
    let keys = letters().flat_map(|a| letters().map(move |b| format!("F12 {a} {b}")));
    let keys: Vec<String> = keys.take(500).collect();
    let own: Vec<_> = keys
        .iter()
        .map(|keys| (keys.as_str(), Some("view.fit")))
        .collect();
    let mut stage = self::stage(&[], &own);
    let before = stage.window().settings().keys.clone();
    assert_eq!(before.own.len(), 500);
    stage.strike("?");
    stage.click("Befehl oder Taste suchen").write("rundholz");
    stage
        .click("Rundholz: Weitere Taste dafür")
        .strike("F2 Enter");
    assert!(stage.shows("Es sind zu viele eigene Tasten"));
    assert_eq!(stage.window().settings().keys, before);
}
