//! What has come into the drawing, so that the view can go there.

use std::collections::HashSet;

use frato_geom::Aabb;
use frato_session::{Scene as Drawn, Session};
use frato_viewport::Scene;

/// Elements that come into the drawing. What was hidden and comes back is not new.
#[derive(Debug, Default)]
pub struct Arrivals {
    /// The elements of the drawing that could be seen once.
    known: HashSet<u64>,
    /// The ones on the screen now.
    shown: HashSet<u64>,
    /// New ones, while others that came with them are not built yet.
    waiting: Vec<u64>,
}

impl Arrivals {
    /// Whatever is there belongs to a drawing that was opened, and nothing of it is new.
    pub fn forget(&mut self) {
        self.waiting.clear();
    }

    /// The boxes around what has come in since the last time, once all of it can be drawn. To be
    /// asked whenever the scene has changed.
    pub fn take(&mut self, session: &Session, drawn: &Drawn, scene: &Scene) -> Vec<Aabb> {
        let shown: HashSet<u64> = drawn.items.iter().map(|item| item.id).collect();
        if shown != self.shown {
            // A number may be given once more after its element was deleted.
            self.known.retain(|id| session.contains(*id));
            self.waiting.extend(shown.difference(&self.known));
            self.known.extend(&shown);
            self.shown = shown;
        }
        if drawn.pending > 0 {
            return Vec::new();
        }
        let new = std::mem::take(&mut self.waiting).into_iter();
        let entries = new.filter_map(|id| scene.entry(id));
        entries
            .filter_map(|entry| entry.world_bounds().copied())
            .collect()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::Arc;

    use frato_command::CommandHost;
    use frato_session::KernelGeometry;
    use serde_json::json;

    use super::*;
    use crate::scene::carry_over;

    #[test]
    fn only_what_was_not_there_before_is_new() {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let (mut scene, mut arrivals) = (Scene::new(), Arrivals::default());
        let beam =
            |y: i32| json!({"start": [0, y, 0], "end": [3000, y, 0], "width": 100, "height": 100});
        // The command, and where along Y what came in begins.
        for (id, params, expected) in [
            ("beam.create", beam(0), &[0.0][..]),
            ("beam.create", beam(5000), &[5000.0]),
            ("edit.select", json!({"elements": [2]}), &[]),
            ("edit.show", json!({"elements": [2], "mode": "hide"}), &[]),
            ("edit.show", json!({"mode": "all"}), &[]),
            (
                "modify.move",
                json!({"elements": [2], "by": [0, 900, 0]}),
                &[],
            ),
            ("edit.delete", json!({"elements": [2]}), &[]),
            ("edit.undo", json!({}), &[5900.0]),
        ] {
            session.execute(id, &params).unwrap();
            session.wait_idle();
            let drawn = session.scene();
            carry_over(&drawn, &mut scene);
            let new = arrivals.take(&session, &drawn, &scene);
            let begins: Vec<f64> = new.iter().map(|bounds| bounds.min.y.round()).collect();
            assert_eq!(begins, expected, "{id} {params}");
        }
    }
}
