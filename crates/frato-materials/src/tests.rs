use super::*;

fn row(name: &str, density: f64) -> Material {
    Material::bare(name, density)
}

#[test]
fn a_name_finds_its_row_by_name_alias_word_or_pattern() {
    let table = Materials::default();
    // Densities of the shipped rows: C24 420, larch 600, oak 710, GL24h 420, LVL 510, OSB/3 600,
    // OSB/4 610, gypsum fibre 1150; mineral wool 30 by the pattern `*wolle*`.
    for (name, expected) in [
        ("fichte", Some(420.0)),
        ("C24", Some(420.0)),
        ("Fichte C24", Some(420.0)),
        (" kvh-nsi ", Some(420.0)),
        ("Lärche", Some(600.0)),
        ("Eiche", Some(710.0)),
        ("BSH", Some(420.0)),
        ("GL28c", Some(420.0)),
        ("GL 24h", Some(420.0)),
        ("LVL", Some(510.0)),
        ("osb/3", Some(600.0)),
        ("OSB/4", Some(610.0)),
        ("Ziegelmauerwerk 24", Some(1800.0)),
        ("Stahlbeton C25/30", Some(2400.0)),
        ("Stahlbetondecke 20", Some(2400.0)),
        ("Putz", Some(1900.0)),
        ("Membran", None),
        // The kind of insulation with its group, and one of the brands and names that are not listed.
        ("Mineralwolle", Some(30.0)),
        ("Holzwolle-Leichtbauplatte", Some(370.0)),
        ("DWD", Some(600.0)),
        ("PE-Folie 0,2", Some(940.0)),
        ("Gipsfaserplatte", Some(1150.0)),
        ("GYPSUM FIBRE BOARD", Some(1150.0)),
        ("Steinwolle 140", Some(30.0)),
        // A short name is a word of its own and does not begin another word.
        ("BSTYP", None),
        ("Zement", None),
        ("", None),
    ] {
        let found = table.find(name).map(|(row, _)| row.density);
        assert_eq!(found, expected, "{name}");
    }
}

#[test]
fn a_shipped_name_is_said_in_the_language_and_an_own_one_as_it_is() {
    let mine = Material {
        name_de: "Birke".to_owned(),
        ..row("Birch", 650.0)
    };
    let table = Materials::new(&[mine], &[row("Larch", 555.0)]);
    for (name, en, de) in [
        ("fichte", "Spruce", "Fichte"),
        ("Fir", "Fir", "Tanne"),
        (
            "Solid structural timber C24",
            "Solid structural timber C24",
            "Konstruktionsvollholz C24",
        ),
        // A class, the row of somebody's own, and a name that no row has.
        ("C24", "C24", "C24"),
        ("Birke", "Birke", "Birke"),
        ("Larch", "Larch", "Larch"),
        ("Lärche alt", "Lärche alt", "Lärche alt"),
    ] {
        assert_eq!([table.word(name, false), table.word(name, true)], [en, de]);
    }
}

#[test]
fn a_name_in_no_layer_has_no_weight() {
    let own = [row("Eibe", 640.0)];
    // A stored row that lacks its density is none, however it got there.
    let lacking: Material = serde_json::from_value(serde_json::json!({ "name": "Eibe" })).unwrap();
    let lacking = [lacking];
    for (table, name, density) in [
        (Materials::default(), "Eibe", None),
        (Materials::default(), "", None),
        (Materials::new(&lacking, &[]), "Eibe", None),
        (Materials::new(&own, &[]), "Eibe", Some(640.0)),
        (Materials::default(), "C24", Some(420.0)),
        // Found by what the names have in common.
        (Materials::default(), "Fichte C24", Some(420.0)),
    ] {
        assert_eq!(table.weigh(name), density, "{name}");
    }
}

#[test]
fn the_drawing_beats_the_profile_beats_the_shipped_rows() {
    let drawing = [row("C24", 450.0)];
    let profile = [row("C24", 430.0), row("Larch", 610.0)];
    let layers = Materials::new(&drawing, &profile);
    for (name, density, layer) in [
        ("C24", 450.0, Layer::Drawing),
        ("Larch", 610.0, Layer::Profile),
        ("Oak", 710.0, Layer::Own),
    ] {
        let (found, from) = layers.find(name).unwrap();
        assert_eq!((found.density, from), (density, layer), "{name}");
    }
    // Without the drawing's row the profile's counts: 0.0288 m3 * 430 = 12.384 kg.
    let without = Materials::new(&[], &profile);
    assert!((0.0288 * without.weigh("C24").unwrap() - 12.384).abs() < 1e-9);
}

