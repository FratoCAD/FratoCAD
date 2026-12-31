//! Part lists, materials, boards and bars.

use super::*;

#[test]
fn lists_and_selection_stay_in_step() {
    let mut stage = Stage::new(Host::truss());
    stage.press(Key::F4).press(Key::F6);
    for (modifiers, key, expected) in [
        (Modifiers::NONE, Key::ArrowDown, vec![2]),
        (Modifiers::SHIFT, Key::ArrowDown, vec![2, 3]),
        (Modifiers::NONE, Key::End, vec![8]),
        (Modifiers::COMMAND, Key::A, vec![1, 2, 3, 4, 5, 6, 7, 8]),
    ] {
        stage.press_with(modifiers, key);
        assert_eq!(stage.host().selection(), expected, "{key:?}");
    }
    for (row, modifiers, expected) in [
        ("#2 Sparren links", Modifiers::NONE, vec![2]),
        ("#4 Hängepfosten", Modifiers::SHIFT, vec![2, 3, 4]),
        ("#3 Sparren rechts", Modifiers::COMMAND, vec![2, 4]),
    ] {
        let rows = &stage.harness;
        rows.get_by_role_and_label(Role::Row, row)
            .click_modifiers(modifiers);
        stage.run();
        assert_eq!(stage.host().selection(), expected, "{row}");
    }
    // Clicks on the head sort: shortest first, longest first, order of the model.
    for (head, first) in [
        ("Länge", 7),
        ("Länge aufsteigend", 1),
        ("Länge absteigend", 1),
    ] {
        stage
            .harness
            .get_by_role_and_label(Role::ColumnHeader, head)
            .click();
        stage.run();
        stage.press(Key::Home);
        assert_eq!(stage.host().selection(), [first]);
    }
    // The numbers for the order stand beside those for production once there are any.
    let order = "Best.-Nr.";
    assert!(!stage.shows(order) && !stage.shows("Bestellnummer"));
    stage
        .host()
        .run("list.number", &json!({"purpose": "order"}));
    stage.run();
    assert!(stage.shows(order) && stage.shows("Bestellnummer"));
    // So does the storey. What has none stands last.
    let is_there = |stage: &Stage| {
        let mut heads = stage.harness.query_all_by_role(Role::ColumnHeader);
        heads.any(|head| head.accesskit_node().label().as_deref() == Some("Geschoss"))
    };
    assert!(!is_there(&stage));
    for (element, name) in [(1, "EG"), (5, "DG")] {
        let storey = json!({"elements": [element], "name": name});
        stage.host().run("storey.name", &storey);
    }
    stage.run();
    assert!(is_there(&stage));
    let head = &stage.harness;
    head.get_by_role_and_label(Role::ColumnHeader, "Geschoss")
        .click();
    stage.run();
    stage.press(Key::Home);
    assert_eq!(stage.host().selection(), [5]);
}

