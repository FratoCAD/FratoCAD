//! A title block on its own, to be looked at while somebody puts it together.

use frato_geom::DVec2;

use crate::canvas::Canvas;
use crate::error::Result;
use crate::layout::SheetSettings;
use crate::sheet::Sheet;
use crate::title::Block;
use crate::title_data::{TitleField, TitleKind};
use crate::words::{Faces, Words};

/// Draws the block of one kind of sheet, as large as it is on the sheet. What the settings leave open
/// is missing here as it is there; the fields of the sheet itself show an example.
pub fn title_picture(settings: &SheetSettings, kind: TitleKind) -> Result<Sheet> {
    let form = settings.title.form(kind);
    form.check(kind)?;
    let faces = Faces::load()?;
    let words = Words::of(settings.language);
    let block = Block::new(form, settings, kind);
    let size = DVec2::new(block.width(), block.height());
    let sheet = Sheet::blank(size, 1.0, settings.title.name.clone(), String::new());
    let mut canvas = Canvas::new(sheet, &faces);
    block.draw(
        &mut canvas,
        DVec2::new(size.x, 0.0),
        settings,
        &words,
        |field| example(field, kind, &words),
    );
    Ok(canvas.sheet)
}

fn example(field: &TitleField, kind: TitleKind, words: &Words) -> Option<(&'static str, String)> {
    let of_permit = match field {
        TitleField::Number => Some((words.sheet_number, format!("3 {} 8", words.of))),
        TitleField::Content => Some((words.content, words.example_content.to_owned())),
        TitleField::Scale => Some((words.scale, "1:100".to_owned())),
        _ => None,
    };
    if let Some(own) = of_permit.filter(|_| kind == TitleKind::Permit) {
        return Some(own);
    }
    let (label, text) = match (field, kind != TitleKind::Part) {
        (TitleField::Number, false) => (words.number, "12"),
        (TitleField::Number, true) => (words.number, "W 3"),
        (TitleField::Name, false) => (words.name, words.example_part),
        (TitleField::Name, true) => (words.plan, words.example_plan),
        (TitleField::Count, false) => (words.count, "8"),
        (TitleField::Count, true) => (words.parts, "42"),
        (TitleField::Material, _) => (words.material, "C24"),
        (TitleField::Size, false) => (words.section, "80 × 200"),
        (TitleField::Size, true) => (words.whole_size, "8450 × 2750 × 160"),
        (TitleField::Length, _) => (words.length, "4875"),
        (TitleField::Group, _) => (words.group, words.example_group),
        (TitleField::Volume, _) => (words.volume, words.example_volume),
        (TitleField::Weight, false) => (words.weight, "33 kg"),
        (TitleField::Weight, true) => (words.whole_weight, "486 kg"),
        (TitleField::Remark, _) => (words.comment, ""),
        (TitleField::Measures, _) => (words.measures, words.in_mm),
        (TitleField::Scale, false) => (words.scale, "1:10"),
        (TitleField::Scale, true) => (words.scale, "1:50"),
        (TitleField::State, _) => (words.state, "3F9A61C07B2E"),
        _ => return None,
    };
    Some((label, text.to_owned()))
}
