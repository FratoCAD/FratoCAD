//! The lessons in the real window on the real session: every line on a card does its step, and nobody is lost who makes
//! a mistake, leaves or comes back.

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod host;
mod stage;

use std::f64::consts::FRAC_PI_2;
use std::path::PathBuf;

use egui_kittest::Node;
use egui_kittest::kittest::{NodeT, Queryable};
use frato_command::{
    CommandGroup, CommandHost, CommandSpec, ElementView, Language, Text, typed_name,
};
use frato_session::{CanopyRules, UsualFloors, UsualWalls};
use frato_ui::{Pick, Settings};
use host::Host;
use serde_json::json;
use stage::Stage;

/// What a lesson is known by here: its name in both languages, how many steps it has, how many of its ways have a
/// button, and what comes out of it.
struct Known {
    id: &'static str,
    names: [&'static str; 2],
    steps: usize,
    /// Ways that need no typing.
    clicks: usize,
    /// The way through each step by its button. Where one is missing the step has no button, or the line is the only way.
    buttons: &'static [(usize, &'static [Do])],
    check: fn(&mut Host),
}

enum Do {
    /// The button on the card with this word.
    Press(&'static str),
    Type(&'static str),
    Click(u64),
}
use Do::{Click, Press, Type};

const KNOWN: [Known; 3] = [FRAME, CARPORT, HOUSE];

/// Told on the way: turning the view has no line, choosing has no button, going back and on has two of each.
const FRAME: Known = Known {
    id: "frame",
    names: ["The first frame", "Der erste Rahmen"],
    steps: 9,
    clicks: 9,
    buttons: &[
        (
            1,
            &[
                Press("balken"),
                Type("0;0;0\n"),
                Type("x3000\n"),
                Type("120x200\n"),
                Type("\n"),
            ],
        ),
        (
            3,
            &[
                Press("balken"),
                Type("100;0;200\n"),
                Type("z2000\n"),
                Type("100x100\n"),
                Type("\n"),
            ],
        ),
        (
            4,
            &[
                Press("kopieren"),
                Click(2),
                Type("\n"),
                Type("@2700;0;0\n"),
                Type("\n"),
            ],
        ),
        (
            5,
            &[
                Press("balken"),
                Type("0;0;2200\n"),
                Type("x3000\n"),
                Type("120x200\n"),
                Type("\n"),
            ],
        ),
        (6, &[Press("zapfen"), Click(2), Click(1), Type("\n")]),
        (
            7,
            &[
                Press("zapfen"),
                Type("\n"),
                Click(1),
                Click(2),
                Click(3),
                Click(4),
                Type("\n"),
                Type("\n"),
            ],
        ),
        (9, &[Press("zurück"), Press("wieder")]),
    ],
    check: is_the_frame,
};

const CARPORT: Known = Known {
    id: "carport",
    names: ["A carport", "Ein Carport"],
    steps: 8,
    clicks: 9,
    buttons: &[
        (
            1,
            &[
                Press("carport"),
                Type("0;0\n"),
                Type("6000;5000\n"),
                Type("\n"),
            ],
        ),
        (2, &[Press("oben"), Press("schräg")]),
        // Past length and depth to the height; past the upper edge to the pitch and from there on to the posts.
        (3, &[Press("carportdaten"), Type("\t\t2400\n"), Type("\n")]),
        (
            4,
            &[
                Press("carportdaten"),
                Type("\t\t\t\t8\n"),
                Type("4\n"),
                Type("\n"),
            ],
        ),
        (
            5,
            &[
                Press("schieben"),
                Type("alle\n"),
                Type("x\n"),
                Type("1000\n"),
            ],
        ),
        (6, &[Press("kollision")]),
        (7, &[Press("nummern"), Type("\n")]),
    ],
    check: is_the_carport,
};

const HOUSE: Known = Known {
    id: "house",
    names: ["A small house", "Ein kleines Haus"],
    steps: 10,
    clicks: 10,
    buttons: &[
        (
            1,
            &[Press("wand"), Type("0;0;0\n"), Type("x6000\n"), Type("\n")],
        ),
        (
            2,
            &[
                Press("wand"),
                Type("6000;0;0\n"),
                Type("y4000\n"),
                Type("\n"),
                Press("wand"),
                Type("6000;4000;0\n"),
                Type("x-6000\n"),
                Type("\n"),
                Press("wand"),
                Type("0;4000;0\n"),
                Type("y-4000\n"),
                Type("\n"),
            ],
        ),
        (
            3,
            &[
                Press("öffnung"),
                Type("1000;0;0\n"),
                Type("tür\n"),
                Type("\n"),
            ],
        ),
        (4, &[Press("fenster"), Type("3000;0;0\n"), Type("\n")]),
        (5, &[Press("decke"), Type("\n")]),
        (6, &[Press("dach"), Type("\t\t40\n"), Type("\n")]),
        (7, &[Press("wandauf")]),
        (8, &[Press("dachdaten"), Type("45\n"), Type("\n")]),
    ],
    check: is_the_house,
};

/// By hand: the posts stand on the sill, which is 200 high, and are 2000 long, so the top plate lies at 2200. The second
/// post is 2700 further. A post joined to each of the two long timbers makes four joints.
fn is_the_frame(host: &mut Host) {
    let timbers: Vec<([f64; 3], f64, [f64; 2])> = host
        .elements()
        .iter()
        .map(|own| {
            let place = host.place(own.id).unwrap();
            (
                place.start,
                place.start[0].max(place.end[0]),
                [own.width, own.height],
            )
        })
        .collect();
    let (long, post) = ([120.0, 200.0], [100.0, 100.0]);
    let expected = [
        ([0.0, 0.0, 0.0], 3000.0, long),
        ([100.0, 0.0, 200.0], 100.0, post),
        ([2800.0, 0.0, 200.0], 2800.0, post),
        ([0.0, 0.0, 2200.0], 3000.0, long),
    ];
    assert_eq!(timbers, expected);
    let joints = host.joints();
    let tenons = joints
        .iter()
        .map(|own| (own.elements.clone(), own.issue.is_none()));
    let mut tenons: Vec<(Vec<u64>, bool)> = tenons.collect();
    for (elements, _) in &mut tenons {
        elements.sort_unstable();
    }
    tenons.sort();
    let pairs = [[1, 2], [1, 3], [2, 4], [3, 4]].map(|pair| (pair.to_vec(), true));
    assert_eq!(tenons, pairs);
}

/// How many timbers have this name, and where they begin and end.
fn named(host: &Host, name: &str) -> Vec<([f64; 3], [f64; 3], f64)> {
    let is_it = |own: &&ElementView| own.name == name;
    let all = host.elements();
    let all = all.iter().filter(is_it).map(|own| {
        let place = host.place(own.id).unwrap();
        (place.start, place.end, own.length)
    });
    all.collect()
}

fn near(is: f64, want: f64) {
    assert!((is - want).abs() < 0.1, "{is} instead of {want}");
}

/// By hand, 8 degrees and 2400 clear: the rear posts stand 5000 - 140 further back, so they are 4860 x tan 8° = 683.0
/// longer. The purlins reach 650 over the posts at both ends. From the first to the last rafter it is 7300 - 2 x 40 - 80 =
/// 7140, at most 800 apart: 9 fields, 10 rafters. 400 in front and behind: (5800 + 200 x sin 8°) / cos 8° = 5885.1.
fn is_the_carport(host: &mut Host) {
    let posts = named(host, "Pfosten")
        .into_iter()
        .chain(named(host, "Post"));
    let mut lengths: Vec<f64> = posts.map(|(_, _, length)| length).collect();
    lengths.sort_by(f64::total_cmp);
    assert_eq!(lengths.len(), 8);
    for (is, want) in lengths.iter().zip([[2400.0; 4], [3083.0; 4]].concat()) {
        near(*is, want);
    }
    let only = |de: &str, en: &str| [named(host, de), named(host, en)].concat();
    let (purlins, rafters) = (only("Pfette", "Purlin"), only("Sparren", "Rafter"));
    assert_eq!((purlins.len(), rafters.len()), (2, 10));
    near(purlins[0].2, 7300.0);
    near(purlins[0].0[0], 1000.0 - 650.0);
    near(rafters[0].2, 5885.1);
    assert_eq!(
        host.elements().len(),
        8 + 2 + 10 + 2 * 8,
        "two braces at a post"
    );
    assert!(host.elements().iter().all(|own| own.part_number.is_some()));
}

/// By hand: 6300 x 4000 inside, 15 of sheathing and 160 of studs around it: 6650 x 4350 with a floor on walls of 2500, 240
/// and 22 thick. On that a plate of 120, 160 of the rafter above it, which is 160 / cos 45° plumb, and at 45 degrees half
/// of the 4350 up to the ridge.
fn is_the_house(host: &mut Host) {
    let kinds = host.constructions();
    let of = |kind: &str| {
        kinds
            .iter()
            .filter(|own| own.kind == kind)
            .collect::<Vec<_>>()
    };
    let [floor] = of("floor")[..] else {
        panic!("one floor")
    };
    let [roof] = of("roof")[..] else {
        panic!("one roof")
    };
    near(floor.params["top"].as_f64().unwrap(), 2762.0);
    near(floor.params["area_m2"].as_f64().unwrap(), 6.65 * 4.35);
    let lines = roof.params["lines"].as_array().unwrap();
    let ridge = lines.iter().find(|own| own["kind"] == "ridge").unwrap();
    let height = 2762.0 + 120.0 + 160.0 * 2.0_f64.sqrt() + 4350.0 / 2.0;
    near(ridge["start"][2].as_f64().unwrap(), height);
    near(ridge["start"][1].as_f64().unwrap(), 2000.0);
    // 400 over each gable.
    near(ridge["length"].as_f64().unwrap(), 6650.0 + 2.0 * 400.0);
    let all = of("walls");
    let list = |name: &str| {
        let own = all.iter().filter_map(|own| own.params[name].as_array());
        own.flatten().cloned().collect::<Vec<_>>()
    };
    assert_eq!(list("walls").len(), 4 + 2, "four walls and two gables");
    let openings = list("openings");
    let openings = openings
        .iter()
        .map(|own| (own["kind"].as_str(), own["position"].as_f64()));
    let mut openings: Vec<_> = openings.collect();
    openings.sort_by_key(|(kind, _)| *kind);
    assert_eq!(
        openings,
        [(Some("door"), Some(1000.0)), (Some("window"), Some(3500.0))]
    );
}

/// What the application adds for looking at the model.
const fn looks(id: &'static str, word: Text) -> CommandSpec {
    CommandSpec {
        id,
        word,
        label: word,
        help: word,
        group: CommandGroup::Edit,
        shortcut: None,
        params: &[],
    }
}

fn stage(host: Host, settings: Settings) -> Stage {
    let mut stage = Stage::with(host, settings, [1280.0, 800.0], 1.0);
    for (id, en, de) in [
        ("view.top", "top", "oben"),
        ("view.space", "space", "schräg"),
    ] {
        stage.window().add_command(looks(id, Text::new(en, de)));
    }
    stage.run();
    look(&mut stage, SLANTED);
    stage
}

/// Yaw and pitch as the application has them for these views.
const FROM_ABOVE: [f64; 2] = [-FRAC_PI_2, FRAC_PI_2];
const SLANTED: [f64; 2] = [-1.0, 0.6];

/// What the application tells once the view has come to rest.
fn look(stage: &mut Stage, looks: [f64; 2]) {
    stage.window().view_rests(looks, false);
    stage.run();
}

/// What the application does with the commands for the view.
fn follow_view(stage: &mut Stage) {
    let invoked = std::mem::take(&mut stage.harness.state_mut().invoked);
    for id in invoked {
        match id {
            "view.top" => look(stage, FROM_ABOVE),
            "view.space" => look(stage, SLANTED),
            other => stage.harness.state_mut().invoked.push(other),
        }
    }
}

fn in_language(language: Language) -> Settings {
    Settings {
        language,
        ..Settings::default()
    }
}

/// Opens the list and takes the lesson. An empty drawing is what the application adds.
fn start(stage: &mut Stage, name: &str) {
    let is_german = stage.window().settings().language == Language::German;
    stage.write(if is_german { "üben\n" } else { "practise\n" });
    stage
        .harness
        .get_by_label_contains(&format!("{name}, "))
        .click();
    stage.run();
    let mut known = KNOWN.iter();
    let known = known.find(|own| own.names.contains(&name)).unwrap();
    fresh(stage, known.id);
}

/// What the application does when a lesson asks for an empty drawing.
fn fresh(stage: &mut Stage, id: &str) {
    let scene = stage.harness.state_mut();
    if scene.invoked.last() == Some(&"help.lessons") {
        assert_eq!(scene.given.last().unwrap()["lesson"], json!(id));
        scene.invoked.clear();
        stage.host().run("file.new", &json!({"discard": true}));
        stage.run();
    }
}

/// The step on the card, counted from 1; 0 when the lesson is over.
fn step(stage: &Stage) -> usize {
    let said = stage.told("Übung einklappen");
    let step = said.split_once("Schritt ").map(|(_, rest)| rest);
    step.map_or(0, |rest| rest.split(' ').next().unwrap().parse().unwrap())
}

/// Clicks the line on the card and returns it.
fn take_line(stage: &mut Stage, label: &str) -> Option<String> {
    let node = stage.harness.query_by_label_contains(label)?;
    let line = node.accesskit_node().label()?;
    node.click();
    stage.run();
    Some(line.split_once(": ")?.1.to_owned())
}

/// One test for each lesson, so that they run side by side.
macro_rules! in_each_lesson {
    ($($name:ident: $does:ident;)*) => {$(
        mod $name {
            #[test]
            fn frame() { super::$does(&super::FRAME); }
            #[test]
            fn carport() { super::$does(&super::CARPORT); }
            #[test]
            fn house() { super::$does(&super::HOUSE); }
        }
    )*};
}

in_each_lesson! {
    every_line_on_the_card_does_its_step_in_both_languages: by_lines;
    a_drawing_that_was_never_saved_is_done_again_up_to_where_it_was_left: never_saved;
    the_button_of_each_step_leads_through_it: by_buttons;
}

fn by_lines(known: &Known) {
    for (at, language) in [Language::English, Language::German]
        .into_iter()
        .enumerate()
    {
        let (label, header) = [
            ("Line to type: ", "Fold the lesson"),
            ("Zeile zum Tippen: ", "Übung einklappen"),
        ][at];
        let word = ["Step ", "Schritt "][at];
        {
            let mut stage = stage(Host::default(), in_language(language));
            start(&mut stage, known.names[at]);
            let mut clicks = 0;
            for step in 1..=known.steps {
                let here = |stage: &Stage, step: usize| {
                    let count = known.steps;
                    let of = ["of", "von"][at];
                    stage
                        .told(header)
                        .ends_with(&format!("{word}{step} {of} {count}"))
                };
                assert!(
                    here(&stage, step),
                    "{language:?} {step}: {}",
                    stage.told(header)
                );
                let mut lines = Vec::new();
                while here(&stage, step) {
                    let other = ["or type this line:", "oder tippe diese Zeile:"][at];
                    clicks += usize::from(stage.shows(other));
                    let Some(line) = take_line(&mut stage, label) else {
                        look(&mut stage, [0.0, 0.6]);
                        assert!(!here(&stage, step), "the view was turned");
                        break;
                    };
                    assert_eq!(stage.line(), line, "it waits in the command line");
                    names_values(&mut stage, &line, language);
                    assert!(here(&stage, step) && stage.bar_has_focus());
                    stage.write("\n");
                    follow_view(&mut stage);
                    assert!(
                        !lines.contains(&line),
                        "{language:?} {step}: it does not help at once"
                    );
                    lines.push(line);
                }
            }
            assert!(!stage.told(header).contains(word), "it is over");
            assert_eq!(clicks, known.clicks, "{language:?}: ways without typing");
            (known.check)(stage.host());
        }
    }
}

fn never_saved(known: &Known) {
    let mut settings = in_language(Language::German);
    for at in 1..=known.steps {
        let mut stage = stage(Host::default(), settings);
        start(&mut stage, known.names[1]);
        assert_eq!(step(&stage), at);
        show(&mut stage);
        assert_eq!(step(&stage), (at + 1) % (known.steps + 1));
        stage.click("Beenden");
        assert!(!stage.shows("Übung einklappen"));
        settings = stage.window().settings().clone();
        if at == known.steps {
            (known.check)(stage.host());
            stage.write("üben\n");
            assert!(stage.shows("geschafft") && !stage.shows("Von vorn"));
        }
    }
}

/// Wrong ways for each goal: after so many finished steps somebody types this. The card says it at this step. Undo takes it
/// back, and "Zeig es mir" mends it without that, so that nothing is left over but what was drawn beside the frame.
#[test]
fn a_near_miss_is_told_where_it_happens_and_can_be_mended() {
    let cases = [
        (
            0,
            "balken 0;0;0 x3000 100x200",
            1,
            0,
            "Die Schwelle ist 100 × 200, für diesen Rahmen brauchst du 120 × 200.",
        ),
        (
            0,
            "balken 0;0;50 x3000 120x200",
            1,
            0,
            "Die Schwelle liegt auf der Höhe 50, für diesen Rahmen gehört sie auf 0.",
        ),
        (
            0,
            "balken 1000;0;0 x3000 120x200",
            1,
            0,
            "Die Schwelle stimmt, beginnt aber bei 1000;0;0. In dieser Übung ist der Platz 0;0;0.",
        ),
        (
            0,
            "balken 500;500;0 y3000 120x200",
            1,
            1,
            "Die Schwelle soll in Richtung x liegen, nicht quer dazu.",
        ),
        // The right one is there as well, but inside the wrong one.
        (
            0,
            "balken 0;0;0 x3000 100x200\nbalken 0;0;0 x3000 120x200",
            1,
            0,
            "steckt in #2",
        ),
        (
            2,
            "balken 100;0;200 z1900 100x100",
            3,
            0,
            "Der Pfosten ist 1900 hoch, für das Rähm brauchst du 2000.",
        ),
        (
            2,
            "balken 100;0;0 z2000 100x100",
            3,
            0,
            "Der Pfosten beginnt auf der Höhe 0, die Oberkante der Schwelle liegt auf 200.",
        ),
        // From 40 to 140 across, and the sill reaches from 0 to 120.
        (
            2,
            "balken 100;40;200 z2000 100x100",
            3,
            0,
            "Der Pfosten steht um 20 neben der Schwelle, er soll ganz darauf stehen.",
        ),
        (
            2,
            "balken 1400;0;200 z2000 100x100",
            3,
            0,
            "Der Pfosten stimmt, beginnt aber bei 1400;0;200. In dieser Übung ist der Platz 100;0;200.",
        ),
        (
            3,
            "kopieren #2 @2500;0;0",
            4,
            0,
            "Die Pfosten stehen 2500 auseinander, für das Rähm brauchst du 2700.",
        ),
        (
            3,
            "kopieren #2 @1350;0;0 count=2",
            4,
            0,
            "ist zu viel, davon brauchst du hier nur 2.",
        ),
        (
            4,
            "balken 0;0;2100 x3000 120x200",
            5,
            0,
            "Das Rähm liegt auf der Höhe 2100, die Pfosten enden auf 2200.",
        ),
        (
            4,
            "balken 0;0;2200 x3000 120x200\nbalken 0;0;2200 x3000 120x200",
            5,
            0,
            "ist zu viel, davon brauchst du hier nur 1.",
        ),
        // Later the post is not where it was. It is moved back, not drawn once more.
        (
            5,
            "schieben #2 @20;0;0",
            3,
            0,
            "Der Pfosten stimmt, beginnt aber bei 120;0;200. In dieser Übung ist der Platz 100;0;200.",
        ),
        (6, "balken 0;0;0 x500 60x60", 7, 0, "steckt in #1"),
        (
            7,
            "balken 1400;0;200 z2000 80x100\nzapfen #5 #1",
            7,
            1,
            "Es sind 5 Zapfen, dieser Rahmen braucht nur 4.",
        ),
        (
            7,
            "lösen #2",
            7,
            0,
            "Es sind 3 Zapfen, dieser Rahmen braucht 4.",
        ),
    ];
    let timbers = [0, 1, 1, 2, 3, 4, 4, 4, 4];
    for (done, typed, at, beside, says) in cases {
        let mut stage = after(done);
        assert!(
            done == 0 || !offers_undo(&stage),
            "{done}: nothing differs yet"
        );
        for line in typed.lines() {
            stage.write(&format!("{line}\n"));
        }
        assert_eq!((step(&stage), stage.shows(says)), (at, true), "{typed}");
        stage.click("Rückgängig");
        assert!(!stage.shows(says), "{typed}, taken back");
        stage.write("wiederholen\n");
        assert_eq!(
            (step(&stage), stage.shows(says)),
            (at, true),
            "{typed}, done again"
        );
        for _ in 0..3 {
            if step(&stage) <= done + 1 {
                stage.click("Zeig es mir");
            }
        }
        assert_eq!(step(&stage), done + 2, "{typed}, then what the card offers");
        let count = stage.host().elements().len();
        assert_eq!(count, timbers[done + 1] + beside, "{typed}");
    }
}

/// The same for what is built from values: one too many, at the wrong place, of the wrong kind, changed afterwards. What the
/// card offers then leads on without a trace of it.
const WRONG: &[(&Known, usize, &str, usize, &str)] = &[
    (
        &CARPORT,
        0,
        "carport 500;0 6500;5000 height=2250",
        1,
        "Das Carport beginnt bei 500;0. In dieser Übung ist der Platz 0;0.",
    ),
    (
        &CARPORT,
        0,
        "carport 6000;5000 0;0 height=2250",
        1,
        "Die Pfetten dieses Carports laufen nicht in Richtung x.",
    ),
    (
        &CARPORT,
        0,
        "carport 0;0 5000;5000 height=2250",
        1,
        "Das Carport ist 5000 lang, für diese Übung sollen es 6000 sein.",
    ),
    (
        &CARPORT,
        2,
        "carportdaten 1 height=2300",
        3,
        "Das Carport ist unter der Pfette 2300 hoch, hier sollen es 2400 sein.",
    ),
    (
        &CARPORT,
        2,
        "carport 0;9000 6000;14000 height=2250",
        3,
        "Carport 2 ist zu viel, in dieser Übung brauchst du nur 1.",
    ),
    (
        &CARPORT,
        3,
        "carportdaten 1 posts=2",
        4,
        "In jeder Reihe stehen 2 Pfosten, hier sollen es 4 sein.",
    ),
    // Changed afterwards: the step that asks for it begins once more.
    (
        &CARPORT,
        4,
        "carportdaten 1 pitch=12",
        4,
        "Das Dach hat 12 Grad Neigung, hier sollen es 8 sein.",
    ),
    (
        &CARPORT,
        6,
        "carportdaten 1 length=7000",
        1,
        "Das Carport ist 7000 lang, für diese Übung sollen es 6000 sein.",
    ),
    (
        &HOUSE,
        0,
        "wand 6000;0;0 x-6000 height=2500",
        1,
        "Die erste Wand soll in Richtung x laufen",
    ),
    (
        &HOUSE,
        0,
        "wand 0;0;0 x5000 height=2500",
        1,
        "Die Wand endet bei 5000;0, für dieses Haus soll es 6000;0 sein.",
    ),
    (
        &HOUSE,
        0,
        "wand 0;0;0 x6000 height=2400",
        1,
        "Die Wand ist 2400 hoch, für dieses Haus sollen es 2500 sein.",
    ),
    (
        &HOUSE,
        1,
        "wand 6000;0;0 y3500 height=2500",
        2,
        "Die Wand endet bei 6000;3500, für dieses Haus soll es 6000;4000 sein.",
    ),
    (
        &HOUSE,
        2,
        "wand 9000;0;0 y4000 height=2500",
        3,
        "Wand 5 ist zu viel, in dieser Übung sind es bis hier nur 4.",
    ),
    (
        &HOUSE,
        2,
        "fensteröffnung 1 1000",
        3,
        "Das ist eine Öffnung für ein Fenster, hier kommt zuerst eine Tür.",
    ),
    (
        &HOUSE,
        2,
        "tür 2 1000",
        3,
        "Das hier ist in einer anderen Wand. Es gehört in die erste.",
    ),
    (
        &HOUSE,
        2,
        "tür 1 1500",
        3,
        "Die Tür beginnt 1500 vom Anfang der Wand, hier sollen es 1000 sein.",
    ),
    (
        &HOUSE,
        3,
        "tür 1 3000",
        4,
        "Das ist eine Öffnung für eine Tür, hier brauchst du ein Fenster.",
    ),
    (
        &HOUSE,
        5,
        "dach alle 40 shape=hip",
        6,
        "Das Dach hat 4 Flächen, hier sollen es 2 sein: ein Satteldach.",
    ),
    (
        &HOUSE,
        5,
        "dach alle 30",
        6,
        "Das Dach hat 30 Grad Neigung, hier sollen es 40 sein.",
    ),
    (
        &HOUSE,
        7,
        "dachdaten 1 pitch=50",
        8,
        "Das Dach hat 50 Grad Neigung, hier sollen es 45 sein.",
    ),
    (
        &HOUSE,
        8,
        "öffnung opening=1 position=1200",
        3,
        "Die Tür beginnt 1200 vom Anfang der Wand, hier sollen es 1000 sein.",
    ),
];

#[test]
fn a_carport_built_wrong_is_told_and_put_right() {
    put_right(&CARPORT);
}

#[test]
fn a_house_built_wrong_is_told_and_put_right() {
    put_right(&HOUSE);
}

fn put_right(known: &Known) {
    let mut stage = after_in(known, 0);
    let own = WRONG.iter().filter(|(own, ..)| own.id == known.id);
    for (_, done, typed, at, says) in own {
        go_on(&mut stage, done + 1);
        assert_eq!(step(&stage), done + 1, "before {typed}");
        assert!(*done == 0 || !offers_undo(&stage), "nothing differs yet");
        let before = stage.host().constructions();
        stage.write(&format!("{typed}\n"));
        let card = said(&stage);
        assert_eq!(
            (step(&stage), stage.shows(says)),
            (*at, true),
            "{typed}: {card}"
        );
        click_on_card(&mut stage, "Rückgängig");
        assert!(!stage.shows(says), "{typed}, taken back");
        assert!(
            stage.host().constructions() == before,
            "{typed}, taken back"
        );
        stage.write("wiederholen\n");
        assert_eq!(
            (step(&stage), stage.shows(says)),
            (*at, true),
            "{typed}, done again"
        );
        // As often as the program has to do something about it.
        for _ in 0..4 {
            if step(&stage) <= *done && stage.shows("Zeig es mir") || stage.shows(says) {
                click_on_card(&mut stage, "Zeig es mir");
            }
        }
        assert!(
            step(&stage) > *done && !stage.shows(says),
            "{typed}, put right"
        );
        assert!(!offers_undo(&stage), "{typed}, put right without a trace");
        for _ in 0..8 {
            if stage.host().constructions() != before {
                stage.write("rückgängig\n");
            }
        }
        assert_eq!(step(&stage), done + 1, "{typed}, for the next one");
    }
    go_on(&mut stage, 0);
    (known.check)(stage.host());
}

/// Over the open results of the check the card is low and has to be scrolled.
fn click_on_card(stage: &mut Stage, label: &str) {
    stage.harness.get_by_label(label).scroll_to_me();
    stage.run();
    stage.click(label);
}

/// States that no single value shows: moved up, turned, a timber gone or beside, what lies on the walls left behind. The
/// card says it at this step with this sentence, and following only what it offers leads to the end. None of the lines
/// deletes anything or does nothing.
const LOST: &[(&Known, usize, &str, usize, &str)] = &[
    (
        &CARPORT,
        1,
        "drehen alle 23",
        1,
        "laufen nicht in Richtung x.",
    ),
    (
        &CARPORT,
        4,
        "schieben alle z 1000",
        5,
        "Das Carport beginnt bei 0;0;1000. In dieser Übung ist der Platz 1000;0;0.",
    ),
    (
        &CARPORT,
        4,
        "drehen alle 90",
        1,
        "laufen nicht in Richtung x.",
    ),
    (
        &CARPORT,
        4,
        "löschen {purlin}",
        1,
        "einzeln gelöscht oder verschoben.",
    ),
    (
        &CARPORT,
        4,
        "schieben {purlin} x 1000",
        1,
        "einzeln gelöscht oder verschoben.",
    ),
    (
        &CARPORT,
        4,
        "schieben {purlin} z 50",
        1,
        "einzeln gelöscht oder verschoben.",
    ),
    (
        &CARPORT,
        4,
        "löschen {brace}",
        1,
        "einzeln gelöscht oder verschoben.",
    ),
    (
        &HOUSE,
        6,
        "schieben alle x 500",
        1,
        "Die Wand beginnt bei 500;0, für dieses Haus soll es 0;0 sein.",
    ),
    (
        &HOUSE,
        6,
        "schieben alle z 500",
        1,
        "Die Wand beginnt auf der Höhe 500, hier soll sie auf 0 stehen.",
    ),
    (
        &HOUSE,
        8,
        "drehen alle 23",
        1,
        "Die erste Wand soll in Richtung x laufen",
    ),
    (
        &HOUSE,
        9,
        "wanddaten 2 start=6300;0 end=6300;4000",
        10,
        "Sie ist 6350 × 4350 groß, die Wände brauchen 6650 × 4350.",
    ),
    (
        &HOUSE,
        9,
        "wanddaten 2 start=6400;0 end=6400;4000 take_along=ja",
        10,
        "Die Wand beginnt bei 6400;0, jetzt soll es 6300;0 sein.",
    ),
    (
        &HOUSE,
        9,
        "wanddaten 2 start=6400;0 end=6400;4000 take_along=ja\nwanddaten 2 start=6300;0 end=6300;4000",
        10,
        "Sie ist 6750 × 4350 groß, die Wände brauchen 6650 × 4350.",
    ),
    (
        &HOUSE,
        9,
        "schieben alle x 300",
        1,
        "Die Wand beginnt bei 300;0, für dieses Haus soll es 0;0 sein.",
    ),
];

#[test]
fn a_carport_that_is_no_longer_whole_is_led_to_the_end() {
    lead_to_the_end(&CARPORT);
}

#[test]
fn a_house_that_was_moved_is_led_to_the_end() {
    lead_to_the_end(&HOUSE);
}

fn lead_to_the_end(known: &Known) {
    let own = LOST.iter().filter(|(own, ..)| own.id == known.id);
    for (_, done, typed, at, says) in own {
        let mut stage = after_in(known, *done);
        let mut typed = (*typed).to_owned();
        for (place, name) in [("{purlin}", "Pfette"), ("{brace}", "Kopfband")] {
            let all = stage.host().elements();
            if let Some(own) = all.iter().find(|own| own.name == name) {
                typed = typed.replace(place, &format!("#{}", own.id));
            }
        }
        for line in typed.lines() {
            stage.write(&format!("{line}\n"));
        }
        let card = said(&stage);
        assert_eq!(
            (step(&stage), card.contains(says)),
            (*at, true),
            "{typed}: {card}"
        );
        let mut lines = Vec::new();
        while step(&stage) != 0 {
            let line = stage.harness.query_by_label_contains("Zeile zum Tippen: ");
            let line = line.and_then(|line| line.accesskit_node().label());
            if let Some((_, line)) = line.as_deref().and_then(|line| line.split_once(": ")) {
                names_values(&mut stage, line, Language::German);
                lines.push(line.to_owned());
            }
            assert!(lines.len() < 25, "{typed}: {lines:#?}");
            let state = |stage: &mut Stage| (stage.host().document().state, step(stage));
            let before = state(&mut stage);
            show_once(&mut stage);
            let is_told = [2, 6, 8].contains(&before.1) && known.id == "carport";
            assert!(
                is_told || state(&mut stage) != before,
                "{typed}: {lines:#?}, {}",
                said(&stage)
            );
        }
        let deletes = |line: &&String| {
            ["weg ", "löschen", "entfernen"]
                .iter()
                .any(|word| line.contains(word))
        };
        assert_eq!(lines.iter().find(deletes), None, "{typed}");
        (known.check)(stage.host());
    }
}

/// Whoever goes on in another order, or changes the house before the lesson asks for it, is not held up.
#[test]
fn what_a_later_step_asks_for_is_no_mistake() {
    let mut stage = after_in(&HOUSE, 2);
    stage.write("fenster 1 3000\n");
    assert_eq!((step(&stage), offers_undo(&stage)), (3, false));
    stage.write("tür 1 1000\n");
    assert_eq!(step(&stage), 5);
    let mut stage = after_in(&HOUSE, 1);
    stage.write("wand 0;4000;0 y-4000 height=2500\n");
    assert_eq!((step(&stage), offers_undo(&stage)), (2, false));
    show(&mut stage);
    assert_eq!(
        (step(&stage), !stage.host().elements().is_empty()),
        (3, true)
    );
    // Looking from above alone is not looking at it from two sides, also when the view has come to rest there.
    let mut stage = after_in(&CARPORT, 1);
    stage.write("oben\n");
    look(&mut stage, FROM_ABOVE);
    assert_eq!(step(&stage), 2);
    look(&mut stage, SLANTED);
    assert_eq!(step(&stage), 3);
    // The part lists are in front before they are asked for.
    let mut stage = after_in(&CARPORT, 6);
    stage.write("stücklisten\n");
    assert_eq!(step(&stage), 7);
    show_once(&mut stage);
    assert_eq!(step(&stage), 0);
    // The check goes on beside the window, and the step is done when it is through.
    let mut stage = after_in(&CARPORT, 5);
    stage.host().is_checking = true;
    stage.write("kollision\n");
    assert_eq!(step(&stage), 6);
    stage.host().is_checking = false;
    stage.run();
    assert_eq!(step(&stage), 7);
}

/// The settings say what new walls, floors and carports are made of. The lessons ask only for what their lines name.
#[test]
fn other_usual_values_do_not_stop_a_lesson() {
    let walls = UsualWalls {
        layers: "platte 12 GF; platte 15 OSB/3; ständer 200; platte 60 WF".to_owned(),
        ..UsualWalls::default()
    };
    let floors = UsualFloors {
        joist_height: 280.0,
        ..UsualFloors::default()
    };
    let posts = CanopyRules {
        post_spacing: 6000.0,
        ..CanopyRules::default()
    };
    for known in [&CARPORT, &HOUSE] {
        let mut host = Host::default();
        host.session.set_usual(walls.clone()).unwrap();
        host.session.set_usual(floors.clone()).unwrap();
        host.session.set_usual(posts.clone()).unwrap();
        let mut stage = stage(host, in_language(Language::German));
        start(&mut stage, known.names[1]);
        go_on(&mut stage, 0);
    }
}

/// Whether the card does. The button in the title says what it takes back.
fn offers_undo(stage: &Stage) -> bool {
    stage.harness.query_by_label("Rückgängig").is_some()
}

/// The German lesson after so many steps, each of them shown.
fn after(done: usize) -> Stage {
    after_in(&FRAME, done)
}

fn after_in(known: &Known, done: usize) -> Stage {
    let mut stage = stage(Host::default(), in_language(Language::German));
    start(&mut stage, known.names[1]);
    go_on(&mut stage, done + 1);
    stage
}

/// Shows step after step up to this one; 0 is the end.
fn go_on(stage: &mut Stage, to: usize) {
    while step(stage) != to {
        let at = step(stage);
        show(stage);
        assert!(
            step(stage) == at + 1 || step(stage) == 0,
            "{at}: {}",
            said(stage)
        );
    }
}

/// All that can be read, for whoever has to find out why a test failed.
fn said(stage: &Stage) -> String {
    let nodes = stage.harness.query_all_by_label_contains(" ");
    let nodes = nodes.filter_map(|node| {
        let node = node.accesskit_node();
        node.label().or_else(|| node.value())
    });
    nodes.collect::<Vec<_>>().join(" | ")
}

/// Every value on the line has the name that the program itself writes in this language.
fn names_values(stage: &mut Stage, line: &str, language: Language) {
    for (name, _) in line.split(' ').filter_map(|part| part.split_once('=')) {
        let mut specs = stage.host().specs().iter();
        let is_so = specs.any(|spec| {
            let is_it = line.starts_with(&format!("{} ", spec.word.get(language)));
            let mut names = spec.params.iter();
            is_it && names.any(|param| typed_name(spec, param, language) == name)
        });
        assert!(is_so, "{name} in {line}");
    }
}

/// Lets the program do the line on the card, or turns the view where there is none.
fn show_once(stage: &mut Stage) {
    if stage.shows("Zeig es mir") {
        stage.click("Zeig es mir");
        follow_view(stage);
    } else {
        look(stage, [0.0, 0.6]);
    }
}

/// Lets the program do the step on the card, however many lines it has.
fn show(stage: &mut Stage) {
    let at = step(stage);
    for _ in 0..4 {
        if step(stage) == at && stage.shows("Zeig es mir") {
            stage.click("Zeig es mir");
            follow_view(stage);
        }
    }
    if step(stage) == at {
        look(stage, [0.0, 0.6]);
    }
}

#[test]
fn whoever_goes_back_deletes_or_does_it_differently_is_not_lost() {
    let mut stage = after(5);
    // Two steps back, the second one with the plate gone as well.
    stage.write("rückgängig\n");
    assert_eq!(step(&stage), 5);
    stage.write("rückgängig\n");
    assert_eq!(step(&stage), 4);
    stage.write("wiederholen\nwiederholen\n");
    assert_eq!(step(&stage), 6);
    // Without the sill it begins again there, and what stands on it is still right once it is back.
    stage.write("löschen #1\n");
    assert_eq!(step(&stage), 1);
    stage.write("balken 0;0;0 x3000 120x200\n");
    assert_eq!(step(&stage), 6);
    // The tenon on the sill instead of on the post: the command refuses it, and the card says what to do.
    let sill = stage.host().elements().last().unwrap().id;
    stage.write(&format!("zapfen #{sill} #2\n"));
    let says = "Der Zapfen gehört an den Pfosten und das Loch in das andere Holz. Nenne also den Pfosten zuerst.";
    assert_eq!((step(&stage), stage.shows(says)), (6, true));
    // The post is chosen already when the step asks for it.
    stage.click("Zeig es mir");
    stage.write("wählen #2\n");
    stage.click("Zeig es mir");
    assert_eq!(step(&stage), 8);
    stage.click("Zeig es mir");
    assert_eq!(step(&stage), 9);
    // A post drawn from the top is a post.
    let mut stage = after(2);
    stage.write("balken 200;0;2200 z-2000 100x100\n");
    assert_eq!(step(&stage), 4);
}

#[test]
fn a_lesson_goes_on_in_its_drawing_in_its_file_or_from_nothing() {
    let name = FRAME.names[1];
    let mut stage = after(4);
    let file: PathBuf = host::folder().join("Rahmen.frato");
    stage.host().run("file.save", &json!({"path": file}));
    stage.run();
    // Left and taken up at once: the drawing is still there.
    stage.click("Beenden");
    start(&mut stage, name);
    assert_eq!((step(&stage), stage.host().elements().len()), (5, 3));

    // Another drawing takes its place, and the way back is told.
    stage.write("neu\n");
    assert!(!stage.shows("Übung einklappen"));
    assert!(stage.shows("Die Übung „Der erste Rahmen“ wartet."));
    // Work in that one is asked about before the file of the lesson comes back.
    stage.write("balken 0;0;0 x500 60x60\n");
    start(&mut stage, name);
    assert!(stage.shows("Änderungen speichern?"));
    stage.click("Abbrechen");
    assert!(!stage.shows("Übung einklappen"));
    start(&mut stage, name);
    stage.click("Nicht speichern");
    assert_eq!((step(&stage), stage.host().elements().len()), (5, 3));
    assert_eq!(stage.host().document().path.as_ref(), Some(&file));

    // The file is gone, or cannot be read any more: the finished steps are done again.
    let settings = stage.window().settings().clone();
    std::fs::write(&file, "nothing").unwrap();
    let mut stage = self::stage(Host::default(), settings.clone());
    start(&mut stage, name);
    assert!(!stage.shows("Übung einklappen"));
    start(&mut stage, name);
    assert_eq!((step(&stage), stage.host().elements().len()), (5, 3));
    std::fs::remove_file(&file).unwrap();
    let mut stage = self::stage(Host::default(), settings);
    start(&mut stage, name);
    assert_eq!((step(&stage), stage.host().elements().len()), (5, 3));
}

#[test]
fn what_is_kept_of_other_lessons_stays_and_nonsense_costs_nothing() {
    let kept = json!({"lessons": {"frame": {"steps": 900, "told": "x"}, "later": {"steps": 3, "more": [1]}}});
    let settings: Settings = serde_json::from_value(kept).unwrap();
    let mut stage = stage(Host::default(), settings);
    // As many steps as there are not: it is over, and begins again.
    start(&mut stage, FRAME.names[1]);
    assert_eq!(step(&stage), 1);
    stage.click("Zeig es mir");
    let kept = serde_json::to_value(stage.window().settings()).unwrap();
    let expected = json!({
        "frame": {"steps": 1, "told": 0, "finished": false},
        "later": {"steps": 3, "more": [1]},
    });
    assert_eq!(kept["lessons"], expected);
}

#[test]
fn what_was_chosen_or_taken_back_in_between_leads_on() {
    // A post that was chosen before counts once it is chosen again. The sill is no post.
    let mut stage = after(6);
    stage.write("wählen #2\n");
    stage.click("Zeig es mir");
    assert_eq!(step(&stage), 8);
    stage.write("wählen #1\n");
    assert_eq!(step(&stage), 8);
    stage.write("wählen #2\nwählen #2\n");
    assert_eq!(step(&stage), 9);
    // Something else is drawn after going back, so nothing can be done again. The lesson begins there once more.
    stage.write("rückgängig\n");
    assert_eq!(step(&stage), 9);
    stage.write("balken 0;5000;0 x500 60x60\n");
    assert_eq!(step(&stage), 7);
    for left in [9, 9, 0] {
        stage.click("Zeig es mir");
        assert_eq!(step(&stage), left);
    }
    // A pair where all four are asked for: the button wants Enter first.
    let mut stage = after(6);
    stage.write("zapfen #1 #2\n");
    assert!(stage.shows("Hier entstehen alle vier Zapfen auf einmal: Knopf, Enter,"));
    assert!(!offers_undo(&stage), "nothing came into the drawing");
    // What the step has said goes with it.
    stage.click("Zeig es mir");
    let says = "Zapfenverbindung: ";
    assert!(stage.shows(says));
    stage.write("rückgängig\n");
    assert!(!stage.shows(says));
}

#[test]
fn a_file_that_holds_something_else_by_now_is_left_alone() {
    let name = FRAME.names[1];
    let mut stage = after(4);
    let file = host::folder().join("Rahmen.frato");
    stage.host().run("file.save", &json!({"path": file}));
    stage.run();
    let settings = stage.window().settings().clone();
    stage.click("Beenden");
    stage.write("löschen #1,#2\n");
    stage.host().run("file.save", &json!({"path": file}));
    let before = std::fs::read(&file).unwrap();
    let mut stage = self::stage(Host::default(), settings);
    start(&mut stage, name);
    assert!(stage.shows("In der Datei dieser Übung ist inzwischen etwas anderes."));
    assert_eq!((step(&stage), stage.host().elements().len()), (5, 3));
    // The drawing has nothing of the file, not its name either.
    assert_eq!(stage.host().document().path, None);
    assert!(stage.shows("Neue Zeichnung") && !stage.shows("aus Rahmen.frato"));
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

#[test]
fn the_lessons_are_found_with_a_drawing_open() {
    for word in ["lernen", "lektion", "tutorial", "learn", "lesson"] {
        let mut stage = stage(Host::truss(), in_language(Language::German));
        stage.write(&format!("{word}\n"));
        assert!(stage.shows("noch nicht"), "{word}");
    }
    let mut stage = stage(Host::truss(), in_language(Language::German));
    stage.click("Hilfe").click("Üben …");
    let rows = stage.harness.query_all_by_label_contains(" min · ");
    assert_eq!(
        rows.count(),
        KNOWN.len(),
        "each lesson is in the table above"
    );
}

/// Presses the button on the card and does what the text of the step says, with the mouse as far as it goes.
fn by_buttons(known: &Known) {
    for (at, answers) in known.buttons {
        let mut stage = after_in(known, at - 1);
        for answer in *answers {
            assert_eq!(step(&stage), *at);
            match answer {
                Press(word) => {
                    let label = format!("{word}: ");
                    let of_card = |node: &Node<'_>| {
                        let own = node.accesskit_node().label();
                        own.is_some_and(|own| own.starts_with(&label))
                    };
                    let nodes = stage.harness.query_all_by_label_contains(&label);
                    nodes.into_iter().find(of_card).unwrap().click();
                    stage.run();
                }
                Type(text) => {
                    stage.write(text);
                }
                Click(id) => assert!(stage.pick(Pick::Element(*id)), "{at}: #{id}"),
            }
            follow_view(&mut stage);
        }
        assert_eq!(
            step(&stage),
            (at + 1) % (known.steps + 1),
            "{at}: {}",
            said(&stage)
        );
    }
}