/// One's own rows stand on top, then solid and glued timber, although names with A to Z would mix them.
/// The list can be narrowed to one kind.
#[test]
fn materials_stand_by_kind_with_timber_first() {
    let mut stage = with_lists(Host::truss());
    let own = json!({"name": "Zwischenlage", "density": 40, "kind": "insulation"});
    stage.host().run("material.set", &own);
    stage.tab("Materialien");
    let kinds = |stage: &mut Stage| -> Vec<(String, &'static str)> {
        let materials = stage.host().materials();
        let rows = stage.harness.query_all_by_role(Role::Row);
        let mut rows: Vec<(f32, String)> = rows
            .filter_map(|row| Some((row.rect().top(), row.accesskit_node().label()?)))
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        let kind = |name: String| {
            let of = |row: &&frato_command::MaterialView| row.name_de == name || row.name == name;
            let kind = materials.iter().find(of).map(|row| row.kind);
            Some((name, kind?))
        };
        rows.into_iter()
            .filter_map(|(_, name)| kind(name))
            .collect()
    };
    let mut seen = kinds(&mut stage);
    assert_eq!(seen[0].0, "Zwischenlage");
    let materials = stage.host().materials();
    let count = |kind| materials.iter().filter(|row| row.kind == kind).count();
    let (solid, glued) = (count("solid"), count("glued"));
    assert!(solid > 0 && glued > 0);
    // Page through both groups. Adjacent pages can share rows at their edges.
    click_row(&mut stage, &seen[1].0);
    while seen.len() < 1 + solid + glued {
        stage.press(Key::PageDown);
        let before = seen.len();
        for row in kinds(&mut stage) {
            if !seen.contains(&row) {
                seen.push(row);
            }
        }
        assert!(seen.len() > before, "{seen:?}");
    }
    let order = seen.iter().skip(1).map(|(_, kind)| *kind);
    let expected = std::iter::repeat_n("solid", solid).chain(std::iter::repeat_n("glued", glued));
    assert!(order.take(solid + glued).eq(expected), "{seen:?}");
    stage.press(Key::Home);
    choose_in_box(&mut stage, "Zeigen", "Dämmstoff");
    let seen = kinds(&mut stage);
    assert!(seen.len() > 5 && seen.iter().all(|(_, kind)| *kind == "insulation"));
    click_row(&mut stage, &seen[0].0);
    stage.press(Key::End);
    click_row(&mut stage, "Zellulosedämmung");
    // The window is narrow, and no field reaches beyond the lists, which end where the model does.
    let end = stage.viewport().right();
    let fields = stage.harness.query_all_by_role(Role::TextInput);
    let fields = fields.filter_map(|field| {
        let name = field.accesskit_node().label()?;
        name.starts_with("Material: ")
            .then(|| (field.rect().right(), name))
    });
    let fields: Vec<(f32, String)> = fields.collect();
    assert!(fields.len() > 8, "{fields:?}");
    assert!(
        fields.iter().all(|(right, _)| *right <= end),
        "{fields:?} {end}"
    );
    // A value is taken away by an empty field.
    for (field, key, nothing) in [
        ("Material: Diffusionswiderstand µ", "mu", json!("")),
        ("Material: Wärmeleitfähigkeit λ, W/(mK)", "lambda", json!(0)),
    ] {
        rewrite(&mut stage, field, "");
        stage.press(Key::Backspace).press(Key::Enter);
        let told = json!({"name": "Cellulose insulation", key: nothing});
        assert_eq!(stage.last(), ("material.set", told));
        assert_eq!(stage.field(field).value().unwrap_or_default(), "");
    }
    let field = "Material: Wärmeleitfähigkeit λ, W/(mK)";
    let before = stage.commands().len();
    rewrite(&mut stage, "Material: Preis", "1.250");
    stage.press(Key::Enter);
    assert_eq!(stage.commands().len(), before);
    assert!(stage.shows("1250 oder 1,25?"));
    // Both decimal marks work in this field: 35 thousandths and 1 + 250 thousandths.
    for (typed, value) in [("0.035", 0.035), ("1.250", 1.25), ("0,035", 0.035)] {
        rewrite(&mut stage, field, typed);
        stage.press(Key::Enter);
        assert_eq!(
            stage.last(),
            (
                "material.set",
                json!({"name": "Cellulose insulation", "lambda": value})
            )
        );
    }
}

#[test]
fn a_list_follows_the_original_view_through_several_renames_between_frames() {
    let mut stage = posts_in_the_list();
    // Both names have changed before the window sees them. P now means tie beams.
    for (name, to) in [("P", "C"), ("D", "P")] {
        stage
            .host()
            .run("view.rename", &json!({"name": name, "to": to}));
    }
    stage.run();
    stage.tab("Stücklisten");
    check_posts(&mut stage, "C");
    // Saving over it keeps the choice. Undo and redo of a rename do too.
    stage.host().run(
        "view.save",
        &json!({"name":"C", "by":"name", "text":"Hängepfosten", "scene":{"zoom":2}}),
    );
    stage
        .host()
        .run("view.rename", &json!({"name":"C", "to":"X"}));
    stage
        .host()
        .run("view.rename", &json!({"name":"P", "to":"Y"}));
    stage.run();
    check_posts(&mut stage, "X");
    for (command, name) in [("edit.undo", "C"), ("edit.redo", "X")] {
        for _ in 0..2 {
            stage.host().run(command, &json!({}));
        }
        stage.run();
        check_posts(&mut stage, name);
    }
    // On reopening, only the saved name can bring back the same choice.
    let path = host::folder().join("Posts.frato");
    stage.host().run("file.save", &json!({"path":path}));
    stage.host().run("file.open", &json!({"path":path}));
    stage.run();
    check_posts(&mut stage, "X");
}

fn posts_in_the_list() -> Stage {
    let mut stage = with_lists(Host::truss());
    stage.tab("Stücklisten");
    for (name, text) in [("P", "Hängepfosten"), ("D", "Zerrbalken")] {
        stage
            .host()
            .run("view.save", &json!({"name":name, "by":"name", "text":text}));
    }
    stage.run();
    choose(&mut stage, "Gemerkte Ansicht", "P");
    stage.tab("Meldungen");
    stage
}

