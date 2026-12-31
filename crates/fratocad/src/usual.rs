//! What new constructions are made of, as commands, as keys of the settings file and as rows of the settings. Which
//! values there are is in the tables of the session; here stands only where they appear. Spec: `docs/specs/settings.md`.

use frato_command::{CommandGroup, CommandSpec, Message, ParamSpec, Text};
use frato_session::{
    CanopyRules, Rule, Session, TimberwallRules, Usual, UsualBraces, UsualElements, UsualFasteners,
    UsualFloors, UsualMaterials, UsualPanels, UsualRailings, UsualRoofs, UsualStairs, UsualTenons,
    UsualValues, UsualWalls, Word,
};
use frato_ui::{SettingChoice, SettingControl, SettingGroup, SettingRow};
use serde_json::{Map, Value};

/// Where one set of usual values appears.
trait Page: Usual {
    /// The command that changes it.
    const COMMAND: &'static str;
    /// The key in the file. Only what differs from the program's own stands there.
    const KEY: &'static str;
    const GROUP: SettingGroup;
    /// More words that people look for.
    const WORDS_TO_FIND: Text;
    /// For whoever gives the command nothing.
    const EXAMPLE: [&'static str; 2];

    /// The heading over a value.
    fn part(name: &str) -> Text;
}

impl Page for CanopyRules {
    const COMMAND: &'static str = "settings.canopy";
    const KEY: &'static str = "carport";
    const GROUP: SettingGroup = SettingGroup::Canopy;
    const WORDS_TO_FIND: Text = Text::new(
        "terrace porch canopy lean-to section default",
        "Terrassendach Vordach Pultdach Überdachung Querschnitt Vorgabe",
    );
    const EXAMPLE: [&'static str; 2] = ["usualcarport leg=700", "carportüblich leg=700"];

    fn part(name: &str) -> Text {
        match name {
            "material" => NONE,
            "post_width" | "post_depth" | "post_spacing" | "gap" => Text::new("Posts", "Pfosten"),
            "brace_width" | "brace_height" | "leg" => Text::new("Braces", "Kopfbänder"),
            "tenon" | "tenon_thickness" => Text::new("Tenons", "Zapfen"),
            "purlin_width" | "purlin_height" | "overhang" => Text::new("Purlins", "Pfetten"),
            "ledger_width" | "ledger_height" => {
                Text::new("Ledger at the house", "Streichbalken am Haus")
            }
            _ => Text::new("Rafters", "Sparren"),
        }
    }
}

impl Page for TimberwallRules {
    const COMMAND: &'static str = "settings.timberwall";
    const KEY: &'static str = "timber_framed_wall";
    const GROUP: SettingGroup = SettingGroup::Timberwall;
    const WORDS_TO_FIND: Text = Text::new(
        "timber-framed wall half-timbering post rail brace section default",
        "Fachwerkwand Riegelwand Ständerwerk Stiel Strebe Rähm Querschnitt Vorgabe",
    );
    const EXAMPLE: [&'static str; 2] =
        ["usualtimberframe thickness=160", "fachwerküblich dicke=160"];

    fn part(name: &str) -> Text {
        match name {
            "material" => NONE,
            "post_width" | "corner_width" | "post_spacing" => Text::new("Posts", "Stiele"),
            "rail_height" | "rail_spacing" => Text::new("Rails", "Riegel"),
            "brace_width" | "brace_gap" => Text::new("Braces", "Streben"),
            "tenon" | "tenon_thickness" | "pins" => Text::new("Tenons", "Zapfen"),
            _ => Text::new("Wall, sill and plate", "Wand, Schwelle und Rähm"),
        }
    }
}

impl Page for UsualWalls {
    const COMMAND: &'static str = "settings.walls";
    const KEY: &'static str = "new_walls";
    const GROUP: SettingGroup = SettingGroup::Houses;
    const WORDS_TO_FIND: Text = Text::new(
        "wall stud framing layers cladding default",
        "Wand Ständerabstand Holzrahmenbau Schichten Beplankung Vorgabe",
    );
    const EXAMPLE: [&'static str; 2] = ["usualwall spacing=600", "wandüblich ständerraster=600"];

    fn part(_: &str) -> Text {
        Text::new("New walls", "Neue Wände")
    }
}

impl Page for UsualFloors {
    const COMMAND: &'static str = "settings.floors";
    const KEY: &'static str = "new_floors";
    const GROUP: SettingGroup = SettingGroup::Houses;
    const WORDS_TO_FIND: Text = Text::new(
        "floor ceiling joist section sheathing default",
        "Decke Deckenbalken Balkenlage Balkenraster Querschnitt Beplankung Vorgabe",
    );
    const EXAMPLE: [&'static str; 2] = ["usualfloor spacing=500", "deckeüblich balkenabstand=500"];

    fn part(_: &str) -> Text {
        Text::new("New floors", "Neue Decken")
    }
}

impl Page for UsualRoofs {
    const COMMAND: &'static str = "settings.roofs";
    const KEY: &'static str = "new_roofs";
    const GROUP: SettingGroup = SettingGroup::Houses;
    const WORDS_TO_FIND: Text = Text::new(
        "roof rafter purlin ridge eaves section default",
        "Dach Dachüberstand Sparrenraster Firstpfette Mittelpfette Kerve Querschnitt Vorgabe",
    );
    const EXAMPLE: [&'static str; 2] = ["usualroof spacing=700", "dachüblich sparrenabstand=700"];

    fn part(_: &str) -> Text {
        Text::new("New roofs", "Neue Dächer")
    }
}

impl Page for UsualElements {
    const COMMAND: &'static str = "settings.elements";
    const KEY: &'static str = "elements";
    const GROUP: SettingGroup = SettingGroup::Houses;
    const WORDS_TO_FIND: Text = Text::new(
        "largest element size divide transport crane limit",
        "größtes Element Elementgröße teilen Transport Kran Grenze",
    );
    const EXAMPLE: [&'static str; 2] = [
        "usualelement widest=2400",
        "elementüblich elementbreite=2400",
    ];

