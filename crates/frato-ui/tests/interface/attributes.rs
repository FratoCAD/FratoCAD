use super::*;

fn ten() -> Stage {
    ten_with(Settings::default())
}

fn ten_with(settings: Settings) -> Stage {
    let mut host = Host::default();
    for (i, (width, height)) in [
        (60, 160),
        (60, 120),
        (160, 160),
        (160, 200),
        (80, 160),
        (60, 160),
        (60, 160),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 300 * i;
        let colour = if i == 5 { "red" } else { "yellow" };
        host.run("beam.create",&json!({"start":[0,y,0],"end":[3000,y,0],"width":width,"height":height,"colour":colour}));
    }
    for (y, profile) in [(2100, "IPE 200"), (2400, "IPE 160"), (2700, "IPE 200")] {
        host.run(
            "beam.steel",
            &json!({"start":[0,y,0],"end":[3000,y,0],"profile":profile,"colour":"grey"}),
        );
    }
    host.run(
        "storey.name",
        &json!({"elements":[1,2,3,4,5,6,10],"name":"EG"}),
    );
    host.run("storey.name", &json!({"elements":[7,8,9],"name":"1. OG"}));
    host.select(&[10]);
    Stage::with(host, settings, [1680.0, 1050.0], 1.0)
}

fn row(stage: &mut Stage, name: &str) {
    stage
        .harness
        .get_by_role_and_label(Role::ListBoxOption, name)
        .click();
    stage.run();
}

#[test]
fn looking_around_does_not_take_enter_away_from_the_panel() {
    let mut stage = ten_with(Settings {
        language: Language::English,
        ..Settings::default()
    });
    stage
        .write("byattribute\n")
        .strike("ArrowRight ArrowDown Space Tab");
    stage.click("Take out");
    row(&mut stage, "Colour");
    row(&mut stage, "Red (1)");
    let at = stage.viewport().center();
    for (pos, pressed) in [(at, true), (at + vec2(20.0, 30.0), false)] {
        stage.harness.event(Event::PointerMoved(pos));
        stage.harness.event(Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Middle,
            modifiers: Modifiers::NONE,
        });
        stage.run();
    }
    stage.press(Key::Enter);
    // Take out the only red timber (#6), not any of the other six.
    assert_eq!(stage.host().selection(), [1, 2, 3, 4, 5, 7]);
}

#[test]
fn delete_must_not_take_the_unmarked_steel_beam_behind_a_timber_preview() {
    for way in ["key", "line", "palette", "button"] {
        let mut stage = ten();
        stage.write("nachattribut\n");
        row(&mut stage, "Holz (7)");
        match way {
            "key" => stage.press(Key::Delete),
            "line" => stage.write("löschen\n"),
            "palette" => stage.strike("Ctrl+Space").write("löschen\n"),
            _ => stage.click("Löschen"),
        };
        assert!(stage.commands().is_empty(), "{way}: {:?}", stage.commands());
        assert_eq!(stage.host().selection(), [10], "{way}");
        assert!(stage.shows("schraffierten Teile"), "{way}");
    }

    // A named part is not the selection. Undo restores the seventh timber, not a new draft.
    let mut stage = ten();
    stage.write("nachattribut\n");
    row(&mut stage, "Holz (7)");
    stage.write("löschen #3\n");
    assert_eq!(stage.last().0, "edit.delete");
    assert_eq!(
        stage.window().marks().preview.as_deref(),
        Some([1, 2, 4, 5, 6, 7].as_slice())
    );
    stage.strike("Ctrl+Z");
    assert_eq!(
        stage.window().marks().preview.as_deref(),
        Some([1, 2, 3, 4, 5, 6, 7].as_slice())
    );
    stage.write("löschen alle\n");
    assert_eq!(
        stage.commands(),
        ["edit.delete", "edit.undo", "edit.delete"]
    );
}

#[test]
fn a_sheet_hides_the_draft_and_f6_returns_to_the_same_round() {
    let mut stage = Stage::new(Host::with_plan());
    stage
        .write("nachattribut\n")
        .strike("ArrowRight ArrowDown Space Tab");
    stage.write("planöffnen Dach\n");
    assert_eq!(stage.window().open_plan(), Some(2));
    assert!(stage.window().marks().preview.is_none());
    stage.write("modell\n");
    assert!(stage.shows("Runde 2"));
    stage.strike("F6 Shift+Tab");
    assert!(stage.shows("Runde 1"));
    stage.strike("Enter");
    // Both studs on the model tab are timber.
    assert_eq!(stage.host().selection(), [1, 2]);
}

