//! Small pictures of what materials show, as the view draws them. `assets/grains.png` is made from the
//! view itself by the example `grains` of `frato-viewport`.

use std::io::Cursor;
use std::sync::OnceLock;

use egui::{Color32, ColorImage, Context, Id, TextureHandle, TextureOptions};

/// In pixels. On the screen a picture has half of it in points, so that it is sharp on fine screens too.
const SIZE: [usize; 2] = [128, 56];
/// Which picture in the file is that of which pattern: `Pattern::ALL` of `frato-materials`, by their keys.
const GRAINS: [&str; 20] = [
    "plain", "timber", "glued", "planks", "strands", "board", "wool", "felt", "beads", "foam",
    "brick", "sandlime", "aerated", "veneer", "chips", "cross", "concrete", "plaster", "gravel",
    "gypsum",
];

/// How much of its colour a pixel has, 128 for all of it. Empty if the file cannot be read.
fn shades() -> &'static [u8] {
    static SHADES: OnceLock<Vec<u8>> = OnceLock::new();
    SHADES.get_or_init(|| {
        let file = Cursor::new(include_bytes!("../assets/grains.png"));
        let read = || {
            let mut reader = png::Decoder::new(file).read_info().ok()?;
            let mut shades = vec![0; reader.output_buffer_size()?];
            reader.next_frame(&mut shades).ok()?;
            Some(shades)
        };
        read().unwrap_or_default()
    })
}

/// `#c9a56b`; softwood if it is none.
fn colour(text: &str) -> [u8; 3] {
    const SOFTWOOD: [u8; 3] = [0xcc, 0x9e, 0x66];
    let hex = Color32::from_hex(text.trim());
    hex.map_or(SOFTWOOD, |colour| [colour.r(), colour.g(), colour.b()])
}

fn image(grain: &str, colour: [u8; 3]) -> ColorImage {
    let [width, height] = SIZE;
    let length = width * height * 3;
    let at = GRAINS.iter().position(|known| *known == grain);
    let own = at.and_then(|at| shades().get(at * length..(at + 1) * length));
    let pixel = |shade: &[u8]| {
        let [r, g, b] = std::array::from_fn(|i| {
            let share = shade.get(i).copied().unwrap_or(128);
            let whole = colour.get(i).copied().unwrap_or_default();
            (u32::from(whole) * u32::from(share) / 128).min(255) as u8
        });
        Color32::from_rgb(r, g, b)
    };
    let pixels = match own {
        Some(own) => own
            .as_chunks::<3>()
            .0
            .iter()
            .map(|shade| pixel(shade))
            .collect(),
        None => vec![pixel(&[]); width * height],
    };
    ColorImage::new(SIZE, pixels)
}

/// The picture of a grain in the colour of a material, to be shown in half its size.
pub(crate) fn picture(ctx: &Context, grain: &str, colour_text: &str) -> TextureHandle {
    let colour = colour(colour_text);
    let id = Id::unique(("grain", grain, colour));
    let known = ctx.data(|data| data.get_temp::<TextureHandle>(id));
    known.unwrap_or_else(|| {
        let name = format!("grain {grain}");
        let texture = ctx.load_texture(name, image(grain, colour), TextureOptions::LINEAR);
        ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
        texture
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_grain_has_a_picture_of_its_own_in_the_colour_of_the_material() {
        let colour = [150, 100, 50];
        let mut seen: Vec<ColorImage> = Vec::new();
        for grain in GRAINS {
            let image = image(grain, colour);
            assert_eq!(image.pixels().len(), SIZE[0] * SIZE[1], "{grain}");
            // As a whole it is as bright as the colour, or nearly.
            let sum: f64 = image
                .pixels()
                .iter()
                .map(|pixel| f64::from(pixel.r()))
                .sum();
            let mean = sum / image.pixels().len() as f64;
            assert!((mean - 150.0).abs() < 12.0, "{grain}: {mean}");
            let is_flat = image.pixels().iter().all(|p| p.r().abs_diff(150) < 2);
            assert_eq!(is_flat, grain == "plain", "{grain}");
            assert!(!seen.contains(&image), "{grain}");
            seen.push(image);
        }
    }
}
