//! What new walls, floors and roofs are made of when nobody says otherwise, and how large an element may be. The tables
//! are the one place that lists the values: the commands, the file and the settings go by them.

use frato_command::{CommandError, Language, Message};
use frato_floor::JoistRules;
use frato_geom::DVec2;
use frato_roof::{FramingRules, RidgeTimber, Section, Spacing};
use frato_wall::{ElementLimits, JointRules, Layer, LayerRole, Side, Wall, WallId, WallSet};
use serde_json::{Value, json};

use crate::detail_groups::{is_name, without_wall};
use crate::detail_use::is_none;
use crate::floor_rules;
use crate::session::Session;
use crate::usual::{Rule, Usual, UsualValues, Word, material, rule, word};
use crate::wall_layers;

/// As many signs a line of layers may have.
const LONGEST_TEXT: usize = 1000;
/// As many layers lie on a floor at most.
const MOST_LAYERS: usize = 16;

fn message(error: CommandError) -> Message {
    match error {
        CommandError::BadParameter { message, .. }
        | CommandError::NotAvailable(message)
        | CommandError::Refused(message) => message,
        CommandError::Unknown(name) => Message::new(name.clone(), name),
    }
}

fn is_too_long(text: &str) -> Result<(), Message> {
    if text.chars().count() <= LONGEST_TEXT {
        return Ok(());
    }
    Err(Message::new(
        format!("The layers take up to {LONGEST_TEXT} characters."),
        format!("Die Schichten dürfen bis zu {LONGEST_TEXT} Zeichen haben."),
    ))
}

/// A new wall, without a group of details that says otherwise.
#[derive(Debug, Clone, PartialEq)]
pub struct UsualWalls {
    /// The group of details; empty for none.
    pub details: String,
    /// The layers from the inside to the outside, as one types them; empty for those of the program.
    pub layers: String,
    pub stud_width: f64,
    pub spacing: f64,
}

impl Default for UsualWalls {
    fn default() -> Self {
        let framing = frato_wall::FramingRules::default();
        Self {
            details: String::new(),
            layers: String::new(),
            stud_width: framing.stud_width,
            spacing: framing.spacing,
        }
    }
}

static OF_WALLS: [Rule<UsualWalls>; 2] = [
    rule(
        "walls.stud_width",
        ["Width of studs", "Ständerbreite"],
        [
            "Seen from the front. A group of details has its own.",
            "Von vorn gesehen. Eine Detailgruppe bringt ihre eigene mit.",
        ],
        (20.0, 300.0),
        |own| &mut own.stud_width,
    ),
    rule(
        "walls.spacing",
        ["Spacing of studs", "Ständerraster"],
        [
            "From stud to stud. A group of details has its own.",
            "Von Ständer zu Ständer. Eine Detailgruppe bringt ihr eigenes mit.",
        ],
        (100.0, 3000.0),
        |own| &mut own.spacing,
    ),
];

static WORDS_OF_WALLS: [Word<UsualWalls>; 2] = [
    word(
        "walls.details",
        ["Group of details", "Detailgruppe"],
        [
            "New walls are built with it, unless the drawing has chosen another.",
            "Damit werden neue Wände gebaut, wenn in der Zeichnung keine andere gewählt ist.",
        ],
        |text| {
            let text = text.trim();
            if is_none(text) {
                return Ok(String::new());
            }
            if is_name(text) {
                return Ok(text.to_owned());
            }
            Err(Message::new(
                "This cannot be the name of a group of details.",
                "So kann keine Detailgruppe heißen.",
            ))
        },
        |own| &mut own.details,
    ),
    word(
        "walls.layers",
        ["Build-up of the wall", "Wandaufbau"],
        [
            "From the inside to the outside, such as `panel 15 OSB/3; framing 160`. Empty: the outer wall of FratoCAD.",
            "Von innen nach außen, etwa „platte 15 OSB/3; ständer 160“. Leer: die Außenwand von FratoCAD.",
        ],
        |text| {
            is_too_long(text)?;
            let text = text.trim();
            if !text.is_empty() {
                wall_layers::read(text).map_err(message)?;
            }
            Ok(text.to_owned())
        },
        |own| &mut own.layers,
    ),
];

