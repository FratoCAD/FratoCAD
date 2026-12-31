use skrifa::instance::{Location, Size};
use skrifa::raw::TableProvider;
use skrifa::{FontRef, MetadataProvider};

use crate::error::{DrawingError, Result};
use crate::sheet::Language;

/// IBM Plex Sans, the typeface of the application (SIL Open Font License, licence beside the file).
pub(crate) const TYPEFACE: &[u8] =
    include_bytes!("../../frato-ui/assets/fonts/IBMPlexSans-Variable.ttf");

/// The weights used on a sheet.
pub(crate) const REGULAR: f32 = 400.0;
pub(crate) const BOLD: f32 = 600.0;

/// Height of a capital letter as a share of the type size.
pub(crate) const CAPITAL: f64 = 0.698;

/// No text on a sheet gets longer than this many characters before it is fitted to its cell.
pub(crate) const LONGEST: usize = 200;
/// A remark has several lines instead, but not more characters than this.
const LONGEST_REMARK: usize = 1000;

/// Glyphs and widths of the typeface in one weight.
pub(crate) struct Face<'a> {
    font: FontRef<'a>,
    location: Location,
    units: f64,
}

impl Face<'_> {
    fn new(weight: f32) -> Result<Self> {
        let failed = |error: skrifa::raw::ReadError| DrawingError::Typeface(error.to_string());
        let font = FontRef::new(TYPEFACE).map_err(failed)?;
        let units = f64::from(font.head().map_err(failed)?.units_per_em());
        let location = font.axes().location([("wght", weight)]);
        Ok(Self {
            font,
            location,
            units,
        })
    }

    /// The glyph of a character and its width as a share of the type size. A character the
    /// typeface lacks gets the empty box.
    pub(crate) fn glyph(&self, letter: char) -> (u16, f64) {
        let glyph = self.font.charmap().map(letter).unwrap_or_default();
        let width = self
            .font
            .glyph_metrics(Size::unscaled(), &self.location)
            .advance_width(glyph)
            .unwrap_or_default();
        (
            u16::try_from(glyph.to_u32()).unwrap_or_default(),
            f64::from(width) / self.units,
        )
    }

    fn width(&self, text: &str, height: f64) -> f64 {
        text.chars().map(|c| self.glyph(c).1).sum::<f64>() * height / CAPITAL
    }
}

pub(crate) struct Faces {
    pub(crate) regular: Face<'static>,
    pub(crate) bold: Face<'static>,
}

impl Faces {
    pub(crate) fn load() -> Result<Self> {
        Ok(Self {
            regular: Face::new(REGULAR)?,
            bold: Face::new(BOLD)?,
        })
    }

    pub(crate) fn face(&self, bold: bool) -> &Face<'static> {
        if bold { &self.bold } else { &self.regular }
    }

    pub(crate) fn width(&self, text: &str, height: f64, bold: bool) -> f64 {
        self.face(bold).width(text, height)
    }

    /// The text, cut with an ellipsis if it is longer than `width`.
    pub(crate) fn fit(&self, text: &str, height: f64, bold: bool, width: f64) -> String {
        let text = clean(text);
        if self.width(&text, height, bold) <= width {
            return text;
        }
        self.cut(&text, height, bold, width)
    }

    /// The text with an ellipsis behind as much of it as has room.
    pub(crate) fn cut(&self, text: &str, height: f64, bold: bool, width: f64) -> String {
        let mut kept = String::new();
        let mut used = self.width("…", height, bold);
        for letter in text.chars() {
            used += self.face(bold).glyph(letter).1 * height / CAPITAL;
            if used > width {
                break;
            }
            kept.push(letter);
        }
        format!("{}…", kept.trim_end())
    }

    /// The text in lines of this width, broken after spaces, hyphens and slashes. A bare number stays with the word
    /// before it, so ranges like "Geschoss 1 bis 4" do not break before their last number, and "3 × 4000,0" is one word. A word that is longer than a
    /// line gives `None`, unless words may be broken `anywhere`.
    pub(crate) fn broken(
        &self,
        text: &str,
        height: f64,
        bold: bool,
        width: f64,
        anywhere: bool,
    ) -> Option<Vec<String>> {
        let fits = |text: &str| self.width(text.trim_end(), height, bold) <= width;
        let is_number = |word: &str| {
            let core = word.trim_end_matches([' ', ',', '.', ';', ':', ')']);
            !core.is_empty() && core.chars().all(|c| c.is_ascii_digit())
        };
        let mut pieces: Vec<String> = Vec::new();
        for word in text.split_inclusive([' ', '-', '/']) {
            let glues = pieces.last().is_some_and(|prev| {
                let is_after_number = is_number(word)
                    && prev.ends_with(' ')
                    && !prev.trim_end().ends_with([',', ';', ':']);
                // "3 × 4000,0" stays together.
                is_after_number || word.trim_end() == "×" || prev.ends_with("× ")
            });
            if glues && let Some(prev) = pieces.last_mut() {
                prev.push_str(word);
            } else {
                pieces.push(word.to_owned());
            }
        }
        let mut lines: Vec<String> = Vec::new();
        let mut line = String::new();
        for word in &pieces {
            if fits(&format!("{line}{word}")) {
                line.push_str(word);
                continue;
            }
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line).trim_end().to_owned());
            }
            if fits(word) {
                line.push_str(word);
                continue;
            }
            if !anywhere {
                return None;
            }
            for letter in word.chars() {
                if !line.is_empty() && !fits(&format!("{line}{letter}")) {
                    lines.push(std::mem::take(&mut line));
                }
                line.push(letter);
            }
        }
        if !line.trim_end().is_empty() {
            lines.push(line.trim_end().to_owned());
        }
        Some(lines)
    }

    /// The whole text in lines no longer than `width`, broken between words.
    pub(crate) fn wrap(&self, text: &str, height: f64, width: f64) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for word in clean_up_to(text, LONGEST_REMARK).split(' ') {
            if let Some(line) = lines.last_mut() {
                let longer = format!("{line} {word}");
                if self.width(&longer, height, false) <= width {
                    *line = longer;
                    continue;
                }
            }
            lines.push(self.fit(word, height, false, width));
        }
        lines
    }
}

