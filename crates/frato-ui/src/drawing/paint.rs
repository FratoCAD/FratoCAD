//! The picture of a sheet as triangles. They are made once for a zoom level and a part of the sheet around what is
//! seen, and only pushed along while somebody moves over the paper, so that a plan of many thousand lines stays quick.

use std::sync::Arc;

use egui::epaint::{Mesh, TextShape, Vertex};
use egui::{Color32, FontFamily, FontId, Pos2, Rect, Shape, Vec2, emath::TSTransform, pos2, vec2};
use frato_command::{DrawnLine, DrawnSheet, DrawnText};

use super::hit::Box2;
use super::{Freedom, Paper, Place, single};
use crate::theme;

/// The height of a capital letter and the place of the base line, as shares of the type size.
const CAPITAL: f64 = 0.698;
const ASCENT: f32 = 1.025;
/// The palest that a line thinner than a pixel becomes. Close hatching turns grey by it.
const PALEST: f32 = 0.45;
/// Strokes and gaps that are shorter together, in pixels, are drawn as one paler line.
const LEAST_DASH: f32 = 3.0;
/// More patterns than this have no room on a screen between two points of a line.
const MOST_DASHES: usize = 20_000;
/// Letters lower than this, in pixels of their type size, are a grey bar.
const LEAST_LETTERS: f32 = 4.5;
/// Letters are cut out for the graphics card in these sizes and stretched to the one that is needed.
const LARGEST_LETTERS: f32 = 160.0;
const STEPS_OF_LETTERS: f32 = 8.0;
/// How much of the sheet around what is seen is ready, as a share of the window.
const AROUND: f32 = 0.5;
/// With fewer corners than this the triangles are made anew in every frame of zooming.
const FEW: usize = 40_000;
/// So far they are only stretched while somebody zooms. Beyond it lines get too thick or too thin to look at.
const MOST_STRETCH: f32 = 3.0;
/// Paper is white in both shades of the window, and so its ink is black in both.
pub(super) const INK: Color32 = Color32::BLACK;

/// How a thing looks besides its place on the sheet.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Look {
    pub is_chosen: bool,
    /// It goes along with the pointer, as far as it can.
    pub carried: Option<Freedom>,
    /// How far it lies from where the sheet has it, in millimetres.
    pub shift: [f64; 2],
}

/// For what the triangles were made.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Key {
    drawing: u64,
    revision: u64,
    zoom: f32,
    pixels: f32,
    /// Counts what [`Look`] says.
    looks: u64,
}

#[derive(Debug)]
pub(super) struct Painted {
    key: Option<Key>,
    /// The zoom level they were made for. While the wheel turns they are stretched from it.
    made_for: f32,
    /// Where the lower left corner of the paper was when they were made or last pushed.
    corner: Pos2,
    /// What of the screen they cover, going along with the paper.
    cover: Rect,
    still: Arc<Mesh>,
    carried: Vec<Carried>,
}

/// The triangles of the things in the hand that go the same way.
#[derive(Debug)]
struct Carried {
    freedom: Freedom,
    mesh: Arc<Mesh>,
    /// How far they were pushed already.
    pushed: Vec2,
}

impl Default for Painted {
    fn default() -> Self {
        Self {
            key: None,
            made_for: 1.0,
            corner: Pos2::ZERO,
            cover: Rect::NOTHING,
            still: Arc::default(),
            carried: Vec::new(),
        }
    }
}

/// What is needed to draw a frame.
pub(super) struct Frame<'a> {
    pub drawing: u64,
    pub sheet: &'a DrawnSheet,
    pub paper: Paper,
    /// Somebody is turning the wheel, and the next frame will be for another zoom level.
    pub is_zooming: bool,
    pub seen: Rect,
    pub looks: (&'a [Look], u64),
    /// How far the hand has gone, in millimetres.
    pub carried: Place,
}

impl Frame<'_> {
    /// How far something in the hand is from its place now, in points.
    pub fn way(&self, freedom: Freedom) -> Vec2 {
        let [right, up] = freedom.take(self.carried);
        vec2(single(right), -single(up)) * self.paper.zoom
    }
}