fn check_posts(stage: &mut Stage, name: &str) {
    assert!(
        stage.shows("Hängepfosten") && !stage.shows("Zerrbalken"),
        "{name}"
    );
    let path = host::folder().join("Posts.csv");
    stage.click("Liste ausgeben …");
    stage.reply(FileReply::Chosen(path.clone()));
    assert_eq!(
        stage.last(),
        (
            "list.export",
            json!({"layout":"production","view":name,"path":path})
        )
    );
}

#[test]
fn a_hidden_list_recognises_an_undone_deletion_but_not_a_reused_name() {
    let mut stage = posts_in_the_list();
    stage.host().run("view.delete", &json!({"name":"P"}));
    stage.run();
    stage.host().run("edit.undo", &json!({}));
    stage.run();
    stage.tab("Stücklisten");
    check_posts(&mut stage, "P");
    stage.tab("Meldungen");
    stage.host().run("view.delete", &json!({"name":"P"}));
    stage.host().run(
        "view.save",
        &json!({"name":"P", "by":"name", "text":"Zerrbalken"}),
    );
    stage.run();
    stage.tab("Stücklisten");
    assert!(stage.shows("Hängepfosten") && stage.shows("Zerrbalken"));
}

/// The two purlins are one row in every list. Which of them are selected can be seen there.
#[test]
fn a_part_list_leads_to_its_parts_and_is_written() {
    let mut stage = with_lists(Host::truss());
    stage.tab("Stücklisten");
    let is_marked = |stage: &Stage, part| row(stage, part).accesskit_node().toggled();
    row(&stage, "Pfette").click();
    stage.run();
    assert_eq!(stage.host().selection(), [5, 6]);
    assert_eq!(is_marked(&stage, "Pfette"), Some(Toggled::True));
    stage.host().select(&[4, 5]);
    stage.run();
    assert_eq!(
        is_marked(&stage, "Pfette"),
        Some(Toggled::False),
        "one of two"
    );
    assert_eq!(is_marked(&stage, "Hängepfosten"), Some(Toggled::True));
    // Enter, like a double click, also shows them in the model.
    row(&stage, "Pfette").click();
    stage.run();
    assert_eq!(stage.harness.state().look_at, None);
    stage.press(Key::Enter);
    let look_at = stage.harness.state().look_at.clone();
    assert_eq!(look_at.unwrap().elements, [5, 6]);

    choose(&mut stage, "Gruppe", "Pfetten");
    assert!(!stage.shows("Hängepfosten"));
    choose(&mut stage, "Gruppe", "Alle Gruppen");
    // Storeys can be chosen as soon as a part has one, the lowest first. Of the two purlins one is in it.
    let of_storeys = |stage: &Stage| {
        let lists = stage.harness.query_all_by_role(Role::ComboBox);
        let mut labels = lists.filter_map(|list| list.accesskit_node().label());
        labels.any(|label| label == "Geschoss")
    };
    assert!(!of_storeys(&stage));
    stage
        .host()
        .run("storey.name", &json!({"elements": [4, 5], "name": "DG"}));
    stage
        .host()
        .run("storey.name", &json!({"elements": [1], "name": "EG"}));
    stage.run();
    choose(&mut stage, "Geschoss", "DG");
    assert!(stage.shows("Hängepfosten") && !stage.shows("Zerrbalken"));
    row(&stage, "Pfette").click();
    stage.run();
    assert_eq!(stage.host().selection(), [5]);
    let path = host::folder().join("Geschoss.csv");
    stage.click("Liste ausgeben …");
    stage.reply(FileReply::Chosen(path.clone()));
    let written = json!({"layout": "production", "storey": "DG", "path": path});
    assert_eq!(stage.last(), ("list.export", written));
    choose(&mut stage, "Geschoss", "Alle Geschosse");
    // With the tick, what is hidden is in no row. It is there as soon as something is hidden.
    let ticks = |stage: &Stage| {
        stage
            .harness
            .query_by_label("Nur sichtbare Teile")
            .is_some()
    };
    assert!(!ticks(&stage));
    let hide = json!({"elements": [4], "mode": "hide"});
    stage.host().run("edit.show", &hide);
    stage.run();
    assert!(stage.shows("Hängepfosten"));
    stage.click("Nur sichtbare Teile");
    assert!(stage.shows("Zerrbalken") && !stage.shows("Hängepfosten"));
    stage.click("Liste ausgeben …");
    stage.reply(FileReply::Chosen(path.clone()));
    let written = json!({"layout": "production", "parts": "visible", "path": path});
    assert_eq!(stage.last(), ("list.export", written));
    stage.host().run("edit.show", &json!({"mode": "all"}));
    stage.run();
    assert!(stage.shows("Hängepfosten"), "the rows follow");
    stage.click("Nur sichtbare Teile");
    assert!(!ticks(&stage));
    // Or every storey gets a table of its own in the file, which the rows here do not show.
    choose(&mut stage, "Tabellen", "Je Geschoss eine");
    assert!(stage.shows("Zerrbalken") && stage.shows("Hängepfosten"));
    stage.click("Liste ausgeben …");
    stage.reply(FileReply::Chosen(path.clone()));
    let written = json!({"layout": "production", "each": "storey", "path": path});
    assert_eq!(stage.last(), ("list.export", written));
    choose(&mut stage, "Tabellen", "Eine Tabelle");
    // So can a saved view. Rooms are in none, and the choice comes back with the list of the parts.
    let view = json!({"name": "Pfosten", "by": "name", "text": "Hängepfosten"});
    stage.host().run("view.save", &view);
    stage.run();
    choose(&mut stage, "Gemerkte Ansicht", "Pfosten");
    assert!(stage.shows("Hängepfosten") && !stage.shows("Zerrbalken"));
    choose(&mut stage, "Stücklisten", "Raumliste");
    stage.click("Liste ausgeben …");
    stage.reply(FileReply::Chosen(path.clone()));
    assert_eq!(
        stage.last(),
        ("list.export", json!({"layout": "rooms", "path": path}))
    );
    choose(&mut stage, "Stücklisten", "Produktionsliste");
    stage.click("Liste ausgeben …");
    stage.reply(FileReply::Chosen(path.clone()));
    let written = json!({"layout": "production", "view": "Pfosten", "path": path});
    assert_eq!(stage.last(), ("list.export", written));
    // The choice goes along with another name, and back with undo.
    for (id, params, name) in [
        (
            "view.rename",
            json!({"name": "Pfosten", "to": "Stiele"}),
            "Stiele",
        ),
        ("edit.undo", json!({}), "Pfosten"),
    ] {
        stage.host().run(id, &params);
        stage.run();
        stage.click("Liste ausgeben …");
        stage.reply(FileReply::Chosen(path.clone()));
        let written = json!({"layout": "production", "view": name, "path": path});
        assert_eq!(stage.last(), ("list.export", written));
    }
    // A name can be taken by another view before the list is shown again.
    stage.tab("Meldungen");
    let other = json!({"name": "D", "by": "name", "text": "Zerrbalken"});
    stage.host().run("view.save", &other);
    stage.run();
    for (name, to) in [("Pfosten", "B"), ("B", "C"), ("D", "B")] {
        stage
            .host()
            .run("view.rename", &json!({"name": name, "to": to}));
        stage.run();
    }
    stage.tab("Stücklisten");
    assert!(stage.shows("Hängepfosten") && !stage.shows("Zerrbalken"));
    stage.click("Liste ausgeben …");
    stage.reply(FileReply::Chosen(path.clone()));
    let written = json!({"layout": "production", "view": "C", "path": path});
    assert_eq!(stage.last(), ("list.export", written));
    stage.host().run("view.delete", &json!({"name": "C"}));
    stage.run();
    assert!(stage.shows("Hängepfosten") && stage.shows("Zerrbalken"));
    // A storey that is gone is none to choose any more.
    stage
        .host()
        .run("storey.name", &json!({"elements": [1, 4, 5], "name": ""}));
    stage.run();
    assert!(!of_storeys(&stage) && stage.shows("Zerrbalken"));
    // What the written list would say about its numbers stands above the rows.
    let unnumbered = "1 Teil hat noch keine Nummer";
    assert!(!stage.shows(unnumbered));
    let more = json!({"start": [0, 9000, 0], "end": [1000, 9000, 0], "name": "Wechsel"});
    stage.host().run("beam.create", &more);
    stage.run();
    assert!(stage.shows("Wechsel"), "a new part has its row at once");
    assert!(stage.shows(unnumbered));
    choose(&mut stage, "Gruppe", "Pfetten");
    stage.host().select(&[]);
    choose(&mut stage, "Stücklisten", "Bestellliste");
    // It has no names, only what one orders.
    row(&stage, "C24").click();
    stage.run();
    assert_eq!(stage.host().selection(), [5, 6]);
    stage.click("Liste ausgeben …");
    let name = stage.asked().unwrap().file_name.unwrap();
    assert!(name.contains("Bestellliste"), "{name}");
    let path = host::folder().join("Liste.xlsx");
    stage.reply(FileReply::Chosen(path.clone()));
    // In the language of the window, as all lists are.
    let written = json!({"layout": "order", "group": "Pfetten", "path": path});
    assert_eq!(stage.last(), ("list.export", written));
    // The rows change with the tick, and the file is what they show.
    stage.click("Nach Elementen");
    assert!(stage.shows("Σ ohne Element"));
    stage.click("Liste ausgeben …");
    stage.reply(FileReply::Chosen(path.clone()));
    let written = json!({"layout": "order", "group": "Pfetten", "by_element": true, "path": path});
    assert_eq!(stage.last(), ("list.export", written));

    // Assemblies have a tick as soon as there is one.
    stage.click("Nach Elementen");
    let ticks = |stage: &Stage| stage.harness.query_by_label("Nach Baugruppen").is_some();
    assert!(!ticks(&stage));
    let truss = json!({"elements": [1, 5], "name": "Binder"});
    stage.host().run("assembly.create", &truss);
    stage.run();
    stage.click("Nach Baugruppen");
    assert!(stage.shows("Σ Binder") && stage.shows("Σ ohne Baugruppe"));
    stage.click("Liste ausgeben …");
    stage.reply(FileReply::Chosen(path.clone()));
    let written = json!({"layout": "order", "group": "Pfetten", "by_assembly": true, "path": path});
    assert_eq!(stage.last(), ("list.export", written));

    // What the settings say about the stock is offered; what was typed is kept for the next plan.
    stage
        .window()
        .set_usual("list.cutting", "stock", Some(json!("5000 13000")));
    stage.click("Zuschnittplan");
    let stock = stage.field("Lagerlängen");
    assert_eq!(
        stock.accesskit_node().placeholder(),
        Some("eigene Materialzeile, sonst 5000 13000")
    );
    rewrite(&mut stage, "Lagerlängen", "6000");
    stage.press(Key::Enter);
    for (field, wrong, old_stock, correct, new_stock) in [
        ("Lagerlängen", "bad", "6000", "6000,0", "6000,0"),
        ("Lagerlängen", "5000,6000", "6000,0", "2400,5", "2400,5"),
        ("Sägeschnitt", "31", "2400,5", "", "2400,5"),
    ] {
        rewrite(&mut stage, field, wrong);
        stage.click("Zuschnittplan ausgeben …");
        assert_eq!(
            stage.asked().unwrap().file_name,
            Some(name.clone()),
            "no plan"
        );
        let stored = &stage.window().settings().lists;
        assert_eq!(stored.stock, old_stock);
        assert!(stored.kerf.is_empty());
        rewrite(&mut stage, field, correct);
        if correct.is_empty() {
            stage.press(Key::Backspace);
        }
        stage.press(Key::Enter);
        assert_eq!(stage.window().settings().lists.stock, new_stock);
    }
    rewrite(&mut stage, "Lagerlängen", "6000");
    // In a German length field this could mean 2400 mm, not just 2.4 mm.
    for wrong in ["schmal", "2.400"] {
        rewrite(&mut stage, "Sägeschnitt", wrong);
        stage.click("Zuschnittplan ausgeben …");
        assert_eq!(
            stage.asked().unwrap().file_name,
            Some(name.clone()),
            "no plan"
        );
        if wrong == "2.400" {
            assert!(stage.shows("2400 oder 2,4?"));
            assert!(stage.window().settings().lists.kerf.is_empty());
        }
    }
    // The usual values stand in the fields; the end is trimmed like the start.
    let hint = |stage: &Stage, field: &str| {
        let field = stage.field(field).accesskit_node();
        field.placeholder().map(str::to_owned)
    };
    assert_eq!(hint(&stage, "Besäumen vorn").as_deref(), Some("10"));
    rewrite(&mut stage, "Besäumen vorn", "20");
    assert_eq!(hint(&stage, "Besäumen hinten").as_deref(), Some("20"));
    rewrite(&mut stage, "Besäumen hinten", "0");
    rewrite(&mut stage, "Sägeschnitt", "4");
    // The plan stands there before there is a file: two purlins of 3 m from one bar, 6000 - 20 - 4 are not enough.
    assert!(stage.shows("1 × 3000,0") && stage.shows("2 Stangen"));
    stage.click("Zuschnittplan ausgeben …");
    stage.reply(FileReply::Chosen(path.clone()));
    let written = json!({"stock": "6000", "kerf": 4.0, "trim": 20.0, "trim_end": 0.0, "group": "Pfetten",
        "path": path});
    assert_eq!(stage.last(), ("list.cutting", written));
    assert_eq!(stage.window().settings().lists.stock, "6000");
    // Boards take the place of the bars, with a stock of their own. There is no panel in the truss.
    stage.click("Ganze Platten");
    assert!(stage.shows("Hier gibt es keine Teile, die aus ganzen Platten geschnitten werden."));
    let panel = json!({"origin": [0, 20000, 0], "length": 1200, "width": 2400, "name": "Platte",
        "material": "OSB/3"});
    for at in 0..2 {
        let mut panel = panel.clone();
        panel["origin"][1] = json!(20_000 + 5000 * at);
        stage.host().run("panel.create", &panel);
    }
    choose(&mut stage, "Gruppe", "Alle Gruppen");
    // 1200 + 5 + 1200 = 2405 of 2500: both come out of one board, turned, and 2500 - 2400 = 100 is left at the end.
    rewrite(&mut stage, "Plattenformate", "2500x1250");
    assert!(!stage.shows("2 × (2400 × 1200)"), "1250 is not wide enough");
    rewrite(&mut stage, "Plattenformate", "2500x2500");
    assert!(stage.shows("2 × (2400 × 1200)") && stage.shows("1 Platte zu bestellen"));
    stage.click("Platten ausgeben …");
    stage.reply(FileReply::Chosen(path.clone()));
    let written = json!({"stock": "2500x2500", "path": path});
    assert_eq!(stage.last(), ("list.boards", written));
    // The command line does not send what the settings say as if it was typed, nor the usual values instead of it.
    stage
        .window()
        .set_usual("list.cutting", "kerf", Some(json!(50.0)));
    stage.write("zuschnitt\r");
    stage.reply(FileReply::Chosen(path.clone()));
    assert_eq!(stage.last(), ("list.cutting", json!({ "path": path })));
}

