//! Draws a plan into a PNG file, for the examples `plan_png` and `plan_2d_png` of the plan readers.

use frato_io_dxf::{Color, DVec3, Drawing, Shape};

struct Canvas {
    w: usize,
    h: usize,
    px: Vec<u8>,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            px: vec![255; w * h * 3],
        }
    }

    fn set(&mut self, x: i64, y: i64, c: Color) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            let i = (y as usize * self.w + x as usize) * 3;
            self.px[i] = c.r;
            self.px[i + 1] = c.g;
            self.px[i + 2] = c.b;
        }
    }

    fn line(&mut self, a: (f64, f64), b: (f64, f64), c: Color) {
        let (mut x0, mut y0) = (a.0.round() as i64, a.1.round() as i64);
        let (x1, y1) = (b.0.round() as i64, b.1.round() as i64);
        if (x0 - x1).abs() > 100_000 || (y0 - y1).abs() > 100_000 {
            return;
        }
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
        let mut err = dx + dy;
        loop {
            self.set(x0, y0, c);
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }
}

/// Draws every visible element whose points `place` puts somewhere; it gets the layer and the point.
/// `window` is the part to show, left, bottom, right and top in the coordinates of `place`.
pub fn write_png(
    drawing: &Drawing,
    place: impl Fn(usize, DVec3) -> Option<(f64, f64)>,
    width: usize,
    window: Option<[f64; 4]>,
    out: &str,
) {
    // Curves become chains of points that stay within a millimetre.
    let tolerance = 1.0;
    let mut chains: Vec<(Vec<(f64, f64)>, Color)> = Vec::new();
    let mut marks: Vec<((f64, f64), Color)> = Vec::new();
    for e in &drawing.entities {
        if !drawing.layers[e.layer].visible {
            continue;
        }
        // White on a white sheet is drawn black.
        let c = if e.color == Color::WHITE {
            Color::rgb(0, 0, 0)
        } else {
            e.color
        };
        let mut chain = |points: Vec<DVec3>, c: Color| {
            let placed: Option<Vec<_>> = points.into_iter().map(|p| place(e.layer, p)).collect();
            chains.extend(placed.map(|points| (points, c)));
        };
        match &e.shape {
            Shape::Text(t) => {
                // A text is a small bar along its direction, as long as its letters.
                let letters = t.content.lines().map(|l| l.chars().count()).max();
                let length = t.height * 0.6 * t.width_factor * letters.unwrap_or(0) as f64;
                let along = DVec3::new(t.rotation.cos(), t.rotation.sin(), 0.0);
                let bar = vec![t.position, t.position + length * along];
                chain(bar, Color::rgb(0, 120, 0));
            }
            Shape::Point(p) => marks.extend(place(e.layer, *p).map(|p| (p, c))),
            shape => {
                for mut path in shape.to_paths(tolerance) {
                    if path.closed {
                        path.points.extend(path.points.first().copied());
                    }
                    chain(path.points, c);
                }
            }
        }
    }

    let mut frame = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let ends = marks.iter().map(|(p, _)| p);
    for &(x, y) in chains.iter().flat_map(|(points, _)| points).chain(ends) {
        frame = [
            frame[0].min(x),
            frame[1].min(y),
            frame[2].max(x),
            frame[3].max(y),
        ];
    }
    let [x0, y0, x1, y1] = window.unwrap_or(frame);
    let scale = (width as f64 - 20.0) / (x1 - x0);
    let height = (((y1 - y0) * scale) as usize + 20).clamp(40, 4000);
    let scale = scale.min((height as f64 - 20.0) / (y1 - y0));
    let map = |(x, y): (f64, f64)| {
        (
            10.0 + (x - x0) * scale,
            height as f64 - 10.0 - (y - y0) * scale,
        )
    };
    let mut canvas = Canvas::new(width, height);
    for (points, c) in &chains {
        for pair in points.windows(2) {
            canvas.line(map(pair[0]), map(pair[1]), *c);
        }
    }
    for &(p, c) in &marks {
        let (x, y) = map(p);
        canvas.line((x - 2.0, y), (x + 2.0, y), c);
        canvas.line((x, y - 2.0), (x, y + 2.0), c);
    }
    let file = std::fs::File::create(out).expect("cannot create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), width as u32, height as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().unwrap();
    writer.write_image_data(&canvas.px).unwrap();
    println!("wrote {out}");
}
