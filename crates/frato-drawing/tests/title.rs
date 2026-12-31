//! Title blocks: what stands in them, where, and that nothing hostile gets into a sheet. Sizes are derived from the rows
//! of the blocks in the tests: a field is as wide as its share of the row.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)] // test helpers

mod solid;

use std::sync::Arc;

use frato_drawing::{
    Blank, Change, Direction, DrawingError, Firm, Language, LineKind, Logo, LogoError, Orientation,
    Paper, PermitSheet, PlanInput, PlanView, ProjectText, Punch, Sheet, SheetSettings, Text,
    TitleBlock, TitleCell, TitleError, TitleField, TitleForm, TitleKind, TitleRow, part_sheet,
    plan_sheet, title_picture, to_dxf, to_pdf, to_svg,
};
use frato_geom::{DVec2, DVec3};
use solid::{prism, row};

const NEAR: f64 = 1e-6;

/// Rows as `field share, field share @ height`, `large` rows with an exclamation mark behind the height.
fn form(width: f64, rows: &[&str]) -> TitleForm {
    let rows = rows.iter().map(|text| {
        let (cells, height) = text.split_once('@').unwrap();
        let cells = cells.split(',').map(|cell| {
            let (field, share) = cell.trim().split_once(' ').unwrap();
            TitleCell {
                field: TitleField::from(field.to_owned()),
                width: share.trim().parse().unwrap(),
                under: Vec::new(),
            }
        });
        TitleRow {
            height: height.trim_matches([' ', '!']).parse().unwrap(),
            large: height.ends_with('!'),
            beside: false,
            cells: cells.collect(),
        }
    });
    TitleForm {
        width,
        rows: rows.collect(),
    }
}

fn settings(title: TitleForm) -> SheetSettings {
    SheetSettings {
        language: Language::English,
        title: TitleBlock {
            name: "Own".into(),
            part: title.clone(),
            plan: title,
            ..TitleBlock::default()
        },
        ..SheetSettings::default()
    }
}

fn text<'a>(sheet: &'a Sheet, content: &str) -> Option<&'a Text> {
    sheet.texts.iter().find(|text| text.content == content)
}

fn is_near(point: DVec2, x: f64, y: f64) -> bool {
    point.distance(DVec2::new(x, y)) < NEAR
}

fn beam_sheet(settings: &SheetSettings) -> Sheet {
    let blank = Blank::Rect {
        length: 1000.0,
        width: 60.0,
        height: 100.0,
    };
    let corners = [(0.0, 0.0), (1000.0, 0.0), (1000.0, 100.0), (0.0, 100.0)].map(DVec2::from);
    let lift = |p: DVec2| DVec3::new(p.x, 0.0, p.y);
    let mesh = prism(&corners, &[], lift, DVec3::Y * 60.0);
    part_sheet(&row("Rafter", "7", blank, mesh, Vec::new()), settings).unwrap()
}

#[test]
fn what_is_empty_goes_and_the_others_share_its_room() {
    let rows = [
        "client 1, site 1, number 2 @ 7",
        "index 1, change 3 @ 7",
        "own1 1, own2 1 @ 7",
        "remark 1 @ 7",
    ];
    let mut own = settings(form(120.0, &rows));
    let empty = title_picture(&own, TitleKind::Part).unwrap();
    // The number and the remark stay, although the remark is empty: 2 rows.
    assert!(is_near(empty.size, 120.0, 14.0), "{}", empty.size);
    assert!(text(&empty, "Remark").is_some());
    assert!(text(&empty, "Client").is_none());

    own.data.site = "Mill Lane 3".into();
    own.data.own = vec![
        ["Heading".into(), String::new()],
        ["Statics".into(), "Office".into()],
    ];
    let some = title_picture(&own, TitleKind::Part).unwrap();
    assert!(is_near(some.size, 120.0, 21.0), "{}", some.size);
    // The site has one of three shares, 40 mm, and the number begins behind it. The second line of one's own
    // has its row for itself. Everything stands 1.5 mm in its field.
    assert!((text(&some, "Mill Lane 3").unwrap().at.x - 1.5).abs() < NEAR);
    assert!((text(&some, "12").unwrap().at.x - 41.5).abs() < NEAR);
    assert!((text(&some, "Office").unwrap().at.x - 1.5).abs() < NEAR);
    assert!(text(&some, "Heading").is_none());
}

