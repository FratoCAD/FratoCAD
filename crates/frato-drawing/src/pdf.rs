use std::collections::BTreeMap;
use std::io::Write;
use std::sync::Arc;

use flate2::Compression;
use flate2::write::ZlibEncoder;
use frato_geom::DVec2;
use pdf_writer::types::{
    CidFontType, FontFlags, LineCapStyle, LineJoinStyle, SystemInfo, UnicodeCmap,
};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr};
use subsetter::{GlyphRemapper, Tag, subset_with_variations};

use crate::error::{DrawingError, Result};
use crate::logo::Logo;
use crate::sheet::{Picture, Sheet};
use crate::words::{BOLD, CAPITAL, Face, Faces, REGULAR, TYPEFACE};

const POINTS: f64 = 72.0 / 25.4;
const IDENTITY: SystemInfo<'static> = SystemInfo {
    registry: Str(b"Adobe"),
    ordering: Str(b"Identity"),
    supplement: 0,
};

/// The glyphs of one weight that the sheets use.
struct Font<'a> {
    face: &'a Face<'static>,
    weight: f32,
    glyphs: GlyphRemapper,
    /// For each glyph in the file its character and width.
    used: BTreeMap<u16, (char, f32)>,
}

impl<'a> Font<'a> {
    fn new(face: &'a Face<'static>, weight: f32) -> Self {
        Self {
            face,
            weight,
            glyphs: GlyphRemapper::new(),
            used: BTreeMap::new(),
        }
    }

    fn encode(&mut self, text: &str) -> Vec<u8> {
        text.chars()
            .flat_map(|letter| {
                let (glyph, width) = self.face.glyph(letter);
                let glyph = self.glyphs.remap(glyph);
                self.used
                    .entry(glyph)
                    .or_insert((letter, single(width * 1000.0)));
                glyph.to_be_bytes()
            })
            .collect()
    }

    /// Embeds the used glyphs as a font with two bytes per glyph.
    fn write(&self, pdf: &mut Pdf, first: i32) -> Result<()> {
        let [font, child, descriptor, file, unicode] = references(first);
        let failed = |error: subsetter::Error| DrawingError::Typeface(error.to_string());
        let weight = [(Tag::new(b"wght"), self.weight)];
        let data = subset_with_variations(TYPEFACE, 0, &weight, &self.glyphs).map_err(failed)?;
        let name = if self.weight > REGULAR {
            Name(b"FRATOB+IBMPlexSans-SemiBold")
        } else {
            Name(b"FRATOA+IBMPlexSans")
        };
        pdf.type0_font(font)
            .base_font(name)
            .encoding_predefined(Name(b"Identity-H"))
            .descendant_font(child)
            .to_unicode(unicode);
        let mut cid = pdf.cid_font(child);
        cid.subtype(CidFontType::Type2)
            .base_font(name)
            .system_info(IDENTITY)
            .font_descriptor(descriptor)
            .default_width(0.0)
            .cid_to_gid_map_predefined(Name(b"Identity"));
        let mut widths = cid.widths();
        for (glyph, (_, width)) in &self.used {
            widths.consecutive(*glyph, [*width]);
        }
        widths.finish();
        cid.finish();
        pdf.font_descriptor(descriptor)
            .name(name)
            .flags(FontFlags::SYMBOLIC)
            .bbox(Rect::new(-200.0, -300.0, 1200.0, 1100.0))
            .italic_angle(0.0)
            .ascent(1025.0)
            .descent(-275.0)
            .cap_height(698.0)
            .stem_v(80.0)
            .font_file2(file);
        pdf.stream(file, &packed(&data)?)
            .filter(Filter::FlateDecode)
            .pair(
                Name(b"Length1"),
                i32::try_from(data.len()).unwrap_or(i32::MAX),
            );
        let mut map = UnicodeCmap::new(Name(b"Custom"), IDENTITY);
        for (glyph, (letter, _)) in &self.used {
            map.pair(*glyph, *letter);
        }
        pdf.cmap(unicode, &map.finish());
        Ok(())
    }
}