#[test]
fn values_for_heat_come_from_the_row_and_else_from_the_shipped_one_of_the_same_name() {
    let drawing = [
        // As an old drawing has it.
        row("C24", 450.0),
        // Is no shipped name; only a pattern would find mineral wool for it.
        row("Bergwolle", 40.0),
        Material {
            lambda: Some(0.2),
            sd: Some([3.0, 3.0]),
            ..row("OSB/3", 610.0)
        },
        // Somebody took the values of this one away.
        Material {
            is_heat_said: true,
            ..row("C30", 460.0)
        },
    ];
    let table = Materials::new(&drawing, &[]);
    let of = |name: &str| table.physics(name);
    assert_eq!(
        (of("C24").lambda, of("C24").mu),
        (Some(0.13), Some([20.0, 50.0]))
    );
    assert_eq!(of("Bergwolle"), Physics::default());
    assert_eq!(of("C30"), Physics::default());
    // The list shows the same values as those that are counted with.
    let listed = table.drawing().iter().map(|row| (row.lambda, row.mu));
    let counted = drawing
        .iter()
        .map(|row| (of(&row.name).lambda, of(&row.name).mu));
    assert!(listed.eq(counted));
    // The µ of the shipped row does not count beside an sd value that somebody gave.
    let osb = of("OSB/3");
    assert_eq!(
        (osb.lambda, osb.mu, osb.sd),
        (Some(0.2), None, Some([3.0, 3.0]))
    );
    assert_eq!(osb.capacity, Some(1700.0));
    assert!(of("Dampfbremse").is_foil && of("Dampfbremse").lambda.is_none());
    assert_eq!(of("Eibe"), Physics::default());
}

#[test]
fn a_name_that_says_another_value_than_its_row_has_none() {
    let table = Materials::default();
    let wood_fibre = Some([1.0, 2.0]);
    for (name, lambda, mu, sd) in [
        ("PUR 030", None, Some([40.0, 200.0]), None),
        ("PUR-Platte 025", Some(0.025), Some([40.0, 200.0]), None),
        ("EPS WLG040", None, Some([20.0, 100.0]), None),
        ("EPS 0,035 grau", Some(0.035), Some([20.0, 100.0]), None),
        ("XPS 100", Some(0.035), Some([80.0, 250.0]), None),
        ("Mineralwolle 035 Rolle", None, Some([1.0; 2]), None),
        // Of their own kind, and not mineral wool because of the word.
        ("Wood fibre insulation 038", None, wood_fibre, None),
        (
            "Cellulose insulation 040",
            Some(0.040),
            Some([3.0; 2]),
            None,
        ),
        ("Zellulose Dämmung", Some(0.040), Some([3.0; 2]), None),
        ("Dampfbremse sd 2 m", None, None, Some([2.0; 2])),
        ("Dampfbremse sd 10", None, None, None),
        ("Dampfsperre sd>1500", None, None, None),
        ("OSB/3 µ 200", Some(0.13), None, None),
        ("OSB/3 µ 40", Some(0.13), Some([30.0, 50.0]), None),
    ] {
        let found = table.physics(name);
        assert_eq!(
            (found.lambda, found.mu, found.sd),
            (lambda, mu, sd),
            "{name}"
        );
    }
    // Foam is no foil, whatever its name begins with.
    assert!(!table.physics("PE-Schaum").is_foil && table.physics("PE-Bahn").is_foil);
}

#[test]
fn hostile_rows_are_dropped_and_limits_hold() {
    let long = "x".repeat(10_000);
    let rows = [
        row("", 400.0),
        row("Negative", -1.0),
        row("Nan", f64::NAN),
        row(&long, 400.0),
        Material {
            sections: vec![[f64::NAN, 1.0], [60.0, 120.0]],
            colour: "red".into(),
            lambda: Some(-0.04),
            mu: Some([f64::NAN, 5.0]),
            capacity: Some(f64::INFINITY),
            sd: Some([25.0, 0.25]),
            ..row("Ok", 400.0)
        },
    ];
    let table = Materials::new(&rows, &[]);
    let names: Vec<usize> = table
        .drawing()
        .iter()
        .map(|r| r.name.chars().count())
        .collect();
    assert_eq!(names, [MAX_TEXT, 2]);
    let ok = table.drawing().get(1).unwrap();
    assert_eq!(ok.sections, [[60.0, 120.0]]);
    assert_eq!(ok.colour, "");
    assert_eq!((ok.lambda, ok.mu, ok.capacity), (None, None, None));
    assert_eq!(ok.sd, Some([0.25, 25.0]));
    let many: Vec<Material> = (0..MAX_ROWS + 5)
        .map(|i| row(&format!("m{i}"), 1.0))
        .collect();
    assert_eq!(Materials::new(&many, &[]).drawing().len(), MAX_ROWS);
}