/// First smaller, then on the next line, then cut: whatever stands in a field, it stays inside.
#[test]
fn no_text_leaves_its_field() {
    let long = "Aufstockung und Dachgeschossausbau Mehrfamilienhaus Lindenallee";
    let word = "Donaudampfschifffahrtsgesellschaftskapitänswitwenhaus";
    let endless = [long; 12].join(" ");
    for (name, value, height, is_large, whole) in [
        ("short", "Carport", 7.0, false, true),
        ("two lines", long, 7.0, false, true),
        ("one word", word, 7.0, false, true),
        ("large", long, 11.0, true, true),
        ("a book", &*endless, 7.0, false, false),
        ("a large book", &*endless, 11.0, true, false),
        ("one endless word", &*word.repeat(20), 7.0, false, false),
    ] {
        let mark = if is_large { "!" } else { "" };
        let row = format!("client 1, number 1 @ {height}{mark}");
        let mut own = settings(form(100.0, &[&row]));
        own.data.client = value.into();
        let sheet = title_picture(&own, TitleKind::Part).unwrap();
        // The field is 50 wide. The label is the first text, the number the last one with its label.
        let mut written = String::new();
        let mut inside = 0;
        for text in &sheet.texts {
            let (low, high) = text.bounds();
            assert!(low.y >= 0.0 && high.y <= height, "{name}: {text:?}");
            if low.x < 50.0 {
                assert!(high.x <= 50.0, "{name}: {text:?}");
                assert!(text.height >= 1.4 - NEAR, "{name}: {text:?}");
                inside += 1;
                if inside > 1 {
                    written.push_str(&text.content);
                }
            }
        }
        // The lines are drawn from the lowest one up.
        let lines = sheet.texts.iter().filter(|text| text.at.x < 50.0).skip(1);
        let mut lines: Vec<&Text> = lines.collect();
        lines.sort_by(|a, b| b.at.y.total_cmp(&a.at.y));
        for pair in lines.windows(2) {
            assert!(
                pair[0].at.y >= pair[1].bounds().1.y,
                "{name}: lines run into each other"
            );
        }
        let read: String = lines.iter().map(|line| line.content.as_str()).collect();
        let plain = |text: &str| text.replace([' ', '-'], "");
        if whole {
            assert_eq!(plain(&read), plain(value), "{name}");
        } else {
            let read = read
                .strip_suffix('…')
                .unwrap_or_else(|| panic!("{name}: {read}"));
            assert!(plain(value).starts_with(&plain(read)), "{name}: {read}");
            assert!(read.len() > 60, "{name}: hardly anything is left of it");
        }
    }
}

#[test]
fn rows_stand_beside_the_others_where_the_paper_is_wide_enough() {
    let width = TitleBlock::default().part.width;
    // The holes of a folder take nothing away from an A3 that matters here.
    for (paper, right, punch) in [
        (Paper::A4, 287.0, Punch::None),
        (Paper::A3, 410.0, Punch::None),
        (Paper::A3, 410.0, Punch::Left),
    ] {
        let own = SheetSettings {
            paper,
            punch,
            data: ProjectText {
                client: "Family Example".into(),
                ..ProjectText::default()
            },
            ..settings(TitleBlock::default().part)
        };
        let columns = if paper == Paper::A4 { 1.0 } else { 2.0 };
        let sheet = beam_sheet(&own);
        let client = text(&sheet, "Family Example").unwrap();
        let wanted = right - columns * width + 1.5;
        assert!((client.at.x - wanted).abs() < NEAR, "{paper:?}: {client:?}");
    }
}

#[test]
fn the_side_with_the_holes_keeps_20_mm() {
    // With the holes along the long edge an upright sheet has them on the left.
    for (punch, orientation, left, right, top) in [
        (Punch::None, Orientation::Landscape, 10.0, 287.0, 200.0),
        (Punch::Left, Orientation::Landscape, 20.0, 287.0, 200.0),
        (Punch::Top, Orientation::Landscape, 10.0, 287.0, 190.0),
        (Punch::Top, Orientation::Upright, 20.0, 200.0, 287.0),
    ] {
        let own = SheetSettings {
            punch,
            orientation,
            ..settings(TitleBlock::default().part)
        };
        let sheet = beam_sheet(&own);
        let points = sheet.lines.iter().flat_map(|line| &line.points);
        let low = points.clone().copied().reduce(DVec2::min).unwrap();
        let high = points.copied().reduce(DVec2::max).unwrap();
        assert!(is_near(low, left, 10.0), "{punch:?}: {low}");
        assert!(is_near(high, right, top), "{punch:?}: {high}");
    }
}

