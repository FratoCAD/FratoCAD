//! The can of building foam at the pointer. It is held upside down, as such cans want to be, and the end of its tube is
//! the place that is meant.

use egui::epaint::{CubicBezierShape, PathShape, TextShape};
use egui::{Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, Vec2, vec2};
use frato_command::Message;
use frato_viewport::CanView;

/// How far it leans with all the room it wants, and how far up it reaches then.
const LEAN: f32 = 0.42;
const REACH: f32 = 142.0;

const TUBE: Color32 = Color32::from_rgb(226, 230, 226);
const EDGE: Color32 = Color32::from_rgb(24, 34, 38);
const METAL: Color32 = Color32::from_rgb(176, 182, 184);
const PAINT: Color32 = Color32::from_rgb(35, 112, 116);
const LABEL: Color32 = Color32::from_rgb(244, 232, 200);
const FOAM: Color32 = Color32::from_rgb(247, 226, 158);

pub fn hint(can: CanView) -> Message {
    if can.is_empty {
        return Message::new(
            "The can is empty. Esc clears the foam away, and then there is a new one",
            "Dose leer. Esc räumt den Schaum weg, dann gibt es eine neue",
        );
    }
    Message::new("Esc clears the foam away", "Esc räumt den Schaum weg")
}

/// For the line above the command line.
pub fn mouse_hint() -> Message {
    Message::new(
        "Hold left: foam   ·   Esc: everything away",
        "Links halten: schäumen   ·   Esc: alles weg",
    )
}

/// The can stands along `up`, from its valve.
#[derive(Clone, Copy)]
struct Stand {
    valve: Pos2,
    up: Vec2,
}

impl Stand {
    fn at(self, along: f32, aside: f32) -> Pos2 {
        self.valve + self.up * along - self.up.rot90() * aside
    }

    /// A round piece seen from the side. It is light where the light meets it.
    fn round(self, (from, to): (f32, f32), (begins, ends): (f32, f32), colour: Color32) -> Shape {
        const LIGHT: [(f32, f32); 6] = [
            (-1.0, 0.45),
            (-0.7, 0.8),
            (-0.35, 1.25),
            (0.0, 1.0),
            (0.6, 0.72),
            (1.0, 0.4),
        ];
        let mut mesh = Mesh::default();
        for (place, (aside, light)) in (0_u32..).zip(LIGHT) {
            let colour = lit(colour, light);
            mesh.colored_vertex(self.at(from, aside * begins), colour);
            mesh.colored_vertex(self.at(to, aside * ends), colour);
            if place > 0 {
                let at = place * 2;
                mesh.add_triangle(at - 2, at - 1, at);
                mesh.add_triangle(at - 1, at + 1, at);
            }
        }
        Shape::mesh(mesh)
    }
}

fn lit(colour: Color32, light: f32) -> Color32 {
    let [r, g, b, _] = colour.to_array();
    let part = |part: u8| (f32::from(part) * light).min(255.0) as u8;
    Color32::from_rgb(part(r), part(g), part(b))
}

pub fn draw(painter: &Painter, rect: Rect, can: CanView, time: f64) {
    let Some(tip) = can.tip else {
        return;
    };
    let shake = if can.sprays {
        let wave = |pace: f64| (time * pace).sin() as f32;
        vec2(wave(83.0), wave(61.0)) * if can.is_empty { 1.6 } else { 0.8 }
    } else {
        Vec2::ZERO
    };
    // Near the upper edge it lies down, near the right one it leans to the left.
    let room = ((tip.y - rect.top()) / REACH).clamp(-0.2, LEAN.cos());
    let lean = room.acos() + shake.x * 0.012;
    let side = if rect.right() - tip.x < REACH {
        -1.0
    } else {
        1.0
    };
    let up = vec2(lean.sin() * side, -lean.cos());
    let stand = Stand {
        valve: tip + up * 34.0 + vec2(8.0 * side, 0.0) + shake,
        up,
    };
    let bend = [
        tip,
        tip + vec2(2.0 * side, -13.0),
        stand.at(-16.0, 0.0),
        stand.valve,
    ];
    for (width, colour) in [(5.0, EDGE), (3.0, TUBE)] {
        let stroke = Stroke::new(width, colour);
        painter.add(CubicBezierShape::from_points_stroke(
            bend,
            false,
            Color32::TRANSPARENT,
            stroke,
        ));
    }
    if can.sprays && !can.is_empty {
        painter.circle_filled(tip, 3.4 + shake.y, FOAM);
    }
    let outline = [
        (0.0, -4.0),
        (6.0, -4.5),
        (8.0, -8.0),
        (16.0, -17.0),
        (102.0, -17.0),
        (105.0, -15.0),
        (105.0, 15.0),
        (102.0, 17.0),
        (16.0, 17.0),
        (8.0, 8.0),
        (6.0, 4.5),
        (0.0, 4.0),
    ];
    let outline = outline
        .map(|(along, aside)| stand.at(along, aside))
        .to_vec();
    painter.add(PathShape::closed_line(outline, Stroke::new(2.4, EDGE)));
    painter.extend([
        stand.round((0.0, 7.0), (4.0, 4.5), LABEL),
        stand.round((7.0, 16.0), (8.0, 17.0), METAL),
        stand.round((16.0, 102.0), (17.0, 17.0), PAINT),
        stand.round((21.0, 97.0), (17.0, 17.0), LABEL),
        stand.round((24.0, 26.0), (17.0, 17.0), PAINT),
        stand.round((92.0, 94.0), (17.0, 17.0), PAINT),
        stand.round((102.0, 105.0), (17.0, 15.0), METAL),
    ]);
    label(painter, stand, side);
}

/// The name runs along the can, so that it can be read from the side where the can leans to.
fn label(painter: &Painter, stand: Stand, side: f32) {
    let font = FontId::proportional(10.5);
    let name = painter.layout_no_wrap("FratoSCHAUM".to_owned(), font, EDGE);
    let angle = (stand.up * side).angle();
    let corner = stand.at(59.0, 0.0) - name.size() / 2.0;
    let text = TextShape::new(corner, name, EDGE);
    painter.add(text.with_angle_and_anchor(angle, Align2::CENTER_CENTER));
}