/// Writes all sheets into one PDF, a page each, with the typeface embedded. The same sheets give
/// the same bytes.
pub fn to_pdf(sheets: &[Sheet]) -> Result<Vec<u8>> {
    let first_sheet = sheets.first().ok_or(DrawingError::NoSheet)?;
    let faces = Faces::load()?;
    let mut fonts = (
        Font::new(&faces.regular, REGULAR),
        Font::new(&faces.bold, BOLD),
    );
    let mut pdf = Pdf::new();
    let [catalog, tree, info] = references(1);
    let (regular_at, bold_at, mut next) = (10, 20, 30);
    let mut pages = Vec::new();
    let logos = Logos::write(&mut pdf, sheets, &mut next)?;
    for sheet in sheets {
        let [page_at, content_at] = references(next);
        next += 2;
        pages.push(page_at);
        let content = page(sheet, &mut fonts, &logos);
        pdf.stream(content_at, &packed(&content)?)
            .filter(Filter::FlateDecode);
        let mut page = pdf.page(page_at);
        page.media_box(Rect::new(
            0.0,
            0.0,
            single(sheet.size.x * POINTS),
            single(sheet.size.y * POINTS),
        ))
        .parent(tree)
        .contents(content_at);
        let mut resources = page.resources();
        resources
            .fonts()
            .pair(Name(b"R"), Ref::new(regular_at))
            .pair(Name(b"B"), Ref::new(bold_at));
        if !sheet.pictures.is_empty() {
            let mut objects = resources.x_objects();
            for picture in &sheet.pictures {
                if let Some((name, at)) = logos.of(&picture.logo) {
                    objects.pair(Name(name.as_bytes()), at);
                }
            }
        }
    }
    pdf.catalog(catalog).pages(tree);
    pdf.pages(tree)
        .count(i32::try_from(pages.len()).unwrap_or(i32::MAX))
        .kids(pages);
    let mut about = pdf.document_info(info);
    about
        .title(TextStr(&first_sheet.title))
        .creator(TextStr("FratoCAD"));
    if !first_sheet.author.is_empty() {
        about.author(TextStr(&first_sheet.author));
    }
    about.finish();
    fonts.0.write(&mut pdf, regular_at)?;
    fonts.1.write(&mut pdf, bold_at)?;
    Ok(pdf.finish())
}

/// Every logo of the file once, with its name and its place in the file.
struct Logos(Vec<(Arc<Logo>, String, Ref)>);

impl Logos {
    fn write(pdf: &mut Pdf, sheets: &[Sheet], next: &mut i32) -> Result<Self> {
        let mut logos = Self(Vec::new());
        for picture in sheets.iter().flat_map(|sheet| &sheet.pictures) {
            let logo = &picture.logo;
            if logos.of(logo).is_some() {
                continue;
            }
            let [colours_at, solid_at] = references(*next);
            *next += 2;
            let (pixels, _) = logo.pixels().as_chunks::<4>();
            let colours: Vec<u8> = pixels
                .iter()
                .flat_map(|[r, g, b, _]| [*r, *g, *b])
                .collect();
            let solid: Vec<u8> = pixels.iter().map(|[_, _, _, solid]| *solid).collect();
            let side = |pixels: u32| i32::try_from(pixels).unwrap_or(i32::MAX);
            let colours = packed(&colours)?;
            let mut image = pdf.image_xobject(colours_at, &colours);
            image.filter(Filter::FlateDecode);
            image
                .width(side(logo.width))
                .height(side(logo.height))
                .bits_per_component(8)
                .s_mask(solid_at);
            image.color_space().device_rgb();
            image.finish();
            let solid = packed(&solid)?;
            let mut mask = pdf.image_xobject(solid_at, &solid);
            mask.filter(Filter::FlateDecode);
            mask.width(side(logo.width))
                .height(side(logo.height))
                .bits_per_component(8);
            mask.color_space().device_gray();
            mask.finish();
            let name = format!("L{}", logos.0.len());
            logos.0.push((Arc::clone(logo), name, colours_at));
        }
        Ok(logos)
    }

    fn of(&self, logo: &Arc<Logo>) -> Option<(&str, Ref)> {
        let is_same = |own: &Arc<Logo>| Arc::ptr_eq(own, logo) || own == logo;
        let own = self.0.iter().find(|(own, _, _)| is_same(own))?;
        Some((&own.1, own.2))
    }
}

