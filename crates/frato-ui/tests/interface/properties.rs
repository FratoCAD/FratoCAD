//! The properties of what is chosen: measures, material, joints.

use super::*;

/// The material field offers the names of the list while one types; a click takes the name, and the
/// change goes to the elements like any typed value.
#[test]
fn the_material_field_offers_names_and_a_click_takes_one() {
    let mut stage = selecting(&[2, 3]);
    assert!(
        !stage.shows("Lärche"),
        "nothing is offered before one types"
    );
    rewrite(&mut stage, "Material", "lär");
    assert!(stage.shows("Lärche"));
    assert!(!stage.shows("Fichte"), "only what fits is offered");
    stage.click("Lärche");
    assert_eq!(
        stage.last(),
        (
            "edit.attributes",
            json!({"elements": [2, 3], "material": "Lärche"})
        )
    );
    assert!(!stage.shows("Lärche*"));
}

/// The truss has two rafters, a tie and a post. A field offers what the others have, and does not lie over the field
/// below.
#[test]
fn a_field_offers_the_values_that_other_parts_have() {
    let mut stage = selecting(&[4]);
    rewrite(&mut stage, "Gruppe", "Bund1\n");
    stage.host().select(&[2]);
    stage.run();
    stage.field("Gruppe").click();
    stage.run();
    let [offered, below] = [Role::Button, Role::TextInput].map(|role| {
        let name = if role == Role::Button {
            "Bund1"
        } else {
            "Untergruppe"
        };
        stage.harness.get_by_role_and_label(role, name).rect()
    });
    assert!(!offered.intersects(below));
    stage.click("Bund1");
    let given = json!({"elements": [2], "group": "Bund1"});
    assert_eq!(stage.last(), ("edit.attributes", given));
    // What does not fit goes away.
    rewrite(&mut stage, "Gruppe", "Wa");
    assert!(!stage.shows("Bund1"));
}

/// The section field offers the usual sections of the material that stands in the field before it.
#[test]
fn the_section_field_offers_the_usual_sections_of_the_material() {
    let mut stage = Stage::new(Host::truss());
    rewrite(&mut stage, "Neue Hölzer: Material", "KVH\n");
    rewrite(&mut stage, "Neue Hölzer: Querschnitt", "60");
    assert!(stage.shows("60x120"));
    assert!(!stage.shows("80x120"), "only what begins with the text");
    stage.click("60x120");
    assert_eq!(
        stage.field("Neue Hölzer: Querschnitt").value().as_deref(),
        Some("60 × 120")
    );
}

/// The post is 1500 long and has a tenon of 80 at its foot; the tie beam is the host of that tenon.
#[test]
fn the_length_is_that_of_the_finished_part_and_the_drawn_one_stands_behind_it() {
    // The list of all timbers has both lengths too, each under its own name.
    assert!(with_lists(Host::truss()).shows("Länge gezeichnet"));
    let stage = selecting(&[4]);
    assert!(stage.shows("Länge: 1580 (gezeichnet 1500)"));
    let mut stage = selecting(&[1]);
    assert!(stage.shows("Länge: 6000 (gezeichnet 6000)"));
    // A splice of 400 lengthens both by half of it. The tie beam has a mortise and no tenon.
    let more = json!({"start": [3000, -60, 0], "end": [5000, -60, 0], "width": 120, "height": 200});
    stage.host().run("beam.create", &more);
    let splice = json!({"first": 1, "second": 9, "length": 400});
    stage.host().run("joint.splice", &splice);
    stage.host().select(&[1]);
    stage.run();
    assert!(stage.shows("Länge: 6200 (gezeichnet 6000)"));
}

