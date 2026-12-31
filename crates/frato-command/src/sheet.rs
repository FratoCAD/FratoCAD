//! What a front end shows of the title block and of what stands in it.

use std::sync::Arc;

use crate::Message;

/// What the drawing says about its project.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectView {
    pub name: String,
    pub number: String,
    pub client: String,
    pub site: String,
    pub parcel: String,
    /// The author of the design.
    pub designer: String,
    /// Where north is: degrees clockwise from the top of a plan.
    pub north: Option<f64>,
    pub drawn_by: String,
    pub checked_by: String,
    pub remark: String,
    /// Heading and text of the lines of one's own.
    pub lines: Vec<[String; 2]>,
    /// The index of changes, the newest first.
    pub changes: Vec<ChangeView>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChangeView {
    pub index: String,
    /// As people of the language write it.
    pub date: String,
    pub text: String,
}

/// Everything that is the same on the sheets of a drawing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SheetView {
    pub project: ProjectView,
    pub firm: String,
    pub address: Vec<String>,
    /// The size of the logo in pixels, if there is one.
    pub logo: Option<[u32; 2]>,
    /// `none`, `left` or `top`.
    pub punch: &'static str,
    /// Whether every plan gets the form for a building permit.
    pub plans_for_permit: bool,
    /// The delivered blocks, then those of one's own.
    pub titles: Vec<TitleBlockView>,
    /// Every field that a block can have.
    pub fields: Vec<TitleFieldView>,
}

/// The sheets that have a form of their own in a title block.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TitleKind {
    /// The sheet of one part.
    #[default]
    Part,
    /// A plan for the workshop and the site.
    Plan,
    /// A plan for a building permit.
    Permit,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TitleBlockView {
    pub name: Message,
    pub is_own: bool,
    /// Whether the sheets get this one.
    pub is_used: bool,
    pub part: TitleFormView,
    pub plan: TitleFormView,
    pub permit: TitleFormView,
}

impl TitleBlockView {
    pub fn form(&self, kind: TitleKind) -> &TitleFormView {
        match kind {
            TitleKind::Part => &self.part,
            TitleKind::Plan => &self.plan,
            TitleKind::Permit => &self.permit,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TitleFormView {
    /// In millimetres.
    pub width: f64,
    pub rows: Vec<TitleRowView>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TitleRowView {
    pub height: f64,
    pub large: bool,
    /// Stands left of the others where the paper is wide enough.
    pub beside: bool,
    /// The keys of the fields in every place from the top, `site/parcel`, with its share of the width.
    pub cells: Vec<(String, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TitleFieldView {
    pub key: String,
    pub label: Message,
    pub on_parts: bool,
    pub on_plans: bool,
    pub on_permits: bool,
    /// Its part of the height where several fields stand one below the other.
    pub levels: f64,
}

/// A piece of a sheet, in millimetres from its lower left corner.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SheetPicture {
    pub size: [f64; 2],
    /// The width of each line and its points.
    pub lines: Vec<(f64, Vec<[f64; 2]>)>,
    pub texts: Vec<SheetText>,
    pub images: Vec<SheetImage>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SheetText {
    /// The start of the base line.
    pub at: [f64; 2],
    /// Of a capital letter.
    pub height: f64,
    pub width: f64,
    pub is_bold: bool,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SheetImage {
    pub at: [f64; 2],
    pub size: [f64; 2],
    pub pixels: [u32; 2],
    /// Red, green, blue and how solid, row by row from the top.
    pub rgba: Arc<[u8]>,
}