/// Whoever orders boards or bars sees them without pulling the lists up first: six rows at the height the lists have at
/// first.
#[test]
fn boards_and_bars_are_in_sight_at_the_usual_height() {
    let german = [
        ("Ganze Platten", "Plattenformate", "Summe: Platten 8"),
        ("Zuschnittplan", "Lagerlängen", "Summe: "),
    ];
    let english = [
        ("Boards to order", "Sizes of the boards", "Total: Boards 8"),
        ("Cutting plan", "Stock lengths", "Total: "),
    ];
    for (language, tab, plans) in [
        (Language::German, "Stücklisten", german),
        (Language::English, "Part lists", english),
    ] {
        let mut settings = Settings {
            language,
            ..Settings::default()
        };
        settings.layout.show(&Content::Lists);
        let mut stage = Stage::with(Host::truss(), settings, [1500.0, 950.0], 1.0);
        // Each needs a board or a bar of its own.
        for at in 0..8 {
            let y = 20_000 + 5000 * at;
            let panel = json!({"origin": [0, y, 0], "length": 1500 + 10 * at, "width": 1000,
                "material": "OSB/3"});
            stage.host().run("panel.create", &panel);
            let bar = json!({"start": [0, y, 500], "end": [4000 + 10 * at, y, 500]});
            stage.host().run("beam.create", &bar);
        }
        stage.tab(tab);
        for ((plan, field, sum), stock) in plans.into_iter().zip(["2500 x 1250", "6000"]) {
            stage.click(plan);
            rewrite(&mut stage, field, stock);
            assert!(stage.shows(sum), "{plan}");
            let table = stage.harness.get_by_role_and_label(Role::Grid, plan);
            let place = table.rect();
            let rows = stage.harness.query_all_by_role(Role::Row);
            let whole = rows.filter(|row| place.expand(0.5).contains_rect(row.rect()));
            let whole = whole.count();
            assert!(whole >= 6, "{plan}: {whole} in {place:?}");
        }
    }
}

