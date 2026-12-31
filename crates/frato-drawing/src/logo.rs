//! The logo of a firm: read from a PNG, JPEG or SVG file that nobody vouches for, and kept as plain pixels.
//!
//! Whatever comes in is decoded here and written anew as PNG, so nothing of the file itself gets into a sheet: no
//! remarks of the camera, no scripts, no links.

use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};

use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::{
    DynamicImage, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, Limits, RgbaImage,
};
use resvg::tiny_skia::{Path, PathSegment, Pixmap, Point, Rect, Transform};
use resvg::usvg;
use usvg::roxmltree;

/// Largest file with a logo, in bytes.
pub const MAX_LOGO_FILE: u64 = 10 << 20;
/// The longer side of what is kept, in pixels: 760 dots per inch where the logo is 40 mm wide.
const LONGEST: u32 = 1200;
/// The longest side of a picture that is read.
const MOST_SIDE: u32 = 20_000;
/// Memory for reading a picture.
const MOST_MEMORY: u64 = 400 << 20;
/// How many times longer than wide a logo may be.
const MOST_RATIO: f64 = 40.0;
/// Largest SVG, which is text.
const MOST_SVG: usize = 4 << 20;
/// Nodes of an SVG with everything a drawing program leaves in it, and the elements among them that are drawn.
const MOST_NODES: u32 = 100_000;
const MOST_ELEMENTS: usize = 5_000;
/// How deep an SVG may be nested.
const MOST_DEPTH: usize = 60;
/// Letters and numbers in all outlines, looked at before anything is made of them, and the pieces they may have then.
const MOST_WORDS: usize = 200_000;
const MOST_PIECES: usize = 30_000;
/// The style sheet of an SVG, in bytes, and what it may say times the elements it may be about.
const MOST_STYLE: usize = 64 << 10;
const MOST_STYLED: usize = 2_000_000;
/// How often the whole picture may be painted over: about half a second. The rest says how many times that something else
/// counts, as measured: a pixel that is see-through, one of a gradient and each of its steps, one of a see-through group, a
/// piece of an outline from top to bottom, and a line right across.
const MOST_PAINT: f64 = 200.0;
const SEE_THROUGH: f64 = 13.0;
const GRADIENT: f64 = 20.0;
const STEP: f64 = 1.3;
const LAYER: f64 = 21.0;
const PIECE: f64 = 0.03;
const LINE: f64 = 0.4;

/// The longer side of what is kept of a picture on a plan, and most pixels that it may have.
const LONGEST_PICTURE: u32 = 2400;
const MOST_PIXELS: u64 = 20_000_000;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG: &[u8] = b"\xff\xd8\xff";

/// Why a file cannot be a logo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LogoError {
    #[error("this is no PNG, JPEG or SVG picture")]
    Unknown,
    #[error("the picture is damaged")]
    Damaged,
    #[error("the picture is too large: at most 10 MB and 20000 pixels a side")]
    TooLarge,
    #[error("the picture is more than 40 times as long as it is wide")]
    TooLong,
    #[error("there is nothing to be seen in the picture")]
    Empty,
    #[error("the SVG contains a script")]
    Script,
    #[error("the SVG refers to something outside of the file")]
    Outside,
    #[error("the SVG contains text; turn the text into paths, or save the logo as PNG")]
    Letters,
    #[error(
        "the SVG contains more than shapes, lines and gradients, such as a picture, a pattern, a mask or dashes; save the logo as PNG"
    )]
    Effects,
    #[error("the SVG is too complicated; save the logo as PNG")]
    TooMuch,
}