/// The tie beam (6000) has nothing at its ends, the post (1500) a tenon of 80. Both get a finished length of
/// 5000: the one 1000 shorter, the other 5000 - 1580 = 3420 longer. For the person that is one step.
#[test]
fn a_typed_length_counts_for_all_finished_parts_and_is_one_step() {
    let mut stage = selecting(&[1, 4]);
    let drawn = |stage: &mut Stage| {
        let elements = stage.host().elements();
        let of = |id| {
            elements
                .iter()
                .find(|own| own.id == id)
                .map(|own| own.length)
        };
        [of(1), of(4)].map(|length| length.unwrap().round())
    };
    let hint = stage.field("Länge").value().unwrap_or_default();
    assert_eq!(hint, "", "different values are no value");
    rewrite(&mut stage, "Länge", "5000\n");
    assert_eq!(stage.commands(), ["modify.length"]);
    let last = json!({"elements": [1, 4], "end": "end", "length": 5000.0});
    assert_eq!(stage.last(), ("modify.length", last));
    assert_eq!(drawn(&mut stage), [5000.0, 4920.0]);
    // What is chosen in between is no change of the drawing.
    stage.host().select(&[2]);
    stage.write("zurück\n");
    assert_eq!(drawn(&mut stage), [6000.0, 1500.0]);
    stage.write("wieder\n");
    assert_eq!(drawn(&mut stage), [5000.0, 4920.0]);

    // The other end, which is kept for the next time; and what makes no length changes nothing.
    stage.host().select(&[1]);
    stage.run();
    stage.click("Dieses Ende bewegt sich: Ende").click("Anfang");
    rewrite(&mut stage, "Länge", "5200\n");
    let last = json!({"elements": [1], "end": "start", "length": 5200.0});
    assert_eq!(stage.last(), ("modify.length", last));
    assert_eq!(stage.window().settings().changing.end, "start");
    let count = stage.commands().len();
    rewrite(&mut stage, "Länge", "0\n");
    assert!(stage.shows("Die Länge muss größer als 0 sein."));
    assert_eq!(stage.commands().len(), count);
}

/// The tie beam can become 30 long. Of the post only 30 - 80 = -50 would be left to draw, so all is refused, and
/// what was undone before can still be done again.
#[test]
fn a_length_refused_for_one_timber_leaves_nothing_behind() {
    let mut stage = selecting(&[1, 4]);
    let raised = json!({"elements": [8], "by": [0, 0, 10]});
    stage.host().run("modify.move", &raised);
    // Escape takes the selection back too.
    let model = |stage: &mut Stage| {
        let mut elements = stage.host().elements();
        elements.iter_mut().for_each(|own| own.selected = false);
        elements
    };
    let high = model(&mut stage);
    stage.host().run("edit.undo", &json!({}));
    stage.run();
    let (before, elements) = (stage.host().document(), model(&mut stage));
    assert!(before.redo.is_some());
    rewrite(&mut stage, "Länge", "30\n");
    assert_eq!(stage.host().refusals.len(), 1);
    let after = stage.host().document();
    assert_eq!((after.undo, after.redo), (before.undo, before.redo));
    assert_eq!(model(&mut stage), elements);
    stage.press(Key::Escape);
    stage.press(Key::Escape);
    stage.write("wieder\n");
    assert_eq!(model(&mut stage), high);
}

/// The lists round 3000.04 up to 3000.1. Neither what is shown nor what is typed is reckoned from that.
#[test]
fn a_typed_length_is_reckoned_from_the_exact_one() {
    let mut host = Host::default();
    let beam = json!({"start": [0, 0, 0], "end": [3000.04, 0, 0], "width": 80, "height": 160});
    host.run("beam.create", &beam);
    host.select(&[1]);
    let mut stage = Stage::new(host);
    assert_eq!(stage.host().elements()[0].cut_length, Some(3000.1));
    assert!(stage.shows("Länge: 3000 (gezeichnet 3000)"));
    rewrite(&mut stage, "Länge", "2500\n");
    assert!((stage.host().elements()[0].length - 2500.0).abs() < 1e-6);
}