impl UsualWalls {
    /// The layers of a new wall; none if the program's own count.
    pub(crate) fn layers(&self, language: Language) -> Option<Vec<Layer>> {
        if self.layers.is_empty() {
            return None;
        }
        let mut layers = wall_layers::read(&self.layers).ok()?;
        wall_layers::translate(&mut layers, language);
        Some(layers)
    }

    /// Gives a new wall without a group its studs.
    pub(crate) fn frame(&self, wall: &mut Wall) {
        wall.framing.stud_width = self.stud_width;
        // Battens stand on the studs, unless the program has them elsewhere.
        if (wall.battens.vertical_spacing - wall.framing.spacing).abs() < 0.001 {
            wall.battens.vertical_spacing = self.spacing;
        }
        wall.framing.spacing = self.spacing;
    }
}

impl Usual for UsualWalls {
    const RULES: &'static [Rule<Self>] = &OF_WALLS;
    const WORDS: &'static [Word<Self>] = &WORDS_OF_WALLS;

    fn of(all: &UsualValues) -> &Self {
        &all.walls
    }

    fn of_mut(all: &mut UsualValues) -> &mut Self {
        &mut all.walls
    }

    /// Such a wall can be built.
    fn fits(&self) -> Result<(), Message> {
        let layers = self.layers(Language::German);
        let layers = layers.unwrap_or_else(|| wall_layers::built_in("outer", Language::German));
        let (start, end) = (DVec2::ZERO, DVec2::X * 4_000.0);
        let mut wall = Wall::new(WallId(1), start, end, 2_500.0, Side::Right, layers);
        self.frame(&mut wall);
        let set = WallSet {
            walls: vec![wall],
            ..WallSet::default()
        };
        let built = frato_wall::build(&set);
        built.map(|_| ()).map_err(|error| without_wall(&error))
    }
}

/// A new floor.
#[derive(Debug, Clone, PartialEq)]
pub struct UsualFloors {
    pub trimmer_joint: String,
    pub joist_width: f64,
    pub joist_height: f64,
    pub spacing: f64,
    /// The layers on the joists, as one types them; empty for the board of the program.
    pub above: String,
    pub material: String,
}

impl Default for UsualFloors {
    fn default() -> Self {
        let rules = JoistRules::default();
        let (frato_floor::Spacing::Even { largest: spacing }
        | frato_floor::Spacing::Grid {
            distance: spacing, ..
        }) = rules.spacing;
        Self {
            joist_width: rules.joist.width,
            trimmer_joint: "hanger".to_owned(),
            joist_height: rules.joist.height,
            spacing,
            above: String::new(),
            material: "C24".to_owned(),
        }
    }
}

static OF_FLOORS: [Rule<UsualFloors>; 3] = [
    rule(
        "floors.joist_width",
        ["Width of joists", "Balkenbreite"],
        ["Of every new floor.", "Jeder neuen Decke."],
        (20.0, 400.0),
        |own| &mut own.joist_width,
    ),
    rule(
        "floors.joist_height",
        ["Height of joists", "Balkenhöhe"],
        ["Of every new floor.", "Jeder neuen Decke."],
        (60.0, 800.0),
        |own| &mut own.joist_height,
    ),
    rule(
        "floors.spacing",
        ["Spacing of joists", "Balkenabstand"],
        ["From joist to joist.", "Von Balken zu Balken."],
        (100.0, 3000.0),
        |own| &mut own.spacing,
    ),
];

fn trimmer_name(text: &str, floor: bool) -> Result<String, Message> {
    let name = match text.trim().to_lowercase().as_str() {
        "none" | "ohne" => "none",
        "butt" if floor => "none",
        "tenon" | "zapfen" => "tenon",
        "dovetail" | "schwalbenschwanz" if floor => "dovetail",
        "screws" | "schrauben" => "screws",
        "hanger" | "schuh" => "hanger",
        _ => {
            return Err(Message::new(
                "Unknown trimmer joint.",
                "Unbekannte Wechselverbindung.",
            ));
        }
    };
    Ok(name.to_owned())
}