impl LogoError {
    /// The same in German.
    pub fn german(self) -> &'static str {
        match self {
            Self::Unknown => "Das ist kein PNG-, JPEG- oder SVG-Bild",
            Self::Damaged => "Das Bild ist beschädigt",
            Self::TooLarge => "Das Bild ist zu groß: höchstens 10 MB und 20000 Pixel je Seite",
            Self::TooLong => "Das Bild ist mehr als 40-mal so lang wie breit",
            Self::Empty => "Auf dem Bild ist nichts zu sehen",
            Self::Script => "Die SVG-Datei enthält ein Skript",
            Self::Outside => "Die SVG-Datei verweist auf etwas außerhalb der Datei",
            Self::Letters => {
                "Die SVG-Datei enthält Text; den Text in Pfade umwandeln oder das Logo als PNG speichern"
            }
            Self::Effects => {
                "Die SVG-Datei enthält mehr als Formen, Linien und Verläufe, zum Beispiel ein Bild, ein Muster, eine Maske oder Striche; das Logo als PNG speichern"
            }
            Self::TooMuch => "Die SVG-Datei ist zu aufwendig; das Logo als PNG speichern",
        }
    }
}

/// A logo as pixels, with what is see-through.
#[derive(Clone, PartialEq, Eq)]
pub struct Logo {
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// Red, green, blue and how solid, a byte each, row by row from the top.
    pub(crate) rgba: Vec<u8>,
    png: Vec<u8>,
}

impl std::fmt::Debug for Logo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Logo({} × {})", self.width, self.height)
    }
}

impl Logo {
    /// Reads a photo or a scan for a plan: a PNG or JPEG file with at most 20 million pixels. It keeps more of them than
    /// a logo does.
    pub fn read_picture(bytes: &[u8]) -> Result<Self, LogoError> {
        if !(bytes.starts_with(PNG) || bytes.starts_with(JPEG)) {
            return Err(LogoError::Unknown);
        }
        Self::of(bytes, (LONGEST_PICTURE, MOST_PIXELS))
    }

    /// Reads the bytes of a file; what they are is seen from the bytes and not from a name.
    pub fn read(bytes: &[u8]) -> Result<Self, LogoError> {
        Self::of(bytes, (LONGEST, u64::MAX))
    }

    /// `limits` are the longer side that is kept of pixels, and how many there may be.
    fn of(bytes: &[u8], limits: (u32, u64)) -> Result<Self, LogoError> {
        if u64::try_from(bytes.len()).map_or(true, |size| size > MAX_LOGO_FILE) {
            return Err(LogoError::TooLarge);
        }
        // The readers are made for hostile files; should one of them fail all the same, only the logo is lost.
        let read = catch_unwind(AssertUnwindSafe(|| {
            if bytes.starts_with(PNG) {
                of_pixels(bytes, ImageFormat::Png, limits)
            } else if bytes.starts_with(JPEG) {
                if !is_whole_jpeg(bytes) {
                    return Err(LogoError::Damaged);
                }
                of_pixels(bytes, ImageFormat::Jpeg, limits)
            } else {
                of_svg(bytes)
            }
        }));
        let image = read.unwrap_or(Err(LogoError::Damaged))?;
        if image.pixels().all(|pixel| pixel.0[3] < 8) {
            return Err(LogoError::Empty);
        }
        let (width, height) = image.dimensions();
        let rgba = image.into_raw();
        let mut png = Vec::new();
        PngEncoder::new(&mut png)
            .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
            .map_err(|_| LogoError::Damaged)?;
        Ok(Self {
            width,
            height,
            rgba,
            png,
        })
    }

    /// The logo as a PNG file.
    pub fn png(&self) -> &[u8] {
        &self.png
    }

    /// Width and height in pixels.
    pub fn size(&self) -> [u32; 2] {
        [self.width, self.height]
    }

    /// The pixels from the top left: red, green, blue and how solid.
    pub fn pixels(&self) -> &[u8] {
        &self.rgba
    }
}

/// The size that is kept of a picture.
fn kept(width: f64, height: f64, may_grow: bool, longest: u32) -> Result<(u32, u32), LogoError> {
    let (long, short) = (width.max(height), width.min(height));
    if !(short > 0.0 && long.is_finite()) {
        return Err(LogoError::Damaged);
    }
    if long / short > MOST_RATIO {
        return Err(LogoError::TooLong);
    }
    let zoom = f64::from(longest) / long;
    let zoom = if may_grow { zoom } else { zoom.min(1.0) };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "at most `longest`"
    )]
    let side = |length: f64| (length * zoom).round().max(1.0) as u32;
    Ok((side(width), side(height)))
}

