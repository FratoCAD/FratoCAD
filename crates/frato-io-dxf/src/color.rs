/// A colour as the file shows it, red, green and blue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const WHITE: Color = Color {
        r: 255,
        g: 255,
        b: 255,
    };

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// The colour of an AutoCAD colour index (1 to 255). Index 7 is white here; a viewer on a
    /// white sheet shows it black. Index 0 (by block) and 256 (by layer) are no colours of their
    /// own and give white.
    ///
    /// The nine basic colours and the six greys are fixed. The 216 between follow the rule that
    /// the palette is built by: 24 hues in steps of 15 degrees, each in five strengths and a full
    /// and a half saturated variant.
    pub fn from_index(index: u16) -> Self {
        match index {
            1 => Self::rgb(255, 0, 0),
            2 => Self::rgb(255, 255, 0),
            3 => Self::rgb(0, 255, 0),
            4 => Self::rgb(0, 255, 255),
            5 => Self::rgb(0, 0, 255),
            6 => Self::rgb(255, 0, 255),
            8 => Self::rgb(65, 65, 65),
            9 => Self::rgb(128, 128, 128),
            10..=249 => {
                let k = index - 10;
                let hue = f64::from(k / 10) * 15.0;
                let step = k % 10;
                const STRENGTH: [f64; 5] = [1.0, 0.8, 0.6, 0.5, 0.3];
                let value = STRENGTH.get(usize::from(step / 2)).copied().unwrap_or(1.0);
                let sat = if step.is_multiple_of(2) { 1.0 } else { 0.5 };
                hsv(hue, sat, value)
            }
            250..=255 => {
                const GREYS: [u8; 6] = [51, 91, 132, 173, 214, 255];
                let g = GREYS.get(usize::from(index - 250)).copied().unwrap_or(255);
                Self::rgb(g, g, g)
            }
            _ => Self::WHITE,
        }
    }
}

fn hsv(h: f64, s: f64, v: f64) -> Color {
    let c = v * s;
    let hp = h / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let to = |f: f64| ((f + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color::rgb(to(r), to(g), to(b))
}

/// What a file says about the colour of a layer or element, before it is resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColorSpec {
    ByLayer,
    ByBlock,
    Fixed(Color),
}

impl ColorSpec {
    /// From group 62 (and 420 for a true colour).
    pub(crate) fn from_groups(index: Option<i64>, true_color: Option<i64>) -> Self {
        if let Some(rgb) = true_color
            && (0..=0xFF_FFFF).contains(&rgb)
        {
            return Self::Fixed(Color::rgb(
                ((rgb >> 16) & 0xFF) as u8,
                ((rgb >> 8) & 0xFF) as u8,
                (rgb & 0xFF) as u8,
            ));
        }
        match index {
            None | Some(256) => Self::ByLayer,
            Some(0) => Self::ByBlock,
            Some(i) => {
                let i = i.unsigned_abs();
                match u16::try_from(i) {
                    Ok(i) if (1..=255).contains(&i) => Self::Fixed(Color::from_index(i)),
                    _ => Self::ByLayer,
                }
            }
        }
    }
}
