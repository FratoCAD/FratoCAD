//! Work with the command bar as a person does it: typing, going back, clicking in the model.

#[path = "keyboard/active_point.rs"]
mod active_point;
mod host;
mod stage;
#[path = "keyboard/timber.rs"]
mod timber;

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

use egui::{Event, Key, Modifiers, accesskit::Role};
use egui_kittest::kittest::{NodeT, Queryable};
use frato_command::{
    Choice, CommandGroup, CommandHost, CommandSpec, Fallback, Language, Message, ParamKind,
    ParamSpec, Text,
};
use frato_geom::DVec3;
use frato_session::{SPECS, UsualFasteners, UsualFloors, UsualMaterials, UsualPanels, UsualTenons};
use frato_ui::{
    Activity, Axis, Content, Hold, KeySet, Pick, Progress, Settings, Step, Wanted, theme::Shade,
};
use host::Host;
use serde_json::json;
use stage::Stage;

/// `\n` is Enter, `\r` is Ctrl+Enter, `\t` is Tab.
#[test]
fn every_way_of_typing_builds_the_same_command() {
    for script in [
        "balken\n0;0;0\n@5m;0;0\n\t200+40\n\n",
        "balken\n0;0\n5000;0\n80x240\n\t\t\n",
        "balken\n0;0;0\n5000;0;0\n80x240\r",
        "balken 0;0;0 5000;0;0 80 240\n",
        "bal\t\n0;0;0\n5000;0;0\n\t240\r",
        "beam height=240\n0;0;0\n5000;0;0\r",
    ] {
        // At once is how the keys arrive after a slow command.
        for at_once in [false, true] {
            let mut stage = Stage::new(Host::truss());
            if at_once {
                stage.write_at_once(script);
            } else {
                stage.write(script);
            }
            let (id, params) = stage.last();
            assert_eq!(id, "beam.create", "{script:?} {at_once}");
            for (name, expected) in [
                ("start", json!([0.0, 0.0, 0.0])),
                ("end", json!([5000.0, 0.0, 0.0])),
                ("width", json!(80.0)),
                ("height", json!(240.0)),
            ] {
                assert_eq!(params[name], expected, "{script:?} {at_once} {name}");
            }
            assert!(stage.shows("Balken: 1 neu"));
            assert_eq!(
                stage.question(),
                "Befehlszeile",
                "the bar is ready for the next one"
            );
        }
    }
}

#[test]
fn a_second_timber_starts_at_a_point_not_a_length() {
    let mut stage = Stage::new(Host::default());
    stage.write("balken 500;0;0 3000;0;0\n");
    stage
        .window()
        .set_pointer(Some(DVec3::new(3000.0, 1000.0, 0.0)));
    stage.write("balken\n6000\n");
    assert_eq!(stage.window().running().unwrap().asked, Some("start"));
    assert_eq!(stage.commands().len(), 1);
    stage.press(Key::Escape).press(Key::Enter);
    stage.write("0;2500;0\r");
    let (id, params) = stage.last();
    assert_eq!(id, "beam.create");
    assert_eq!(params["start"], json!([0., 0., 0.]));
    assert_eq!(params["end"], json!([0., 2500., 0.]));
}

/// The picture before Enter goes by what is typed, and the question says where the width goes.
#[test]
fn a_timber_is_known_before_enter() {
    let mut stage = Stage::new(Host::drawn());
    stage.write("balken\n0;0;0\n");
    let hint = |stage: &Stage| {
        let bar = stage.bar();
        let node = bar.accesskit_node();
        node.placeholder().map(str::to_owned).unwrap_or_default()
    };
    assert!(
        hint(&stage).ends_with("Breite nach links; andersherum gezeichnet nach rechts"),
        "{}",
        hint(&stage)
    );
    stage.write("y2800");
    let asked = stage.window().ahead();

    // From the top down the timber lies on the other side of its line.
    for (points, side) in [("0;0;0\n0;0;2800", "+X"), ("0;0;2800\n0;0;0", "−X")] {
        let mut stage = Stage::new(Host::drawn());
        stage.write(&format!("balken\n{points}\n"));
        let said = hint(&stage);
        let expected = format!("80 · Enter zeichnet, sonst Zahl oder Klick; Breite nach {side}");
        assert!(said.starts_with(&expected), "{said}");
    }

    let mut stage = Stage::new(Host::drawn());
    stage.write("balken 0;0;0 y2800");
    for ahead in [asked, stage.window().ahead()] {
        let (id, params, _) = ahead.unwrap();
        let end = json!([0.0, 2800.0, 0.0]);
        assert_eq!((id, &params["end"]), ("beam.create", &end));
    }
    assert!(stage.commands().is_empty(), "nothing is drawn yet");
}

const FIT: CommandSpec = CommandSpec {
    id: "view.fit",
    word: Text::new("fit", "alles"),
    label: Text::new("Show everything", "Alles zeigen"),
    help: Text::new("Moves the view.", "Bewegt die Ansicht."),
    group: CommandGroup::List,
    shortcut: None,
    params: &[],
};

/// The window after somebody typed this word on a drawing with one of everything.
fn started(word: Text, language: Language) -> Stage {
    // Nothing unsaved for the commands that would ask about it: a file costs time.
    let mut specs = SPECS.iter().filter(|spec| spec.word == word);
    let is_file = specs.any(|spec| spec.id.starts_with("file."));
    let mut host = if is_file {
        Host::saved_truss()
    } else {
        Host::truss_on_a_plan()
    };
    host.session.set_catalog_folder(Some(host::folder()));
    let house = json!({"outline": [[0, 12000, 0], [4000, 12000, 0], [4000, 15000, 0],
        [0, 15000, 0]], "height": 2500});
    let beam = json!({"start": [0, 0, 0], "end": [1, 0, 0], "width": 1, "height": 1});
    for (id, params) in [
        (
            "preset.save",
            json!({"kind": "joint.tenon", "name": "Zapfen", "params": {"thickness": 30}}),
        ),
        (
            "wall.create",
            json!({"start": [0, 9000, 0], "end": [3000, 9000, 0]}),
        ),
        ("windows.create", json!({"wall": 1, "position": 900})),
        ("roof.create", house.clone()),
        ("floor.create", house),
        (
            "timberwall.create",
            json!({"points": [[0, 30000, 0], [4000, 30000, 0]]}),
        ),
        (
            "stair.create",
            json!({"start": [0, 16000, 0], "to": [4000, 16000, 0], "height": 2700}),
        ),
        ("canopy.create", json!({"start": [0, 20000, 0]})),
        (
            "railing.create",
            json!({"line": [[0, 20_000, 0], [4000, 20_000, 0]]}),
        ),
        ("load.plan", json!({})),
        ("catalog.save", json!({"name": "Binder", "elements": [1]})),
        ("clipboard.copy", json!({"elements": [1]})),
        // Something to undo and something to redo.
        ("beam.create", beam.clone()),
        ("beam.create", beam),
        ("edit.undo", json!({})),
    ] {
        host.run(id, &params);
    }
    if is_file {
        host.run("file.save", &json!({}));
    }
    let settings = Settings {
        language,
        ..Settings::default()
    };
    let mut stage = Stage::with(host, settings, [1280.0, 800.0], 1.0);
    stage.window().add_command(FIT);
    // At once, because each key costs a few pictures of the whole window.
    stage.write_at_once(&format!("{}\n", word.get(language)));
    stage
}

fn assert_started(stage: &mut Stage, spec: &CommandSpec, language: Language) {
    let asks = stage
        .window()
        .running()
        .is_some_and(|run| run.command == spec.id);
    // There is something in the clipboard, and then this word means that.
    let pastes = spec.id == "file.insert"
        && language == Language::German
        && stage
            .window()
            .running()
            .is_some_and(|run| run.command == "clipboard.paste");
    let asks_for_file = stage
        .asked()
        .is_some_and(|asked| asked.title == spec.label.get(language));
    // The project, the firm and the title block have a dialog instead of questions.
    let dialog = Text::new("Sheets and title block", "Blätter und Schriftfeld");
    let opens_dialog = stage.shows(dialog.get(language));
    // What is moved or changed on a plan is clicked there first; nobody is asked for a key.
    let first = Text::new(
        "Click first on the plan what is meant.",
        "Klick zuerst auf dem Plan an, was gemeint ist.",
    );
    let on_things = [
        "move",
        "hide",
        "set",
        "remove",
        "group",
        "copy_things",
        "order",
    ];
    let on_things = on_things.map(|what| format!("drawing.{what}"));
    let wants_click = on_things.iter().any(|id| id == spec.id) && stage.shows(first.get(language));
    // Those that take clicks on a plan say that there is none.
    let none = Text::new(
        "There is no plan in this drawing yet.",
        "In dieser Zeichnung ist noch kein Plan.",
    );
    let on_paper = [
        "dimension",
        "angle",
        "diameter",
        "level",
        "chain",
        "line",
        "shape",
        "area",
        "text",
        "note",
        "sign",
        "picture",
        "symbol_put",
    ];
    let on_paper = on_paper.map(|what| format!("drawing.{what}"));
    let wants_plan = on_paper.iter().any(|id| id == spec.id) && stage.shows(none.get(language));
    assert!(
        asks || pastes
            || asks_for_file
            || opens_dialog
            || wants_click
            || wants_plan
            || stage.last().0 == spec.id,
        "{} {language:?}",
        spec.id
    );
}

fn commands_start_by_their_words(half: usize) {
    // A command that only asks leaves the drawing as it was, and making that takes most of the time.
    let mut left: Option<Stage> = None;
    for spec in SPECS.iter().skip(half).step_by(2) {
        let is_file = spec.id.starts_with("file.");
        for language in [Language::German, Language::English] {
            let mut stage = match left.take().filter(|_| !is_file) {
                Some(mut stage) => {
                    stage.window().set_settings(Settings {
                        language,
                        ..Settings::default()
                    });
                    stage.write_at_once(&format!("{}\n", spec.word.get(language)));
                    stage
                }
                None => started(spec.word, language),
            };
            assert_started(&mut stage, spec, language);
            if stage.window().running().is_some() {
                stage.press(Key::Escape).press(Key::Escape);
                assert!(stage.window().running().is_none(), "{}", spec.id);
                left = (!is_file).then_some(stage);
            }
        }
    }
}

#[test]
fn commands_start_by_their_words_1() {
    commands_start_by_their_words(0);
}

#[test]
fn commands_start_by_their_words_2() {
    commands_start_by_their_words(1);
}

/// The window's own words, and the one of the caller.
#[test]
fn words_of_the_window_work_in_both_languages() {
    for language in [Language::German, Language::English] {
        let start = |word| started(word, language);
        assert_eq!(start(FIT.word).harness.state().invoked, ["view.fit"]);
        assert!(start(Text::new("saveas", "ablegen")).asked().is_some());
        let title = Text::new("Arrange the window", "Fenster einrichten");
        assert!(start(Text::new("arrange", "anordnung")).shows(title.get(language)));
        let settings = |word| start(word).window().settings().clone();
        assert_eq!(settings(Text::new("colours", "farben")).shade, Shade::Light);
        assert!(
            settings(Text::new("lists", "listen"))
                .layout
                .is_visible(&Content::Lists)
        );
        let without = settings(Text::new("properties", "eigenschaften"));
        assert!(!without.layout.is_visible(&Content::Inspector));
        for (word, expected) in [
            (Text::new("language", "sprache"), None),
            (
                Text::new("language english", "sprache englisch"),
                Some(Language::English),
            ),
            (
                Text::new("language deutsch", "sprache deutsch"),
                Some(Language::German),
            ),
        ] {
            let now = settings(word).language;
            assert!(
                expected.map_or(now != language, |own| now == own),
                "{word:?}"
            );
        }
    }
}

/// A line that says all that a command needs runs at once, with or without a selection. What a word
/// is for follows from the word, not only from its place.
#[test]
fn what_can_be_typed_on_one_line() {
    let host = |selection: &[u64]| {
        let mut host = Host::truss();
        let wall = json!({"start": [0, 9000, 0], "end": [5000, 9000, 0]});
        host.run("wall.create", &wall);
        let window = json!({"wall": 1, "position": 1000, "width": 1200, "height": 1000,
            "sill": 900});
        host.run("wall.opening", &window);
        let corners = [
            [0, 20000, 0],
            [6000, 20000, 0],
            [6000, 24000, 0],
            [0, 24000, 0],
        ];
        host.run("roof.create", &json!({"outline": corners, "height": 2500}));
        let on_the_wall = [
            [0, 5000, 2500],
            [5000, 5000, 2500],
            [5000, 8980, 2500],
            [0, 8980, 2500],
        ];
        host.run("floor.create", &json!({"outline": on_the_wall}));
        host.select(selection);
        host
    };
    let folder = host::folder();
    let file = |name: &str| folder.join(name).to_string_lossy().into_owned();
    let (none, one) = (&[][..], &[3][..]);
    for (selection, line, id, params) in [
        // Without elements all are meant, or what a number says.
        (
            none,
            "ständerwerk spacing=500",
            "wall.frame",
            json!({"spacing": 500.0}),
        ),
        (
            one,
            "ständerwerk 1 spacing=500",
            "wall.frame",
            json!({"wall": 1, "spacing": 500.0}),
        ),
        (
            none,
            &format!("btlx {}", file("a.btlx")),
            "file.export_btlx",
            json!({"path": file("a.btlx")}),
        ),
        // A number is the wall, and only with # the wall of a timber.
        (
            one,
            "wanddaten 1 2600",
            "wall.edit",
            json!({"wall": 1, "height": 2600.0}),
        ),
        (none, "wandweg 1", "wall.delete", json!({"wall": 1})),
        // Walls on a floor go where there is room for them.
        (none, "wandauf", "wall.above", json!({})),
        (
            none,
            "wandauf height=1000",
            "wall.above",
            json!({"height": 1000.0}),
        ),
        (none, "wandweg #9", "wall.delete", json!({"elements": [9]})),
        // What is chosen is meant, and all else is the name.
        (one, "geschoss EG", "storey.name", json!({"name": "EG"})),
        (
            none,
            "geschoss #4 \"1. OG\"",
            "storey.name",
            json!({"elements": [4], "name": "1. OG"}),
        ),
        (
            none,
            "öffnung 1 3500 kind=door",
            "wall.opening",
            json!({"wall": 1, "position": 3500.0, "kind": "door"}),
        ),
        // A single roof needs no number, and one can stand on walls or on corners.
        (
            none,
            "sparren spacing=700",
            "roof.frame",
            json!({"spacing": 700.0}),
        ),
        (
            none,
            "sparren mittelpfetten=50% kehlart=paar jedes=2 kehlbalkenhöhe=pfette rücksprung=0 bolzen=0 durchmesser=12",
            "roof.frame",
            json!({"middle_purlins":"50%","tie":"pair","every":2,"collar_height":"pfette","setback":0.0,"bolts":0,"diameter":12.0}),
        ),
        // The same with one floor.
        (
            none,
            "balkenlage spacing=500",
            "floor.frame",
            json!({"spacing": 500.0}),
        ),
        (
            one,
            "dachdaten 1 überstand=600",
            "roof.edit",
            json!({"roof": 1, "overhang": 600.0}),
        ),
        // The overhang there, not the height of a break above the eaves.
        (
            one,
            "roofdata 1 eaves=650",
            "roof.edit",
            json!({"roof": 1, "overhang": 650.0}),
        ),
        (
            one,
            "dachdaten 1 traufe=650",
            "roof.edit",
            json!({"roof": 1, "overhang": 650.0}),
        ),
        (none, "dachweg 1", "roof.delete", json!({"roof": 1})),
        (
            none,
            "dach 0;30000;0 6000;30000;0 6000;34000;0 0;34000;0 height=2600",
            "roof.create",
            json!({"height": 2600.0, "outline": [[0.0, 30000.0, 0.0], [6000.0, 30000.0, 0.0],
                [6000.0, 34000.0, 0.0], [0.0, 34000.0, 0.0]]}),
        ),
        // How to show goes before what to show.
        (one, "zeigen alle", "edit.show", json!({"mode": "all"})),
        (
            none,
            "zeigen nur #3",
            "edit.show",
            json!({"elements": [3], "mode": "isolate"}),
        ),
        (none, "wählen alle", "edit.select", json!({"mode": "all"})),
        // Other words, and what the window would ask otherwise.
        (none, "rückgängig", "edit.undo", json!({})),
        // The note on elements of older drawings names this. The truss has fewer parts, so this one is of a construction.
        (
            &[20],
            "rücksetzen rules=ja",
            "construction.reset",
            json!({"rules": true}),
        ),
        (none, "neu discard=ja", "file.new", json!({"discard": true})),
        (
            none,
            &format!("speichern unter {}", file("Mein Haus.frato")),
            "file.save",
            json!({"path": file("Mein Haus.frato")}),
        ),
        (
            none,
            "bolzen 0;-100;100 y",
            "fastener.create",
            json!({"start": [0.0, -100.0, 100.0], "direction": [0.0, 1.0, 0.0]}),
        ),
        // A box says what moves, so nobody is asked for timbers.
        (
            none,
            "strecken by=500;0;0 corner=-9000;0;0 opposite=20000;0;0 bleibt=höhe",
            "modify.stretch",
            json!({"way": "box", "by": [500.0, 0.0, 0.0], "corner": [-9000.0, 0.0, 0.0],
                "opposite": [20000.0, 0.0, 0.0], "keep": "height"}),
        ),
        // How long it is says enough about a notch.
        (
            none,
            "aussparen #4 at=1000 length=120 depth=40",
            "joint.recess",
            json!({"elements": [4], "at": 1000.0, "length": 120.0, "depth": 40.0}),
        ),
        // The values of a joint, and those a preset keeps.
        (
            none,
            "ändern 3 50 länge=90 aktiv=nein",
            "joint.edit",
            json!({"joint": 3, "params": {"thickness": 50.0, "length": 90.0}, "enabled": false}),
        ),
        (
            none,
            "vorgabe stoß \"Stoß lang\" length=600 kind=hooked",
            "preset.save",
            json!({"kind": "joint.splice", "name": "Stoß lang",
                "params": {"kind": "hooked", "length": 600.0}}),
        ),
    ] {
        let mut stage = Stage::new(host(selection));
        stage.write(line).write("\n");
        assert_eq!(stage.last(), (id, params), "{line}");
        let after = (stage.question(), stage.line());
        assert_eq!(after, ("Befehlszeile".into(), String::new()), "{line}");
    }
}