impl Painted {
    /// Forgets the triangles, for another sheet with the same number.
    pub fn forget(&mut self) {
        self.key = None;
    }

    /// The lines and fillings, those that are carried last.
    pub fn shapes(&mut self, frame: &Frame<'_>, pixels: f32) -> Vec<Shape> {
        let key = Key {
            drawing: frame.drawing,
            revision: frame.sheet.revision,
            zoom: frame.paper.zoom,
            pixels,
            looks: frame.looks.1,
        };
        if !self.go_along(frame, key) {
            self.make(frame, pixels);
            self.key = Some(key);
        }
        for own in &mut self.carried {
            let way = frame.way(own.freedom);
            if own.pushed != way {
                Arc::make_mut(&mut own.mesh).translate(way - own.pushed);
                own.pushed = way;
            }
        }
        let carried = self.carried.iter().map(|own| &own.mesh);
        let all = std::iter::once(&self.still).chain(carried);
        all.map(|mesh| Shape::Mesh(Arc::clone(mesh))).collect()
    }

    /// Pushes and stretches the triangles to where the paper is now. False if they have to be made anew.
    fn go_along(&mut self, frame: &Frame<'_>, key: Key) -> bool {
        let Some(old) = self.key else {
            return false;
        };
        if (Key {
            zoom: key.zoom,
            ..old
        }) != key
        {
            return false;
        }
        let stretch = key.zoom / self.made_for;
        let is_stretched = stretch != 1.0;
        let carried = self.carried.iter().map(|own| own.mesh.vertices.len());
        let is_large = self.still.vertices.len() + carried.sum::<usize>() > FEW;
        let is_bearable = (1.0 / MOST_STRETCH..=MOST_STRETCH).contains(&stretch);
        if is_stretched && !(frame.is_zooming && is_large && is_bearable) {
            return false;
        }
        let (from, to) = (self.corner, frame.paper.corner);
        let by = key.zoom / old.zoom;
        let go = |at: Pos2| to + (at - from) * by;
        let cover = Rect::from_min_max(go(self.cover.min), go(self.cover.max));
        // Beside the paper there is nothing to draw.
        let page = frame.paper.rect(Box2 {
            low: [0.0; 2],
            high: frame.sheet.size,
        });
        if !cover.contains_rect(frame.seen.intersect(page)) {
            return false;
        }
        if from != to || by != 1.0 {
            let carried = self.carried.iter_mut().map(|own| {
                own.pushed *= by;
                &mut own.mesh
            });
            for mesh in std::iter::once(&mut self.still).chain(carried) {
                for vertex in &mut Arc::make_mut(mesh).vertices {
                    vertex.pos = go(vertex.pos);
                }
            }
            self.corner = to;
            self.cover = cover;
            self.key = Some(key);
        }
        true
    }

    fn make(&mut self, frame: &Frame<'_>, pixels: f32) {
        let cover = frame.seen.expand2(frame.seen.size() * AROUND);
        let mut still = std::mem::take(&mut self.still);
        Arc::make_mut(&mut still).clear();
        let pen = |mesh: Mesh| Pen {
            mesh,
            cover,
            feather: 1.0 / pixels,
        };
        let mut own = pen(Arc::unwrap_or_clone(still));
        let mut carried: Vec<(Freedom, Pen)> = Vec::new();
        for look in frame.looks.0 {
            let freedom = look.carried;
            let freedom = freedom.filter(|own| carried.iter().all(|(known, _)| known != own));
            carried.extend(freedom.map(|freedom| (freedom, pen(Mesh::default()))));
        }
        let mut at = Vec::new();
        for fill in &frame.sheet.fills {
            let look = look_of(frame.looks.0, fill.thing);
            frame.paper.all_at(&fill.points, look.shift, &mut at);
            let front = carried
                .iter_mut()
                .find(|(known, _)| Some(*known) == look.carried);
            let pen = front.map_or(&mut own, |(_, pen)| pen);
            #[expect(clippy::cast_possible_truncation, reason = "from 0 to 1")]
            let grey = fill.grey as f32;
            pen.fill(&at, ink(look).lerp_to_gamma(Color32::WHITE, grey));
        }
        for line in &frame.sheet.lines {
            let look = look_of(frame.looks.0, line.thing);
            frame.paper.all_at(&line.points, look.shift, &mut at);
            let front = carried
                .iter_mut()
                .find(|(known, _)| Some(*known) == look.carried);
            let pen = front.map_or(&mut own, |(_, pen)| pen);
            let colour = match line.rgb {
                Some([r, g, b]) if !look.is_chosen => Color32::from_rgb(r, g, b),
                _ => ink(look),
            };
            pen.line(line, &mut at, frame.paper.zoom, colour);
        }
        self.still = Arc::new(own.mesh);
        let carried = carried.into_iter().map(|(freedom, pen)| Carried {
            freedom,
            mesh: Arc::new(pen.mesh),
            pushed: Vec2::ZERO,
        });
        self.carried = carried.collect();
        self.made_for = frame.paper.zoom;
        self.corner = frame.paper.corner;
        self.cover = cover;
    }
}