static WORDS_OF_FLOORS: [Word<UsualFloors>; 3] = [
    word(
        "floors.above",
        ["Layers on the joists", "Schichten auf den Balken"],
        [
            "From below, such as `panel 25 OSB/3`, or `none`. Empty: 22 mm OSB/3.",
            "Von unten, etwa „platte 25 OSB/3“, oder „ohne“. Leer: 22 mm OSB/3.",
        ],
        |text| {
            is_too_long(text)?;
            let text = text.trim();
            if !text.is_empty() {
                let layers = floor_rules::layers("above", text).map_err(message)?;
                let is_sound = |layer: &Layer| {
                    layer.role != LayerRole::Framing && (0.1..=1000.0).contains(&layer.thickness)
                };
                if layers.len() > MOST_LAYERS || !layers.iter().all(is_sound) {
                    return Err(Message::new(
                        format!(
                            "Up to {MOST_LAYERS} layers lie on the joists, none of them of studs, each up to 1000 mm thick."
                        ),
                        format!(
                            "Auf den Balken liegen bis zu {MOST_LAYERS} Schichten, keine davon aus Ständern, jede bis 1000 mm dick."
                        ),
                    ));
                }
            }
            Ok(text.to_owned())
        },
        |own| &mut own.above,
    ),
    word(
        "floors.material",
        ["Material", "Material"],
        [
            "Of the joists and headers of every new floor.",
            "Der Balken und Wechsel jeder neuen Decke.",
        ],
        material,
        |own| &mut own.material,
    ),
    word(
        "floors.trimmer_joint",
        ["Trimmer joint", "Wechselanschluss"],
        [
            "Hanger, screws, tenon, dovetail or none.",
            "Schuh, Schrauben, Zapfen, Schwalbenschwanz oder ohne.",
        ],
        |text| trimmer_name(text, true),
        |own| &mut own.trimmer_joint,
    ),
];

impl UsualFloors {
    pub(crate) fn above(&self) -> Vec<Layer> {
        let own = Some(&self.above).filter(|text| !text.is_empty());
        own.and_then(|text| floor_rules::layers("above", text).ok())
            .unwrap_or_else(|| vec![Layer::panel("", 22.0, "OSB/3")])
    }

    pub(crate) fn frame(&self, rules: &mut JoistRules) {
        rules.joist.width = self.joist_width;
        rules.joist.height = self.joist_height;
        let (frato_floor::Spacing::Even { largest: spacing }
        | frato_floor::Spacing::Grid {
            distance: spacing, ..
        }) = &mut rules.spacing;
        *spacing = self.spacing;
    }
}

/// Timbers of this width have room between them.
fn has_room(spacing: f64, width: f64) -> Result<(), Message> {
    if spacing >= width + 10.0 {
        return Ok(());
    }
    Err(Message::new(
        "The spacing is too small for timbers of this width.",
        "Der Abstand ist zu klein für Hölzer dieser Breite.",
    ))
}

impl Usual for UsualFloors {
    const RULES: &'static [Rule<Self>] = &OF_FLOORS;
    const WORDS: &'static [Word<Self>] = &WORDS_OF_FLOORS;

    fn of(all: &UsualValues) -> &Self {
        &all.floors
    }

    fn of_mut(all: &mut UsualValues) -> &mut Self {
        &mut all.floors
    }

    fn fits(&self) -> Result<(), Message> {
        has_room(self.spacing, self.joist_width)
    }
}

/// A new roof.
#[derive(Debug, Clone, PartialEq)]
pub struct UsualRoofs {
    pub trimmer_joint: String,
    pub rafter_width: f64,
    pub rafter_height: f64,
    pub spacing: f64,
    pub birdsmouth: f64,
    pub plate_width: f64,
    pub plate_height: f64,
    pub purlin_width: f64,
    pub purlin_height: f64,
    pub overhang: f64,
    pub verge: f64,
}