fn of_pixels(
    bytes: &[u8],
    format: ImageFormat,
    (longest, most): (u32, u64),
) -> Result<RgbaImage, LogoError> {
    let failed = |error: image::ImageError| match error {
        image::ImageError::Limits(_) => LogoError::TooLarge,
        _ => LogoError::Damaged,
    };
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MOST_SIDE);
    limits.max_image_height = Some(MOST_SIDE);
    limits.max_alloc = Some(MOST_MEMORY);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(failed)?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > most {
        return Err(LogoError::TooLarge);
    }
    let (across, up) = kept(f64::from(width), f64::from(height), false, longest)?;
    if decoder.total_bytes() > MOST_MEMORY {
        return Err(LogoError::TooLarge);
    }
    let turn = decoder.orientation();
    let mut image = DynamicImage::from_decoder(decoder).map_err(failed)?;
    if (across, up) != (width, height) {
        // Pixels that are not to be seen must not colour their neighbours.
        let mut solid = image.into_rgba8();
        for pixel in solid.pixels_mut() {
            let [r, g, b, a] = pixel.0;
            pixel.0 = [weighted(r, a), weighted(g, a), weighted(b, a), a];
        }
        let mut small = image::imageops::resize(&solid, across, up, FilterType::Triangle);
        for pixel in small.pixels_mut() {
            pixel.0 = plain(pixel.0);
        }
        image = DynamicImage::ImageRgba8(small);
    }
    if let Ok(turn) = turn {
        image.apply_orientation(turn);
    }
    Ok(image.into_rgba8())
}

/// Whether the end of the picture is there; the reader fills up what is missing with grey.
fn is_whole_jpeg(bytes: &[u8]) -> bool {
    let mut at = 2;
    while let Some([first, kind]) = bytes.get(at..at + 2) {
        at += match (first, kind) {
            (0xff, 0xd9) => return true,
            // Fill bytes, and marks without anything behind them.
            (0xff, 0xff) => 1,
            (0xff, 0x01 | 0xd0..=0xd7) => 2,
            (0xff, 0x02..) => match bytes.get(at + 2..at + 4) {
                Some([high, low]) => 2 + usize::from(u16::from_be_bytes([*high, *low])),
                _ => return false,
            },
            // The picture itself. In it 0xff stands before a zero.
            _ => 1,
        };
    }
    false
}

fn weighted(value: u8, solid: u8) -> u8 {
    u8::try_from((u32::from(value) * u32::from(solid) + 127) / 255).unwrap_or(u8::MAX)
}

