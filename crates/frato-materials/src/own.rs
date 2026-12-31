//! The rows that ship with the program. Values and their sources: `docs/specs/materials.md`, sections 4 and 5.

mod stock;

use std::collections::BTreeSet;
use std::sync::OnceLock;

use crate::{Grain, Kind, Material, colour_text, normal};

/// Further names of one shipped row that say the same in the two languages, English first.
pub(crate) const SPECIES: [[&str; 2]; 4] = [
    ["Spruce", "Fichte"],
    ["Spruce C24", "Fichte C24"],
    ["Spruce (C24)", "Fichte (C24)"],
    ["Fir", "Tanne"],
];

/// The two words of a shipped row, English first, of which this name is one.
pub(crate) fn pair<'a>(row: &'a Material, name: &str) -> Option<[&'a str; 2]> {
    let wanted = normal(name);
    let mut pairs = [[row.name.as_str(), row.name_de.as_str()]]
        .into_iter()
        .chain(SPECIES);
    pairs.find(|pair| pair.iter().any(|word| normal(word) == wanted))
}

/// One row from its parts; the look is given as three numbers from 0 to 1.
#[allow(clippy::too_many_arguments)]
fn row(
    name: &str,
    name_de: &str,
    aliases: &[&str],
    kind: Kind,
    class: &str,
    density: f64,
    grain: Grain,
    colour: [f32; 3],
    source: &str,
) -> Material {
    Material {
        name: name.to_owned(),
        name_de: name_de.to_owned(),
        aliases: aliases.iter().map(|a| (*a).to_owned()).collect(),
        kind,
        class: class.to_owned(),
        density,
        grain,
        colour: colour_text(colour),
        source: source.to_owned(),
        ..Material::default()
    }
}

/// Stands for "lets no vapour through", as metal and glass do.
const TIGHT: f64 = 1e7;

/// The values for heat and moisture: W/(mK), the resistance to vapour in the wet and in the dry cup, J/(kgK),
/// and where they come from. Every value is in `docs/specs/materials.md`, section 5.
fn heat(row: Material, lambda: f64, mu: [f64; 2], capacity: f64, source: &str) -> Material {
    Material {
        lambda: Some(lambda),
        mu: Some(mu),
        capacity: Some(capacity),
        source: format!("{}; {source}", row.source),
        ..row
    }
}

/// A foil: what it lets through is a value of the sheet as it is sold, whatever its thickness.
fn foil(row: Material, sd: f64) -> Material {
    Material {
        sd: Some([sd; 2]),
        ..row
    }
}

/// Bars of the programme of KVH: widths 60 to 140 and heights 100 to 240, none flatter than wide.
fn kvh_sections() -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for width in [60.0, 80.0, 100.0, 120.0, 140.0] {
        for step in 0..8 {
            let height = 100.0 + 20.0 * f64::from(step);
            if height >= width {
                out.push([width, height]);
            }
        }
    }
    out
}

/// Glulam: widths 80 to 240 in steps of 20, heights 120 to 600 in steps of 40.
fn glulam_sections() -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for w in 0..9 {
        for h in 0..13 {
            out.push([80.0 + 20.0 * f64::from(w), 120.0 + 40.0 * f64::from(h)]);
        }
    }
    out
}

fn steps(from: f64, to: f64, by: f64) -> Vec<f64> {
    let mut out = Vec::new();
    let mut at = from;
    while at <= to + 1e-9 {
        out.push(at);
        at += by;
    }
    out
}