#[test]
fn the_newest_changes_stand_on_top_and_older_ones_are_counted() {
    let change = |number: usize| Change {
        index: number.to_string(),
        date: "24.12.2026".into(),
        text: format!("change {number}"),
    };
    for (count, shown, heading) in [
        (2, 2, "Change"),
        (5, 5, "Change"),
        (7, 5, "Change (+ 2 older)"),
    ] {
        let own = SheetSettings {
            changes: (1..=count).rev().map(change).collect(),
            ..settings(form(120.0, &["changes 1 @ 7", "number 1 @ 7"]))
        };
        let sheet = title_picture(&own, TitleKind::Plan).unwrap();
        let mut rows: Vec<&Text> = sheet.texts.iter().collect();
        rows.retain(|text| text.content.starts_with("change "));
        rows.sort_by(|a, b| b.at.y.total_cmp(&a.at.y));
        let rows: Vec<&str> = rows.iter().map(|text| text.content.as_str()).collect();
        let wanted: Vec<String> = (1..=count)
            .rev()
            .take(shown)
            .map(|n| change(n).text)
            .collect();
        assert_eq!(rows, wanted);
        assert!(text(&sheet, heading).is_some(), "{count}");
        // Headings of 3.2 and at most five rows of 3.9 above the row with the number.
        let height = 7.0 + 3.2 + 3.9 * f64::from(u8::try_from(count.min(5)).unwrap());
        assert!(
            (sheet.size.y - height).abs() < NEAR,
            "{count}: {}",
            sheet.size.y
        );
    }
}

fn png(width: u32, height: u32, solid: impl Fn(u32, u32) -> u8) -> Vec<u8> {
    let image = image::RgbaImage::from_fn(width, height, |x, y| {
        image::Rgba([200, 30, 10, solid(x, y)])
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    bytes.into_inner()
}

fn svg(size: &str, inside: &str) -> Vec<u8> {
    let head = "xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"";
    format!("<svg {head} viewBox=\"0 0 {size}\">{inside}</svg>").into_bytes()
}

const BOX: &str = "<rect width=\"9999\" height=\"9999\" fill=\"#7a3b12\"/>";

/// The field is 90 by 30 mm, so a logo has 87 by 27 for itself.
#[test]
fn a_logo_keeps_its_shape_and_its_place() {
    // A tiny one has 4 pixels at 72 to the inch.
    let tiny = 4.0 * 25.4 / 72.0;
    for (name, bytes, wanted) in [
        ("wide", svg("900 60", BOX), DVec2::new(87.0, 5.8)),
        ("high", svg("50 400", BOX), DVec2::new(3.375, 27.0)),
        ("tiny", png(4, 4, |_, _| 255), DVec2::splat(tiny)),
        ("huge", png(3000, 2000, |_, _| 255), DVec2::new(40.5, 27.0)),
    ] {
        let mut own = settings(form(90.0, &["logo 1 @ 30", "number 1 @ 7"]));
        own.firm.logo = Some(Arc::new(Logo::read(&bytes).unwrap()));
        let sheet = title_picture(&own, TitleKind::Part).unwrap();
        let [picture] = &sheet.pictures[..] else {
            panic!("{name}: no logo");
        };
        assert!(
            (picture.size - wanted).length() < 0.01,
            "{name}: {}",
            picture.size
        );
        let middle = picture.at + picture.size / 2.0;
        assert!(
            (middle - DVec2::new(45.0, 22.0)).length() < NEAR,
            "{name}: {middle}"
        );
        let [width, height] = picture.logo.size();
        assert!(
            width.max(height) <= 1200,
            "{name}: {width} × {height} pixels are kept"
        );
    }
    // The left half is to be seen through, and stays so when the picture is made smaller.
    for side in [40, 2400] {
        let logo = Logo::read(&png(side, side, |x, _| if x < side / 2 { 0 } else { 255 })).unwrap();
        let [width, height] = logo.size().map(|side| usize::try_from(side).unwrap());
        let row = height / 2 * width * 4;
        assert_eq!(logo.pixels()[row + 3], 0);
        assert_eq!(
            logo.pixels()[row + width * 4 - 4..row + width * 4],
            [200, 30, 10, 255]
        );
        // What was kept can be read again and is the same.
        assert_eq!(Logo::read(logo.png()).as_ref(), Ok(&logo));
    }
}

/// The checksum of a PNG chunk, as its specification gives it.
fn checksum(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |sum, byte| {
        (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
            (sum >> 1) ^ (0xEDB8_8320 & 0_u32.wrapping_sub(sum & 1))
        })
    })
}