pub(super) fn look_of(looks: &[Look], thing: Option<u32>) -> Look {
    let index = thing.and_then(|thing| usize::try_from(thing).ok());
    let look = index.and_then(|index| looks.get(index));
    look.copied().unwrap_or_default()
}

/// What is chosen has the blue of the chalk line, the one for light ground: paper is white in both shades.
fn ink(look: Look) -> Color32 {
    if look.is_chosen {
        theme::Theme::LIGHT.selection_mark
    } else {
        INK
    }
}

/// Puts triangles with soft edges into a mesh. Lengths are in points of the screen.
struct Pen {
    mesh: Mesh,
    cover: Rect,
    /// The width of the soft edge, one pixel.
    feather: f32,
}

impl Pen {
    fn vertex(&mut self, at: Pos2, color: Color32) -> u32 {
        let index = u32::try_from(self.mesh.vertices.len()).unwrap_or(u32::MAX);
        self.mesh.vertices.push(Vertex::untextured(at, color));
        index
    }

    /// A convex face with a soft edge outside of it.
    fn fill(&mut self, points: &[Pos2], color: Color32) {
        if points.len() < 3 || !self.cover.intersects(Rect::from_points(points)) {
            return;
        }
        let middle = points.iter().fold(Vec2::ZERO, |sum, at| sum + at.to_vec2());
        let middle = (middle / single(points.len() as f64)).to_pos2();
        let mut first = None;
        let mut before: Option<[u32; 2]> = None;
        let around = points.iter().chain(points.first());
        for (index, at) in around.enumerate() {
            let pair = match first.filter(|_| index == points.len()) {
                Some(pair) => pair,
                None => {
                    let out = (*at - middle).normalized() * self.feather;
                    [
                        self.vertex(*at, color),
                        self.vertex(*at + out, Color32::TRANSPARENT),
                    ]
                }
            };
            let begin = *first.get_or_insert(pair);
            if let Some(old) = before {
                self.mesh.add_triangle(begin[0], old[0], pair[0]);
                self.mesh.add_triangle(old[0], old[1], pair[1]);
                self.mesh.add_triangle(old[0], pair[1], pair[0]);
            }
            before = Some(pair);
        }
    }

    /// `at` holds the points of the line on the screen and is used up.
    fn line(&mut self, line: &DrawnLine, at: &mut Vec<Pos2>, zoom: f32, color: Color32) {
        let bounds = Rect::from_points(at);
        if at.len() < 2 || !self.cover.intersects(bounds.expand(1.0)) {
            return;
        }
        // Points closer together than half a pixel say nothing.
        let (last, near) = (at.last().copied(), 0.5 * self.feather);
        let mut kept: Option<Pos2> = None;
        at.retain(|point| {
            let is_far = kept.is_none_or(|kept| kept.distance(*point) > near);
            if is_far {
                kept = Some(*point);
            }
            is_far
        });
        if let Some(last) = last.filter(|last| at.last() != Some(last)) {
            at.push(last);
        }
        let width = single(line.width) * zoom;
        let pixels = width / self.feather;
        let period: f64 = line.pattern.iter().sum();
        let on: f64 = line.pattern.iter().step_by(2).sum();
        let dashes = single(period) * zoom / self.feather;
        let is_dashed = period > 0.0 && period.is_finite();
        if is_dashed && dashes >= LEAST_DASH {
            self.dashes(line.pattern, at, zoom, width, color);
            return;
        }
        let share = if is_dashed { single(on / period) } else { 1.0 };
        let color = color.gamma_multiply(share);
        for pair in at.windows(2) {
            if let [from, to] = pair {
                self.stroke(*from, *to, width, color);
            }
        }
        // Wide lines have round ends and corners; at thin ones nobody sees them.
        if pixels > 3.0 {
            for at in at.iter() {
                self.dot(*at, width / 2.0, color);
            }
        }
    }