/// The two rafters meet in the ridge, at their ends. The tenon is at the foot of the post, where it starts.
#[test]
fn a_length_cannot_be_typed_where_a_joint_decides_the_end() {
    let mut stage = selecting(&[2]);
    let count = stage.commands().len();
    rewrite(&mut stage, "Länge", "5000\n");
    assert!(stage.shows("wo #2 Sparren links aufhört"));
    assert_eq!(stage.commands().len(), count);
    stage.press(Key::Escape);
    stage.host().select(&[2]);
    stage.run();
    stage.click("Dieses Ende bewegt sich: Ende").click("Anfang");
    rewrite(&mut stage, "Länge", "5000\n");
    assert_eq!(stage.last().0, "modify.length");
    stage.host().select(&[4]);
    stage.run();
    rewrite(&mut stage, "Länge", "2000\n");
    assert!(stage.shows("wo #4 Hängepfosten aufhört"));
}

#[test]
fn a_length_that_is_still_being_worked_out_is_not_shown() {
    let mut stage = selecting(&[]);
    stage.host().is_working = true;
    stage.window().model_changed();
    stage.host().select(&[4]);
    stage.run();
    assert!(stage.shows("Länge: noch nicht bekannt (gezeichnet 1500)"));
    assert_eq!(stage.field("Länge").value().unwrap_or_default(), "");
    let count = stage.commands().len();
    rewrite(&mut stage, "Länge", "2000\n");
    assert!(stage.shows("Die fertige Länge wird noch berechnet"));
    assert_eq!(stage.commands().len(), count);
}

/// The post is 100 x 100, the tie beam 120 x 200.
#[test]
fn width_and_height_are_typed_in_the_properties_and_what_stays_is_kept() {
    let mut stage = selecting(&[4]);
    let field = |stage: &Stage| ["Breite", "Höhe"].map(|own| stage.field(own).value().unwrap());
    assert_eq!(field(&stage), ["100", "100"]);
    // The choice stands beside the field and not on its "mm", which is 15 wide with the edge of the field.
    let choice = stage
        .harness
        .get_by_label("Das bleibt liegen: Achse")
        .rect();
    assert!(choice.left() - stage.field("Breite").rect().right() > 15.0);
    rewrite(&mut stage, "Höhe", "120\n");
    let last = json!({"elements": [4], "height": 120.0, "keep": "axis"});
    assert_eq!(stage.last(), ("modify.section", last));
    assert_eq!(field(&stage), ["100", "120"]);
    // Tab leads to the next field, and what is typed there takes the place of the old value.
    rewrite(&mut stage, "Breite", "110");
    stage.press(Key::Tab).write("130\n");
    assert_eq!(field(&stage), ["110", "130"]);
    stage.click("Das bleibt liegen: Achse").click("Oben links");
    // Both at once, for whoever is used to it.
    rewrite(&mut stage, "Breite", "80/140\n");
    let last = json!({"elements": [4], "width": 80.0, "height": 140.0, "keep": "top_left"});
    assert_eq!(stage.last(), ("modify.section", last));
    assert_eq!(stage.window().settings().changing.keep, "top_left");
    // Several timbers of another section, all get the same width.
    stage.host().select(&[1, 4]);
    stage.run();
    assert_eq!(field(&stage), ["", ""]);
    rewrite(&mut stage, "Breite", "110\n");
    let last = json!({"elements": [1, 4], "width": 110.0, "keep": "top_left"});
    assert_eq!(stage.last(), ("modify.section", last));
    assert_eq!(field(&stage), ["110", ""]);
}

