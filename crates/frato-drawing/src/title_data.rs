//! What a title block is made of: its fields in rows as data, and what the project and the firm put into them.
//! Specification: `docs/specs/part-sheets.md`, "Title block".

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::logo::Logo;
use crate::sheet::Language;

/// Lines of one's own in a project.
pub const MAX_OWN_LINES: usize = 6;
/// Limits of a title block: rows, fields in a row, its width, and the height of all rows but the table of changes in
/// millimetres.
pub const MAX_TITLE_ROWS: usize = 20;
pub const MAX_TITLE_CELLS: usize = 8;
pub const TITLE_WIDTH: std::ops::RangeInclusive<f64> = 90.0..=190.0;
pub const MAX_TITLE_HEIGHT: f64 = 100.0;
/// The height of a row, and the least one of a row with large letters.
pub const TITLE_ROW: std::ops::RangeInclusive<f64> = 6.0..=30.0;
pub const LEAST_LARGE_ROW: f64 = 9.0;
/// Most fields one below the other in one place of a row.
pub const MAX_TITLE_STACK: usize = 4;
/// The width of the forms for a building permit that come with the program: an upright A4 with holes has no more.
const PERMIT_WIDTH: f64 = 180.0;
/// Longest key of a field that this version does not know.
const LONGEST_KEY: usize = 40;

/// The sheets that have a title block of their own kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TitleKind {
    /// The sheet of one part.
    #[default]
    Part,
    /// A plan for the workshop and the site.
    Plan,
    /// A plan that goes to the authority.
    Permit,
}

impl TitleKind {
    /// The least height of one field: under its heading there is room for a line in the smallest letters.
    pub fn least_height(self, large: bool) -> f64 {
        match (self, large) {
            (Self::Permit, false) => 8.0,
            (Self::Permit, true) => 10.0,
            (_, false) => *TITLE_ROW.start(),
            (_, true) => LEAST_LARGE_ROW,
        }
    }
}

/// Which sheets have a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum On {
    All,
    /// Parts and the plans of the workshop.
    Workshop,
    Parts,
    /// The plans of the workshop.
    Plans,
    Permit,
}

macro_rules! fields {
    ($($name:ident: $key:literal, $en:literal, $de:literal, $on:ident;)*) => {
        /// What a cell of a title block shows.
        #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(from = "String", into = "String")]
        pub enum TitleField {
            $($name,)*
            /// From a newer version: kept, but not drawn.
            Other(String),
        }

        impl TitleField {
            /// Every field this version knows.
            pub const ALL: &[Self] = &[$(Self::$name,)*];

            /// The name in files and commands.
            pub fn key(&self) -> &str {
                match self {
                    $(Self::$name => $key,)*
                    Self::Other(key) => key,
                }
            }

            /// What the field is called where a block is put together.
            pub fn label(&self, language: Language) -> &str {
                match (self, language) {
                    $((Self::$name, Language::English) => $en,
                    (Self::$name, Language::German) => $de,)*
                    (Self::Other(key), _) => key,
                }
            }

            /// The field with this key, or with this label in one of the languages, in small letters.
            pub(crate) fn of_word(word: &str) -> Option<Self> {
                let mut all = Self::ALL.iter();
                let own = all.find(|own| {
                    let labels = [Language::English, Language::German].map(|own_in| own.label(own_in));
                    own.key() == word || labels.iter().any(|label| label.to_lowercase() == word)
                });
                own.cloned()
            }

            fn on(&self) -> Option<On> {
                match self {
                    $(Self::$name => Some(On::$on),)*
                    Self::Other(_) => None,
                }
            }
        }

        impl From<String> for TitleField {
            fn from(key: String) -> Self {
                match key.as_str() {
                    $($key => Self::$name,)*
                    _ => Self::Other(key),
                }
            }
        }
    };
}

