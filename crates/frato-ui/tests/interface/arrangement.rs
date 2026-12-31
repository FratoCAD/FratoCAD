//! Areas, their sizes, and windows of every size.

use frato_command::{Fallback, ParamKind, ParamSpec};
use frato_ui::{SettingControl, SettingGroup, SettingRow, theme::Shade};

use super::*;

#[test]
fn the_same_work_in_two_arrangements() {
    let mut places = Vec::new();
    for settings in [Settings::default(), workbench()] {
        let mut stage = Stage::with(Host::truss(), settings, [1280.0, 800.0], 1.0);
        if !stage.shows("#2 Sparren links") {
            stage.press(Key::F4);
        }
        stage.press_with(Modifiers::COMMAND, Key::Num2);
        let tool = stage
            .harness
            .get_by_role_and_label(Role::Button, "Zapfenverbindung")
            .rect();
        places.push((stage.bar().rect(), tool, stage.viewport()));

        stage.write("balken\n0;0;0\n5000;0;0\r");
        assert_eq!(stage.last().0, "beam.create");
        stage.click("#2 Sparren links");
        rewrite(&mut stage, "Name", "Sparren\n");
        assert_eq!(stage.last().1["name"], json!("Sparren"));
        stage
            .harness
            .get_by_role_and_label(Role::Button, "Zapfenverbindung")
            .click();
        stage.run();
        assert_eq!(stage.window().running().unwrap().command, "joint.tenon");
    }
    let [
        (lower_bar, right_tool, first),
        (upper_bar, left_tool, second),
    ] = places[..]
    else {
        panic!("two arrangements");
    };
    assert!(lower_bar.top() >= first.bottom() && upper_bar.bottom() <= second.top());
    assert!(right_tool.left() >= first.right() && left_tool.right() <= second.left());
}

#[test]
fn every_area_works_on_every_side_with_and_without_scaling() {
    // The same screen at 100 and at 200 percent.
    let screens = [([1280.0, 800.0], 1.0), ([640.0, 400.0], 2.0)];
    for (index, area) in Layout::default().areas.iter().enumerate() {
        for side in area.content.sides() {
            for (size, scale) in screens {
                let mut settings = Settings::default();
                settings.layout.areas[index].put(*side);
                settings.layout.areas[index].visible = true;
                let what = format!(
                    "{:?} {side:?} {size:?}",
                    settings.layout.areas[index].content
                );
                let mut stage = Stage::with(Host::truss(), settings, size, scale);
                stage.host().select(&[4]);
                stage.write_at_once("balken\n0;\n");
                assert!(stage.shows("Der Y-Wert fehlt"), "{what}");
                let room = stage.viewport().size();
                assert!(room.x >= 240.0 && room.y >= 100.0, "{what}: {room}");
            }
        }
    }
}

/// In the least window the search and "done" stay in sight on every page, no two controls lie on each
/// other, and the last setting of a long page can be reached.
#[test]
fn the_settings_can_be_used_in_the_least_window() {
    let mut stage = Stage::with(Host::truss(), Settings::default(), [720.0, 440.0], 1.0);
    stage.press_with(Modifiers::COMMAND, Key::Comma);
    let whole = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(720.0, 440.0));
    let tabs = stage.harness.query_all_by_role(Role::Tab);
    let tabs: Vec<String> = tabs
        .filter_map(|tab| tab.accesskit_node().label())
        .collect();
    let first = tabs.iter().position(|tab| tab == "Allgemein").unwrap();
    for page in &tabs[first..] {
        stage.tab(page);
        let done = stage.harness.get_by_label("Fertig").rect();
        let search = stage.field("Einstellung suchen").rect();
        assert!(
            whole.contains_rect(done) && whole.contains_rect(search),
            "{page}"
        );
        let mut places = Vec::new();
        for role in [Role::Switch, Role::RadioButton, Role::ComboBox] {
            let nodes = stage.harness.query_all_by_role(role);
            places.extend(nodes.map(|node| (node.accesskit_node().label(), node.rect())));
        }
        for (index, (name, place)) in places.iter().enumerate() {
            let place = place.shrink(1.0);
            let on = places[index + 1..]
                .iter()
                .find(|(_, other)| other.intersects(place));
            assert!(on.is_none(), "{page}: {name:?} and {on:?}");
        }
    }
    stage.tab("Listen und Zuschnitt");
    stage.field("Sägeschnitt in Platten").scroll_to_me();
    stage.run();
    let field = stage.field("Sägeschnitt in Platten").rect();
    let done = stage.harness.get_by_label("Fertig").rect();
    assert!(whole.contains_rect(field) && field.bottom() < done.top());
}