/// What is missing on a line is asked for, and a word can be for another question than the open one.
#[test]
fn a_storey_says_which_timbers_so_nobody_is_asked_for_them() {
    // The drawing has no storey, so the session refuses; what counts is that the line was
    // understood and sent, next to `zeigen nur #3`, which says its timbers by number.
    for (line, id, params) in [
        (
            "zeigen nur #3",
            "edit.show",
            json!({"elements": [3], "mode": "isolate"}),
        ),
        ("zeigen storey=EG", "edit.show", json!({"storey": "EG"})),
        ("wählen storey=OG", "edit.select", json!({"storey": "OG"})),
        (
            "wählen name=Sparren",
            "edit.select",
            json!({"name": "Sparren"}),
        ),
    ] {
        let mut stage = Stage::new(Host::truss());
        stage.write(line).write("\n");
        assert_eq!(stage.last(), (id, params), "{line}");
    }
}

#[test]
fn what_is_missing_on_a_line_is_asked_for() {
    let mut stage = Stage::new(Host::truss());
    stage.write("schieben 0;0;0 0;0;500\n");
    assert_eq!(stage.question(), "Hölzer");
    stage.write("\n");
    assert!(stage.shows("Noch offen: Hölzer. Klick die Hölzer im Modell an"));
    stage.write("#4\n");
    let moved = json!({"elements": [4], "way": "points", "from": [0.0, 0.0, 0.0],
        "to": [0.0, 0.0, 500.0]});
    assert_eq!(stage.last(), ("modify.move", moved));

    let wall = json!({"start": [0, 9000, 0], "end": [5000, 9000, 0]});
    stage.host().run("wall.create", &wall);
    stage.write("zeigen\nalle\n");
    assert_eq!(stage.last(), ("edit.show", json!({"mode": "all"})));
    // Which wall is meant can be shown by one of its timbers, or its number is typed.
    stage.write("wanddaten height=2600\n");
    assert_eq!(stage.window().wanted(), Wanted::Elements);
    assert!(stage.pick(Pick::Element(9)));
    stage.write("\r");
    let shown = json!({"elements": [9], "height": 2600.0});
    assert_eq!(stage.last(), ("wall.edit", shown));
    // `tür` says the kind of the opening as well, also if only its beginning was typed.
    stage.write("tü\t");
    assert_eq!(stage.line(), "tür ");
    stage.press(Key::Escape);
    stage.write("tü\n");
    assert_eq!(stage.question(), "Stelle an der Wand");
    stage.write("1500;9000;0\n");
    assert_eq!(stage.question(), "Breite");
    // Going back shows the kind like a typed answer.
    stage.press(Key::Escape);
    assert_eq!(stage.line(), "Tür");
    stage.write("\n1200\n\r");
    let (id, params) = stage.last();
    assert_eq!((id, &params["kind"]), ("wall.opening", &json!("door")));
    // A window needs no more than its place.
    stage.write("fenster\n3000;9000;0\n\r");
    let put = json!({"at": [3000.0, 9000.0, 0.0]});
    assert_eq!(stage.last(), ("windows.create", put));
    // And nothing at all if it is about all openings that have none.
    stage.write("fensteröffnung 1 300 600\nfenster alle\n");
    assert_eq!(stage.last(), ("windows.create", json!({"all": true})));
    stage.write("wandweg\n1\n");
    assert_eq!(stage.last(), ("wall.delete", json!({"wall": 1})));

    // A roof and a floor stand on all walls, and without a wall on corners. The word alone asks, also
    // if it says a value.
    let ring = [[0, 0], [6000, 0], [6000, 4000], [0, 4000]];
    for (word, alone, value, id, on_walls) in [
        (
            "dach",
            "walmdach",
            "overhang",
            "roof.create",
            "Wände, auf denen es steht",
        ),
        (
            "decke",
            "decke",
            "spacing",
            "floor.create",
            "Wände, auf denen sie liegt",
        ),
    ] {
        let mut stage = Stage::new(Host::default());
        let line = format!("{word} {value}=500\n");
        stage.write(&line);
        assert_eq!(stage.question(), "Ecken des Umrisses", "{word}");
        stage.press(Key::Escape);
        for (from, to) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let ends = json!({"start": [from[0], from[1], 0], "end": [to[0], to[1], 0]});
            stage.host().run("wall.create", &ends);
        }
        stage.write(&line);
        assert_eq!(stage.last(), (id, json!({ value: 500.0 })));
        stage.write(&format!("{alone}\n"));
        assert_eq!(stage.question(), on_walls);
        stage.write("\n");
        assert_eq!(stage.question(), "Befehlszeile", "{word} takes all walls");
        assert_eq!(stage.commands().iter().filter(|own| **own == id).count(), 2);
    }
}

/// The height of a stair follows from the floor above it. If there is none, it is asked for after all.
#[test]
fn a_stair_asks_for_no_more_than_it_needs() {
    const START: &str = "Antritt (Vorderkante der ersten Stufe)";
    const HEIGHT: &str = "Geschosshöhe (Fußboden bis Fußboden)";
    let mut stage = Stage::new(Host::default());
    stage.write("offene treppe\n");
    assert_eq!(stage.question(), START);
    stage.write("0;0\n0;4000\n\n");
    assert_eq!(stage.question(), HEIGHT);
    assert!(stage.shows("Es fehlt die Geschosshöhe"));
    stage.write("2700\r");
    let (id, params) = stage.last();
    assert_eq!((id, &params["risers"]), ("stair.create", &json!(false)));

    // With one stair nobody is asked which. Who says how many steps does not say how high they are.
    stage.write("treppendaten\n");
    assert_eq!(stage.question(), START);
    stage.write("\t\t\t\t16\n");
    assert_eq!(stage.question(), "Auftritt");
    stage.write("\r");
    assert_eq!(stage.last(), ("stair.edit", json!({"steps": 16})));

    let floor = json!({"outline": [[0, 0, 0], [4000, 0, 0], [4000, 5000, 0], [0, 5000, 0]],
        "height": 2500});
    stage.host().run("floor.create", &floor);
    stage.write("treppe 1000;500 1000;4500\n");
    assert_eq!(stage.last().0, "stair.create");
    stage.write("treppendaten\n");
    assert_eq!(stage.question(), "Teile der Treppe");
    stage.press(Key::Escape);

    // A railing stands along clicked points, or around the opening of a stair without a further question.
    stage.write("balkongeländer\n");
    assert_eq!(stage.question(), "Kante des Bodens, von Punkt zu Punkt");
    stage.write("0;9000\n4000;9000\n\n\r");
    let line = json!([[0.0, 9000.0, 0.0], [4000.0, 9000.0, 0.0]]);
    assert_eq!(stage.last(), ("railing.create", json!({"line": line})));

    // What a message says is to be typed runs as it stands.
    let corners = ["from", "to"];
    for (change, word, id, says) in [
        ("", "treppenloch", "floor.opening", ["floor", "kind"]),
        (
            "treppendaten 2 width=1100\r",
            "wechsel",
            "floor.opening",
            ["floor", "opening"],
        ),
        (
            "treppendaten 2 height=2550\r",
            "treppendaten",
            "stair.edit",
            ["height", "stair"],
        ),
    ] {
        stage.write(change);
        let told = stage.told(&format!("„{word} "));
        let line = told.split(['„', '“']).find(|said| said.starts_with(word));
        stage.write(&format!("{}\n", line.expect(&told)));
        let (ran, params) = stage.last();
        let given = params.as_object().unwrap().keys();
        let given: Vec<&str> = given
            .map(String::as_str)
            .filter(|key| !corners.contains(key))
            .collect();
        assert_eq!((ran, &given[..]), (id, &says[..]), "{told}");
        assert_eq!(stage.question(), "Befehlszeile", "{told}");
    }
}

/// Two corners say how large a carport is, and one value takes the place of the other that means the same. At a house the
/// wall is asked for, and with one carport nobody is asked which.
#[test]
fn a_carport_asks_for_no_more_than_it_needs() {
    let mut stage = Stage::new(Host::default());
    stage.write("carport\n");
    assert_eq!(stage.question(), "Erste Ecke (vorn, oder an der Wand)");
    stage.write("0;0\n6000;5000\n");
    assert_eq!(stage.question(), "Steht");
    stage.write("\t");
    assert_eq!(stage.question(), "Lichte Höhe unter der vorderen Pfette");
    stage.write("2400\n");
    assert_eq!(stage.question(), "Dachneigung");
    stage.write("7\r");
    let given = json!({"start": [0.0, 0.0], "to": [6000.0, 5000.0], "height": 2400.0,
        "pitch": 7_f64.to_radians()});
    assert_eq!(stage.last(), ("canopy.create", given));

    stage.write("carportdaten leg=500\n");
    assert_eq!(stage.last(), ("canopy.edit", json!({"leg": 500.0})));

    let wall = json!({"start": [0, 9000, 0], "end": [6000, 9000, 0]});
    stage.host().run("wall.create", &wall);
    // What is selected does not put it at a wall.
    stage.host().select(&[1]);
    stage.write("carport\n");
    assert_eq!(stage.question(), "Erste Ecke (vorn, oder an der Wand)");
    stage.press(Key::Escape);
    stage.host().select(&[]);
    stage.write("vordach\n");
    assert_eq!(stage.question(), "Wand des Hauses");
    stage.press(Key::Escape);
    stage.write("vordach 1\n");
    assert_eq!(
        stage.last(),
        ("canopy.create", json!({"stand": "wall", "wall": 1}))
    );
}

#[test]
fn a_missing_diagonal_can_be_given_without_going_back() {
    let mut stage = Stage::new(Host::default());
    stage.write("aufmaß\n4000;3000;4000;3000\n");
    let diagonals = stage.question();
    stage.press(Key::Enter);
    assert!(stage.shows("Miss 1-3"));
    assert_eq!(stage.question(), diagonals);
    // A 3-4-5 rectangle.
    stage.write("1-3: 5000\n");
    assert_eq!(stage.last().1["diagonals"], "1-3: 5000");
}

#[test]
fn the_typed_axis_overrides_the_pointer_for_enter_and_the_button() {
    for (typed, label, way) in [
        ("x", "X", DVec3::X),
        ("-x", "−X", -DVec3::X),
        ("y", "Y", DVec3::Y),
        ("-y", "−Y", -DVec3::Y),
    ] {
        for click in [false, true] {
            let mut stage = Stage::new(Host::default());
            stage
                .window()
                .set_pointer(Some(DVec3::new(-5000., -700., 0.)));
            stage.write(&format!("wand\n\n4000\n{typed}"));
            // From the origin the signed axis alone fixes the end, even in the negative quadrant.
            let end = way * 4000.;
            assert_eq!(
                stage.window().wall_direction_line(),
                Some((DVec3::ZERO, end))
            );
            assert!(stage.shows(&format!("4000 nach {label}")));
            if click {
                stage
                    .harness
                    .get_by_role_and_label(Role::Button, label)
                    .click();
                stage.run();
            } else {
                stage.press(Key::Enter);
            }
            stage.write("\r");
            assert_eq!(
                stage.last().1["end"],
                json!(end.to_array()),
                "{typed}, click={click}"
            );
        }
    }
}