#[test]
fn hostile_logos_are_refused_with_the_reason() {
    // A small file that says it has 60000 by 60000 pixels: width and height follow the name of the first chunk.
    let mut bomb = png(4, 4, |_, _| 255);
    bomb[16..20].copy_from_slice(&60_000_u32.to_be_bytes());
    bomb[20..24].copy_from_slice(&60_000_u32.to_be_bytes());
    let sum = checksum(&bomb[12..29]);
    bomb[29..33].copy_from_slice(&sum.to_be_bytes());
    let mut cut = png(40, 40, |x, y| {
        u8::try_from((x * 7 + y * 13) % 256).unwrap() | 128
    });
    cut.truncate(cut.len() / 2);
    // Every group shows the one before it ten times: 10 to the 20th boxes.
    let mut nested = String::from("<g id=\"a0\"><rect width=\"1\" height=\"1\"/></g>");
    for level in 1..=20 {
        let uses = format!("<use xlink:href=\"#a{}\"/>", level - 1).repeat(10);
        nested.push_str(&format!("<g id=\"a{level}\">{uses}</g>"));
    }
    let deep = format!("{}{BOX}{}", "<g>".repeat(5000), "</g>".repeat(5000));
    let mut entities = String::from("<!DOCTYPE svg [<!ENTITY a0 \"lol\">");
    for level in 1..=12 {
        let uses = format!("&a{};", level - 1).repeat(10);
        entities.push_str(&format!("<!ENTITY a{level} \"{uses}\">"));
    }
    entities.push_str("]><svg xmlns=\"http://www.w3.org/2000/svg\"><title>&a12;</title></svg>");
    let mut half = std::io::Cursor::new(Vec::new());
    let photo = image::RgbImage::from_fn(200, 200, |x, y| {
        image::Rgb([x, y, x ^ y].map(|own| u8::try_from(own).unwrap()))
    });
    photo.write_to(&mut half, image::ImageFormat::Jpeg).unwrap();
    let mut half = half.into_inner();
    assert!(Logo::read(&half).is_ok());
    half.truncate(half.len() / 2);
    let square = |inside: &str| svg("10 10", inside);
    // Each of these took many seconds or for ever: something is drawn once more for every corner, group or dash.
    let zigzag = "L1 9L9 1".repeat(1000);
    let marker = format!(
        "<marker id=\"m\"><path d=\"M0 0h1v1z\"/></marker><path marker-mid=\"url(#m)\" d=\"M0 0{zigzag}\"/>"
    );
    let layers = format!(
        "<style>g{{opacity:.9}}</style>{}",
        format!("<g>{BOX}{BOX}</g>").repeat(1000)
    );
    let long = format!("<path d=\"M0 0{}\"/>", zigzag.repeat(100));
    let many = "<rect width=\"9\" height=\"9\"/>".repeat(4000);
    let slow_style = format!("<style>{}{{fill:red}}</style>{BOX}", "* ".repeat(50));
    let link = |to: &str| format!("<image xlink:href=\"{to}\" width=\"9\" height=\"9\"/>");
    let too_large = vec![0; 11 << 20];
    for (name, bytes, wanted) in [
        ("nothing", Vec::new(), LogoError::Unknown),
        ("a program", b"MZ\x90\x00".to_vec(), LogoError::Unknown),
        (
            "a web page",
            b"<html><body/></html>".to_vec(),
            LogoError::Unknown,
        ),
        ("a bomb", bomb, LogoError::TooLarge),
        ("a large file", too_large, LogoError::TooLarge),
        ("half a picture", cut, LogoError::Damaged),
        (
            "half an svg",
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"><g>".to_vec(),
            LogoError::Damaged,
        ),
        ("a line", png(500, 5, |_, _| 255), LogoError::TooLong),
        ("glass", png(50, 50, |_, _| 0), LogoError::Empty),
        ("an empty svg", square(""), LogoError::Empty),
        (
            "a script",
            square("<script>fetch('http://x.example')</script>"),
            LogoError::Script,
        ),
        (
            "an event",
            square("<rect onload=\"x()\" width=\"9\" height=\"9\"/>"),
            LogoError::Script,
        ),
        (
            "a link",
            square(&link("file:///C:/secret.png")),
            LogoError::Outside,
        ),
        (
            "a net link",
            square(&link("http://x.example/a.png")),
            LogoError::Outside,
        ),
        (
            "a style",
            square("<style>@import url(http://x.example/a.css);</style>"),
            LogoError::Outside,
        ),
        (
            "a fill",
            square("<rect fill=\"url(http://x.example/#a)\" width=\"9\" height=\"9\"/>"),
            LogoError::Outside,
        ),
        (
            "a foreign use",
            square("<use xlink:href=\"other.svg#a\"/>"),
            LogoError::Outside,
        ),
        ("letters", square("<text>Firm</text>"), LogoError::Letters),
        (
            "a picture",
            square(&link("data:image/png;base64,AAAA")),
            LogoError::Effects,
        ),
        ("a page", square("<foreignObject/>"), LogoError::Effects),
        ("uses of uses", square(&nested), LogoError::Effects),
        ("markers", square(&marker), LogoError::Effects),
        (
            "dashes",
            square("<path d=\"M0 0h9\" stroke=\"red\" stroke-dasharray=\".0002\"/>"),
            LogoError::Effects,
        ),
        (
            "a mask",
            square("<g style=\"mask:url(#m)\"><mask id=\"m\"/></g>"),
            LogoError::Effects,
        ),
        ("a clip", square("<clipPath id=\"c\"/>"), LogoError::Effects),
        (
            "a pattern",
            square("<pattern id=\"p\"/>"),
            LogoError::Effects,
        ),
        (
            "a blend",
            square(&format!("<g style=\"mix-blend-mode:multiply\">{BOX}</g>")),
            LogoError::Effects,
        ),
        ("a slow style", square(&slow_style), LogoError::Effects),
        ("many layers", square(&layers), LogoError::TooMuch),
        ("a long path", square(&long), LogoError::TooMuch),
        ("many full pictures", square(&many), LogoError::TooMuch),
        ("half a photo", half, LogoError::Damaged),
        ("a deep nest", square(&deep), LogoError::TooMuch),
        ("entities", entities.into_bytes(), LogoError::Effects),
    ] {
        assert_eq!(Logo::read(&bytes).map(|_| ()), Err(wanted), "{name}");
    }
}

