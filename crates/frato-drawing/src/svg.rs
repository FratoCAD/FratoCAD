use std::fmt::Write;
use std::sync::Arc;

use base64::Engine;
use frato_geom::DVec2;

use crate::sheet::{Dash, Picture, Sheet};
use crate::words::CAPITAL;

/// Writes one sheet as SVG in its real size. The texts stay texts: they name IBM Plex Sans and carry
/// their width, so that another typeface takes the same room.
pub fn to_svg(sheet: &Sheet) -> String {
    let (width, height) = (sheet.size.x, sheet.size.y);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}mm\" height=\"{height}mm\" \
         viewBox=\"0 0 {width} {height}\">\n<title>{}</title>\n<style>\n\
         path{{fill:none;stroke:#000;stroke-linecap:round;stroke-linejoin:round}}\n\
         .FILL{{fill:#000;stroke:none}}\n\
         text{{fill:#000;font-family:'IBM Plex Sans',Arial,sans-serif;white-space:pre}}\n",
        escaped(&sheet.title)
    );
    // Writing to a string cannot fail.
    for kind in sheet.kinds() {
        let _ = write!(out, ".{}{{stroke-width:{}", kind.name(), kind.width());
        if let Some([r, g, b]) = kind.rgb() {
            let _ = write!(out, ";stroke:#{r:02x}{g:02x}{b:02x}");
        }
        if !kind.pattern().is_empty() {
            let dashes: Vec<String> = kind.pattern().iter().map(f64::to_string).collect();
            let _ = write!(
                out,
                ";stroke-dasharray:{};stroke-linecap:butt",
                dashes.join(" ")
            );
        }
        out.push_str("}\n");
    }
    let _ = writeln!(
        out,
        "</style>\n<rect width=\"{width}\" height=\"{height}\" fill=\"#fff\"/>"
    );
    let path = |points: &[DVec2]| {
        let mut path = String::new();
        for (index, point) in points.iter().enumerate() {
            let command = if index == 0 { 'M' } else { 'L' };
            let _ = write!(
                path,
                "{command}{} {}",
                short(point.x),
                short(height - point.y)
            );
        }
        path
    };
    for shade in &sheet.shades {
        let outlines = shade.outlines.iter();
        let outlines = outlines.map(|outline| format!("{}Z", path(outline)));
        let _ = writeln!(
            out,
            "<path style=\"fill:{};fill-rule:evenodd;stroke:none\" d=\"{}\"/>",
            grey(shade.grey),
            outlines.collect::<String>()
        );
    }
    let is_same = |a: &Picture, b: &Picture| Arc::ptr_eq(&a.logo, &b.logo) || a.logo == b.logo;
    let data = |picture: &Picture| {
        let data = base64::engine::general_purpose::STANDARD.encode(picture.logo.png());
        format!("href=\"data:image/png;base64,{data}\"")
    };
    // What is there several times stands once in the file.
    let mut shared: Vec<&Picture> = Vec::new();
    for picture in &sheet.pictures {
        let count = sheet.pictures.iter().filter(|own| is_same(own, picture));
        if count.take(2).count() > 1 && !shared.iter().any(|own| is_same(own, picture)) {
            let [width, height] = picture.logo.size();
            let _ = writeln!(
                out,
                "<symbol id=\"picture{}\" viewBox=\"0 0 {width} {height}\" preserveAspectRatio=\"none\">\
                 <image width=\"{width}\" height=\"{height}\" {}/></symbol>",
                shared.len(),
                data(picture)
            );
            shared.push(picture);
        }
    }
    let image = |picture: &Picture| {
        let place = format!(
            "x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"",
            short(picture.at.x),
            short(height - picture.at.y - picture.size.y),
            short(picture.size.x),
            short(picture.size.y),
        );
        match shared.iter().position(|own| is_same(own, picture)) {
            Some(at) => format!("<use {place} href=\"#picture{at}\"/>\n"),
            None => format!("<image {place} {}/>\n", data(picture)),
        }
    };
    let is_under = |picture: &&Picture| picture.thing.is_some();
    sheet
        .pictures
        .iter()
        .filter(is_under)
        .for_each(|picture| out.push_str(&image(picture)));
    for area in &sheet.areas {
        let _ = writeln!(out, "<path class=\"FILL\" d=\"{}Z\"/>", path(&area.corners));
    }
    // Wide lines last, so that thin ones do not cut into them.
    for kind in sheet.kinds().into_iter().rev() {
        for line in sheet
            .lines
            .iter()
            .filter(|line| line.pen.is_none() && line.kind == kind)
        {
            let _ = writeln!(
                out,
                "<path class=\"{}\" d=\"{}\"/>",
                kind.name(),
                path(&line.points)
            );
        }
    }
    for pen in sheet.pens() {
        let mut style = format!("stroke-width:{}", pen.width);
        if pen.dash != Dash::Full {
            let dashes: Vec<String> = pen.dash.pattern().iter().map(f64::to_string).collect();
            let _ = write!(
                style,
                ";stroke-dasharray:{};stroke-linecap:butt",
                dashes.join(" ")
            );
        }
        for line in sheet.lines.iter().filter(|line| line.pen == Some(pen)) {
            let _ = writeln!(
                out,
                "<path style=\"{style}\" d=\"{}\"/>",
                path(&line.points)
            );
        }
    }
    for fill in &sheet.fills {
        let _ = writeln!(out, "<path class=\"FILL\" d=\"{}Z\"/>", path(&fill.points));
    }
    let logos = sheet.pictures.iter().filter(|own| !is_under(own));
    logos.for_each(|picture| out.push_str(&image(picture)));
    for text in &sheet.texts {
        let (x, y) = (short(text.at.x), short(height - text.at.y));
        let turn = if text.upright {
            format!(" transform=\"rotate(-90 {x} {y})\"")
        } else {
            String::new()
        };
        let weight = if text.bold {
            " font-weight=\"600\""
        } else {
            ""
        };
        let _ = writeln!(
            out,
            "<text x=\"{x}\" y=\"{y}\" font-size=\"{}\" textLength=\"{}\" \
             lengthAdjust=\"spacingAndGlyphs\"{weight}{turn}>{}</text>",
            short(text.height / CAPITAL),
            short(text.width),
            escaped(&text.content)
        );
    }
    out.push_str("</svg>\n");
    out
}

/// A grey between 0 for black and 1 for white as a colour.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "`as` saturates"
)]
fn grey(share: f64) -> String {
    let own = (share * 255.0).round() as u8;
    format!("#{own:02x}{own:02x}{own:02x}")
}

/// Up to three decimals.
fn short(value: f64) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}

/// Text for XML, without the characters XML does not allow at all.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\u{fffe}' | '\u{ffff}' => out.push('\u{fffd}'),
            _ if letter.is_control() => out.push(' '),
            _ => out.push(letter),
        }
    }
    out
}