#[allow(clippy::unwrap_used)]
fn row<'a>(stage: &'a Stage, part: &str) -> egui_kittest::Node<'a> {
    let is_it = |row: &egui_kittest::Node<'_>| {
        let label = row.accesskit_node().label();
        label.is_some_and(|label| label.contains(part))
    };
    let mut rows = stage.harness.query_all_by_role(Role::Row);
    rows.find(is_it).unwrap()
}

fn choose(stage: &mut Stage, list: &str, entry: &str) {
    let rows = &stage.harness;
    rows.get_by_role_and_label(Role::ComboBox, list).click();
    stage.run();
    // A saved view has a tab with the same name below the model.
    let rows = &stage.harness;
    rows.get_by_role_and_label(Role::Button, entry).click();
    stage.run();
}

/// The insulation is asked for beside the other plans, and what stands in its fields is what the command gets.
#[test]
fn insulation_and_membranes_are_ordered_from_the_window() {
    let mut settings = Settings::default();
    settings.layout.show(&Content::Lists);
    let mut stage = Stage::with(Host::truss(), settings, [1500.0, 950.0], 1.0);
    stage.tab("Stücklisten");
    stage.click("Dämmung");
    assert!(stage.shows("Hier hat keine Wand, keine Decke und kein Dach Dämmung oder Folie. Was darin steckt, steht im Aufbau, etwa Ständer 200 C24 + Mineralwolle."));
    let wall = json!({"start": [0, 20_000, 0], "end": [4000, 20_000, 0], "height": 2700,
        "layers": "folie 0,2 PE-Folie; ständer 200 C24 + Mineralwolle"});
    stage.host().run("wall.create", &wall);
    stage.run();
    assert!(stage.shows("PE-Folie") && !stage.shows("8,00"));
    // Two strips of 4 m, see the test of the session.
    rewrite(&mut stage, "Rollenbreite", "1500");
    assert!(stage.shows("8,00"));
    choose(&mut stage, "Zeilen nach", "Zuschnitt im Gefach");
    assert!(stage.shows("2520"));
    row(&stage, "PE-Folie").click();
    stage.run();
    let of_wall = stage.host().selection();
    assert!(!of_wall.is_empty() && of_wall.iter().all(|id| *id > 8));
    let path = host::folder().join("Folie.csv");
    stage.click("Dämmung ausgeben …");
    stage.reply(FileReply::Chosen(path.clone()));
    let written = json!({"by": "bay", "roll": 1500.0, "path": path});
    assert_eq!(stage.last(), ("list.insulation", written));
}