/// Whoever types finds a setting, and what is changed there counts at once and can be put back.
#[test]
fn a_setting_is_found_changed_and_put_back() {
    const GRAIN: [ParamSpec; 1] = [ParamSpec {
        name: "grain",
        label: Text::new("Grain", "Maserung"),
        kind: ParamKind::Number,
        fallback: Fallback::Optional,
    }];
    const SWITCH: &str = "test.switch";
    const SLIDER: &str = "test.slider";
    const LORRIES: &str = "test.lorries";
    // As a file may have it that somebody wrote by hand.
    let kept = json!({"changing": {"end": "middle"}, "lists": {"board_kerf": "schmal"},
        "windows": {"bars": "viele"}});
    let kept: Settings = serde_json::from_value(kept).unwrap();
    let mut stage = Stage::with(Host::truss(), kept, [1280.0, 800.0], 1.0);
    let ordered = |stage: &Stage| {
        let scene = stage.harness.state();
        let last = scene.invoked.last().copied();
        last.zip(scene.given.last().cloned())
    };
    let rows = |is_on: bool, grain: f64| {
        let (off, on) = (json!(false), json!(true));
        let help = Text::new("One sentence.", "Ein Satz.");
        let ends = Text::new("Corners and ends", "Ecken und Enden");
        let grain_name = Text::new("Grain", "Maserung");
        let slider = SettingControl::Slider {
            low: 0.0,
            high: 100.0,
            step: 5.0,
            unit: "%",
        };
        let lorries_name = Text::new("Lorries", "Lastwagen");
        let lorries = SettingControl::Field {
            hint: Message::new("", ""),
            unit: "",
            like: Some(("load.plan", "vehicles")),
        };
        let group = SettingGroup::Mouse;
        vec![
            SettingRow::new(
                SWITCH,
                group,
                ends,
                help,
                SettingControl::Switch { off, on },
            )
            .words(Text::new("snap", "rasten"))
            .now(is_on, true)
            .by("test.toggle", ""),
            SettingRow::new(SLIDER, SettingGroup::Look, grain_name, help, slider)
                .now(grain, 50.0)
                .by("test.look", "grain"),
            SettingRow::new(LORRIES, SettingGroup::Files, lorries_name, help, lorries)
                .now("Sattel ohne Maße", "")
                .by("test.lorries", "vehicles"),
        ]
    };
    for (id, params) in [("test.toggle", &[][..]), ("test.look", &GRAIN[..])] {
        stage.window().add_command(CommandSpec {
            id,
            word: Text::new(id, id),
            label: Text::new(id, id),
            help: Text::new("", ""),
            group: CommandGroup::File,
            shortcut: None,
            params,
        });
    }
    stage.window().set_setting_rows(rows(true, 50.0));
    stage.press_with(Modifiers::COMMAND, Key::Comma);

    // The first letter already goes into the search.
    stage.write("hintergrund hell");
    assert_eq!(
        stage.field("Einstellung suchen").value().as_deref(),
        Some("hintergrund hell")
    );
    stage.click("Hintergrund und Farben: hell");
    assert_eq!(stage.window().settings().shade, Shade::Light);
    let none = "Keine Einstellung hat diese Wörter";
    let millimetres = "Maße sind immer in Millimetern.";
    for (typed, shown) in [
        ("color", "Hintergrund und Farben"),
        ("company", "Name der Firma"),
        ("Firmenlogo", "Logo"),
        ("Tastenkürzel", "Tastenbelegung"),
        ("undo", "Tastenbelegung"),
        ("Rückgängig", "Tastenbelegung"),
        ("saw cut", "Sägeschnitt in Platten"),
        ("units", millimetres),
        ("inch", millimetres),
        ("Einheit", millimetres),
        ("Zoll", millimetres),
        ("Komma", millimetres),
        ("decimal", millimetres),
        ("Quark", none),
    ] {
        stage.click("Suche leeren").write(typed);
        assert!(stage.shows(shown), "{typed}");
        assert_eq!(stage.shows(none), shown == none, "{typed}");
    }
    stage.click("Suche leeren").write("rasten ende");
    assert!(!stage.shows("Hintergrund und Farben"));
    stage.click("Ecken und Enden");
    assert_eq!(ordered(&stage), Some(("test.toggle", json!({}))));

    stage.tab("Darstellung");
    // The click marks the old number, so the new one takes its place.
    stage.field("Maserung").click();
    stage.run();
    stage.write("250\n");
    let last = ordered(&stage);
    assert_eq!(last, Some(("test.look", json!({"grain": 100.0}))));
    stage.window().set_setting_rows(rows(false, 100.0));
    stage.run();
    stage.click("Diese Seite zurücksetzen …");
    assert_eq!(ordered(&stage), last, "it asks first");
    stage.click("Zurücksetzen");
    let last = ordered(&stage);
    assert_eq!(last, Some(("test.look", json!({"grain": 50.0}))));

    // What a command refuses stays in the field, with the reason below it and not over it.
    stage.tab("Firma und Blätter");
    stage.field("Anschrift").click();
    stage.run();
    stage.write("a; b; c; d; e\n");
    let field = stage.field("Anschrift");
    assert_eq!(field.value().as_deref(), Some("a; b; c; d; e"));
    let reason = "Die Anschrift hat höchstens";
    assert_eq!(stage.harness.query_all_by_label_contains(reason).count(), 1);

    // What the session would refuse is not kept, and what a file brought along is told to be of no use.
    stage.tab("Listen und Zuschnitt");
    for (field, text) in [("Besäumen vorn", "-5"), ("Formate am Lager", "-3x5")] {
        stage.field(field).click();
        stage.run();
        stage.write(&format!("{text}\n"));
        assert_eq!(stage.field(field).value().as_deref(), Some(text));
    }
    let lists = &stage.window().settings().lists;
    assert!(lists.trim.is_empty() && lists.boards.is_empty());
    for reason in ["darf nicht negativ sein", "kein Format in mm"] {
        assert_eq!(stage.harness.query_all_by_label_contains(reason).count(), 1);
    }
    for (page, value) in [
        ("Zeichnen", "keine dieser Antworten"),
        ("Zeichnen", "Nenn die Felder nebeneinander"),
        ("Dateien", "Das wird nicht benutzt: "),
        ("Listen und Zuschnitt", "Das wird nicht benutzt: "),
    ] {
        stage.tab(page);
        assert_eq!(stage.harness.query_all_by_label_contains(value).count(), 1);
    }

    stage.tab("Allgemein");
    assert_eq!(stage.window().settings().shade, Shade::Light);
    // It follows Windows until somebody chooses, here by the word of the command, and again once it is put back.
    stage.harness.input_mut().system_theme = Some(egui::Theme::Dark);
    stage.click("Hintergrund und Farben: Zurück auf „wie Windows“");
    stage.run();
    assert_eq!(stage.window().settings().shade, Shade::Dark);
    stage.harness.input_mut().system_theme = Some(egui::Theme::Light);
    stage.run();
    assert_eq!(stage.window().settings().shade, Shade::Light);
    stage.press(Key::Escape);
    stage.write("farben\n");
    assert_eq!(stage.window().settings().shade, Shade::Dark);
    stage.press_with(Modifiers::COMMAND, Key::Comma);
    stage.press(Key::Escape);
    assert!(!stage.shows("Hintergrund und Farben"));
}

