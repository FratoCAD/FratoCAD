//! Where the values of the shipped rows come from, in German. The table keeps the English text; a German file has
//! this one, and reading it back gives the English one again.

use crate::own_rows;

/// What the sources are made of. A longer phrase stands before one that is a part of it.
const PHRASES: [(&str, &str); 62] = [
    (
        "Producer data sheets of flexible batts",
        "Datenblätter flexibler Matten",
    ),
    (
        "Producer data sheets of plasterboard type A",
        "Datenblätter für Gipskartonplatten Typ A",
    ),
    (
        "Producer data sheets of three-layer spruce panels",
        "Datenblätter für Dreischichtplatten aus Fichte",
    ),
    (
        "Producer data sheet of a sheathing board",
        "Datenblatt einer Unterdeckplatte",
    ),
    (
        "Producer data sheet of a clamping felt",
        "Datenblatt eines Klemmfilzes",
    ),
    (
        "Data sheet of a spruce plywood",
        "Datenblatt eines Fichtensperrholzes",
    ),
    (
        "Product sheet of soda lime float glass",
        "Produktblatt für Kalknatron-Floatglas",
    ),
    (
        "Declaration of performance of an LVL-S",
        "Leistungserklärung eines LVL-S",
    ),
    (
        "Declaration of blown-in cellulose",
        "Deklaration für Einblaszellulose",
    ),
    ("a producer data sheet", "ein Datenblatt"),
    ("one producer data sheet", "ein Datenblatt"),
    ("producer data sheets", "Datenblätter der Hersteller"),
    ("Producer data sheet", "Datenblatt"),
    ("the same data sheet", "dasselbe Datenblatt"),
    (
        "Usual range for clay brick 1800 to 2000",
        "Üblich für Ziegel 1800 bis 2000",
    ),
    ("no standard page read", "keine Norm nachgelesen"),
    ("a table of the IWU", "eine Tabelle des IWU"),
    ("A table of the IWU", "Eine Tabelle des IWU"),
    (
        "between two public tables",
        "zwischen zwei öffentlichen Tabellen",
    ),
    ("two public tables", "zwei öffentliche Tabellen"),
    ("Two public tables", "Zwei öffentliche Tabellen"),
    ("one public table", "eine öffentliche Tabelle"),
    ("two producers", "zwei Hersteller"),
    ("one producer", "ein Hersteller"),
    ("usual in new houses", "üblich im Neubau"),
    ("0.2 thick", "0,2 mm dick"),
    ("lime-cement mortar", "Kalkzementmörtel"),
    ("gypsum mortar", "Gipsmörtel"),
    ("cement mortar", "Zementmörtel"),
    ("lime mortar", "Kalkmörtel"),
    ("the middle", "die Mitte"),
    ("plain concrete", "unbewehrter Beton"),
    ("sand, gravel, chippings", "Sand, Kies, Splitt"),
    ("for a declared 0.038", "für den Nennwert 0,038"),
    ("by the group", "nach der Gruppe"),
    ("the same row", "dieselbe Zeile"),
    (
        "As solid structural timber C24",
        "Wie Konstruktionsvollholz C24",
    ),
    ("As mineral wool", "Wie Mineralwolle"),
    ("as concrete", "wie Beton"),
    ("as timber", "wie Holz"),
    ("mean density", "mittlere Rohdichte"),
    ("fifth percentile", "5-%-Quantil"),
    ("% moisture", "% Holzfeuchte"),
    ("at 12 to 15", "bei 12 bis 15"),
    ("at 18 degrees C", "bei 18 °C"),
    ("at 900", "bei 900"),
    ("at 700", "bei 700"),
    ("at least", "mindestens"),
    ("or more", "oder mehr"),
    ("in a wall", "in einer Wand"),
    ("between 500 and 700", "zwischen 500 und 700"),
    ("about", "etwa"),
    ("mean ", "Mittel "),
    ("approval", "Zulassung"),
    ("Polyethylene", "Polyethylen"),
    ("clause", "Abschnitt"),
    ("annex", "Anhang"),
    ("class", "Klasse"),
    ("table", "Tabelle"),
    ("row", "Zeile"),
    (" and ", " und "),
    (" to ", " bis "),
];

/// The German text of a source that ships; any other text stays as it is.
pub fn source_de(source: &str) -> String {
    if !own_rows().iter().any(|row| row.source == source) {
        return source.to_owned();
    }
    let text = PHRASES
        .iter()
        .fold(source.to_owned(), |text, (en, de)| text.replace(en, de));
    text.replace(" of ISO", " aus ISO").replace(" of ", " für ")
}

/// The text as the table keeps it: the English one of a source that ships.
pub fn kept(text: &str) -> String {
    let shipped = own_rows().iter().map(|row| row.source.as_str());
    let mut same = shipped.filter(|source| source_de(source) == text);
    same.next().unwrap_or(text).to_owned()
}
