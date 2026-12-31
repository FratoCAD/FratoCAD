//! What tells the axes apart: their colours for people who see red and green alike, their letters, and the
//! axes of the chosen part. Spec: `docs/specs/viewport.md`, "Axes".

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};
use frato_geom::{DVec2, DVec3};

use crate::camera::Camera;
use crate::labels::color;
use crate::render::{linear, lines_on};
use crate::scene::{ItemId, Scene};
use crate::theme::{Rgb, Theme};

/// The names of the axes of the drawing.
pub(crate) const LETTERS: [&str; 3] = ["X", "Y", "Z"];
const DIRECTIONS: [DVec3; 3] = [DVec3::X, DVec3::Y, DVec3::Z];

/// The least contrast between an axis and the ground, after WCAG 2, for things that are no text. A trace more,
/// because the colour is rounded.
const CONTRAST: f32 = 3.05;

/// The colours of X, Y and Z.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AxisColours {
    /// Red, green, blue, as nearly every program has them.
    #[default]
    Usual,
    /// Green, yellow, blue. Beside their hue they differ in brightness.
    GreenYellowBlue,
    Own([Rgb; 3]),
}

fn green_yellow_blue(is_light: bool) -> [Rgb; 3] {
    if is_light {
        [[0x00, 0x60, 0x3a], [0x9a, 0x74, 0x00], [0x1f, 0x5f, 0xd0]]
    } else {
        [[0x2f, 0xa8, 0x66], [0xff, 0xd8, 0x4a], [0x6a, 0xa8, 0xff]]
    }
}

fn to_srgb(linear: f32) -> u8 {
    let linear = linear.clamp(0.0, 1.0);
    let part = if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    (part * 255.0).round() as u8
}

impl Theme {
    /// The same theme with other colours for the axes, each as far darker or lighter as its ground asks for.
    #[must_use]
    pub fn with_axes(self, colours: AxisColours) -> Self {
        let told = match colours {
            AxisColours::Usual => self.axes(),
            AxisColours::GreenYellowBlue => green_yellow_blue(self.light),
            AxisColours::Own(own) => own,
        };
        let seen = |rgb: Rgb| {
            let [r, g, b, _] = linear(rgb, 1.0);
            lines_on(&self, [r, g, b], CONTRAST).map(to_srgb)
        };
        let [axis_x, axis_y, axis_z] = told.map(seen);
        let [green, yellow, blue] = green_yellow_blue(self.light).map(seen);
        Self {
            axis_x,
            axis_y,
            axis_z,
            part_axes: [yellow, blue, green],
            ..self
        }
    }

    pub(crate) fn axes(&self) -> [Rgb; 3] {
        [self.axis_x, self.axis_y, self.axis_z]
    }
}

/// Which axis of the drawing runs along this direction, one way or the other.
pub(crate) fn axis_along(direction: DVec3) -> Option<usize> {
    DIRECTIONS
        .iter()
        .position(|axis| is_parallel(*axis, direction))
}

/// The axis through one of these points on which this point lies. None if it is one of them.
pub(crate) fn axis_through(
    point: DVec3,
    through: impl IntoIterator<Item = DVec3>,
) -> Option<usize> {
    let mut ways = through.into_iter().map(|from| point - from);
    ways.find_map(|way| axis_along(way.try_normalize()?))
}

/// Two unit vectors on the same line, up to about 0.1 degrees.
fn is_parallel(one: DVec3, other: DVec3) -> bool {
    one.cross(other).length() < 2e-3
}

/// The axes of a part: where they are drawn and how they are called in the language of the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartAxes {
    pub item: ItemId,
    /// For the length, the width and the height.
    pub letters: [&'static str; 3],
}