    fn part(_: &str) -> Text {
        Text::new("Largest element", "Größtes Element")
    }
}

impl Page for UsualMaterials {
    const COMMAND: &'static str = "settings.materials";
    const KEY: &'static str = "new_materials";
    const GROUP: SettingGroup = SettingGroup::Drawing;
    const WORDS_TO_FIND: Text = Text::new(
        "timber panel material weight",
        "Holz Platte Material Gewicht",
    );
    const EXAMPLE: [&'static str; 2] = ["usualmaterial timber=C24", "materialüblich holz=C24"];

    fn part(_: &str) -> Text {
        Text::new("Material", "Material")
    }
}

impl Page for UsualTenons {
    const COMMAND: &'static str = "settings.tenons";
    const KEY: &'static str = "new_tenons";
    const GROUP: SettingGroup = SettingGroup::Drawing;
    const WORDS_TO_FIND: Text = Text::new(
        "tenon mortise peg joinery",
        "Zapfen Zapfenloch Holznagel Verbindung",
    );
    const EXAMPLE: [&'static str; 2] = ["usualtenon length=40", "zapfenüblich zapfenlänge=40"];

    fn part(_: &str) -> Text {
        Text::new("Tenons and wooden pegs", "Zapfen und Holznägel")
    }
}

impl Page for UsualBraces {
    const COMMAND: &'static str = "settings.braces";
    const KEY: &'static str = "new_braces";
    const GROUP: SettingGroup = SettingGroup::Drawing;
    const WORDS_TO_FIND: Text = Text::new(
        "brace leg section post purlin",
        "Kopfband Kopfbänder Querschnitt Schenkel Pfosten Pfette",
    );
    const EXAMPLE: [&'static str; 2] = ["usualbrace leg=500", "kopfbandüblich schenkel=500"];

    fn part(_: &str) -> Text {
        Text::new("Braces", "Kopfbänder")
    }
}

impl Page for UsualStairs {
    const COMMAND: &'static str = "settings.stairs";
    const KEY: &'static str = "new_stairs";
    const GROUP: SettingGroup = SettingGroup::Stairs;
    const WORDS_TO_FIND: Text = Text::new(
        "stair tread step string stringer housing nosing railing handrail default",
        "Treppe Stufe Trittstufe Wange Treppenwange Einstemmtiefe Geländer Handlauf Vorgabe",
    );
    const EXAMPLE: [&'static str; 2] = [
        "usualstair tread_thickness=50",
        "treppeüblich trittstufendicke=50",
    ];