#[test]
fn the_four_rounds_choose_timber_and_steel_with_one_click_on_apply() {
    let mut stage = ten();
    if !stage.shows("Nach Attribut") {
        stage.click("Auswählen: mehr");
    }
    stage.click("Nach Attribut");
    // Of seven timbers #6 is red, #7 upstairs, #5 too wide for the first round.
    let timber = [
        "Holz (7)",
        "Farbe",
        "Gelb (6)",
        "Breite",
        "60 mm (3)",
        "Geschoss",
        "EG (2)",
    ];
    // Both #8 and #10 are IPE 200 but only #8 is upstairs.
    let steel = [
        "Stahl (3)",
        "Querschnitt",
        "IPE 200 (2)",
        "Geschoss",
        "1. OG (1)",
    ];
    let wide = [
        "Holz (7)",
        "Farbe",
        "Gelb (6)",
        "Breite",
        "160 mm (2)",
        "Geschoss",
        "EG (2)",
    ];
    // Only #1 and #3 among those four timbers are 160 high. Narrow leaves steel alone.
    let high = ["Holz (4)", "Farbe", "Gelb (4)", "Höhe", "160 mm (2)"];
    for (i, (rows, ids)) in [
        (timber.as_slice(), vec![1, 2]),
        (steel.as_slice(), vec![1, 2, 8]),
        (wide.as_slice(), vec![1, 2, 3, 4, 8]),
        (high.as_slice(), vec![1, 3, 8]),
    ]
    .into_iter()
    .enumerate()
    {
        if i > 0 {
            stage.click("Nächste Runde");
        }
        if i == 3 {
            stage.click("Nur davon");
        }
        for name in rows {
            row(&mut stage, name);
        }
        assert_eq!(
            stage.window().marks().preview.as_deref(),
            Some(ids.as_slice())
        );
        assert_eq!(stage.host().selection(), [10]);
    }
    stage.click("Übernehmen");
    assert_eq!(stage.commands(), ["edit.select"]);
    assert_eq!(stage.host().selection(), [1, 3, 8]);
}

#[test]
fn a_hidden_value_stays_ticked_until_removed() {
    let mut stage = ten();
    stage.write("nachattribut\n");
    row(&mut stage, "Farbe");
    row(&mut stage, "Rot (1)");
    // Let a new part appear first, then its finished solid. Only the part changes the list.
    let beam =
        json!({"start":[0,3200,0],"end":[3000,3200,0],"width":80,"height":120,"colour":"blue"});
    stage.host().session.execute("beam.create", &beam).unwrap();
    stage.run();
    assert!(stage.shows("Blau (1)"));
    let calls = stage.host().preview_calls.get();
    stage.host().session.wait_idle();
    stage.run();
    assert_eq!(stage.host().preview_calls.get(), calls);
    stage.host().select(&[10]);
    // The only red beam is #6; hiding it must not turn its tick into a blank round.
    stage
        .host()
        .run("edit.show", &json!({"elements":[6],"mode":"hide"}));
    stage.run();
    stage.press(Key::Enter);
    assert_eq!(stage.host().selection(), [10]);
    assert!(stage.shows("Kein sichtbares Teil"));
    row(&mut stage, "Rot (0)");
    row(&mut stage, "Gelb (6)");
    stage.click("Übernehmen");
    assert_eq!(stage.host().selection(), [1, 2, 3, 4, 5, 7]);
}

#[test]
fn searching_does_not_change_ticks_and_tab_in_a_measure_goes_to_the_other_end() {
    let mut stage = ten();
    stage.write("nachattribut\n");
    row(&mut stage, "Breite");
    row(&mut stage, "80 mm (1)");
    // Search hides the tick, Escape discards the search. From without To cannot be applied.
    stage
        .strike("ArrowLeft ArrowRight ArrowUp ArrowUp ArrowUp ArrowUp Space")
        .write("xyz");
    assert!(stage.shows("Keine passenden Werte"));
    stage.strike("Escape ArrowDown Space").write("16cm\n\n");
    assert!(stage.shows("Von und Bis"));
    assert_eq!(stage.host().selection(), [10]);
    // The two 160s (#3, #4), plus the ticked 80 (#5).
    stage.strike("Space Tab").write("160\n\n");
    assert_eq!(stage.host().selection(), [3, 4, 5]);
}

#[test]
fn the_range_names_the_error_and_accepts_a_decimal_comma() {
    for (from, to, result) in [
        ("2.400", "3.500", "2400 oder 2,4"),
        ("abc", "160", "ist keine Länge"),
        ("160", "60", "Von ist größer als Bis"),
        // The four 60s (#1, #2, #6, #7) and the 80 (#5).
        ("2,5", "80", "Vorschau · Teile: 5"),
    ] {
        let mut stage = ten();
        stage.write("nachattribut\n");
        row(&mut stage, "Breite");
        stage
            .strike("ArrowRight ArrowDown Space")
            .write(&format!("{from}\t{to}\n"));
        assert!(stage.shows(result), "{from} … {to}");
    }
}