#[test]
fn a_bare_wall_length_waits_for_a_direction() {
    for (pointer, way, label, previous) in [
        (DVec3::new(5000., 700., 0.), DVec3::X, "X", "y4400"),
        (DVec3::new(-902., 5931.8, 0.), DVec3::Y, "Y", "x4400"),
        (DVec3::new(-5000., 700., 0.), -DVec3::X, "−X", "y4400"),
        (DVec3::new(-2796.8, -5308.3, 0.), -DVec3::Y, "−Y", "x4400"),
    ] {
        for word in ["wand", "innenwand", "fachwerkwand"] {
            let mut stage = Stage::new(Host::default());
            stage.window().set_pointer(Some(pointer));
            stage.write(&format!("{word}\n\n6000\n"));
            // The dominant component determines the axis; its sign determines which way 6000 goes.
            let end = way * 6000.;
            assert!(stage.shows("Zum Zeiger"));
            assert!(
                stage.shows(&format!("6000 nach {label}")),
                "{word}, {pointer}"
            );
            assert_eq!(
                stage.window().wall_direction_line(),
                Some((DVec3::ZERO, end))
            );
            assert!(stage.host().constructions().is_empty());
            if word == "fachwerkwand" {
                stage.write("\n\n\r");
                assert_eq!(
                    stage.last(),
                    (
                        "timberwall.create",
                        json!({"points": [DVec3::ZERO.to_array(), end.to_array()]})
                    )
                );
            } else {
                stage.write("\n\r");
                let (id, params) = stage.last();
                assert_eq!(id, "wall.create");
                assert_eq!(params["start"], json!(DVec3::ZERO.to_array()));
                assert_eq!(params["end"], json!(end.to_array()));
            }
        }

        let mut stage = Stage::new(Host::default());
        stage.write(&format!("fachwerkwand\n\n{previous}\n"));
        let corner = if previous == "x4400" {
            DVec3::X
        } else {
            DVec3::Y
        } * 4400.;
        stage.window().set_pointer(Some(corner + pointer));
        stage.write("2400\n");
        // The next side is 90° to the first, on the side indicated by the pointer.
        let end = corner + way * 2400.;
        assert!(stage.shows(&format!("2400 nach {label}")), "{pointer}");
        assert_eq!(stage.window().wall_direction_line(), Some((corner, end)));
        assert!(stage.host().constructions().is_empty());
        stage.write("\n\n\r");
        assert_eq!(
            stage.last(),
            (
                "timberwall.create",
                json!({"points": [DVec3::ZERO.to_array(), corner.to_array(), end.to_array()]})
            )
        );
    }
}

#[test]
fn all_wall_starts_need_a_point_instead_of_a_bare_length() {
    for (word, asked) in [
        ("wand", "start"),
        ("innenwand", "start"),
        ("fachwerkwand", "points"),
    ] {
        let mut stage = Stage::new(Host::default());
        stage.write("balken 500;0;0 3000;0;0\n");
        stage
            .window()
            .set_pointer(Some(DVec3::new(3000., 1000., 0.)));
        stage.write(&format!("{word}\n3000\n"));
        assert_eq!(stage.window().running().unwrap().asked, Some(asked));
        assert!(
            stage
                .window()
                .trouble()
                .unwrap()
                .de
                .contains("Der Anfang braucht einen Punkt")
        );
        assert_eq!(stage.line(), "3000");
        assert_eq!(stage.commands().len(), 1);
    }
}

/// A line is enough for a timber-framed wall, and its height follows from a floor if one is named. With one wall nobody is
/// asked which, and a point says where an opening is.
#[test]
fn a_timber_framed_wall_asks_for_no_more_than_it_needs() {
    let mut stage = Stage::new(Host::default());
    stage.write("fachwerk\n\nx4000\n3000\n");
    assert!(hint(&stage).contains("X oder Y"));
    stage.write("x500\n");
    assert!(
        stage
            .window()
            .trouble()
            .unwrap()
            .de
            .contains("X, Y oder eine waagerechte Richtung")
    );

    let mut stage = Stage::new(Host::default());
    stage.write("fachwerkwand\n");
    assert_eq!(
        stage.question(),
        "Linie der Außenseite, mit Ecken von 90 Grad"
    );
    stage.write("0;0\n4400;0\n\r");
    let given = json!({"points": [[0.0, 0.0, 0.0], [4400.0, 0.0, 0.0]]});
    assert_eq!(stage.last(), ("timberwall.create", given));

    stage.write("fachwerkdaten height=2700\n");
    assert_eq!(stage.last(), ("timberwall.edit", json!({"height": 2700.0})));
    stage.write("fachwerköffnung\n");
    assert_eq!(stage.question(), "Stelle an der Außenseite");
    stage.write("1500;0\r");
    assert_eq!(
        stage.last(),
        ("timberwall.opening", json!({"at": [1500.0, 0.0]}))
    );
    // With one wall nobody has to say which one the distance is on.
    stage.write("fachwerköffnung position=1200 kind=door\n");
    let door = json!({"position": 1200.0, "kind": "door"});
    assert_eq!(stage.last(), ("timberwall.opening", door));
}

/// One point is enough for a girder, and its number says where it is.
#[test]
fn a_girder_is_told_by_a_point_or_by_its_number() {
    let mut stage = Stage::new(Host::default());
    let floor = json!({"outline": [[0, 0, 0], [8000, 0, 0], [8000, 5000, 0], [0, 5000, 0]],
        "height": 2500});
    stage.host().run("floor.create", &floor);
    for (line, params) in [
        // Nobody said a height, so none goes to the session.
        ("unterzug 0;2500", json!({"from": [0.0, 2500.0]})),
        (
            "unterzug girder=1 spacing=2000",
            json!({"girder": 1, "spacing": 2000.0}),
        ),
        // Without the point it would be asked where the girder is, and 200 would be for no question.
        (
            "unterzug girder=1 flush 200 300",
            json!({"girder": 1, "place": "flush", "width": 200.0, "height": 300.0}),
        ),
        (
            "deckengleicher unterzug 1000;1200 6000;1200",
            json!({"from": [1000.0, 1200.0], "to": [6000.0, 1200.0], "place": "flush"}),
        ),
        (
            "unterzug girder=2 remove=ja",
            json!({"girder": 2, "remove": true}),
        ),
    ] {
        stage.write(line).write("\n");
        assert_eq!(stage.last(), ("floor.girder", params), "{line}");
        assert_eq!(stage.question(), "Befehlszeile", "{line}");
        assert!(stage.host().refusals.is_empty(), "{line}");
    }
    stage.write("unterzug\n");
    assert_eq!(stage.question(), "Ein Ende");
    stage.write("0;4000\n\r");
    let (id, params) = stage.last();
    let from = json!([0.0, 4000.0]);
    assert_eq!(
        (id, &params["from"], params.get("to")),
        ("floor.girder", &from, None)
    );
}

/// A carpenter saw English names in a German window: the first wall was drawn before the window was
/// switched. Nobody is asked for the language, and what is typed or an agent wants still counts.
#[test]
fn names_come_in_the_language_of_the_window_and_nobody_is_asked_for_it() {
    let settings = Settings {
        language: Language::English,
        ..Settings::default()
    };
    let mut stage = Stage::with(Host::default(), settings, [1280.0, 800.0], 1.0);
    let has = |stage: &mut Stage, name: &str| {
        let elements = stage.host().session.elements();
        elements.iter().any(|element| element.name == name)
    };
    stage.write("wall 0;0;0 5000;0;0\n");
    assert!(has(&mut stage, "Stud") && !has(&mut stage, "Ständer"));
    stage.window().set_settings(Settings::default());
    stage.write("wand 0;9000;0 5000;9000;0\n");
    assert!(has(&mut stage, "Ständer") && !has(&mut stage, "Stud"));
    stage.write("wanddaten 1 language=en\n");
    assert!(has(&mut stage, "Stud") && !has(&mut stage, "Ständer"));

    // No strip and no list of values has it.
    let mut specs = stage.host().session.specs().to_vec();
    specs.retain(|spec| spec.params.iter().any(|param| param.name == "language"));
    assert!(specs.len() > 15);
    for spec in specs {
        stage.press(egui::Key::Escape).press(egui::Key::Escape);
        stage.write_at_once(&format!("{}\n", spec.word.de));
        assert!(!stage.shows("Sprache"), "{}", spec.id);
    }
}

/// Typed as a word the selection comes in the order of the clicks, as it does when the question is left empty.
#[test]
fn the_word_for_the_selection_keeps_the_order_of_the_clicks() {
    let mut host = Host::with_count(3);
    for (id, mode) in [(3, "replace"), (1, "add"), (2, "add")] {
        host.run("edit.select", &json!({"elements": [id], "mode": mode}));
    }
    let mut stage = Stage::new(host);
    stage.write("position auswahl\r");
    let (command, params) = stage.last();
    assert_eq!(
        (command, &params["elements"]),
        ("list.assign", &json!([3, 1, 2]))
    );
}

/// Whoever names one thing for the energy advice is asked for no other, whatever is selected.
#[test]
fn one_named_thing_is_enough_for_the_values_of_energy_advice() {
    for selected in [&[][..], &[1]] {
        for (line, expected) in [
            ("raum=1 beheizt=ja", json!({"room": 1, "heated": "yes"})),
            ("decke=1 masse=300", json!({"floor": 1, "mass": "300"})),
            (
                "decke=2 nachbar=erdreich",
                json!({"floor": 2, "neighbour": "ground"}),
            ),
            (
                "decke=2 nachbar=nichts",
                json!({"floor": 2, "neighbour": "none"}),
            ),
            (
                "dach=1 öffnung=2 u_wert=1,4",
                json!({"roof": 1, "opening": 2, "u_value": "1,4"}),
            ),
        ] {
            let mut host = Host::with_count(3);
            host.select(selected);
            let mut stage = Stage::new(host);
            stage.write(&format!("hüllwerte {line}\n"));
            assert_eq!(stage.commands(), ["envelope.set"], "{line} {selected:?}");
            assert_eq!(stage.last().1, expected, "{line} {selected:?}");
        }
    }
}

/// Nobody has to go through four values that may stay as they are.
#[test]
fn enter_is_enough_where_nothing_is_missing_and_tab_goes_to_the_next_value() {
    let mut stage = Stage::new(Host::truss());
    stage.write("nummern\n");
    assert!(stage.commands().is_empty() && stage.window().running().is_some());
    stage.write("\n");
    assert_eq!(stage.commands(), ["list.number"]);

    // Tab goes round without ever running the command.
    stage.write("balken\n0;0\n\n");
    assert!(stage.shows("Noch offen: Ende."));
    stage.write("5000;0\n");
    let mut seen = vec![stage.question()];
    while stage.write("\t").question() != seen[0] && seen.len() < 20 {
        seen.push(stage.question());
    }
    assert_eq!(seen[..2], ["Breite", "Höhe"]);
    assert!((3..20).contains(&seen.len()), "{seen:?}");
    assert_eq!(stage.question(), "Breite");
    assert_eq!(stage.commands().len(), 1);
    stage.write("100\n");
    assert_eq!(stage.question(), "Höhe");
    stage.write("\n");
    let (id, params) = stage.last();
    assert_eq!((id, &params["width"]), ("beam.create", &json!(100.0)));
}

#[test]
fn escape_goes_back_one_step_at_a_time() {
    let mut stage = Stage::new(Host::truss());
    stage.write("balken\n0;0;0\n5000;0;0\n12");
    let mut seen = Vec::new();
    for _ in 0..4 {
        stage.press(Key::Escape);
        seen.push((stage.question(), stage.line()));
    }
    let step = |question: &str, line: &str| (question.to_owned(), line.to_owned());
    let expected = [
        step("Breite", ""),
        step("Ende oder Länge", "5000;0;0"),
        step("Anfang", "0;0;0"),
        step("Befehlszeile", ""),
    ];
    assert_eq!(seen, expected);
    assert!(stage.commands().is_empty() && stage.window().running().is_none());

    for with_mouse in [false, true] {
        stage.write("balken\n0;0;0\n5000;0;0\n80\n");
        assert_eq!(stage.question(), "Höhe");
        if with_mouse {
            stage.click("Sofort abbrechen (Umschalt+Esc)");
        } else {
            stage.press_with(Modifiers::SHIFT, Key::Escape);
        }
        assert!(stage.commands().is_empty() && stage.window().running().is_none());
    }
}

#[test]
fn words_are_completed_and_choices_picked_with_the_arrows() {
    let mut stage = Stage::new(Host::truss());
    stage.host().select(&[1]);
    stage.write("b");
    stage.press(Key::Tab);
    let first = stage.line();
    stage.press(Key::Tab);
    assert_ne!(stage.line(), first, "the next Tab brings the next word");
    stage.press(Key::Escape);
    stage.write("läng");
    stage.press(Key::Tab);
    assert_eq!(stage.line(), "länge ");
    stage.write("\n");
    assert_eq!(stage.question(), "Ende (das Holz nahe daran anklicken)");
    stage.press(Key::ArrowDown).press(Key::Enter);
    stage.write("500\n");
    let (id, params) = stage.last();
    assert_eq!((id, &params["end"]), ("modify.length", &json!("start")));
    // Of several choices the arrows and Enter tick one after the other.
    stage.write("gleiche\n");
    stage
        .press(Key::ArrowDown)
        .press(Key::ArrowDown)
        .press(Key::Enter);
    stage.write(", Quer");
    stage.press(Key::Tab);
    assert_eq!(stage.line(), "Material, Querschnitt");
    let kind = "Art (Balken, Rundholz, Platte)";
    stage.click(kind).click("Berührt die gewählten").click(kind);
    stage.write("\n");
    let expected = json!({"by": ["material", "section", "touching"]});
    assert_eq!(stage.last(), ("edit.select_like", expected));
    // Where a value is offered, the arrow brings it for changing.
    stage.write("rundholz\n0;0;0\n0;0;2000\n");
    stage.press(Key::ArrowUp);
    assert_eq!(stage.line(), "160");
}

#[test]
fn keeping_the_current_view_asks_only_for_its_name() {
    let mut stage = Stage::new(Host::truss());
    stage.write("ansichtmerken\n");
    assert_eq!(stage.question(), "Name");
    stage.write("Arbeit\n");
    let (id, params) = stage.last();
    assert_eq!(id, "view.save");
    assert_eq!(params["name"], "Arbeit");
    assert!(params.get("by").is_none());
    assert!(stage.window().running().is_none());

    stage.write("ansichtmerken\n");
    stage.press_with(Modifiers::COMMAND, Key::ArrowDown);
    stage.write("Merken\nname\n");
    assert_eq!(stage.question(), "Gesuchter Text");
    stage.write("Stiel\nStiele\n");
    let (id, params) = stage.last();
    assert_eq!(id, "view.save");
    assert_eq!(params["by"], "name");
    assert_eq!(params["text"], "Stiel");
    assert_eq!(params["name"], "Stiele");
}

#[test]
fn a_window_is_chosen_by_its_name() {
    let mut host = Host::truss();
    for (id, params) in [
        (
            "wall.create",
            json!({"start": [0, 9000, 0], "end": [5000, 9000, 0]}),
        ),
        ("windows.create", json!({"wall": 1, "position": 1500})),
        ("windows.create", json!({"wall": 1, "position": 3500})),
    ] {
        host.run(id, &params);
    }
    host.select(&[]);
    let windows = host.constructions().into_iter();
    let windows = windows.filter(|own| own.kind == "windows");
    let windows: Vec<Vec<u64>> = windows.map(|own| own.elements).collect();
    let mut stage = Stage::new(host);
    let sorted = |ids: &[&Vec<u64>]| {
        let mut ids: Vec<u64> = ids.iter().copied().flatten().copied().collect();
        ids.sort_unstable();
        ids
    };
    // On the line: Tab brings the first one, and what follows a comma is completed as well.
    stage.write("wählen fenst").press(Key::Tab);
    assert_eq!(stage.line(), "wählen Fenster 1");
    stage.write("\n");
    assert_eq!(stage.host().selection(), sorted(&[&windows[0]]));
    stage.write("wählen Fenster 1, fen");
    // The best one stands next to the bar, and the next one above it.
    stage.press(Key::ArrowUp).press(Key::Enter);
    assert_eq!(stage.line(), "wählen Fenster 1, Fenster 2");
    stage.write("\n");
    assert_eq!(
        stage.host().selection(),
        sorted(&[&windows[0], &windows[1]])
    );
    // In the question of a command, with nothing chosen.
    stage.host().select(&[]);
    stage.run();
    stage.write("löschen\nFenster 2");
    assert_eq!(stage.question(), "Hölzer");
    stage.write("\r");
    let (id, params) = stage.last();
    assert_eq!(
        (id, &params["elements"]),
        ("edit.delete", &json!(windows[1]))
    );
    let left = stage.host().constructions().into_iter();
    assert_eq!(left.filter(|own| own.kind == "windows").count(), 1);
}