/// The tie beam lies from (-3000, -60, 0) to (3000, 60, 200).
#[test]
fn the_active_point_stands_above_the_measures_and_stays_when_they_change() {
    let mut stage = selecting(&[1]);
    let corner = DVec3::new(3000.0, 60.0, 200.0);
    let place = |stage: &mut Stage| {
        let place = stage.host().place(1).unwrap();
        (place.low, place.high)
    };
    let is_there = |stage: &Stage| {
        let role = (Role::TextInput, "Punkt");
        let mut found = stage.harness.query_all_by_role_and_label(role.0, role.1);
        found.next().is_some()
    };
    assert!(!is_there(&stage));
    stage.window().set_active_point(Some(corner));
    stage.run();
    assert_eq!(stage.field("Punkt").value().as_deref(), Some("3000;60;200"));
    // It is there to be copied and not to be changed.
    rewrite(&mut stage, "Punkt", "7");
    assert_eq!(stage.field("Punkt").value().as_deref(), Some("3000;60;200"));

    // At the end of the timber its start moves: 5000 is 1000 shorter.
    let says = "Dieses Ende bewegt sich: Anfang (Wie der Punkt es sagt)";
    assert!(stage.shows(says));
    rewrite(&mut stage, "Länge", "5000\n");
    let at = corner.to_array();
    let last = json!({"elements": [1], "length": 5000.0, "at": at});
    assert_eq!(stage.last(), ("edit.attributes", last));
    assert_eq!(place(&mut stage), ([-2000.0, -60.0, 0.0], at));
    rewrite(&mut stage, "Höhe", "240\n");
    assert_eq!(place(&mut stage), ([-2000.0, -60.0, -40.0], at));

    // Another answer counts for this point; what is remembered without a point stays what it is.
    stage.click(says).click("Ende");
    rewrite(&mut stage, "Länge", "5200\n");
    let last = json!({"elements": [1], "end": "end", "length": 5200.0});
    assert_eq!(stage.last(), ("modify.length", last));
    // In the middle both ends move, 100 each: from -2000 and 3200.
    let middle = DVec3::new(600.0, 60.0, 200.0);
    stage.window().set_active_point(Some(middle));
    stage.run();
    assert!(stage.shows("Dieses Ende bewegt sich: beide"));
    rewrite(&mut stage, "Länge", "5400\n");
    let (low, high) = place(&mut stage);
    assert_eq!((low[0], high[0]), (-2100.0, 3300.0));

    // Beside what is chosen it is no point of it.
    stage
        .window()
        .set_active_point(Some(DVec3::new(0.0, 500.0, 0.0)));
    stage.run();
    assert!(!is_there(&stage));

    // The post begins at a height of 200, and its tenon stands out 80 below. Cut off at 1100 it is shorter than drawn, but
    // the corner of the tenon is still one of its corners.
    stage.host().cut = Some((4, (-80.0, 1100.0)));
    stage.window().model_changed();
    stage.host().select(&[4]);
    let tenon = DVec3::new(-20.0, 0.0, 120.0);
    stage.window().set_active_point(Some(tenon));
    stage.run();
    assert!(stage.shows("Länge: 1180 (gezeichnet 1500)"));
    assert_eq!(stage.field("Punkt").value().as_deref(), Some("-20;0;120"));

    // It can be drawn as long as it is seen to be. The other timbers are.
    stage.click("auf sichtbare Länge");
    let visible = json!({"elements": [4], "visible": true});
    assert_eq!(stage.last(), ("modify.length", visible));
    stage.host().select(&[1]);
    stage.run();
    assert!(!stage.shows("auf sichtbare Länge"));
}