/// In a small window the rows of a list go first: what narrows it down waits behind a button that says what is on.
#[test]
fn a_part_list_shows_five_rows_in_a_small_window() {
    let mut settings = Settings::default();
    settings.layout.show(&Content::Lists);
    let mut stage = Stage::with(Host::truss(), settings, [1100.0, 750.0], 1.0);
    for at in 0..8 {
        let y = 20_000 + 500 * at;
        let bar = json!({"start": [0, y, 0], "end": [4000 + 10 * at, y, 0]});
        stage.host().run("beam.create", &bar);
    }
    stage.tab("Stücklisten");
    let list = stage
        .harness
        .get_by_role_and_label(Role::Grid, "Stücklisten");
    let place = list.rect();
    let rows = stage.harness.query_all_by_role(Role::Row);
    let whole = rows.filter(|row| place.expand(0.5).contains_rect(row.rect()));
    let whole = whole.count();
    assert!(whole >= 5, "{whole} in {place:?}");

    let filter = "Nach Elementen";
    let has_tick = |stage: &Stage| {
        let tick = stage
            .harness
            .query_by_role_and_label(Role::CheckBox, filter);
        tick.is_some()
    };
    assert!(!has_tick(&stage));
    stage.click("Filter, Pläne …");
    assert!(stage.shows("Zuschnittplan"));
    stage.click(filter);
    stage.click("Filter, Pläne …");
    assert!(!has_tick(&stage) && stage.shows("Filter: Nach Elementen"));
}

