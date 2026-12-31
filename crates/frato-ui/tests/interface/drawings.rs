//! A plan in the place of the model: its tab, choosing, moving and hiding.
//!
//! The made-up plan is an A3 sheet. Two studs stand on it from (100, 100) and from (196, 100), each 4 by 50 mm. A chain
//! runs below them at 90 and moves only up and down, its value is a box from (147, 91) to (153, 94) and moves anywhere,
//! as does the name of the view, a box from (140, 165) to (160, 170). The title block begins at (300, 10).

use egui::PointerButton;
use frato_command::Next;
use serde_json::{Map, Value};

use super::*;

const CHAIN: &str = "front/chain/below";
const VALUE: &str = "front/chain/below/e1-e2";
const NAME: &str = "front/name";

/// On the text of the value, on the line of the chain, in the left stud and on nothing.
const ON_VALUE: [f32; 2] = [150.0, 92.0];
const ON_CHAIN: [f32; 2] = [130.0, 90.0];
const ON_NAME: [f32; 2] = [150.0, 165.0];
const IN_STUD: [f32; 2] = [102.0, 120.0];
const ON_NOTHING: [f32; 2] = [50.0, 250.0];

fn tab<'a>(stage: &'a Stage, name: &'a str) -> egui_kittest::Node<'a> {
    let tabs = &stage.harness;
    tabs.get_by_role_and_label(Role::RadioButton, name)
}

fn go_to(stage: &mut Stage, name: &str) {
    tab(stage, name).click();
    stage.run();
}

/// The first plan, open in a window of this size.
fn open(size: [f32; 2]) -> Stage {
    let mut stage = Stage::with(Host::with_plan(), Settings::default(), size, 1.0);
    go_to(&mut stage, "Wand Süd");
    assert_eq!(stage.window().open_plan(), Some(1));
    stage
}

/// The line with notes above the paper. It has its room whether there are any or not.
const STRIP: f32 = 24.0;

/// A button of the bar beside the plan. The bars above it have some of the same names.
#[allow(clippy::unwrap_used)]
fn tool<'a>(stage: &'a Stage, name: &'a str) -> egui_kittest::Node<'a> {
    let bar = stage.viewport().left()..stage.viewport().left() + 130.0;
    let all = stage
        .harness
        .query_all_by_role_and_label(Role::Button, name);
    let mut here = all.filter(|own| bar.contains(&own.rect().center().x));
    here.find(|own| own.rect().top() >= stage.viewport().top())
        .unwrap()
}

fn begin(stage: &mut Stage, name: &str) {
    tool(stage, name).click();
    stage.run();
}

/// A tool of the row over the paper, which is about views.
fn take_above(stage: &mut Stage, name: &str) {
    let room = stage.viewport();
    {
        let all = stage.harness.query_all_by_label(name);
        let own = all.filter(|own| room.contains(own.rect().center()));
        own.take(1).for_each(|own| own.click());
    }
    stage.run();
}

/// The place of the plan beside its bar.
fn place(stage: &Stage) -> Rect {
    stage
        .harness
        .get_by_role_and_label(Role::Canvas, "Plan")
        .rect()
}

/// Points of the screen for a millimetre while the whole sheet is shown, with 24 points around it.
fn zoom(stage: &Stage) -> f32 {
    let room = place(stage).size();
    ((room.x - 48.0) / 420.0).min((room.y - 48.0 - STRIP) / 297.0)
}

fn at(stage: &Stage, [x, y]: [f32; 2]) -> Pos2 {
    let zoom = zoom(stage);
    let middle = place(stage).center() + vec2(0.0, STRIP / 2.0);
    middle + vec2(x - 210.0, 148.5 - y) * zoom
}

fn button(at: Pos2, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers,
    }
}

fn events(stage: &mut Stage, modifiers: Modifiers, events: Vec<Event>) {
    let input = &mut stage.harness.input_mut().events;
    input.push(Event::ModifiersChanged(modifiers));
    input.extend(events);
    stage.run();
    let none = Event::ModifiersChanged(Modifiers::NONE);
    stage.harness.input_mut().events.push(none);
    stage.run();
}

/// Clicks so many times in a row at a place of the paper.
fn click(stage: &mut Stage, place: [f32; 2], times: usize, modifiers: Modifiers) {
    let at = at(stage, place);
    events(stage, modifiers, vec![Event::PointerMoved(at)]);
    let input = &mut stage.harness.input_mut().events;
    input.push(Event::ModifiersChanged(modifiers));
    for _ in 0..times {
        let once = [button(at, true, modifiers), button(at, false, modifiers)];
        stage.harness.input_mut().events.extend(once);
        // A quarter of a second, which is quick enough for a double click.
        stage.harness.step();
    }
    events(stage, Modifiers::NONE, Vec::new());
}

/// Pulls from a place of the paper by so many points of the screen.
fn pull(stage: &mut Stage, from: [f32; 2], way: egui::Vec2, modifiers: Modifiers) {
    let from = at(stage, from);
    let steps = [
        vec![Event::PointerMoved(from), button(from, true, modifiers)],
        vec![Event::PointerMoved(from + way / 2.0)],
        vec![Event::PointerMoved(from + way)],
        vec![button(from + way, false, modifiers)],
    ];
    for step in steps {
        events(stage, modifiers, step);
    }
}

/// Whether the properties are about this.
fn is_head(stage: &Stage, name: &str) -> bool {
    let heads = stage.harness.query_all_by_role(Role::Heading);
    let mut heads = heads.filter_map(|head| head.accesskit_node().label());
    heads.any(|head| head == name)
}

/// What the key Del would hide, which is what is chosen and can be hidden.
fn hidden(stage: &mut Stage) -> Value {
    let before = stage.commands().len();
    // What is really hidden would not be chosen any more.
    stage.host().plans.is_working = true;
    stage.press(Key::Delete);
    let (id, params) = stage.last();
    if stage.commands().len() == before {
        stage.host().plans.is_working = false;
        return json!([]);
    }
    assert_eq!(
        (id, params.get("drawing")),
        ("drawing.hide", Some(&json!(1)))
    );
    let things = params.get("things").cloned();
    stage.host().plans.execute("edit.undo", &json!({}));
    stage.host().plans.is_working = false;
    stage.run();
    things.unwrap_or_default()
}

#[test]
fn a_plan_is_a_tab_beside_the_model_whatever_is_said_about_views() {
    let settings = Settings {
        hides_view_tabs: true,
        ..Settings::default()
    };
    let mut stage = Stage::with(Host::with_plan(), settings, [1280.0, 800.0], 1.0);
    let is_here = |stage: &Stage, name: &str| {
        tab(stage, name).accesskit_node().toggled() == Some(Toggled::True)
    };
    assert!(is_here(&stage, "Modell") && !is_here(&stage, "Wand Süd"));
    go_to(&mut stage, "Wand Süd");
    assert!(is_here(&stage, "Wand Süd") && !is_here(&stage, "Modell"));
    go_to(&mut stage, "Modell");
    assert_eq!(stage.window().open_plan(), None);

    // The same by typing, by its name, its number on the paper, and one after the other.
    for (line, plan) in [
        ("planöffnen Dach\n", Some(2)),
        ("planöffnen P1\n", Some(1)),
        ("planöffnen\n", Some(2)),
        ("planöffnen\n", Some(1)),
        ("modell\n", None),
    ] {
        stage.write(line);
        assert_eq!(stage.window().open_plan(), plan, "{line}");
    }

    // A new plan opens at once, also a typed one, and is gone with its tab when it is undone.
    // The word alone asks for parts, and Enter takes all of them.
    stage.write("planzeichnen name=Spitzboden\n\n");
    assert!(is_here(&stage, "Spitzboden"));
    stage.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(stage.window().open_plan(), None);
    assert!(!stage.shows("Spitzboden") && is_here(&stage, "Modell"));
}

#[test]
fn a_right_click_on_a_tab_prints_copies_renames_and_deletes() {
    for (entry, id) in [
        ("Drucken …", "drawing.print"),
        ("Kopieren", "drawing.copy"),
        ("Löschen", "drawing.delete"),
    ] {
        let mut stage = Stage::new(Host::with_plan());
        stage.harness.get_by_label("Wand Süd").click_secondary();
        stage.run();
        // A tool can have the same name; the menu is drawn last.
        let entries = stage.harness.query_all_by_label(entry);
        entries.last().into_iter().for_each(|entry| entry.click());
        stage.run();
        let mut params = json!({"drawing": 1});
        if id == "drawing.print" {
            stage.reply(chosen("C:/plan.pdf"));
            params["path"] = json!("C:/plan.pdf");
        }
        assert_eq!(stage.last(), (id, params));
    }
    let mut stage = Stage::new(Host::with_plan());
    stage.harness.get_by_label("Wand Süd").click_secondary();
    stage.run();
    // The name is there to be written over at once.
    stage.press_with(Modifiers::COMMAND, Key::A);
    stage.write("Giebel\n");
    let renamed = json!({"drawing": 1, "name": "Giebel"});
    assert_eq!(stage.last(), ("drawing.edit", renamed));
    assert!(stage.shows("Giebel"));
}

#[test]
fn a_click_takes_the_innermost_thing_and_one_more_what_it_belongs_to() {
    let mut stage = open([1280.0, 800.0]);
    for (place, names) in [
        (
            ON_VALUE,
            vec!["Maß 2.000", "Maßkette unten", "Vorderansicht", "Maß 2.000"],
        ),
        (ON_CHAIN, vec!["Maßkette unten", "Vorderansicht"]),
        (IN_STUD, vec!["Stiel 1", "Vorderansicht"]),
    ] {
        for name in names {
            click(&mut stage, place, 1, Modifiers::NONE);
            assert!(is_head(&stage, name), "{place:?}: {name}");
        }
    }

    // Ctrl adds and takes away; Esc and a click on nothing let go.
    click(&mut stage, ON_VALUE, 1, Modifiers::NONE);
    click(&mut stage, ON_CHAIN, 1, Modifiers::COMMAND);
    assert_eq!(hidden(&mut stage), json!([CHAIN, VALUE]));
    click(&mut stage, ON_VALUE, 1, Modifiers::COMMAND);
    assert_eq!(hidden(&mut stage), json!([CHAIN]));
    stage.press(Key::Escape);
    assert_eq!(hidden(&mut stage), json!([]));
    click(&mut stage, ON_CHAIN, 1, Modifiers::NONE);
    click(&mut stage, ON_NOTHING, 1, Modifiers::NONE);
    assert_eq!(hidden(&mut stage), json!([]));
    assert_eq!(stage.window().open_plan(), Some(1));
}