#[test]
fn the_look_is_wood_unless_a_row_says_otherwise() {
    let table = Materials::default();
    assert_eq!(table.look("OSB/3").grain, Grain::Strands);
    assert_eq!(table.look("Stahl S235").grain, Grain::Plain);
    assert_eq!(table.look("BRETTSPERRHOLZ").grain, Grain::Planks);
    // Colour of the old display table, 0.80 * 255 = 204 = 0xcc.
    assert_eq!(colour_text(table.look("C24").colour), "#cc9e66");
    assert_eq!(table.look("FERTIGTEIL X").grain, Grain::Timber);
    // An unknown name has the softwood tone that the row of C24 has, up to the rounding of the hex text.
    assert_eq!(colour_text(table.look("").colour), "#cc9e66");
}

/// The shipped names and what somebody's own rows make of them: the pattern of the 3D view.
#[test]
fn a_pattern_follows_the_shipped_name_then_the_kind_and_wood_that_was_chosen_stays() {
    use Pattern::*;
    let own = |name: &str, kind: Kind, grain| Material {
        kind,
        grain,
        ..row(name, 500.0)
    };
    // The panel as it ships, carried along in a drawing, and one that somebody changed.
    let panel = |name: &str| {
        let shipped = own_rows()
            .iter()
            .find(|row| row.name == "Solid wood panel")
            .unwrap();
        Material {
            name: name.to_owned(),
            aliases: if name == shipped.name {
                shipped.aliases.clone()
            } else {
                Vec::new()
            },
            ..shipped.clone()
        }
    };
    let mineral = own("Wand innen", Kind::Mineral, Grain::Board);
    let table = Materials::new(
        &[
            panel("Solid wood panel"),
            panel("BSP 100 Sicht"),
            own("Zeug A", Kind::Insulation, Grain::Board),
            own("Zeug B", Kind::Gypsum, Grain::Plain),
            own("Gipsputz fein", Kind::Gypsum, Grain::Board),
            Material {
                aliases: vec!["W1".to_owned()],
                name: "Kalksandstein 17,5".to_owned(),
                ..mineral.clone()
            },
            mineral,
            own("Zeug C", Kind::Other, Grain::Board),
            // The name of a wall on something that is no wall.
            own("Ziegel glasiert", Kind::Covering, Grain::Plain),
            own("Beton holzig", Kind::Mineral, Grain::Timber),
            own("Mauerwerk OSB", Kind::Mineral, Grain::Strands),
            // The row of an old drawing without a kind.
            own("Styropor", Kind::Other, Grain::Board),
        ],
        &[],
    );
    for (name, pattern) in [
        ("Mineralwolle 035", Wool),
        ("Mineral wool", Wool),
        ("Zellulosedämmung", Wool),
        ("Holzfaserdämmung", Felt),
        ("Wood fibre board", Felt),
        ("EPS 035", Beads),
        ("XPS", Foam),
        ("PUR 025", Foam),
        ("Ziegelmauerwerk 24", Brick),
        ("Backstein", Brick),
        ("Brick masonry", Brick),
        ("Kalksandstein", SandLime),
        ("Porenbeton", Aerated),
        ("Sperrholz", Veneer),
        ("LVL", Veneer),
        ("Spanplatte", Chips),
        ("Chipboard", Chips),
        ("OSB/3", Strands),
        ("Beton C25/30", Concrete),
        ("Zementestrich", Plaster),
        ("Lime plaster", Plaster),
        ("Schüttung", Gravel),
        ("Gipskartonplatte", Gypsum),
        ("Gypsum fibre board", Gypsum),
        ("MDF", Board),
        ("Schalung", Planks),
        ("Stahlbeton", Concrete),
        ("Stahl S235", Plain),
        ("BSP", Cross),
        ("BSP 100 Sicht", Planks),
        ("Zeug A", Wool),
        ("Zeug B", Gypsum),
        ("Wand innen", Concrete),
        ("W1", SandLime),
        ("Gipsputz fein", Plaster),
        ("Zeug C", Board),
        ("Ziegel glasiert", Plain),
        ("Beton holzig", Timber),
        ("Mauerwerk OSB", Strands),
        ("Styropor", Beads),
        ("Fertigteil X", Timber),
    ] {
        assert_eq!(table.look(name).pattern, pattern, "{name}");
    }
}