/// A list made with the mouse is the one that the same commands make, and its rows stand beside the settings.
#[test]
fn a_list_of_ones_own_is_set_up_in_the_window() {
    fn click(stage: &mut Stage, role: Role, label: &str) {
        let of = |stage: &Stage, act: fn(egui_kittest::Node<'_>)| {
            act(stage.harness.get_by_role_and_label(role, label));
        };
        of(stage, |node| node.scroll_to_me());
        stage.run();
        of(stage, |node| node.click());
        stage.run();
    }
    let mut stage = with_lists(Host::truss());
    stage.tab("Stücklisten");
    stage.click("Eigene Liste einrichten");
    rewrite(&mut stage, "Eigene Liste anlegen: Name", "Lader");
    click(&mut stage, Role::Button, "Eigene Liste anlegen");
    assert_eq!(
        stage.last(),
        (
            "list.layout",
            json!({"name": "Lader", "from": "production"})
        )
    );
    // At the usual height all that can be set is in sight or one click away.
    let places = [
        "Spalten",
        "Sortieren, Summen",
        "Auswahl",
        "Name, Datei",
        "Nach oben",
    ];
    let low = stage.harness.ctx.content_rect().bottom();
    for place in places {
        let place = stage.harness.get_by_label(place).rect();
        assert!(place.bottom() <= low, "{place:?}");
    }
    for column in [
        "Gruppe",
        "Material",
        "Breite",
        "Höhe",
        "Volumen",
        "Bemerkung",
    ] {
        click(&mut stage, Role::CheckBox, column);
    }
    click(&mut stage, Role::CheckBox, "Laufmeter");
    // The column that was added is the chosen one.
    click(&mut stage, Role::Button, "Nach oben");
    rewrite(&mut stage, "Eigene Liste: Überschrift", "Meter\t");
    // A column once more has a unit of its own.
    click(&mut stage, Role::Button, "Noch einmal");
    choose_in_box(&mut stage, "Einheit", "cm");
    // One that is worked out from it begins as it is.
    click(&mut stage, Role::Button, "Formel daraus");
    rewrite(&mut stage, "Eigene Liste: Formel", "Gewicht : Laufmeter\t");
    stage.click("Sortieren, Summen");
    choose_in_box(&mut stage, "Sortiert nach", "Gewicht");
    click(&mut stage, Role::CheckBox, "Größtes zuerst");
    assert!(
        stage.shows("Hängepfosten"),
        "the rows stand beside the settings"
    );

    let path = host::folder().join("lader.json");
    let file = |host: &mut Host| {
        host.run("file.export_layouts", &json!({"path": path}));
        std::fs::read_to_string(&path).unwrap()
    };
    let by_mouse = file(stage.host());
    // To delete it takes two clicks: nothing brings it back.
    stage.click("Name, Datei");
    click(&mut stage, Role::Button, "Liste löschen");
    assert_ne!(stage.last().0, "list.layout_delete");
    click(&mut stage, Role::Button, "Behalten");
    click(&mut stage, Role::Button, "Liste löschen");
    click(&mut stage, Role::Button, "Liste löschen");
    assert_eq!(
        stage.last(),
        ("list.layout_delete", json!({"name": "Lader"}))
    );
    let mut other = Host::truss();
    other.run("list.layout", &json!({"name": "Lader",
        "columns": "Nr.; Anzahl; Name; Länge; Volumen je Stück; Gewicht je Stück; Gewicht; Preis; Laufmeter:::Meter; Laufmeter:cm::Meter; =Gewicht/Laufmeter; Ohne Preis",
        "sort": "Gewicht ab; Name"}));
    assert_eq!(by_mouse, file(&mut other));
}