/// What `roof.create` has for the overhangs without a setting.
pub(crate) const OVERHANG: f64 = 500.0;
pub(crate) const VERGE: f64 = 400.0;

impl Default for UsualRoofs {
    fn default() -> Self {
        let rules = FramingRules::default();
        let (Spacing::Even { largest: spacing }
        | Spacing::Fixed {
            distance: spacing, ..
        }) = rules.spacing;
        let plate = rules.plate.unwrap_or(Section {
            width: 120.0,
            height: 120.0,
        });
        Self {
            rafter_width: rules.rafter.width,
            trimmer_joint: "screws".to_owned(),
            rafter_height: rules.rafter.height,
            spacing,
            birdsmouth: rules.birdsmouth,
            plate_width: plate.width,
            plate_height: plate.height,
            purlin_width: rules.purlin.width,
            purlin_height: rules.purlin.height,
            overhang: OVERHANG,
            verge: VERGE,
        }
    }
}

static OF_ROOFS: [Rule<UsualRoofs>; 10] = [
    rule(
        "roofs.rafter_width",
        ["Width of rafters", "Sparrenbreite"],
        ["Of every new roof.", "Jedes neuen Daches."],
        (20.0, 400.0),
        |own| &mut own.rafter_width,
    ),
    rule(
        "roofs.rafter_height",
        ["Height of rafters", "Sparrenhöhe"],
        ["Of every new roof.", "Jedes neuen Daches."],
        (60.0, 800.0),
        |own| &mut own.rafter_height,
    ),
    rule(
        "roofs.spacing",
        ["Spacing of rafters", "Sparrenabstand"],
        [
            "From rafter to rafter at most.",
            "Von Sparren zu Sparren, höchstens.",
        ],
        (100.0, 3000.0),
        |own| &mut own.spacing,
    ),
    rule(
        "roofs.birdsmouth",
        ["Depth of the birdsmouth", "Kerventiefe"],
        [
            "Square to the underside of the rafter.",
            "Rechtwinklig zur Unterkante des Sparrens.",
        ],
        // No roof can be made without one.
        (1.0, 300.0),
        |own| &mut own.birdsmouth,
    ),
    rule(
        "roofs.plate_width",
        ["Width of the wall plate", "Breite der Fußpfette"],
        ["Of every new roof.", "Jedes neuen Daches."],
        (40.0, 500.0),
        |own| &mut own.plate_width,
    ),
    rule(
        "roofs.plate_height",
        ["Height of the wall plate", "Höhe der Fußpfette"],
        ["Of every new roof.", "Jedes neuen Daches."],
        (40.0, 500.0),
        |own| &mut own.plate_height,
    ),
    rule(
        "roofs.purlin_width",
        ["Width of purlins", "Pfettenbreite"],
        [
            "Of ridge and middle purlins.",
            "Der First- und Mittelpfetten.",
        ],
        (40.0, 500.0),
        |own| &mut own.purlin_width,
    ),
    rule(
        "roofs.purlin_height",
        ["Height of purlins", "Pfettenhöhe"],
        [
            "Of ridge and middle purlins.",
            "Der First- und Mittelpfetten.",
        ],
        (40.0, 1000.0),
        |own| &mut own.purlin_height,
    ),
    rule(
        "roofs.overhang",
        ["Overhang at the eaves", "Überstand an der Traufe"],
        ["Measured level.", "Waagerecht gemessen."],
        (0.0, 3000.0),
        |own| &mut own.overhang,
    ),
    rule(
        "roofs.verge",
        ["Overhang at the verge", "Überstand am Ortgang"],
        ["Beyond the gable wall.", "Über die Giebelwand hinaus."],
        (0.0, 3000.0),
        |own| &mut own.verge,
    ),
];

