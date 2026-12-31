//! The build-up of a wall ("Aufbau"): the ones the program knows, and one's own as a line of text.
//!
//! A line names the layers from the inside to the outside, separated by semicolons, each with a word
//! for what it is, its thickness and, if wanted, its material:
//! `platte 15 OSB; ständer 160; konterlattung 40`. What is between timbers comes behind a plus sign:
//! `ständer 160 C24 + Mineralwolle 035`.

use std::cmp::Ordering;

use frato_command::{Choice, CommandError, Language, Text};
use frato_wall::{Layer, LayerRole};

use crate::params::{bad, shorten};
use crate::specs::{choice, t};

/// The build-ups to choose from.
pub(crate) const BUILD_UPS: [Choice; 4] = [
    choice(
        "outer",
        "Outer wall 160 with sheathing and battens",
        "Außenwand 160 mit Beplankung und Lattung",
    ),
    choice(
        "inner",
        "Inner wall 100 with boards on both sides",
        "Innenwand 100, beidseitig beplankt",
    ),
    choice("frame", "Only framing 160", "Nur Ständerwerk 160"),
    choice(
        "masonry_plastered",
        "Plastered masonry",
        "Mauerwerk verputzt",
    ),
];

const TIMBER: &str = "C24";
const OSB: &str = "OSB/3";

const GYPSUM: Text = t("Gypsum fibre board", "Gipsfaserplatte");
const WOOL: Text = t("Mineral wool 035", "Mineralwolle 035");
const PLASTER: Text = t("Lime-cement plaster", "Kalkzementputz");
const BRICK: Text = t("Brick masonry", "Ziegelmauerwerk");
/// The materials that the ready build-ups of walls and roofs name in words.
const MATERIALS: [Text; 9] = [
    PLASTER,
    BRICK,
    GYPSUM,
    WOOL,
    t("Wood fibre board", "Holzfaserplatte"),
    t("Underlay membrane", "Unterdeckbahn"),
    t("Vapour brake", "Dampfbremse"),
    t("Gypsum board", "Gipsplatte"),
    t("Mineral wool", "Mineralwolle"),
];

/// The layers of one of [`BUILD_UPS`]. They get no names: those come from what the layer is, in the
/// language of the wall.
pub(crate) fn built_in(key: &str, language: Language) -> Vec<Layer> {
    use LayerRole::{BattensVertical, Framing, Panel};
    let layer = |role, thickness, material: &str| Layer::new("", thickness, material, role);
    match key {
        "masonry_plastered" => vec![
            layer(LayerRole::Solid, 15.0, PLASTER.get(language)),
            layer(LayerRole::Solid, 240.0, BRICK.get(language)),
            layer(LayerRole::Solid, 15.0, PLASTER.get(language)),
        ],
        "inner" => vec![
            layer(Panel, 12.5, GYPSUM.get(language)),
            layer(Framing, 100.0, TIMBER),
            layer(Panel, 12.5, GYPSUM.get(language)),
        ],
        "frame" => vec![layer(Framing, 160.0, TIMBER)],
        _ => vec![
            layer(Panel, 15.0, OSB),
            layer(Framing, 160.0, TIMBER).filled(WOOL.get(language)),
            layer(Panel, 15.0, GYPSUM.get(language)),
            layer(BattensVertical, 40.0, TIMBER),
        ],
    }
}

/// Calls layers and their materials by their name in this language, as far as the program has one: that of a
/// ready build-up, and that of a layer that is called by the word it was typed with. Every other name is
/// somebody's own.
pub(crate) fn translate<'a>(layers: impl IntoIterator<Item = &'a mut Layer>, language: Language) {
    for layer in layers {
        for name in [&mut layer.material, &mut layer.fill] {
            let mut known = MATERIALS.iter();
            if let Some(text) = known.find(|text| [text.en, text.de].contains(&name.as_str())) {
                text.get(language).clone_into(name);
            }
        }
        let words = WORDS
            .iter()
            .filter(|(role, _, _)| *role == LayerRole::Membrane && *role == layer.role);
        let mut pairs = words
            .flat_map(|(_, en, de)| en.iter().zip(*de))
            .map(|(en, de)| (capital(en), capital(de)));
        if let Some((en, de)) = pairs.find(|(en, de)| [en, de].contains(&&layer.name)) {
            layer.name = match language {
                Language::English => en,
                Language::German => de,
            };
        }
    }
}