/// The part at which the axes of the selection are shown: `meant` if it is selected, else the first one. None
/// without a selection, and if the lengths, widths and heights of the selected parts do not run alike. Parts that
/// are turned by half do: their axes lie on parallel lines, only the way along them is another.
pub fn part_with_axes(scene: &Scene, meant: Option<ItemId>) -> Option<ItemId> {
    let entries = scene.entries().iter();
    let mut chosen = entries.filter(|own| own.item.selected && own.item.visible);
    let first = chosen.next()?;
    let sides = |entry: &crate::Entry| {
        let frame = &entry.item.frame;
        [frame.x(), frame.y(), frame.z()]
    };
    let of_first = sides(first);
    let is_alike = chosen.all(|other| {
        let pairs = sides(other).into_iter().zip(of_first);
        pairs
            .into_iter()
            .all(|(own, wanted)| is_parallel(own, wanted))
    });
    let is_chosen = |id: &ItemId| {
        let found = scene.get(*id);
        found.is_some_and(|item| item.selected && item.visible)
    };
    is_alike.then(|| meant.filter(is_chosen).unwrap_or(first.item.id))
}

/// A letter that can be read on the ground and on wood, with a rim in the colour of the ground.
pub(crate) fn letter(painter: &Painter, theme: &Theme, at: Pos2, text: &str, ink: Rgb) {
    let font = FontId::proportional(12.0);
    let write = |at: Pos2, ink: Color32| {
        painter.text(at, Align2::CENTER_CENTER, text, font.clone(), ink);
    };
    for x in [-1.5, 0.0, 1.5] {
        for y in [-1.5, 0.0, 1.5] {
            write(at + vec2(x, y), color(theme.background_bottom));
        }
    }
    write(at, color(ink));
}

/// Where the picture stands and what is seen in it.
#[derive(Clone, Copy)]
pub(crate) struct Place<'a> {
    pub camera: &'a Camera,
    pub rect: Rect,
    pub size: DVec2,
    pub theme: &'a Theme,
}

impl Place<'_> {
    fn of(&self, point: DVec3) -> Option<Pos2> {
        let (at, _) = self.camera.project(point, self.size)?;
        Some(self.rect.min + vec2(at.x as f32, at.y as f32))
    }

    /// The letters at the ends of the axes in the origin, and where they stand. `length` is that of the lines there.
    /// Where the end of a line is outside the picture, its letter stands beside it at the edge.
    pub fn letters_at_origin(
        &self,
        painter: &Painter,
        length: f64,
        hidden: impl Fn(DVec2, DVec3) -> bool,
    ) -> Vec<Pos2> {
        /// A shorter arm points at the viewer, and its letter would lie on the others.
        const SHORTEST: f32 = 10.0;
        const EDGE: f32 = 16.0;
        let mut places = Vec::new();
        let inner = self.rect.shrink(EDGE);
        let Some(origin) = self.of(DVec3::ZERO) else {
            return places;
        };
        for ((axis, text), ink) in DIRECTIONS.into_iter().zip(LETTERS).zip(self.theme.axes()) {
            let mut end = axis * length;
            let whole = self.of(end).filter(|tip| self.rect.contains(*tip));
            if whole.is_none() && inner.contains(origin) {
                end = self.last_within(inner, end);
            }
            let Some(tip) = self.of(end) else {
                continue;
            };
            let way = tip - origin;
            let px = DVec2::new(
                (tip.x - self.rect.min.x).into(),
                (tip.y - self.rect.min.y).into(),
            );
            if way.length() >= SHORTEST && self.rect.contains(tip) && !hidden(px, end) {
                let way = way.normalized();
                let beside = if whole.is_some() { way } else { way.rot90() };
                let at = tip + beside * 9.0;
                letter(painter, self.theme, at, text, ink);
                places.push(at);
            }
        }
        places
    }

    /// How far the line from the origin to this end stays within `inner`, in which it begins.
    fn last_within(&self, inner: Rect, end: DVec3) -> DVec3 {
        let (mut seen, mut unseen) = (0.0, 1.0);
        for _ in 0..24 {
            let middle = f64::midpoint(seen, unseen);
            let at = self.of(end * middle);
            if at.is_some_and(|at| inner.contains(at)) {
                seen = middle;
            } else {
                unseen = middle;
            }
        }
        end * seen
    }

    /// Three short dashed arrows at the start of the part, in the middle of its section. While a point is asked for
    /// they give way to the pointer. A letter goes further out where another one stands already,
    /// of these or of `taken`.
    pub fn axes_of_part(
        &self,
        painter: &Painter,
        scene: &Scene,
        axes: &PartAxes,
        pointer: Option<Pos2>,
        mut taken: Vec<Pos2>,
    ) -> Option<()> {
        /// On the screen, in points.
        const LENGTH: f32 = 46.0;
        /// The part of it by which its direction is measured. Drawn to its real end, an arrow toward the eye would
        /// get longer the nearer it comes.
        const STEP: f32 = 0.02;
        const SHORTEST: f32 = 9.0;
        const CLEAR: f32 = 75.0;
        let entry = scene.entry(axes.item)?;
        let (frame, bounds) = (&entry.item.frame, entry.local_bounds()?);
        let middle = bounds.centre();
        let start = frame.point_to_world(DVec3::new(bounds.min.x, middle.y, middle.z));
        if scene.section().is_some_and(|section| !section.keeps(start)) {
            return None;
        }
        let from = self.of(start).filter(|at| self.rect.contains(*at))?;
        if pointer.is_some_and(|at| at.distance(from) < CLEAR) {
            return None;
        }
        // How long a point of the screen is there.
        let beside = self.of(start + self.camera.right())?;
        let unit = f64::from(LENGTH * STEP) / f64::from(beside.distance(from)).max(1e-9);
        let sides = [frame.x(), frame.y(), frame.z()];
        for ((side, text), ink) in sides
            .into_iter()
            .zip(axes.letters)
            .zip(self.theme.part_axes)
        {
            let Some(near) = self.of(start + side * unit) else {
                continue;
            };
            let way = (near - from) / STEP;
            let length = way.length().min(LENGTH);
            if length >= SHORTEST {
                let way = way.normalized();
                let tip = from + way * length;
                arrow(painter, self.theme, [from, tip], ink);
                let mut places = [9.0, 24.0, 39.0].map(|out| tip + way * out).into_iter();
                let is_free = |at: &Pos2| taken.iter().all(|other| other.distance(*at) >= 13.0);
                let at = places.find(is_free).unwrap_or(tip + way * 9.0);
                letter(painter, self.theme, at, text, ink);
                taken.push(at);
            }
        }
        Some(())
    }
}