static WORDS_OF_ROOFS: [Word<UsualRoofs>; 1] = [word(
    "roofs.trimmer_joint",
    ["Trimmer joint", "Wechselverbindung"],
    [
        "Screws, tenon, hanger or none.",
        "Schrauben, Zapfen, Schuh oder ohne.",
    ],
    |text| trimmer_name(text, false),
    |own| &mut own.trimmer_joint,
)];

impl UsualRoofs {
    pub(crate) fn frame(&self) -> FramingRules {
        let section = |width, height| Section { width, height };
        let purlin = section(self.purlin_width, self.purlin_height);
        FramingRules {
            rafter: section(self.rafter_width, self.rafter_height),
            trimmer_joint: crate::roof_rules::trimmer(&self.trimmer_joint),
            spacing: Spacing::Even {
                largest: self.spacing,
            },
            birdsmouth: self.birdsmouth,
            plate: Some(section(self.plate_width, self.plate_height)),
            purlin,
            ridge: RidgeTimber::Purlin(purlin),
            ..FramingRules::default()
        }
    }
}

impl Usual for UsualRoofs {
    const RULES: &'static [Rule<Self>] = &OF_ROOFS;
    const WORDS: &'static [Word<Self>] = &WORDS_OF_ROOFS;

    fn of(all: &UsualValues) -> &Self {
        &all.roofs
    }

    fn of_mut(all: &mut UsualValues) -> &mut Self {
        &mut all.roofs
    }

    fn fits(&self) -> Result<(), Message> {
        if self.birdsmouth > self.rafter_height / 2.0 {
            return Err(Message::new(
                "The birdsmouths would take more than half of the rafters.",
                "Die Kerven würden mehr als die halbe Sparrenhöhe wegnehmen.",
            ));
        }
        has_room(self.spacing, self.rafter_width)
    }
}

/// How large an element may be where nothing else is said when something is divided for the first time.
#[derive(Debug, Clone, PartialEq)]
pub struct UsualElements {
    pub wall_longest: f64,
    pub wall_heaviest: f64,
    /// Of floors and roofs.
    pub widest: f64,
    pub longest: f64,
    pub heaviest: f64,
}

impl Default for UsualElements {
    fn default() -> Self {
        let (wall, area) = (JointRules::default(), ElementLimits::default());
        Self {
            wall_longest: wall.longest,
            wall_heaviest: wall.heaviest,
            widest: area.widest,
            longest: area.longest,
            heaviest: area.heaviest,
        }
    }
}

const LENGTHS: (f64, f64) = (1000.0, 100_000.0);
const WEIGHTS: (f64, f64) = (50.0, 1.0e6);

static OF_ELEMENTS: [Rule<UsualElements>; 5] = [
    rule(
        "elements.wall_longest",
        [
            "Largest length of a wall element",
            "Größte Länge eines Wandelements",
        ],
        [
            "Longer walls are divided there. 0 is for any length. A group of details with a limit of its own goes before.",
            "Längere Wände werden so geteilt. 0 heißt beliebig lang. Eine Detailgruppe mit eigener Grenze geht vor.",
        ],
        LENGTHS,
        |own: &mut UsualElements| &mut own.wall_longest,
    )
    .or_any(),
    rule(
        "elements.wall_heaviest",
        [
            "Largest weight of a wall element",
            "Größtes Gewicht eines Wandelements",
        ],
        [
            "What the crane lifts. 0 is for any weight. A group of details with a limit of its own goes before.",
            "Was der Kran hebt. 0 heißt beliebig schwer. Eine Detailgruppe mit eigener Grenze geht vor.",
        ],
        WEIGHTS,
        |own: &mut UsualElements| &mut own.wall_heaviest,
    )
    .or_any()
    .in_kg(),
    rule(
        "elements.widest",
        [
            "Largest width of a floor or roof element",
            "Größte Breite eines Decken- oder Dachelements",
        ],
        [
            "Across the joists or rafters. 0 is for any width.",
            "Quer zu Balken oder Sparren. 0 heißt beliebig breit.",
        ],
        LENGTHS,
        |own: &mut UsualElements| &mut own.widest,
    )
    .or_any(),
    rule(
        "elements.longest",
        [
            "Largest length of a floor or roof element",
            "Größte Länge eines Decken- oder Dachelements",
        ],
        [
            "Along the joists or rafters. 0 is for any length.",
            "Entlang der Balken oder Sparren. 0 heißt beliebig lang.",
        ],
        LENGTHS,
        |own: &mut UsualElements| &mut own.longest,
    )
    .or_any(),
    rule(
        "elements.heaviest",
        [
            "Largest weight of a floor or roof element",
            "Größtes Gewicht eines Decken- oder Dachelements",
        ],
        [
            "What the crane lifts. 0 is for any weight.",
            "Was der Kran hebt. 0 heißt beliebig schwer.",
        ],
        WEIGHTS,
        |own: &mut UsualElements| &mut own.heaviest,
    )
    .or_any()
    .in_kg(),
];