/// A right click beside the drawing is one step back like Esc, in the drawing it belongs to the caller.
#[test]
fn a_right_click_beside_the_drawing_is_one_step_back() {
    let mut stage = selecting(&[1]);
    stage.write("balken\n0;0;0\n");
    let asked = stage.question();
    let right_click = |stage: &mut Stage, at: Pos2| {
        stage.harness.hover_at(at);
        stage.run();
        for pressed in [true, false] {
            stage.harness.event(Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        stage.run();
    };
    let drawing = stage.viewport();
    right_click(&mut stage, drawing.center());
    assert_eq!(stage.question(), asked);
    let beside = stage.field("Länge").rect().center();
    assert!(!drawing.contains(beside));
    right_click(&mut stage, beside);
    assert_ne!(stage.question(), asked);
    assert!(stage.window().running().is_some(), "one step and not all");
    right_click(&mut stage, beside);
    assert!(stage.window().running().is_none());
    // Without a command it does nothing.
    let count = stage.commands().len();
    right_click(&mut stage, beside);
    assert_eq!(stage.commands().len(), count);
}

/// Of the usual windows, the words stand beside the pictures, and what a carpenter asks first is seen without
/// scrolling.
#[test]
fn words_and_the_first_properties_are_in_sight() {
    let mut wrong: Vec<String> = Vec::new();
    for language in [Language::German, Language::English] {
        // The lowest window has the least room for the properties, the widest one the most for the tools.
        for size in [[1280.0, 720.0], [1920.0, 1080.0]] {
            for (buttons, has_words) in [(Buttons::Both, true), (Buttons::Pictures, false)] {
                let settings = Settings {
                    language,
                    buttons,
                    ..Settings::default()
                };
                let mut stage = Stage::with(Host::truss(), settings, size, 1.0);
                stage.host().select(&[4]);
                stage.run();
                // Somebody clicked it, so that its point is there as well.
                let place = stage.host().place(4).unwrap();
                stage.window().set_active_point(Some(place.low.into()));
                stage.run();
                let view = stage.viewport();
                for area in [Key::Num1, Key::Num3] {
                    stage.press_with(Modifiers::COMMAND, area);
                    let word = match (language, area) {
                        (Language::German, Key::Num1) => "Balken",
                        (Language::German, _) => "Wand zeichnen",
                        (_, Key::Num1) => "Beam",
                        _ => "Draw wall",
                    };
                    let tool = stage
                        .harness
                        .get_by_role_and_label(Role::Button, word)
                        .rect();
                    if (tool.width() > 50.0) != has_words {
                        wrong.push(format!("{size:?} {word}: {}", tool.width()));
                    }
                    let fields = match language {
                        Language::German => ["Name", "Länge", "Breite", "Höhe", "Material"],
                        Language::English => ["Name", "Length", "Width", "Height", "Material"],
                    };
                    for field in fields {
                        let lowest = stage.field(field).rect().bottom();
                        assert!(lowest <= view.bottom(), "{size:?} {word}: {field}");
                    }
                    let colour = match language {
                        Language::German => "Farbe: ohne eigene",
                        Language::English => "Colour: none of its own",
                    };
                    let colour = stage.harness.get_by_label_contains(colour).rect();
                    assert!(colour.bottom() <= view.bottom(), "{size:?} {word}: colour");
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// An empty drawing offers three ways to begin. Whoever types is not held up by them.
#[test]
fn an_empty_drawing_offers_ways_to_begin_until_somebody_begins() {
    let wall = "Eine Wand zeichnen";
    let mut stage = Stage::new(Host::default());
    assert!(stage.shows(wall) && stage.shows("Einen Balken zeichnen"));
    // Whoever has the wrong language finds the other one here, and can begin afterwards.
    stage.click("English");
    assert!(stage.shows("Draw a wall"));
    stage.click("English").click("Deutsch");
    assert!(stage.bar_has_focus() && stage.shows(wall));
    stage.write("wan");
    assert!(!stage.shows(wall));
    assert_eq!(stage.line(), "wan");
    stage.press(Key::Escape);
    assert!(!stage.shows(wall), "they do not come back by themselves");
    stage.write("neu\n");
    assert!(stage.shows(wall));
    stage.click(wall);
    assert!(!stage.shows(wall));
    let running = stage.window().running().map(|running| running.command);
    assert_eq!(running, Some("wall.create"));
    assert!(!selecting(&[]).shows(wall), "there are timbers");
}

#[test]
fn different_values_are_said_and_changed_together() {
    let mut stage = selecting(&[2, 3, 5]);
    assert!(stage.shows("Länge: verschiedene Werte"));
    assert_eq!(stage.field("Material").value().as_deref(), Some("C24"));
    assert_eq!(stage.field("Gruppe").value().unwrap_or_default(), "");
    rewrite(&mut stage, "Gruppe", "Dach\n");
    let expected = json!({"elements": [2, 3, 5], "group": "Dach"});
    assert_eq!(stage.last(), ("edit.attributes", expected));
    // The storey has a command of its own, for whole walls.
    rewrite(&mut stage, "Geschoss", "DG\n");
    let expected = json!({"elements": [2, 3, 5], "name": "DG"});
    assert_eq!(stage.last(), ("storey.name", expected));
    assert_eq!(stage.field("Geschoss").value().as_deref(), Some("DG"));
    assert!(
        stage.bar_has_focus(),
        "after Enter, typing goes on in the bar"
    );
}

#[test]
fn a_field_is_sent_once_and_only_if_it_was_changed() {
    // Passing through, and giving up with Escape.
    let mut stage = selecting(&[4]);
    stage.field("Name").click();
    stage.run();
    stage.press(Key::Tab);
    rewrite(&mut stage, "Name", "ganz falsch");
    stage.press(Key::Escape);
    assert_eq!(stage.field("Name").value().as_deref(), Some("Hängepfosten"));
    assert!(stage.commands().is_empty());

    // Selecting something else first: the change is meant for the element that was selected before.
    rewrite(&mut stage, "Name", "Pfosten");
    stage.host().select(&[1]);
    stage.run();
    let expected = json!({"elements": [4], "name": "Pfosten"});
    assert_eq!(stage.last(), ("edit.attributes", expected));
    assert_eq!(stage.field("Name").value().as_deref(), Some("Zerrbalken"));

    // Refused once, a value must not come again, neither by itself nor with the next selection.
    stage.host().select(&[4]);
    stage.run();
    rewrite(&mut stage, "Zapfenlänge", "0\n");
    stage.host().select(&[1]);
    stage.harness.run_steps(5);
    assert_eq!(stage.commands(), ["edit.attributes", "joint.edit"]);
}

#[test]
fn joints_are_changed_switched_and_followed() {
    let mut stage = selecting(&[4]);
    assert!(stage.shows("#3 Zapfen"), "commands ask for the number");
    // Only the changed value is sent. Emptied, it goes back to what the command does by itself.
    for (field, typed, params) in [
        ("Zapfenlänge", "8cm+15", json!({"length": 95.0})),
        ("Zapfenlänge", "", json!({"length": null})),
        ("Zapfenbreite", "", json!({"width": null})),
    ] {
        rewrite(&mut stage, field, typed);
        if typed.is_empty() {
            stage.press(Key::Delete);
        }
        stage.press(Key::Enter);
        let expected = json!({"joint": 3, "params": params});
        assert_eq!(stage.last(), ("joint.edit", expected));
    }
    // Written differently, it is still the same.
    let count = stage.commands().len();
    rewrite(&mut stage, "Zapfenlänge", "8 cm\n");
    assert_eq!(stage.commands().len(), count);

    // What cannot be read or is refused stays in the field, with the reason.
    for (typed, reason) in [
        ("2.400", "2400 oder 2,4?"),
        ("8x", "keine Längeneinheit"),
        ("0", "Zapfenlänge: muss größer als null sein"),
    ] {
        let count = stage.commands().len();
        rewrite(&mut stage, "Zapfenlänge", &format!("{typed}\n"));
        assert!(stage.shows(reason));
        assert_eq!(stage.field("Zapfenlänge").value().as_deref(), Some(typed));
        if typed == "2.400" {
            assert_eq!(stage.commands().len(), count);
        }
    }
    assert!(
        stage.shows("Die Hölzer treffen sich nicht"),
        "the issue of the other joint"
    );

    let partner = stage.harness.get_by_label("mit #1 Zerrbalken");
    partner.scroll_to_me();
    stage.run();
    stage.click("mit #1 Zerrbalken");
    assert_eq!(stage.host().selection(), [1]);
    stage.click("Aktiv");
    assert_eq!(
        stage.last(),
        ("joint.edit", json!({"joint": 3, "enabled": false}))
    );
}

/// The plate stops at the door, and the notch on it goes with the door until somebody takes the reference away.
#[test]
fn a_notch_says_what_it_belongs_to_and_is_freed_by_a_choice() {
    let mut host = Host::default();
    let wall = json!({"start": [0, 0, 0], "end": [6000, 0, 0]});
    host.run("wall.create", &wall);
    let door = json!({"wall": 1, "kind": "door", "position": 2000, "width": 1000, "height": 2100});
    host.run("wall.opening", &door);
    let plate = host.session.elements();
    let plate = plate.iter().find(|own| own.name == "Schwelle").unwrap().id;
    let notch = json!({"elements": [plate], "side": "top", "at": 1500, "length": 60, "depth": 12, "tied": "end"});
    host.run("joint.recess", &notch);
    host.select(&[plate]);
    let mut stage = Stage::with(host, workbench(), [1440.0, 1000.0], 1.0);
    let shown = |stage: &Stage| {
        let list = &stage.harness;
        let list = list.get_by_role_and_label(Role::ComboBox, "Bezug");
        list.accesskit_node().value()
    };
    assert_eq!(shown(&stage).as_deref(), Some("Öffnung 1"));
    let list = &stage.harness;
    list.get_by_role_and_label(Role::ComboBox, "Bezug")
        .scroll_to_me();
    stage.run();
    stage
        .harness
        .get_by_role_and_label(Role::ComboBox, "Bezug")
        .click();
    stage.run();
    stage
        .harness
        .get_by_role_and_label(Role::Button, "Frei")
        .click();
    stage.run();
    let freed = json!({"joint": 1, "params": {"tied": "free"}});
    assert_eq!(stage.last(), ("joint.edit", freed));
    assert_eq!(shown(&stage).as_deref(), Some("frei"));
}

// Lists

/// A bolt or a construction line is clicked in the view, where the session knows no selection.
#[test]
fn joints_and_aids_are_chosen_in_the_view_and_deleted() {
    let mut stage = selecting(&[2]);
    let scene = stage.harness.state_mut();
    scene.window.show_joint(&mut scene.host, 3);
    stage.run();
    assert!(stage.shows("Verbindung #3"));
    assert_eq!(stage.host().selection(), [0; 0], "one of the two");
    rewrite(&mut stage, "Zapfenlänge", "90\n");
    let edited = json!({"joint": 3, "params": {"length": 90.0}});
    assert_eq!(stage.last(), ("joint.edit", edited));
    assert_eq!(stage.window().marks().partners, [4, 1]);
    // An element takes the place of the joint.
    stage.host().select(&[2]);
    stage.run();
    assert_eq!(stage.window().marks(), Marks::default());

    for x in [0, 100, 200] {
        let line = json!({"from": [x, 0, 0], "to": [x, 900, 0]});
        stage.host().run("aid.line", &line);
    }
    stage.run();
    let choose = |stage: &mut Stage, aids: &[u64], mode| {
        let scene = stage.harness.state_mut();
        scene.window.choose_aids(&mut scene.host, aids, mode);
        stage.run();
    };
    choose(&mut stage, &[1, 2], Choose::Only);
    choose(&mut stage, &[2], Choose::Remove);
    // The list marks what was clicked in the view, and the other way round.
    stage.press(Key::F4).tab("Hilfen");
    let line = |stage: &Stage, id: u64| {
        let label = format!("Hilfslinie {id}");
        let row = stage.harness.get_by_role_and_label(Role::Row, &label);
        row.accesskit_node().toggled() == Some(Toggled::True)
    };
    assert!(line(&stage, 1) && !line(&stage, 2));
    stage.click("Hilfslinie 3");
    assert_eq!(stage.window().marks().aids, [3]);
    stage.click("Hilfslinie 1").press(Key::F4);
    assert!(stage.shows("Hilfslinie") && stage.shows("900 mm"));
    stage.press(Key::Delete);
    assert_eq!(stage.last(), ("aid.delete", json!({"aid": 1})));
    assert_eq!(stage.window().marks(), Marks::default());
    // The command asks, and a click answers.
    stage.write("hilfeweg\n");
    assert!(stage.pick(Pick::Aid(3)));
    assert_eq!(stage.last(), ("aid.delete", json!({"aid": 3})));
    assert!(!stage.pick(Pick::Aid(2)), "nobody asks any more");
}