fields! {
    Number: "number", "Number", "Nummer", All;
    Name: "name", "Name", "Name", Workshop;
    Count: "count", "Quantity", "Stück", Workshop;
    Material: "material", "Material", "Material", Parts;
    Size: "size", "Size", "Abmessung", Workshop;
    Length: "length", "Length", "Länge", Parts;
    Group: "group", "Group", "Gruppe", Workshop;
    Volume: "volume", "Volume", "Volumen", Parts;
    Weight: "weight", "Weight", "Gewicht", Workshop;
    Remark: "remark", "Remark", "Bemerkung", Workshop;
    Measures: "measures", "Dimensions", "Maße", Plans;
    Paper: "paper", "Paper", "Papier", All;
    File: "file", "File", "Datei", All;
    Date: "date", "Date", "Datum", All;
    Scale: "scale", "Scale", "Maßstab", All;
    State: "state", "State", "Stand", Workshop;
    Project: "project", "Project", "Projekt", All;
    ProjectNumber: "project_number", "Project number", "Projektnummer", All;
    Client: "client", "Client", "Auftraggeber", All;
    Site: "site", "Building site", "Bauort", All;
    Parcel: "parcel", "Parcel", "Flurstück", All;
    Designer: "designer", "Author of the design", "Entwurfsverfasser", All;
    Content: "content", "Content of the plan", "Planinhalt", Permit;
    ClientSignature: "client_signature", "Signature of the client", "Unterschrift Bauherr", Permit;
    DesignerSignature: "designer_signature", "Signature of the author", "Unterschrift Entwurfsverfasser", Permit;
    DrawnBy: "drawn_by", "Drawn by", "Gezeichnet", All;
    CheckedBy: "checked_by", "Checked by", "Geprüft", All;
    ProjectRemark: "project_remark", "Remark on the project", "Bemerkung zum Projekt", All;
    Own1: "own1", "Own line 1", "Eigene Zeile 1", All;
    Own2: "own2", "Own line 2", "Eigene Zeile 2", All;
    Own3: "own3", "Own line 3", "Eigene Zeile 3", All;
    Own4: "own4", "Own line 4", "Eigene Zeile 4", All;
    Own5: "own5", "Own line 5", "Eigene Zeile 5", All;
    Own6: "own6", "Own line 6", "Eigene Zeile 6", All;
    Logo: "logo", "Logo", "Logo", All;
    Firm: "firm", "Firm", "Firma", All;
    Address: "address", "Address of the firm", "Anschrift der Firma", All;
    Index: "index", "Index", "Index", All;
    IndexDate: "index_date", "Date of the index", "Datum des Index", All;
    Change: "change", "Last change", "Letzte Änderung", All;
    Changes: "changes", "Table of changes", "Änderungstabelle", All;
}

impl From<TitleField> for String {
    fn from(field: TitleField) -> Self {
        field.key().to_owned()
    }
}

impl TitleField {
    /// Whether sheets of this kind have it.
    pub fn is_on(&self, kind: TitleKind) -> bool {
        match self.on() {
            Some(On::All) => true,
            Some(On::Workshop) => kind != TitleKind::Permit,
            Some(On::Parts) => kind == TitleKind::Part,
            Some(On::Plans) => kind == TitleKind::Plan,
            Some(On::Permit) => kind == TitleKind::Permit,
            None => false,
        }
    }

    /// Whether it says something about the sheet itself.
    fn is_of_sheet(&self) -> bool {
        matches!(
            self,
            Self::Number
                | Self::Name
                | Self::Content
                | Self::Count
                | Self::Material
                | Self::Size
                | Self::Length
                | Self::Group
                | Self::Volume
                | Self::Weight
                | Self::Remark
                | Self::Measures
                | Self::Paper
                | Self::File
                | Self::Date
                | Self::Scale
                | Self::State
                | Self::Project
        )
    }

    /// Whether a plan for a building permit has to say it, if its form has the field: it stays there when it is empty, and
    /// gives way to nothing.
    pub(crate) fn is_of_permit(&self) -> bool {
        matches!(
            self,
            Self::Number
                | Self::Content
                | Self::Date
                | Self::Scale
                | Self::Project
                | Self::Client
                | Self::Site
                | Self::Parcel
                | Self::Designer
                | Self::ClientSignature
                | Self::DesignerSignature
        )
    }

    /// Whether it is left out while it is empty, as what is about the project, the firm or the changes. Fields of the
    /// sheet itself stay, so that somebody can write into them, and on a plan for a permit what such a plan has to say.
    pub fn is_optional(&self, kind: TitleKind) -> bool {
        match kind {
            TitleKind::Permit => !self.is_of_permit(),
            TitleKind::Part | TitleKind::Plan => !self.is_of_sheet(),
        }
    }

    /// Its part of the height where several fields share one: an address has lines, and a logo is a picture.
    pub fn part_of_height(&self) -> f64 {
        match self {
            Self::Address | Self::Logo => 2.0,
            _ => 1.0,
        }
    }

    /// Which line of one's own it shows, from 0.
    pub(crate) fn own_line(&self) -> Option<usize> {
        let own = [
            Self::Own1,
            Self::Own2,
            Self::Own3,
            Self::Own4,
            Self::Own5,
            Self::Own6,
        ];
        own.iter().position(|own| own == self)
    }
}

