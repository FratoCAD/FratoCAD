use std::collections::BTreeMap;

/// A text for the user in both languages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub en: String,
    pub de: String,
}

impl Note {
    pub fn new(en: impl Into<String>, de: impl Into<String>) -> Self {
        Self {
            en: en.into(),
            de: de.into(),
        }
    }
}

/// Why elements were left out or changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Why {
    Unsupported,
    PaperSpace,
    Hidden,
    Invalid,
    Degenerate,
    Mesh,
    MissingBlock,
    CyclicBlock,
    TooDeep,
    SplineFallback,
    TextCut,
    XRef,
    ArcsStraightened,
    DimensionWithoutDrawing,
    EdgeWithoutNumbers,
    EdgeWithoutDirection,
}

/// Counts what was left out, by kind and reason, so that one note says it once.
#[derive(Debug, Default)]
pub(crate) struct Skips {
    map: BTreeMap<(Why, String), usize>,
}

impl Skips {
    pub(crate) fn add(&mut self, why: Why, kind: &str) {
        self.add_n(why, kind, 1);
    }

    pub(crate) fn add_n(&mut self, why: Why, kind: &str, n: usize) {
        if n == 0 {
            return;
        }
        let slot = self.map.entry((why, kind.to_owned())).or_insert(0);
        *slot = slot.saturating_add(n);
    }

    pub(crate) fn into_notes(self) -> Vec<Note> {
        self.map
            .into_iter()
            .map(|((why, kind), n)| note(why, &kind, n))
            .collect()
    }
}

/// The word for [`crate::Shape::kind`]; the names of the file format stay as they are.
fn german(kind: &str) -> &str {
    match kind {
        "line" => "Linie",
        "polyline" => "Polylinie",
        "arc" => "Bogen",
        "circle" => "Kreis",
        "spline" => "Kurve",
        "point" => "Punkt",
        "hatch" => "Schraffur",
        other => other,
    }
}

fn note(why: Why, kind: &str, n: usize) -> Note {
    let (en, de) = match why {
        Why::Unsupported => (
            format!("{n} element(s) of type {kind} are not supported and were left out."),
            format!(
                "{n} Element(e) vom Typ {kind} werden nicht unterstützt und wurden weggelassen."
            ),
        ),
        Why::PaperSpace => (
            format!(
                "{n} {kind} element(s) lie on the paper layouts (sheets) and were left out; only the model is read."
            ),
            format!(
                "{n} {kind}-Element(e) liegen auf den Layouts (Blättern) und wurden weggelassen; gelesen wird nur das Modell."
            ),
        ),
        Why::Hidden => (
            format!("{n} {kind} element(s) are marked invisible in the file and were left out."),
            format!(
                "{n} {kind}-Element(e) sind in der Datei unsichtbar geschaltet und wurden weggelassen."
            ),
        ),
        Why::Invalid => (
            format!("{n} {kind} element(s) have unreadable numbers and were left out."),
            format!("{n} {kind}-Element(e) haben unlesbare Zahlen und wurden weggelassen."),
        ),
        Why::Degenerate => (
            format!(
                "{n} {kind} element(s) have no size (or collapsed by scaling) and were left out."
            ),
            format!(
                "{n} Element(e) ({}) haben keine Größe (oder wurden durch Skalieren flach) und wurden weggelassen.",
                german(kind)
            ),
        ),
        Why::Mesh => (
            format!("{n} mesh(es) ({kind}) were left out; only lines, arcs and the like are read."),
            format!(
                "{n} Netz(e) ({kind}) wurden weggelassen; gelesen werden nur Linien, Bögen und Ähnliches."
            ),
        ),
        Why::MissingBlock => (
            format!("{n} insertion(s) refer to the missing block {kind} and were left out."),
            format!(
                "{n} Einfügung(en) verweisen auf den fehlenden Block {kind} und wurden weggelassen."
            ),
        ),
        Why::CyclicBlock => (
            format!("{n} insertion(s) of block {kind} contain themselves and were left out."),
            format!(
                "{n} Einfügung(en) des Blocks {kind} enthalten sich selbst und wurden weggelassen."
            ),
        ),
        Why::TooDeep => (
            format!("{n} insertion(s) of block {kind} are nested too deeply and were left out."),
            format!(
                "{n} Einfügung(en) des Blocks {kind} sind zu tief verschachtelt und wurden weggelassen."
            ),
        ),
        Why::SplineFallback => (
            format!(
                "{n} spline(s) were damaged and are drawn through their fit or control points instead."
            ),
            format!(
                "{n} Spline(s) waren beschädigt und laufen stattdessen durch ihre Stütz- oder Kontrollpunkte."
            ),
        ),
        Why::TextCut => (
            format!("{n} text(s) were too long and were cut."),
            format!("{n} Text(e) waren zu lang und wurden gekürzt."),
        ),
        Why::XRef => (
            format!(
                "{n} insertion(s) of the external reference {kind} were left out; the referenced file is not read."
            ),
            format!(
                "{n} Einfügung(en) der externen Referenz {kind} wurden weggelassen; die verknüpfte Datei wird nicht gelesen."
            ),
        ),
        Why::ArcsStraightened => (
            format!(
                "{n} polyline(s) with arcs were stretched unevenly by a block and are drawn with short straight pieces."
            ),
            format!(
                "{n} Polylinie(n) mit Bögen wurden durch einen Block ungleich gestreckt und bestehen jetzt aus kurzen Geradenstücken."
            ),
        ),
        Why::DimensionWithoutDrawing => (
            format!("{n} dimension(s) carry no drawing of their own and were left out."),
            format!("{n} Bemaßung(en) bringen keine eigene Zeichnung mit und wurden weggelassen."),
        ),
        Why::EdgeWithoutNumbers => (
            format!("{n} edge(s) of hatches lack numbers in the file and were left out."),
            format!(
                "Bei {n} Kante(n) von Schraffuren fehlen Zahlen in der Datei; sie wurden weggelassen."
            ),
        ),
        Why::EdgeWithoutDirection => (
            format!(
                "{n} arc(s) at the edge of hatches do not say in the file which way they run. They are drawn counterclockwise; compare them with the original."
            ),
            format!(
                "Bei {n} Bogen/Bögen am Rand von Schraffuren fehlt in der Datei die Drehrichtung. Gezeichnet sind sie gegen den Uhrzeigersinn; bitte mit dem Original vergleichen."
            ),
        ),
    };
    Note { en, de }
}