    fn dashes(&mut self, pattern: &[f64], at: &[Pos2], zoom: f32, width: f32, color: Color32) {
        let zoom = f64::from(zoom);
        let period: f64 = pattern.iter().sum::<f64>() * zoom;
        // How much of the line lies behind.
        let mut gone = 0.0_f64;
        for pair in at.windows(2) {
            let [from, to] = pair else { continue };
            let length = f64::from(from.distance(*to));
            if let Some((begin, end)) = within(self.cover, *from, *to) {
                // Counted from where the line comes into sight. One that begins far away has millions of dashes up
                // to there, and its length is known too roughly to tell one from the next.
                let shown = (end - begin) * length;
                let [from_here, to_there] = [begin, end].map(|at| {
                    let on =
                        |a: f32, b: f32| single(f64::from(a).mul_add(1.0 - at, f64::from(b) * at));
                    pos2(on(from.x, to.x), on(from.y, to.y))
                });
                let along = |way: f64| from_here.lerp(to_there, single(way / shown));
                let mut way = -(gone + begin * length).rem_euclid(period);
                for _ in 0..MOST_DASHES {
                    if way >= shown || way.is_nan() {
                        break;
                    }
                    let mut is_stroke = true;
                    for part in pattern {
                        let part = part * zoom;
                        let (low, high) = (way.max(0.0), (way + part).min(shown));
                        if is_stroke && low < high {
                            self.stroke(along(low), along(high), width, color);
                        }
                        is_stroke = !is_stroke;
                        way += part;
                    }
                }
            }
            gone += length;
        }
    }

    fn stroke(&mut self, from: Pos2, to: Pos2, width: f32, color: Color32) {
        let way = to - from;
        let length = way.length();
        if !length.is_finite() || length <= 0.0 || within(self.cover, from, to).is_none() {
            return;
        }
        let across = way.rot90() / length;
        let is_thin = width <= self.feather;
        let color = if is_thin {
            color.gamma_multiply((width / self.feather).max(PALEST))
        } else {
            color
        };
        // The soft edges take half a pixel off the line on each side and add half of one.
        let clear = Color32::TRANSPARENT;
        if is_thin {
            // Most lines of a plan are such ones, and they have no core: a third less to send to the screen.
            let outer = across * self.feather;
            let ends = [from, to].map(|at| {
                [
                    self.vertex(at + outer, clear),
                    self.vertex(at, color),
                    self.vertex(at - outer, clear),
                ]
            });
            let [[a, b, c], [d, e, f]] = ends;
            for [one, two, three, four] in [[a, b, e, d], [b, c, f, e]] {
                self.mesh.add_triangle(one, two, three);
                self.mesh.add_triangle(one, three, four);
            }
            return;
        }
        let inner = across * ((width - self.feather) / 2.0);
        let outer = across * ((width + self.feather) / 2.0);
        let ends = [from, to].map(|at| {
            [
                self.vertex(at + outer, clear),
                self.vertex(at + inner, color),
                self.vertex(at - inner, color),
                self.vertex(at - outer, clear),
            ]
        });
        let [[a, b, c, d], [e, f, g, h]] = ends;
        for [one, two, three, four] in [[a, b, f, e], [b, c, g, f], [c, d, h, g]] {
            self.mesh.add_triangle(one, two, three);
            self.mesh.add_triangle(one, three, four);
        }
    }