/// Takes back what [`weighted`] did.
fn plain([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    let back = |value: u8| match u32::from(a) {
        0 => 0,
        a => u8::try_from((u32::from(value) * 255 + a / 2) / a).unwrap_or(u8::MAX),
    };
    [back(r), back(g), back(b), a]
}

fn of_svg(bytes: &[u8]) -> Result<RgbaImage, LogoError> {
    let text = std::str::from_utf8(bytes).map_err(|_| LogoError::Unknown)?;
    let text = text.trim_start_matches('\u{feff}').trim_start();
    if !text.starts_with('<') {
        return Err(LogoError::Unknown);
    }
    if text.len() > MOST_SVG {
        return Err(LogoError::TooLarge);
    }
    if text.contains("<!ENTITY") {
        return Err(LogoError::Effects);
    }
    let options = roxmltree::ParsingOptions {
        // Drawing programs name the kind of document in one. Entities are refused below.
        allow_dtd: true,
        nodes_limit: MOST_NODES,
        ..roxmltree::ParsingOptions::default()
    };
    let document = roxmltree::Document::parse_with_options(text, options);
    let document = document.map_err(|error| match error {
        roxmltree::Error::NodesLimitReached => LogoError::TooMuch,
        _ => LogoError::Damaged,
    })?;
    if document.root_element().tag_name().name() != "svg" {
        return Err(LogoError::Unknown);
    }
    look_through(&document)?;
    // Built together with the examples of walls and roofs, resvg can set text and has a second field here.
    #[allow(clippy::needless_update, reason = "only without that field")]
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _, _| None),
            resolve_string: Box::new(|_, _, _| None),
        },
        ..usvg::Resolvers::default()
    };
    let tree = usvg::Tree::from_xmltree(&document, &usvg::Options::default(), &resolvers)
        .map_err(|_| LogoError::Damaged)?;
    let size = tree.size();
    let (width, height) = kept(
        f64::from(size.width()),
        f64::from(size.height()),
        true,
        LONGEST,
    )?;
    let mut work = Work::default();
    work.add(tree.root(), Area::of(size.width(), size.height()))?;
    let mut pixels = Pixmap::new(width, height).ok_or(LogoError::Damaged)?;
    #[expect(clippy::cast_precision_loss, reason = "at most LONGEST")]
    let zoom = Transform::from_scale(width as f32 / size.width(), height as f32 / size.height());
    resvg::render(&tree, zoom, &mut pixels.as_mut());
    let mut rgba = pixels.take();
    for pixel in rgba.as_chunks_mut::<4>().0 {
        *pixel = plain(*pixel);
    }
    RgbaImage::from_raw(width, height, rgba).ok_or(LogoError::Damaged)
}

const SVG: &str = "http://www.w3.org/2000/svg";

/// Lets through what a logo is made of, and nothing else: paths and simple shapes in groups, filled and drawn around, and
/// gradients. What makes a small file cost much, such as uses, markers, patterns and masks, does not get to the reader.
fn look_through(document: &roxmltree::Document<'_>) -> Result<(), LogoError> {
    let (mut elements, mut words, mut styles) = (0, 0, 0);
    let root = document.root_element();
    // The elements still to be looked at, with their depths.
    let mut open = vec![(root, 1)];
    while let Some((node, depth)) = open.pop() {
        let name = node.tag_name().name();
        if matches!(name, "script" | "handler" | "listener") {
            return Err(LogoError::Script);
        }
        for own in node.attributes() {
            check_attribute(own.name(), own.value())?;
        }
        // What a drawing program keeps for itself is not read by anybody.
        let is_foreign = !matches!(node.tag_name().namespace(), None | Some(SVG));
        if is_foreign || matches!(name, "title" | "desc" | "metadata") {
            continue;
        }
        match name {
            "svg" if node == root => {}
            "g" | "defs" | "path" | "rect" | "circle" | "ellipse" | "line" | "polyline"
            | "polygon" | "linearGradient" | "radialGradient" | "stop" => {}
            "style" => styles += check_style(&node)?,
            "text" | "tspan" | "textPath" => return Err(LogoError::Letters),
            _ => return Err(LogoError::Effects),
        }
        for outline in ["d", "points"] {
            words += node.attribute(outline).map_or(0, count_words);
        }
        elements += 1;
        if depth > MOST_DEPTH
            || words > MOST_WORDS
            || elements > MOST_ELEMENTS
            || styles * elements > MOST_STYLED
        {
            return Err(LogoError::TooMuch);
        }
        let below = node.children().filter(roxmltree::Node::is_element);
        open.extend(below.map(|node| (node, depth + 1)));
    }
    Ok(())
}

fn check_attribute(name: &str, value: &str) -> Result<(), LogoError> {
    let value = value.trim();
    let start = value.get(..11).unwrap_or_default();
    if name.starts_with("on") || start.eq_ignore_ascii_case("javascript:") {
        return Err(LogoError::Script);
    }
    let is_link = name == "href" && !value.is_empty();
    if leads_outside(value) || is_link && !value.starts_with('#') && !value.starts_with("data:") {
        return Err(LogoError::Outside);
    }
    Ok(())
}

