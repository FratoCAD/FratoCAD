use std::collections::{BTreeMap, BTreeSet};

use frato_io_dxf::Note;

/// Something that the drawing does not show as cadwork does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum What {
    Picture,
    TextBox,
    Hidden,
    EmptyFrame,
    Unreadable,
    DimensionKind,
    DimensionEnds,
    TextCut,
    Curve,
}

/// Counts it, so that one note says it once.
#[derive(Debug, Default)]
pub(crate) struct LeftOut {
    counts: BTreeMap<What, usize>,
    colors: BTreeSet<i32>,
    colored: usize,
}

impl LeftOut {
    pub(crate) fn add(&mut self, what: What, count: usize) {
        if count > 0 {
            *self.counts.entry(what).or_default() += count;
        }
    }

    pub(crate) fn unknown_color(&mut self, number: i32) {
        self.colors.insert(number);
        self.colored += 1;
    }

    pub(crate) fn into_notes(self) -> Vec<Note> {
        let mut notes: Vec<Note> = self
            .counts
            .into_iter()
            .map(|(what, n)| note(what, n))
            .collect();
        if !self.colors.is_empty() {
            const SHOWN: usize = 12;
            let mut numbers: Vec<String> = self
                .colors
                .iter()
                .take(SHOWN)
                .map(ToString::to_string)
                .collect();
            if self.colors.len() > SHOWN {
                numbers.push("...".into());
            }
            let (n, numbers) = (self.colored, numbers.join(", "));
            notes.push(Note::new(
                format!(
                    "{n} element(s) have a cadwork colour that FratoCAD does not know; they are \
                     shown without colour (colour numbers {numbers})."
                ),
                format!(
                    "{n} Element(e) haben eine cadwork-Farbe, die FratoCAD nicht kennt; sie sind \
                     ohne Farbe dargestellt (Farbnummern {numbers})."
                ),
            ));
        }
        notes
    }
}

fn note(what: What, n: usize) -> Note {
    let (en, de) = match what {
        What::Picture => ("picture(s) were left out.", "Bild(er) wurden weggelassen."),
        What::TextBox => (
            "text box(es) were left out.",
            "Textfeld(er) wurden weggelassen.",
        ),
        What::Hidden => (
            "element(s) that cadwork does not draw were left out, such as the frame of the print \
             page.",
            "Element(e), die cadwork nicht zeichnet, wurden weggelassen, zum Beispiel der Rahmen \
             der Druckseite.",
        ),
        What::EmptyFrame => (
            "text frame(s) without a text were left out.",
            "Textrahmen ohne Text wurden weggelassen.",
        ),
        What::Unreadable => (
            "element(s) have unreadable points and were left out.",
            "Element(e) haben unlesbare Punkte und wurden weggelassen.",
        ),
        What::DimensionKind => (
            "dimension(s) of an unknown kind show only their text.",
            "Bemaßung(en) unbekannter Art zeigen nur ihren Text.",
        ),
        What::DimensionEnds => (
            "dimension(s) are drawn without the marks at their ends.",
            "Bemaßung(en) sind ohne die Zeichen an ihren Enden dargestellt.",
        ),
        What::TextCut => (
            "text(s) were too long and were cut.",
            "Text(e) waren zu lang und wurden gekürzt.",
        ),
        What::Curve => (
            "piece(s) of a line have an unknown shape and are drawn straight.",
            "Linienstück(e) haben eine unbekannte Form und sind gerade gezeichnet.",
        ),
    };
    Note::new(format!("{n} {en}"), format!("{n} {de}"))
}
