//! A plain drawing of the session's elements: enough to click on, no replacement for the 3D viewport.

use egui::{Color32, Mesh, Pos2, Rect, Sense, Shape, Stroke, Vec2, epaint::Vertex, vec2};
use frato_command::{CommandGroup, CommandSpec, JointView, Message, Text};
use frato_geom::DVec3;
use frato_session::SceneItem;
use frato_ui::{
    Pick, Running, Wanted,
    theme::{Shade, Theme},
};

#[derive(Debug)]
pub struct View {
    /// Moved by dragging.
    shift: Vec2,
    zoom: f32,
    /// From the model towards the eye.
    out: DVec3,
    /// The picture is being moved.
    pub dragging: bool,
}

/// Seen from the front, somewhat from the left and from above.
const SPACE: DVec3 = DVec3::new(-0.42, -1.0, 0.5);

impl Default for View {
    fn default() -> Self {
        Self {
            shift: Vec2::ZERO,
            zoom: 0.0,
            out: SPACE.normalize(),
            dragging: false,
        }
    }
}

const fn view(id: &'static str, word: Text, label: Text, help: Text) -> CommandSpec {
    CommandSpec {
        id,
        word,
        label,
        help,
        group: CommandGroup::Edit,
        shortcut: None,
        params: &[],
    }
}

/// The commands of this drawing. The window shows them, the drawing carries them out.
pub const COMMANDS: [CommandSpec; 7] = [
    view(
        "view.top",
        Text::new("top", "oben"),
        Text::new("From above", "Von oben"),
        Text::new(
            "Looks down on the model.",
            "Blickt von oben auf das Modell.",
        ),
    ),
    view(
        "view.front",
        Text::new("front", "vorne"),
        Text::new("From the front", "Von vorne"),
        Text::new("Looks along the y axis.", "Blickt entlang der y-Achse."),
    ),
    view(
        "view.back",
        Text::new("back", "hinten"),
        Text::new("From behind", "Von hinten"),
        Text::new("Looks against the y axis.", "Blickt gegen die y-Achse."),
    ),
    view(
        "view.left",
        Text::new("left", "links"),
        Text::new("From the left", "Von links"),
        Text::new("Looks along the x axis.", "Blickt entlang der x-Achse."),
    ),
    view(
        "view.right",
        Text::new("right", "rechts"),
        Text::new("From the right", "Von rechts"),
        Text::new("Looks against the x axis.", "Blickt gegen die x-Achse."),
    ),
    view(
        "view.space",
        Text::new("space", "schräg"),
        Text::new("In space", "Schräg von oben"),
        Text::new(
            "Shows three sides of the model at once.",
            "Zeigt drei Seiten des Modells auf einmal.",
        ),
    ),
    view(
        "view.fit",
        Text::new("whole", "alles"),
        Text::new("The whole model", "Ganzes Modell"),
        Text::new(
            "Moves and zooms until the whole model can be seen.",
            "Schiebt und zoomt, bis das ganze Modell zu sehen ist.",
        ),
    ),
];

/// What the mouse does here while no command runs.
pub fn mouse_hint() -> Message {
    Message::new(
        "Click: select   ·   Ctrl+click: add or take away   ·   Drag: move the picture   ·   Wheel: zoom",
        "Klick: auswählen   ·   Strg+Klick: dazu oder weg   ·   Ziehen: Bild schieben   ·   Rad: Zoom",
    )
}

#[derive(Debug, Default)]
pub struct Seen {
    pub pointer: Option<DVec3>,
    pub click: Option<Click>,
}

#[derive(Debug)]
pub struct Click {
    /// What lies under the pointer, for whichever the window wants.
    pub picks: Vec<Pick>,
    pub add: bool,
}

struct Camera {
    centre: Pos2,
    scale: f64,
    axes: [DVec3; 3],
}

const TARGET: DVec3 = DVec3::new(-150.0, 0.0, 300.0);

/// Towards the right of the picture, towards its top, and out of it.
fn axes(out: DVec3) -> [DVec3; 3] {
    let right = DVec3::Z.cross(out).normalize_or(DVec3::X);
    [right, out.cross(right), out]
}

impl Camera {
    fn project(&self, point: DVec3) -> Pos2 {
        let [right, up, _] = self.axes;
        let offset = (point - TARGET) * self.scale;
        self.centre + vec2(offset.dot(right) as f32, -offset.dot(up) as f32)
    }

    /// The point below the pointer: on the ground, or beside the model if one looks along it.
    fn ground(&self, at: Pos2) -> DVec3 {
        let [right, up, out] = self.axes;
        let offset = at - self.centre;
        let point = TARGET + right * (f64::from(offset.x) / self.scale)
            - up * (f64::from(offset.y) / self.scale);
        if out.z.abs() < 1e-6 {
            point
        } else {
            point - out * (point.z / out.z)
        }
    }
}