#[test]
fn a_cut_face_follows_the_kind_and_else_the_name_and_the_grain() {
    use Filling::*;
    let kind = |name: &str, kind, grain| Material {
        kind,
        grain,
        ..row(name, 500.0)
    };
    let table = Materials::new(
        &[
            // Rows of an old drawing or an import: a name and a density, nothing else.
            row("Stahl", 7850.0),
            row("Dampfbremse", 900.0),
            row("Teil 17", 500.0),
            // Rows that somebody added.
            kind("Fliesen", Kind::Covering, Grain::Plain),
            kind("Stahl blau", Kind::Glass, Grain::Timber),
            kind("Spanwerk", Kind::Other, Grain::Strands),
            kind("Dingsda", Kind::Other, Grain::Plain),
        ],
        &[],
    );
    for (name, filling) in [
        ("C24", Timber),
        ("Schalung", Timber),
        ("GL24h", Glued),
        ("OSB/3", Sheet),
        ("Brettsperrholz", Sheet),
        ("Holzfaserplatte", Sheet),
        ("Holzfaserdämmung", Insulation),
        ("Mineralwolle", Insulation),
        ("Gipsfaserplatte", Gypsum),
        ("Kalkputz", Mineral),
        ("Beton C25/30", Mineral),
        ("Ziegelmauerwerk 24", Mineral),
        ("Aluminium", Metal),
        ("Glas", Glass),
        // In no row: wood, unless the name says otherwise.
        ("", Timber),
        ("Fertigteil X", Timber),
        ("PE-Folie 0,2", Membrane),
        ("Unterspannbahn", Membrane),
        ("Luft", Other),
        ("Stahl", Metal),
        ("Dampfbremse", Membrane),
        ("Teil 17", Timber),
        ("Fliesen", Covering),
        ("Stahl blau", Glass),
        ("Spanwerk", Sheet),
        ("Dingsda", Other),
    ] {
        assert_eq!(table.look(name).filling, filling, "{name}");
    }
    // 200 and 240 high: five and six lamellas of 40. 100: two of 50 are farther off than three of 33.3 by the
    // number, 100 / 40 = 2.5, which rounds up.
    for (height, each) in [
        (200.0, 40.0),
        (240.0, 40.0),
        (100.0, 100.0 / 3.0),
        (15.0, 15.0),
    ] {
        assert_eq!(Filling::lamella(height), each, "{height}");
    }
    // The angle between the grain and the normal of the cut: end grain up to 60 degrees, from either end.
    for (angle, is_across) in [
        (59.0_f64, true),
        (61.0, false),
        (119.0, false),
        (121.0, true),
    ] {
        let steepness = angle.to_radians().cos();
        assert_eq!(Filling::is_across(steepness), is_across, "{angle}");
    }
}

#[test]
fn every_shipped_row_has_a_source_and_valid_data() {
    for row in own_rows() {
        assert!(!row.source.is_empty(), "{}", row.name);
        // A fixed sd describes a foil. For the other rows pin precisely which
        // conductivity and vapour values the sources do not establish.
        if row.sd.is_none() {
            let missing_lambda = matches!(
                row.name.as_str(),
                "Thermally modified ash"
                    | "HPL compact facade panel"
                    | "Heavy rubble stone masonry"
                    | "Standing seam titanium zinc roofing"
                    | "Titanium zinc"
                    | "Beech LVL"
                    | "Thermally modified spruce"
                    | "Vacuum insulation panel"
                    | "Reed thatch"
                    | "Roof tiles"
            );
            let missing_mu = missing_lambda
                || matches!(
                    row.name.as_str(),
                    "Glulam GL24c"
                        | "Glulam GL28h"
                        | "Glulam GL32h"
                        | "Glulam GL32c"
                        | "Silver fir"
                        | "Beech"
                        | "Ash"
                        | "Robinia"
                        | "Sweet chestnut"
                        | "Reclaimed softwood timber"
                        | "Historic oak half-timbering"
                        | "Three-layer solid wood panel"
                        | "Birch plywood"
                        | "Fibre cement board"
                        | "Light glass wool 040"
                        | "PIR insulation core"
                        | "Cellular glass board"
                        | "Vertically perforated brick (800 kg/m³)"
                        | "Vertically perforated brick (1200 kg/m³)"
                        | "Historic solid clay brick masonry"
                        | "Clinker brick masonry"
                        | "Calcium silicate masonry 2000"
                        | "Calcium silicate masonry 1400"
                        | "Aerated concrete masonry 350"
                        | "Aerated concrete masonry 600"
                        | "Solid pumice block masonry"
                        | "Lightweight concrete block masonry"
                        | "Sandstone"
                        | "Limestone"
                        | "Granite"
                        | "Slate stone"
                        | "Ceramic floor tiles"
                        | "Solid hardwood parquet"
                        | "Softwood floorboards"
                        | "DPL laminate flooring"
                        | "Natural stone floor slabs"
                        | "Linoleum flooring"
                        | "Cork flooring"
                        | "Polyamide carpet"
                        | "Clay pantiles"
                        | "Clay plain tiles (beaver tail)"
                        | "Concrete roof tiles"
                        | "Roofing slate"
                        | "Standing seam aluminium roofing"
                        | "Standing seam copper roofing"
                        | "Standing seam steel roofing"
                        | "Trapezoidal steel sheet"
                        | "Fibre cement roofing slates"
                        | "Corrugated fibre cement sheet"
                        | "Larch roof shingles"
                        | "Structural steel S355"
                        | "Galvanised steel"
                        | "Nickel-chromium stainless steel"
                        | "Copper"
                        | "Lead"
                        | "Solid polycarbonate"
                        | "Acrylic glass (PMMA)"
                );
            assert_eq!(row.lambda.is_none(), missing_lambda, "{}", row.name);
            assert_eq!(row.mu.is_none(), missing_mu, "{}", row.name);
        }
        assert_eq!(Some(row), row.checked().as_ref(), "{}", row.name);
    }
}