/// The system can make the window as small as it likes, whatever the program asks for.
#[test]
fn no_size_of_the_window_ends_the_program() {
    for size in [
        [720.0, 440.0],
        [719.0, 700.0],
        [320.0, 1000.0],
        [1000.0, 300.0],
        [2000.0, 90.0],
        [60.0, 60.0],
        [1.0, 1.0],
        [7680.0, 440.0],
    ] {
        for scale in [1.0, 2.5] {
            let mut settings = Settings::default();
            for area in &mut settings.layout.areas {
                area.visible = true;
                // Dragged to its end in a large window.
                area.height = 4000.0;
            }
            let mut stage = Stage::with(Host::truss(), settings, size, scale);
            stage.host().select(&[4]);
            for line in [
                "balken\n0;\n",
                "einstellungen\n",
                "tasten\n",
                "suchen\n",
                "anordnung\n",
            ] {
                stage.write_at_once(line);
                stage.press(Key::Escape);
                stage.press(Key::Escape);
            }
            stage.window().error(Message::new("wrong", "falsch"));
            stage.run();
        }
    }
}

#[test]
fn nothing_reaches_beyond_a_window_of_the_least_width() {
    for language in [Language::German, Language::English] {
        let settings = Settings {
            language,
            ..Settings::default()
        };
        let mut stage = Stage::with(Host::truss(), settings, [720.0, 700.0], 1.0);
        stage.host().select(&[4]);
        stage.run();
        for role in [Role::TextInput, Role::Button] {
            for node in stage.harness.query_all_by_role(role) {
                let (place, label) = (node.rect(), node.accesskit_node().label());
                assert!(place.right() <= 720.0, "{language:?}: {label:?} {place}");
            }
        }
    }
}