/// The strict rules let through what drawing programs write for a plain logo.
#[test]
fn logos_as_drawing_programs_write_them_are_read() {
    let illustrator = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
        <!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\">\
        <svg version=\"1.1\" xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\" xml:space=\"preserve\">\
        <style type=\"text/css\"> /* wood */ .st0{fill:#0000FF;} .st1,.st2{fill:none;stroke:#00F;stroke-width:4}</style>\
        <g id=\"a\"><path class=\"st0\" d=\"M0,0h10v10H0z\"/><line class=\"st1\" x2=\"10\"/></g></svg>";
    let inkscape = "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:sodipodi=\"http://sodipodi.example\" viewBox=\"0 0 10 10\">\
        <sodipodi:namedview pagecolor=\"#fff\"><sodipodi:grid/></sodipodi:namedview>\
        <metadata><work xmlns=\"http://rdf.example\" about=\"\"/></metadata>\
        <defs><linearGradient id=\"g\"><stop stop-color=\"#00f\"/><stop offset=\"1\" stop-color=\"#00f\"/></linearGradient></defs>\
        <g transform=\"scale(2)\" opacity=\"0.5\"><circle r=\"9\" style=\"fill:url(#g)\"/></g></svg>";
    for (name, text, solid) in [
        ("classes", illustrator, 255_u8),
        ("gradient", inkscape, 128),
    ] {
        let logo = Logo::read(text.as_bytes()).unwrap();
        // The middle is blue in both, and half to be seen through in the second.
        let [width, height] = logo.size().map(|side| usize::try_from(side).unwrap());
        let at = (height / 2 * width + width / 2) * 4;
        let [red, green, blue, alpha] = logo.pixels()[at..at + 4] else {
            panic!("{name}");
        };
        assert_eq!((red, green, blue), (0, 0, 255), "{name}");
        assert!(alpha.abs_diff(solid) <= 1, "{name}: {alpha}");
    }
}

/// A share of 1 beside one of 1000 would be a tenth of a millimetre. Each field keeps room for its words.
#[test]
fn a_field_is_never_narrower_than_its_words() {
    let mut own = settings(form(
        100.0,
        &[
            "number 1, name 1000, client 1 @ 11!",
            "date 1, state 1000, scale 1 @ 7",
        ],
    ));
    own.date = "24.12.2026".into();
    own.data.client = "Woodworm and Sons".into();
    let sheet = beam_sheet(&own);
    // From the left edge of the block, 187, to its right one, 287.
    let block = sheet
        .texts
        .iter()
        .filter(|text| text.at.x > 187.0 && text.at.y < 28.0);
    let block: Vec<&Text> = block.collect();
    for text in &block {
        assert!(!text.content.contains('…'), "{text:?}");
        assert!(text.bounds().1.x <= 287.0, "{text:?}");
    }
    for (at, text) in block.iter().enumerate() {
        for other in &block[..at] {
            let ((a, b), (c, d)) = (text.bounds(), other.bounds());
            let is_apart = a.cmpge(d - NEAR).any() || c.cmpge(b - NEAR).any();
            assert!(is_apart, "{text:?} runs into {other:?}");
        }
    }
}