#[test]
fn earlier_work_is_repeated_but_never_a_deletion() {
    let mut stage = Stage::new(Host::truss());
    stage.write("balken 0;0;0 5000;0;0 60 120\n");
    stage.write("rundholz\n0;0;0\n0;0;2500\r");
    stage.press(Key::ArrowUp).press(Key::ArrowUp);
    assert_eq!(stage.line(), "balken 0;0;0 5000;0;0 60 120");
    stage.press(Key::ArrowDown).press(Key::ArrowDown);
    assert_eq!(
        stage.line(),
        "",
        "past the newest one the line is empty again"
    );
    stage.press(Key::ArrowUp).press(Key::Enter);
    assert_eq!(stage.last().0, "beam.round");

    // Enter on an empty line starts the last command with the sizes used last.
    stage.write("balken 0;0;0 5000;0;0 60 120\n\n0;500;0\n@5000;0;0\r");
    let (id, params) = stage.last();
    assert_eq!(
        (id, &params["width"], &params["height"]),
        ("beam.create", &json!(60.0), &json!(120.0))
    );
    stage.host().select(&[1]);
    stage.write("löschen\n");
    let count = stage.commands().len();
    stage.write("\n");
    assert_eq!(stage.commands().len(), count);
}

#[test]
fn enter_repeats_a_partition_wall_without_repeating_its_points() {
    let mut stage = Stage::new(Host::default());
    stage
        .press_with(Modifiers::CTRL, Key::Space)
        .write("innenwand");
    stage.click("innenwand");
    assert!(stage.bar_has_focus());
    stage.write("0;0\nx6000\n\n");
    for next in ["0;4500\nx6000\n\n", "0;9000\nx6000\n\n"] {
        stage.press(Key::Enter);
        let run = stage.window().running().expect("another wall");
        assert_eq!(run.command, "wall.create");
        assert_eq!(run.params["build_up"], "inner");
        assert_eq!(run.asked, Some("start"));
        assert!(run.params["start"].is_null() && run.params["end"].is_null());
        stage.write(next);
    }
    // The usual 6 m single-layer partition makes 24 parts. These walls do not touch.
    let walls = stage.host().session.constructions();
    assert_eq!(walls.len(), 3);
    assert_eq!(
        walls.iter().map(|wall| wall.elements.len()).sum::<usize>(),
        72
    );
}

#[test]
fn palette_enter_reads_the_letter_typed_in_the_same_frame() {
    let mut stage = Stage::new(Host::default());
    stage.strike("Ctrl+Space").write("innenwan");
    stage.write_at_once("d\n");
    let run = stage.window().running().expect("wall");
    assert_eq!(
        (run.command, &run.params["build_up"]),
        ("wall.create", &json!("inner"))
    );
}

#[test]
fn repeating_a_floor_or_upper_wall_needs_a_target_in_the_same_drawing() {
    let mut host = Host::default();
    let corners = [[0, 0, 0], [8000, 0, 0], [8000, 5000, 0], [0, 5000, 0]];
    for (start, end) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        host.run("wall.create", &json!({"start": start, "end": end}));
    }
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.frato");
    let mut stage = Stage::new(host);
    for (line, id) in [
        ("decke alle\n", "floor.create"),
        ("wandauf wand=2\n", "wall.above"),
    ] {
        stage.write(line);
        assert_eq!(stage.last().0, id);
        let count = stage.host().session.elements().len();
        stage.press(Key::Enter);
        let run = stage.window().running().expect("ask for the target");
        assert_eq!((run.command, run.asked), (id, Some("elements")));
        stage.write("\n\r");
        assert_eq!(stage.host().session.elements().len(), count);
        stage.press(Key::Escape).press(Key::Escape);
        if id == "floor.create" {
            stage.write(&format!("speichern \"{}\"\n", path.display()));
        }
    }
    stage.write(&format!("öffnen \"{}\" discard=ja\n", path.display()));
    assert_eq!(stage.last().0, "file.open");
    let count = stage.host().session.elements().len();
    stage.press(Key::Enter);
    assert!(stage.window().running().is_none());
    assert_eq!(stage.host().session.elements().len(), count);
}

#[test]
fn mistakes_stay_in_the_line_until_they_are_corrected() {
    let mut stage = Stage::new(Host::truss());
    stage.write("balken\n0;\n");
    assert_eq!(
        (stage.question(), stage.line()),
        ("Anfang".into(), "0;".into())
    );
    assert!(stage.shows("Der Y-Wert fehlt"));
    stage.write("0\n\n");
    assert!(
        stage.shows("Noch offen: Ende."),
        "nothing was typed where something is needed"
    );
    // The session refuses: the question it is about opens again.
    stage.write("0;0;0\r");
    assert_eq!(
        (stage.question(), stage.line()),
        ("Ende oder Länge".into(), "0;0;0".into())
    );
    assert!(stage.shows("Anfang und Ende sind derselbe Punkt"));
    // The old answer is selected, so typing replaces it.
    stage.write("5000;0;0\r");
    assert!(stage.shows("Balken: 1 neu"));

    stage.write("balken 0;0;0 50o0;0;0\n");
    assert_eq!(stage.line(), "balken 0;0;0 50o0;0;0");
    let mut empty = Stage::new(Host::default());
    empty.write("zapfen\n");
    assert!(empty.shows("zwei Hölzer"));
}

#[test]
fn clicks_in_the_model_answer_only_the_question_they_fit() {
    let mut stage = Stage::new(Host::truss());
    let point = |x, y, z| Pick::Point(DVec3::new(x, y, z));
    assert!(!stage.pick(Pick::Element(1)), "nobody asked");
    stage.write("balken\n");
    assert!(
        !stage.pick(Pick::Element(1)),
        "a point is wanted, not an element"
    );
    assert!(!stage.pick(point(f64::NAN, 0.0, 0.0)));
    assert!(stage.pick(point(1.0, 2.0, 3.0)));
    let running = stage.window().running().unwrap();
    assert_eq!(
        running.params["start"],
        json!([1.0, 2.0, 3.0]),
        "for the preview"
    );
    stage.write("@0;0;1000\r");
    assert_eq!(
        stage.last().1["end"],
        json!([1.0, 2.0, 1003.0]),
        "relative to the click"
    );

    // Elements are collected; a second click takes one out. Two clicks make a direction.
    stage.write("spiegeln\n");
    for id in [2, 3, 4, 3] {
        assert!(stage.pick(Pick::Element(id)));
    }
    stage.write("\n0;0;0\n");
    assert_eq!(stage.window().wanted(), Wanted::Direction);
    assert!(stage.pick(point(100.0, 0.0, 0.0)));
    let anchor = stage.window().running().unwrap().anchor;
    assert_eq!(anchor, Some(DVec3::new(100.0, 0.0, 0.0)));
    assert!(stage.pick(point(100.0, 700.0, 0.0)));
    stage.write("\r");
    let (id, params) = stage.last();
    assert_eq!(id, "modify.mirror");
    assert_eq!(params["elements"], json!([2, 4]));
    assert_eq!(params["normal"], json!([0.0, 700.0, 0.0]));

    // A click on a face says where it is and which way it looks. A point alone does not.
    stage.write("bisfläche #1,#2\n");
    assert_eq!(stage.window().wanted(), Wanted::Face);
    assert!(!stage.pick(point(100.0, 0.0, 0.0)));
    let place = DVec3::new(100.0, 20.0, 3000.0);
    assert!(stage.pick(Pick::Face(place, DVec3::Z)));
    let expected =
        json!({"elements": [1, 2], "face": [0.0, 0.0, 1.0], "point": [100.0, 20.0, 3000.0]});
    assert_eq!(stage.last(), ("modify.reach", expected));
}

/// Lines from before a dormer had a kind still mean the same, and the first thing asked for is its place.
#[test]
fn a_dormer_is_told_by_its_front_and_is_a_shed_without_a_word() {
    let mut host = Host::default();
    let corners = [
        [0, 0, 3000],
        [9000, 0, 3000],
        [9000, 8000, 3000],
        [0, 8000, 3000],
    ];
    host.run(
        "roof.create",
        &json!({"outline": corners, "pitch": PI / 4.0}),
    );
    let mut stage = Stage::new(host);
    let ends = json!({"from": [2000.0, 700.0, 0.0], "to": [4400.0, 700.0, 0.0]});
    stage.write("gaube 2000;700;0 4400;700;0\n");
    assert_eq!(stage.last(), ("roof.dormer", ends.clone()));
    stage.write("gaube\n");
    for x in [2000.0, 4400.0] {
        assert!(stage.pick(Pick::Point(DVec3::new(x, 700.0, 0.0))));
    }
    assert_eq!(stage.window().running().unwrap().params, ends);
}

#[test]
fn an_outline_grows_point_by_point_until_it_is_closed() {
    let point = |x, y| Pick::Point(DVec3::new(x, y, 0.0));
    let mut stage = Stage::new(Host::truss());
    stage.write("umriss\n0;0;0\n@2m;0;0\n");
    // A double click is still one corner.
    assert!(stage.pick(point(2500.0, 900.0)) && stage.pick(point(2500.0, 900.0)));
    let running = stage.window().running().unwrap();
    assert_eq!(running.anchor, Some(DVec3::new(2500.0, 900.0, 0.0)));
    assert_eq!(running.params["points"].as_array().unwrap().len(), 3);
    assert_eq!(stage.window().wanted(), Wanted::Point);
    // Backspace belongs to the text first, then to the points.
    stage.write("7").press(Key::Backspace);
    assert_eq!(stage.window().running().unwrap().anchor, running.anchor);
    stage.press(Key::Backspace);
    stage.write("@0;1m;0 @-2m;0;0\n");
    let corners = json!([
        [0.0, 0.0, 0.0],
        [2000.0, 0.0, 0.0],
        [2000.0, 1000.0, 0.0],
        [0.0, 1000.0, 0.0],
    ]);
    // An empty Enter ends the outline, and so does its first point.
    for closes_by_click in [false, true] {
        if closes_by_click {
            assert!(stage.pick(point(0.0, 0.0)));
        } else {
            stage.write("\n");
        }
        assert_eq!(stage.question(), "Dicke");
        // Going back, it can be continued.
        stage.press(Key::Escape);
        assert_eq!(stage.window().running().unwrap().params["points"], corners);
    }
    stage.write("\r");
    let (id, params) = stage.last();
    assert_eq!((id, &params["points"]), ("panel.outline", &corners));
}

#[test]
fn a_click_says_the_direction_or_the_first_of_two_points() {
    let mut stage = Stage::new(Host::truss());
    stage.host().select(&[4]);
    stage.write("schieben\n");
    assert_eq!(stage.window().wanted(), Wanted::Point);
    assert!(stage.pick(Pick::Axis(Axis::Z)));
    stage.write("300\n");
    let expected = json!({"way": "distance", "along": "z", "distance": 300.0});
    assert_eq!(stage.last(), ("modify.move", expected));
    stage.press(Key::ArrowUp);
    assert_eq!(stage.line(), "schieben z 300");
    stage.press(Key::Escape);

    // The axis of a turn is the line through the two.
    stage.write("drehen\n");
    assert!(stage.pick(Pick::Point(DVec3::X)));
    assert!(stage.pick(Pick::Point(DVec3::new(1.0, 0.0, 5.0))));
    stage.write("180\n");
    let expected = json!({"about": "points", "from": [1.0, 0.0, 0.0], "to": [1.0, 0.0, 5.0],
        "angle": PI});
    assert_eq!(stage.last(), ("modify.rotate", expected));
}

/// One click on an edge says the direction and the place of the axis, and the next question is the angle. Which end the
/// edge begins with does not matter: upright it points up, and a sloping one along X if it goes further there.
#[test]
fn an_edge_is_the_axis_of_a_turn() {
    for (typed, ends, is_turned) in [
        ("drehen\n", [[1.0, 2.0, 0.0], [1.0, 2.0, 50.0]], false),
        ("drehen\n", [[1.0, 2.0, 50.0], [1.0, 2.0, 0.0]], true),
        ("drehen\n", [[4.0, 0.0, 0.0], [0.0, 0.0, 3.0]], true),
        ("kopieren drehen\n", [[4.0, 0.0, 3.0], [0.0; 3]], true),
    ] {
        let mut stage = Stage::new(Host::truss());
        stage.host().select(&[4]);
        stage.write(typed);
        // The drawing shows the turn about the edge before the click.
        let edge = ends.map(DVec3::from);
        let ahead = stage.window().turns_ahead(Some(edge));
        assert!(stage.pick(Pick::Edge(edge)), "{typed}");
        assert_eq!(stage.window().turns_ahead(None), ahead);
        // One step back takes the edge away as a whole.
        stage.press(Key::Escape);
        assert!(stage.window().asks_turn_axis() && stage.line().is_empty());
        let running = stage.window().running().unwrap().params;
        assert_eq!((running.get("from"), running.get("to")), (None, None));
        assert!(stage.pick(Pick::Edge(edge)), "{typed}");
        assert_eq!(stage.question(), "Winkel, oder von Punkt");
        let running = stage.window().running().unwrap().params;
        let [from, to] = if is_turned { [ends[1], ends[0]] } else { ends };
        assert_eq!(running["about"], "points");
        assert_eq!(
            [&running["from"], &running["to"]],
            [&json!(from), &json!(to)]
        );
        // An edge says nothing about the angle.
        assert!(!stage.pick(Pick::Edge(ends.map(DVec3::from))));
        if typed == "drehen\n" {
            stage.write("\n");
            let expected = json!({"about": "points", "from": from, "to": to, "angle": PI / 2.0});
            assert_eq!(stage.last(), ("modify.rotate", expected));
        }
    }
}