/// A German file has German sources, and the row that is read from it is the shipped one.
#[test]
fn the_shipped_rows_survive_a_german_file() {
    let rows = own_rows();
    let german = to_csv(rows, true);
    for word in [
        " the ", " of ", "sheet", " and ", " to ", "density", "mean", " at ", "producer", " row",
    ] {
        let line = german.lines().skip(1).find(|line| {
            let source = line.rsplit(';').take(2).collect::<Vec<_>>().join(";");
            source.contains(word)
        });
        assert_eq!(line, None, "{word:?}");
    }
    for (row, read) in rows.iter().zip(read(&german)) {
        assert!(read.is_as_shipped(), "{} {}", row.source, read.source);
    }
}

fn sample() -> Material {
    Material {
        name: "=1+1".into(),
        name_de: "Probe; \"zwei\"".into(),
        aliases: vec!["a".into(), "b*".into()],
        kind: Kind::Sheet,
        class: "X1".into(),
        density: 420.5,
        sections: vec![[60.0, 120.5]],
        thicknesses: vec![12.5, 15.0],
        sheets: vec![[2500.0, 1250.0]],
        stock: vec![5000.0, 13000.0],
        price: Some(Price {
            amount: 80.25,
            unit: Unit::CubicMetre,
        }),
        colour: "#a0522d".into(),
        grain: Grain::Strands,
        lambda: Some(0.035),
        mu: Some([5.0, 10.0]),
        capacity: Some(1030.0),
        sd: Some([0.25, 25.0]),
        is_heat_said: true,
        source: "own".into(),
    }
}

#[test]
fn a_table_survives_the_file_in_both_languages() {
    let row = sample();
    let german = to_csv(std::slice::from_ref(&row), true);
    let english = to_csv(std::slice::from_ref(&row), false);
    // Density 420.5 is 420,5 in a German file and 420.5 in an English one; the separator is `;` or `,`.
    let line = german.lines().nth(1).unwrap_or_default();
    assert!(
        line.contains(";420,5;0,035;5 10;1030;0,25 25;60x120,5;12,5 15;"),
        "{line}"
    );
    let line = english.lines().nth(1).unwrap_or_default();
    assert!(
        line.contains(",420.5,0.035,5 10,1030,0.25 25,60x120.5,12.5 15,"),
        "{line}"
    );
    // The text that would be a formula starts with an apostrophe in the file and not after reading.
    assert!(german.contains("'=1+1"));
    assert_eq!(read(&german), std::slice::from_ref(&row));
    assert_eq!(read(&english), [row]);
    // What the file itself uses as marks can stand in a name.
    let odd = Material {
        name: "'=1".into(),
        aliases: vec!["a|b".into(), "d\\".into(), "-c\\|".into(), "e".into()],
        ..sample()
    };
    assert_eq!(read(&to_csv(std::slice::from_ref(&odd), true)), [odd]);
    // So can what separates cells here or in another program, with a formula behind it.
    for (name, cell) in [
        ("a,b", "\"a,b\""),
        ("a;=1", "\"a;'=1\""),
        ("a, '=1,-f(2)", "\"a, '=1,'-f(2)\""),
        ("EG, +2,80 m;'-20", "\"EG, +2,80 m;'-20\""),
        ("a,'=1", "\"a,''=1\""),
        ("'\t'+1;;@", "\"'\t'+1;;'@\""),
    ] {
        let row = Material {
            name: name.into(),
            ..sample()
        };
        for german in [true, false] {
            let file = to_csv(std::slice::from_ref(&row), german);
            assert!(file.contains(&format!("\n{cell}")), "{file}");
            assert_eq!(read(&file), std::slice::from_ref(&row));
        }
    }
}

fn read(text: &str) -> Vec<Material> {
    let file = from_csv(text).unwrap();
    assert_eq!(file.readings, []);
    file.rows.into_iter().map(|(_, row)| row).collect()
}

/// A line as alpha 0.2.0 wrote it, with its German words for the kind and the grain, is read; the
/// words that are written now are other ones for two of them.
#[test]
fn a_file_of_alpha_0_2_0_is_still_read() {
    let old = "\u{feff}Name (en);Name (de);Aliase;Art;Klasse;Rohdichte;Querschnitte;Dicken;Plattenformate;Lagerlängen;Preis;Einheit;Farbe;Maserung;Quelle\r\n\
               Plywood;Sperrholz;;Platte;;460;;12 15;2500x1250;;;;;Platte;\r\n\
               Wool;Wolle;;Dämmung;;30;;;;;;;;Holz;\r\n";
    let rows = read(old);
    let kinds: Vec<(Kind, Grain)> = rows.iter().map(|row| (row.kind, row.grain)).collect();
    assert_eq!(
        kinds,
        [
            (Kind::Sheet, Grain::Board),
            (Kind::Insulation, Grain::Timber)
        ]
    );
    // What is written now has the new words and the values for heat, and reads back as the same rows.
    let table = Materials::new(&rows, &[]);
    let rows = table.drawing();
    assert_eq!((rows[0].lambda, rows[1].lambda), (Some(0.13), None));
    let written = to_csv(rows, true);
    assert!(written.contains("Holzwerkstoffplatte") && written.contains("Dämmstoff"));
    assert_eq!(read(&written), rows);
}