/// On A4 a block of 100 mm leaves 90 for the drawing. The least important goes first, and only as much as it takes.
#[test]
fn the_block_gives_way_to_the_drawing_and_never_costs_the_sheet() {
    let change = |index: &str| Change {
        index: index.into(),
        date: "24.12.2026".into(),
        text: format!("text {index}"),
    };
    let rows = [
        "changes 1 @ 7",
        "firm 1 @ 14",
        "number 18, name 66, count 16 @ 11!",
        "remark 1 @ 7",
        "client 1, site 1 @ 14",
        "own1 1 @ 14",
        "drawn_by 1, scale 1, date 1 @ 7",
    ];
    let mut own = settings(form(138.0, &rows));
    own.changes = vec![change("C"), change("B"), change("A")];
    own.firm.name = "Woodworm Ltd".into();
    own.data = ProjectText {
        client: "Family Example".into(),
        own: vec![["Statics".into(), "Office".into()]],
        drawn_by: "A. Example".into(),
        ..ProjectText::default()
    };
    // A thick beam, so that its four sides and their dimensions are high in every scale.
    let sheet_of = |side: f64, settings: &SheetSettings| {
        let corners = [(0.0, 0.0), (side, 0.0), (side, side), (0.0, side)].map(DVec2::from);
        let lift = |p: DVec2| DVec3::new(p.x, 0.0, p.y);
        let mesh = prism(&corners, &[], lift, DVec3::Y * side);
        let blank = Blank::Rect {
            length: side,
            width: side,
            height: side,
        };
        part_sheet(&row("Block", "7", blank, mesh, Vec::new()), settings).unwrap()
    };
    let small = sheet_of(200.0, &own);
    assert!(!small.is_block_cut);
    let order = [
        "Remark",
        "text A",
        "text B",
        "Office",
        "Family Example",
        "Woodworm Ltd",
        "text C",
    ];
    let mut last = 0;
    for side in (500..6000).step_by(500) {
        let sheet = sheet_of(f64::from(side), &own);
        let gone: Vec<bool> = order
            .iter()
            .map(|own| text(&sheet, own).is_none())
            .collect();
        let count = gone.iter().take_while(|gone| **gone).count();
        assert!(gone[count..].iter().all(|gone| !gone), "{side}: {gone:?}");
        assert_eq!(sheet.is_block_cut, count > 1, "{side}");
        for stays in ["7", "A. Example", "Scale", "Date"] {
            assert!(text(&sheet, stays).is_some(), "{side}: no {stays}");
        }
        last = last.max(count);
    }
    assert!(last > 1, "nothing has given way");
}

#[test]
fn blocks_that_cannot_be_drawn_are_refused() {
    let number = "number 1 @ 7";
    for (name, form, wanted) in [
        ("narrow", form(89.0, &[number]), TitleError::Width),
        ("wide", form(f64::NAN, &[number]), TitleError::Width),
        ("no rows", form(100.0, &[]), TitleError::Count),
        (
            "many rows",
            form(100.0, &["number 1 @ 6"; 21]),
            TitleError::Count,
        ),
        ("low", form(100.0, &["number 1 @ 5"]), TitleError::Height),
        (
            "low and large",
            form(100.0, &["number 1 @ 8!"]),
            TitleError::Height,
        ),
        (
            "high",
            form(100.0, &["number 1 @ 30"; 4]),
            TitleError::Height,
        ),
        (
            "no share",
            form(100.0, &["number 0 @ 7"]),
            TitleError::Share,
        ),
        (
            "a table beside",
            form(100.0, &["changes 1, number 1 @ 7"]),
            TitleError::Table,
        ),
        (
            "two tables",
            form(100.0, &["changes 1 @ 7", "number 1 @ 7", "changes 1 @ 7"]),
            TitleError::Table,
        ),
        (
            "only the firm",
            form(100.0, &["firm 1 @ 7"]),
            TitleError::Nothing,
        ),
        (
            "a field to come",
            form(100.0, &["moon 1 @ 7"]),
            TitleError::Nothing,
        ),
    ] {
        let drawn = title_picture(&settings(form), TitleKind::Part).map(|_| ());
        assert_eq!(drawn, Err(DrawingError::Title(wanted)), "{name}");
    }
}

/// The three files say the same. The logo is there once however many sheets there are; a DXF has a frame with a name for it.
#[test]
fn every_kind_of_file_has_the_firm_and_its_logo() {
    let mut own = settings(form(
        120.0,
        &["logo 1, firm 2 @ 14", "number 1, drawn_by 1 @ 7"],
    ));
    own.data.drawn_by = "A. Example".into();
    own.firm = Firm {
        name: "Woodworm and Daughters Ltd".into(),
        address: Vec::new(),
        logo: Some(Arc::new(
            Logo::read(&png(30, 30, |x, _| u8::try_from(x * 8).unwrap())).unwrap(),
        )),
    };
    let sheet = beam_sheet(&own);
    let svg = to_svg(&sheet);
    assert_eq!(svg.matches("<image ").count(), 1);
    assert_eq!(svg.matches("href=").count(), 1);
    assert!(svg.contains("href=\"data:image/png;base64,iVBOR"));
    assert!(svg.contains("Woodworm and Daughters Ltd"));

    let pdf = to_pdf(&[sheet.clone(), sheet.clone()]).unwrap();
    let pdf = String::from_utf8_lossy(&pdf);
    for part in [
        "/Title (7 Rafter)",
        "/Author (A. Example, Woodworm and Daughters Ltd)",
    ] {
        assert!(pdf.contains(part), "no {part}");
    }
    // The colours and what is to be seen through.
    assert_eq!(pdf.matches("/Subtype /Image").count(), 2);
    assert_eq!(pdf.matches("/SMask").count(), 1);

    let dxf = String::from_utf8_lossy(&to_dxf(&sheet)).into_owned();
    // On one line in the block, and whole in the frame of the logo as well, which is 11 mm wide.
    assert_eq!(dxf.matches("Woodworm and Daughters Ltd").count(), 1);
    for word in ["Woodworm", "Daughters", "Ltd"] {
        assert_eq!(dxf.matches(word).count(), 2, "{word}");
    }
    let picture = &sheet.pictures[0];
    let corner = (picture.at + picture.size) * sheet.scale;
    let corner = format!(" 10\r\n{:.4}\r\n 20\r\n{:.4}\r\n", corner.x, corner.y);
    assert!(
        dxf.contains(&corner),
        "no frame around the logo at {corner}"
    );
    assert!(sheet.lines.iter().any(|line| line.kind == LineKind::Frame));
}