/// An edge is turned into another direction: its corner, a point on it, and where it shall point to.
#[test]
fn a_turn_goes_from_one_direction_to_another() {
    let points = [[0.0, 0.0, 0.0], [300.0, 400.0, 0.0], [0.0, 700.0, 0.0]];
    let to_point =
        json!({"about": "z", "centre": points[0], "facing": points[1], "towards": points[2]});
    let to_axis = json!({"about": "z", "centre": points[0], "facing": points[1], "onto": "x"});
    let mut stage = Stage::new(Host::truss());
    stage.host().select(&[4]);
    // On a line, and one after the other.
    for (typed, expected) in [
        ("drehen z 0;0;0 300;400;0 0;700;0\n", &to_point),
        ("drehen z 0;0;0 300;400;0 x\n", &to_axis),
        ("drehen z\n0;0;0\n300;400;0\n0;700;0\n", &to_point),
        ("drehen z\n0;0;0\n300;400;0\nx\n", &to_axis),
        ("drehen z 0;0;0 onto=x facing=300;400;0\n", &to_axis),
    ] {
        stage.write(typed);
        assert_eq!(stage.last(), ("modify.rotate", expected.clone()), "{typed}");
    }
    // By clicks.
    let last = Pick::Point(DVec3::from(points[2]));
    for (typed, last, expected) in [
        ("drehen z\n", last, to_point.clone()),
        ("drehen z\n", Pick::Axis(Axis::X), to_axis),
    ] {
        stage.write(typed);
        for point in &points[..2] {
            assert!(stage.pick(Pick::Point(DVec3::from(*point))));
        }
        assert_eq!(stage.window().running().unwrap().asked, Some("towards"));
        assert!(stage.pick(last));
        assert_eq!(stage.last(), ("modify.rotate", expected));
    }

    // The strip says from the start that two points do it as well, and leads there. Before the last click the drawing is
    // told where it would go with the pointer, but not while something is typed that cannot be read.
    stage.write("drehen z 0;0;0\n");
    assert_eq!(stage.question(), "Winkel, oder von Punkt");
    stage.click("oder: von … nach …");
    assert_eq!(stage.question(), "Von Punkt");
    stage.window().set_pointer(Some(DVec3::from(points[2])));
    assert!(stage.pick(Pick::Point(DVec3::from(points[1]))));
    assert_eq!(stage.question(), "Nach Punkt");
    let ahead = |stage: &mut Stage| stage.window().turns_ahead(None);
    assert_eq!(ahead(&mut stage), Some(("modify.rotate", to_point.clone())));
    stage.write("7;");
    assert_eq!(ahead(&mut stage), None);
    stage.press(Key::Escape);
    stage.window().set_pointer(None);
    assert_eq!(ahead(&mut stage), None);
    assert!(stage.pick(Pick::Point(DVec3::from(points[2]))));
    assert_eq!(stage.last(), ("modify.rotate", to_point));
}

/// What the empty command line says about the answer it waits for.
fn hint(stage: &Stage) -> String {
    let bar = stage.bar();
    let hint = bar.accesskit_node().placeholder().map(str::to_owned);
    hint.unwrap_or_default()
}

/// The post is chosen. Enter alone turns by 90°, and every `o` before it goes on by as much; after three it says 0°
/// again, which the command tells. A number, a point or a word before Enter counts whichever is asked.
#[test]
fn timbers_tip_and_turn_by_quarters() {
    use std::f64::consts::PI;
    let point = [120.0, 0.0, 500.0];
    let z = |angle: f64| json!({"about": "z", "angle": angle});
    for (keys, id, expected) in [
        ("kippen\n\n", "modify.roll", json!({})),
        ("kippen\noo\n", "modify.roll", json!({"angle": 1.5 * PI})),
        ("kippen\nO\n", "modify.roll", json!({"angle": PI})),
        ("kippen\n45\n\n", "modify.roll", json!({"angle": PI / 4.0})),
        (
            "kippen\nunten\n\n",
            "modify.roll",
            json!({"keep": "bottom"}),
        ),
        (
            "kippen\no|120;0;500\n",
            "modify.roll",
            json!({"angle": PI, "centre": point}),
        ),
        (
            "kippen #4 120;0;500\n",
            "modify.roll",
            json!({"elements": [4], "centre": point}),
        ),
        // The word says how far, unless a number does.
        (
            "wenden #4\n",
            "modify.roll",
            json!({"elements": [4], "angle": PI}),
        ),
        (
            "wenden #4 45\n",
            "modify.roll",
            json!({"elements": [4], "angle": PI / 4.0}),
        ),
        ("drehen\nz\n\n\n", "modify.rotate", z(PI / 2.0)),
        ("drehen\nz\n\noo\n", "modify.rotate", z(1.5 * PI)),
        ("drehen\nz\no\n\n", "modify.rotate", z(PI)),
        (
            "drehen\nl\n\n\n",
            "modify.rotate",
            json!({"about": "l", "axes_of": 4, "angle": PI / 2.0}),
        ),
    ] {
        let mut stage = Stage::new(Host::truss());
        stage.host().select(&[4]);
        // One key after the other, where it says so.
        for keys in keys.split('|') {
            stage.write(keys);
        }
        assert_eq!(stage.last(), (id, expected), "{keys:?}");
    }

    // The drawing is told what Enter would do, and the button does the same as the key.
    let mut stage = Stage::new(Host::truss());
    stage.host().select(&[4]);
    let ahead = |stage: &mut Stage| stage.window().turns_ahead(None);
    assert_eq!(ahead(&mut stage), None);
    stage.write("kippen\n");
    assert_eq!(ahead(&mut stage), Some(("modify.roll", json!({}))));
    stage.write("o");
    assert_eq!(
        ahead(&mut stage),
        Some(("modify.roll", json!({"angle": PI})))
    );
    stage.click("Weitere 90° (O)");
    let expected = json!({"angle": 1.5 * PI});
    assert_eq!(ahead(&mut stage), Some(("modify.roll", expected.clone())));
    let place = DVec3::from_array(point);
    assert!(stage.pick(Pick::Point(place)));
    assert_eq!(
        stage.last(),
        ("modify.roll", json!({"angle": 1.5 * PI, "centre": point}))
    );
    assert_eq!(ahead(&mut stage), None);
    // What stays is on buttons, and the line says what a point does to several timbers.
    stage.host().select(&[4, 5]);
    stage.write("kippen\n");
    assert!(hint(&stage).contains("alle zusammen"), "{}", hint(&stage));
    stage.click("Unten bleibt");
    assert!(!hint(&stage).contains("Punkt"), "{}", hint(&stage));
    stage.click("Eigene Achse").click("Oben bleibt").write("\n");
    assert_eq!(stage.last(), ("modify.roll", json!({"keep": "top"})));
    // In a field of the properties the letter is written.
    stage.host().select(&[4]);
    stage.write("kippen\n");
    stage.field("Name").click();
    stage.run();
    stage.press(Key::End).write("o");
    let name = stage.field("Name").value().unwrap_or_default();
    assert!(name.ends_with('o'), "{name}");
    assert_eq!(ahead(&mut stage), Some(("modify.roll", json!({}))));
    stage
        .press(Key::Escape)
        .press(Key::Escape)
        .press(Key::Escape);
    // Its word stood for turning about an axis before.
    stage.write("kippen #4 x 30\n");
    stage.told("drehen x 30");
    stage.press(Key::Escape);
    // A word that begins with the letter is left alone where nothing turns.
    stage.write("schieben\no");
    assert_eq!(stage.line(), "o");
}

/// The end that was clicked last goes, unless one is named or told by a point. A whole wall has no length of its own, so
/// Enter moves a side of it.
#[test]
fn stretching_goes_by_what_was_clicked_and_what_is_chosen() {
    let mut stage = Stage::new(Host::truss());
    stage.host().select(&[4]);
    stage
        .window()
        .set_active_point(Some(DVec3::new(0.0, -50.0, 1700.0)));
    for (keys, expected) in [
        (
            "strecken\n500\n\n",
            json!({"way": "length", "change": 500.0, "near": [0.0, -50.0, 1700.0]}),
        ),
        (
            "strecken 500 anfang\n",
            json!({"way": "length", "change": 500.0, "end": "start"}),
        ),
        (
            "strecken 500 near=7;0;0\n",
            json!({"way": "length", "change": 500.0, "near": [7.0, 0.0, 0.0]}),
        ),
    ] {
        stage.write(keys);
        assert_eq!(stage.last(), ("modify.stretch", expected), "{keys}");
    }
    // A point is up to where it goes, typed or clicked, and then nobody asks which end or side.
    let point = [500.0, 700.0, 3000.0];
    for (keys, expected) in [
        (
            "strecken länge 500;700;3000\n",
            json!({"way": "length", "to": point}),
        ),
        (
            "strecken\nlänge\n500;700;3000\n",
            json!({"way": "length", "to": point}),
        ),
        (
            "strecken\nbreite\n500;700;3000\n",
            json!({"way": "width", "to": point}),
        ),
        // The end can be named behind the point as well.
        (
            "strecken länge 0;0;200 anfang\n",
            json!({"way": "length", "to": [0.0, 0.0, 200.0], "end": "start"}),
        ),
        (
            "strecken l 500;700;3000 ende=ende\n",
            json!({"way": "length", "to": point, "end": "end"}),
        ),
        ("strecken\nhöhe\n", json!({"way": "height", "to": point})),
    ] {
        stage.write(keys);
        if keys.ends_with("höhe\n") {
            assert!(stage.pick(Pick::Point(DVec3::from_array(point))));
        }
        let held = expected["end"] == "start";
        assert_eq!(stage.last(), ("modify.stretch", expected), "{keys}");
        if held {
            // The post's shoulder is at 200, but its 80 mm tenon ends at 120. Dismiss the
            // refusal before typing the next command: the finished start cannot go to 200.
            let (id, why) = stage.host().refusals.last().cloned().unwrap();
            assert_eq!(id, "modify.stretch");
            assert!(why.contains("#4"), "{why}");
            stage.press(Key::Escape);
        }
    }
    // A click before the way is chosen makes a side of it, and the line says how to get up to the point.
    stage.write("strecken\n");
    assert!(stage.pick(Pick::Point(DVec3::from_array(point))));
    assert!(hint(&stage).contains("erst „Länge“"), "{}", hint(&stage));
    stage
        .press(Key::Escape)
        .press(Key::Escape)
        .press(Key::Escape);
    stage.host().select(&[4]);
    // The last click was somewhere else, so it asks, and only a click at the post is an answer.
    let below = DVec3::new(1000.0, 2.0, 3.0);
    stage.window().set_active_point(Some(below));
    stage.write("strecken 500\n");
    assert!(stage.question().starts_with("Ende"));
    assert!(stage.pick(Pick::Point(below)));
    stage.told("Das liegt an keinem der gewählten Hölzer");
    assert!(stage.pick(Pick::Point(DVec3::new(0.0, 0.0, 200.0))));
    let expected = json!({"way": "length", "change": 500.0, "near": [0.0, 0.0, 200.0]});
    assert_eq!(stage.last(), ("modify.stretch", expected));

    let mut stage = Stage::new(Host::default());
    stage.write("wand 0;0;0 5000;0;0\n");
    let wall = stage.host().session.constructions().remove(0).elements;
    stage.host().select(&wall);
    stage.write("strecken\n\n");
    assert!(stage.question().starts_with("Richtung"));
}

/// Direction, then a value or a point, then how many: that is asked everywhere. The part at the active point, the post
/// here, says what length, width and height are, and which end gets longer.
#[test]
fn the_same_is_asked_wherever_there_is_a_direction() {
    let active = [0.0, -50.0, 1700.0];
    let post = &[4][..];
    for (selection, keys, expected) in [
        (
            post,
            "kopieren\nb\n625\n\n",
            json!({"way": "distance", "along": "w", "distance": 625.0, "count": 1, "axes_of": 4}),
        ),
        (
            post,
            "kopieren\nx\n500;0;0\n3\n",
            json!({"way": "distance", "along": "x", "from": active, "to": [500.0, 0.0, 0.0],
                "count": 3}),
        ),
        (
            &[1, 4],
            "schieben\nl-20\n",
            json!({"way": "distance", "along": "l", "distance": -20.0, "axes_of": 4}),
        ),
        (
            post,
            "strecken\nseite\nh\n500\n\n",
            json!({"way": "side", "along": "h", "distance": 500.0, "keep": "pitch", "axes_of": 4}),
        ),
        (
            post,
            "spiegeln\nx\n0\n\n",
            json!({"along": "x", "distance": 0.0, "copy": true}),
        ),
        (
            post,
            "spiegeln\ny\n0;0;500\nnein\n",
            json!({"along": "y", "point": [0.0, 0.0, 500.0], "copy": false}),
        ),
        (
            post,
            "spiegeln\n\n0;0;500\nx\nj\n",
            json!({"point": [0.0, 0.0, 500.0], "normal": [1.0, 0.0, 0.0], "copy": true}),
        ),
        (
            post,
            "verteilen\nl\n1200\n4\n\n",
            json!({"along": "l", "distance": 1200.0, "parts": 4, "last": false, "axes_of": 4}),
        ),
        (
            post,
            "verteilen\n\n\n0;0;500\n4\nj\n",
            json!({"from": active, "to": [0.0, 0.0, 500.0], "parts": 4, "last": true}),
        ),
        (post, "länge\n500\n", json!({"by": 500.0, "near": active})),
        (post, "länge ende 500\n", json!({"end": "end", "by": 500.0})),
    ] {
        let mut stage = Stage::new(Host::truss());
        stage.host().select(selection);
        stage
            .window()
            .set_active_point(Some(DVec3::from_array(active)));
        stage.write(keys);
        assert_eq!(stage.last().1, expected, "{keys:?}");
    }

    let mut stage = Stage::new(Host::truss());
    stage.host().select(post);
    // What the empty line says.
    let hint = |stage: &Stage| {
        let bar = stage.bar();
        let hint = bar.accesskit_node().placeholder().map(str::to_owned);
        hint.unwrap_or_default()
    };
    stage.write("verteilen\n");
    let said = hint(&stage);
    assert!(said.contains("l, b, h von #4 Hängepfosten"), "{said}");
    stage.write("z\n500\n4\n");
    let said = hint(&stage);
    assert!(said.contains("[n] / j"), "{said}");
    stage.press(Key::Escape).press(Key::Escape);
    stage.press(Key::Escape).press(Key::Escape);
    // The original is not decided by choosing a direction. The final question says what Enter will do.
    stage.write("spiegeln\n");
    stage.write("b\n");
    assert!(!stage.shows("Originale behalten ja"));
    stage.write("100\n");
    assert_eq!(stage.window().running().unwrap().asked, Some("copy"));
    assert!(hint(&stage).contains("[j]"));
    stage
        .press(Key::Escape)
        .press(Key::Escape)
        .press(Key::Escape);
    // Nothing was clicked at the timber: it asks, and a click is the answer.
    stage.write("länge\n");
    assert_eq!(stage.question(), "Ende (das Holz nahe daran anklicken)");
    assert!(stage.pick(Pick::Point(DVec3::new(0.0, 0.0, 200.0))));
    stage.write("-50\n");
    let expected = json!({"by": -50.0, "near": [0.0, 0.0, 200.0]});
    assert_eq!(stage.last(), ("modify.length", expected));
}

#[test]
fn the_mirror_result_can_be_changed_without_taking_back_other_edits() {
    let mut stage = Stage::new(Host::default());
    stage.write("balken 0;0 1000;0\nspiegeln #1 x 500\n");
    // The original ends at X=1000. A gap of 500 puts the mirror image at X=1500…2500.
    assert_eq!(stage.host().elements().len(), 2);
    stage.click("Originale entfernen");
    assert_eq!(stage.host().elements().len(), 1);
    assert_eq!(stage.host().place(1).unwrap().low[0], 1500.0);
    stage.click("Originale behalten");
    assert_eq!(stage.host().elements().len(), 2);
    assert_eq!(stage.host().place(1).unwrap().low[0], 0.0);
    stage.write("balken 0;1000 1000;1000\n");
    assert_eq!(stage.host().elements().len(), 3);
    assert!(!stage.shows("Originale entfernen"));
}