/// In a narrow window no column goes without a word: the line below the rows names those out of sight and leads there.
#[test]
fn columns_out_of_sight_are_named_and_brought_into_sight() {
    let mut stage = with_lists(Host::with_count(8));
    assert!(
        !stage.shows("Länge gezeichnet"),
        "nothing is longer than it was drawn"
    );
    stage.tab("Stücklisten");
    let seen = |stage: &Stage, head: &str| {
        let heads = stage.harness.query_all_by_role(Role::ColumnHeader);
        let mut heads = heads.filter_map(|head| head.accesskit_node().label());
        heads.any(|own| own == head)
    };
    // The laths have no numbers yet: those of the list are proposed.
    assert!(stage.shows("(1) ") && stage.shows("„nummern“ vergibt sie"));
    assert!(seen(&stage, "Nr.") && !seen(&stage, "Bemerkung"));
    let named = stage.told("Weiter rechts");
    assert!(named.ends_with("Bemerkung"), "{named}");
    stage.click(&named);
    assert!(!seen(&stage, "Nr.") && seen(&stage, "Bemerkung"));
    assert!(stage.shows("Weiter links: Nr."));
    stage.host().run("list.number", &json!({}));
    stage.run();
    assert!(!stage.shows("(1) ") && !stage.shows("„nummern“ vergibt sie"));
}

#[test]
fn five_thousand_rows_cost_as_little_as_eight() {
    let mut stage = Stage::new(Host::with_count(5000));
    stage.press(Key::F4);
    let rows = stage.harness.query_all_by_role(Role::Row).count();
    assert!((3..40).contains(&rows), "{rows} rows are drawn");
    let calls = stage.host().element_calls.get();
    stage.harness.run_steps(50);
    assert_eq!(
        stage.host().element_calls.get(),
        calls,
        "a still model is not read again"
    );
    stage.host().select(&[5000]);
    stage.run();
    assert!(stage.shows("#5000 Latte"), "the list follows the selection");
    let row = (stage.harness).get_by_role_and_label(Role::Row, "#4999 Latte");
    row.click();
    stage.run();
    assert_eq!(stage.last().0, "edit.select");
    assert_eq!(
        stage.host().element_calls.get(),
        calls,
        "another choice, from outside or from the list, is no reason to read the model again"
    );
    // Something else has changed as well, before or after the choice.
    for elements in [[4998, 4997], [4997, 4998]] {
        let calls = stage.host().element_calls.get();
        let [first, second] = elements;
        stage.host().run(
            "edit.attributes",
            &json!({"elements": [first], "name": format!("Neu {first}")}),
        );
        stage.host().select(&[second]);
        stage.run();
        assert!(stage.host().element_calls.get() > calls);
        assert!(stage.shows(&format!("#{first} Neu {first}")));
    }
}