#[test]
fn areas_are_moved_hidden_and_resized_by_hand() {
    let mut stage = Stage::new(Host::truss());
    let usual = stage.viewport();
    stage.press(Key::F4);
    let with_lists = stage.viewport();
    assert!(with_lists.bottom() < usual.bottom());
    let edge = pos2(with_lists.center().x, with_lists.bottom());
    stage.harness.drag_at(edge);
    stage.run();
    stage.harness.hover_at(edge - vec2(0.0, 60.0));
    stage.run();
    stage.harness.drop_at(edge - vec2(0.0, 60.0));
    stage.run();
    assert_eq!(stage.viewport().bottom(), with_lists.bottom() - 60.0);
    stage.press(Key::F4);
    assert_eq!(stage.viewport(), usual);

    let place = |stage: &Stage, role: Role, label: &str| {
        let node = stage.harness.get_by_role_and_label(role, label);
        node.rect().center()
    };
    let tool = |stage: &Stage| place(stage, Role::Button, "Schieben");
    let properties = |stage: &Stage| place(stage, Role::Heading, "Nichts ausgewählt");
    assert!(tool(&stage).y < properties(&stage).y);
    stage.write("anordnung\n");
    stage.click("Eigenschaften: weiter nach außen");
    assert_eq!(stage.viewport(), usual, "still one column");
    assert!(tool(&stage).y > properties(&stage).y);
    stage.click("Werkzeuge: in einer Spalte mit Eigenschaften");
    assert!(stage.viewport().right() < usual.right(), "two columns");
    stage.click("Werkzeuge: Links");
    assert!(tool(&stage).x < stage.viewport().left());
    stage.click("Wie geliefert");
    assert_eq!(stage.viewport(), usual);
}