static WORDS_OF_ELEMENTS: [Word<UsualElements>; 0] = [];

impl UsualElements {
    pub(crate) fn of_walls(&self) -> JointRules {
        JointRules {
            longest: self.wall_longest,
            heaviest: self.wall_heaviest,
            ..JointRules::default()
        }
    }

    pub(crate) fn of_areas(&self) -> ElementLimits {
        ElementLimits {
            widest: self.widest,
            longest: self.longest,
            heaviest: self.heaviest,
            ..ElementLimits::default()
        }
    }
}

impl Usual for UsualElements {
    const RULES: &'static [Rule<Self>] = &OF_ELEMENTS;
    const WORDS: &'static [Word<Self>] = &WORDS_OF_ELEMENTS;

    fn of(all: &UsualValues) -> &Self {
        &all.elements
    }

    fn of_mut(all: &mut UsualValues) -> &mut Self {
        &mut all.elements
    }

    fn fits(&self) -> Result<(), Message> {
        Ok(())
    }
}

impl Session {
    /// What a command for something new takes when nobody says it, by command and parameter, so that it can be shown
    /// before. What a drawing has chosen for itself goes before it. A value that hangs on the `kind` in the command is an
    /// object with one for each kind.
    pub fn usual_answers(&self, language: Language) -> Vec<(&'static str, &'static str, Value)> {
        let UsualValues {
            walls,
            floors,
            roofs,
            elements,
            materials,
            tenons,
            braces,
            stairs,
            railings,
            fasteners,
            panels,
            ..
        } = &self.usual;
        let mut all = vec![
            ("wall.divide", "longest", json!(elements.wall_longest)),
            ("wall.divide", "heaviest", json!(elements.wall_heaviest)),
        ];
        if !walls.details.is_empty() {
            all.push(("wall.create", "details", json!(walls.details)));
        }
        if let Some(layers) = walls.layers(language) {
            let layers = json!(wall_layers::write(&layers, language));
            all.push(("wall.create", "build_up", layers.clone()));
            all.push(("wall.create", "layers", layers));
        }
        for (name, value) in floors.values() {
            let value = match name {
                // There is no question for it.
                "material" => continue,
                "above" => match floors.above().as_slice() {
                    [] => json!(match language {
                        Language::English => "none",
                        Language::German => "ohne",
                    }),
                    layers => json!(wall_layers::write(layers, language)),
                },
                _ => value,
            };
            all.push(("floor.create", name, value));
        }
        for (name, value) in roofs.values() {
            let name = match name {
                "purlin_width" => "ridge_width",
                "purlin_height" => "ridge_height",
                "birdsmouth" => continue,
                _ => name,
            };
            all.push(("roof.create", name, value));
        }
        for command in ["floor.divide", "roof.divide"] {
            all.extend([
                (command, "widest", json!(elements.widest)),
                (command, "longest", json!(elements.longest)),
                (command, "heaviest", json!(elements.heaviest)),
            ]);
        }
        all.extend(materials.answers(language));
        all.extend(tenons.answers());
        all.extend(braces.answers());
        all.extend(stairs.answers());
        all.extend(railings.answers());
        all.extend(fasteners.answers());
        all.extend(panels.answers());
        all
    }
}