#[test]
fn a_file_with_one_bad_line_is_refused_with_its_number() {
    let head = "Name (en);Rohdichte;Art;Preis;Einheit\r\n";
    for (body, line) in [
        ("A;420;Vollholz;;\r\nB;-3;;;\r\n", 3),
        ("A;420;nirgends;;\r\n", 2),
        ("A;420;;5;\r\n", 2),
        ("A;420;;;\r\n;5;;;\r\n", 3),
        // A line break inside quotes belongs to the cell; the bad row is on line 4.
        ("\"A\nB\";420;;;\r\nB;x;;;\r\n", 4),
        // A part of the file is missing.
        ("A;420;;5;m3\r\nB;420;;\"5;m3\r\n", 3),
        ("A;420;;.;m3\r\n", 2),
    ] {
        let error = from_csv(&format!("{head}{body}")).unwrap_err();
        assert_eq!(error.line, line, "{body}: {}", error.en);
    }
    // Without the price of the file the one that is here would be gone.
    for head in [
        "Name;Farbe",
        "Name;Rohdichte;Preis €/m³",
        "Name;Rohdichte;EK (EUR)",
    ] {
        let error = from_csv(&format!("{head}\r\nA;420;5\r\n")).unwrap_err();
        assert_eq!(error.line, 1, "{head}");
    }
    for heat in ["0;;;", "2000;;;", ";0,5;;", ";5 10 20;;", ";;x;", ";;;0"] {
        let head = "Name;Rohdichte;Wärmeleitfähigkeit;Diffusionswiderstand;Wärmekapazität;sd-Wert";
        let error = from_csv(&format!("{head}\r\nA;420;{heat}\r\n")).unwrap_err();
        assert_eq!(error.line, 2, "{heat}");
    }
}

/// What a German price list writes for the unit. A line with a word that nobody knows is left out and named, and so
/// is a column.
#[test]
fn units_and_columns_that_nobody_knows_are_named() {
    let units = [
        "m³",
        "cbm",
        "fm",
        "€/m³",
        "qm",
        "m2",
        "je m²",
        "lfm",
        "lfd. m",
        "Stk.",
        "Stück",
        "per piece",
        "Sack",
    ];
    let lines = units.map(|unit| format!("{unit};420;5;{unit};x\r\n"));
    let file = from_csv(&format!(
        "Name;Rohdichte;Preis;Einheit;Lieferant\r\n{}",
        lines.concat()
    ));
    let file = file.unwrap();
    let read = file
        .rows
        .iter()
        .map(|(_, row)| row.price.unwrap().unit.key());
    let expected = [
        "m3", "m3", "m3", "m3", "m2", "m2", "m2", "m", "m", "piece", "piece", "piece",
    ];
    assert_eq!(read.collect::<Vec<_>>(), expected);
    assert_eq!(file.left_out, [(14, "Sack".to_owned())]);
    assert_eq!(file.strange, ["Lieferant"]);
}

/// A number that can be read in one way only is read so. One that can be read in two follows the other numbers of
/// the file, without any the separator, and the file says how it was read.
#[test]
fn numbers_of_a_file_are_read_by_the_file_itself() {
    let german = "Name;Rohdichte;Lambda;Preis;Einheit\r\n";
    let english = "Name,Density,Lambda,Price,Unit\r\n";
    for (head, line, price, said) in [
        (german, "A;420;0,13;1.250,50;m3", 1250.5, None),
        (german, "A;420;0,13;1,250.50;m3", 1250.5, None),
        (german, "A;420;0,13;1.250.000;m3", 1_250_000.0, None),
        (german, "A;420;0,13;1,125;m3", 1.125, None),
        (german, "A;420;0.035;12.5;m3", 12.5, None),
        // The comma of 0,13 is one for decimals, so the point stands between thousands.
        (german, "A;420;0,13;1.250;m3", 1250.0, Some("1.250")),
        // All others have a point for the decimals.
        (german, "A;30.5;0.035;1.250;m3", 1.25, Some("1.250")),
        // Nothing but the separator helps.
        (german, "A;420;;1.250;m3", 1250.0, Some("1.250")),
        (german, "A;420;;1,250;m3", 1.25, Some("1,250")),
        (english, "A,420,,1.250,m3", 1.25, Some("1.250")),
        (english, "A,420,0.13,\"1,250\",m3", 1250.0, Some("1,250")),
        // Both signs are decimal ones here, so the separator decides.
        (german, "A;30.5;0,13;1.250;m3", 1250.0, Some("1.250")),
    ] {
        let file = from_csv(&format!("{head}{line}\r\n")).unwrap();
        let found = file.rows[0].1.price.map(|price| price.amount);
        assert_eq!(found, Some(price), "{line}");
        let readings = file
            .readings
            .iter()
            .map(|one| (one.line, &*one.word, one.value));
        let expected = said.map(|word| (2, word, price));
        assert_eq!(
            readings.collect::<Vec<_>>(),
            Vec::from_iter(expected),
            "{line}"
        );
    }
    for wrong in ["1.25,50", "1.250,5,5", "1.2.3", "0.250,5", "-3"] {
        assert!(
            from_csv(&format!("{german}A;420;;{wrong};m3")).is_err(),
            "{wrong}"
        );
    }
}