/// A field with its share of the width of the row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TitleCell {
    pub field: TitleField,
    pub width: f64,
    /// Fields below it in the same place, which share the height of the row with it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub under: Vec<TitleField>,
}

impl TitleCell {
    /// All its fields from the top.
    pub fn fields(&self) -> impl Iterator<Item = &TitleField> {
        std::iter::once(&self.field).chain(&self.under)
    }

    /// How many fields of the usual height have to have room in it.
    pub fn levels(&self) -> f64 {
        self.fields().map(TitleField::part_of_height).sum()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TitleRow {
    /// In millimetres. A row with the table of changes is as high as the table.
    pub height: f64,
    /// Whether its values are large and bold.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub large: bool,
    /// Whether it stands in a column left of the other rows, if the paper is wide enough for that.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub beside: bool,
    pub cells: Vec<TitleCell>,
}

/// The block of one kind of sheet, its rows from the top.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TitleForm {
    /// In millimetres.
    pub width: f64,
    pub rows: Vec<TitleRow>,
}

/// A title block for the sheets of parts, one for plans and one for the plans of a building permit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TitleBlock {
    /// Empty for the one that comes with the program.
    pub name: String,
    pub part: TitleForm,
    pub plan: TitleForm,
    /// Blocks from before there was one get the delivered one.
    #[serde(default = "TitleForm::permit")]
    pub permit: TitleForm,
}

/// Why a title block cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TitleError {
    #[error("the block must be 90 to 190 mm wide")]
    Width,
    #[error("the block needs 1 to 20 rows with 1 to 8 fields each")]
    Count,
    #[error(
        "a row is 6 to 30 mm high, one with large letters at least 9, and all together at most 100"
    )]
    Height,
    #[error(
        "fields one below the other need 6 mm of height each, with large letters 9, and there can be 4 of them; for a building permit every field needs 8 mm, with large letters 10"
    )]
    Low,
    #[error("the share of a field is a number from 1 to 1000")]
    Share,
    #[error("the table of changes needs a row of its own and can be there once")]
    Table,
    #[error(
        "the block needs at least one field of the sheet itself, such as the number or the scale"
    )]
    Nothing,
    #[error(
        "a plan for a building permit has no fields of the workshop, such as the name, the remark, the dimensions or the state"
    )]
    Workshop,
}

impl TitleError {
    /// The same in German.
    pub fn german(self) -> &'static str {
        match self {
            Self::Width => "Das Schriftfeld muss 90 bis 190 mm breit sein",
            Self::Count => "Das Schriftfeld braucht 1 bis 20 Zeilen mit je 1 bis 8 Feldern",
            Self::Height => {
                "Eine Zeile ist 6 bis 30 mm hoch, eine mit großer Schrift mindestens 9, alle zusammen höchstens 100"
            }
            Self::Low => {
                "Felder untereinander brauchen je 6 mm Höhe, mit großer Schrift 9, und es können 4 sein; für den Bauantrag braucht jedes Feld 8 mm, mit großer Schrift 10"
            }
            Self::Share => "Der Anteil eines Feldes ist eine Zahl von 1 bis 1000",
            Self::Table => {
                "Die Änderungstabelle braucht eine Zeile für sich und kann nur einmal dastehen"
            }
            Self::Nothing => {
                "Das Schriftfeld braucht mindestens ein Feld des Blatts selbst, zum Beispiel Nummer oder Maßstab"
            }
            Self::Workshop => {
                "Ein Plan für den Bauantrag hat keine Felder der Werkstatt wie Name, Bemerkung, Maße oder Stand"
            }
        }
    }
}