fn arrow(painter: &Painter, theme: &Theme, [from, tip]: [Pos2; 2], ink: Rgb) {
    const HEAD: f32 = 7.0;
    let way = (tip - from).normalized();
    let across: Vec2 = way.rot90() * (HEAD * 0.45);
    let neck = tip - way * HEAD;
    let head = vec![tip, neck + across, neck - across];
    let ground = color(theme.background_bottom);
    // The rim keeps the yellow apart from the wood.
    painter.line_segment([from, neck], Stroke::new(3.6, ground.gamma_multiply(0.8)));
    let stroke = Stroke::new(1.6, color(ink));
    painter.extend(Shape::dashed_line(&[from, neck], stroke, 5.0, 3.0));
    painter.add(Shape::convex_polygon(
        head,
        color(ink),
        Stroke::new(1.0, ground),
    ));
}

/// Where the letter of the axis stands that a point at `at` is held to, with the line coming from `from`: beyond the
/// point, where no line and no part in the hand is, and beside the line, on the side away from the measure, which is
/// written to the upper right of the point.
pub(crate) fn beside_pointer(from: DVec2, at: DVec2) -> Pos2 {
    // Its field begins 8 to the right of the point and 7 above it.
    let clear = |beside: Vec2| (8.0 - beside.x).max(beside.y + 7.0);
    let way = vec2((at.x - from.x) as f32, (at.y - from.y) as f32);
    let beside = if way.length() < 1.0 {
        vec2(-14.0, 14.0)
    } else {
        let way = way.normalized() * 14.0;
        let (one, other) = (way + way.rot90(), way - way.rot90());
        if clear(one) >= clear(other) {
            one
        } else {
            other
        }
    };
    pos2(at.x as f32, at.y as f32) + beside
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::sync::Arc;

    use frato_geom::Frame;

    use super::*;
    use crate::SceneItem;
    use crate::primitives::box_mesh;

    /// Contrast after WCAG 2, written out here so that it does not come from what it checks.
    fn contrast(one: Rgb, other: Rgb) -> f64 {
        let bright = |rgb: Rgb| {
            let [r, g, b] = rgb.map(|part| {
                let part = f64::from(part) / 255.0;
                if part <= 0.04045 {
                    part / 12.92
                } else {
                    ((part + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        let (one, other) = (bright(one), bright(other));
        one.max(other) / one.min(other)
    }

    /// The ground of the window is another one than that of the theme, so both are looked at, and paper, too.
    #[test]
    fn every_axis_can_be_seen_on_its_ground() {
        let window = |theme: Theme, top, bottom| Theme {
            background_top: top,
            background_bottom: bottom,
            ..theme
        };
        let grounds = [
            Theme::dark(),
            Theme::light(),
            window(Theme::dark(), [0x27, 0x2f, 0x2e], [0x13, 0x18, 0x17]),
            window(Theme::light(), [0xf5, 0xf7, 0xf5], [0xd3, 0xda, 0xd6]),
        ];
        // The last two are the ground itself, light and dark.
        let own = [[0xff, 0xff, 0x00], [0xff; 3], [0x00; 3]];
        for colours in [
            AxisColours::Usual,
            AxisColours::GreenYellowBlue,
            AxisColours::Own(own),
        ] {
            for ground in &grounds {
                let theme = ground.clone().with_axes(colours);
                for theme in [theme.on_paper(), theme] {
                    for rgb in theme.axes().into_iter().chain(theme.part_axes) {
                        for ground in [theme.background_top, theme.background_bottom] {
                            let found = contrast(rgb, ground);
                            assert!(
                                found >= 3.0,
                                "{colours:?}: {rgb:?} on {ground:?}: {found:.2}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn parts_share_their_axes_if_all_three_run_alike() {
        let (x, y, z) = (DVec3::X, DVec3::Y, DVec3::Z);
        let turned = |degrees: f64| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            DVec3::new(cos, sin, 0.0)
        };
        // The length and the height of the second part; the first one lies along X, upright.
        let cases = [
            ("parallel", x, z, true),
            ("turned by 180° about the plumb line", -x, z, true),
            ("turned by 180° about its length", x, -z, true),
            ("turned by 0.01°", turned(0.01), z, true),
            ("turned by 1°", turned(1.0), z, false),
            ("square to it", y, z, false),
            // The lengths run alike, but what is wide in one is high in the other.
            ("laid on its side", x, y, false),
        ];
        let mesh = Arc::new(box_mesh(DVec3::ZERO, DVec3::new(1000.0, 60.0, 120.0)));
        for (name, length, height, is_alike) in cases {
            let mut scene = Scene::new();
            let level = Frame::new(DVec3::ZERO, x, y).unwrap();
            let other =
                Frame::new(DVec3::new(0.0, 500.0, 0.0), length, height.cross(length)).unwrap();
            for (id, frame) in [(1, level), (2, other)] {
                scene.insert(SceneItem::new(id, Arc::clone(&mesh), frame, [0.7; 3]));
            }
            assert_eq!(
                part_with_axes(&scene, Some(2)),
                None,
                "{name}: none is chosen"
            );
            scene.set_selected(1, true);
            assert_eq!(
                part_with_axes(&scene, Some(2)),
                Some(1),
                "{name}: 2 is not chosen"
            );
            scene.set_selected(2, true);
            let shown = |meant| part_with_axes(&scene, meant);
            assert_eq!(shown(Some(2)), is_alike.then_some(2), "{name}");
            assert_eq!(shown(None), is_alike.then_some(1), "{name}");
        }
    }

    #[test]
    fn a_point_on_an_axis_says_which_one() {
        let from = DVec3::new(100.0, 200.0, 0.0);
        for (point, axis) in [
            (DVec3::new(0.0, 0.0, 2400.0), Some(2)),
            (DVec3::new(100.0, -50.0, 0.0), Some(1)),
            (DVec3::new(-700.0, 200.0, 0.0), Some(0)),
            (DVec3::new(300.0, 400.0, 0.0), None),
            (DVec3::ZERO, None),
        ] {
            assert_eq!(axis_through(point, [DVec3::ZERO, from]), axis, "{point}");
        }
    }
}