/// A rafter that rises 4000 over 3000, and the top of a post, 1000 high, that stands 600 below its axis, but in the box
/// around it. A sill begins where the rafter does.
#[test]
fn a_click_means_the_part_it_lies_on() {
    let mut host = Host::default();
    for (start, end, height) in [
        ([0, 0, 0], [3000, 0, 4000], 200),
        ([1500, 0, 0], [1500, 0, 1000], 80),
        ([0, 0, 0], [0, 3000, 0], 200),
    ] {
        let beam = json!({"start": start, "end": end, "width": 80, "height": height});
        host.run("beam.create", &beam);
    }
    let mut stage = Stage::new(host);
    let post = DVec3::new(1500.0, 0.0, 1000.0);
    stage.host().select(&[1]);
    stage.window().set_active_point(Some(post));
    stage.write("länge 500\n");
    assert_eq!(stage.question(), "Ende (das Holz nahe daran anklicken)");
    stage.press(Key::Escape);
    for (selection, point, clicked, expected) in [
        (&[1, 2][..], post, None, 2),
        (&[1, 3], DVec3::ZERO, Some(3), 3),
        (&[1, 3], DVec3::ZERO, Some(1), 1),
        (&[1, 3], DVec3::ZERO, Some(2), 1),
    ] {
        stage.host().select(selection);
        stage.window().set_active_point(Some(point));
        stage.window().set_clicked(clicked);
        stage.write("schieben l 100\n");
        assert_eq!(
            stage.last().1["axes_of"],
            expected,
            "{selection:?} {clicked:?}"
        );
        stage.write("rückgängig\n");
    }
}

/// Nothing was clicked. What is typed at the questions means the same as on one line.
#[test]
fn a_line_and_the_questions_mean_the_same() {
    let mut stage = Stage::new(Host::truss());
    stage.host().select(&[4]);
    for (line, questions, expected) in [
        (
            "schieben b 0;0;0 0;300;0\n",
            "schieben\nb\n0;0;0\n0;300;0\n",
            json!({"way": "distance", "along": "w", "from": [0.0, 0.0, 0.0],
                "to": [0.0, 300.0, 0.0], "axes_of": 4}),
        ),
        (
            "länge near=0;0;200 500\n",
            "länge\n0;0;200\n500\n",
            json!({"near": [0.0, 0.0, 200.0], "by": 500.0}),
        ),
        (
            "ausrichten hinten teil=#1 lage=außen abstand=20\n",
            "ausrichten\nhinten\n#1\naußen\n20\n",
            json!({"side": "back", "with": 1, "place": "against", "distance": 20.0}),
        ),
    ] {
        for keys in [line, questions] {
            stage.host().select(&[4]);
            stage.write(keys);
            assert_eq!(stage.last().1, expected, "{keys:?}");
            stage.write("rückgängig\n");
        }
    }
    // While the line is being typed, the strip offers the first point only as long as nobody has said it.
    stage.write("schieben x 0;0;0 ");
    assert!(stage.shows("Von Punkt"));
    stage.write("500;0;0");
    assert!(!stage.shows("Von Punkt"));
    stage.press(Key::Escape);
    // Minus zero is the other side.
    for (keys, is_other_side) in [
        ("spiegeln x 0\n", false),
        ("spiegeln x -0\n", true),
        ("spiegeln x-0\n", true),
        ("spiegeln\nx\n-0\n\n", true),
        ("spiegeln\nx-0\n\n", true),
    ] {
        stage.host().select(&[4]);
        stage.write(keys);
        let distance = stage.last().1["distance"].as_f64().unwrap();
        assert_eq!(distance.is_sign_negative(), is_other_side, "{keys:?}");
        stage.write("rückgängig\n");
    }
}

/// A chip that offers the other way is clicked where the script says `[...]`.
#[test]
fn what_can_be_said_in_two_ways_is_never_sent_in_both() {
    let up = [0.0, 0.0, 500.0];
    let origin = [0.0, 0.0, 0.0];
    let cases = [
        // Whatever is typed says which way is meant, and `Wie` changes it: what was said for the other way
        // does not count any more.
        (
            &[4][..],
            "schieben\n0;0;0\n@0;0;500\n",
            json!({"way": "points", "from": origin, "to": up}),
        ),
        (
            &[4],
            "schieben\n\n0;0;0\n0;0;500\n",
            json!({"way": "points", "from": origin, "to": up}),
        ),
        (
            &[4],
            "schieben\n\n@0;0;500\n",
            json!({"way": "distance", "by": up}),
        ),
        (
            &[4],
            "schieben\n-20\nz\n",
            json!({"way": "distance", "along": "z", "distance": -20.0}),
        ),
        (
            &[4],
            "kopieren\nx\n625\n\n",
            json!({"way": "distance", "along": "x", "distance": 625.0, "count": 1}),
        ),
        (
            &[4],
            "kopieren\ndrehen\nz\n180\n\n",
            json!({"way": "turn", "about": "z", "angle": PI, "count": 1}),
        ),
        (
            &[4],
            "kopieren\nx\n[Wie Distanz]punkt\n0;0;0\n0;0;500\n3\n",
            json!({"way": "points", "from": origin, "to": up, "count": 3}),
        ),
        // The two points of an axis are not those of a way.
        (
            &[4],
            "kopieren\ndrehen\nzwei\n0;0;0\n0;0;500\n[Wie Drehen]punkt\n0;0;500\n0;0;0\n\n",
            json!({"way": "points", "from": up, "to": origin, "count": 1}),
        ),
        // Stretching asks for the change of the length first, and takes a direction for a side.
        (
            &[4],
            "strecken\n500\n\n",
            json!({"way": "length", "change": 500.0}),
        ),
        (
            &[4],
            "strecken\nbreite\n=140\nlinks\n",
            json!({"way": "width", "measure": 140.0, "stays": "left"}),
        ),
        (
            &[4],
            "strecken\nx\n500\n\n",
            json!({"way": "side", "along": "x", "distance": 500.0, "keep": "pitch"}),
        ),
        (
            &[],
            "strecken\nkasten\n0;0;0\n0;0;500\n@0;0;500\n\n",
            json!({"way": "box", "corner": origin, "opposite": up, "by": up, "keep": "pitch"}),
        ),
        (
            &[4],
            "drehen\nzwei\n0;0;0\n0;0;500\n180\n",
            json!({"about": "points", "from": origin, "to": up, "angle": PI}),
        ),
        (
            &[4],
            "verteilen\n0;0;0\n0;0;500\n[oder Abstand]100\r",
            json!({"from": origin, "to": up, "spacing": 100.0, "last": false}),
        ),
        // What is selected says what is joined: several where they touch, else a pair.
        (&[1, 4], "first\n", json!({})),
        (&[], "first\n1\n4\n", json!({"first": 1, "second": 4})),
        (
            &[],
            "first\n1\n[oder nach Berührung]1 4\n",
            json!({"elements": [1, 4]}),
        ),
    ];
    for (selection, script, expected) in cases {
        let mut stage = Stage::new(Host::truss());
        stage.host().select(selection);
        for part in script.split('[') {
            let (chip, typed) = part.split_once(']').unwrap_or(("", part));
            if !chip.is_empty() {
                stage.click(chip);
            }
            stage.write(typed);
        }
        assert_eq!(stage.last().1, expected, "{script:?}");
    }
}

#[test]
fn a_preset_is_made_from_an_example_and_gives_what_was_not_typed() {
    let mut stage = Stage::new(Host::truss());
    // The post has the only tenon. Of its values one is typed and the others are taken.
    stage.host().select(&[4]);
    stage.write("vorgabe\nZapfen\nStandard\n50\r");
    let values = json!({"thickness": 50.0, "width": 40.0, "length": 80.0, "play": 0.0,
        "tenon_direction": "flat", "shape": "square", "offset_y": 0.0, "offset_z": 0.0});
    let expected = json!({"kind": "joint.tenon", "name": "Standard", "params": values});
    assert_eq!(stage.last(), ("preset.save", expected));

    // Among the presets only those of the command are offered.
    let params = json!({"kind": "beam.create", "name": "Sparren", "params": {"width": 100}});
    stage.host().run("preset.save", &params);
    let take_the_preset = |stage: &mut Stage| {
        let chip = stage.harness.get_by_role_and_label(Role::Button, "Vorgabe");
        chip.click();
        stage.run();
        stage.press(Key::ArrowDown).press(Key::Enter);
    };
    stage.write("balken\n0;0;0\n1m;0;0\n\t300\n");
    take_the_preset(&mut stage);
    // Where up is, no preset says.
    stage.write("\r");
    let expected = json!({
        "start": [0.0, 0.0, 0.0], "end": [1000.0, 0.0, 0.0], "height": 300.0,
        "preset": "Sparren",
    });
    assert_eq!(stage.last(), ("beam.create", expected));

    // Among all the values of a tenon it has no room in the strip and is found by its name.
    stage.write("ändern\n3\n");
    stage.told("weitere");
    stage.press_with(Modifiers::COMMAND, Key::ArrowDown);
    stage.write("vorgabe\n");
    stage.press(Key::ArrowDown).press(Key::Enter);
    let expected = json!({"joint": 3, "params": {"preset": "Standard"}});
    assert_eq!(stage.last(), ("joint.edit", expected));
}

/// The strip has no room for all values of a roof.
#[test]
fn a_value_without_room_in_the_strip_is_found_by_its_name() {
    let mut stage = Stage::new(Host::truss());
    stage.write("dach\n0;0 8000;0 8000;6000 0;6000\n\n");
    assert_eq!(stage.question(), "Dachform");
    stage.told("weitere");
    // What a carpenter says early is in sight, also in a small window.
    for language in [Language::German, Language::English] {
        let settings = Settings {
            language,
            ..Settings::default()
        };
        let mut small = Stage::with(Host::truss(), settings, [1280.0, 720.0], 1.0);
        small.write(match language {
            Language::German => "dach\n0;0 8000;0 8000;6000 0;6000\n\n",
            Language::English => "roof\n0;0 8000;0 8000;6000 0;6000\n\n",
        });
        let label = match language {
            Language::German => "Mittelpfetten",
            Language::English => "Middle purlins",
        };
        let chip = small.harness.query_by_role_and_label(Role::Button, label);
        assert!(chip.is_some(), "{label}");
    }
    // What was begun comes back with Esc.
    stage
        .write("walm")
        .press_with(Modifiers::COMMAND, Key::ArrowDown);
    assert_eq!(
        (stage.question(), stage.line()),
        ("Name des Werts".to_owned(), String::new())
    );
    stage.press(Key::Escape);
    assert_eq!(
        (stage.question(), stage.line()),
        ("Dachform".to_owned(), "walm".to_owned())
    );
    stage.press(Key::Escape);

    stage.press_with(Modifiers::COMMAND, Key::ArrowDown);
    stage.write("xyz\n");
    assert!(stage.shows("So beginnt kein Wert dieses Befehls"));
    stage.press(Key::Escape);
    // The second one that begins like this.
    stage
        .press_with(Modifiers::COMMAND, Key::ArrowDown)
        .write("überst");
    stage.press(Key::ArrowDown).write("\n");
    assert_eq!(stage.question(), "Überstand am Giebel");
    stage.write("250\n");
    // With the mouse, and back to one that was passed over.
    let more = stage.harness.get_by_label_contains("weitere");
    more.click();
    stage.run();
    let pitch = stage
        .harness
        .get_by_role_and_label(Role::ListBoxOption, "Dachneigung");
    pitch.click();
    stage.run();
    assert_eq!(stage.question(), "Dachneigung");
    stage.write("30\r");
    // Without walls the roof is asked for its height.
    stage.write("3000\r");
    let (id, params) = stage.last();
    let given = ["verge", "shape", "overhang"].map(|name| params[name].clone());
    assert_eq!(
        (id, given),
        ("roof.create", [json!(250.0), json!("gable"), json!(500.0)])
    );
    assert!((params["pitch"].as_f64().unwrap() - 30_f64.to_radians()).abs() < 1e-9);

    // On a line the name is written for the value.
    stage
        .write("balken 0;0 5m;0")
        .press_with(Modifiers::COMMAND, Key::ArrowDown);
    stage.write("höhe\n");
    assert_eq!(stage.line(), "balken 0;0 5m;0 höhe=");
    stage.write("300\n");
    assert_eq!(stage.last().1["height"], json!(300.0));
}

#[test]
fn an_element_like_another_takes_over_only_what_was_not_typed() {
    let mut stage = Stage::new(Host::truss());
    // The width is only accepted, the height is typed.
    stage.write("balken\n0;0;0\n1m;0;0\n\t300\n");
    stage.click("Wie dieses Holz");
    assert!(stage.pick(Pick::Element(4)));
    stage.write("\r");
    let (_, params) = stage.last();
    assert_eq!(
        (&params["like"], &params["height"]),
        (&json!(4), &json!(300.0))
    );
    assert!(params.get("width").is_none() && params.get("material").is_none());
    assert!(stage.shows("Balken: 1 neu"));
}

#[test]
fn changing_a_joint_asks_for_its_values_and_sends_only_new_ones() {
    let tenon = 3;
    for (answers, expected) in [
        // Thickness, width, length, play, direction, edges with their radius and two offsets, then whether the joint is active.
        (
            "50\r",
            json!({"joint": tenon, "params": {"thickness": 50.0}}),
        ),
        (
            "\t\t\t2\n\t\t\t\t\tnein\n",
            json!({"joint": tenon, "params": {"play": 2.0}, "enabled": false}),
        ),
    ] {
        let mut stage = Stage::new(Host::truss());
        stage.write("ändern\n");
        assert!(stage.pick(Pick::Joint(tenon)));
        assert_eq!(stage.question(), "Zapfendicke");
        stage.write(answers);
        assert_eq!(stage.last(), ("joint.edit", expected.clone()));
        // The line in the history does the same once more. What a joint has already is not sent.
        stage.host().run("edit.undo", &json!({}));
        stage.press(Key::ArrowUp).write("\n");
        let count = stage.commands().len();
        assert_eq!((count, stage.last()), (2, ("joint.edit", expected)));
    }
    let mut stage = Stage::new(Host::truss());
    stage.write("ändern #3-#3 länge=90\n");
    assert_eq!(
        stage.last(),
        (
            "joint.edit",
            json!({"joints":"#3-#3","params":{"length":90.0}})
        )
    );
    // A value that is typed is sent even if the joint has it: a bolt looks for its timbers again then.
    let mut stage = Stage::new(Host::truss());
    for _ in 0..2 {
        stage.write("ändern 3 länge=90\n");
        let expected = json!({"joint": tenon, "params": {"length": 90.0}});
        assert_eq!(stage.last(), ("joint.edit", expected));
        stage.host().log.clear();
    }
}