const SOFTWOOD: [f32; 3] = [0.80, 0.62, 0.40];
const GLUED: [f32; 3] = [0.86, 0.71, 0.50];
/// Lengths that dealers have of structural timber, see `docs/specs/materials.md`.
const KVH_STOCK: [f64; 7] = [5000.0, 7000.0, 8000.0, 9000.0, 10_000.0, 11_000.0, 13_000.0];
/// What shipped until version 0.6. A row that somebody made then for a price has a copy of it.
pub(crate) const FORMER_STOCK: [f64; 2] = [5000.0, 13_000.0];
const PLANKS: [f32; 3] = [0.84, 0.69, 0.48];
const PANEL: [f32; 3] = [0.78, 0.63, 0.43];
const BOARD: [f32; 3] = [0.85, 0.84, 0.81];
const FIBRE: [f32; 3] = [0.69, 0.55, 0.39];
const WOOL: [f32; 3] = [0.86, 0.80, 0.60];
const STONE: [f32; 3] = [0.66, 0.66, 0.64];
const STEEL: [f32; 3] = [0.62, 0.66, 0.70];
const GLASS: [f32; 3] = [0.62, 0.76, 0.80];
const FOAM: [f32; 3] = [0.90, 0.90, 0.86];
const CLAY: [f32; 3] = [0.70, 0.56, 0.42];
const TILE: [f32; 3] = [0.66, 0.36, 0.27];
const SHEETING: [f32; 3] = [0.68, 0.68, 0.68];

/// Only the rows whose names changed since 0.7.0 need a previous alias list.
pub(super) fn former_aliases(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "Gypsum fibre board" => Some(&["Gipsfaser*", "Gypsum fibre*", "GF", "Fermacell*"]),
        "Brick masonry" => Some(&[
            "Mauer*",
            "Masonry",
            "Ziegel*",
            "Backstein*",
            "Vollziegel*",
            "Brick*",
            "Mauerstein*",
            "Stein*",
        ]),
        "Steel S235" => Some(&["S235", "S355", "Stahl*", "Steel", "Metall*", "Metal"]),
        _ => None,
    }
}

struct Stock {
    rows: Vec<Material>,
    words: BTreeSet<String>,
}