/// What people look for stands where they look: tipping beside turning, copying and pasting by the names of every
/// program, and what is printed or sent first among the evaluations, with room for the words.
#[test]
fn the_usual_commands_stand_where_people_look_for_them() {
    let rect = |stage: &Stage, label: &str| {
        let node = stage.harness.get_by_role_and_label(Role::Button, label);
        node.rect()
    };
    let mut stage = Stage::new(Host::truss());
    stage.press_with(Modifiers::COMMAND, Key::Num1);
    let (turn, tip) = (rect(&stage, "Drehen"), rect(&stage, "Kippen"));
    let is_beside = (tip.top() - turn.top()).abs() < 1.0 || tip.top() - turn.bottom() < 1.0;
    assert!(is_beside, "{turn} {tip}");
    stage.press_with(Modifiers::COMMAND, Key::A);
    stage.click("In die Zwischenablage");
    assert_eq!(stage.last().0, "clipboard.copy");

    stage.press_with(Modifiers::COMMAND, Key::Num4);
    let mut above = 0.0;
    for label in [
        "Liste ausgeben",
        "Bestellliste",
        "Einzelteilblätter",
        "Alle Pläne",
    ] {
        let own = rect(&stage, label);
        assert!(own.width() > 60.0, "{label} without its word: {own}");
        assert!(own.top() >= above, "{label}");
        above = own.top();
    }
    let checks = rect(&stage, "Auf Kollisionen prüfen");
    assert!(checks.top() > above && checks.width() > 60.0, "{checks}");
    stage.click("Bestellliste").write("\r");
    let name = stage.asked().and_then(|asked| asked.file_name);
    assert!(name.is_some_and(|name| name.contains("Bestellliste")));

    // 1280 x 720 on a screen at 125 percent: what is handed out keeps its words among pictures.
    let settings = Settings::default();
    let mut stage = Stage::with(Host::truss(), settings, [1024.0, 576.0], 1.25);
    stage.press_with(Modifiers::COMMAND, Key::Num4);
    for label in ["Liste ausgeben", "Bestellliste"] {
        let own = rect(&stage, label);
        assert!(own.width() > 60.0, "{label} without its word: {own}");
    }
}

/// The application supplies the view commands; the session alone would leave room for all words.
#[test]
fn the_plane_and_both_measures_stay_in_reach_on_a_short_screen() {
    for shade in [Shade::Light, Shade::Dark] {
        let settings = Settings {
            shade,
            ..Settings::default()
        };
        let mut stage = Stage::with(Host::truss(), settings, [1024.0, 640.0], 1.25);
        for id in [
            "view.top",
            "view.front",
            "view.right",
            "view.space",
            "view.fit",
            "view.projection",
            "view.axis_colours",
            "view.part_axes",
            "view.back",
            "view.left",
            "view.wireframe",
            "view.hidden_lines",
            "view.colour",
            "view.material",
            "view.section",
            "view.section_off",
            "view.plane_face",
            "view.plane_off",
            "view.plane_view",
            "view.plane_points",
            "view.measure",
        ] {
            stage.window().add_command(CommandSpec {
                id,
                word: Text::new(id, id),
                label: Text::new(id, id),
                help: Text::new(id, id),
                group: CommandGroup::Edit,
                shortcut: None,
                params: &[],
            });
        }
        stage.run();
        let view = stage.viewport();
        // 1024 less the 152 and 316 columns. The named rows span 152 less two 2-point margins.
        assert!(view.width() >= 556.0, "{view}");
        for label in ["view.plane_face", "view.measure", "Winkel messen"] {
            let rect = stage
                .harness
                .get_by_role_and_label(Role::Button, label)
                .rect();
            assert!(
                rect.width() >= 147.0 && rect.bottom() <= view.bottom(),
                "{label}: {rect}"
            );
        }
        stage.window().take_over("measure.angle");
        stage.click("view.measure").click("Winkel messen");
        assert_eq!(
            stage.harness.state().invoked,
            ["view.measure", "measure.angle"]
        );
        assert!(stage.harness.query_by_label("view.back").is_none());
        stage.click("Sicht: mehr");
        assert!(stage.harness.query_by_label("view.back").is_some());
    }
}

const HELP: Text = Text::new("Help", "Hilfe");