#[test]
fn a_frame_takes_what_is_inside_and_backwards_what_it_touches() {
    let mut stage = open([1280.0, 800.0]);
    let zoom = zoom(&stage);
    // From above on the left of the value to below on its right: the chain sticks out on both sides.
    let (from, way) = ([140.0, 97.0], vec2(20.0, 10.0) * zoom);
    pull(&mut stage, from, way, Modifiers::NONE);
    assert_eq!(hidden(&mut stage), json!([VALUE]));
    pull(
        &mut stage,
        [160.0, 97.0],
        vec2(-20.0, 10.0) * zoom,
        Modifiers::NONE,
    );
    // The chain takes its value along, so that is not chosen beside it.
    assert_eq!(hidden(&mut stage), json!([CHAIN]));
    assert!(!stage.commands().contains(&"drawing.move"));
}

#[test]
fn pulling_moves_by_millimetres_of_the_paper_in_one_step() {
    // Two windows, so two zooms. Alt keeps it from catching at anything.
    for size in [[1280.0, 800.0], [1700.0, 1300.0]] {
        let mut stage = open(size);
        let zoom = zoom(&stage);
        let before = stage.commands().len();
        // 5 mm to the right and 10 mm down, whatever that is in points. A level chain goes only down.
        pull(&mut stage, ON_CHAIN, vec2(5.0, 10.0) * zoom, Modifiers::ALT);
        let moved = |thing: &str, right: f64, up: f64| json!({"drawing": 1, "things": [thing], "right": right, "up": up});
        assert_eq!(stage.commands().len(), before + 1);
        assert_eq!(stage.last(), ("drawing.move", moved(CHAIN, 0.0, -10.0)));
        pull(
            &mut stage,
            [130.0, 80.0],
            vec2(20.0, 0.0) * zoom,
            Modifiers::NONE,
        );
        assert_eq!(stage.commands().len(), before + 1);
        assert!(stage.shows("Das lässt sich nur nach oben und unten verschieben."));

        // Its value went along, and it is where it is seen: 10 mm further down.
        click(&mut stage, ON_NOTHING, 1, Modifiers::NONE);
        let on_value = [150.0, 82.0];
        click(&mut stage, on_value, 1, Modifiers::NONE);
        assert_eq!(hidden(&mut stage), json!([VALUE]));

        // The hand shakes: less than 5 points beside the way stay level. Shift does the same for more.
        pull(
            &mut stage,
            on_value,
            vec2(-20.0 * zoom, 3.0),
            Modifiers::NONE,
        );
        let (id, params) = stage.last();
        assert_eq!((id, &params["up"]), ("drawing.move", &json!(0.0)));
        stage.press_with(Modifiers::COMMAND, Key::Z);
        pull(
            &mut stage,
            on_value,
            vec2(10.0, 30.0) * zoom,
            Modifiers::SHIFT | Modifiers::ALT,
        );
        assert_eq!(stage.last(), ("drawing.move", moved(VALUE, 0.0, -30.0)));
        stage.press_with(Modifiers::COMMAND, Key::Z);
    }
}

