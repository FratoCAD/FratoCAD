//! Draws the icon files from the SVG masters in `crates/fratocad/assets`.
//!
//! Output, next to the masters: `<name>.ico` (16 to 256 pixels), `png/<name>-<size>.png` and, for
//! the app icon, `window-icon.rgba` (64 x 64, raw) which the window takes through `include_bytes!`.
//! Up to [`SMALL`] pixels `<name>-small.svg` is drawn: the gap between rafter and purlin closes there.

use std::path::Path;

use resvg::{tiny_skia, usvg};

use crate::util::{self, Context, Res};

/// The sizes inside an ICO file: the ones Windows asks for at 100 to 250 percent scaling and more.
pub const ICO_SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];
/// The sizes kept as PNG files, for looking at and for web pages.
pub const PNG_SIZES: [u32; 4] = [16, 32, 48, 256];
pub const WINDOW_SIZE: u32 = 64;
/// The masters, by file name without extension.
pub const MASTERS: [&str; 2] = ["fratocad", "frato-file"];
/// The largest size that takes the simpler drawing.
const SMALL: u32 = 24;

/// Both drawings of an icon.
struct Master {
    large: String,
    small: String,
}

impl Master {
    fn read(assets: &Path, name: &str) -> Res<Self> {
        Ok(Self {
            large: util::read_text(&assets.join(format!("{name}.svg")))?,
            small: util::read_text(&assets.join(format!("{name}-small.svg")))?,
        })
    }

    fn render(&self, size: u32) -> Res<Vec<u8>> {
        let is_small = size <= SMALL;
        render(if is_small { &self.small } else { &self.large }, size)
    }
}

/// Draws an SVG as straight (not premultiplied) RGBA, `size` pixels square.
pub fn render(svg: &str, size: u32) -> Res<Vec<u8>> {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), &usvg::Resolvers::default())
        .context("reading the SVG")?;
    let mut pixmap = tiny_skia::Pixmap::new(size, size).ok_or("icon size is zero")?;
    let width = tree.size().width();
    if width <= 0.0 {
        return Err("the SVG has no width".into());
    }
    #[allow(clippy::cast_precision_loss)]
    let scale = size as f32 / width;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let mut rgba = Vec::with_capacity(pixmap.pixels().len() * 4);
    for pixel in pixmap.pixels() {
        let colour = pixel.demultiply();
        rgba.extend_from_slice(&[colour.red(), colour.green(), colour.blue(), colour.alpha()]);
    }
    Ok(rgba)
}

pub fn png_bytes(rgba: &[u8], size: u32) -> Res<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, size, size);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().context("writing a PNG header")?;
    writer.write_image_data(rgba).context("writing a PNG")?;
    writer.finish().context("finishing a PNG")?;
    Ok(out)
}

/// An ICO file with every size of [`ICO_SIZES`], each stored as PNG.
fn ico_bytes(master: &Master) -> Res<Vec<u8>> {
    let mut directory = ico::IconDir::new(ico::ResourceType::Icon);
    for size in ICO_SIZES {
        let rgba = master.render(size)?;
        let image = ico::IconImage::from_rgba_data(size, size, rgba);
        let entry = ico::IconDirEntry::encode_as_png(&image).context("encoding an icon size")?;
        directory.add_entry(entry);
    }
    let mut out = Vec::new();
    directory.write(&mut out).context("writing the ICO")?;
    Ok(out)
}

pub fn assets() -> std::path::PathBuf {
    util::root().join("crates/fratocad/assets")
}

pub fn run() -> Res<()> {
    let assets = assets();
    for name in MASTERS {
        let master = Master::read(&assets, name)?;
        util::write(&assets.join(format!("{name}.ico")), &ico_bytes(&master)?)?;
        for size in PNG_SIZES {
            let png = png_bytes(&master.render(size)?, size)?;
            util::write(&assets.join(format!("png/{name}-{size}.png")), &png)?;
        }
        if name == MASTERS[0] {
            util::write(
                &assets.join("window-icon.rgba"),
                &master.render(WINDOW_SIZE)?,
            )?;
        }
        println!("icons: {name}.ico and PNG sizes written");
    }
    let sheet = target_dir()?.join("package/icon-preview.png");
    preview(&assets, &sheet)?;
    println!("icons: preview sheet {}", sheet.display());
    Ok(())
}