/// How much a style sheet says. Its selectors have to be plain, such as `.st0` or `path.wood`: others can take for ever to
/// be compared with the elements.
fn check_style(node: &roxmltree::Node<'_, '_>) -> Result<usize, LogoError> {
    let mut text = String::new();
    for own in node.descendants().filter_map(|own| own.text()) {
        text.push_str(own);
        if text.len() > MOST_STYLE {
            return Err(LogoError::TooMuch);
        }
    }
    if text.contains("@import") || leads_outside(&text) {
        return Err(LogoError::Outside);
    }
    let mut plain = String::new();
    let mut rest = text.as_str();
    while let Some((before, behind)) = rest.split_once("/*") {
        plain.push_str(before);
        rest = behind.split_once("*/").map_or("", |(_, behind)| behind);
    }
    plain.push_str(rest);
    if plain.contains(['@', '\\', '"', '\'', '<']) {
        return Err(LogoError::Effects);
    }
    let is_plain = |selector: &str| {
        let letters = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '#' | '-' | '_');
        let selector = selector.trim();
        selector == "*" || !selector.is_empty() && selector.chars().all(letters)
    };
    let mut count = 0;
    for rule in plain.split('}').filter(|rule| !rule.trim().is_empty()) {
        let (selectors, values) = rule.split_once('{').ok_or(LogoError::Effects)?;
        for selector in selectors.split(',') {
            if !is_plain(selector) {
                return Err(LogoError::Effects);
            }
            count += 1 + values.matches(':').count();
        }
    }
    Ok(count)
}

/// At least as many as there are letters and numbers in an outline.
fn count_words(outline: &str) -> usize {
    let (mut count, mut in_number) = (0, false);
    for letter in outline.bytes() {
        // Numbers may stand without a space where a sign or a second point begins the next one.
        let goes_on = in_number && (letter.is_ascii_digit() || matches!(letter, b'e' | b'E'));
        in_number = goes_on || matches!(letter, b'0'..=b'9' | b'.' | b'-' | b'+');
        count += usize::from(!goes_on && !matches!(letter, b' ' | b',' | b'\n' | b'\r' | b'\t'));
    }
    count
}

/// Whether one of the `url(…)` in a text is no place in the same file.
fn leads_outside(text: &str) -> bool {
    let targets = text.split("url(").skip(1);
    let mut targets = targets.map(|rest| rest.trim_start_matches([' ', '"', '\'']));
    targets.any(|target| !target.starts_with('#'))
}

/// The part of an SVG that is seen, in its own units.
#[derive(Clone, Copy)]
struct Area {
    width: f64,
    height: f64,
}

impl Area {
    fn of(width: f32, height: f32) -> Self {
        Self {
            width: f64::from(width),
            height: f64::from(height),
        }
    }

    /// Which share of it a box covers; all of it if nobody knows.
    fn share(self, own: Option<Rect>) -> f64 {
        let Some(own) = own else {
            return 1.0;
        };
        let along = |low: f32, high: f32, whole: f64| {
            let (low, high) = (f64::from(low).max(0.0), f64::from(high).min(whole));
            ((high - low) / whole).max(0.0)
        };
        along(own.left(), own.right(), self.width) * along(own.top(), own.bottom(), self.height)
    }
}

impl Area {
    /// How long the pieces of an outline are, together, where 1 is right across. Each is `reach` longer.
    fn lengths(self, outline: &Path, reach: f64) -> f64 {
        let mut from = Point::zero();
        let mut whole = 0.0;
        for piece in outline.segments() {
            let points = match piece {
                PathSegment::MoveTo(to) => {
                    from = to;
                    continue;
                }
                PathSegment::Close => continue,
                PathSegment::LineTo(to) => [to; 3],
                PathSegment::QuadTo(over, to) => [over, to, to],
                PathSegment::CubicTo(one, two, to) => [one, two, to],
            };
            let ends = |axis: fn(&Point) -> f32, size: f64| {
                let start = f64::from(axis(&from));
                let all = points.iter().map(|point| f64::from(axis(point)));
                let (low, high) = all.fold((start, start), |(a, b), at| (a.min(at), b.max(at)));
                ((high.min(size) - low.max(0.0) + reach) / size).clamp(0.0, 1.0)
            };
            whole += ends(|own| own.x, self.width).max(ends(|own| own.y, self.height));
            [_, _, from] = points;
        }
        whole
    }
}