    fn dot(&mut self, at: Pos2, radius: f32, color: Color32) {
        let count = if radius / self.feather > 12.0 {
            24_u8
        } else {
            12
        };
        let points: Vec<Pos2> = (0..count)
            .map(|step| {
                let angle = f32::from(step) / f32::from(count) * std::f32::consts::TAU;
                at + Vec2::angled(angle) * radius
            })
            .collect();
        self.fill(&points, color);
    }

    fn bar(&mut self, rect: Rect, color: Color32) {
        if self.cover.intersects(rect) {
            self.mesh.add_colored_rect(rect, color);
        }
    }
}

/// From where to where a line runs inside the rectangle, as shares of its length.
pub(super) fn within(rect: Rect, from: Pos2, to: Pos2) -> Option<(f64, f64)> {
    // One that begins far away needs more places than the screen itself.
    let axes = [
        [from.x, to.x, rect.min.x, rect.max.x],
        [from.y, to.y, rect.min.y, rect.max.y],
    ];
    let (mut begin, mut end) = (0.0_f64, 1.0_f64);
    for [from, to, low, high] in axes.map(|axis| axis.map(f64::from)) {
        let way = to - from;
        if way == 0.0 {
            if from < low || from > high {
                return None;
            }
        } else {
            let (one, other) = ((low - from) / way, (high - from) / way);
            begin = begin.max(one.min(other));
            end = end.min(one.max(other));
        }
    }
    (begin <= end).then_some((begin, end))
}

/// The texts of the sheet that are in sight. The window keeps letters it has laid out before, so this is quick.
pub(super) fn texts(frame: &Frame<'_>, painter: &egui::Painter) -> Vec<Shape> {
    let mut shapes = Vec::new();
    let mut bars = Pen {
        mesh: Mesh::default(),
        cover: frame.seen,
        feather: 1.0 / painter.pixels_per_point(),
    };
    for text in &frame.sheet.texts {
        let look = look_of(frame.looks.0, text.thing);
        let carried = look.carried.map_or(Vec2::ZERO, |own| frame.way(own));
        let [x, y] = text.text.at;
        let [right, up] = look.shift;
        let base = frame.paper.at([x + right, y + up]) + carried;
        let place = box_of(text, base, frame.paper.zoom);
        if !frame.seen.intersects(place) {
            continue;
        }
        let size = single(text.text.height / CAPITAL) * frame.paper.zoom;
        if size * painter.pixels_per_point() < LEAST_LETTERS {
            bars.bar(place, ink(look).gamma_multiply(0.35));
        } else {
            shapes.extend(letters(text, base, size, ink(look), painter));
        }
    }
    shapes.push(Shape::mesh(bars.mesh));
    shapes
}

/// Where a text stands on the screen, without the parts of its letters below the base line.
fn box_of(text: &DrawnText, base: Pos2, zoom: f32) -> Rect {
    let [along, high] = [text.text.width, text.text.height].map(|length| single(length) * zoom);
    let far = if text.is_upright {
        base + vec2(-high, -along)
    } else {
        base + vec2(along, -high)
    };
    Rect::from_two_pos(base, far)
}

fn letters(
    text: &DrawnText,
    base: Pos2,
    size: f32,
    color: Color32,
    painter: &egui::Painter,
) -> Option<Shape> {
    if !size.is_finite() {
        return None;
    }
    // The next larger size of a few, so that zooming does not cut out every letter again in each frame.
    let step = (size.log2() * STEPS_OF_LETTERS).ceil() / STEPS_OF_LETTERS;
    let laid = step.exp2().min(LARGEST_LETTERS);
    let font = if text.text.is_bold {
        theme::strong(laid)
    } else {
        FontId::new(laid, FontFamily::Name(theme::SHEET.into()))
    };
    let galley = painter.layout_no_wrap(text.text.text.clone(), font, color);
    let mut shape = TextShape::new(Pos2::ZERO, galley, color);
    shape.transform(TSTransform::from_scaling(size / laid));
    let ascent = size * ASCENT;
    if text.is_upright {
        shape.angle = -std::f32::consts::FRAC_PI_2;
        shape.pos = base - vec2(ascent, 0.0);
    } else {
        shape.pos = base - vec2(0.0, ascent);
    }
    Some(Shape::Text(shape))
}