/// Five things stand at the top right, always in the same order, and agents only while they may work.
#[test]
fn the_bar_ends_with_the_same_five_at_every_size() {
    let bar = [
        Text::new("Find a command", "Befehl suchen"),
        HELP,
        Text::new("Lists", "Listen"),
        Text::new("Properties", "Eigenschaften"),
        Text::new("Settings …", "Einstellungen …"),
    ];
    let agents = Text::new("Agents may work here", "Agenten dürfen hier arbeiten");
    for size in [[1024.0, 640.0], [1280.0, 720.0], [1920.0, 1080.0]] {
        for language in [Language::German, Language::English] {
            for shade in [Shade::Light, Shade::Dark] {
                let settings = Settings {
                    language,
                    shade,
                    ..Settings::default()
                };
                let mut host = Host::truss();
                host.announce(CommandSpec {
                    id: "agents.connect",
                    word: Text::new("agents", "agenten"),
                    label: Text::new("AI agents", "KI-Agenten"),
                    help: Text::new("Lets them work.", "Lässt sie arbeiten."),
                    group: CommandGroup::File,
                    shortcut: None,
                    params: &[],
                });
                let mut stage = Stage::with(host, settings, size, 1.0);
                let in_bar = |stage: &Stage| {
                    let buttons = stage.harness.query_all_by_role(Role::Button);
                    let buttons = buttons.filter(|button| button.rect().top() < 40.0);
                    let mut places: Vec<(f32, f32, String)> = buttons
                        .map(|button| {
                            let (rect, node) = (button.rect(), button.accesskit_node());
                            (rect.left(), rect.right(), node.label().unwrap_or_default())
                        })
                        .collect();
                    places.sort_by(|a, b| a.0.total_cmp(&b.0));
                    assert!(places.is_sorted_by(|a, b| a.1 <= b.0), "{places:?}");
                    assert!(places.last().unwrap().1 <= size[0]);
                    let names: Vec<String> = places.into_iter().map(|place| place.2).collect();
                    names
                };
                let mut wanted = bar.map(|text| text.get(language).to_owned()).to_vec();
                let names = in_bar(&stage);
                assert!(names.ends_with(&wanted), "{size:?}: {names:?}");
                assert!(!names.contains(&agents.get(language).to_owned()));
                stage.window().set_switched(&["agents.connect"]);
                stage.run();
                wanted.insert(1, agents.get(language).to_owned());
                let names = in_bar(&stage);
                assert!(names.ends_with(&wanted), "{size:?}: {names:?}");
            }
        }
    }
}