/// What drawing an SVG costs, counted on what the reader has made of it.
#[derive(Default)]
struct Work {
    pieces: usize,
    /// How often the whole picture is painted over.
    paint: f64,
}

impl Work {
    /// Refuses as soon as it is too much, and what [`look_through`] should have kept away.
    fn add(&mut self, group: &usvg::Group, seen: Area) -> Result<(), LogoError> {
        let is_plain = group.clip_path().is_none()
            && group.mask().is_none()
            && group.filters().is_empty()
            && group.blend_mode() == usvg::BlendMode::Normal;
        if !is_plain {
            return Err(LogoError::Effects);
        }
        for node in group.children() {
            match node {
                usvg::Node::Group(group) => self.add(group, seen)?,
                usvg::Node::Path(path) => self.add_path(path, seen)?,
                usvg::Node::Image(_) | usvg::Node::Text(_) => return Err(LogoError::Effects),
            }
        }
        if group.should_isolate() {
            let own = group.abs_layer_bounding_box().map(|own| own.to_rect());
            self.paint += LAYER * seen.share(own);
        }
        self.check()
    }

    fn add_path(&mut self, path: &usvg::Path, seen: Area) -> Result<(), LogoError> {
        self.pieces += path.data().len();
        // The size of a line is measured on its outline, so its pieces have to be few enough first.
        self.check()?;
        let outline = path.data().clone().transform(path.abs_transform());
        let outline = outline.ok_or(LogoError::Damaged)?;
        if let Some(fill) = path.fill() {
            let paint = of_paint(fill.paint(), fill.opacity());
            self.paint += paint * seen.share(path.abs_bounding_box());
            self.paint += PIECE * seen.lengths(&outline, 0.0);
        }
        if let Some(line) = path.stroke() {
            if line.dasharray().is_some() {
                return Err(LogoError::Effects);
            }
            let paint = of_paint(line.paint(), line.opacity());
            // A pointed corner reaches farther than the line is wide.
            let point = match line.linejoin() {
                usvg::LineJoin::Miter | usvg::LineJoin::MiterClip => line.miterlimit().get(),
                usvg::LineJoin::Round | usvg::LineJoin::Bevel => 1.0,
            };
            let own = path.abs_transform();
            let zoom = own.sx.hypot(own.ky).max(own.kx.hypot(own.sy));
            let reach = f64::from(line.width().get() * zoom * point);
            self.paint += LINE * seen.lengths(&outline, reach);
            self.check()?;
            self.paint += paint * seen.share(path.abs_stroke_bounding_box());
        }
        self.check()
    }

    fn check(&self) -> Result<(), LogoError> {
        if self.pieces > MOST_PIECES || self.paint > MOST_PAINT {
            return Err(LogoError::TooMuch);
        }
        Ok(())
    }
}

/// What a pixel costs. For a gradient all its steps are looked through.
fn of_paint(paint: &usvg::Paint, opacity: usvg::Opacity) -> f64 {
    let steps = match paint {
        usvg::Paint::Color(_) if opacity.get() < 1.0 => return SEE_THROUGH,
        usvg::Paint::Color(_) => return 1.0,
        usvg::Paint::LinearGradient(gradient) => gradient.stops().len(),
        usvg::Paint::RadialGradient(gradient) => gradient.stops().len(),
        usvg::Paint::Pattern(_) => return f64::INFINITY,
    };
    GRADIENT + STEP * f64::from(u32::try_from(steps).unwrap_or(u32::MAX))
}