    fn part(_: &str) -> Text {
        Text::new("New stairs", "Neue Treppen")
    }
}

impl Page for UsualRailings {
    const COMMAND: &'static str = "settings.railings";
    const KEY: &'static str = "new_railings";
    const GROUP: SettingGroup = SettingGroup::Stairs;
    const WORDS_TO_FIND: Text = Text::new(
        "railing guardrail balustrade baluster post handrail gap default",
        "Umwehrung Geländer Brüstung Geländerstab Pfosten Handlauf Abstand Vorgabe",
    );
    const EXAMPLE: [&'static str; 2] = [
        "usualrailing rail_height=1000",
        "umwehrungüblich umwehrungshöhe=1000",
    ];

    fn part(_: &str) -> Text {
        Text::new("New railings along an edge", "Neue Umwehrungen")
    }
}

impl Page for UsualFasteners {
    const COMMAND: &'static str = "settings.fasteners";
    const KEY: &'static str = "new_fasteners";
    const GROUP: SettingGroup = SettingGroup::Drawing;
    const WORDS_TO_FIND: Text = Text::new(
        "bolt screw dowel threaded rod fastener size",
        "Bolzen Schraube Stabdübel Gewindestange Verbindungsmittel Bohrung",
    );
    const EXAMPLE: [&'static str; 2] = ["usualbolt bolt=12", "bolzenüblich bolzen=12"];

    fn part(_: &str) -> Text {
        Text::new("Bolts, dowels, screws", "Bolzen, Stabdübel, Schrauben")
    }
}

impl Page for UsualPanels {
    const COMMAND: &'static str = "settings.panels";
    const KEY: &'static str = "new_panels";
    const GROUP: SettingGroup = SettingGroup::Drawing;
    const WORDS_TO_FIND: Text = Text::new(
        "panel board thickness sheet OSB",
        "Platte Plattendicke Brett Dicke OSB",
    );
    const EXAMPLE: [&'static str; 2] = ["usualpanel thickness=22", "platteüblich plattendicke=22"];

    fn part(_: &str) -> Text {
        Text::new("Panels", "Platten")
    }
}

const NONE: Text = Text::new("", "");

/// The parameters of the command for one set: its numbers, then its words.
const fn params_of<T, const N: usize>(rules: &[Rule<T>], words: &[Word<T>]) -> [ParamSpec; N] {
    let blank = ParamSpec {
        name: "",
        label: NONE,
        kind: frato_command::ParamKind::Text,
        fallback: frato_command::Fallback::Optional,
    };
    let mut all = [blank; N];
    let mut places: &mut [ParamSpec] = &mut all;
    let (mut rules, mut words) = (rules, words);
    while let [place, further @ ..] = places {
        if let [rule, others @ ..] = rules {
            *place = rule.param();
            rules = others;
        } else if let [word, others @ ..] = words {
            *place = word.param();
            words = others;
        }
        places = further;
    }
    all
}

const fn count<T: Usual>() -> usize {
    T::RULES.len() + T::WORDS.len()
}

static OF_CANOPY: [ParamSpec; count::<CanopyRules>()] =
    params_of(CanopyRules::RULES, CanopyRules::WORDS);
static OF_TIMBERWALL: [ParamSpec; count::<TimberwallRules>()] =
    params_of(TimberwallRules::RULES, TimberwallRules::WORDS);
static OF_WALLS: [ParamSpec; count::<UsualWalls>()] =
    params_of(UsualWalls::RULES, UsualWalls::WORDS);
static OF_FLOORS: [ParamSpec; count::<UsualFloors>()] =
    params_of(UsualFloors::RULES, UsualFloors::WORDS);
static OF_ROOFS: [ParamSpec; count::<UsualRoofs>()] =
    params_of(UsualRoofs::RULES, UsualRoofs::WORDS);
static OF_ELEMENTS: [ParamSpec; count::<UsualElements>()] =
    params_of(UsualElements::RULES, UsualElements::WORDS);
static OF_MATERIALS: [ParamSpec; count::<UsualMaterials>()] =
    params_of(UsualMaterials::RULES, UsualMaterials::WORDS);
static OF_TENONS: [ParamSpec; count::<UsualTenons>()] =
    params_of(UsualTenons::RULES, UsualTenons::WORDS);
static OF_BRACES: [ParamSpec; count::<UsualBraces>()] =
    params_of(UsualBraces::RULES, UsualBraces::WORDS);
static OF_PANELS: [ParamSpec; count::<UsualPanels>()] =
    params_of(UsualPanels::RULES, UsualPanels::WORDS);
static OF_FASTENERS: [ParamSpec; count::<UsualFasteners>()] =
    params_of(UsualFasteners::RULES, UsualFasteners::WORDS);
static OF_STAIRS: [ParamSpec; count::<UsualStairs>()] =
    params_of(UsualStairs::RULES, UsualStairs::WORDS);
static OF_RAILINGS: [ParamSpec; count::<UsualRailings>()] =
    params_of(UsualRailings::RULES, UsualRailings::WORDS);

const fn command<T: Page>(
    params: &'static [ParamSpec],
    [word, label, help]: [Text; 3],
) -> CommandSpec {
    CommandSpec {
        id: T::COMMAND,
        word,
        label,
        help,
        group: CommandGroup::File,
        shortcut: None,
        params,
    }
}

pub static COMMANDS: [CommandSpec; 13] = [
    command::<CanopyRules>(
        &OF_CANOPY,
        [
            Text::new("usualcarport", "carportüblich"),
            Text::new("Usual carport", "Übliches Carport"),
            Text::new(
                "The sections and distances that every new carport and terrace roof begins with, in every drawing. \
                 Those that are there stay as they are. Usual sizes, no proof of strength.",
                "Die Querschnitte und Abstände, mit denen jedes neue Carport und Terrassendach beginnt, in jeder \
                 Zeichnung. Was schon da ist, bleibt. Übliche Maße, kein statischer Nachweis.",
            ),
        ],
    ),
    command::<TimberwallRules>(
        &OF_TIMBERWALL,
        [
            Text::new("usualtimberframe", "fachwerküblich"),
            Text::new("Usual timber-framed wall", "Übliche Fachwerkwand"),
            Text::new(
                "The sections and distances that every new timber-framed wall begins with, in every drawing. Those that \
                 are there stay as they are. Usual sizes, no proof of strength.",
                "Die Querschnitte und Abstände, mit denen jede neue Fachwerkwand beginnt, in jeder Zeichnung. Was schon \
                 da ist, bleibt. Übliche Maße, kein statischer Nachweis.",
            ),
        ],
    ),
    command::<UsualWalls>(
        &OF_WALLS,
        [
            Text::new("usualwall", "wandüblich"),
            Text::new("Usual wall", "Übliche Wand"),
            Text::new(
                "The group of details, or the layers and studs, that every new wall begins with, in every drawing. \
                 Walls that are there stay as they are.",
                "Die Detailgruppe oder der Aufbau und die Ständer, mit denen jede neue Wand beginnt, in jeder \
                 Zeichnung. Vorhandene Wände bleiben, wie sie sind.",
            ),
        ],
    ),
    command::<UsualFloors>(
        &OF_FLOORS,
        [
            Text::new("usualfloor", "deckeüblich"),
            Text::new("Usual floor", "Übliche Decke"),
            Text::new(
                "Joists, spacing and boards that every new floor begins with, in every drawing. Floors that are there \
                 stay as they are. Usual sizes, no proof of strength.",
                "Balken, Abstand und Platte, mit denen jede neue Decke beginnt, in jeder Zeichnung. Vorhandene Decken \
                 bleiben, wie sie sind. Übliche Maße, kein statischer Nachweis.",
            ),
        ],
    ),
    command::<UsualRoofs>(
        &OF_ROOFS,
        [
            Text::new("usualroof", "dachüblich"),
            Text::new("Usual roof", "Übliches Dach"),
            Text::new(
                "Rafters, purlins and overhangs that every new roof begins with, in every drawing. Roofs that are there \
                 stay as they are. Usual sizes, no proof of strength.",
                "Sparren, Pfetten und Überstände, mit denen jedes neue Dach beginnt, in jeder Zeichnung. Vorhandene \
                 Dächer bleiben, wie sie sind. Übliche Maße, kein statischer Nachweis.",
            ),
        ],
    ),
    command::<UsualElements>(
        &OF_ELEMENTS,
        [
            Text::new("usualelement", "elementüblich"),
            Text::new("Largest element", "Größtes Element"),
            Text::new(
                "How long, wide and heavy an element may be when walls, floors and roofs are divided for the first \
                 time. What is divided already stays as it is.",
                "Wie lang, breit und schwer ein Element sein darf, wenn Wände, Decken und Dächer zum ersten Mal \
                 geteilt werden. Was schon geteilt ist, bleibt.",
            ),
        ],
    ),
    command::<UsualMaterials>(
        &OF_MATERIALS,
        [
            Text::new("usualmaterial", "materialüblich"),
            Text::new("Usual material", "Übliches Material"),
            Text::new(
                "Material for new single timbers and panels. Parts that are there stay as they are.",
                "Material für neue einzelne Hölzer und Platten. Vorhandene Teile bleiben, wie sie sind.",
            ),
        ],
    ),
    command::<UsualTenons>(
        &OF_TENONS,
        [
            Text::new("usualtenon", "zapfenüblich"),
            Text::new("Usual tenons and pegs", "Übliche Zapfen und Holznägel"),
            Text::new(
                "Sizes for new tenons and wooden pegs. Carports and timber-framed walls keep their own settings.",
                "Maße für neue Zapfen und Holznägel. Carports und Fachwerkwände behalten ihre eigenen Einstellungen.",
            ),
        ],
    ),
    command::<UsualBraces>(
        &OF_BRACES,
        [
            Text::new("usualbrace", "kopfbandüblich"),
            Text::new("Usual braces", "Übliche Kopfbänder"),
            Text::new(
                "Section and leg of new single braces. Carports and timber-framed walls keep their own settings.",
                "Querschnitt und Schenkellänge neuer einzelner Kopfbänder. Carports und Fachwerkwände behalten ihre eigenen Einstellungen.",
            ),
        ],
    ),
    command::<UsualPanels>(
        &OF_PANELS,
        [
            Text::new("usualpanel", "platteüblich"),
            Text::new("Usual panel thickness", "Übliche Plattendicke"),
            Text::new(
                "Thickness of new single panels. Panels that are there stay as they are.",
                "Dicke neuer einzelner Platten. Vorhandene Platten bleiben, wie sie sind.",
            ),
        ],
    ),
    command::<UsualFasteners>(
        &OF_FASTENERS,
        [
            Text::new("usualbolt", "bolzenüblich"),
            Text::new(
                "Usual bolts, dowels, screws",
                "Übliche Bolzen, Stabdübel, Schrauben",
            ),
            Text::new(
                "Diameters of new bolts, dowels and screws that you set yourself. Details, screw plans and carports keep \
                 their own.",
                "Durchmesser neuer Bolzen, Stabdübel und Schrauben, die du selbst setzt. Details, Schraubpläne und \
                 Carports behalten ihre eigenen.",
            ),
        ],
    ),
    command::<UsualStairs>(
        &OF_STAIRS,
        [
            Text::new("usualstair", "treppeüblich"),
            Text::new("Usual stair", "Übliche Treppe"),
            Text::new(
                "Width, treads, strings and handrail that every new stair begins with, in every drawing. Stairs that are \
                 there stay as they are. Usual sizes, no proof of strength.",
                "Laufbreite, Stufen, Wangen und Handlauf, mit denen jede neue Treppe beginnt, in jeder Zeichnung. \
                 Vorhandene Treppen bleiben, wie sie sind. Übliche Maße, kein statischer Nachweis.",
            ),
        ],
    ),
    command::<UsualRailings>(
        &OF_RAILINGS,
        [
            Text::new("usualrailing", "umwehrungüblich"),
            Text::new("Usual railing", "Übliche Umwehrung"),
            Text::new(
                "Height, posts and balusters that every new railing along an edge begins with, in every drawing. The \
                 balusters are those of new stairs as well. Railings that are there stay as they are. Usual sizes, no \
                 proof of strength.",
                "Höhe, Pfosten und Stäbe, mit denen jede neue Umwehrung beginnt, in jeder Zeichnung. Die Stäbe gelten \
                 auch für neue Treppen. Vorhandene Umwehrungen bleiben, wie sie sind. Übliche Maße, kein statischer \
                 Nachweis.",
            ),
        ],
    ),
];

/// One set with what is done to every one.
struct Kind {
    command: &'static str,
    key: &'static str,
    with: fn(&mut UsualValues, &Value) -> Result<(), Message>,
    read: fn(&mut UsualValues, &Value, &mut Vec<Message>),
    write: fn(&UsualValues) -> Map<String, Value>,
    give: fn(&UsualValues, &mut Session) -> Result<(), Message>,
    rows: fn(&UsualValues, &[Message]) -> Vec<SettingRow>,
}

const fn kind<T: Page>() -> Kind {
    Kind {
        command: T::COMMAND,
        key: T::KEY,
        with: with::<T>,
        read: read_one::<T>,
        write: write_one::<T>,
        give: |all, session| session.set_usual(T::of(all).clone()),
        rows: rows_of::<T>,
    }
}

const KINDS: [Kind; 13] = [
    kind::<CanopyRules>(),
    kind::<TimberwallRules>(),
    kind::<UsualWalls>(),
    kind::<UsualFloors>(),
    kind::<UsualRoofs>(),
    kind::<UsualElements>(),
    kind::<UsualMaterials>(),
    kind::<UsualTenons>(),
    kind::<UsualBraces>(),
    kind::<UsualPanels>(),
    kind::<UsualFasteners>(),
    kind::<UsualStairs>(),
    kind::<UsualRailings>(),
];

/// The values with those that a command of [`COMMANDS`] was given. None if it is another command.
pub fn changed(
    all: &UsualValues,
    command: &str,
    params: &Value,
) -> Option<Result<UsualValues, Message>> {
    let kind = KINDS.iter().find(|kind| kind.command == command)?;
    let mut all = all.clone();
    Some((kind.with)(&mut all, params).map(|()| all))
}

fn with<T: Page>(all: &mut UsualValues, params: &Value) -> Result<(), Message> {
    let given = params.as_object().into_iter().flatten();
    let given = given.filter(|(_, value)| !value.is_null());
    let given: Vec<(&String, Value)> = given
        .map(|(name, value)| {
            // The dialog writes numbers as they are read.
            let is_number = T::RULES.iter().any(|rule| rule.name == name);
            let text = value.as_str().filter(|_| is_number);
            let number = text.and_then(|text| text.trim().replace(',', ".").parse::<f64>().ok());
            (name, number.map_or_else(|| value.clone(), Value::from))
        })
        .collect();
    if given.is_empty() {
        let [en, de] = T::EXAMPLE;
        return Err(Message::new(
            format!("Give at least one value, for example {en}. The settings show them all."),
            format!(
                "Gib mindestens einen Wert an, zum Beispiel {de}. In den Einstellungen stehen alle."
            ),
        ));
    }
    let own = T::of(all).clone();
    // Two that go together only as they are said, such as a high rafter and a deep birdsmouth, in either order.
    let forth = given
        .iter()
        .try_fold(own.clone(), |own, (name, value)| own.changed(name, value));
    let back = || {
        let mut given = given.iter().rev();
        given.try_fold(own, |own, (name, value)| own.changed(name, value))
    };
    *T::of_mut(all) = forth.or_else(|why| back().map_err(|_| why))?;
    Ok(())
}

/// The values of a file, one by one: one that makes no sense is the program's own.
pub fn read(map: &Map<String, Value>) -> (UsualValues, Vec<Message>) {
    let mut all = UsualValues::default();
    let mut notes = Vec::new();
    for kind in &KINDS {
        if let Some(value) = map.get(kind.key) {
            (kind.read)(&mut all, value, &mut notes);
        }
    }
    (all, notes)
}

fn read_one<T: Page>(all: &mut UsualValues, value: &Value, notes: &mut Vec<Message>) {
    let Some(entries) = value.as_object() else {
        let is_alone = matches!(T::GROUP, SettingGroup::Canopy | SettingGroup::Timberwall);
        let title = if is_alone {
            T::GROUP.title()
        } else {
            T::part("")
        };
        notes.push(Message::new(
            format!(
                "The settings under “{}” could not be read. The usual values apply.",
                title.en
            ),
            format!(
                "Die Einstellungen unter „{}“ waren nicht lesbar. Es gelten die üblichen Werte.",
                title.de
            ),
        ));
        return;
    };
    // Twice: a deep birdsmouth is only good for the high rafter that may stand behind it.
    let own = entries
        .iter()
        .chain(entries)
        .fold(T::default(), |own, (name, value)| {
            own.changed(name, value).unwrap_or(own)
        });
    // Unknown keys may belong to a newer version; do not report those as invalid values.
    for (name, value) in entries {
        if own.get(name).is_some()
            && let Err(why) = own.changed(name, value)
        {
            notes.push(Message::new(
                format!("A value in the settings file was ignored: {}", why.en),
                format!(
                    "Ein Wert in der Einstellungsdatei wurde nicht übernommen: {}",
                    why.de
                ),
            ));
        }
    }
    *T::of_mut(all) = own;
}

/// The keys of the file.
pub fn write(all: &UsualValues) -> impl Iterator<Item = (String, Value)> {
    let maps = KINDS.iter().map(|kind| (kind.key, (kind.write)(all)));
    maps.map(|(key, map)| (key.to_owned(), map.into()))
}

/// What differs from the program's own, by name.
fn write_one<T: Page>(all: &UsualValues) -> Map<String, Value> {
    let usual = T::default();
    let values = T::of(all).values().into_iter();
    let own = values.filter(|(name, value)| usual.get(name).as_ref() != Some(value));
    own.map(|(name, value)| (name.to_owned(), value)).collect()
}

/// Gives them to a session. They were looked at when they were read.
pub fn give(all: &UsualValues, session: &mut Session) {
    for kind in &KINDS {
        let _ = (kind.give)(all, session);
    }
}

/// The rows of the settings. `groups` are the groups of construction details that there are.
pub fn rows(all: &UsualValues, groups: &[Message]) -> Vec<SettingRow> {
    KINDS
        .iter()
        .flat_map(|kind| (kind.rows)(all, groups))
        .collect()
}

fn rows_of<T: Page>(all: &UsualValues, groups: &[Message]) -> Vec<SettingRow> {
    let (own, usual) = (T::of(all), T::default());
    let field = |unit, param| SettingControl::Field {
        hint: Message::new("", ""),
        unit,
        like: Some((T::COMMAND, param)),
    };
    let row = |id, name: &'static str, label, help, control| {
        let [now, usual] = [own, &usual].map(|own| match own.get(name).unwrap_or_default() {
            // 140 and not 140.0.
            Value::Number(number) => number.as_f64().unwrap_or_default().to_string().into(),
            other => other,
        });
        SettingRow::new(id, T::GROUP, label, help, control)
            .part(T::part(name))
            .words(T::WORDS_TO_FIND)
            .now(now, usual)
            .by(T::COMMAND, name)
    };
    let words = T::WORDS.iter().map(|word| {
        let control = if word.name == "details" {
            SettingControl::Choice(choices(groups))
        } else {
            field("", word.name)
        };
        row(word.id, word.name, word.label, word.help, control)
    });
    let numbers = T::RULES.iter().map(|rule| {
        let control = field(rule.unit, rule.name);
        row(rule.id, rule.name, rule.label, rule.help, control)
    });
    words.chain(numbers).collect()
}

fn choices(groups: &[Message]) -> Vec<SettingChoice> {
    let none = SettingChoice {
        value: "".into(),
        label: Message::new("none", "keine"),
    };
    let groups = groups.iter().map(|name| SettingChoice {
        value: name.de.clone().into(),
        label: name.clone(),
    });
    std::iter::once(none).chain(groups).collect()
}

#[cfg(test)]
mod tests {
    use frato_command::Language;
    use frato_ui::input::{Context, line};
    use serde_json::json;