#[test]
fn changing_a_joint_asks_nobody_for_a_reference() {
    for (command, params) in [
        (
            "joint.drill",
            json!({"elements":[1],"diameter":22,"start":[1500,-160,30],"direction":[0,1,0]}),
        ),
        (
            "joint.chamfer",
            json!({"elements":[1],"edges":"top_front","size":12,"from_start":300,"from_end":500}),
        ),
    ] {
        let mut host = Host::default();
        host.run(
            "wall.create",
            &json!({"start":[0,0,0],"end":[6000,0,0],"build_up":"frame"}),
        );
        host.run(command, &params);
        assert!(!host.joints()[0].references.is_empty());
        let mut stage = Stage::new(host);
        stage.write("ändern\n");
        assert!(stage.pick(Pick::Joint(1)));
        let mut asked = Vec::new();
        while asked.last().is_none_or(|last| last != "Aktiv") {
            asked.push(stage.question());
            assert!(asked.len() < 20, "{asked:?}");
            stage.write("\t");
        }
        let tie = asked.iter().find(|text| text.contains("Bezug"));
        assert_eq!(tie, None, "{asked:?}");
    }
}

#[test]
fn shortcuts_spare_the_text_and_the_open_question() {
    let mut stage = Stage::new(Host::saved_truss());
    stage.write("balken 0;0;0 5000;0;0 80 200\n");
    stage.host().select(&[1]);
    stage.write("ab");
    stage.press(Key::Delete);
    stage.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(
        stage.commands(),
        ["beam.create"],
        "both keys belong to the text"
    );
    stage.press(Key::Escape);
    stage.write("balken\n0;0;0\n");
    stage.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(stage.last().0, "edit.undo");
    let asked = stage.question();
    assert_eq!(asked, "Ende oder Länge", "undoing does not end the command");
    stage.write("12");
    stage.press_with(Modifiers::COMMAND, Key::S);
    assert_eq!(
        (stage.last().0, stage.line()),
        ("file.save", "12".to_owned())
    );
}

#[test]
fn keys_during_a_drag_belong_to_the_viewport() {
    let mut stage = Stage::new(Host::truss());
    stage.write("balken\n0;0");
    stage.window().set_dragging(true);
    let before = stage.harness.state().viewport_keys;
    stage.write("x\n").press(Key::Escape).press(Key::F4);
    stage.press_with(Modifiers::COMMAND, Key::Z);
    // Down and up, except for Enter.
    assert_eq!(stage.harness.state().viewport_keys - before, 7);
    assert_eq!(
        (stage.question(), stage.line()),
        ("Anfang".into(), "0;0".into())
    );
    assert!(stage.commands().is_empty());
    assert!(!stage.window().settings().layout.is_visible(&Content::Lists));
    stage.window().set_dragging(false);
    stage.write(";0\n");
    assert_eq!(stage.question(), "Ende oder Länge");
}

/// A command of the caller asks like those of the session. Its first answer can say it all.
#[test]
fn a_command_of_the_caller_comes_back_with_its_values() {
    const LEVELS: [Choice; 2] = [
        Choice {
            key: "simple",
            label: Text::new("simple", "einfach"),
            also: &[],
        },
        Choice {
            key: "own",
            label: Text::new("one by one", "einzeln"),
            also: &[],
        },
    ];
    const fn param(name: &'static str, kind: ParamKind) -> ParamSpec {
        ParamSpec {
            name,
            label: Text::new(name, name),
            kind,
            fallback: Fallback::Optional,
        }
    }
    const LOOK: CommandSpec = CommandSpec {
        id: "view.look",
        word: Text::new("display", "darstellung"),
        label: Text::new("Picture", "Bild"),
        help: Text::new("Fine or simple.", "Schön oder einfach."),
        group: CommandGroup::Edit,
        shortcut: None,
        params: &[
            param("level", ParamKind::Choice(&LEVELS)),
            param("corners", ParamKind::Flag),
            param("ground", ParamKind::Flag),
        ],
    };
    let simple = json!({"level": "simple"});
    let each = json!({"level": "own", "corners": false, "ground": true});
    for (typed, given) in [
        ("darstellung einfach\n", &simple),
        ("darstellung\neinfach\n", &simple),
        ("darstellung\neinzeln\nnein\nja\n", &each),
        ("darstellung ground=ja\n", &json!({"ground": true})),
    ] {
        let mut stage = Stage::new(Host::truss());
        stage.window().add_command(LOOK);
        stage.write(typed);
        let state = stage.harness.state();
        assert_eq!(state.invoked, ["view.look"], "{typed}");
        assert_eq!(state.given.last(), Some(given), "{typed}");
        assert!(
            stage.commands().is_empty(),
            "the session knows nothing of it"
        );
    }
}

const MEASURE: CommandSpec = CommandSpec {
    id: "view.measure",
    word: Text::new("measure", "messen"),
    label: Text::new("Measure", "Messen"),
    help: Text::new("Between two points.", "Zwischen zwei Punkten."),
    group: CommandGroup::Edit,
    shortcut: Some("Alt+M"),
    params: &[],
};

/// Windows sends Alt+M as the key and, unlike Ctrl+M, as the text `m` behind it. AltGr comes as neither Ctrl nor
/// Alt: the key without a modifier, and then its sign.
#[test]
fn an_alt_key_runs_its_command_and_leaves_no_letter_where_one_writes() {
    let key = |key, pressed, modifiers| Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers,
    };
    let letters = [Key::A, Key::D, Key::F, Key::M, Key::S, Key::X, Key::Z];
    let combinations = letters.map(|letter| {
        [
            ("Alt", Modifiers::ALT),
            ("Alt+Shift", Modifiers::ALT | Modifiers::SHIFT),
        ]
        .map(|(held, modifiers)| (format!("{held}+{}", letter.name()), letter, modifiers))
    });
    // Alt+Shift+M is the key of a command that the session has itself: measuring an angle.
    let mut combinations = combinations.as_flattened().to_vec();
    combinations.retain(|(keys, ..)| keys != "Alt+Shift+M");
    // The empty line, a value of a running command, a field of the properties.
    for (script, field) in [("", None), ("balken\n0;0;0\n12", None), ("", Some("Name"))] {
        // The set of the carpenter has jobs of its own for some of these keys.
        let mut settings = Settings::default();
        settings.keys.set = KeySet::Line;
        let mut stage = Stage::with(Host::truss(), settings, [1280.0, 800.0], 1.0);
        for (keys, ..) in &combinations {
            let id: &'static str = Box::leak(keys.clone().into_boxed_str());
            let shortcut = Some(id);
            let command = CommandSpec {
                id,
                shortcut,
                ..MEASURE
            };
            stage.window().add_command(command);
        }
        stage.write(script);
        if let Some(field) = field {
            stage.host().select(&[4]);
            stage.run();
            stage.field(field).click();
            stage.run();
            stage.press(Key::End);
        }
        let written = |stage: &Stage| match field {
            Some(field) => stage.field(field).value().unwrap_or_default(),
            None => stage.line(),
        };
        let before = (stage.question(), written(&stage));
        for (keys, letter, modifiers) in &combinations {
            let text = letter.name();
            let text = if modifiers.shift {
                text.to_owned()
            } else {
                text.to_lowercase()
            };
            stage.harness.input_mut().events.extend([
                Event::ModifiersChanged(*modifiers),
                key(*letter, true, *modifiers),
                Event::Text(text),
                key(*letter, false, *modifiers),
                Event::ModifiersChanged(Modifiers::NONE),
            ]);
            stage.run();
            let ran = stage.harness.state().invoked.last().copied();
            assert_eq!(ran, Some(keys.as_str()), "{script:?} {field:?}");
            assert_eq!((stage.question(), written(&stage)), before, "{keys}");
        }
        assert_eq!(stage.harness.state().invoked.len(), combinations.len());
        // A key without a name comes as text alone, while Alt is held since an earlier frame.
        for event in [
            Event::ModifiersChanged(Modifiers::ALT),
            Event::Text("ö".into()),
            Event::ModifiersChanged(Modifiers::NONE),
        ] {
            stage.harness.input_mut().events.push(event);
            stage.run();
        }
        for (letter, sign) in [
            (Key::Q, "@"),
            (Key::E, "€"),
            (Key::Num7, "{"),
            (Key::Num8, "["),
            (Key::Minus, "\\"),
        ] {
            stage.harness.input_mut().events.extend([
                key(letter, true, Modifiers::NONE),
                Event::Text(sign.into()),
                key(letter, false, Modifiers::NONE),
            ]);
            stage.run();
        }
        assert_eq!(written(&stage), format!("{}@€{{[\\", before.1));
    }
}

#[test]
fn what_the_clicks_are_for_stands_in_the_bar_and_the_open_command_waits() {
    let activity = || {
        let step = |label, progress| Step {
            label,
            value: Message::new("", ""),
            progress,
            copies: None,
        };
        Activity {
            command: MEASURE.id,
            choices: Vec::new(),
            steps: vec![
                step(Text::new("First point", "Erster Punkt"), Progress::Now),
                step(Text::new("Second point", "Zweiter Punkt"), Progress::ToCome),
            ],
            hint: Text::new("Click it.", "Anklicken.").into(),
            takes_points: true,
            goes_back: false,
            from: Some(DVec3::new(100.0, 0.0, 0.0)),
        }
    };
    let bar = |stage: &Stage| (stage.question(), stage.line());
    let is = |question: &str, line: &str| (question.to_owned(), line.to_owned());
    // Each of these ends it, and only it.
    for end in [Key::Escape, Key::Enter] {
        let mut stage = Stage::new(Host::truss());
        stage.window().add_command(MEASURE);
        stage.write("balken\n0;0;0\n12");
        // A list has the keyboard.
        stage.press(Key::F6);
        stage.window().set_activity(Some(activity()));
        stage.run();
        assert_eq!(bar(&stage), is("Messen", ""));
        assert!(stage.window().running().is_none() && stage.bar_has_focus());
        // A letter by mistake.
        stage.write("x").press(Key::Escape);
        assert_eq!(stage.harness.state().ended, 0);
        assert_eq!(bar(&stage), is("Messen", ""));
        stage.press(end);
        assert_eq!(stage.harness.state().ended, 1);
        stage.window().set_activity(None);
        stage.run();
        assert_eq!(bar(&stage), is("Ende oder Länge", "12"));
    }
    // With one point clicked, Esc, Backspace and the button take that back first.
    let mut stage = Stage::new(Host::truss());
    stage.window().add_command(MEASURE);
    let goes_back = true;
    stage.window().set_activity(Some(Activity {
        goes_back,
        ..activity()
    }));
    stage.run();
    stage.write("x").press(Key::Backspace);
    assert_eq!(stage.harness.state().taken_back, 0);
    stage.press(Key::Escape).press(Key::Backspace);
    stage.click("Zurück");
    let scene = stage.harness.state();
    assert_eq!((scene.taken_back, scene.ended), (3, 0));
    // Points are typed as for a command, and a word that is none ends nothing.
    let mut stage = Stage::new(Host::truss());
    stage.window().add_command(MEASURE);
    stage.window().set_activity(Some(activity()));
    stage.run();
    for (typed, point) in [
        ("0;0;0", Some([0.0; 3])),
        ("@0;0;50", Some([100.0, 0.0, 50.0])),
        ("x500", Some([600.0, 0.0, 0.0])),
        ("1;2;z", None),
        ("quatsch", None),
    ] {
        stage.write(&format!("{typed}\n"));
        let taken = std::mem::take(&mut stage.harness.state_mut().points);
        assert_eq!(taken, Vec::from_iter(point), "{typed}");
        assert_eq!(stage.window().trouble().is_some(), point.is_none());
        assert_eq!(stage.question(), "Messen");
        if point.is_none() {
            stage.press(Key::Escape);
        }
        assert_eq!(stage.harness.state().ended, 0, "{typed}");
    }
    // A whole command is one, also with points in it.
    stage.write("balken 0;0;0 x3000\n");
    assert_eq!(stage.last().0, "beam.create");
    assert!(stage.harness.state().points.is_empty());
    // Whoever starts another command wants that one.
    let mut stage = Stage::new(Host::truss());
    stage.window().add_command(MEASURE);
    stage.write("balken\n0;0;0\n");
    stage.window().set_activity(Some(activity()));
    stage.write("platte\n");
    let begun = stage.window().running().map(|run| run.command);
    assert_eq!(begun, Some("panel.create"));
    stage.window().set_activity(None);
    stage.run();
    let left = stage.window().running().map(|run| run.command);
    assert_eq!(left, begun);
}

/// The caller begins `measure.angle` itself, by whatever way it is started. Its choices stand in the bar, on a narrow window
/// one of them as a list, and a click on a result copies the bare number.
#[test]
fn a_command_that_the_caller_took_over_shows_choices_and_results_to_copy() {
    let activity = || {
        let step = |label, value: &str, progress, copies: Option<&str>| Step {
            label,
            value: Message::new(value, value),
            progress,
            copies: copies.map(str::to_owned),
        };
        let slope = |label| step(label, "36,87°", Progress::Done, Some("36,87"));
        let choice = |name, label, answers: &[&'static str], folds| frato_ui::Choice {
            name,
            label: Text::new(label, label),
            answers: answers.iter().map(|word| Text::new(word, word)).collect(),
            on: Some(0),
            folds,
        };
        let planes = ["wahr", "wie Ansicht", "Fläche", "senkrecht zu X"];
        Activity {
            command: "measure.angle",
            steps: vec![
                step(
                    Text::new("Winkel", "Winkel"),
                    "53,13°",
                    Progress::Result,
                    Some("53,13"),
                ),
                slope(Text::new("Neigung des ersten", "Neigung des ersten")),
                slope(Text::new("Neigung des zweiten", "Neigung des zweiten")),
                step(Text::new("1. Kante", "1. Kante"), "", Progress::Now, None),
            ],
            choices: vec![
                choice("what", "Messen", &["Abstand", "Winkel"], false),
                choice("plane", "Ebene", &planes, true),
            ],
            hint: Text::new("Click it.", "Anklicken.").into(),
            takes_points: true,
            goes_back: false,
            from: None,
        }
    };
    let copied = |stage: &Stage| {
        let done = &stage.harness.output().platform_output.commands;
        done.iter().find_map(|done| match done {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        })
    };
    for (width, is_narrow) in [(1280.0, false), (720.0, true)] {
        let mut stage = Stage::with(Host::truss(), Settings::default(), [width, 440.0], 1.0);
        stage.window().take_over("measure.angle");
        // By its word, by its key, and by a word that only finds it.
        stage
            .write("winkelmessen\n")
            .strike("Alt+Shift+M")
            .write("winkelmesser\n");
        assert_eq!(stage.harness.state().invoked, ["measure.angle"; 3]);
        assert!(stage.window().running().is_none());
        stage.window().set_activity(Some(activity()));
        stage.run();
        stage.click("Messen: Winkel");
        let is_folded = stage.harness.query_by_label("Ebene: wie Ansicht").is_none();
        assert_eq!(is_folded, is_narrow);
        if is_narrow {
            stage.click("Ebene: wahr").click("wie Ansicht");
        } else {
            stage.click("Ebene: wie Ansicht");
        }
        assert_eq!(stage.harness.state().chosen, [("what", 1), ("plane", 1)]);
        // The result stands there however narrow it is. The clipboard gets the text of the one frame.
        stage.harness.get_by_label("Winkel 53,13°").click();
        let number = (0..4).find_map(|_| {
            stage.harness.step();
            copied(&stage)
        });
        assert_eq!(number.as_deref(), Some("53,13"));
        // With its values the line runs in the session as always.
        stage.window().set_activity(None);
        stage.write("winkelmessen 0;0;0 1;0;0 0;1;0\n");
        assert_eq!(stage.last().0, "measure.angle");
    }
}