fn build() -> Stock {
    use Grain::{Board, Plain, Planks, Strands, Timber};
    use Kind::{Covering, Glass, Gypsum, Insulation, Membrane, Mineral, Sheet, Solid, Steel};
    let mut rows = vec![
        heat(
            row(
                "OSB/4",
                "OSB/4",
                &["OSB4", "OSB 4"],
                Sheet,
                "OSB/4",
                610.0,
                Strands,
                [0.82, 0.70, 0.47],
                "Producer data sheet, EN 300: at least 610",
            ),
            0.13,
            [30.0, 50.0],
            1700.0,
            "λ BR 443, µ ISO 10456, c dataholz.eu",
        ),
        heat(
            row(
                "OSB/3",
                "OSB/3",
                &["OSB", "OSB3", "OSB 3"],
                Sheet,
                "OSB/3",
                600.0,
                Strands,
                [0.82, 0.70, 0.47],
                "Producer data sheet, EN 300: at least 600",
            ),
            0.13,
            [30.0, 50.0],
            1700.0,
            "λ BR 443, µ ISO 10456, c dataholz.eu",
        ),
        heat(
            row(
                "Chipboard",
                "Spanplatte",
                &["Spanplatte*", "Flachpress*", "Particle*", "Chipboard*"],
                Sheet,
                "",
                700.0,
                Strands,
                [0.82, 0.70, 0.47],
                "dataholz.eu and a table of the IWU: 700",
            ),
            0.13,
            [20.0, 50.0],
            1700.0,
            "λ, c dataholz.eu, µ ISO 10456 at 900",
        ),
        heat(
            row(
                "MDF sheathing board",
                "Holzfaserplatte MDF",
                &["MDF*", "DWD", "DHF"],
                Sheet,
                "",
                600.0,
                Board,
                FIBRE,
                "dataholz.eu and a producer data sheet: 600",
            ),
            0.14,
            [11.0; 2],
            1700.0,
            "λ, µ, c dataholz.eu",
        ),
        foil(
            row(
                "Vapour brake sd 2",
                "Dampfbremse sd 2 m",
                &[
                    "Dampfbremse",
                    "Dampfbremsfolie",
                    "Dampfbremsbahn",
                    "Vapour brake",
                ],
                Membrane,
                "",
                1000.0,
                Plain,
                SHEETING,
                "dataholz.eu: 1000; sd one producer, usual in new houses",
            ),
            2.0,
        ),
        foil(
            row(
                "PE foil sd 100",
                "PE-Folie sd 100 m",
                &["PE-Folie", "PE foil", "Dampfsperre", "Vapour barrier"],
                Membrane,
                "",
                940.0,
                Plain,
                SHEETING,
                "Polyethylene 920 to 980; sd two producers, 0.2 thick",
            ),
            100.0,
        ),
        foil(
            row(
                "Underlay membrane",
                "Unterdeckbahn",
                &[
                    "Unterspannbahn",
                    "Fassadenbahn",
                    "Windbremse",
                    "Roofing underlay",
                ],
                Membrane,
                "",
                1000.0,
                Plain,
                SHEETING,
                "dataholz.eu: 1000; sd two producers",
            ),
            0.02,
        ),
        heat(
            row(
                "Bitumen sheet",
                "Bitumenbahn",
                &["Bitumen*", "Dachpappe*"],
                Membrane,
                "",
                1200.0,
                Plain,
                [0.27, 0.27, 0.28],
                "DIN 4108-4 row 7.3.1: 1200",
            ),
            0.17,
            [20_000.0; 2],
            1470.0,
            "λ, µ the same row, c one public table",
        ),
        heat(
            row(
                "Gypsum fibre board",
                "Gipsfaserplatte",
                &[
                    "Gipsfaser*",
                    "Gypsum fibre*",
                    "GF",
                    "Dry screed board (gypsum fibre)",
                    "Trockenestrichplatte (Gipsfaser)",
                    "Trockenestrich",
                    "Trockenestrichplatte",
                    "Estrichelement",
                    "Fertigteilestrich",
                    "Gipsfaser-Estrichelement",
                    "Dry screed board",
                    "Dry screed element",
                    "Gypsum fibre floor element",
                    "Fermacell*",
                ],
                Gypsum,
                "",
                1150.0,
                Board,
                BOARD,
                "Producer data sheet, EN 15283-2: 1150 +- 50",
            ),
            0.32,
            [13.0; 2],
            1100.0,
            "λ, µ, c producer data sheets",
        ),
        heat(
            row(
                "Gypsum plaster",
                "Gipsputz",
                &[
                    "Gipsputz*",
                    "Gipsmörtel*",
                    "Gypsum plaster*",
                    "Gypsum mortar*",
                ],
                Kind::Plaster,
                "",
                1500.0,
                Board,
                BOARD,
                "EN 1991-1-1 table A.1, gypsum mortar 12 to 18 kN/m3: the middle",
            ),
            0.70,
            [10.0; 2],
            1000.0,
            "λ, µ DIN 4108-4 row 1.1.2, c as concrete",
        ),
        heat(
            row(
                "Cement screed",
                "Zementestrich",
                &[
                    "Estrich*",
                    "Zementestrich*",
                    "Screed*",
                    "Cement screed*",
                    "Zementmörtel*",
                    "Cement mortar*",
                ],
                Kind::Plaster,
                "",
                2100.0,
                Board,
                STONE,
                "EN 1991-1-1 table A.1, cement mortar 19 to 23 kN/m3: the middle",
            ),
            1.4,
            [15.0, 35.0],
            1000.0,
            "λ, µ DIN 4108-4 row 1.3.2, c as concrete",
        ),
        heat(
            row(
                "Lime plaster",
                "Kalkputz",
                &["Kalkputz*", "Kalkmörtel*", "Lime plaster*", "Lime mortar*"],
                Kind::Plaster,
                "",
                1500.0,
                Board,
                BOARD,
                "EN 1991-1-1 table A.1, lime mortar 12 to 18 kN/m3: the middle",
            ),
            1.0,
            [15.0, 35.0],
            1000.0,
            "λ, µ DIN 4108-4 row 1.1.1, c as concrete",
        ),
        heat(
            row(
                "Lime-cement plaster",
                "Kalkzementputz",
                &[
                    "Putz*",
                    "Kalkzementputz*",
                    "Zementputz*",
                    "Plaster",
                    "Render*",
                    "Lime-cement plaster*",
                ],
                Kind::Plaster,
                "",
                1900.0,
                Board,
                BOARD,
                "EN 1991-1-1 table A.1, lime-cement mortar 18 to 20 kN/m3: the middle",
            ),
            1.0,
            [15.0, 35.0],
            1000.0,
            "λ, µ DIN 4108-4 row 1.1.1, c as concrete",
        ),
        heat(
            row(
                "Gypsum board",
                "Gipskartonplatte",
                &["Gips*", "Gyps*", "GKB", "GKF", "Plasterboard", "Drywall"],
                Gypsum,
                "",
                700.0,
                Board,
                BOARD,
                "Producer data sheets of plasterboard type A, EN 520: about 700, at least 680",
            ),
            0.25,
            [4.0, 10.0],
            1050.0,
            "λ, µ DIN 4108-4 row 3.4, c dataholz.eu",
        ),
        heat(
            row(
                "Wood wool board",
                "Holzwolleplatte",
                &["Holzwolle*", "HWL*", "Wood wool*"],
                Insulation,
                "",
                370.0,
                Board,
                WOOL,
                "dataholz.eu: 370",
            ),
            0.090,
            [2.0, 5.0],
            2000.0,
            "λ, c dataholz.eu, µ DIN 4108-4 row 5.7.1",
        ),
        heat(
            row(
                "Wood fibre insulation",
                "Holzfaserdämmung",
                &["Holzfaserdämm*", "Wood fibre insulation*"],
                Insulation,
                "",
                55.0,
                Board,
                WOOL,
                "Producer data sheets of flexible batts, EN 13171: 50 to 60",
            ),
            0.040,
            [1.0, 2.0],
            2100.0,
            "λ DIN 4108-4 row 5.10 for a declared 0.038, µ, c producer data sheets",
        ),
        heat(
            row(
                "Wood fibre board",
                "Holzfaserplatte",
                &["Holzfaser*", "Weichfaser*", "HWF", "Fibreboard"],
                Sheet,
                "",
                270.0,
                Board,
                FIBRE,
                "Producer data sheet of a sheathing board, EN 13171 and EN 14964: about 270",
            ),
            0.050,
            [5.0; 2],
            2100.0,
            "λ, µ the same data sheet, c dataholz.eu",
        ),
        heat(
            row(
                "Mineral wool 032",
                "Mineralwolle 032",
                &[
                    "MW 032",
                    "Steinwolle 032",
                    "Glaswolle 032",
                    "Klemmfilz 032",
                    "Mineralwolle WLG 032",
                    "Mineralwolle WLS 032",
                ],
                Insulation,
                "",
                30.0,
                Board,
                WOOL,
                "As mineral wool",
            ),
            0.032,
            [1.0; 2],
            1030.0,
            "λ by the group 032, µ DIN 4108-4 row 5.1, c dataholz.eu",
        ),
        heat(
            row(
                "Mineral wool 035",
                "Mineralwolle 035",
                &[
                    "MW 035",
                    "Steinwolle 035",
                    "Glaswolle 035",
                    "Klemmfilz 035",
                    "Mineralwolle WLG 035",
                    "Mineralwolle WLS 035",
                ],
                Insulation,
                "",
                30.0,
                Board,
                WOOL,
                "As mineral wool",
            ),
            0.035,
            [1.0; 2],
            1030.0,
            "λ by the group 035, µ DIN 4108-4 row 5.1, c dataholz.eu",
        ),
        heat(
            row(
                "Impact sound insulation",
                "Trittschalldämmung Mineralwolle",
                &["Trittschall*", "Impact sound*"],
                Insulation,
                "",
                130.0,
                Board,
                WOOL,
                "dataholz.eu: 130",
            ),
            0.036,
            [1.0; 2],
            1030.0,
            "λ, µ, c dataholz.eu",
        ),
        heat(
            row(
                "EPS 035",
                "EPS 035",
                &["EPS*", "Polystyrol*", "Styropor*"],
                Insulation,
                "",
                20.0,
                Board,
                FOAM,
                "A table of the IWU: 15 to 30",
            ),
            0.035,
            [20.0, 100.0],
            1270.0,
            "λ by the group, µ DIN 4108-4 row 5.2, c one public table",
        ),
        heat(
            row(
                "XPS 035",
                "XPS 035",
                &["XPS*"],
                Insulation,
                "",
                30.0,
                Board,
                FOAM,
                "Two public tables: 25 and 30",
            ),
            0.035,
            [80.0, 250.0],
            2060.0,
            "λ by the group, µ DIN 4108-4 row 5.3, c one public table",
        ),
        heat(
            row(
                "PUR 025",
                "PUR 025",
                &["PUR*", "PIR*", "Polyurethan*"],
                Insulation,
                "",
                30.0,
                Board,
                FOAM,
                "Two public tables: 30 and 35",
            ),
            0.025,
            [40.0, 200.0],
            1500.0,
            "λ by the group, µ DIN 4108-4 row 5.4, c one public table",
        ),
        heat(
            row(
                "Cellulose insulation",
                "Zellulosedämmung",
                &["Zellulose*", "Cellulose*"],
                Insulation,
                "",
                50.0,
                Board,
                WOOL,
                "Declaration of blown-in cellulose, EN 15101-1: 35 to 65 in a wall",
            ),
            0.040,
            [3.0; 2],
            2110.0,
            "λ approval Z-23.11-280, µ, c one producer data sheet",
        ),
        // Its patterns fit every insulation, so it stands behind those that have a name.
        heat(
            row(
                "Mineral wool",
                "Mineralwolle",
                &["Steinwolle", "*wolle*", "*wool*", "Dämm*", "Insulation*"],
                Insulation,
                "",
                30.0,
                Board,
                WOOL,
                "Producer data sheet of a clamping felt, EN 13162: 30 or more",
            ),
            0.040,
            [1.0; 2],
            1030.0,
            "λ, c dataholz.eu, µ DIN 4108-4 row 5.1",
        ),
        heat(
            row(
                "Aerated concrete masonry",
                "Porenbetonmauerwerk",
                &["Porenbeton*", "Gasbeton*", "Aerated concrete*"],
                Kind::Masonry,
                "",
                500.0,
                Board,
                STONE,
                "DIN 4108-4 row 4.3, class 500",
            ),
            0.16,
            [5.0, 10.0],
            1000.0,
            "λ, µ the same row, c as concrete",
        ),
        heat(
            row(
                "Calcium silicate masonry",
                "Kalksandsteinmauerwerk",
                &["Kalksandstein*", "Calcium silicate*"],
                Kind::Masonry,
                "",
                1800.0,
                Board,
                STONE,
                "DIN 4108-4 row 4.2, class 1800",
            ),
            0.99,
            [15.0, 25.0],
            1000.0,
            "λ, µ the same row, c as concrete",
        ),
        heat(
            row(
                "Clay plaster",
                "Lehmputz",
                &["Lehm*", "Clay plaster*"],
                Kind::Plaster,
                "",
                1600.0,
                Board,
                CLAY,
                "DIN 4108-4 row 8.5, 1600",
            ),
            0.73,
            [5.0, 10.0],
            1000.0,
            "λ, µ the same row, c as concrete",
        ),
        heat(
            row(
                "Loose fill",
                "Schüttung",
                &[
                    "Schüttung*",
                    "Splitt*",
                    "Kies*",
                    "Sand",
                    "Gravel*",
                    "Loose fill*",
                ],
                Mineral,
                "",
                1800.0,
                Board,
                STONE,
                "DIN 4108-4 row 8.1.3, sand, gravel, chippings: 1800",
            ),
            0.70,
            [3.0; 2],
            1000.0,
            "λ, µ the same row, c dataholz.eu",
        ),
        row(
            "Roof tiles",
            "Dachziegel",
            &["Dachziegel*", "Dachstein*", "Ziegeldeckung", "Roof tile*"],
            Covering,
            "",
            2100.0,
            Plain,
            TILE,
            "dataholz.eu: 2100",
        ),
        heat(
            row(
                "Concrete",
                "Beton",
                &[
                    "Beton*",
                    "Concrete*",
                    "Stahlbeton",
                    "Stahlbeton*",
                    "Reinforced concrete",
                ],
                Kind::Concrete,
                "",
                2400.0,
                Board,
                STONE,
                "EN 1991-1-1 annex A, plain concrete 24 kN/m3",
            ),
            2.0,
            [80.0, 130.0],
            1000.0,
            "λ, c dataholz.eu, µ ISO 10456",
        ),
        heat(
            row(
                "Brick masonry",
                "Ziegelmauerwerk",
                &[
                    "Mauer*",
                    "Masonry",
                    "Ziegel*",
                    "Backstein*",
                    "Vollziegel*",
                    "Brick*",
                    "Mauerstein*",
                    "Half-timbering brick infill",
                    "Fachwerk-Ziegelausfachung",
                    "Ziegelausfachung",
                    "Fachwerkausfachung Ziegel",
                    "Gefach Ziegel",
                    "Backsteingefach",
                    "Timber-frame brick nogging",
                    "Stein*",
                ],
                Kind::Masonry,
                "",
                1800.0,
                Board,
                STONE,
                "Usual range for clay brick 1800 to 2000; no standard page read",
            ),
            0.81,
            [5.0, 10.0],
            1000.0,
            "λ, µ DIN 4108-4 row 4.1.2, c as concrete",
        ),
        heat(
            row(
                "Aluminium",
                "Aluminium",
                &["Alu*"],
                Steel,
                "",
                2700.0,
                Plain,
                STEEL,
                "EN 1991-1-1 annex A, 27 kN/m3",
            ),
            160.0,
            [TIGHT; 2],
            880.0,
            "λ BR 443, c between two public tables",
        ),
        heat(
            row(
                "Steel S235",
                "Stahl S235",
                &["S235", "Stahl*", "Steel", "Metall*", "Metal"],
                Steel,
                "S235",
                7850.0,
                Plain,
                STEEL,
                "EN 1993-1-1 clause 3.2.6",
            ),
            50.0,
            [TIGHT; 2],
            470.0,
            "λ BR 443, c between two public tables",
        ),
        heat(
            row(
                "Float glass",
                "Floatglas",
                &["Glas*", "Glass"],
                Glass,
                "",
                2500.0,
                Plain,
                GLASS,
                "Product sheet of soda lime float glass: 2500 at 18 degrees C",
            ),
            0.76,
            [TIGHT; 2],
            840.0,
            "λ, c two public tables",
        ),
        heat(
            row(
                "Glulam GL24h",
                "Brettschichtholz GL24h",
                &[
                    "GL24h",
                    "GL",
                    "BSH",
                    "BS",
                    "Glulam",
                    "Glued*",
                    "Brettschicht*",
                    "Leimholz*",
                    "Glulam GL24h",
                ],
                Kind::Glued,
                "GL24h",
                420.0,
                Grain::Glued,
                GLUED,
                "EN 14080, mean density of GL24h",
            ),
            0.13,
            [20.0, 50.0],
            1600.0,
            "λ BR 443, µ ISO 10456, c dataholz.eu",
        ),
        heat(
            row(
                "Glulam GL28c",
                "Brettschichtholz GL28c",
                &["GL28c"],
                Kind::Glued,
                "GL28c",
                420.0,
                Grain::Glued,
                GLUED,
                "EN 14080, mean density of GL28c",
            ),
            0.13,
            [20.0, 50.0],
            1600.0,
            "λ BR 443, µ ISO 10456, c dataholz.eu",
        ),
        heat(
            row(
                "Glulam GL30c",
                "Brettschichtholz GL30c",
                &["GL30c"],
                Kind::Glued,
                "GL30c",
                430.0,
                Grain::Glued,
                GLUED,
                "EN 14080, mean density of GL30c",
            ),
            0.13,
            [20.0, 50.0],
            1600.0,
            "λ BR 443, µ ISO 10456, c dataholz.eu",
        ),
        heat(
            row(
                "Solid wood panel",
                "Massivholzplatte",
                &[
                    "BSP",
                    "CLT",
                    "Brettsperrholz*",
                    "Dreischicht*",
                    "Massivholzplatte*",
                    "3-Schicht*",
                ],
                Sheet,
                "",
                450.0,
                Planks,
                PLANKS,
                "Producer data sheets of three-layer spruce panels: about 450",
            ),
            0.13,
            [20.0, 50.0],
            1600.0,
            "λ BR 443, µ ISO 10456, c dataholz.eu",
        ),
        heat(
            row(
                "LVL",
                "Furnierschichtholz (LVL)",
                &["FSH", "Furnierschichtholz*", "Kerto*"],
                Sheet,
                "",
                510.0,
                Board,
                PANEL,
                "Declaration of performance of an LVL-S, EN 14374: mean 510, fifth percentile 480",
            ),
            0.13,
            [60.0, 80.0],
            1600.0,
            "λ, µ producer data sheets, c as timber",
        ),
        heat(
            row(
                "Plywood",
                "Sperrholz",
                &["Sperrholz*", "Furnier*", "Plywood", "BFU", "Multiplex*"],
                Sheet,
                "",
                460.0,
                Board,
                PANEL,
                "Data sheet of a spruce plywood: mean 460",
            ),
            0.13,
            [70.0, 200.0],
            1600.0,
            "λ BR 443, µ ISO 10456 at 700, c as timber",
        ),
        heat(
            row(
                "Larch",
                "Lärche",
                &["Laerche", "Lärche*"],
                Solid,
                "",
                600.0,
                Timber,
                [0.78, 0.55, 0.36],
                "LWF Wissen 69, mean density at 12 to 15 % moisture",
            ),
            0.155,
            [35.0, 125.0],
            1600.0,
            "λ, µ between 500 and 700 kg/m3 of ISO 10456, c dataholz.eu",
        ),
        heat(
            row(
                "Douglas fir",
                "Douglasie",
                &["Douglas*"],
                Solid,
                "",
                510.0,
                Timber,
                [0.78, 0.55, 0.36],
                "LWF, mean density at 12 to 15 % moisture",
            ),
            0.13,
            [20.0, 50.0],
            1600.0,
            "λ BR 443, µ ISO 10456, c dataholz.eu",
        ),
        heat(
            row(
                "Oak",
                "Eiche",
                &["Eiche*"],
                Solid,
                "",
                710.0,
                Timber,
                [0.66, 0.51, 0.34],
                "LWF, mean density at 12 to 15 % moisture",
            ),
            0.18,
            [50.0, 200.0],
            1600.0,
            "λ BR 443, µ ISO 10456, c dataholz.eu",
        ),
        heat(
            row(
                "Pine",
                "Kiefer",
                &["Kiefer*"],
                Solid,
                "",
                520.0,
                Timber,
                SOFTWOOD,
                "LWF, mean density at 12 to 15 % moisture",
            ),
            0.13,
            [20.0, 50.0],
            1600.0,
            "λ BR 443, µ ISO 10456, c dataholz.eu",
        ),
        heat(
            row(
                "Solid timber C16",
                "Vollholz C16",
                &["C16"],
                Solid,
                "C16",
                370.0,
                Timber,
                SOFTWOOD,
                "EN 338, mean density of C16",
            ),
            0.13,
            [20.0, 50.0],
            1600.0,
            "λ BR 443, µ ISO 10456, c dataholz.eu",
        ),
        heat(
            row(
                "Solid structural timber C24",
                "Konstruktionsvollholz C24",
                &[
                    "C24",
                    "KVH",
                    "KVH*",
                    "NH",
                    "Fichte",
                    "Fichte C24",
                    "Fichte (C24)",
                    "Spruce",
                    "Spruce C24",
                    "Spruce (C24)",
                    "Tanne",
                    "Fir",
                ],
                Solid,
                "C24",
                420.0,
                Timber,
                SOFTWOOD,
                "EN 338, mean density of C24",
            ),
            0.13,
            [20.0, 50.0],
            1600.0,
            "λ BR 443, µ ISO 10456, c dataholz.eu",
        ),
        heat(
            row(
                "Solid timber C30",
                "Vollholz C30",
                &["C30"],
                Solid,
                "C30",
                460.0,
                Timber,
                SOFTWOOD,
                "EN 338, mean density of C30",
            ),
            0.13,
            [20.0, 50.0],
            1600.0,
            "λ BR 443, µ ISO 10456, c dataholz.eu",
        ),
        heat(
            row(
                "Boarding",
                "Schalung",
                &["Schalung*", "Rauspund*", "Brett*", "Diele*", "Boarding"],
                Solid,
                "",
                420.0,
                Planks,
                PLANKS,
                "As solid structural timber C24",
            ),
            0.13,
            [20.0, 50.0],
            1600.0,
            "λ BR 443, µ ISO 10456, c dataholz.eu",
        ),
    ];
    for material in &mut rows {
        match material.name.as_str() {
            "Solid structural timber C24" => {
                material.sections = kvh_sections();
                material.stock = KVH_STOCK.to_vec();
            }
            "Glulam GL24h" | "Glulam GL28c" | "Glulam GL30c" => {
                material.sections = glulam_sections()
            }
            "OSB/3" | "OSB/4" => {
                material.sheets = vec![[2500.0, 1250.0], [5000.0, 2500.0]];
                material.thicknesses = vec![15.0, 18.0, 22.0, 25.0];
            }
            "Gypsum fibre board" => {
                material.sheets = vec![[2500.0, 1250.0]];
                material.thicknesses = vec![10.0, 12.5, 15.0, 18.0];
            }
            "Gypsum board" => {
                material.sheets = vec![[2000.0, 1250.0], [2500.0, 1250.0]];
                material.thicknesses = vec![12.5, 15.0];
            }
            "Solid wood panel" => {
                material.sheets = vec![[5000.0, 2050.0]];
                material.thicknesses = vec![13.0, 15.0, 19.0, 27.0];
            }
            "Plywood" => {
                material.sheets = vec![[2500.0, 1250.0]];
                material.thicknesses = vec![9.0, 12.0, 15.0, 18.0, 21.0, 24.0];
            }
            "Wood fibre insulation" => {
                material.sheets = vec![[1220.0, 575.0]];
                material.thicknesses = steps(40.0, 240.0, 20.0);
            }
            "Mineral wool" | "Mineral wool 032" | "Mineral wool 035" => {
                material.thicknesses = steps(40.0, 240.0, 20.0)
            }
            _ => {}
        }
    }
    // A new name may be an ordinary word inside a different material ("fly ash concrete").
    // Only the original vocabulary participates in word matching, including in imported copies.
    let mut words = BTreeSet::new();
    for row in &rows {
        if let Some(aliases) = former_aliases(&row.name) {
            words.extend([normal(&row.name), normal(&row.name_de)]);
            words.extend(aliases.iter().map(|word| normal(word)));
        } else {
            words.extend(row.keys().map(normal));
        }
    }
    stock::extend(&mut rows);
    Stock { rows, words }
}

fn stock() -> &'static Stock {
    static STOCK: OnceLock<Stock> = OnceLock::new();
    STOCK.get_or_init(build)
}

pub(super) fn is_word(key: &str) -> bool {
    stock().words.contains(key)
}

/// The rows that ship with the program, most specific first.
pub fn own_rows() -> &'static [Material] {
    &stock().rows
}
