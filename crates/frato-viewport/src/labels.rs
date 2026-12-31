//! The lettering of the view: dimension lines, markers and the bubbles of the grid axes, as flat
//! shapes on the screen. The renderer draws them into the picture itself, so that a picture without
//! a window shows them, too.

use egui::epaint::{FontId, FontsView, Shape, Stroke};
use egui::{Color32, Pos2, Rect, Vec2, pos2, vec2};
use frato_geom::{DVec2, DVec3, PlaneText};

use crate::aids::{Aid, AidColor, AidShape, clipped};
use crate::camera::{Camera, Projection, Projector};
use crate::notes::{Caption, Dimension, Marker};
use crate::picking::{Target, TargetHit};
use crate::scene::{Highlight, Scene};
use crate::theme::{Rgb, Theme};

const TEXT: f32 = 13.0;
/// The badge of a marker stands this far above its place.
const STEM: f32 = 24.0;
const BADGE: f32 = 10.0;
const BUBBLE: f32 = 12.0;
const ARROW: Vec2 = vec2(10.0, 3.2);
/// A dimension line shorter than this is seen from its end, or is too small to be read, and left out.
const END_ON: f32 = 3.0;
/// Longer texts are cut, and so are longer lists.
const MAX_CHARS: usize = 60;
const MAX_LABELS: usize = 5000;
/// Texts of plans are left out when their letters would be smaller than this on the screen.
const MIN_PIXELS: f32 = 5.0;
/// Most texts of plans that are drawn in one picture; more would not be readable anyway.
const MAX_PLAN_TEXTS: usize = 2500;
/// Texts of plans are cut after this many characters.
const MAX_PLAN_CHARS: usize = 200;
/// Height of a capital letter in the fonts, relative to the size of the font.
const CAPITAL: f32 = 0.72;
/// Letters of plans are made in sizes that are this far apart, so that the glyphs in the font image
/// are used again from one picture to the next while the view zooms.
const SIZE_STEP: f32 = 1.189_207_1;

/// Shapes in points on the screen. With an anchor they are hidden by what stands before it.
pub(crate) struct Label {
    pub anchor: Option<DVec3>,
    pub shapes: Vec<Shape>,
    /// Where the shapes go on the screen if they were made for a text plane of their own.
    pub map: Option<Map>,
}

/// Puts a point (x, y) of a text onto the screen: `origin + x_way * x + y_way * y`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Map {
    pub origin: Vec2,
    pub x_way: Vec2,
    pub y_way: Vec2,
}

impl Map {
    pub fn apply(&self, at: Pos2) -> Pos2 {
        (self.origin + self.x_way * at.x + self.y_way * at.y).to_pos2()
    }
}

pub(crate) fn color(rgb: Rgb) -> Color32 {
    let [r, g, b] = rgb;
    Color32::from_rgb(r, g, b)
}

