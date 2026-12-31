//! The handle of the section in the view: it stands where the section is and moves it along its
//! normal.

use egui::{
    Align2, CursorIcon, FontId, Id, Pos2, Rect, Role, Sense, Stroke, Vec2, WidgetInfo, vec2,
};
use frato_command::Language;
use frato_geom::{DVec2, DVec3};
use frato_ui::{place_within, theme::Theme};
use frato_viewport::{Scene, Section, ViewportState};

/// Half the length of the arrow, in points.
const REACH: f32 = 26.0;

/// Draws the handle and moves the section while it is dragged.
pub fn handle(
    ui: &egui::Ui,
    rect: Rect,
    viewport: &ViewportState,
    scene: &mut Scene,
    theme: &Theme,
    language: Language,
) {
    let Some(section) = scene.section().copied() else {
        return;
    };
    let size = DVec2::new(rect.width().into(), rect.height().into());
    let place = |point: DVec3| {
        let (at, _) = viewport.camera.project(point, size)?;
        Some(rect.min + vec2(at.x as f32, at.y as f32))
    };
    let Some(at) = place(section.point()) else {
        return;
    };
    let depth = viewport.camera.depth_of(section.point()).max(1e-3);
    let pixel = viewport.camera.pixel_size_at_depth(depth, size.y);
    let way = place(section.point() + section.normal() * pixel * 100.0).map(|end| end - at);
    let (direction, per_point) = along(way.unwrap_or(Vec2::ZERO), pixel);
    // Where the point is out of the picture, the handle waits at the edge.
    let centre = place_within(rect.shrink(REACH + 14.0), at);
    let area = Rect::from_center_size(centre, Vec2::splat(2.0 * REACH + 8.0));

    let id = Id::unique("frato section handle");
    let response = ui.interact(area, id, Sense::drag());
    if response.drag_started() {
        ui.data_mut(|data| data.insert_temp(id, section));
    }
    let begun: Option<Section> = ui.data(|data| data.get_temp(id));
    if response.dragged()
        && let Some(begun) = begun
        && let Some((from, to)) = ui.input(|input| {
            let pointer = &input.pointer;
            pointer.press_origin().zip(pointer.latest_pos())
        })
    {
        let by = f64::from((to - from).dot(direction)) * per_point;
        scene.set_section(Some(begun.moved(rounded(by, per_point))));
        ui.ctx().request_repaint();
    }
    let label = match language {
        Language::German => "Schnittansicht verschieben",
        Language::English => "Move the section",
    };
    response.widget_info(|| WidgetInfo::labeled(Role::Slider, true, label));
    let held = response.hovered() || response.dragged();
    response.on_hover_and_drag_cursor(CursorIcon::Grab);

    let painter = ui.painter_at(rect);
    let (ground, ink) = if held {
        (theme.rule, theme.on_rule)
    } else {
        (theme.panel, theme.ink)
    };
    painter.circle(centre, REACH, ground, Stroke::new(1.5, theme.outline));
    let line = Stroke::new(2.0, ink);
    for sign in [-1.0, 1.0] {
        let tip = centre + direction * sign * (REACH - 8.0);
        painter.arrow(centre, tip - centre, line);
    }
    let position = scene.section().and_then(position);
    if let Some(text) = position.map(|(axis, at)| format!("{axis} {at:.0} mm")) {
        let text = painter.layout_no_wrap(text, FontId::proportional(13.0), theme.ink);
        let below: Pos2 = centre + vec2(0.0, REACH + 12.0);
        let label = Align2::CENTER_CENTER.anchor_size(below, text.size());
        painter.rect_filled(label.expand2(vec2(6.0, 3.0)), 3.0, theme.panel);
        painter.galley(label.min, text, theme.ink);
    }
}

/// The direction on the screen in which the section moves towards the viewer, and how many
/// millimetres one point there is worth. `way` is what 100 points along the normal look like;
/// `pixel` is how much of the model one point shows.
fn along(way: Vec2, pixel: f64) -> (Vec2, f64) {
    if way.length() < 12.0 {
        // One looks straight onto the section: upwards is towards the viewer.
        return (Vec2::UP, pixel);
    }
    (way.normalized(), pixel * 100.0 / f64::from(way.length()))
}

/// Whole steps that fit the picture: single millimetres only where they can be seen.
fn rounded(by: f64, per_point: f64) -> f64 {
    let steps = [1.0, 5.0, 10.0, 50.0, 100.0];
    let step = steps.into_iter().find(|step| *step >= per_point);
    let step = step.unwrap_or(1000.0);
    (by / step).round() * step
}

/// Where a section square to a main axis lies on it.
fn position(section: &Section) -> Option<(&'static str, f64)> {
    let axes = [("x", DVec3::X), ("y", DVec3::Y), ("z", DVec3::Z)];
    let (name, axis) = axes
        .into_iter()
        .find(|(_, axis)| axis.dot(section.normal()).abs() > 1.0 - 1e-9)?;
    Some((name, section.point().dot(axis)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One point on the screen shows 4 mm of the model.
    #[test]
    fn the_handle_follows_the_pointer_in_whole_steps() {
        // (what 100 points along the normal look like, drag, how far the section moves)
        let cases = [
            // Seen from the side the section moves as far as the pointer: 30 points, 120 mm.
            (vec2(100.0, 0.0), vec2(30.0, 7.0), 120.0),
            (vec2(100.0, 0.0), vec2(-30.0, 0.0), -120.0),
            // Foreshortened to a half: 8 mm a point, 29 points are 232 mm, in steps of 10.
            (vec2(0.0, 50.0), vec2(0.0, 29.0), 230.0),
            // Seen from the front, upwards is towards the viewer: 10 points, 40 mm.
            (vec2(1.0, 2.0), vec2(0.0, -10.0), 40.0),
        ];
        for (way, drag, expected) in cases {
            let (direction, per_point) = along(way, 4.0);
            let by = f64::from(drag.dot(direction)) * per_point;
            let moved = rounded(by, per_point);
            assert!((moved - expected).abs() < 1e-3, "{way:?} {drag:?}: {moved}");
        }
    }
}
