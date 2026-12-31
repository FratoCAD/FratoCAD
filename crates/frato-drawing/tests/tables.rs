//! Lists on pages.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)] // test helpers

use frato_drawing::{
    DrawingError, Language, PrintedColumn, PrintedRow, PrintedTable, Sheet, SheetSettings, Side,
    Text, table_sheets, to_pdf,
};

fn columns(sides: &[(&str, Side)]) -> Vec<PrintedColumn> {
    let column = |(heading, side): &(&str, Side)| PrintedColumn {
        heading: (*heading).to_owned(),
        side: *side,
    };
    sides.iter().map(column).collect()
}

fn row(cells: &[&str], is_sum: bool) -> PrintedRow {
    PrintedRow {
        cells: cells.iter().map(|cell| (*cell).to_owned()).collect(),
        is_sum,
        label: is_sum
            .then(|| cells.iter().position(|cell| !cell.is_empty()))
            .flatten(),
    }
}

fn settings() -> SheetSettings {
    SheetSettings {
        language: Language::English,
        date: "2026-12-26".to_owned(),
        file: "house.frato".to_owned(),
        ..SheetSettings::default()
    }
}

fn find<'a>(sheet: &'a Sheet, content: &str) -> &'a Text {
    let mut texts = sheet.texts.iter();
    texts.find(|text| text.content == content).unwrap()
}

/// Nothing outside the edge of 10 mm, and no text on another one.
fn is_clean(sheet: &Sheet) {
    let boxes: Vec<_> = sheet.texts.iter().map(Text::bounds).collect();
    for (index, (low, high)) in boxes.iter().enumerate() {
        let text = &sheet.texts[index].content;
        assert!(low.min_element() > 9.99, "{text}: {low}");
        assert!((sheet.size - high).min_element() > 9.99, "{text}: {high}");
        for (other, (from, to)) in boxes.iter().enumerate().skip(index + 1) {
            let apart = low.x >= to.x || from.x >= high.x || low.y >= to.y || from.y >= high.y;
            assert!(apart, "{text} on {}", sheet.texts[other].content);
        }
    }
}

#[test]
fn a_long_list_goes_on_with_its_heading_and_a_sum_never_stands_alone() {
    let mut rows = Vec::new();
    for group in 0..40 {
        for part in 0..3 {
            let number = (group * 3 + part).to_string();
            rows.push(row(&[&number, "Rafter", "4000.0"], false));
        }
        rows.push(row(&["", "Σ", "12000.0"], true));
    }
    rows.push(row(&["", "Total", "480000.0"], true));
    let table = PrintedTable {
        title: "Production list".to_owned(),
        head: vec!["Project: House".to_owned()],
        columns: columns(&[
            ("No.", Side::Right),
            ("Name", Side::Left),
            ("Length [mm]", Side::Right),
        ]),
        rows,
        notes: vec!["1 part has no number yet.".to_owned()],
    };
    let sheets = table_sheets(&[table.clone(), table], &settings()).unwrap();
    // Both tables have the same pages, and the numbers go on.
    assert!(sheets.len() >= 4 && sheets.len().is_multiple_of(2));
    let count = sheets.len();
    let mut parts = Vec::new();
    for (index, sheet) in sheets.iter().enumerate() {
        assert_eq!((sheet.size.x, sheet.size.y), (210.0, 297.0));
        is_clean(sheet);
        find(sheet, &format!("Page {} of {count}", index + 1));
        find(sheet, "2026-12-26");
        let heading = find(sheet, "Length [mm]");
        let mut below: Vec<&Text> = (sheet.texts.iter())
            .filter(|text| text.at.y < heading.at.y && text.at.y > 16.0)
            .collect();
        below.sort_by(|a, b| b.at.y.total_cmp(&a.at.y));
        // The first row of a page is a part.
        assert!(!below[0].bold, "page {}: {}", index + 1, below[0].content);
        let numbers = below.iter().filter_map(|text| text.content.parse().ok());
        parts.extend(numbers.filter(|number: &u32| *number < 120));
        // Numbers end below each other.
        let mut ends = (below.iter())
            .filter(|text| text.content.ends_with("000.0"))
            .map(|text| text.at.x + text.width);
        let first = ends.next().unwrap();
        assert!(ends.all(|end| (end - first).abs() < 1e-9));
    }
    let once: Vec<u32> = (0..120).collect();
    assert_eq!(parts, [once.clone(), once].concat(), "no row twice or lost");
    let last = &sheets[count - 1];
    assert!(find(last, "1 part has no number yet.").at.y < find(last, "Total").at.y);
    assert!(to_pdf(&sheets).unwrap().starts_with(b"%PDF"));
}