/// An element as the box around it; the corners stand in the order of their bits: x, y, z.
pub struct Solid {
    id: u64,
    selected: bool,
    corners: Vec<DVec3>,
}

impl Solid {
    pub fn of(item: &SceneItem) -> Self {
        let corners = item.mesh.positions.iter();
        Self {
            id: item.id,
            selected: item.selected,
            corners: corners
                .map(|corner| item.frame.point_to_world(*corner))
                .collect(),
        }
    }

    fn middle(&self) -> DVec3 {
        (self.corners[0] + self.corners[7]) / 2.0
    }

    /// Corners and outward normals.
    fn faces(&self) -> Vec<([DVec3; 4], DVec3)> {
        let mut faces = Vec::new();
        for (out, one, other) in [(1, 2, 4), (2, 4, 1), (4, 1, 2)] {
            let normal = (self.corners[out] - self.corners[0]).normalize_or(DVec3::X);
            for (side, normal) in [(0, -normal), (out, normal)] {
                let around = [side, side + one, side + one + other, side + other];
                faces.push((around.map(|corner| self.corners[corner]), normal));
            }
        }
        faces
    }
}

fn contains(polygon: &[Pos2], at: Pos2) -> bool {
    let sides = polygon.iter().zip(polygon.iter().cycle().skip(1));
    let turns: Vec<f32> = sides
        .map(|(a, b)| (*b - *a).x * (at - *a).y - (*b - *a).y * (at - *a).x)
        .collect();
    turns.iter().all(|turn| *turn >= 0.0) || turns.iter().all(|turn| *turn <= 0.0)
}

fn mix(a: Color32, b: Color32, share: f32) -> Color32 {
    a.lerp_to_gamma(b, share)
}

impl View {
    /// Carries out one of [`COMMANDS`].
    pub fn run(&mut self, id: &str) {
        self.out = match id {
            "view.top" => DVec3::Z,
            "view.front" => -DVec3::Y,
            "view.back" => DVec3::Y,
            "view.left" => -DVec3::X,
            "view.right" => DVec3::X,
            "view.space" => SPACE.normalize(),
            _ => self.out,
        };
        self.shift = Vec2::ZERO;
        self.zoom = 0.0;
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        solids: &[Solid],
        joints: &[JointView],
        running: Option<&Running>,
        shade: Shade,
    ) -> Seen {
        let theme = Theme::of(shade);
        let rect = ui.max_rect();
        let response = ui.interact(
            rect,
            ui.scope_id().with("model"),
            Sense::CLICK | Sense::DRAG,
        );
        self.dragging = response.dragged();
        if self.dragging {
            self.shift += response.drag_delta();
        }
        let wheel = ui.input(|input| input.smooth_scroll_delta().y);
        if response.hovered() {
            self.zoom = (self.zoom + wheel * 0.002).clamp(-2.0, 3.0);
        }
        let camera = Camera {
            centre: rect.center() + self.shift,
            scale: f64::from((rect.width() / 7600.0).min(rect.height() / 5000.0) * self.zoom.exp()),
            axes: axes(self.out),
        };
        background(ui, rect, &theme);
        ground(ui, &camera, rect, &theme);

        let out = self.out;
        let mut in_order: Vec<&Solid> = solids.iter().collect();
        in_order.sort_by(|a, b| a.middle().dot(out).total_cmp(&b.middle().dot(out)));
        let pointer = response.hover_pos();
        let mut under_pointer = None;
        for solid in in_order {
            for (corners, normal) in solid.faces() {
                if normal.dot(out) <= 1e-6 {
                    continue;
                }
                let polygon: Vec<Pos2> =
                    corners.iter().map(|point| camera.project(*point)).collect();
                if pointer.is_some_and(|at| contains(&polygon, at)) {
                    under_pointer = Some(solid.id);
                }
                draw_face(ui, solid.selected, polygon, normal, &theme);
            }
        }
        draw_running(ui, &camera, running, pointer, &theme);

        // Corners attract the pointer.
        let snapped = pointer.map(|at| {
            let corners = solids.iter().flat_map(|solid| &solid.corners);
            let near = corners
                .map(|corner| (camera.project(*corner).distance(at), *corner))
                .filter(|(distance, _)| *distance < 12.0)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            near.map_or_else(|| camera.ground(at), |(_, corner)| corner)
        });
        let wants_points = running
            .is_some_and(|running| matches!(running.wanted, Wanted::Point | Wanted::Direction));
        if let (Some(point), true) = (snapped, wants_points) {
            let at = camera.project(point);
            let ring = Stroke::new(1.5, theme.rule_ink);
            ui.painter().circle_stroke(at, 6.0, ring);
        }
        let mut picks: Vec<Pick> = Vec::new();
        if response.clicked() {
            picks.extend(snapped.map(Pick::Point));
            picks.extend(under_pointer.map(Pick::Element));
            let joint = joints
                .iter()
                .find(|joint| under_pointer.is_some_and(|id| joint.elements.contains(&id)));
            picks.extend(joint.map(|joint| Pick::Joint(joint.id)));
        }
        Seen {
            pointer: snapped,
            click: response.clicked().then(|| Click {
                picks,
                add: ui.input(|input| input.modifiers.command || input.modifiers.shift),
            }),
        }
    }
}