/// The sheet of a truss as an authority gets it.
fn permit_sheet(settings: &SheetSettings, own: PermitSheet) -> Sheet {
    let input = PlanInput {
        parts: solid::building::truss(),
        views: vec![PlanView::new(Direction::Front)],
        without_list: true,
        permit: Some(own),
        ..PlanInput::default()
    };
    plan_sheet(&input, settings).unwrap()
}

fn permit_settings(paper: Paper, permit: TitleForm) -> SheetSettings {
    SheetSettings {
        paper,
        language: Language::English,
        title: TitleBlock {
            permit,
            ..TitleBlock::default()
        },
        date: "2026-12-24".into(),
        project: "file-name".into(),
        ..SheetSettings::default()
    }
}

/// Nothing gets there by itself but the date and what the sheet knows.
#[test]
fn a_plan_for_a_permit_has_the_date_of_its_newest_change_and_no_invented_project() {
    let change = |date: &str| Change {
        index: "A".into(),
        date: date.into(),
        text: "wider".into(),
    };
    for (name, changes, project, date) in [
        ("as it is", vec![], "", "2026-12-24"),
        (
            "changed",
            vec![change("2026-12-20"), change("2026-12-01")],
            "Barn",
            "2026-12-20",
        ),
        (
            "a change without a date",
            vec![change("")],
            "Barn",
            "2026-12-24",
        ),
    ] {
        let mut own = permit_settings(Paper::A3, TitleForm::permit_strip());
        own.changes = changes;
        own.data.name = project.into();
        let content = PermitSheet {
            content: "Section A".into(),
            ..PermitSheet::default()
        };
        let sheet = permit_sheet(&own, content);
        assert!(text(&sheet, date).is_some(), "{name}: no {date}");
        assert!(text(&sheet, "Section A").is_some(), "{name}");
        assert_eq!(
            text(&sheet, "Barn").is_some(),
            !project.is_empty(),
            "{name}"
        );
        assert!(text(&sheet, "file-name").is_none(), "{name}");
        // The headings stay for a pen.
        assert!(text(&sheet, "Building project").is_some(), "{name}");
    }
    let number = |number: &str, page| {
        let own = PermitSheet {
            number: number.into(),
            page,
            ..PermitSheet::default()
        };
        permit_sheet(&permit_settings(Paper::A3, TitleForm::permit()), own)
    };
    for (own, page, wanted) in [
        ("", Some([3, 8]), "3 of 8"),
        ("3", Some([3, 8]), "3 of 8"),
        ("E1", Some([3, 8]), "E1 (3 of 8)"),
        ("E1", None, "E1"),
    ] {
        assert!(text(&number(own, page), wanted).is_some(), "{wanted}");
    }
}