/// The pictures on the sheet, such as a logo, as textures of the window.
#[derive(Default)]
pub(super) struct Pictures {
    of: Option<(u64, u64)>,
    loaded: Vec<Option<egui::TextureHandle>>,
}

impl Pictures {
    pub fn shapes(&mut self, frame: &Frame<'_>, ctx: &egui::Context) -> Vec<Shape> {
        let of = Some((frame.drawing, frame.sheet.revision));
        if self.of != of {
            self.loaded = (frame.sheet.images.iter())
                .map(|image| {
                    let [width, height] = image.pixels.map(usize::try_from);
                    let (width, height) = (width.ok()?, height.ok()?);
                    if image.rgba.len() != width.checked_mul(height)?.checked_mul(4)? {
                        return None;
                    }
                    let size = [width, height];
                    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &image.rgba);
                    Some(ctx.load_texture(
                        "picture on a plan",
                        pixels,
                        egui::TextureOptions::LINEAR,
                    ))
                })
                .collect();
            self.of = of;
        }
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let images = frame.sheet.images.iter().zip(&self.loaded);
        let shapes = images.filter_map(|(image, picture)| {
            let ([x, y], [width, height]) = (image.at, image.size);
            let corners = [[x, y], [x + width, y + height]].map(|at: Place| frame.paper.at(at));
            let place = Rect::from_two_pos(corners[0], corners[1]);
            let picture = picture.as_ref()?;
            Some(Shape::image(picture.id(), place, whole, Color32::WHITE))
        });
        shapes.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stretched_lines_lie_where_new_ones_do_and_get_their_width_again() {
        // Six corners for each line: enough that they are stretched and not made anew.
        let line = DrawnLine {
            width: 0.05,
            points: vec![[10.0, 20.0], [40.0, 20.0]],
            ..DrawnLine::default()
        };
        let sheet = DrawnSheet {
            size: [100.0, 50.0],
            lines: vec![line; FEW / 6 + 1],
            ..DrawnSheet::default()
        };
        let mut painted = Painted::default();
        // 10 mm to the right of the corner and 20 mm above it; the second corner of a line is where it begins, and
        // the first one is the width of the soft edge above it.
        let cases = [
            ([0.0, 100.0], 2.0, false, [20.0, 60.0], 1.0),
            ([-10.0, 120.0], 3.0, true, [20.0, 60.0], 1.5),
            ([-30.0, 160.0], 4.0, true, [10.0, 80.0], 2.0),
            ([-30.0, 160.0], 4.0, false, [10.0, 80.0], 1.0),
            // More than three times as large.
            ([0.0, 300.0], 13.0, true, [130.0, 40.0], 1.0),
        ];
        for ([x, y], zoom, is_zooming, [right, down], edge) in cases {
            let frame = Frame {
                drawing: 1,
                sheet: &sheet,
                paper: Paper {
                    corner: pos2(x, y),
                    zoom,
                },
                is_zooming,
                seen: Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0)),
                looks: (&[], 0),
                carried: [0.0; 2],
            };
            let shapes = painted.shapes(&frame, 1.0);
            let [Shape::Mesh(mesh)] = shapes.as_slice() else {
                panic!("no triangles");
            };
            let begin = mesh.vertices[1].pos;
            assert!(begin.distance(pos2(right, down)) < 0.01, "{zoom}: {begin}");
            let width = begin.distance(mesh.vertices[0].pos);
            assert!((width - edge).abs() < 0.01, "{zoom}: {width}");
        }
    }

    /// 100 points of a line lie in sight. Its pattern is 5 long, and a stroke makes six corners.
    #[test]
    fn a_dashed_line_that_begins_far_away_has_only_the_dashes_in_sight() {
        for begin in [-5.0, -1e9] {
            let mut pen = Pen {
                mesh: Mesh::default(),
                cover: Rect::from_min_size(Pos2::ZERO, vec2(100.0, 100.0)),
                feather: 1.0,
            };
            let line = [pos2(begin, 50.0), pos2(200.0, 50.0)];
            pen.dashes(&[3.0, 2.0], &line, 1.0, 1.0, Color32::BLACK);
            let count = pen.mesh.vertices.len() / 6;
            assert!((20..=21).contains(&count), "{begin}: {count}");
        }
    }
}