    use super::*;

    /// The command without a value recommends a line, and whoever types it is not to be refused again.
    #[test]
    fn every_recommended_line_runs_as_typed() {
        let own = UsualValues::default();
        let context = |language| Context {
            language,
            reference: None,
            pointer: None,
            square: None,
            selection: &[],
            elements: &[],
            units: &[],
            joints: &[],
        };
        // The fourth value was that for the layers in version 0.8.0 as well.
        let read = line(
            &COMMANDS,
            "usualfloor _ _ _ none",
            &context(Language::English),
        )
        .ok();
        let read = read.and_then(|line| {
            Some((
                line.slots.get(line.given.first()?.index)?.param.name,
                line.given.len(),
            ))
        });
        assert_eq!(read, Some(("above", 1)));
        for spec in &COMMANDS {
            let Some(Err(why)) = changed(&own, spec.id, &json!({})) else {
                unreachable!("{} needs a value", spec.id);
            };
            for (language, before) in [
                (Language::English, "for example "),
                (Language::German, "zum Beispiel "),
            ] {
                let text = why.get(language).split(before).nth(1).unwrap_or_default();
                let text = text.split(". ").next().unwrap_or_default();
                let read = line(&COMMANDS, text, &context(language)).ok();
                let params = read.map(|line| {
                    let given = line.given.iter().filter_map(|given| {
                        let slot = line.slots.get(given.index)?;
                        Some((slot.param.name.to_owned(), given.value.clone()))
                    });
                    Value::Object(given.collect())
                });
                let runs = params.and_then(|params| changed(&own, spec.id, &params));
                assert!(matches!(runs, Some(Ok(_))), "{text}");
            }
        }
    }