/// The words for each kind of layer; the first English and the first German one are the usual ones.
const WORDS: [(LayerRole, &[&str], &[&str]); 7] = [
    (LayerRole::Solid, &["solid"], &["massiv"]),
    (
        LayerRole::Panel,
        &["panel", "sheet", "sheathing", "board"],
        &["platte", "beplankung"],
    ),
    (
        LayerRole::Boards,
        &["boards", "boarding"],
        &["schalung", "bretter"],
    ),
    (
        LayerRole::Framing,
        &["studs", "stud", "framing"],
        &["ständer", "ständerwerk"],
    ),
    (
        LayerRole::BattensHorizontal,
        &["battens", "batten"],
        &["lattung", "latten"],
    ),
    (
        LayerRole::BattensVertical,
        &["counterbattens", "counter-battens"],
        &["konterlattung", "konterlatten"],
    ),
    (
        LayerRole::Membrane,
        &["insulation", "membrane", "air"],
        &["dämmung", "folie", "luft"],
    ),
];

fn unreadable(item: &str) -> CommandError {
    let item = shorten(item);
    let words = |german: bool| {
        let first = WORDS.iter().filter_map(|(role, en, de)| {
            let all = if german { de } else { en };
            // All of the last kind take up room and make no parts, but nobody would guess that.
            let count = if *role == LayerRole::Membrane { 3 } else { 1 };
            all.get(..count).map(|words| words.join(", "))
        });
        first
            .chain(["auto".to_owned()])
            .collect::<Vec<_>>()
            .join(", ")
    };
    bad(
        "layers",
        format!(
            "`{item}` is no layer; write for example `panel 15 OSB; studs 160 C24`, from the inside to the outside, with the words {}",
            words(false)
        ),
        format!(
            "„{item}“ ist keine Schicht; zum Beispiel „platte 15 OSB; ständer 160 C24“, von innen nach außen, mit den Wörtern {}",
            words(true)
        ),
    )
}

/// On which side of the studs a layer lies: before, at or behind them. All are on one side of joists and rafters.
pub(crate) fn side_of(layers: &[Layer], index: usize) -> Ordering {
    let framing = layers.iter().position(|own| own.role == LayerRole::Framing);
    framing.map_or(Ordering::Equal, |framing| index.cmp(&framing))
}

/// Which layer of a new build-up takes the place of each one of the old: sheets of the same material on the same side of
/// the studs, first those of the same thickness, then the others, in order.
pub(crate) fn successors(old: &[Layer], new: &[Layer]) -> Vec<Option<usize>> {
    let mut found: Vec<Option<usize>> = vec![None; old.len()];
    for is_exact in [true, false] {
        for (place, layer) in old.iter().enumerate() {
            let is_open = found.get(place) == Some(&None);
            if !is_open || layer.role != LayerRole::Panel {
                continue;
            }
            let next = new.iter().enumerate().position(|(index, own)| {
                let is_alike = own.role == layer.role
                    && own.material == layer.material
                    && side_of(new, index) == side_of(old, place);
                let is_as_thick = (own.thickness - layer.thickness).abs() < 0.01;
                is_alike && (is_as_thick || !is_exact) && !found.contains(&Some(index))
            });
            if let Some(slot) = found.get_mut(place) {
                *slot = next;
            }
        }
    }
    found
}

/// Lets the sheets of a new build-up be fastened as those of the old one, see [`successors`]. A layer that brings a rule
/// keeps it.
pub(crate) fn carry_fixings(old: &[Layer], new: &mut [Layer]) {
    for (layer, next) in old.iter().zip(successors(old, new)) {
        let next = next.and_then(|index| new.get_mut(index));
        if let Some(next) = next.filter(|own| own.fixing.is_none()) {
            next.fixing.clone_from(&layer.fixing);
        }
    }
}