/// Both forms, with nothing, the usual and 200 letters in every field. Letters have 2 mm, or 1.8 where something is long,
/// and a tail that reaches a quarter of their height below the line.
#[test]
fn no_text_of_the_foot_for_a_permit_touches_another() {
    let word = "Donaudampfschifffahrtsgesellschaftskapitänswitwenhaus";
    let long = format!("{word} {word}-{word} Aufstockung und Ausbau");
    let logo = Arc::new(Logo::read(&svg("900 600", BOX)).unwrap());
    let usual = [
        "New roof for a barn",
        "Family Example",
        "1 Example Lane, Sampletown",
        "Plot 120/4",
        "A. Sample",
    ];
    let sample = "Sample Carpentry";
    for (form, height) in [
        (TitleForm::permit(), 60.0),
        (TitleForm::permit_strip(), 30.0),
    ] {
        for (paper, orientation) in [
            (Paper::A4, Orientation::Landscape),
            (Paper::A4, Orientation::Upright),
            (Paper::A3, Orientation::Landscape),
            (Paper::A0, Orientation::Landscape),
        ] {
            for (name, [project, client, site, parcel, designer], firm) in [
                ("empty", [""; 5], ""),
                ("usual", usual, sample),
                ("very long", [&*long; 5], &*long),
            ] {
                let mut own = permit_settings(paper, form.clone());
                own.orientation = orientation;
                own.data = ProjectText {
                    name: project.into(),
                    client: client.into(),
                    site: site.into(),
                    parcel: parcel.into(),
                    designer: designer.into(),
                    ..ProjectText::default()
                };
                let mut changes = 0.0;
                if !firm.is_empty() {
                    own.firm = Firm {
                        name: firm.into(),
                        address: vec![firm.into(); 4],
                        logo: Some(Arc::clone(&logo)),
                    };
                    own.changes = vec![
                        Change {
                            index: "A".into(),
                            date: "2026-12-20".into(),
                            text: firm.into(),
                        };
                        7
                    ];
                    // Only the first form has the table: 4.4 for the headings and for each of five changes.
                    changes = if form.rows.len() > 1 { 6.0 * 4.4 } else { 0.0 };
                }
                let content = PermitSheet {
                    content: if project.is_empty() {
                        String::new()
                    } else {
                        project.into()
                    },
                    number: "1".into(),
                    page: Some([1, 8]),
                };
                let sheet = permit_sheet(&own, content);
                let what = format!("{name}, {height} on {paper:?}, {orientation:?}");
                let corner = DVec2::new(sheet.size.x - 10.0, 10.0);
                let (low, high) = (
                    corner - DVec2::X * 180.0,
                    corner + DVec2::Y * (height + changes),
                );
                let is_inside =
                    |at: DVec2| at.cmpge(low - NEAR).all() && at.cmple(high + NEAR).all();
                let block: Vec<&Text> = sheet
                    .texts
                    .iter()
                    .filter(|text| is_inside(text.at))
                    .collect();
                let tail = |text: &Text| {
                    let (low, high) = text.bounds();
                    (low - DVec2::Y * text.height / 4.0, high)
                };
                for (at, text) in block.iter().enumerate() {
                    let (a, b) = tail(text);
                    assert!(
                        is_inside(a) && is_inside(b),
                        "{what}: {text:?} leaves the block"
                    );
                    assert!(text.height >= 1.8 - NEAR, "{what}: {text:?}");
                    for other in &block[..at] {
                        let (c, d) = tail(other);
                        assert!(
                            a.cmpge(d).any() || c.cmpge(b).any(),
                            "{what}: {text:?} runs into {other:?}"
                        );
                    }
                    for line in &sheet.lines {
                        for pair in line.points.windows(2) {
                            let (c, d) = (pair[0].min(pair[1]), pair[0].max(pair[1]));
                            assert!(
                                a.cmpge(d).any() || c.cmpge(b).any(),
                                "{what}: a line runs through {text:?}"
                            );
                        }
                    }
                }
                // What is there: the headings always, and every word but where it says so.
                let whole: String = block.iter().map(|text| text.content.as_str()).collect();
                assert!(
                    whole.contains("Building project") && whole.contains("Date"),
                    "{what}"
                );
                assert_eq!(whole.contains('…'), name == "very long", "{what}: {whole}");
                assert_eq!(
                    sheet.pictures.len(),
                    usize::from(!firm.is_empty()),
                    "{what}"
                );
            }
        }
    }
}

#[test]
fn fields_below_each_other_need_their_height() {
    // Two fields in 15 mm have 7.5 each: enough for a plan, too little for a permit. The address counts twice: 5, 10.
    let two = |under: TitleField, height: f64| TitleForm {
        width: 100.0,
        rows: vec![TitleRow {
            height,
            large: false,
            beside: false,
            cells: vec![TitleCell {
                field: TitleField::Scale,
                width: 1.0,
                under: vec![under],
            }],
        }],
    };
    use TitleKind::{Permit, Plan};
    for (form, kind, wanted) in [
        (two(TitleField::Date, 15.0), Plan, Ok(())),
        (two(TitleField::Date, 15.0), Permit, Err(TitleError::Low)),
        (two(TitleField::Address, 15.0), Plan, Err(TitleError::Low)),
        (two(TitleField::Changes, 15.0), Plan, Err(TitleError::Table)),
    ] {
        assert_eq!(form.check(kind), wanted, "{kind:?}");
    }
}

/// The block is 90 wide, of which the content has this share.
#[test]
fn the_last_number_of_a_range_stays_with_the_word_before_it() {
    let labels = [
        (Language::German, "Grundrisse Geschoss 1 bis 4", "bis 4"),
        (Language::English, "Ground plans of storeys 1 to 4", "to 4"),
    ];
    for (language, label, end) in labels {
        for share in [30, 34, 38, 42, 46, 50, 54, 58, 62, 66, 70] {
            let row = format!("content {share}, number {} @ 30", 100 - share);
            let mut own = permit_settings(Paper::A4, form(90.0, &[&row]));
            own.language = language;
            let content = PermitSheet {
                content: label.into(),
                number: "P1".into(),
                ..PermitSheet::default()
            };
            let sheet = permit_sheet(&own, content);
            let mut lines = sheet.texts.iter().map(|text| text.content.trim_end());
            assert!(lines.any(|line| line.ends_with(end)), "{share}: {label}");
        }
    }
}