#[test]
fn every_command_has_a_button_in_sight() {
    for language in [Language::German, Language::English] {
        let settings = Settings {
            language,
            ..Settings::default()
        };
        let mut host = Host::truss();
        // Commands that come later need nothing from the window.
        for (id, group) in [
            ("file.later", CommandGroup::File),
            ("edit.later", CommandGroup::Edit),
            ("roof.later", CommandGroup::Create),
            ("modify.later", CommandGroup::Modify),
            ("joint.later", CommandGroup::Joint),
            ("list.later", CommandGroup::List),
            ("agents.connect", CommandGroup::File),
        ] {
            host.announce(CommandSpec {
                id,
                word: Text::new("later", "später"),
                label: Text::new(id, id),
                help: Text::new("Comes later.", "Kommt später."),
                group,
                shortcut: None,
                params: &[],
            });
        }
        let mut stage = Stage::with(host, settings, [1280.0, 800.0], 1.0);
        // There is a button for each way of showing.
        // The dialog behind the buttons for the firm and the title block has these.
        let in_dialog = [
            "project.change_delete",
            "sheet.logo",
            "sheet.logo_delete",
            "sheet.setup",
            "sheet.title_delete",
            "sheet.titles",
            "file.export_titles",
            "file.import_titles",
            // The row over an open plan and the properties of a view have these.
            "drawing.view_add",
            "drawing.view_edit",
            "drawing.view_delete",
            "drawing.arrange",
            "drawing.measure",
            // A right click on the tab of the view.
            "view.rename",
            // The properties of a dimension on a plan.
            "drawing.set",
            "drawing.group",
            "drawing.copy_things",
            "drawing.order",
            "drawing.symbol_save",
            // The bar beside an open plan.
            "drawing.line",
            "drawing.shape",
            "drawing.area",
            "drawing.text",
            "drawing.note",
            "drawing.sign",
            "drawing.picture",
            "drawing.symbol_put",
        ];
        let mut unseen: Vec<&str> = stage
            .harness
            .state()
            .host
            .specs()
            .iter()
            .filter(|spec| spec.id != "edit.show" && !in_dialog.contains(&spec.id))
            .map(|spec| spec.label.get(language))
            .collect();
        for area in [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5] {
            stage.press_with(Modifiers::COMMAND, area);
            let heading = texts_of_empty_inspector(language);
            let properties = stage.harness.get_by_role_and_label(Role::Heading, heading);
            let (below, view) = (properties.rect().top(), stage.viewport());
            let buttons = stage.harness.query_all_by_role(Role::Button);
            let in_sight = buttons.filter(|button| {
                let rect = button.rect();
                let lowest = if rect.right() <= view.left() {
                    view.bottom()
                } else {
                    below
                };
                rect.bottom() <= lowest
            });
            let names = in_sight.map(|button| button.accesskit_node().label().unwrap_or_default());
            let mut names: Vec<String> = names.collect();
            // What nobody needs every day stands behind "more", which is in sight.
            // The help has a button of its own.
            let more = [": mehr", ": more"];
            let more = |name: &&String| {
                *name == HELP.get(language) || more.iter().any(|end| name.ends_with(end))
            };
            let menus: Vec<String> = names.iter().filter(more).cloned().collect();
            for menu in menus {
                stage.click(&menu);
                let entries = stage.harness.query_all_by_role(Role::Button);
                let entries = entries.filter_map(|entry| entry.accesskit_node().label());
                names.extend(entries);
                stage.press(Key::Escape);
            }
            unseen.retain(|label| {
                let is_it = |name: &String| {
                    let rest = name.strip_prefix(label);
                    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(": "))
                };
                !names.iter().any(is_it)
            });
        }
        assert_eq!(unseen, [""; 0]);
    }
}

#[test]
fn the_area_one_works_in_is_kept() {
    let mut stage = Stage::new(Host::truss());
    let tool = |stage: &Stage| stage.shows("Zapfenverbindung");
    assert!(!tool(&stage));
    stage.click("Verbinden");
    assert!(tool(&stage));
    // Fitting one timber to another is looked for here as well as among the cuts.
    assert!(stage.shows("Anpassen"));
    let settings = stage.window().settings().clone();
    let mut stage = Stage::with(Host::truss(), settings, [1280.0, 800.0], 1.0);
    assert!(tool(&stage));
    // A command runs from any area, and a tool column with tools for one area needs no choice.
    stage.write("balken 0;0;0 5000;0;0\n");
    assert_eq!(stage.last().0, "beam.create");
    assert!(tool(&stage));
}

fn texts_of_empty_inspector(language: Language) -> &'static str {
    match language {
        Language::German => "Nichts ausgewählt",
        Language::English => "Nothing selected",
    }
}

#[test]
fn an_area_without_commands_takes_no_room() {
    let mut settings = Settings::default();
    let usual = Stage::with(Host::truss(), settings.clone(), [1280.0, 800.0], 1.0).viewport();
    let groups = Area::new(Content::tools(&[ToolGroup::Group]), Side::Left);
    settings.layout.areas.push(groups);
    let mut stage = Stage::with(Host::truss(), settings, [1280.0, 800.0], 1.0);
    assert_eq!(stage.viewport(), usual);
    stage.write("anordnung\n");
    assert!(!stage.shows("Gruppen: Links"));
}

// New elements