fn background(ui: &egui::Ui, rect: Rect, theme: &Theme) {
    let mut mesh = Mesh::default();
    for (corner, color) in [
        (rect.left_top(), theme.viewport_top),
        (rect.right_top(), theme.viewport_top),
        (rect.right_bottom(), theme.viewport_bottom),
        (rect.left_bottom(), theme.viewport_bottom),
    ] {
        mesh.vertices.push(Vertex {
            pos: corner,
            uv: egui::epaint::WHITE_UV,
            color,
        });
    }
    mesh.indices = vec![0, 1, 2, 0, 2, 3];
    ui.painter().add(Shape::mesh(mesh));
}

fn ground(ui: &egui::Ui, camera: &Camera, rect: Rect, theme: &Theme) {
    let line = Stroke::new(1.0, theme.line.gamma_multiply(0.7));
    let painter = ui.painter_at(rect);
    for step in -3..=9 {
        let x = f64::from(step) * 1000.0;
        let ends = [DVec3::new(x, -3000.0, 0.0), DVec3::new(x, 3000.0, 0.0)];
        painter.line_segment(ends.map(|end| camera.project(end)), line);
    }
    for step in -3..=3 {
        let y = f64::from(step) * 1000.0;
        let ends = [DVec3::new(-3000.0, y, 0.0), DVec3::new(9000.0, y, 0.0)];
        painter.line_segment(ends.map(|end| camera.project(end)), line);
    }
}

fn draw_face(ui: &egui::Ui, selected: bool, polygon: Vec<Pos2>, normal: DVec3, theme: &Theme) {
    let wood = Color32::from_rgb(214, 173, 116);
    let base = if selected {
        mix(wood, theme.selection_mark, 0.62)
    } else {
        wood
    };
    let light = normal
        .dot(DVec3::new(-0.2, -0.55, 0.8).normalize())
        .max(0.0) as f32;
    let fill = mix(Color32::from_rgb(52, 40, 28), base, 0.45 + 0.55 * light);
    let edge = if selected {
        Stroke::new(1.6, theme.selection_mark)
    } else {
        Stroke::new(1.0, Color32::from_rgb(74, 54, 34))
    };
    // The edges one by one: a closed outline grows long spikes where a face is seen from the side.
    let sides = polygon.iter().zip(polygon.iter().cycle().skip(1));
    let sides: Vec<Shape> = sides
        .map(|(a, b)| Shape::line_segment([*a, *b], edge))
        .collect();
    let corners = || polygon.iter().zip(polygon.iter().cycle().skip(1));
    let area: f32 = corners().map(|(a, b)| a.x * b.y - a.y * b.x).sum();
    let around: f32 = corners().map(|(a, b)| a.distance(*b)).sum();
    if area.abs() > 1.5 * around {
        ui.painter()
            .add(Shape::convex_polygon(polygon, fill, Stroke::NONE));
    }
    ui.painter().extend(sides);
}

/// The answers so far, and a line to the pointer.
fn draw_running(
    ui: &egui::Ui,
    camera: &Camera,
    running: Option<&Running>,
    pointer: Option<Pos2>,
    theme: &Theme,
) {
    let Some(running) = running else { return };
    let point = |name: &str| {
        let values = running.params.get(name)?.as_array()?;
        let value = |index: usize| values.get(index)?.as_f64();
        Some(DVec3::new(value(0)?, value(1)?, value(2)?))
    };
    let line = Stroke::new(2.0, theme.rule_ink);
    let corner = |values: &serde_json::Value| {
        let value = |index: usize| values.get(index)?.as_f64();
        Some(camera.project(DVec3::new(value(0)?, value(1)?, value(2)?)))
    };
    let corners = running
        .params
        .get("points")
        .and_then(|list| list.as_array());
    let corners: Vec<Pos2> = corners.into_iter().flatten().filter_map(corner).collect();
    ui.painter().add(Shape::line(corners, line));
    let start = point("start")
        .or(running.anchor)
        .map(|start| camera.project(start));
    let end = point("end").map(|end| camera.project(end));
    let painter = ui.painter();
    match (start, end, pointer) {
        (Some(start), Some(end), _) => {
            painter.line_segment([start, end], line);
            painter.circle_filled(end, 4.0, theme.rule_ink);
        }
        (Some(start), None, Some(at)) => {
            painter.extend(Shape::dashed_line(&[start, at], line, 7.0, 5.0));
        }
        _ => {}
    }
    if let Some(start) = start {
        painter.circle_filled(start, 4.0, theme.rule_ink);
    }
}