#[test]
fn arrow_keys_move_by_1_or_10_mm_and_a_held_one_in_one_step() {
    let mut stage = open([1280.0, 800.0]);
    let moved = |things: &[&str], right: f64, up: f64| json!({"drawing": 1, "things": things, "right": right, "up": up});
    click(&mut stage, ON_CHAIN, 1, Modifiers::NONE);
    stage.press(Key::ArrowUp);
    assert_eq!(stage.last(), ("drawing.move", moved(&[CHAIN], 0.0, 1.0)));
    let before = stage.commands().len();
    stage.press(Key::ArrowRight);
    assert_eq!(stage.commands().len(), before);
    assert!(stage.shows("Das lässt sich nur nach oben und unten verschieben."));

    // The value goes along with its chain, and to the right only the name of the view can go.
    let ctrl = Modifiers::COMMAND;
    click(&mut stage, [150.0, 93.0], 1, ctrl);
    click(&mut stage, ON_NAME, 1, ctrl);
    stage.press_with(Modifiers::SHIFT, Key::ArrowLeft);
    assert_eq!(stage.last(), ("drawing.move", moved(&[NAME], -10.0, 0.0)));

    let key = |pressed| Event::Key {
        key: Key::ArrowUp,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let before = stage.commands().len();
    for _ in 0..4 {
        stage.harness.input_mut().events.push(key(true));
        stage.run();
    }
    assert_eq!(stage.commands().len(), before);
    stage.harness.input_mut().events.push(key(false));
    stage.run();
    assert_eq!(stage.commands().len(), before + 1);
    let both = moved(&[CHAIN, NAME], 0.0, 4.0);
    assert_eq!(stage.last(), ("drawing.move", both));
}

#[test]
fn a_part_takes_its_view_along_and_esc_puts_back_what_is_in_the_hand() {
    let mut stage = open([1280.0, 800.0]);
    // Whether its view is chosen or not. With Ctrl it is a frame.
    let way = vec2(20.0, 0.0) * zoom(&stage);
    pull(&mut stage, [100.0, 120.0], way, Modifiers::ALT);
    let moved = json!({"drawing": 1, "things": ["front"], "right": 20.0, "up": 0.0});
    assert_eq!(stage.last(), ("drawing.move", moved));
    assert!(is_head(&stage, "Vorderansicht"));
    stage.press_with(Modifiers::COMMAND, Key::Z);
    let before = stage.commands().len();
    stage.press(Key::Escape);
    let (from, ctrl) = (at(&stage, [100.0, 120.0]), Modifiers::COMMAND);
    let begin = [Event::PointerMoved(from), button(from, true, ctrl)];
    let mut frame = begin.to_vec();
    frame.push(Event::PointerMoved(from + way));
    events(&mut stage, ctrl, frame);
    events(&mut stage, ctrl, vec![button(from + way, false, ctrl)]);
    stage.press(Key::Escape);
    click(&mut stage, IN_STUD, 1, Modifiers::NONE);
    stage.press(Key::ArrowUp);
    let from = at(&stage, ON_CHAIN);
    let none = Modifiers::NONE;
    let held = vec![Event::PointerMoved(from), button(from, true, none)];
    events(&mut stage, none, held);
    let to = from + vec2(0.0, 80.0);
    events(&mut stage, none, vec![Event::PointerMoved(to)]);
    stage.press(Key::Escape);
    events(&mut stage, none, vec![button(to, false, none)]);
    assert_eq!(stage.commands().len(), before);
}

#[test]
fn a_double_click_on_a_part_goes_to_it_in_the_model() {
    let mut stage = open([1280.0, 800.0]);
    // Somebody who clicks a value quickly wants its chain.
    click(&mut stage, ON_VALUE, 2, Modifiers::NONE);
    assert_eq!(stage.window().open_plan(), Some(1));
    assert!(is_head(&stage, "Maßkette unten"));
    click(&mut stage, IN_STUD, 2, Modifiers::NONE);
    assert_eq!(stage.window().open_plan(), None);
    assert_eq!(stage.host().selection(), [1]);
    assert!(stage.harness.state().look_at.is_some());
}

#[test]
fn a_view_goes_back_to_its_place_and_brings_back_what_was_hidden_with_it() {
    let mut stage = open([1280.0, 800.0]);
    click(&mut stage, ON_CHAIN, 1, Modifiers::NONE);
    click(&mut stage, ON_CHAIN, 1, Modifiers::NONE);
    assert!(!stage.shows("Zurück an den eigenen Platz"));
    stage.press(Key::ArrowUp);
    stage.click("Zurück an den eigenen Platz");
    let front = json!({"drawing": 1, "things": ["front"]});
    assert_eq!(stage.last(), ("drawing.reset", front.clone()));

    // What is hidden is not chosen any more, and its list names the view and not everything on it.
    stage.press(Key::Delete);
    assert_eq!(stage.last(), ("drawing.hide", front));
    assert!(is_head(&stage, "Wand Süd"));
    assert!(stage.shows("Wieder zeigen: Vorderansicht"));
    assert!(!stage.shows("Stiel 1") && !stage.shows("Maßkette unten"));
    // It is at the end of the properties, where one has to scroll.
    let all = stage.harness.get_by_label("Alles wieder zeigen");
    all.click_accesskit();
    stage.run();
    assert_eq!(stage.last(), ("drawing.show", json!({"drawing": 1})));
    click(&mut stage, ON_VALUE, 1, Modifiers::NONE);
    stage.press(Key::Delete);
    assert!(stage.shows("Wieder zeigen: Maß 2.000 · Vorderansicht"));
}

#[test]
fn another_plan_with_the_same_number_is_not_seen_as_the_one_before() {
    // Undone and drawn anew, and another drawing opened by somebody else than the window.
    for is_undone in [true, false] {
        let mut stage = open([1280.0, 800.0]);
        stage.write("plankopie name=Zweiter\n");
        let plan = stage.window().open_plan();
        let from = at(&stage, ON_NOTHING);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Middle,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let to = from + vec2(90.0, 60.0);
        for event in [
            button(from, true),
            Event::PointerMoved(to),
            button(to, false),
        ] {
            events(&mut stage, Modifiers::NONE, vec![event]);
        }
        click(&mut stage, ON_CHAIN, 1, Modifiers::NONE);
        assert!(!is_head(&stage, "Maßkette unten"));
        if is_undone {
            stage.press_with(Modifiers::COMMAND, Key::Z);
            go_to(&mut stage, "Wand Süd");
            stage.write("plankopie name=Dritter\n");
        } else {
            let anew = json!({"discard": true});
            stage.host().session.execute("file.new", &anew).unwrap();
            stage.run();
            assert_eq!(stage.window().open_plan(), None);
            go_to(&mut stage, "Zweiter");
        }
        assert_eq!(stage.window().open_plan(), plan);
        click(&mut stage, ON_CHAIN, 1, Modifiers::NONE);
        assert!(is_head(&stage, "Maßkette unten"), "{is_undone}");
    }
}

#[test]
fn delete_on_paper_never_takes_the_chosen_studs() {
    for route in ["line", "button", "search", "key"] {
        for picked in [false, true] {
            let mut stage = open([1280.0, 800.0]);
            let mut selected = vec![1, 2];
            if route == "button" && !picked {
                // The reported click took 61 parts: the two studs plus 59 copies here.
                stage.host().run(
                    "modify.copy",
                    &json!({"elements":[1], "by":[0,100,0], "count":59}),
                );
                selected.extend(3..=61);
            }
            stage.host().select(&selected);
            stage.run();
            if picked {
                click(&mut stage, ON_CHAIN, 1, Modifiers::NONE);
            }
            let before = stage.commands().len();
            match route {
                "line" => stage.write("löschen\n"),
                "button" => stage.click("Löschen"),
                "search" => stage.strike("Ctrl+Space").write("löschen\n"),
                _ => stage.press(Key::Delete),
            };
            assert_eq!(stage.window().open_plan(), Some(1), "{route}, {picked}");
            assert_eq!(stage.host().selection(), selected);
            // Only the one chain can go. A miss must not even send a command.
            assert_eq!(stage.commands().len(), before + usize::from(picked));
            if picked {
                assert_eq!(
                    stage.last(),
                    ("drawing.hide", json!({"drawing":1,"things":[CHAIN]}))
                );
            } else {
                assert!(
                    stage.shows("Klick zuerst auf dem Plan an, was gemeint ist."),
                    "{route}"
                );
            }
        }
    }
}

#[test]
fn the_plan_needs_named_targets_for_model_changes() {
    let mut stage = open([1280.0, 800.0]);
    stage.host().select(&[1, 2]);
    let before = stage.commands().len();
    for line in [
        "schieben x 100",
        "kopieren",
        "drehen",
        "feldwert",
        "löschen auswahl",
        "löschen alles",
        "schieben alle x 100",
    ] {
        stage.write(&format!("{line}\n"));
        assert!(stage.shows("Das geht im Modell"), "{line}");
        stage.press(Key::Escape);
        assert_eq!(stage.window().open_plan(), Some(1));
        assert_eq!(stage.commands().len(), before);
    }
    click(&mut stage, ON_CHAIN, 1, Modifiers::NONE);
    // Even on a selected chain, "all" means neither the model nor the chain.
    stage.host().select(&[]);
    for line in ["löschen alle", "delete all", "löschen elements=alle"] {
        stage.write(&format!("{line}\n"));
        assert!(stage.shows("Das geht im Modell"), "{line}");
        stage.press(Key::Escape);
        assert_eq!(stage.window().open_plan(), Some(1));
        assert_eq!(stage.commands().len(), before);
    }
    stage.host().select(&[1, 2]);
    stage.write("löschen #1\n");
    assert_eq!(stage.window().open_plan(), None);
    assert_eq!(stage.host().selection(), [2]);
}

#[test]
fn search_cannot_delete_a_hidden_aid_or_joint() {
    for word in ["hilfeweg", "Verbindung lösen"] {
        let mut host = Host::truss();
        host.plans.add("Papier");
        host.run("aid.line", &json!({"from":[0,0,0],"to":[0,900,0]}));
        let mut stage = Stage::new(host);
        let scene = stage.harness.state_mut();
        if word == "hilfeweg" {
            scene
                .window
                .choose_aids(&mut scene.host, &[1], Choose::Only);
        } else {
            scene.window.show_joint(&mut scene.host, 3);
        }
        stage.run();
        let marks = stage.window().marks();
        assert_ne!(marks, Marks::default());
        go_to(&mut stage, "Papier");
        let before = stage.commands().len();
        stage.strike("Ctrl+Space").write(&format!("{word}\n"));
        assert!(stage.shows("Das geht im Modell"), "{word}");
        assert_eq!(stage.window().open_plan(), Some(1));
        assert_eq!(stage.commands().len(), before);
        assert_eq!(stage.window().marks(), marks);
    }
}

#[test]
fn a_construction_number_or_corners_are_enough_from_a_plan() {
    for (setup, line, id) in [
        (
            "wand 0;0 6000;0",
            "wandelemente wall=1 longest=3000",
            "wall.divide",
        ),
        (
            "wand 0;0 6000;0",
            "ständerwerk wall=1 spacing=500",
            "wall.frame",
        ),
        (
            "fachwerk 0;0 4400;0",
            "fachwerköffnung timberwall=1 position=1200",
            "timberwall.opening",
        ),
        (
            "balken 0;0 x3000 100x180",
            "carport 0;0 6000;5000",
            "canopy.create",
        ),
    ] {
        let mut host = Host::default();
        host.plans.add("Papier");
        let mut stage = Stage::new(host);
        stage.write(&format!("{setup}\n"));
        stage.host().select(&[1]);
        go_to(&mut stage, "Papier");
        stage.write(&format!("{line}\n"));
        assert_eq!(stage.last().0, id, "{line}");
        assert_eq!(stage.window().open_plan(), None);
    }
}

#[test]
fn commands_know_the_open_plan_and_the_model_is_never_changed_unseen() {
    let mut stage = open([1280.0, 800.0]);
    stage.write("plankopie name=Zweiter\n");
    let copied = json!({"drawing": 1, "name": "Zweiter"});
    assert_eq!(stage.last(), ("drawing.copy", copied));
    go_to(&mut stage, "Wand Süd");
    // Nothing is chosen, so there is nothing to hide, and nobody is asked for a key.
    let before = stage.commands().len();
    stage.write("implanausblenden\n");
    assert_eq!(stage.commands().len(), before);
    assert!(stage.shows("Klick zuerst auf dem Plan an, was gemeint ist."));
    stage.press(Key::Escape);
    click(&mut stage, ON_VALUE, 1, Modifiers::NONE);
    stage.write("implanausblenden\n");
    let hidden = json!({"drawing": 1, "things": [VALUE]});
    assert_eq!(stage.last(), ("drawing.hide", hidden));

    // Somebody who names other plans gets those, and nothing that is chosen here.
    click(&mut stage, ON_CHAIN, 1, Modifiers::NONE);
    stage.write("plandrucken C:/plan.pdf drawings=2\n");
    let printed = json!({"path": "C:/plan.pdf", "drawings": ["2"]});
    let (id, mut params) = stage.last();
    // The answer of nobody.
    params.as_object_mut().unwrap().remove("all");
    assert_eq!((id, params), ("drawing.print", printed));
    stage.write("implanzeigen drawing=2\n");
    assert_eq!(stage.last(), ("drawing.show", json!({"drawing": 2})));

    // Keys can be typed, and a number is none. The chain is still chosen.
    for (line, things) in [
        ("implanschieben front/name 5 -10\n", NAME),
        ("implanschieben 5 -10\n", CHAIN),
    ] {
        stage.write(line);
        let moved = json!({"drawing": 1, "things": [things], "right": 5.0, "up": -10.0});
        assert_eq!(stage.last(), ("drawing.move", moved), "{line}");
    }
    // The whole plan is set up, whatever is chosen on it.
    for line in [
        "planeinstellen scale=10\n",
        "planeinstellen fasteners=none\n",
    ] {
        stage.write(line);
        let (id, params) = stage.last();
        assert_eq!(
            (id, &params["drawing"]),
            ("drawing.edit", &json!(1)),
            "{line}"
        );
        assert!(params["things"].is_null(), "{line}: {params}");
    }

    // Moving on paper has its own word.
    stage.host().select(&[1]);
    let before = stage.commands().len();
    stage.write("schieben\n");
    assert!(stage.shows("Auf dem Plan: „implanschieben“"));
    stage.press(Key::Escape);
    stage.strike("5");
    assert_eq!(stage.commands().len(), before);
    assert_eq!(stage.window().open_plan(), Some(1));

    // Keys for the model do nothing here: the parts stay chosen as they are, and so does the way they are seen.
    click(&mut stage, ON_NOTHING, 1, Modifiers::NONE);
    let before = stage.commands().len();
    let invoked = stage.harness.state().invoked.len();
    for key in ["Ctrl+A", "Delete", "F8", "Home", "5"] {
        stage.strike(key);
    }
    assert!(stage.shows("Das gehört zum Modell: erst „modell“."));
    assert_eq!(stage.commands().len(), before);
    assert_eq!(stage.harness.state().invoked.len(), invoked);
    assert_eq!(stage.host().selection(), [1]);
    assert_eq!(stage.window().open_plan(), Some(1));

    // A new plan takes what is chosen in the model, and says so as nobody sees it.
    stage.write("planzeichnen name=Teile\n");
    assert!(stage.shows("Plan aus dem einen Teil, das im Modell gewählt ist."));

    // A command that draws or changes parts goes to the model first.
    for line in ["nummern\n", "balken\n"] {
        go_to(&mut stage, "Wand Süd");
        stage.write(line);
        assert_eq!(stage.window().open_plan(), None, "{line}");
    }
}

#[test]
fn the_old_picture_stays_while_a_new_one_is_worked_out_and_says_what_is_wrong() {
    let mut stage = open([1280.0, 800.0]);
    click(&mut stage, ON_VALUE, 1, Modifiers::NONE);
    stage.host().plans.is_working = true;
    stage.press(Key::Delete);
    assert!(stage.window().is_drawing());
    // It is still there to be clicked, and nothing waits.
    click(&mut stage, ON_CHAIN, 1, Modifiers::NONE);
    stage.press(Key::ArrowDown);
    assert_eq!(stage.last().1["things"], json!([CHAIN]));
    stage.host().plans.is_working = false;
    stage.run();
    stage.press(Key::Escape);
    // What is hidden stands in the properties of the plan and comes back from there.
    let back = "Wieder zeigen: Maß 2.000 · Vorderansicht";
    stage.harness.get_by_label(back).scroll_to_me();
    stage.run();
    stage.click(back);
    let shown = json!({"drawing": 1, "things": [VALUE]});
    assert_eq!(stage.last(), ("drawing.show", shown));

    let note = |text| Message::new(text, text);
    stage.host().plans.notices = vec![note("Ein Teil fehlt."), note("Noch etwas.")];
    stage.host().plans.refused = Some(note("Der Schnitt trifft nichts."));
    // The paper stays where it is.
    click(&mut stage, ON_CHAIN, 1, Modifiers::NONE);
    stage.click("Hinweise zu diesem Plan (3): Der Schnitt trifft nichts.");
    // A click on the notes is none on the paper below them, where nothing is.
    let note = stage.harness.get_by_label("Noch etwas.").rect().center();
    let none = Modifiers::NONE;
    let once = [button(note, true, none), button(note, false, none)];
    events(&mut stage, none, vec![Event::PointerMoved(note)]);
    events(&mut stage, none, once.to_vec());
    assert_eq!(hidden(&mut stage), json!([CHAIN]));
}

/// The numbers of a point or a direction, rounded, as a place on the screen is no exact one.
fn numbers(params: &Value, name: &str) -> Vec<f64> {
    let own = params[name].as_array().into_iter().flatten();
    let own = own.filter_map(Value::as_f64);
    own.map(|own| own.round() + 0.0).collect()
}

/// The view is at 1:20 with the origin of the model at (100, 100): (150, 145) is x = 1000, z = 900.
#[test]
fn a_section_a_detail_and_a_piece_are_drawn_in_a_view() {
    let mut stage = open([1280.0, 800.0]);
    let zoom = zoom(&stage);
    let none = Modifiers::NONE;
    // Not quite plumb, and that is what it gets. Then a click says where one looks: to the right, so the viewer is
    // at the left, and the other way round.
    // The second line begins above the wall and everything that belongs to it, and ends below the wall.
    for (side, toward, from, down, middle) in [
        (170.0, [-1.0, 0.0, 0.0], 145.0, 40.0, 500.0),
        (130.0, [1.0, 0.0, 0.0], 170.0, 80.0, 600.0),
    ] {
        take_above(&mut stage, "Schnitt");
        pull(&mut stage, [150.0, from], vec2(1.0, down) * zoom, none);
        let before = stage.commands().len();
        click(&mut stage, [side, 120.0], 1, none);
        assert_eq!(stage.commands().len(), before + 1);
        let (id, params) = stage.last();
        assert_eq!(
            (id, &params["view"]),
            ("drawing.view_add", &json!("section"))
        );
        assert_eq!(
            (&params["of"], &params["drawing"]),
            (&json!("front"), &json!(1))
        );
        // Its middle: half way from 900 to 100, or from 1400 to -200.
        assert_eq!(numbers(&params, "at"), [1000.0, 0.0, middle]);
        assert_eq!(numbers(&params, "toward"), toward);
    }

    // The first corner catches at that of the stud, (100, 100), and goes 1 mm past it, 20 mm in the model.
    take_above(&mut stage, "Detail");
    pull(&mut stage, [100.5, 101.0], vec2(24.5, -14.0) * zoom, none);
    let (id, params) = stage.last();
    assert_eq!(
        (id, &params["view"]),
        ("drawing.view_add", &json!("detail"))
    );
    assert_eq!(numbers(&params, "from"), [-20.0, 0.0, -20.0]);
    assert_eq!(numbers(&params, "to"), [500.0, 0.0, 300.0]);

    // Two clicks do the same as pulling.
    take_above(&mut stage, "Ausschnitt");
    click(&mut stage, [120.0, 110.0], 1, none);
    click(&mut stage, [180.0, 140.0], 1, none);
    let (id, params) = stage.last();
    assert_eq!(
        (id, &params["view"]),
        ("drawing.view_edit", &json!("front"))
    );
    assert_eq!(numbers(&params, "from"), [400.0, 0.0, 200.0]);
    assert_eq!(numbers(&params, "to"), [1600.0, 0.0, 800.0]);

    // Beside every view nothing begins, and after Esc a click chooses again.
    let before = stage.commands().len();
    take_above(&mut stage, "Ausschnitt");
    pull(&mut stage, ON_NOTHING, vec2(60.0, 30.0), none);
    assert!(stage.shows("Fang in einer Ansicht des Plans an; eine Isometrie geht dafür nicht."));
    stage.press(Key::Escape);
    click(&mut stage, IN_STUD, 1, none);
    assert!(is_head(&stage, "Stiel 1"));
    assert_eq!(stage.commands().len(), before);
}

/// Eight quarter-second frames. A move out and back must still cancel the click.
fn hold(stage: &mut Stage, at: Pos2, drag: bool) {
    let events = &mut stage.harness.input_mut().events;
    events.extend([Event::PointerMoved(at), button(at, true, Modifiers::NONE)]);
    for frame in 0..8 {
        if drag && frame == 1 {
            stage
                .harness
                .event(Event::PointerMoved(at + vec2(16.0, 0.0)));
        } else if drag && frame == 2 {
            stage.harness.event(Event::PointerMoved(at));
        }
        stage.harness.step();
    }
}

fn release(stage: &mut Stage, at: Pos2) {
    stage.harness.event(button(at, false, Modifiers::NONE));
    stage.run();
}

/// The button can take keyboard focus and the row cannot. Both act once, on release.
#[test]
fn a_button_takes_a_held_click_but_not_a_drag() {
    let mut host = Host::with_plan();
    let note = "Ohne automatische Maßketten gezeichnet, weil schräg zu den anderen: Wand 1.";
    host.plans.notices = vec![Message::new(note, note); 2];
    let mut plan = Stage::with(host, Settings::default(), [1280.0, 720.0], 1.0);
    go_to(&mut plan, "Wand Süd");

    let mut parts = Stage::with(Host::truss(), Settings::default(), [1456.0, 750.0], 1.25);
    parts.press(Key::F4);

    let count = plan.commands().len();
    for (stage, role, label) in [
        (&mut plan, Role::Button, "Bemaßen"),
        (&mut parts, Role::Row, "#3 Sparren rechts"),
    ] {
        let before = stage.commands().len();
        let at = stage
            .harness
            .get_by_role_and_label(role, label)
            .rect()
            .center();
        hold(stage, at, true);
        release(stage, at);
        hold(stage, at, false);
        assert_eq!(stage.commands().len(), before);
        assert!(stage.shows(label));
        release(stage, at);
    }
    assert_eq!(plan.commands().len(), count + 1);
    assert_eq!(plan.last(), ("drawing.measure", json!({"drawing": 1})));
    assert_eq!(parts.host().selection(), [3]);
}

/// The same hold over the paper must still start a drag, even just after a held button.
#[test]
fn a_held_press_on_the_paper_still_drags() {
    let mut stage = open([1280.0, 800.0]);
    let above = stage.harness.get_by_label("Bemaßen").rect().center();
    hold(&mut stage, above, false);
    release(&mut stage, above);
    let count = stage.commands().len();
    let stud = at(&stage, IN_STUD);
    hold(&mut stage, stud, false);
    assert!(stage.harness.ctx.dragged_id().is_some());
    stage.press(Key::Escape);
    release(&mut stage, stud);
    assert!(!is_head(&stage, "Stiel 1"));
    assert_eq!(stage.commands().len(), count);
}

/// The word above the paper is for the whole plan, a right click for the view under it, and beside a view it offers
/// nothing.
#[test]
fn a_view_is_dimensioned_by_the_word_above_it_or_by_a_right_click() {
    let mut stage = open([1280.0, 800.0]);
    take_above(&mut stage, "Bemaßen");
    let wanted = ("drawing.measure", json!({"drawing": 1}));
    assert_eq!(stage.last(), wanted);
    let count = stage.commands().len();
    for (place, is_view) in [(ON_NOTHING, false), (IN_STUD, true)] {
        let at = at(&stage, place);
        let press = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let once = vec![Event::PointerMoved(at), press(true), press(false)];
        events(&mut stage, Modifiers::NONE, once);
        let words = stage.harness.query_all_by_label("Bemaßen");
        let below = words
            .map(|own| own.rect())
            .max_by(|a, b| a.top().total_cmp(&b.top()));
        let below = below.unwrap();
        assert_eq!(below.top() > at.y - 1.0, is_view, "{below:?} {at:?}");
        if is_view {
            let entry = below.center();
            let none = Modifiers::NONE;
            let once = [button(entry, true, none), button(entry, false, none)];
            events(&mut stage, none, vec![Event::PointerMoved(entry)]);
            events(&mut stage, none, once.to_vec());
        }
    }
    assert_eq!(stage.commands().len(), count + 1);
    let wanted = json!({"drawing": 1, "view": "front"});
    assert_eq!(stage.last(), ("drawing.measure", wanted));
}

#[test]
fn the_edges_of_the_chosen_view_can_be_pulled() {
    let mut stage = open([1280.0, 800.0]);
    let none = Modifiers::NONE;
    click(&mut stage, IN_STUD, 1, none);
    click(&mut stage, IN_STUD, 1, none);
    assert!(is_head(&stage, "Vorderansicht"));
    // The right edge from 200 to 150. The other sides get 1 mm on the paper more, 20 mm in the model, so that the parts
    // are whole there.
    let way = vec2(-50.0, 0.0) * zoom(&stage);
    pull(&mut stage, [200.0, 125.0], way, none);
    let (id, params) = stage.last();
    assert_eq!(
        (id, &params["view"]),
        ("drawing.view_edit", &json!("front"))
    );
    assert_eq!(numbers(&params, "from"), [-20.0, 0.0, -20.0]);
    assert_eq!(numbers(&params, "to"), [1000.0, 0.0, 1020.0]);
}

#[test]
fn a_new_view_is_chosen_and_stays_in_line_until_it_is_pulled_hard() {
    let mut stage = open([1280.0, 800.0]);
    let none = Modifiers::NONE;
    stage.click("Ansichten des Plans");
    stage.click("Von oben");
    let asked = json!({"drawing": 1, "view": "top"});
    assert_eq!(stage.last(), ("drawing.view_add", asked));
    assert!(is_head(&stage, "Draufsicht"));

    // It stands plumb under the front, so to the right it is held for 28 points, and down it goes freely.
    let before = stage.commands().len();
    let from = [140.0, 30.0];
    pull(&mut stage, from, vec2(20.0, 0.0), none);
    assert_eq!(stage.commands().len(), before);
    let zoom = zoom(&stage);
    pull(&mut stage, from, vec2(20.0, 10.0 * zoom), Modifiers::ALT);
    let mut moved = json!({"drawing": 1, "things": ["top"], "right": 0.0, "up": -10.0});
    assert_eq!(stage.last(), ("drawing.move", moved.clone()));
    stage.press_with(Modifiers::COMMAND, Key::Z);
    pull(&mut stage, from, vec2(30.0, 10.0) * zoom, Modifiers::ALT);
    moved["right"] = json!(30.0);
    moved["in_line"] = json!(false);
    assert_eq!(stage.last(), ("drawing.move", moved));
}

/// The view from above is 10 mm high, so that its middle is nearer to the handles on its long sides than a hand can point.
#[test]
fn the_middle_of_a_narrow_view_moves_it() {
    let mut stage = open([900.0, 560.0]);
    let zoom = zoom(&stage);
    assert!(5.0 * zoom < 7.0, "{zoom}");
    stage.write("planansicht oben\n");
    assert_eq!(
        stage.last(),
        ("drawing.view_add", json!({"drawing": 1, "view": "top"}))
    );
    assert!(is_head(&stage, "Draufsicht"));
    let way = vec2(0.0, 10.0) * zoom;
    pull(&mut stage, [150.0, 35.0], way, Modifiers::ALT);
    let moved = json!({"drawing": 1, "things": ["top"], "right": 0.0, "up": -10.0});
    assert_eq!(stage.last(), ("drawing.move", moved));
}

#[test]
fn the_properties_set_up_the_chosen_view_and_leave_out_the_chosen_part() {
    let mut stage = open([1280.0, 800.0]);
    let none = Modifiers::NONE;
    click(&mut stage, IN_STUD, 1, none);
    click(&mut stage, IN_STUD, 1, none);
    choose_in_box(&mut stage, "Maße: alle", "keine");
    let set = json!({"drawing": 1, "view": "front", "dimensions": "none"});
    assert_eq!(stage.last(), ("drawing.view_edit", set));
    find(&mut stage, "Nummern");
    let set = json!({"drawing": 1, "view": "front", "numbers": true});
    assert_eq!(stage.last(), ("drawing.view_edit", set));
    // What is typed is meant for the view that is chosen.
    stage.write(
        "planansichteinstellen maßstab=10
",
    );
    let set = json!({"drawing": 1, "view": "front", "scale": 10.0});
    assert_eq!(stage.last(), ("drawing.view_edit", set));
    find(&mut stage, "Vom Plan nehmen");
    let gone = json!({"drawing": 1, "view": "front"});
    assert_eq!(stage.last(), ("drawing.view_delete", gone));
    click(&mut stage, IN_STUD, 1, none);
    stage.click("In dieser Ansicht weglassen");
    let out = json!({"drawing": 1, "view": "front", "parts": "hide", "elements": [1]});
    assert_eq!(stage.last(), ("drawing.view_edit", out));
}

/// Numbers that were read from the screen, to a millimetre of the model.
fn is_near(point: &Value, wanted: [f64; 3]) -> bool {
    let mut both = wanted.iter().enumerate();
    both.all(|(axis, wanted)| {
        point[axis]
            .as_f64()
            .is_some_and(|at| (at - wanted).abs() < 1.0)
    })
}

#[test]
fn a_dimension_is_put_there_by_clicks_and_changed_where_it_stands() {
    // The command goes to a plan by itself, and says so if there is none.
    let mut empty = Stage::new(Host::default());
    empty.write("implanbemaßen\n");
    assert!(empty.shows("In dieser Zeichnung ist noch kein Plan."));
    let size = [1280.0, 800.0];
    let mut stage = Stage::with(Host::with_plan(), Settings::default(), size, 1.0);
    stage.write("implanbemaßen\n");
    assert_eq!(stage.window().open_plan(), Some(1));

    // Beside all views there is nothing to measure.
    let before = stage.commands().len();
    click(&mut stage, [350.0, 200.0], 1, Modifiers::NONE);
    assert!(stage.shows("Klick in eine Ansicht des Plans."));
    // Half a millimetre beside the corners of the studs it catches at them. At 1:20 they are 1920 and 2000 from the
    // first one, and the top of a stud 1000 above it.
    // Before the click it says what it caught.
    let is_named = |stage: &mut Stage, place: [f32; 2]| {
        stage.harness.hover_at(at(stage, place));
        stage.run();
        let shapes = &stage.harness.output().shapes;
        shapes.iter().any(|own| {
            matches!(&own.shape, egui::Shape::Text(text) if text.galley.text() == "Ständer 1")
        })
    };
    assert!(is_named(&mut stage, [100.5, 100.4]));
    assert!(!is_named(&mut stage, [150.0, 125.0]));
    click(&mut stage, [100.5, 100.4], 1, Modifiers::NONE);
    let points = stage.question();
    stage.press(Key::Enter);
    assert_eq!(stage.question(), points);
    assert!(
        stage
            .window()
            .trouble()
            .unwrap()
            .de
            .contains("zweiten Punkt")
    );
    for place in [[196.5, 99.6], [200.4, 150.4]] {
        click(&mut stage, place, 1, Modifiers::NONE);
    }
    assert_eq!(stage.commands().len(), before);
    stage.press(Key::Enter);
    // The line lies where the click is: 20 mm below the view are 400 in the model.
    click(&mut stage, [150.0, 80.0], 1, Modifiers::NONE);
    let (id, mut params) = stage.last();
    assert_eq!(id, "drawing.dimension");
    assert!(is_near(&params["through"], [1000.0, 0.0, -400.0]));
    params.as_object_mut().unwrap().remove("through");
    let points = [[0.0, 0.0, 0.0], [1920.0, 0.0, 0.0], [2000.0, 0.0, 1000.0]];
    let wanted = json!({"drawing": 1, "view": "front", "points": points});
    assert_eq!(params, wanted);

    // Chosen, it shows its values and its points. The third one goes from the right edge to the left one, 4 mm.
    click(&mut stage, [130.0, 80.0], 1, Modifiers::NONE);
    let of_own = |name: &str, value: Value| json!({"drawing": 1, "things": ["own/1"], name: value});
    stage.field("Davor").focus();
    stage.run();
    stage.write("OK\n");
    assert_eq!(stage.last(), ("drawing.set", of_own("before", json!("OK"))));
    let way = vec2(-4.0, 0.0) * zoom(&stage);
    pull(&mut stage, [200.0, 150.0], way, Modifiers::NONE);
    let mut wanted = of_own("point", json!(3));
    wanted["to"] = json!([1920.0, 0.0, 1000.0]);
    assert_eq!(stage.last(), ("drawing.set", wanted));
    // What somebody put there does not hide, it goes.
    stage.press(Key::Delete);
    let gone = json!({"drawing": 1, "things": ["own/1"]});
    assert_eq!(stage.last(), ("drawing.remove", gone));
}

/// The word for the model means the plan while one is open. Points belong to the plan as it was when they were clicked:
/// a point is no longer where it was after an undo, and Esc takes them all back before it ends the command.
#[test]
fn points_that_were_clicked_go_with_esc_and_with_the_plan_they_were_clicked_on() {
    let mut stage = open([1280.0, 800.0]);
    // The first point is taken back, so the dimension goes only between the two others.
    stage.write("maß\n");
    click(&mut stage, [100.0, 100.0], 1, Modifiers::NONE);
    stage.press(Key::Escape);
    for place in [[196.0, 100.0], [200.0, 150.0]] {
        click(&mut stage, place, 1, Modifiers::NONE);
    }
    stage.press(Key::Enter);
    click(&mut stage, [150.0, 80.0], 1, Modifiers::NONE);
    let (id, params) = stage.last();
    let points = json!([[1920.0, 0.0, 0.0], [2000.0, 0.0, 1000.0]]);
    assert_eq!((id, &params["points"]), ("drawing.dimension", &points));

    // Two points of before the change would do for a dimension. An agent undoes the last stud meanwhile.
    let before = stage.commands().len();
    stage.write("maß\n");
    for place in [[100.0, 100.0], [196.0, 100.0]] {
        click(&mut stage, place, 1, Modifiers::NONE);
    }
    stage.host().run("edit.undo", &json!({}));
    stage.run();
    assert!(stage.shows("die angeklickten Punkte gelten nicht mehr"));
    stage.press(Key::Enter);
    click(&mut stage, [150.0, 80.0], 1, Modifiers::NONE);
    assert!(!stage.commands()[before..].contains(&"drawing.dimension"));
}

#[test]
fn places_go_out_of_a_chain_of_the_program_until_esc() {
    let mut stage = open([1280.0, 800.0]);
    for word in ["implankette", "stellenweg", "stelle"] {
        stage.write(&format!("{word}\n"));
        assert!(
            stage.shows("Klick zuerst auf dem Plan die Maßkette an"),
            "{word}"
        );
    }
    // Who clicks one of its numbers means the chain.
    click(&mut stage, ON_VALUE, 1, Modifiers::NONE);
    stage.write("stellenweg\n");
    let change = |stage: &mut Stage, place: [f32; 2], name: &str, at: [f64; 3]| {
        click(stage, place, 1, Modifiers::NONE);
        let wanted = json!({"drawing": 1, "chain": CHAIN, name: [at]});
        assert_eq!(stage.last(), ("drawing.chain", wanted));
    };
    // The number is gone with the first place, and the next one is still caught on the line of the chain.
    change(&mut stage, [196.4, 100.0], "drop", [1920.0, 0.0, 0.0]);
    change(&mut stage, [100.3, 90.0], "drop", [0.0, 0.0, -200.0]);
    let before = stage.commands().len();
    click(&mut stage, ON_NOTHING, 1, Modifiers::NONE);
    assert_eq!(stage.commands().len(), before);
    assert!(stage.shows("Hier hat die Maßkette keine Stelle"));
    // Now a click chooses again, and the chain is chosen.
    stage.press(Key::Escape);
    assert_eq!(hidden(&mut stage), json!([CHAIN]));
    // The word does both: a place that the chain has goes, and another one comes.
    stage.write("implankette\n");
    change(&mut stage, [200.3, 90.0], "drop", [2000.0, 0.0, -200.0]);
    change(&mut stage, [196.4, 100.0], "add", [1920.0, 0.0, 0.0]);
}

/// The ways of a plan to show its fasteners stand in sight when nothing is chosen, and the words for them mean the plan
/// while one is open.
#[test]
fn how_a_plan_shows_its_fasteners_is_found_beside_it_and_by_its_words() {
    let mut stage = open([1500.0, 950.0]);
    for (list, entry, name, value) in [
        ("Darstellung: Zeichen", "Wahre Form", "fasteners", "true"),
        ("Abstände: Keine", "Gruppen", "fasteners_measured", "groups"),
        ("Beplankung: Aus", "Reihen", "sheathing", "rows"),
    ] {
        choose_in_box(&mut stage, list, entry);
        assert_eq!(
            stage.last(),
            ("drawing.edit", json!({"drawing": 1, name: value}))
        );
    }
    for word in ["verbindungsmittel", "bolzen", "beschriftung"] {
        stage.write(&format!("{word}\n"));
        // What the word is about is asked for first, and Enter without a value ends it.
        stage.write("zeichen\n\n");
        let (id, params) = stage.last();
        assert_eq!(
            (id, &params["fasteners"]),
            ("drawing.edit", &json!("symbol")),
            "{word}"
        );
        stage.write("planeinstellen verbindungsmittel=aus abstände=jedes\n");
        let (id, params) = stage.last();
        let said = (&params["fasteners"], &params["fasteners_measured"]);
        assert_eq!(id, "drawing.edit");
        assert_eq!(said, (&json!("none"), &json!("each")));
    }
    stage.write("abstand\ngruppen\n\n");
    let (id, params) = stage.last();
    let wanted = ("drawing.edit", &json!("groups"));
    assert_eq!((id, &params["fasteners_measured"]), wanted);
    // With a value for it the word is the plan too, and with anything else it is what it always was.
    for (line, name, value) in [
        ("verbindungsmittel aus", "fasteners", "none"),
        ("verbindungsmittel echt", "fasteners", "true"),
        ("bolzen zeichen", "fasteners", "symbol"),
        ("abstand keine", "fasteners_measured", "no"),
        ("abstand gruppen", "fasteners_measured", "groups"),
        ("abstand jedes", "fasteners_measured", "each"),
    ] {
        stage.write(&format!("{line}\n"));
        assert_eq!(
            stage.last(),
            ("drawing.edit", json!({"drawing": 1, name: value})),
            "{line}"
        );
    }
    stage.write("abstand 0;0;60 625;0;60 through=900;0;-400\n");
    let (id, params) = stage.last();
    let points = json!([[0.0, 0.0, 60.0], [625.0, 0.0, 60.0]]);
    assert_eq!((id, &params["points"]), ("drawing.dimension", &points));
    // This one leaves the plan.
    stage.write("bolzen 1000;-50;100 y durchmesser=16\n");
    let (id, params) = stage.last();
    let said = (&params["start"], &params["diameter"]);
    assert_eq!(id, "fastener.create");
    assert_eq!(said, (&json!([1000.0, -50.0, 100.0]), &json!(16.0)));
}

/// The last command with its points and places to the millimetre.
#[allow(clippy::unwrap_used)]
fn rounded(stage: &Stage) -> (&str, Value) {
    fn round(value: &mut Value) {
        match value {
            Value::Array(all) => all.iter_mut().for_each(round),
            Value::Number(own) => *value = json!(own.as_f64().unwrap().round() + 0.0),
            _ => {}
        }
    }
    let (id, mut params) = stage.last();
    let all = params.as_object_mut().unwrap().iter_mut();
    all.filter(|(name, _)| *name != "drawing")
        .for_each(|(_, value)| round(value));
    (id, params)
}

#[test]
fn what_is_drawn_belongs_to_the_view_or_to_the_sheet_where_it_begins() {
    let mut stage = open([1280.0, 800.0]);
    let none = Modifiers::NONE;
    // At 1:20 the foot of the second stud is 96 mm from that of the first one, 1920 in the model. Half a millimetre
    // beside them the clicks catch at both. A double click ends the line and adds no point.
    begin(&mut stage, "Pfeil");
    assert_eq!(
        tool(&stage, "Pfeil").accesskit_node().toggled(),
        Some(Toggled::True)
    );
    click(&mut stage, [100.4, 100.3], 1, none);
    click(&mut stage, [196.4, 99.7], 1, none);
    // Free places go to whole millimetres of the paper from the one before: 14 to the right and 20 up.
    click(&mut stage, [210.2, 119.9], 2, none);
    let points = json!([[0.0, 0.0, 0.0], [1920.0, 0.0, 0.0], [2200.0, 0.0, 400.0]]);
    let wanted = json!({"drawing": 1, "view": "front", "points": points, "arrows": "end"});
    assert_eq!(rounded(&stage), ("drawing.line", wanted));
    // What was just drawn is chosen, and its kind of line changes there.
    assert!(is_head(&stage, "line"));
    assert_eq!(
        tool(&stage, "Pfeil").accesskit_node().toggled(),
        Some(Toggled::False)
    );
    // Enter draws the next one, which is an arrow again.
    stage.press(Key::Enter);
    click(&mut stage, [250.0, 240.0], 1, none);
    click(&mut stage, [280.0, 240.0], 2, none);
    let (id, params) = stage.last();
    assert_eq!((id, &params["arrows"]), ("drawing.line", &json!("end")));

    // Beside all views the same button draws on the sheet, in millimetres of the paper; back at its first point the
    // outline is closed and done.
    begin(&mut stage, "Linie");
    for place in [
        [250.0, 200.0],
        [280.0, 200.0],
        [280.0, 220.0],
        [250.4, 200.3],
    ] {
        click(&mut stage, place, 1, none);
    }
    let (id, params) = rounded(&stage);
    assert_eq!(
        (id, &params["on"], &params["closed"]),
        ("drawing.line", &json!("sheet"), &json!(true))
    );
    let [first, second, third] = [0, 1, 2].map(|index| params["points"][index].clone());
    let way = |from: &Value, to: &Value| {
        [0, 1].map(|axis| to[axis].as_f64().unwrap() - from[axis].as_f64().unwrap())
    };
    assert_eq!(
        (way(&first, &second), way(&second, &third)),
        ([30.0, 0.0], [0.0, 20.0])
    );

    // A typed length goes towards the pointer on the plan, whatever the program says about the one in the model.
    begin(&mut stage, "Linie");
    click(&mut stage, [250.0, 180.0], 1, none);
    let beside = at(&stage, [290.0, 180.0]);
    events(&mut stage, none, vec![Event::PointerMoved(beside)]);
    stage.window().set_pointer(None);
    stage.write("25");
    stage.press(Key::Enter);
    let run = stage.window().running();
    assert!(run.is_some(), "{} {:?}", stage.question(), stage.last());
    let run = run.map(|run| (run.params, stage.line()));
    stage.window().set_pointer(None);
    stage.press(Key::Enter);
    let (id, params) = rounded(&stage);
    let [first, second] = [0, 1].map(|index| params["points"][index].clone());
    let found = (id, way(&first, &second));
    assert_eq!(found, ("drawing.line", [25.0, 0.0]), "{run:?}");

    // A rectangle has all its points after two clicks and an arc after three, without Enter.
    for (name, count) in [("Rechteck", 2), ("Kreis", 2), ("Bogen", 3)] {
        let before = stage.commands().len();
        begin(&mut stage, name);
        for place in [[250.0, 100.0], [280.0, 120.0], [290.0, 100.0]]
            .iter()
            .take(count)
        {
            assert_eq!(stage.commands().len(), before, "{name}");
            click(&mut stage, *place, 1, none);
        }
        assert_eq!(
            (stage.commands().len(), stage.last().0),
            (before + 1, "drawing.shape"),
            "{name}"
        );
    }
    // Pulled open with the pressed button it is the same rectangle as with two clicks.
    begin(&mut stage, "Rechteck");
    click(&mut stage, [250.0, 100.0], 1, none);
    click(&mut stage, [280.0, 120.0], 1, none);
    let clicked = rounded(&stage).1;
    begin(&mut stage, "Rechteck");
    let way = vec2(30.0, -20.0) * zoom(&stage);
    let before = stage.commands().len();
    pull(&mut stage, [250.0, 100.0], way, none);
    assert_eq!(stage.commands().len(), before + 1);
    assert_eq!(rounded(&stage).1, clicked);
    // A bolt has two ends, or one looks at its head.
    for has_end in [true, false] {
        begin(&mut stage, "Bolzen");
        click(&mut stage, [250.0, 60.0], 1, none);
        if has_end {
            click(&mut stage, [265.0, 60.0], 1, none);
        } else {
            stage.press(Key::Enter);
        }
        let (id, params) = stage.last();
        let found = (id, &params["kind"], params.get("to").is_some());
        assert_eq!(found, ("drawing.sign", &json!("bolt"), has_end));
        assert!(stage.window().running().is_none());
    }
    // Esc and the same button again lead out.
    let before = stage.commands().len();
    for is_key in [true, false] {
        begin(&mut stage, "Rechteck");
        click(&mut stage, [250.0, 100.0], 1, none);
        if is_key {
            // A moment later, as by hand. The first one takes back the point.
            stage.run();
            stage.press(Key::Escape);
            stage.press(Key::Escape);
        } else {
            begin(&mut stage, "Rechteck");
        }
        assert!(stage.window().running().is_none(), "by a key: {is_key}");
        click(&mut stage, ON_CHAIN, 1, none);
        assert!(is_head(&stage, "Maßkette unten"), "by a key: {is_key}");
    }
    assert_eq!(stage.commands().len(), before);
}

#[test]
fn a_text_is_written_where_it_stands() {
    let mut stage = open([1280.0, 800.0]);
    let none = Modifiers::NONE;
    let before = stage.commands().len();
    begin(&mut stage, "Text");
    click(&mut stage, [250.0, 200.0], 1, none);
    // Letters are no shortcuts here. Shift and Enter begin a line, Enter alone is the end.
    stage.write("Achtung 5");
    stage.press_with(Modifiers::SHIFT, Key::Enter);
    stage.write("oben");
    assert_eq!(stage.commands().len(), before);
    stage.press(Key::Enter);
    let (id, params) = stage.last();
    assert_eq!(
        (id, &params["text"], &params["on"]),
        ("drawing.text", &json!("Achtung 5\noben"), &json!("sheet"))
    );
    assert!(is_head(&stage, "text"));

    // A double click writes in it again; Esc leaves it as it was.
    let on_text = [260.0, 202.0];
    for (key, is_kept) in [(Key::Escape, true), (Key::Enter, false)] {
        let before = stage.commands().len();
        click(&mut stage, on_text, 2, none);
        stage.press_with(Modifiers::COMMAND, Key::A);
        stage.write("Neu");
        stage.press(key);
        assert_eq!(stage.commands().len() == before, is_kept);
    }
    let changed = json!({"drawing": 1, "things": ["own/1"], "text": "Neu"});
    assert_eq!(stage.last(), ("drawing.set", changed));

    // After a slow command both clicks come at once, and something else was chosen until then.
    click(&mut stage, ON_CHAIN, 1, none);
    let on_text = at(&stage, on_text);
    let once = [button(on_text, true, none), button(on_text, false, none)];
    let twice = [
        vec![Event::PointerMoved(on_text)],
        once.to_vec(),
        once.to_vec(),
    ];
    events(&mut stage, none, twice.concat());
    stage.write("er\n");
    assert_eq!(stage.last().1["text"], json!("Neuer"));

    // So does one on a note that hangs on a part.
    begin(&mut stage, "Hinweis");
    click(&mut stage, [100.0, 100.0], 1, none);
    click(&mut stage, [130.0, 125.0], 1, none);
    stage.write("Fuß");
    stage.press(Key::Enter);
    assert_eq!(stage.last().0, "drawing.note");
    stage.press(Key::Escape);
    click(&mut stage, [110.0, 101.0], 2, none);
    stage.write("punkt");
    stage.press(Key::Enter);
    assert_eq!(stage.last().1["text"], json!("Fußpunkt"));

    // Nothing written is no text, and the command is over.
    let before = stage.commands().len();
    begin(&mut stage, "Text");
    click(&mut stage, [350.0, 200.0], 1, none);
    stage.press(Key::Escape);
    click(&mut stage, ON_CHAIN, 1, none);
    assert!(is_head(&stage, "Maßkette unten"));
    assert_eq!(stage.commands().len(), before);
}

#[test]
fn a_group_is_chosen_as_one_and_its_copy_goes_to_the_open_plan() {
    let mut stage = open([1280.0, 800.0]);
    let none = Modifiers::NONE;
    for up in [200.0, 220.0] {
        begin(&mut stage, "Rechteck");
        click(&mut stage, [250.0, up], 1, none);
        click(&mut stage, [280.0, up + 10.0], 1, none);
    }
    let (on_first, on_second) = ([265.0, 200.0], [265.0, 220.0]);
    click(&mut stage, on_first, 1, none);
    click(&mut stage, on_second, 1, Modifiers::COMMAND);
    stage.click("Gruppieren");
    let both = json!(["own/1", "own/2"]);
    let wanted = json!({"drawing": 1, "things": both, "apart": false});
    assert_eq!(stage.last(), ("drawing.group", wanted));
    stage.press(Key::Escape);

    // The first click takes all of it, the second at the same place the one thing.
    click(&mut stage, on_second, 1, none);
    assert!(is_head(&stage, "2 Dinge auf dem Plan"));
    click(&mut stage, on_second, 1, none);
    assert!(is_head(&stage, "shape"));
    click(&mut stage, on_first, 1, none);
    assert!(is_head(&stage, "2 Dinge auf dem Plan"));

    // Each copy stands 5 mm further than the one before; on another plan the first one stays where it was.
    let paste = |stage: &mut Stage, text: &str| {
        let text = text.to_owned();
        events(stage, none, vec![Event::Paste(text)]);
        stage.last().1
    };
    events(&mut stage, none, vec![Event::Copy]);
    let copy = json!({"drawing": 1, "things": both, "right": 5.0, "up": -5.0});
    assert_eq!(paste(&mut stage, "x"), copy);
    let further = json!({"drawing": 1, "things": both, "right": 10.0, "up": -10.0});
    assert_eq!(paste(&mut stage, "x"), further);
    // With nothing on the clipboard of the computer only the V that is let go is told, often after Ctrl.
    let v = |pressed: bool, modifiers: Modifiers| Event::Key {
        key: Key::V,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    };
    let count = stage.commands().len();
    events(&mut stage, none, vec![v(false, none)]);
    events(&mut stage, none, vec![v(true, none), v(false, none)]);
    assert_eq!(stage.commands().len(), count, "a letter");
    let held = Modifiers::COMMAND;
    events(&mut stage, held, vec![v(false, held)]);
    assert_eq!(stage.commands().len(), count + 1, "V first");
    let input = &mut stage.harness.input_mut().events;
    input.push(Event::ModifiersChanged(held));
    stage.harness.step();
    events(&mut stage, none, vec![v(false, none)]);
    assert_eq!(stage.commands().len(), count + 2, "Ctrl first");
    go_to(&mut stage, "Dach");
    let other = json!({"drawing": 1, "things": both, "to": 2});
    assert_eq!(paste(&mut stage, "x"), other);
}

#[test]
fn a_kept_symbol_is_chosen_from_the_bar() {
    let mut stage = open([1280.0, 1300.0]);
    let before = stage.commands().len();
    begin(&mut stage, "Symbol");
    assert!(stage.shows("Noch ist kein Symbol gemerkt. Wähl Gezeichnetes auf einem Plan und klick „Als Symbol merken“."));
    stage.host().symbols = vec!["Kran 1 & 2".to_owned()];
    stage.window().model_changed();
    stage.run();
    begin(&mut stage, "Symbol");
    stage.click("Kran 1 & 2");
    click(&mut stage, [250.0, 200.0], 1, Modifiers::NONE);
    let (id, params) = stage.last();
    assert_eq!(
        (id, &params["name"], &params["on"], stage.commands().len()),
        (
            "drawing.symbol_put",
            &json!("Kran 1 & 2"),
            &json!("sheet"),
            before + 1
        )
    );
    // What is kept needs a name and nothing more. The tool that was taken last is the one in the hand.
    for name in ["Kreis", "Rechteck"] {
        begin(&mut stage, name);
        take_above(&mut stage, "Schnitt");
    }
    begin(&mut stage, "Text");
    begin(&mut stage, "Rechteck");
    click(&mut stage, [250.0, 100.0], 1, Modifiers::NONE);
    click(&mut stage, [280.0, 120.0], 1, Modifiers::NONE);
    assert_eq!(stage.last().0, "drawing.shape");
    stage.click("Als Symbol merken …");
    assert_eq!(stage.question(), "Name des Symbols");
    stage.write("Kran");
    assert_eq!(stage.line(), "Kran");
    stage.press(Key::Enter);
    let (id, params) = stage.last();
    assert_eq!(
        (id, &params["name"], params.get("remove")),
        ("drawing.symbol_save", &json!("Kran"), None)
    );
}

// Plan sets

const SHEETS: [&str; 4] = ["Ansichten", "Schnitte", "Grundriss EG", "Grundriss OG"];

/// Two plans, 1 and 2, and a set of the sheets 3 to 6, whose number is 7, in the list of plans.
fn with_set() -> Stage {
    let mut host = Host::with_plan();
    assert_eq!(host.plans.add_set("Bauantrag", &SHEETS), 7);
    let mut stage = with_lists(host);
    show_plans(&mut stage);
    stage
}

fn show_plans(stage: &mut Stage) {
    // No view is saved, so it opens at the plans.
    stage.tab("Ansichten");
}

fn is_row(stage: &Stage, name: &str) -> bool {
    let rows = &stage.harness;
    rows.query_by_role_and_label(Role::Row, name).is_some()
}

fn row(stage: &Stage, name: &str) -> Rect {
    let rows = &stage.harness;
    rows.get_by_role_and_label(Role::Row, name).rect()
}

fn names_of_tabs(stage: &Stage) -> Vec<String> {
    let all = stage.harness.query_all_by_role(Role::RadioButton);
    let row = stage.viewport().bottom();
    let mut all: Vec<(f32, String)> = all
        .filter(|own| (row..row + 30.0).contains(&own.rect().top()))
        .filter_map(|own| Some((own.rect().left(), own.accesskit_node().label()?)))
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all.into_iter().map(|(_, name)| name).collect()
}

/// Pulls a row to a height, and presses Esc on the way or not.
fn pull_row(stage: &mut Stage, name: &str, to: f32, gives_up: bool) {
    let from = row(stage, name).center();
    let to = pos2(from.x, to);
    let none = Modifiers::NONE;
    for step in [
        vec![Event::PointerMoved(from)],
        vec![button(from, true, none)],
        vec![Event::PointerMoved(from.lerp(to, 0.5))],
        vec![Event::PointerMoved(to)],
    ] {
        events(stage, none, step);
    }
    if gives_up {
        stage.press(Key::Escape);
    }
    events(stage, none, vec![button(to, false, none)]);
}

#[allow(clippy::unwrap_used)]
fn right_click(stage: &mut Stage, name: &str, way: &str) {
    let rows = &stage.harness;
    rows.get_by_role_and_label(Role::Row, name)
        .click_secondary();
    stage.run();
    // The buttons above the list have some of the same names; the menu is drawn after them.
    let ways = stage.harness.query_all_by_role_and_label(Role::Button, way);
    ways.last().unwrap().click();
    stage.run();
}

/// What was said for printing goes along, and only printing asks for a file.
#[test]
fn plans_that_are_to_be_printed_can_be_kept_instead() {
    for (word, said, printed, kept) in [
        ("bauantrag", "elevations", "sheet.permit", "drawing.permit"),
        (
            "grundriss",
            "1200",
            "sheet.ground_plan",
            "drawing.ground_plan",
        ),
        ("einzelteil", "upright", "sheet.part", "drawing.new"),
    ] {
        let [print, keep] = ["Drucken …", "Als Plan behalten"].map(|button| {
            let mut stage = Stage::new(Host::with_plan());
            stage.write(&format!("{word}\n{said}"));
            stage.click(button);
            let is_asked = stage.asked().is_some();
            assert_eq!(is_asked, button == "Drucken …", "{word}");
            if is_asked {
                stage.reply(chosen("C:/plan.pdf"));
            }
            let (id, params) = stage.last();
            (id.to_owned(), params)
        });
        let mut wanted = print.1;
        assert!(wanted.to_string().contains(said), "{wanted}");
        let said = wanted.as_object_mut().unwrap();
        assert!(said.remove("path").is_some());
        if word == "grundriss" {
            // Printing takes every storey, whatever is selected.
            said.insert("elements".to_owned(), json!([]));
        }
        if word == "einzelteil" {
            // Nothing is chosen, so it is every part. These two are for printing alone, and nobody ticked them.
            said.insert("parts".to_owned(), json!([]));
            said.retain(|own, _| !["only_worked", "only_stale"].contains(&own.as_str()));
        }
        assert_eq!((print.0.as_str(), keep.0.as_str()), (printed, kept));
        assert_eq!(keep.1, wanted);
    }
}

/// Keeping makes the sheets of all parts, so whoever ticked to leave some out hears it and gets nothing.
#[test]
fn what_counts_for_printing_alone_is_told_instead_of_kept() {
    let mut stage = Stage::new(Host::with_plan());
    stage.write("einzelteil\n");
    stage.press_with(Modifiers::COMMAND, Key::ArrowDown);
    stage.write("nur teile mit\n");
    stage.write("ja");
    let ran = stage.last().0.to_owned();
    stage.click("Als Plan behalten");
    assert_eq!(stage.last().0, ran);
    assert!(stage.shows("gilt nur beim Drucken"));
}

/// What is ticked for a question stays when somebody goes on without Enter.
#[test]
fn ticks_stay_for_whoever_goes_to_another_field() {
    for way in ["Tab", "Maßstab 1:100", "list"] {
        let mut stage = Stage::new(Host::with_plan());
        stage.write("bauantrag\n");
        stage.click("Zwei Schnitte");
        stage.click("Grundriss je Geschoss");
        let asked = stage.question();
        match way {
            "Tab" => {
                stage.press(Key::Tab);
            }
            "list" => {
                stage.press_with(Modifiers::COMMAND, Key::ArrowDown);
                stage.write("maßst\n");
            }
            name => {
                stage.click(name);
            }
        }
        assert_ne!(stage.question(), asked, "{way}");
        stage.click("Als Plan behalten");
        let (id, params) = stage.last();
        let views = json!(["sections", "ground_plans"]);
        assert_eq!((id, &params["views"]), ("drawing.permit", &views), "{way}");
    }
}

/// Where a sheet is let go stands here as the name of another one and how far below its middle.
#[test]
fn the_sheets_of_a_set_unfold_and_are_pulled_into_their_order() {
    let mut stage = with_set();
    let set = "Bauantrag, 4 Blätter";
    assert!(is_row(&stage, set) && is_row(&stage, "Dach") && !is_row(&stage, "Schnitte"));
    click_row(&mut stage, set);
    assert!(SHEETS.iter().all(|name| is_row(&stage, name)));
    click_row(&mut stage, set);
    assert!(!is_row(&stage, "Schnitte"));
    click_row(&mut stage, set);

    for (name, to, below, order) in [
        // The fourth to the front, also on the row of its set. Out of the list or on another plan it stays.
        (
            "Grundriss OG",
            "Ansichten",
            -6.0,
            Some(["6", "3", "4", "5"]),
        ),
        ("Grundriss OG", set, 0.0, Some(["6", "3", "4", "5"])),
        ("Grundriss OG", "Ansichten", -200.0, None),
        ("Grundriss OG", "Dach", 0.0, None),
        ("Ansichten", "Schnitte", 6.0, Some(["4", "3", "5", "6"])),
        (
            "Ansichten",
            "Grundriss OG",
            40.0,
            Some(["4", "5", "6", "3"]),
        ),
        // Before and behind itself is where it was.
        ("Schnitte", "Ansichten", 6.0, None),
        ("Schnitte", "Grundriss EG", -6.0, None),
    ] {
        let mut stage = with_set();
        click_row(&mut stage, set);
        let to = row(&stage, to).center().y + below;
        pull_row(&mut stage, name, to, true);
        assert!(stage.commands().is_empty(), "Esc lets go of {name}");
        pull_row(&mut stage, name, to, false);
        let Some(order) = order else {
            assert!(stage.commands().is_empty(), "{name}");
            continue;
        };
        let wanted = json!({"set": "7", "drawings": order});
        assert_eq!(stage.last(), ("drawing.plan_set", wanted));
    }

    // Another set is no place for it, nor is the room below that one.
    let other = "Tektur, 1 Blatt";
    for below in [0.0, 20.0] {
        let mut host = Host::with_plan();
        host.plans.add_set("Bauantrag", &SHEETS);
        host.plans.add_set("Tektur", &["Lageplan"]);
        let mut stage = with_lists(host);
        show_plans(&mut stage);
        click_row(&mut stage, set);
        let to = row(&stage, other).center().y + below;
        pull_row(&mut stage, "Schnitte", to, false);
        assert!(stage.commands().is_empty(), "{below} below");
    }
}

#[test]
fn a_right_click_on_a_set_or_a_sheet_does_what_it_says() {
    let set = "Bauantrag, 4 Blätter";
    for (name, way, wanted) in [
        (
            set,
            "Auflösen, Pläne bleiben",
            ("drawing.plan_set", json!({"set": "7", "delete": true})),
        ),
        (
            set,
            "Mit den Plänen löschen",
            (
                "drawing.plan_set",
                json!({"set": "7", "delete": true, "plans": true}),
            ),
        ),
        (
            "Schnitte",
            "Aus dem Satz nehmen",
            ("drawing.plan_set", json!({"set": "7", "take": ["4"]})),
        ),
        (
            "Dach",
            "In den Satz „Bauantrag“ aufnehmen",
            ("drawing.plan_set", json!({"set": "7", "add": ["2"]})),
        ),
    ] {
        let mut stage = with_set();
        click_row(&mut stage, set);
        right_click(&mut stage, name, way);
        assert_eq!(stage.last(), wanted);
    }
    // With a sheet open the set is still what is printed.
    let mut stage = with_set();
    go_to(&mut stage, "Dach");
    right_click(&mut stage, set, "Drucken …");
    let path = host::folder().join("satz.pdf");
    stage.reply(FileReply::Chosen(path.clone()));
    let wanted = json!({"set": "7", "path": path});
    assert_eq!(stage.last(), ("drawing.print", wanted));
    click_row(&mut stage, set);
    let at = row(&stage, "Schnitte").center();
    let none = Modifiers::NONE;
    let clicks = [true, false, true, false].map(|pressed| button(at, pressed, none));
    events(&mut stage, none, vec![Event::PointerMoved(at)]);
    events(&mut stage, none, clicks.to_vec());
    for (label, scope) in [
        ("Dieses Blatt drucken …", json!({"drawing": 4})),
        ("Plansatz drucken …", json!({"set": "7"})),
    ] {
        go_to(&mut stage, "2/4 Schnitte");
        tab(&stage, "2/4 Schnitte").focus();
        stage.run();
        assert!(tab(&stage, "2/4 Schnitte").is_focused());
        let (modifiers, key) = if scope.get("drawing").is_some() {
            (Modifiers::SHIFT, Key::F10)
        } else {
            (Modifiers::NONE, Key::Menu)
        };
        stage.press_with(modifiers, key);
        assert!(
            stage.shows(label),
            "{key:?} did not open the focused tab menu"
        );
        stage.click(label);
        let path = host::folder().join("druck.pdf");
        stage.reply(FileReply::Chosen(path.clone()));
        let mut wanted = scope;
        wanted["path"] = json!(path);
        assert_eq!(stage.last(), ("drawing.print", wanted));
    }
    // The menu has the name to write anew.
    let rows = &stage.harness;
    rows.get_by_role_and_label(Role::Row, set).click_secondary();
    stage.run();
    stage.press_with(Modifiers::COMMAND, Key::A);
    stage.write("Tektur\n");
    let wanted = json!({"set": "7", "name": "Tektur"});
    assert_eq!(stage.last(), ("drawing.plan_set", wanted));
}

/// Of four sheets the last one shows nothing: it is not counted, says why, and what is missing is added by a button.
#[test]
fn tabs_and_the_list_say_the_place_in_the_set_and_what_is_wrong_with_it() {
    let mut stage = with_set();
    assert_eq!(names_of_tabs(&stage), ["Modell", "Wand Süd", "Dach"]);
    click_row(&mut stage, "Bauantrag, 4 Blätter");
    for name in ["Schnitte", "Grundriss OG"] {
        let at = row(&stage, name).center();
        let none = Modifiers::NONE;
        let clicks = [true, false, true, false].map(|pressed| button(at, pressed, none));
        events(&mut stage, none, vec![Event::PointerMoved(at)]);
        events(&mut stage, none, clicks.to_vec());
    }
    let tabs = [
        "Modell",
        "Wand Süd",
        "Dach",
        "2/4 Schnitte",
        "4/4 Grundriss OG",
    ];
    assert_eq!(names_of_tabs(&stage), tabs);
    let top = row(&stage, "Ansichten").top();
    pull_row(&mut stage, "Grundriss OG", top, false);
    let tabs = [
        "Modell",
        "Wand Süd",
        "Dach",
        "1/4 Grundriss OG",
        "3/4 Schnitte",
    ];
    assert_eq!(names_of_tabs(&stage), tabs);
    // Taking the tab away leaves the sheet in the set.
    let tabs = &stage.harness;
    tabs.get_by_role_and_label(Role::RadioButton, "1/4 Grundriss OG")
        .click_secondary();
    stage.run();
    stage.click("Reiter schließen");
    assert_eq!(names_of_tabs(&stage).len(), 4);
    assert_eq!(stage.window().open_plan(), None);
    assert!(is_row(&stage, "Grundriss OG"));

    let mut host = Host::with_plan();
    host.plans.add_set("Bauantrag", &SHEETS);
    host.plans.asleep.insert(6);
    host.plans.sets[0].missing = Some(Message::new("The attic.", "Das Dachgeschoss fehlt."));
    let mut stage = with_lists(host);
    show_plans(&mut stage);
    click_row(&mut stage, "Bauantrag, 3 Blätter, 1 leer");
    assert!(is_row(&stage, "Grundriss OG"));
    let said = stage.harness.query_all_by_label("Das Dachgeschoss fehlt.");
    assert_eq!(said.count(), 1);
    stage.click("Ergänzen");
    assert_eq!(stage.last(), ("drawing.permit", json!({"set": "7"})));
    assert!(!stage.shows("Das Dachgeschoss fehlt."));

    // A set of parts is brought in line instead.
    let mut host = Host::with_plan();
    host.plans
        .add_set("Einzelteile", &["1 Sparren", "2 Pfette"]);
    host.plans.sets[0].of_parts = true;
    let next = Next {
        id: "list.number",
        label: Text::new("Number", "Nummerieren"),
        params: Map::from_iter([("purpose".to_owned(), json!("production"))]),
    };
    let mut missing = Message::new("One part.", "Ein Teil hat keine Nummer.");
    missing.next = Some(Box::new(next));
    host.plans.sets[0].missing = Some(missing);
    let mut stage = with_lists(host);
    show_plans(&mut stage);
    // The button does what the text names.
    stage.click("Nummerieren");
    let number = json!({"purpose": "production"});
    assert_eq!(stage.last(), ("list.number", number));
    right_click(
        &mut stage,
        "Einzelteile, 2 Blätter",
        "Mit dem Haus abgleichen",
    );
    let (id, params) = stage.last();
    assert_eq!((id, &params["update"]), ("drawing.plan_set", &json!(true)));
    right_click(
        &mut stage,
        "Einzelteile, 2 Blätter",
        "Nach Positionsnummer ordnen",
    );
    let (id, params) = stage.last();
    assert_eq!(
        (id, &params["by_number"]),
        ("drawing.plan_set", &json!(true))
    );

    // Three sets that do not have something leave room for the rows.
    let mut host = Host::with_plan();
    for name in ["Bauantrag", "Tektur", "Werkplanung"] {
        host.plans.add_set(name, &SHEETS);
    }
    for set in &mut host.plans.sets {
        set.missing = Some(Message::new("The attic.", "Das Dachgeschoss fehlt."));
    }
    let mut stage = with_lists(host);
    show_plans(&mut stage);
    let bottom = stage.harness.ctx.content_rect().bottom();
    let rows = stage.harness.query_all_by_role(Role::Row);
    let rows = rows.filter(|row| row.rect().center().y < bottom).count();
    assert!(rows >= 3, "{rows} rows");
}