/// Height, whether it has large letters, and in every place the fields from the top with the share of the width.
type Row<'a> = (f64, bool, &'a [(&'a [TitleField], f64)]);

impl TitleForm {
    /// Whether it can be drawn on sheets of this kind.
    pub fn check(&self, kind: TitleKind) -> Result<(), TitleError> {
        if !TITLE_WIDTH.contains(&self.width) {
            return Err(TitleError::Width);
        }
        if !(1..=MAX_TITLE_ROWS).contains(&self.rows.len()) {
            return Err(TitleError::Count);
        }
        let (mut whole, mut tables) = (0.0, 0);
        for row in &self.rows {
            if !(1..=MAX_TITLE_CELLS).contains(&row.cells.len()) {
                return Err(TitleError::Count);
            }
            if !TITLE_ROW.contains(&row.height) || row.large && row.height < LEAST_LARGE_ROW {
                return Err(TitleError::Height);
            }
            // The table is as high as the changes need, whatever its row says.
            let mut fields = row.cells.iter().flat_map(TitleCell::fields);
            let is_table = fields.any(|field| *field == TitleField::Changes);
            if is_table {
                tables += 1;
            } else {
                whole += row.height;
            }
            for cell in &row.cells {
                let is_long = |field: &TitleField| field.key().chars().count() > LONGEST_KEY;
                if !(1.0..=1000.0).contains(&cell.width) || cell.fields().any(is_long) {
                    return Err(TitleError::Share);
                }
                let is_one = cell.under.is_empty();
                let unit = if is_one {
                    row.height
                } else {
                    row.height / cell.levels()
                };
                let is_low = unit < kind.least_height(row.large) - 1e-9 && !is_table;
                if is_low || cell.under.len() >= MAX_TITLE_STACK {
                    return Err(TitleError::Low);
                }
            }
            let is_shared =
                row.cells.len() > 1 || row.cells.iter().any(|own| !own.under.is_empty());
            if is_table && (is_shared || tables > 1) {
                return Err(TitleError::Table);
            }
        }
        if whole > MAX_TITLE_HEIGHT {
            return Err(TitleError::Height);
        }
        let cells = || self.rows.iter().flat_map(|row| &row.cells);
        let fields = || cells().flat_map(TitleCell::fields);
        // An authority would never see them. Those of a newer version may stay.
        let is_foreign =
            |field: &TitleField| !field.is_on(kind) && !matches!(field, TitleField::Other(_));
        if kind == TitleKind::Permit && fields().any(is_foreign) {
            return Err(TitleError::Workshop);
        }
        // One that is always there, or the whole block could be missing.
        let stays = |field: &TitleField| field.is_of_sheet() && !field.is_optional(kind);
        if !fields().any(|field| field.is_on(kind) && stays(field)) {
            return Err(TitleError::Nothing);
        }
        Ok(())
    }

    fn of(width: f64, rows: &[Row<'_>]) -> Self {
        let cell = |(fields, width): &(&[TitleField], f64)| {
            let (first, under) = fields.split_first()?;
            Some(TitleCell {
                field: first.clone(),
                width: *width,
                under: under.to_vec(),
            })
        };
        let rows = rows.iter().map(|(height, large, cells)| TitleRow {
            height: *height,
            large: *large,
            beside: false,
            cells: cells.iter().filter_map(cell).collect(),
        });
        Self {
            width,
            rows: rows.collect(),
        }
    }

    /// The foot of a plan for a building permit that comes with the program.
    pub fn permit() -> Self {
        use TitleField as F;
        Self::of(
            PERMIT_WIDTH,
            &[
                (10.0, false, &[(&[F::Changes], 100.0)]),
                (
                    16.0,
                    true,
                    &[
                        (&[F::Project], 46.0),
                        (&[F::Content], 36.0),
                        (&[F::Number], 18.0),
                    ],
                ),
                (
                    20.0,
                    false,
                    &[
                        (&[F::Site, F::Parcel], 42.0),
                        (&[F::Client, F::Designer], 40.0),
                        (&[F::Scale, F::Date], 18.0),
                    ],
                ),
                (
                    24.0,
                    false,
                    &[
                        (&[F::Logo], 14.0),
                        (&[F::Firm, F::Address], 28.0),
                        (&[F::ClientSignature], 29.0),
                        (&[F::DesignerSignature], 29.0),
                    ],
                ),
            ],
        )
    }

    /// The other one that comes with the program: a low, wide strip.
    pub fn permit_strip() -> Self {
        use TitleField as F;
        Self::of(
            PERMIT_WIDTH,
            &[(
                30.0,
                false,
                &[
                    (&[F::Logo], 13.0),
                    (&[F::Firm, F::Address], 27.0),
                    (&[F::Project, F::Content, F::Site], 44.0),
                    (&[F::Scale, F::Date], 16.0),
                ],
            )],
        )
    }
}

impl TitleBlock {
    pub fn check(&self) -> Result<(), TitleError> {
        self.part.check(TitleKind::Part)?;
        self.plan.check(TitleKind::Plan)?;
        self.permit.check(TitleKind::Permit)
    }

    pub fn form(&self, kind: TitleKind) -> &TitleForm {
        match kind {
            TitleKind::Part => &self.part,
            TitleKind::Plan => &self.plan,
            TitleKind::Permit => &self.permit,
        }
    }

    pub fn form_mut(&mut self, kind: TitleKind) -> &mut TitleForm {
        match kind {
            TitleKind::Part => &mut self.part,
            TitleKind::Plan => &mut self.plan,
            TitleKind::Permit => &mut self.permit,
        }
    }
}

impl Default for TitleBlock {
    /// The one that comes with the program.
    fn default() -> Self {
        use TitleField as F;
        let row = |height: f64, cells: &[(F, f64)]| TitleRow {
            height,
            large: height > 10.0 && height < 12.0,
            beside: false,
            cells: (cells.iter())
                .map(|(field, width)| TitleCell {
                    field: field.clone(),
                    width: *width,
                    under: Vec::new(),
                })
                .collect(),
        };
        let beside = |height: f64, cells: &[(F, f64)]| TitleRow {
            beside: true,
            ..row(height, cells)
        };
        let head = [(F::Number, 18.0), (F::Name, 66.0), (F::Count, 16.0)];
        let firm = [(F::Logo, 24.0), (F::Firm, 40.0), (F::Address, 36.0)];
        let part = vec![
            beside(14.0, &firm),
            row(11.0, &head),
            row(
                7.0,
                &[(F::Material, 40.0), (F::Size, 32.0), (F::Length, 28.0)],
            ),
            row(
                7.0,
                &[(F::Group, 40.0), (F::Volume, 32.0), (F::Weight, 28.0)],
            ),
            row(7.0, &[(F::Remark, 100.0)]),
            row(7.0, &[(F::Project, 50.0), (F::File, 50.0)]),
            beside(
                7.0,
                &[
                    (F::ProjectNumber, 22.0),
                    (F::Client, 44.0),
                    (F::DrawnBy, 34.0),
                ],
            ),
            beside(
                7.0,
                &[(F::Index, 14.0), (F::IndexDate, 22.0), (F::Change, 64.0)],
            ),
            row(7.0, &[(F::Date, 40.0), (F::Scale, 32.0), (F::State, 28.0)]),
        ];
        let plan = vec![
            beside(7.0, &[(F::Changes, 100.0)]),
            beside(14.0, &firm),
            row(11.0, &head),
            row(7.0, &[(F::Group, 36.0), (F::Size, 36.0), (F::Weight, 28.0)]),
            row(7.0, &[(F::Paper, 36.0), (F::Measures, 64.0)]),
            row(7.0, &[(F::Remark, 100.0)]),
            row(7.0, &[(F::Project, 50.0), (F::File, 50.0)]),
            row(
                7.0,
                &[(F::ProjectNumber, 22.0), (F::Client, 39.0), (F::Site, 39.0)],
            ),
            beside(
                7.0,
                &[
                    (F::DrawnBy, 30.0),
                    (F::CheckedBy, 30.0),
                    (F::ProjectRemark, 40.0),
                ],
            ),
            beside(7.0, &[(F::Own1, 1.0), (F::Own2, 1.0), (F::Own3, 1.0)]),
            beside(7.0, &[(F::Own4, 1.0), (F::Own5, 1.0), (F::Own6, 1.0)]),
            row(
                7.0,
                &[
                    (F::Date, 40.0),
                    (F::Scale, 32.0),
                    (F::Index, 14.0),
                    (F::State, 28.0),
                ],
            ),
        ];
        let form = |rows| TitleForm { width: 138.0, rows };
        Self {
            name: String::new(),
            part: form(part),
            plan: form(plan),
            permit: TitleForm::permit(),
        }
    }
}

/// What the drawing says about its project; what stands for the name stands in
/// [`SheetSettings::project`](crate::SheetSettings::project).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectText {
    /// The name as somebody entered it, empty if nobody did. Only the foot for a building permit asks for it.
    pub name: String,
    pub number: String,
    pub client: String,
    pub site: String,
    pub parcel: String,
    /// The author of the design.
    pub designer: String,
    pub drawn_by: String,
    pub checked_by: String,
    pub remark: String,
    /// Heading and text of the lines of one's own.
    pub own: Vec<[String; 2]>,
}

/// Who draws.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Firm {
    pub name: String,
    pub address: Vec<String>,
    pub logo: Option<Arc<Logo>>,
}

/// One entry of the index of changes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    /// A, B, C or 1, 2, 3.
    pub index: String,
    /// The date as it is to appear.
    pub date: String,
    pub text: String,
}

/// Where a sheet is punched for a folder, and keeps 20 mm free for it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Punch {
    #[default]
    None,
    Left,
    Top,
}