/// The cargo target folder (it honours `CARGO_TARGET_DIR`).
pub fn target_dir() -> Res<std::path::PathBuf> {
    let metadata = cargo_metadata_no_deps()?;
    metadata
        .get("target_directory")
        .and_then(|value| value.as_str())
        .map(std::path::PathBuf::from)
        .ok_or_else(|| "cargo metadata names no target directory".to_owned())
}

pub fn cargo_metadata_no_deps() -> Res<serde_json::Value> {
    let bytes = util::cargo_output(&["metadata", "--format-version", "1", "--no-deps"])?;
    serde_json::from_slice(&bytes).context("reading cargo metadata")
}

/// A sheet for looking at: both icons on a dark and a light ground, small sizes magnified.
fn preview(assets: &Path, out: &Path) -> Res<()> {
    const GAP: usize = 12;
    // (size, magnification)
    const CELLS: [(u32, usize); 6] = [(16, 1), (16, 8), (32, 4), (48, 3), (24, 5), (256, 1)];
    let grounds: [[u8; 3]; 2] = [[0x20, 0x20, 0x20], [0xf3, 0xf3, 0xf3]];
    let row_height = 256 + GAP;
    let width = GAP
        + CELLS
            .iter()
            .map(|(size, zoom)| *size as usize * zoom + GAP)
            .sum::<usize>();
    let rows = MASTERS.len() * grounds.len();
    let height = rows * row_height + GAP;
    let mut canvas = vec![0u8; width * height * 4];
    let mut row = 0usize;
    for name in MASTERS {
        let master = Master::read(assets, name)?;
        for ground in grounds {
            let top = GAP + row * row_height;
            fill(&mut canvas, width, top, row_height, ground);
            let mut left = GAP;
            for (size, zoom) in CELLS {
                let rgba = master.render(size)?;
                blit(
                    &mut canvas,
                    width,
                    &rgba,
                    size as usize,
                    zoom,
                    left,
                    top,
                    ground,
                );
                left += size as usize * zoom + GAP;
            }
            row += 1;
        }
    }
    let wide = u32::try_from(width).context("sheet width")?;
    let high = u32::try_from(height).context("sheet height")?;
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, wide, high);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().context("sheet header")?;
    writer.write_image_data(&canvas).context("sheet data")?;
    writer.finish().context("sheet end")?;
    util::write(out, &bytes)
}

fn fill(canvas: &mut [u8], width: usize, top: usize, height: usize, ground: [u8; 3]) {
    let start = top.saturating_sub(6) * width * 4;
    let end = ((top + height).saturating_sub(6) * width * 4).min(canvas.len());
    if let Some(area) = canvas.get_mut(start..end) {
        for pixel in area.as_chunks_mut::<4>().0 {
            *pixel = [ground[0], ground[1], ground[2], 255];
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn blit(
    canvas: &mut [u8],
    width: usize,
    rgba: &[u8],
    size: usize,
    zoom: usize,
    left: usize,
    top: usize,
    ground: [u8; 3],
) {
    for y in 0..size * zoom {
        for x in 0..size * zoom {
            let source = ((y / zoom) * size + x / zoom) * 4;
            let target = ((top + y) * width + left + x) * 4;
            let (Some(pixel), Some(slot)) = (
                rgba.get(source..source + 4),
                canvas.get_mut(target..target + 4),
            ) else {
                continue;
            };
            let alpha = u32::from(pixel.get(3).copied().unwrap_or(0));
            for channel in 0..3 {
                let front = u32::from(pixel.get(channel).copied().unwrap_or(0));
                let back = u32::from(ground.get(channel).copied().unwrap_or(0));
                let mixed = (front * alpha + back * (255 - alpha) + 127) / 255;
                if let Some(out) = slot.get_mut(channel) {
                    *out = u8::try_from(mixed).unwrap_or(255);
                }
            }
            if let Some(out) = slot.get_mut(3) {
                *out = 255;
            }
        }
    }
}