    /// A file may hold anything under each of the keys.
    #[test]
    fn a_file_keeps_what_makes_sense_and_only_what_differs() {
        let file = json!({
            // 150 is more than half of 200, but not of the 320 that stands behind it.
            "new_roofs": {"birdsmouth": 150.0, "rafter_height": 320.0, "verge": -5.0, "later": 1.0},
            // The usual spacing of 625 is written by nobody.
            "new_floors": {"joist_width": 100.0, "joist_height": "high", "spacing": 625.0,
                "above": "gold", "material": "GL24h"},
            "new_walls": {"details": " keine ", "layers": "platte 15 OSB/3; ständer 200", "spacing": 1e9},
            // Zero is for any length, 500 is shorter than any element.
            "elements": {"wall_longest": 0.0, "longest": 500.0, "heaviest": 1500.0},
            "new_materials": {"timber": "ohne", "panel": 4},
            "new_tenons": {"length": 40.0, "diameter": -8.0, "thickness": "thick", "play": 1e308},
            "new_braces": {"height": 80.0, "leg": 50.0},
            // Housings of 18 need strings of 23.
            "new_stairs": {"tread_thickness": 50.0, "string_thickness": 22.0, "housing": 18.0},
            "new_railings": {"baluster_gap": 150.0, "post": 5.0},
            "new_fasteners": {"bolt": "thick", "screw": 6.0},
            "new_panels": {"thickness": 0.0},
            "carport": 7,
        });
        let (read, notes) = read(file.as_object().unwrap());
        assert_eq!(notes.len(), 15);
        // They speak as the window does, not as the file, and none is filled by a number of 300 digits.
        let all =
            |text: fn(&Message) -> &str| notes.iter().map(text).collect::<Vec<_>>().join("\n");
        for (text, names) in [
            (
                all(|note| &note.de),
                [
                    "Zapfendicke: ",
                    "Spiel im Zapfenloch: Diese Zahl",
                    "„Carport“",
                ],
            ),
            (
                all(|note| &note.en),
                [
                    "Tenon thickness: ",
                    "Play in the mortise: this number",
                    "“Carport”",
                ],
            ),
        ] {
            assert!(names.iter().all(|name| text.contains(name)), "{text}");
            assert!(!text.contains("new_"), "{text}");
            assert!(
                text.lines().all(|line| line.chars().count() < 300),
                "{text}"
            );
        }
        let written: Map<String, Value> = write(&read).collect();
        let wanted = json!({
            "new_roofs": {"birdsmouth": 150.0, "rafter_height": 320.0},
            "new_floors": {"joist_width": 100.0, "material": "GL24h"},
            "new_walls": {"layers": "platte 15 OSB/3; ständer 200"},
            "elements": {"wall_longest": 0.0, "heaviest": 1500.0},
            "carport": {},
            "timber_framed_wall": {},
            "new_materials": {"timber": ""},
            "new_tenons": {"length": 40.0},
            "new_braces": {"height": 80.0},
            "new_stairs": {"tread_thickness": 50.0, "housing": 18.0},
            "new_railings": {"baluster_gap": 150.0},
            "new_fasteners": {"screw": 6.0},
            "new_panels": {},
        });
        assert_eq!(Value::Object(written), wanted);

        // No roof can be made without a birdsmouth.
        let none = json!({"new_roofs": {"birdsmouth": 0.0}});
        let (read, notes) = super::read(none.as_object().unwrap());
        assert_eq!(read, UsualValues::default());
        assert_eq!(notes.len(), 1);
    }
}