/// The row that somebody wrote goes before a shipped one that lies beside it in the drawing, and a name before
/// another name, whatever the order.
#[test]
fn an_own_row_goes_before_a_shipped_one_beside_it() {
    let shipped = own_rows()
        .iter()
        .find(|row| row.name == "Solid structural timber C24")
        .unwrap();
    let priced = |row: Material, amount: f64| Material {
        price: Some(Price {
            amount,
            unit: Unit::CubicMetre,
        }),
        ..row
    };
    let own = |name: &str, alias: &str| {
        let aliases = vec![alias.to_owned()];
        priced(
            Material {
                aliases,
                ..row(name, 450.0)
            },
            400.0,
        )
    };
    let changed = priced(shipped.clone(), 300.0);
    for (rows, name, price) in [
        ([own("C24", "x"), shipped.clone()], "C24", 400.0),
        ([own("Hausholz", "C24"), shipped.clone()], "c24", 400.0),
        (
            [
                own("Hausholz", "Solid structural timber C24"),
                shipped.clone(),
            ],
            "Solid structural timber C24",
            400.0,
        ),
        (
            [own("Hausholz", "KVH-*"), shipped.clone()],
            "KVH-NSi",
            400.0,
        ),
        // Somebody wrote both: the name counts more than the other name of the later row.
        ([own("C24", "x"), changed.clone()], "C24", 400.0),
        ([own("C24", "x"), changed.clone()], "KVH", 300.0),
    ] {
        let table = Materials::new(&rows, &[]);
        assert_eq!(
            table.find(name).unwrap().0.price.unwrap().amount,
            price,
            "{name}"
        );
        assert_eq!(table.price(name).unwrap().amount, price, "{name}");
        if !name.contains("KVH-") {
            assert_eq!(
                table.find_exact(name).unwrap().0.price.unwrap().amount,
                price,
                "{name}"
            );
        }
    }
}

#[test]
fn a_grade_prices_other_names_of_its_product_only() {
    let prices = read(
        "Name,Density,Price,Unit\r\nC24,420,500,m3\r\nGL28h,460,500,m3\r\nGL24h,420,500,m3\r\n",
    );
    let drawing = Materials::new(&prices, &[]);
    let imported = Materials::with_folder(&[], &[], &prices);
    let profile = Materials::new(
        &[
            Material::bare("KVH C24", 480.0),
            Material::bare("Special C24", 480.0),
        ],
        &prices,
    );
    // One 100 x 200 x 1000 mm beam: 0.02 m3 * 500 = 10.
    for (table, name, cost) in [
        (&drawing, "Solid structural timber C24", Some(10.0)),
        (&imported, "Fichte C24", Some(10.0)),
        (&imported, "Spruce C24", Some(10.0)),
        (&imported, "Konstruktionsvollholz C24", Some(10.0)),
        (&imported, "Solid structural timber C24", Some(10.0)),
        (&imported, "Brettschichtholz GL28h", Some(10.0)),
        (&imported, "BSH GL28h", Some(10.0)),
        (&imported, "Brettschichtholz GL24h", Some(10.0)),
        (&imported, "Glulam GL24h", Some(10.0)),
        (&profile, "KVH C24", Some(10.0)),
        (&drawing, "Laminated solid timber C24", None),
        (&imported, "Balkenschichtholz C24", None),
        (&imported, "Balkenschichtholz", None),
        (&profile, "Special C24", None),
    ] {
        assert_eq!(table.price(name).map(|p| p.amount * 0.02), cost, "{name}");
    }
}

