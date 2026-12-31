//! The edge under the pointer while a command asks for the axis of a turn. A click on it gives the axis its direction
//! and its place. Of a round part it is the axis of its own.

use egui::Rect;
use frato_geom::{DVec2, DVec3};
use frato_session::Session;
use frato_ui::theme::Theme;
use frato_viewport::{
    Camera, ItemId, Scene, Snap, SnapKind, SnapKinds, SnapQuery, ViewportState, edge_under,
    edge_within, face_under,
};

use crate::angles::{EDGE, Round, axis_of, light};

#[derive(Debug, Default)]
pub struct TurnAxis {
    /// What a click takes at this moment.
    pub ends: Option<[DVec3; 2]>,
    /// The axis of the round face the pointer was over last, if it is round.
    round: Option<Round>,
}

impl TurnAxis {
    /// Without the points that an edge has all along or in its middle: there the edge itself is meant.
    pub fn snap_kinds(usual: SnapKinds) -> SnapKinds {
        let along = [SnapKind::OnEdge, SnapKind::EdgeMidpoint];
        along.into_iter().fold(usual, SnapKinds::without)
    }

    /// Something in the model may lie elsewhere now.
    pub fn look_again(&mut self) {
        self.round = None;
    }

    /// Finds out what a click at this place would take, where the view has marked this point. The edges of the timbers that
    /// turn reach as far on a slim face as anywhere. Returns whether that is something else than before.
    pub fn look(
        &mut self,
        session: &mut Session,
        (viewport, scene): (&ViewportState, &Scene),
        pointer: Option<(DVec2, DVec2)>,
        marked: Option<Snap>,
        turning: &[ItemId],
    ) -> bool {
        let marked = marked.filter(|snap| snap.kind.is_point());
        let ends = pointer.and_then(|(cursor, size)| {
            let mut query = SnapQuery::new(cursor, size, EDGE);
            query.aids_behind = false;
            query.respect_occlusion = !viewport.display.see_through(viewport.shading);
            let camera = &viewport.camera;
            let far = |point: DVec3| {
                camera
                    .project(point, size)
                    .map(|(at, _)| at.distance(cursor))
            };
            let own = turning.iter().filter_map(|id| {
                query.only_item = Some(*id);
                let edge = edge_within(scene, camera, &query)?;
                Some((far(edge.point)?, edge))
            });
            let own = own.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, edge)| edge);
            query.only_item = None;
            let edge = edge_under(scene, camera, &query).or(own);
            // A corner or a crossing is the first of two points, but on an edge only one of its own or one that is nearer.
            if let Some(snap) = marked {
                let edge = edge.as_ref()?;
                let is_nearer = far(snap.point)? <= far(edge.point)?;
                let [a, b] = edge.ends;
                let along = (b - a).normalize_or_zero();
                let beside = (snap.point - a).reject_from_normalized(along).length();
                if is_nearer || beside < frato_geom::POINT_TOLERANCE {
                    return None;
                }
            }
            if let Some(edge) = edge {
                let is_there = edge.item.is_none_or(|item| session.is_built(item));
                return is_there.then_some(edge.ends);
            }
            let hit = face_under(scene, camera, &query)?;
            axis_of(session, &hit, &mut self.round)
        });
        let is_other = self.ends != ends;
        self.ends = ends;
        is_other
    }

    pub fn draw(&self, ui: &egui::Ui, rect: Rect, camera: &Camera, theme: &Theme) {
        if let Some(ends) = self.ends {
            light(&ui.painter_at(rect), rect, camera, ends, theme);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::Arc;

    use frato_command::CommandHost;
    use frato_session::KernelGeometry;
    use frato_viewport::{PointInput, StandardView, resolve_point};
    use serde_json::json;

    use super::*;
    use crate::scene;

    /// A beam 100 x 200 on the ground along X, and beside it a round post of 200.
    #[test]
    fn an_edge_and_a_round_post_give_the_axis_but_a_corner_is_a_point() {
        const SIZE: DVec2 = DVec2::new(1200.0, 800.0);
        let mut session = Session::new(Arc::new(KernelGeometry));
        let beam = json!({"start": [0, 0, 0], "end": [3000, 0, 0], "width": 100, "height": 200});
        session.execute("beam.create", &beam).unwrap();
        let beam = session.elements()[0].id;
        let post = json!({"start": [1500, 1500, 0], "end": [1500, 1500, 1000], "diameter": 200});
        session.execute("beam.round", &post).unwrap();
        session.wait_idle();
        let mut shown = Scene::new();
        scene::carry(&session.scene(), None, &mut shown);
        let mut viewport = ViewportState::default();
        viewport.camera.set_view(StandardView::Isometric);
        viewport.camera.fit(&shown.corners(), SIZE);
        let low = shown.entries()[0].world_bounds().unwrap().min;
        let top = low.z + 200.0;
        let middle = shown.entries()[1].world_bounds().unwrap().centre();
        let mut axis = TurnAxis::default();
        let mut look = |at: DVec3, aside: DVec2| {
            let at = viewport.camera.project(at, SIZE).unwrap().0 + aside;
            let input = PointInput {
                snap_kinds: TurnAxis::snap_kinds(SnapKinds::ALL),
                ..PointInput::default()
            };
            let found = resolve_point(&shown, &viewport.camera, SIZE, at, &input);
            let view = (&viewport, &shown);
            axis.look(&mut session, view, Some((at, SIZE)), found.snap, &[beam]);
            axis.ends
        };
        // In its middle as well as elsewhere, and eight pixels above and below it, where the faces are slim.
        let (on, below) = (DVec2::ZERO, DVec2::new(0.0, 8.0));
        for (x, aside) in [(1500.0, on), (700.0, on), (700.0, below), (700.0, -below)] {
            let [a, b] = look(DVec3::new(x, low.y, top), aside).unwrap();
            assert!((a - b).abs().abs_diff_eq(DVec3::X * 3000.0, 1e-6));
            assert!((a.y - low.y).abs() < 1e-6 && (a.z - top).abs() < 1e-6);
        }
        assert_eq!(look(DVec3::new(0.0, low.y, top), on), None);
        let [a, b] = look(middle, on).unwrap();
        for end in [a, b] {
            assert!(end.truncate().abs_diff_eq(middle.truncate(), 0.01), "{end}");
        }
        assert_eq!(look(DVec3::new(800.0, low.y, low.z + 100.0), on), None);
    }
}