/// One line without control characters.
pub(crate) fn clean(text: &str) -> String {
    clean_up_to(text, LONGEST)
}

fn clean_up_to(text: &str, longest: usize) -> String {
    let line: String = text
        .chars()
        .take(longest)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A number with at most `places` decimals and no trailing zeros.
pub(crate) fn number(value: f64, places: usize, language: Language) -> String {
    let mut text = format!("{value:.places$}");
    if text.contains('.') {
        text.truncate(text.trim_end_matches('0').trim_end_matches('.').len());
    }
    if text == "-0" {
        text = "0".into();
    }
    match language {
        Language::German => text.replace('.', ","),
        Language::English => text,
    }
}

/// The length of a finished part, never shorter than it is: up to the next tenth, but for the rounding of its solid.
pub(crate) fn whole_length(value: f64, language: Language) -> String {
    number(((value - 1e-3) * 10.0).ceil() / 10.0, 1, language)
}

macro_rules! words {
    ($($name:ident: $en:literal, $de:literal;)*) => {
        /// The fixed words of a sheet in one language.
        pub(crate) struct Words {
            $(pub(crate) $name: &'static str,)*
        }

        impl Words {
            pub(crate) fn of(language: Language) -> Self {
                match language {
                    Language::English => Self { $($name: $en,)* },
                    Language::German => Self { $($name: $de,)* },
                }
            }
        }
    };
}

words! {
    front: "Front", "Vorderseite";
    top: "Top", "Oberseite";
    back: "Back", "Rückseite";
    bottom: "Underside", "Unterseite";
    face: "Face", "Fläche";
    reverse: "Reverse", "Gegenseite";
    edge: "Edge", "Kante";
    far_edge: "Far edge", "Gegenkante";
    left_end: "Left end", "Linkes Ende";
    right_end: "Right end", "Rechtes Ende";
    picture: "Overview, not to scale", "Übersicht, nicht maßstäblich";
    same_as: "as", "wie";
    through: "through", "durch";
    deep: "deep", "tief";
    and: "and", "und";
    ends: "ends", "Enden";
    level_floor: "{rest}, {length} long at the bottom", "{rest}, unten {length} lang";
    every: "every", "alle";
    at_most: "max.", "max.";
    depth_unknown: "meets another recess, depth not certain", "trifft eine andere Ausnehmung, Tiefe nicht sicher";
    up_to: "to", "bis";
    ground: "bottom", "Grund";
    at_left: "left", "links";
    at_right: "right", "rechts";
    at_foot: "lower", "unten";
    at_head: "upper", "oben";
    deepest: "greatest depth", "größte Tiefe";
    remains: "wood left", "verbleibendes Holz";
    to_surface: "to face", "zur Fläche";
    number: "No.", "Nr.";
    name: "Part", "Bauteil";
    count: "Quantity", "Stück";
    material: "Material", "Material";
    section: "Section", "Querschnitt";
    thickness: "Thickness", "Dicke";
    length: "Length", "Länge";
    size: "Blank size", "Rohmaß";
    volume: "Volume, each", "Volumen je Stück";
    weight: "Weight, each", "Gewicht je Stück";
    group: "Group", "Gruppe";
    comment: "Remark", "Bemerkung";
    project: "Project", "Projekt";
    file: "File", "Datei";
    date: "Date", "Datum";
    scale: "Scale", "Maßstab";
    shortened: "shortened", "gekürzt";
    state: "State", "Stand";
    project_number: "Project no.", "Projekt-Nr.";
    client: "Client", "Auftraggeber";
    site: "Building site", "Bauort";
    parcel: "Parcel", "Flurstück";
    designer: "Author of the design", "Entwurfsverfasser";
    building_project: "Building project", "Bauvorhaben";
    builder: "Client", "Bauherr";
    plot: "Building site", "Baugrundstück";
    content: "Content of the plan", "Planinhalt";
    sheet_number: "Sheet no.", "Blatt-Nr.";
    of: "of", "von";
    client_signature: "Signature of the client", "Unterschrift Bauherr";
    designer_signature: "Signature of the author", "Unterschrift Entwurfsverfasser";
    example_content: "South elevation", "Ansicht Süd";
    drawn_by: "Drawn by", "Gezeichnet";
    checked_by: "Checked by", "Geprüft";
    project_remark: "Remark on the project", "Bemerkung zum Projekt";
    index: "Index", "Index";
    index_date: "Index of", "Index vom";
    change: "Change", "Änderung";
    older: "older", "ältere";
    example_part: "Rafter", "Sparren";
    example_plan: "Outer wall south", "Außenwand Süd";
    example_group: "Ground floor", "Erdgeschoss";
    example_volume: "0.078 m³", "0,078 m³";
    view_front: "Front view", "Ansicht von vorn";
    view_back: "Rear view", "Ansicht von hinten";
    view_left: "View from the left", "Ansicht von links";
    view_right: "View from the right", "Ansicht von rechts";
    view_top: "Top view", "Draufsicht";
    view_bottom: "View from below", "Ansicht von unten";
    view_isometric: "Isometric view", "Isometrie";
    view_free: "View", "Ansicht";
    section_view: "Section", "Schnitt";
    detail: "Detail", "Detail";
    plan: "Drawing", "Zeichnung";
    parts: "Parts", "Teile";
    whole_size: "Overall size", "Gesamtmaß";
    timber_size: "Size without layers", "Maß ohne Schichten";
    layer_size: "Size of these layers", "Maß dieser Schichten";
    remark: "Remark", "Bemerkung";
    part_list: "part list", "Stückliste";
    whole_weight: "Total weight", "Gesamtgewicht";
    drawn_weight: "Weight drawn / in all", "Gewicht gezeichnet / gesamt";
    paper: "Sheet", "Blatt";
    upright: "upright", "hoch";
    measures: "Dimensions", "Maße";
    on_axes: "in mm, widths to the axes, heights to the faces", "in mm, Breiten auf Achse, Höhen auf Kante";
    on_faces: "in mm, to the faces", "in mm, auf Kante";
    in_mm: "in mm", "in mm";
    in_metres: "in m, below 1 m in cm", "in m, unter 1 m in cm";
    more_rows: "more rows, see the part list", "weitere Zeilen, siehe Stückliste";
    existing: "existing", "Bestand";
    demolished: "demolished", "Abbruch";
    bought: "bought in", "zugekauft";
    also: "Also", "Dazu";
    rows_elsewhere: "rows, see the part list", "Zeilen, siehe Stückliste";
    placeless: "Single parts without a dimension", "Einzelne Teile ohne Maß";
    view_askew: "timber stands askew, lengths shortened", "Holz steht schräg, Längen verkürzt";
    askew: "Distances along timbers that stand askew are shortened", "Abstände längs schräg stehender Hölzer sind verkürzt";
    no_room: "dimensions or numbers without room", "Maße oder Nummern ohne Platz";
    without_room: "without room", "ohne Platz";
    unlabelled: "Fasteners without a label", "Verbindungsmittel ohne Beschriftung";
    level_marks: "level marks in m", "Höhenkoten in m";
    larger_sheet: "use a larger sheet", "größeres Blatt wählen";
    larger_scale: "use a larger scale", "größeren Maßstab wählen";
    further: "more", "weitere";
    short_number: "No.", "Nr.";
    one_dimension: "dimension", "Maß";
    covered: "covered", "verdeckt";
    omitted: "dimensions without room, use a larger sheet", "Maße ohne Platz, größeres Blatt wählen";
}