/// A word that stands only in the explanation of a command starts nothing: with a wall selected `konstruktionen` once turned
/// all walls into plain parts. The names of the lists open them.
#[test]
fn a_word_that_is_no_command_takes_nothing_apart() {
    let mut host = Host::truss_on_a_plan();
    let wall = json!({"start": [0, 9000, 0], "end": [3000, 9000, 0]});
    host.run("wall.create", &wall);
    host.run("aid.point", &json!({"at": [0, 0, 0]}));
    let mut stage = Stage::new(host);
    let wall = stage.host().session.constructions()[0].elements.clone();
    for (word, tab) in [
        ("konstruktionen", Some("Konstruktionen")),
        ("hilfen", Some("Hilfen")),
        ("baugruppen", Some("Baugruppen")),
        ("tab ansichten", Some("Ansichten")),
        ("aufgelöst", None),
        ("entfernt", None),
        ("verschwindet", None),
        ("kopplung", None),
    ] {
        stage.host().select(&wall);
        stage.write(&format!("{word}\n"));
        let done = stage.commands();
        // Escape gives the selection up.
        assert!(
            done.iter().all(|id| *id == "edit.select"),
            "{word}: {done:?}"
        );
        if let Some(tab) = tab {
            let open = stage.open_tabs();
            assert!(
                open.iter().any(|own| own.starts_with(tab)),
                "{word}: {open:?}"
            );
            assert_eq!(stage.line(), "", "{word}");
        } else {
            assert!(stage.shows("gibt es nicht. Vielleicht ist"), "{word}");
        }
        stage.press(Key::Escape).press(Key::Escape);
    }
    // This one is a command as well, and its answer is the tab.
    stage.write("materialien\n");
    let open = stage.open_tabs();
    assert!(
        open.iter().any(|own| own.starts_with("Material")),
        "{open:?}"
    );
}

/// Enter starts the marked command after the beginning of its word, also if others begin the same: what people draw every
/// day is marked before what only sounds like it. Half a word deletes nothing while it fits others too, and a number is no
/// beginning of `3d`.
#[test]
fn a_beginning_of_a_word_starts_the_marked_command() {
    let mut stage = Stage::new(Host::truss());
    for (typed, command) in [
        ("bal", "beam.create"),
        ("de", "floor.create"),
        ("zeichn", "drawing.new"),
        ("zeichnung", "drawing.new"),
        ("sä", "modify.split"),
        ("sp", "modify.mirror"),
    ] {
        stage.write(&format!("{typed}\n"));
        let running = stage.window().running().map(|run| run.command);
        assert_eq!(running, Some(command), "{typed}");
        stage.press(Key::Escape).press(Key::Escape);
    }
    stage.host().select(&[1]);
    for (typed, said) in [
        ("lö", "ist der Anfang mehrerer Befehle: löschen, "),
        ("speich", "ist der Anfang mehrerer Befehle: speichern, "),
        ("n", "ist der Anfang mehrerer Befehle: "),
        ("3", "gibt es nicht"),
    ] {
        stage.write(&format!("{typed}\n"));
        // Escape gives the selection up.
        let done = stage.commands();
        assert!(done.iter().all(|id| *id == "edit.select"), "{done:?}");
        assert!(stage.window().running().is_none() && stage.asked().is_none());
        assert!(stage.shows(said), "{typed}");
        if typed == "lö" {
            stage.press(Key::Tab);
            assert!(stage.line().starts_with("löschen"), "{}", stage.line());
        }
        stage.press(Key::Escape).press(Key::Escape);
        stage.host().select(&[1]);
    }
    stage.write("lösch\n");
    assert!(stage.commands().contains(&"edit.delete"));
    // What is marked after a whole word is what Enter starts, and not another command that sounds like it.
    stage.write("verschieben").press(Key::Tab);
    assert!(stage.line().starts_with("schieben"), "{}", stage.line());
}

/// The bar shows what the settings make of a new floor before Enter, and does not send it as if it had been typed: a
/// preset would lose against it.
#[test]
fn the_bar_shows_what_the_settings_say_and_leaves_it_to_the_command() {
    let mut stage = Stage::new(Host::default());
    let floors = UsualFloors {
        joist_width: 100.0,
        spacing: 500.0,
        ..UsualFloors::default()
    };
    stage.host().session.set_usual(floors).unwrap();
    let answers = stage.host().session.usual_answers(Language::German);
    stage.window().set_taken(answers);
    stage.write("decke\n0;0;0\n4000;0;0\n4000;3000;0\n0;3000;0\n\n");
    for _ in 0..12 {
        if stage.question() != "Balkenbreite" {
            stage.write("\t");
        }
    }
    assert_eq!(stage.question(), "Balkenbreite");
    stage.write("\t");
    assert_eq!(stage.told("Balkenbreite"), "Balkenbreite 100");
    stage.write("\r");
    let (id, params) = stage.last();
    assert_eq!((id, params.get("joist_width")), ("floor.create", None));
}

/// A tenon takes the thickness of the settings without a word. What was typed for the last one holds for that one alone:
/// moved up by 45 in a timber of 140, the next one would be 140 - 2 x 45 = 50 wide and not 140 - 2 x 25 = 90.
#[test]
fn what_was_typed_for_a_joint_is_not_offered_for_the_next() {
    let mut stage = Stage::new(Host::default());
    let set = |stage: &mut Stage, thickness| {
        let own = UsualTenons {
            thickness,
            ..UsualTenons::default()
        };
        stage.host().session.set_usual(own).unwrap();
        let answers = stage.host().session.usual_answers(Language::German);
        stage.window().set_taken(answers);
    };
    set(&mut stage, 36.0);
    for (at, offered, sent, stands) in [
        (0, 36.0, None, 36.0),
        (1, 36.0, Some(60.0), 60.0),
        (2, 36.0, None, 36.0),
        (3, 50.0, None, 50.0),
    ] {
        if at == 3 {
            set(&mut stage, 50.0);
        }
        // A sill and a post in the middle of it.
        let y = f64::from(at) * 1000.0;
        let ids = [
            json!({"start": [0, y, 0], "end": [0, y + 800.0, 0], "width": 140, "height": 140}),
            json!({"start": [-140, y + 330.0, 140], "end": [-140, y + 330.0, 1140], "width": 140, "height": 140}),
        ]
        .map(|beam| stage.host().run("beam.create", &beam)["element"].as_u64().unwrap());
        stage.host().select(&ids);
        stage.write("zapfen\n");
        assert_eq!(stage.question(), "Zapfendicke");
        stage.write("\t");
        let shown = format!("Zapfendicke {offered}");
        assert_eq!(stage.told("Zapfendicke"), shown);
        stage.press(Key::Escape);
        assert_eq!(stage.question(), "Zapfendicke");
        if at == 1 {
            stage.write("60\n");
            for _ in 0..12 {
                if !stage.question().starts_with("Nach oben") {
                    stage.write("\t");
                }
            }
            stage.write("45\r");
        } else {
            stage.write("\r");
        }
        let (id, params) = stage.last();
        let up = params.get("offset_z").and_then(|value| value.as_f64());
        assert_eq!(up.unwrap_or_default(), if at == 1 { 45.0 } else { 0.0 });
        let thickness = params.get("thickness").and_then(|value| value.as_f64());
        assert_eq!((id, thickness), ("joint.tenon", sent));
        let joint = stage.host().session.joints().pop().unwrap();
        assert_eq!(joint.params["thickness"].as_f64(), Some(stands));
    }
}

/// The thickness of a panel is one of a new part. The settings say it without a word, which the bar shows and does not send;
/// one that was typed is offered to the next panel, until the settings change.
#[test]
fn a_measure_of_a_new_part_is_offered_again() {
    let mut stage = Stage::new(Host::default());
    for (at, (usual, typed, sent, stands)) in [
        (15.0, "", None, 15.0),
        (15.0, "22", Some(22.0), 22.0),
        (15.0, "", Some(22.0), 22.0),
        (12.0, "", None, 12.0),
    ]
    .into_iter()
    .enumerate()
    {
        let usual = UsualPanels { thickness: usual };
        stage.host().session.set_usual(usual).unwrap();
        let answers = stage.host().session.usual_answers(Language::German);
        stage.window().set_taken(answers);
        let y = at * 1000;
        stage.write(&format!(
            "rechteckplatte\n0;{y};0\n1000;{y};0\n0;{};0\n",
            y + 500
        ));
        assert_eq!(stage.question(), "Dicke");
        if typed.is_empty() {
            stage.write("\t");
            assert_eq!(stage.told("Dicke"), format!("Dicke {stands}"));
        }
        stage.write(&format!("{typed}\r"));
        let (id, params) = stage.last();
        let thickness = params.get("thickness").and_then(|value| value.as_f64());
        assert_eq!((id, thickness), ("panel.rectangle", sent), "{at}");
        let panel = stage.host().session.elements().pop().unwrap();
        assert_eq!(panel.height, stands, "{at}");
    }
}

/// The settings have a diameter for each kind of fastener, and the bar shows the one of the kind that was said.
#[test]
fn the_bar_shows_the_diameter_that_belongs_to_the_kind() {
    let mut stage = Stage::new(Host::default());
    let usual = UsualFasteners {
        bolt: 12.0,
        dowel: 10.0,
        screw: 6.0,
    };
    stage.host().session.set_usual(usual).unwrap();
    let answers = stage.host().session.usual_answers(Language::German);
    stage.window().set_taken(answers);
    let beam = json!({"start": [0, 0, 0], "end": [2000, 0, 0], "width": 100, "height": 100});
    stage.host().run("beam.create", &beam);
    for (word, diameter) in [("bolzen", 12.0), ("schraube", 6.0)] {
        stage.write(&format!("{word}\n1000;-50;50\n1000;50;50\n"));
        for _ in 0..12 {
            if !stage.question().starts_with("Durchmesser") {
                stage.write("\t");
            }
        }
        stage.write("\t");
        assert_eq!(stage.told("Durchmesser"), format!("Durchmesser {diameter}"));
        stage.write("\r");
        let (id, params) = stage.last();
        assert_eq!((id, params.get("diameter")), ("fastener.create", None));
    }
}

/// A brace takes its sizes and those of its tenons from the settings, so the window sends none that nobody typed. The
/// material goes along only if one is chosen in the strip of the new timbers, or typed for this brace alone.
#[test]
fn a_brace_is_sent_with_what_was_typed_and_the_material_of_the_strip() {
    for (strip, script, sent, wood) in [
        (None, "kopfband\n\r", json!({}), "C30"),
        (None, "kopfband #1,#2 500\n", json!({"leg": 500.0}), "C30"),
        (
            Some("KVH"),
            "kopfband\n\r",
            json!({"material": "KVH"}),
            "KVH",
        ),
        (
            Some("KVH"),
            "kopfband #1,#2\n",
            json!({"material": "KVH"}),
            "KVH",
        ),
        (
            Some("KVH"),
            "kopfband #1,#2 material=C18\n",
            json!({"material": "C18"}),
            "C18",
        ),
    ] {
        let mut settings = Settings {
            language: Language::German,
            ..Settings::default()
        };
        settings.defaults.material = strip.map(str::to_owned);
        let mut stage = Stage::with(Host::default(), settings, [1280.0, 800.0], 1.0);
        let answers = stage.host().session.usual_answers(Language::German);
        stage.window().set_taken(answers);
        let ids = [
            json!({"start": [-70, 0, 0], "end": [-70, 0, 2250], "width": 140, "height": 140, "material": "C18"}),
            json!({"start": [-1500, 0, 2250], "end": [1500, 0, 2250], "width": 140, "height": 240, "material": "C30"}),
        ]
        .map(|beam| stage.host().run("beam.create", &beam)["element"].as_u64().unwrap());
        stage.host().select(&ids);
        stage.write(script);
        let (id, params) = stage.last();
        assert_eq!(id, "joint.brace", "{script:?}");
        let sizes = [
            "leg",
            "width",
            "height",
            "tenon",
            "thickness",
            "play",
            "material",
        ];
        for name in sizes {
            assert_eq!(params.get(name), sent.get(name), "{script:?} {name}");
        }
        let elements = stage.host().session.elements();
        assert!(elements.len() > 2, "{script:?}");
        assert!(
            elements.iter().skip(2).all(|part| part.material == wood),
            "{script:?}"
        );
        assert_eq!(
            stage.window().settings().defaults.material.as_deref(),
            strip
        );
    }
}

/// The strip of the new timbers shows the material of the settings and does not send it. One that is typed stays there for
/// the next timber, but not the word for none: the next timber takes the one of the settings again.
#[test]
fn a_timber_without_material_leaves_the_next_one_the_material_of_the_settings() {
    let mut stage = Stage::new(Host::default());
    let own = UsualMaterials {
        timber: "GL24h".to_owned(),
        ..UsualMaterials::default()
    };
    stage.host().session.set_usual(own).unwrap();
    let answers = stage.host().session.usual_answers(Language::German);
    stage.window().set_taken(answers);
    for (typed, sent, material) in [
        ("", None, "GL24h"),
        ("ohne", Some("ohne"), ""),
        ("", None, "GL24h"),
        ("C18", Some("C18"), "C18"),
        ("", Some("C18"), "C18"),
    ] {
        stage.write("balken\n0;0;0\n1000;0;0\n");
        for _ in 0..6 {
            if stage.question() != "Material" {
                stage.write("\t");
            }
        }
        assert_eq!(stage.question(), "Material");
        stage.write(&format!("{typed}\r"));
        let (id, params) = stage.last();
        let said = params.get("material").and_then(|value| value.as_str());
        assert_eq!((id, said), ("beam.create", sent), "{typed}");
        let elements = stage.host().session.elements();
        let element = elements.iter().max_by_key(|element| element.id).unwrap();
        assert_eq!(element.material, material, "{typed}");
    }
}

#[test]
fn paired_tie_word_asks_for_a_roof_only_when_ambiguous() {
    for (count, word, command, question) in [
        (0, "zange", "beam.create", None),
        (
            1,
            "paired ties",
            "roof.frame",
            Some("Unterkante in mm oder Pfette"),
        ),
        (2, "zange", "roof.frame", Some("Nummer des Daches")),
    ] {
        let mut host = Host::default();
        for n in 0..count {
            let x = n * 10000;
            host.run(
                "roof.create",
                &json!({"outline":[[x,0,900],[x+8000,0,900],[x+8000,6000,900],[x,6000,900]]}),
            );
        }
        let mut stage = Stage::new(host);
        stage.write(&format!("{word}\n"));
        assert_eq!(stage.window().running().unwrap().command, command);
        if let Some(q) = question {
            assert_eq!(stage.question(), q);
            if count == 2 {
                stage.write("2\n");
            }
            stage.bar().click();
            stage.write("2800\r");
            let (id, params) = stage.last();
            assert_eq!(id, "roof.frame");
            assert_eq!(params["tie"], "pair");
            assert_eq!(params["collar_height"], "2800");
            assert!(params["roof"] == json!([count]) || params["roof"] == json!(count));
        }
    }
}