#[test]
fn the_paper_follows_the_columns() {
    let long = "Oak, visible faces planed, without heartwood, dried to 15 percent, edges broken";
    let comment = format!("{long}. {long}. {long}.");
    let number = ("Volume [m3]", Side::Right);
    // Paper by the count of columns with numbers, beside a name and a remark of three sentences.
    for (count, size) in [
        (3, Some((210.0, 297.0))),
        (12, Some((297.0, 210.0))),
        (19, Some((420.0, 297.0))),
        (60, None),
    ] {
        let mut sides = vec![("Name", Side::Left), ("Remark", Side::Left)];
        sides.extend(vec![number; count]);
        let mut cells = vec!["Post", comment.as_str()];
        cells.extend(vec!["123456.789"; count]);
        let table = PrintedTable {
            title: "List".to_owned(),
            columns: columns(&sides),
            rows: vec![row(&cells, false)],
            ..PrintedTable::default()
        };
        let sheets = table_sheets(&[table], &settings());
        let Some(size) = size else {
            assert_eq!(sheets, Err(DrawingError::TooWide));
            continue;
        };
        let sheets = sheets.unwrap();
        assert_eq!((sheets[0].size.x, sheets[0].size.y), size, "{count}");
        is_clean(&sheets[0]);
        // No number is broken or cut, and the remark is there to its last word.
        let numbers = sheets[0].texts.iter();
        let numbers = numbers.filter(|text| text.content == "123456.789");
        assert_eq!(numbers.count(), count);
        let words = sheets[0].texts.iter().map(|text| text.content.as_str());
        let words = words.collect::<Vec<_>>().join(" ");
        assert_eq!(words.matches("edges broken.").count(), 3, "{words}");
    }
}

#[test]
fn a_count_stays_with_its_length() {
    let cuts = (0..30).map(|cut| format!("{} × {}.5", cut % 12 + 1, 900 + 7 * cut));
    let cuts: Vec<String> = cuts.collect();
    let table = PrintedTable {
        title: "Cutting plan".to_owned(),
        columns: columns(&[("Pieces", Side::Left)]),
        rows: vec![row(&[&cuts.join("; ")], false)],
        ..PrintedTable::default()
    };
    let sheets = table_sheets(&[table], &settings()).unwrap();
    let lines = sheets[0]
        .texts
        .iter()
        .filter(|text| text.content.contains('×'));
    let lines: Vec<&str> = lines
        .map(|text| text.content.trim_end_matches(';'))
        .collect();
    assert!(lines.len() > 5);
    let pieces: Vec<&str> = lines.iter().flat_map(|line| line.split("; ")).collect();
    assert_eq!(pieces, cuts);
}

/// The label of a sum stands where numbers do otherwise. Its length is that of the name of a group.
#[test]
fn the_label_of_a_sum_does_not_widen_the_paper() {
    let name = "Σ Truss above the bedroom on the upper floor, axes 1 to 4, ".repeat(4);
    // Over an empty column, and in a narrow one alone.
    for cells in [
        [name.as_str(), "", "2", "8000.0"],
        [name.as_str(), "17", "2", "8000.0"],
    ] {
        let table = PrintedTable {
            title: "Production list".to_owned(),
            columns: columns(&[
                ("No.", Side::Right),
                ("Name", Side::Left),
                ("Count", Side::Right),
                ("Length [mm]", Side::Right),
            ]),
            rows: vec![
                row(&["7", "Rafter", "2", "4000.0"], false),
                row(&cells, true),
            ],
            ..PrintedTable::default()
        };
        let sheets = table_sheets(&[table], &settings()).unwrap();
        let sheet = &sheets[0];
        assert_eq!((sheet.size.x, sheet.size.y), (210.0, 297.0));
        is_clean(sheet);
        // The number stays at the right of a column that is hardly wider than it was.
        let label = find(sheet, "2").at.x - find(sheet, "7").at.x;
        assert!(label < 60.0, "{label}");
        let lines = sheet.texts.iter().filter(|text| text.bold);
        let words = lines.map(|text| text.content.as_str());
        let words = words.collect::<Vec<_>>().join(" ");
        assert_eq!(words.matches("Truss").count(), 4, "{words}");
        assert_eq!(words.matches("bedroom").count(), 4, "{words}");
    }
}