/// Black or white, whichever can be read on the colour.
fn ink_on(rgb: Rgb) -> Color32 {
    let [r, g, b] = rgb.map(f32::from);
    if 0.299 * r + 0.587 * g + 0.114 * b > 140.0 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

pub(crate) fn highlight_color(theme: &Theme, highlight: Highlight) -> Rgb {
    match highlight {
        Highlight::Finding => theme.finding,
        Highlight::Partner => theme.partner,
        Highlight::Preview => theme.selection,
    }
}

pub(crate) fn aid_color(theme: &Theme, color: AidColor) -> Rgb {
    match color {
        AidColor::Aid => theme.aid,
        AidColor::Axis => theme.grid_axis,
        AidColor::Plan => theme.plan,
        AidColor::Layer(rgb) => readable(theme, rgb),
        AidColor::Own(rgb) => rgb,
    }
}

fn brightness(rgb: Rgb) -> f32 {
    let [r, g, b] = rgb.map(f32::from);
    (0.299 * r + 0.587 * g + 0.114 * b) / 255.0
}

/// The colour of a drawing's layer as it can be read on this theme's background: neutral white and
/// black are the colour of plans, others are lightened (dark theme) or darkened (light theme) just
/// enough, and keep their hue.
pub(crate) fn readable(theme: &Theme, rgb: Rgb) -> Rgb {
    const LEAST_ON_DARK: f32 = 0.55;
    const MOST_ON_LIGHT: f32 = 0.40;
    let [r, g, b] = rgb;
    let spread = r.max(g).max(b) - r.min(g).min(b);
    let y = brightness(rgb);
    if spread < 24 && !(0.12..=0.9).contains(&y) {
        return theme.plan;
    }
    let mix =
        |from: u8, to: f32, by: f32| (f32::from(from) + (to - f32::from(from)) * by).round() as u8;
    if !theme.light && y < LEAST_ON_DARK {
        let by = (LEAST_ON_DARK - y) / (1.0 - y);
        [mix(r, 255.0, by), mix(g, 255.0, by), mix(b, 255.0, by)]
    } else if theme.light && y > MOST_ON_LIGHT {
        let by = 1.0 - MOST_ON_LIGHT / y;
        [mix(r, 0.0, by), mix(g, 0.0, by), mix(b, 0.0, by)]
    } else {
        rgb
    }
}

fn on_screen(camera: &Camera, size: DVec2, point: DVec3) -> Option<Pos2> {
    let (px, _) = camera.project(point, size)?;
    Some(pos2(px.x as f32, px.y as f32))
}

/// How far a text of this size reaches from its middle in a direction.
fn reach(size: Vec2, direction: Vec2) -> f32 {
    (size.x * direction.x.abs()).max(size.y * direction.y.abs()) * 0.5
}

/// The part of a line that is in the picture.
fn in_picture(a: Pos2, b: Pos2, size: DVec2) -> Option<[Pos2; 2]> {
    let (mut from, mut to) = (0.0_f32, 1.0_f32);
    let way = b - a;
    for (start, step, end) in [(a.x, way.x, size.x), (a.y, way.y, size.y)] {
        let end = end as f32;
        if step.abs() < 1e-6 {
            if start < 0.0 || start > end {
                return None;
            }
            continue;
        }
        let (enter, leave) = (-start / step, (end - start) / step);
        from = from.max(enter.min(leave));
        to = to.min(enter.max(leave));
    }
    (from < to).then(|| [a + way * from, a + way * to])
}

struct Pen<'a, 'f> {
    camera: &'a Camera,
    projector: Projector,
    size: DVec2,
    /// Pixels in a point.
    scale: f32,
    theme: &'a Theme,
    fonts: &'a mut FontsView<'f>,
}

impl Pen<'_, '_> {
    fn text(&mut self, text: &str, middle: Pos2, color: Color32) -> (Shape, Vec2) {
        let short: String = text.chars().take(MAX_CHARS).collect();
        let font = FontId::proportional(TEXT);
        let galley = self.fonts.layout_no_wrap(short, font, color);
        let size = galley.size();
        (Shape::galley(middle - size * 0.5, galley, color), size)
    }

    /// Whether a place is in the picture or close to it.
    fn sees(&self, at: Pos2) -> bool {
        let size = vec2(self.size.x as f32, self.size.y as f32);
        Rect::from_min_size(Pos2::ZERO, size)
            .expand(60.0)
            .contains(at)
    }

    fn dimension(&mut self, dimension: &Dimension) -> Option<Label> {
        let [a, b] = dimension.line(self.camera, self.size);
        let ink = color(if dimension.is_selected {
            self.theme.selection
        } else {
            self.theme.dimension
        });
        let line = Stroke::new(1.2, ink);
        let mut shapes = Vec::new();
        // Away from the measured points.
        let mut out = None;
        // From the measured points to a little beyond the line.
        for (point, end) in [(dimension.a, a), (dimension.b, b)] {
            let ends = (
                on_screen(self.camera, self.size, point),
                on_screen(self.camera, self.size, end),
            );
            if let (Some(point), Some(end)) = ends
                && point.distance(end) > 1.0
            {
                let away = (end - point).normalized();
                out = Some(away);
                let beyond = end + away * 5.0;
                shapes.push(Shape::line_segment([point, beyond], line));
            }
        }
        let [near_a, near_b] = self.camera.before_the_eye(a, b)?;
        let start = on_screen(self.camera, self.size, near_a)?;
        let end = on_screen(self.camera, self.size, near_b)?;
        let way = end - start;
        if way.length() < END_ON {
            return None;
        }
        let direction = way.normalized();
        let out = out.unwrap_or_else(|| direction.rot90());
        // The text stands level in the line, or beyond its end where the line is too short for it.
        let (_, text) = self.text(&dimension.text, start, ink);
        let along = (text.x * direction.x.abs()).max(text.y * direction.y.abs()) + 10.0;
        let roomy = way.length() > along + 2.0 * ARROW.x + 6.0;
        // In a chain the next piece begins where this one ends, so a short one has its text beside the line, on the
        // side of the parts; the sums stand on the other one.
        let is_piece = dimension.line.is_some();
        let middle = if roomy || is_piece {
            let [from, to] = in_picture(start, end, self.size)?;
            let aside = if roomy { 0.0 } else { reach(text, out) + 7.0 };
            from + (to - from) * 0.5 - out * aside
        } else {
            end + direction * (2.0 * ARROW.x + along * 0.5)
        };
        if !self.sees(middle) {
            return None;
        }
        let outside = if roomy || is_piece {
            0.0
        } else {
            shapes.push(Shape::line_segment(
                [start - direction * 2.0 * ARROW.x, start],
                line,
            ));
            shapes.push(Shape::line_segment([end, middle], line));
            1.0
        };
        shapes.push(Shape::line_segment([start, end], line));
        for (tip, inwards) in [(start, direction), (end, -direction)] {
            let back = tip + inwards * ARROW.x * (1.0 - 2.0 * outside);
            let side = inwards.rot90() * ARROW.y;
            shapes.push(Shape::convex_polygon(
                vec![tip, back + side, back - side],
                ink,
                Stroke::NONE,
            ));
        }
        let (_, sum) = self.text(&dimension.sum, end, ink);
        let sum_at = end + out * (reach(sum, out) + 9.0);
        for (text, at) in [(&dimension.text, middle), (&dimension.sum, sum_at)] {
            if text.is_empty() || !self.sees(at) {
                continue;
            }
            let (text, size) = self.text(text, at, ink);
            let ground = Rect::from_center_size(at, size + vec2(8.0, 2.0));
            shapes.push(Shape::rect_filled(ground, 3.0, self.ground()));
            shapes.push(text);
        }
        Some(Label {
            anchor: None,
            shapes,
            map: None,
        })
    }

    /// The colour behind lettering, so that it can be read before a line or a timber.
    fn ground(&self) -> Color32 {
        let [r, g, b] = self.theme.background_top;
        Color32::from_rgba_unmultiplied(r, g, b, 215)
    }

    /// None if the solid looks smaller than its text: from far away only the big ones can be read.
    fn caption(&mut self, caption: &Caption) -> Option<Label> {
        let middle = on_screen(self.camera, self.size, caption.at).filter(|at| self.sees(*at))?;
        let ink = color(self.theme.dimension);
        let (text, size) = self.text(&caption.text, middle, ink);
        let longest = caption.reach.iter().filter_map(|side| {
            let end = on_screen(self.camera, self.size, caption.at + *side)?;
            Some(end.distance(middle) * 2.0)
        });
        if longest.fold(0.0, f32::max) < size.x {
            return None;
        }
        let ground = Rect::from_center_size(middle, size + vec2(6.0, 0.0));
        let to_eye = match self.camera.projection {
            Projection::Parallel => -self.camera.forward(),
            Projection::Perspective => (self.camera.eye() - caption.at).normalize_or_zero(),
        };
        Some(Label {
            anchor: Some(caption.before(to_eye)),
            shapes: vec![Shape::rect_filled(ground, 3.0, self.ground()), text],
            map: None,
        })
    }

    fn marker(&mut self, marker: &Marker) -> Option<Label> {
        let at = on_screen(self.camera, self.size, marker.at).filter(|at| self.sees(*at))?;
        let rgb = highlight_color(self.theme, marker.kind);
        let (fill, middle) = (color(rgb), badge(at));
        let (text, size) = self.text(&marker.text, middle, ink_on(rgb));
        let width = (size.x + 10.0).max(2.0 * BADGE);
        let plate = Rect::from_center_size(middle, vec2(width, 2.0 * BADGE));
        let rim = Stroke::new(1.0, ink_on(rgb).gamma_multiply(0.55));
        let shapes = vec![
            Shape::line_segment([at, middle], Stroke::new(2.0, fill)),
            Shape::circle_filled(at, 3.0, fill),
            Shape::rect_filled(plate, BADGE, fill),
            Shape::rect_stroke(plate, BADGE, rim, egui::StrokeKind::Inside),
            text,
        ];
        Some(Label {
            anchor: None,
            shapes,
            map: None,
        })
    }

    fn bubble(&mut self, aid: &Aid, a: DVec3, b: DVec3, name: &str) -> Option<Label> {
        let [a, b] = self.camera.before_the_eye(a, b)?;
        let start = on_screen(self.camera, self.size, a)?;
        let end = on_screen(self.camera, self.size, b).filter(|end| self.sees(*end))?;
        let way = end - start;
        let away = if way.length() > 1.0 {
            way.normalized() * BUBBLE
        } else {
            Vec2::ZERO
        };
        let ink = color(if aid.selected {
            self.theme.selection
        } else {
            aid_color(self.theme, aid.color)
        });
        let (text, size) = self.text(name, end + away, ink);
        let width = (size.x + 12.0).max(2.0 * BUBBLE);
        let plate = Rect::from_center_size(end + away, vec2(width, 2.0 * BUBBLE));
        let rim = Stroke::new(1.5, ink);
        let shapes = vec![
            Shape::rect_filled(plate, BUBBLE, self.ground().to_opaque()),
            Shape::rect_stroke(plate, BUBBLE, rim, egui::StrokeKind::Inside),
            text,
        ];
        Some(Label {
            anchor: Some(b),
            shapes,
            map: None,
        })
    }

    /// A text of a plan, as the plane of the plan shows it from here: it keeps its height in the
    /// world, so it grows and shrinks with the zoom. None when it is too small, out of the picture
    /// or behind the eye.
    fn plan_text(&mut self, text: &PlaneText, ink: Color32) -> Option<Label> {
        if text.text.is_empty() || !text.height.is_finite() || text.height <= 0.0 {
            return None;
        }
        let project = |point: DVec3| {
            let (px, _) = self.projector.project(point)?;
            Some(vec2(px.x as f32, px.y as f32))
        };
        let place = |way: DVec3| project(text.at + way * text.height);
        let origin = project(text.at)?;
        let along = place(text.direction)? - origin;
        let upwards = place(text.up)? - origin;
        // The mean size of a capital letter on the screen, in points.
        let size = (along.x * upwards.y - along.y * upwards.x).abs().sqrt();
        if size.is_nan() || size * self.scale < MIN_PIXELS {
            return None;
        }
        // A text reaches about its length from its place; in or near the picture it is made.
        let chars = text.text.chars().take(MAX_PLAN_CHARS).count() as f32;
        let reach = (size * chars).max(along.length().max(upwards.length()) * 2.0);
        let view = vec2(self.size.x as f32, self.size.y as f32);
        if !Rect::from_min_size(Pos2::ZERO, view)
            .expand(reach)
            .contains(origin.to_pos2())
        {
            return None;
        }
        // The letters are made in one of a few sizes, near to the size they have on the screen.
        let wanted = (size / CAPITAL).max(1.0);
        let steps = (wanted.ln() / SIZE_STEP.ln()).round();
        let font_size = SIZE_STEP.powf(steps);
        let capital = font_size * CAPITAL;
        let short: String = text.text.chars().take(MAX_PLAN_CHARS).collect();
        let galley = self
            .fonts
            .layout_no_wrap(short, FontId::proportional(font_size), ink);
        let extent = galley.size();
        // The text plane has y downwards, the plane of the plan up.
        let from = pos2(-text.align[0] * extent.x, -(1.0 - text.align[1]) * extent.y);
        Some(Label {
            anchor: Some(text.at),
            shapes: vec![Shape::galley(from, galley, ink)],
            map: Some(Map {
                origin,
                x_way: along / capital,
                y_way: -upwards / capital,
            }),
        })
    }
}

fn badge(at: Pos2) -> Pos2 {
    at - vec2(0.0, STEM)
}

/// All lettering in drawing order. Sizes are in points.
pub(crate) fn build(
    scene: &Scene,
    camera: &Camera,
    size: DVec2,
    scale: f32,
    theme: &Theme,
    fonts: &mut FontsView<'_>,
) -> Vec<Label> {
    let mut pen = Pen {
        camera,
        projector: camera.projector(size),
        size,
        scale,
        theme,
        fonts,
    };
    let mut labels = Vec::new();
    for aid in scene.aids().filter(|aid| aid.visible) {
        if let AidShape::Axis { a, b, name } = &aid.shape
            && let Some((a, b)) = clipped(scene.section(), *a, *b)
            && labels.len() < MAX_LABELS
        {
            labels.extend(pen.bubble(aid, a, b, name));
        }
    }
    let is_selected = |id| scene.get(id).is_some_and(|item| item.selected);
    let captions = scene.captions().iter();
    let captions =
        captions.filter(|own| scene.keeps(own.at) && own.only_with.is_none_or(is_selected));
    let captions = captions.filter_map(|caption| pen.caption(caption));
    labels.extend(captions.take(MAX_LABELS));
    let kept = |dimension: &&Dimension| scene.keeps(dimension.a) || scene.keeps(dimension.b);
    let dimensions = scene.dimensions().iter().filter(kept).take(MAX_LABELS);
    labels.extend(dimensions.filter_map(|dimension| pen.dimension(dimension)));
    let markers = scene.markers().iter().filter(|m| scene.keeps(m.at));
    labels.extend(
        markers
            .take(MAX_LABELS)
            .filter_map(|marker| pen.marker(marker)),
    );
    let mut plan_texts = 0;
    for aid in scene.aids().filter(|aid| aid.has_texts()) {
        let AidShape::Texts(texts) = &aid.shape else {
            continue;
        };
        let ink = color(aid_color(theme, aid.color));
        for text in texts.iter().filter(|text| scene.keeps(text.at)) {
            if plan_texts >= MAX_PLAN_TEXTS {
                break;
            }
            if let Some(label) = pen.plan_text(text, ink) {
                plan_texts += 1;
                labels.push(label);
            }
        }
    }
    labels
}

/// The marker or dimension line at the cursor. What is drawn last wins.
pub(crate) fn note_at(
    scene: &Scene,
    camera: &Camera,
    cursor: DVec2,
    size: DVec2,
    radius_px: f64,
) -> Option<TargetHit> {
    let at = pos2(cursor.x as f32, cursor.y as f32);
    let radius = radius_px as f32;
    let marker = scene.markers().iter().rev().find(|marker| {
        let place = on_screen(camera, size, marker.at).filter(|_| scene.keeps(marker.at));
        place.is_some_and(|place| badge(place).distance(at) <= BADGE.max(radius))
    });
    if let Some(marker) = marker {
        return Some(TargetHit {
            target: Target::Marker(marker.id),
            point: marker.at,
        });
    }
    scene.dimensions().iter().rev().find_map(|dimension| {
        if !scene.keeps(dimension.a) && !scene.keeps(dimension.b) {
            return None;
        }
        let [a, b] = dimension.line(camera, size);
        let [near_a, near_b] = camera.before_the_eye(a, b)?;
        let start = on_screen(camera, size, near_a)?;
        let way = on_screen(camera, size, near_b)? - start;
        if way.length() < END_ON {
            return None;
        }
        let along = (at - start).dot(way) / way.length_sq();
        let along = along.clamp(0.0, 1.0);
        ((start + way * along).distance(at) <= radius).then(|| TargetHit {
            target: Target::Dimension(dimension.id),
            point: (dimension.a + dimension.b) * 0.5,
        })
    })
}

#[cfg(test)]
mod plan_colours {
    use super::*;

    #[test]
    fn layer_colours_can_be_read_on_both_backgrounds() {
        // Derived by hand. Blue (0, 0, 128): brightness 0.114 * 128 / 255 = 0.057. Dark theme: lifted
        // by (0.55 - 0.057) / (1 - 0.057) = 0.523 towards white: (133, 133, 194). Light theme: it is
        // dark enough and stays. Yellow (255, 255, 0): 0.886; light theme: scaled by 0.40 / 0.886 =
        // 0.451: (115, 115, 0). Dark theme: stays. White and black are the colour of plans on both.
        let (dark, light) = (Theme::dark(), Theme::light());
        assert_eq!(readable(&dark, [0, 0, 128]), [133, 133, 194]);
        assert_eq!(readable(&light, [0, 0, 128]), [0, 0, 128]);
        assert_eq!(readable(&light, [255, 255, 0]), [115, 115, 0]);
        assert_eq!(readable(&dark, [255, 255, 0]), [255, 255, 0]);
        for white_or_black in [[255, 255, 255], [0, 0, 0], [250, 250, 250]] {
            assert_eq!(readable(&dark, white_or_black), dark.plan);
            assert_eq!(readable(&light, white_or_black), light.plan);
        }
        // Whatever the layer, the result reaches the needed brightness on its background.
        for r in (0..=255).step_by(51) {
            for g in (0..=255).step_by(51) {
                for b in (0..=255).step_by(51) {
                    let rgb = [r as u8, g as u8, b as u8];
                    let (on_dark, on_light) = (readable(&dark, rgb), readable(&light, rgb));
                    assert!(
                        on_dark == dark.plan || brightness(on_dark) >= 0.54,
                        "{rgb:?}"
                    );
                    assert!(
                        on_light == light.plan || brightness(on_light) <= 0.41,
                        "{rgb:?}"
                    );
                }
            }
        }
    }
}