/// Reads a build-up. Whether the layers make sense is for `frato-wall` to say.
pub(crate) fn read(text: &str) -> Result<Vec<Layer>, CommandError> {
    read_with(text, &crate::elements::SHIPPED)
}

pub(crate) fn read_with(
    text: &str,
    materials: &frato_materials::Materials,
) -> Result<Vec<Layer>, CommandError> {
    let items = text
        .split(';')
        .map(str::trim)
        .filter(|item| !item.is_empty());
    let layers = items
        .map(|item| layer(item, materials).ok_or_else(|| unreadable(item)))
        .collect::<Result<Vec<_>, _>>()?;
    if layers.is_empty() {
        return Err(unreadable(""));
    }
    Ok(layers)
}

fn layer(item: &str, materials: &frato_materials::Materials) -> Option<Layer> {
    let mut words = item.split_whitespace();
    let word = words.next()?.to_lowercase();
    if word == "auto" {
        let thickness = number(words.next()?)?;
        let name = words.collect::<Vec<_>>().join(" ");
        if name.is_empty() || name.contains('+') {
            return None;
        }
        let solid = materials
            .find(&name)
            .is_some_and(|(row, _)| row.course_kind().continuous());
        return Some(Layer::new(
            "",
            thickness,
            &name,
            if solid {
                LayerRole::Solid
            } else {
                LayerRole::Panel
            },
        ));
    }
    let (role, _, _) = WORDS
        .iter()
        .find(|(_, en, de)| en.iter().chain(*de).any(|known| *known == word))?;
    let thickness = number(words.next()?)?;
    let rest = words.collect::<Vec<_>>().join(" ");
    let (material, fill) = match rest.split_once('+') {
        Some((material, fill)) => (material.trim(), fill.trim()),
        None => (rest.as_str(), ""),
    };
    // Only between timbers is room for something, and a plus sign says that something comes.
    let has_room = !matches!(
        role,
        LayerRole::Solid | LayerRole::Panel | LayerRole::Boards | LayerRole::Membrane
    );
    if rest.contains('+') && (!has_room || fill.is_empty()) {
        return None;
    }
    if *role == LayerRole::Solid && material.is_empty() {
        return None;
    }
    let usual = match role {
        LayerRole::Panel => OSB,
        LayerRole::Membrane => "",
        _ => TIMBER,
    };
    let material = if material.is_empty() {
        usual.to_owned()
    } else {
        material.to_owned()
    };
    // The one thing that needs a name: nothing is made of it, so it would never be seen again.
    let name = if *role == LayerRole::Membrane {
        capital(&word)
    } else {
        String::new()
    };
    Some(Layer::new(&name, thickness, &material, *role).filled(fill))
}

/// A number as people write it: with a point or a comma, and `mm` behind it if they like.
pub(crate) fn number(text: &str) -> Option<f64> {
    let text = text.trim_end_matches("mm").replace(',', ".");
    text.parse().ok().filter(|number: &f64| number.is_finite())
}

fn capital(word: &str) -> String {
    let mut letters = word.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

/// The build-up as [`read`] takes it.
pub(crate) fn write(layers: &[Layer], language: Language) -> String {
    let items = layers.iter().map(|layer| {
        let words = WORDS.iter().find(|(role, _, _)| *role == layer.role);
        let word = words.and_then(|(_, en, de)| match language {
            Language::English => en.first(),
            Language::German => de.first(),
        });
        let word = if layer.role == LayerRole::Membrane && !layer.name.is_empty() {
            layer.name.to_lowercase()
        } else {
            word.copied().unwrap_or_default().to_owned()
        };
        let mut item = format!("{word} {} {}", layer.thickness, layer.material);
        if !layer.fill.is_empty() {
            item = format!("{} + {}", item.trim_end(), layer.fill);
        }
        item.trim_end().to_owned()
    });
    items.collect::<Vec<_>>().join("; ")
}