#[test]
fn a_price_is_found_in_the_drawing_first_and_else_in_the_profile() {
    let priced = |name: &str, amount: f64| Material {
        price: Some(Price {
            amount,
            unit: Unit::Metre,
        }),
        ..Material::bare(name, 400.0)
    };
    let table = Materials::new(&[Material::bare("C24", 450.0)], &[priced("C24", 5.0)]);
    // The drawing's row has no price, so the profile's counts, and the weight is the drawing's.
    assert_eq!(table.price("C24").map(|p| p.amount), Some(5.0));
    assert_eq!(table.weigh("C24"), Some(450.0));
    let both = Materials::new(&[priced("C24", 7.0)], &[priced("C24", 5.0)]);
    assert_eq!(both.price("C24").map(|p| p.amount), Some(7.0));
    assert!(!Materials::default().has_prices());
    assert_eq!(Materials::default().price("C24"), None);
}

#[test]
fn what_is_plainly_no_timber_does_not_look_like_wood() {
    let table = Materials::default();
    for name in ["Folie 200", "Luft", "Rieselbahn", "PE-Schaum"] {
        assert_eq!(table.look(name).grain, Grain::Plain, "{name}");
        assert_eq!(table.weigh(name), None, "{name}");
    }
    // Plaster and screed have rows of their own now: grey, heavier than timber.
    for (name, density) in [
        ("Gipsputz", 1500.0),
        ("Estrich", 2100.0),
        ("Kalkzementputz", 1900.0),
    ] {
        assert_eq!(table.weigh(name), Some(density), "{name}");
    }
}

/// Frozen from v0.7.0 own.rs: winner | EN | DE | all aliases, including literal patterns.
#[test]
fn released_material_words_keep_their_owner() {
    let table = Materials::default();
    let mut keys = std::collections::BTreeSet::new();
    for line in include_str!("names-0.7.txt").lines() {
        let (owner, words) = line.split_once('|').unwrap();
        for word in words.split('|') {
            keys.insert(normal(word));
            let hit = table.find(&format!("  {} ", word.to_lowercase())).unwrap();
            let expected = if word == "S355" {
                "Structural steel S355"
            } else {
                owner
            };
            assert_eq!(hit.0.name, expected, "{word}");
        }
    }
    assert_eq!(keys.len(), 270);
}

#[test]
fn only_an_unchanged_steel_copy_yields_s355() {
    let mut steel = Materials::default().find_exact("S235").unwrap().0.clone();
    steel.aliases.insert(1, "S355".to_owned());
    for edited in [false, true] {
        if edited {
            steel.density = 7800.0;
        }
        let rows = read(&to_csv(std::slice::from_ref(&steel), true));
        for table in [Materials::new(&rows, &[]), Materials::new(&[], &rows)] {
            let (found, _) = table.find_exact("S355").unwrap();
            assert_eq!(found.class, if edited { "S235" } else { "S355" });
            assert_eq!(
                table.weigh("S355"),
                Some(if edited { 7800.0 } else { 7850.0 })
            );
        }
    }
}

#[test]
fn stock_names_do_not_replace_materials_in_compounds() {
    let stock = Materials::default();
    let imported = Materials::new(own_rows(), &[]);
    for table in [&stock, &imported] {
        for (text, expected) in [
            ("Fly ash concrete", "Concrete"),
            ("Trockenestrich OSB/3", "OSB/3"),
            ("Trapezblech Alu", "Aluminium"),
            ("Ash", "Ash"),
            ("Oak parquet", "Solid hardwood parquet"),
            ("Mineralwolle WLG 040", "Mineral wool"),
            ("Mineralwolle WLS 040", "Mineral wool"),
            ("Glaswolle 040", "Light glass wool 040"),
            ("Steel S355", "Structural steel S355"),
            ("Steel S355J2", "Structural steel S355"),
            ("Stahl S355J2", "Structural steel S355"),
        ] {
            assert_eq!(table.find(text).unwrap().0.name, expected, "{text}");
        }
        assert!(table.find("MW 040").is_none());
        assert!(table.find("WLS 040").is_none());
    }
}

#[test]
fn former_stock_copies_leave_user_patterns_first() {
    for (name, pattern, query) in [
        ("Gypsum fibre board", "Gipsfaser*", "Gipsfaser Spezial"),
        ("Brick masonry", "Mauer*", "Mauer Spezial"),
        ("Steel S235", "Stahl*", "Stahl Spezial"),
    ] {
        let mut copy = Materials::default().find_exact(name).unwrap().0.clone();
        let line = include_str!("names-0.7.txt")
            .lines()
            .find(|line| line.split('|').next() == Some(name))
            .unwrap();
        copy.aliases = line.split('|').skip(3).map(str::to_owned).collect();
        let user = Material {
            aliases: vec![pattern.to_owned()],
            lambda: Some(0.20),
            ..row("Special", 810.0)
        };
        let rows = [copy, user];
        for table in [Materials::new(&rows, &[]), Materials::new(&[], &rows)] {
            assert_eq!(table.weigh(query), Some(810.0), "{query}");
            assert_eq!(table.physics(query).lambda, Some(0.20), "{query}");
        }
    }
}