/// The drawing operators of one sheet.
fn page<'a>(sheet: &Sheet, fonts: &mut (Font<'a>, Font<'a>), logos: &Logos) -> Vec<u8> {
    let mut content = Content::new();
    content.set_line_join(LineJoinStyle::RoundJoin);
    if !sheet.shades.is_empty() {
        content.save_state();
        for shade in &sheet.shades {
            content.set_fill_gray(single(shade.grey));
            for outline in &shade.outlines {
                path(&mut content, outline);
                content.close_path();
            }
            content.fill_even_odd();
        }
        content.restore_state();
    }
    let is_under = |own: &&Picture| own.thing.is_some();
    for picture in sheet.pictures.iter().filter(is_under) {
        image(&mut content, picture, logos);
    }
    for area in &sheet.areas {
        path(&mut content, &area.corners);
        content.close_path().fill_nonzero();
    }
    // Wide lines last, so that thin ones do not cut into them.
    for kind in sheet.kinds().into_iter().rev() {
        if let Some(rgb) = kind.rgb() {
            let [r, g, b] = rgb.map(|channel| f32::from(channel) / 255.0);
            content.save_state().set_stroke_rgb(r, g, b);
        }
        take_pen(&mut content, kind.width(), kind.pattern());
        let lines = sheet.lines.iter();
        for line in lines.filter(|line| line.pen.is_none() && line.kind == kind) {
            path(&mut content, &line.points);
            content.stroke();
        }
        if kind.rgb().is_some() {
            content.restore_state();
        }
    }
    for pen in sheet.pens() {
        take_pen(&mut content, pen.width, pen.dash.pattern());
        for line in sheet.lines.iter().filter(|line| line.pen == Some(pen)) {
            path(&mut content, &line.points);
            content.stroke();
        }
    }
    for fill in &sheet.fills {
        path(&mut content, &fill.points);
        content.close_path().fill_nonzero();
    }
    for picture in sheet.pictures.iter().filter(|own| !is_under(own)) {
        image(&mut content, picture, logos);
    }
    content.begin_text();
    for text in &sheet.texts {
        let (font, name) = if text.bold {
            (&mut fonts.1, Name(b"B"))
        } else {
            (&mut fonts.0, Name(b"R"))
        };
        let (x, y) = point(text.at);
        content.set_font(name, single(text.height / CAPITAL * POINTS));
        content.set_text_matrix(if text.upright {
            [0.0, 1.0, -1.0, 0.0, x, y]
        } else {
            [1.0, 0.0, 0.0, 1.0, x, y]
        });
        content.show(Str(&font.encode(&text.content)));
    }
    content.end_text();
    content.finish().to_vec()
}

fn image(content: &mut Content, picture: &Picture, logos: &Logos) {
    if let Some((name, _)) = logos.of(&picture.logo) {
        let (x, y) = point(picture.at);
        let (width, height) = point(picture.size);
        content.save_state();
        content.transform([width, 0.0, 0.0, height, x, y]);
        content.x_object(Name(name.as_bytes()));
        content.restore_state();
    }
}

fn take_pen(content: &mut Content, width: f64, pattern: &[f64]) {
    content.set_line_width(single(width * POINTS));
    let dashes = pattern.iter().map(|length| single(length * POINTS));
    content.set_dash_pattern(dashes, 0.0);
    content.set_line_cap(if pattern.is_empty() {
        LineCapStyle::RoundCap
    } else {
        LineCapStyle::ButtCap
    });
}

fn path(content: &mut Content, points: &[DVec2]) {
    for (index, at) in points.iter().enumerate() {
        let (x, y) = point(*at);
        if index == 0 {
            content.move_to(x, y);
        } else {
            content.line_to(x, y);
        }
    }
}

fn point(at: DVec2) -> (f32, f32) {
    (single(at.x * POINTS), single(at.y * POINTS))
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "PDF takes single precision, far finer than any printer"
)]
fn single(value: f64) -> f32 {
    value as f32
}

fn references<const N: usize>(first: i32) -> [Ref; N] {
    std::array::from_fn(|index| Ref::new(first + i32::try_from(index).unwrap_or(0)))
}

fn packed(data: &[u8]) -> Result<Vec<u8>> {
    let failed = |_| DrawingError::Limit("memory for the PDF");
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data).map_err(failed)?;
    encoder.finish().map_err(failed)
}
