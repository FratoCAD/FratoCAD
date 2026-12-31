//! Parts that hang at the cursor until they are placed: from the clipboard, a file or the catalogue. The
//! view draws them transparent, with their base point where the pointer is.

use std::sync::Arc;

use frato_geom::{DVec3, Frame, Plane};
use frato_session::Session;
use frato_ui::Running;
use frato_viewport::primitives::box_mesh;
use frato_viewport::{ItemId, Scene, SceneItem};
use serde_json::Value;

use crate::scene;

/// Their numbers in the view begin here, far from those of elements.
const FIRST: ItemId = 1 << 50;

/// The number of the timber that is being drawn.
const TIMBER: ItemId = FIRST - 1;
const WOOD: [f32; 3] = [0.85, 0.68, 0.45];

/// The timber that is being drawn, transparent, before there is one.
#[derive(Default)]
pub struct Drawn {
    lies: Option<(Frame, DVec3)>,
}

impl Drawn {
    /// Shows it in this place with this length, width and height, or takes it out of the view.
    pub fn show(&mut self, lies: Option<(Frame, DVec3)>, scene: &mut Scene) {
        if self.lies == lies {
            return;
        }
        self.lies = lies;
        scene.remove(TIMBER);
        if let Some((frame, size)) = lies {
            let mesh = Arc::new(box_mesh(DVec3::ZERO, size));
            scene.insert(SceneItem {
                ghost: true,
                ..SceneItem::new(TIMBER, mesh, frame, WOOD)
            });
        }
    }
}

/// The numbers of parts that are being turned begin here.
const TURNED: ItemId = 1 << 51;
/// Of more parts nothing is shown before Enter: each of them is drawn twice.
const MOST_TURNED: usize = 1000;

/// What the picture of the turned parts depends on: the command, the state of the drawing, what is chosen in it, and
/// whether its solids are still being built.
type Turns = (&'static str, Value, u64, Vec<u64>, bool);

/// The parts that a command turns, transparent, where they will lie.
#[derive(Default)]
pub struct Turned {
    what: Option<Turns>,
    count: usize,
    hidden: Vec<ItemId>,
}

impl Turned {
    /// Shows where the parts will lie with this command, or takes them out of the view.
    pub fn show(
        &mut self,
        session: &Session,
        turns: Option<(&'static str, Value)>,
        scene: &mut Scene,
    ) {
        let what = turns.map(|(id, params)| {
            let revision = session.scene_revision();
            (id, params, revision, session.selection(), session.busy())
        });
        if self.what == what {
            return;
        }
        self.leave(scene);
        if let Some((_, params, ..)) = what.as_ref().filter(|(id, ..)| *id == "modify.mirror") {
            self.mirror(session, params, scene);
            self.what = what;
            return;
        }
        let lies = what
            .as_ref()
            .and_then(|(id, params, ..)| session.would_turn(id, params));
        let lies = lies.filter(|lies| lies.len() <= MOST_TURNED);
        let ghosts = lies.unwrap_or_default().into_iter();
        let ghosts = ghosts.filter_map(|(id, [was, will])| {
            let item = scene.get(id).filter(|item| item.visible)?;
            Some((item.clone(), carried(&item.frame, &was, &will)?))
        });
        let ghosts: Vec<_> = (TURNED..).zip(ghosts).collect();
        self.count = ghosts.len();
        for (id, (item, frame)) in ghosts {
            scene.insert(SceneItem {
                id,
                frame,
                ghost: true,
                selected: false,
                ..item
            });
        }
        self.what = what;
    }

    pub fn leave(&mut self, scene: &mut Scene) {
        for id in (TURNED..).take(std::mem::take(&mut self.count)) {
            scene.remove(id);
        }
        for id in self.hidden.drain(..) {
            scene.set_visible(id, true);
        }
        self.what = None;
    }

    fn mirror(&mut self, session: &Session, params: &Value, scene: &mut Scene) {
        let Some((plane, parts, copy)) = session.would_mirror(params) else {
            return;
        };
        if parts.len() > MOST_TURNED {
            return;
        }
        for part in parts {
            let id = TURNED + self.count as u64;
            let image = scene
                .get(part)
                .filter(|item| item.visible)
                .and_then(|item| mirror_image(id, item, plane));
            if let Some(image) = image {
                scene.insert(image);
                self.count += 1;
                if !copy {
                    scene.set_visible(part, false);
                    self.hidden.push(part);
                }
            }
        }
    }
}

fn mirror_image(id: ItemId, item: &SceneItem, plane: Plane) -> Option<SceneItem> {
    let reflect = |dir: DVec3| dir - 2.0 * dir.dot(plane.normal()) * plane.normal();
    let before = &item.frame;
    let origin = plane.origin() + reflect(before.origin() - plane.origin());
    // Keep a right-handed frame; the opposite local X and the reversed winding are in the mesh.
    let frame = Frame::new(origin, -reflect(before.x()), reflect(before.y())).ok()?;
    let mut mesh = (*item.mesh).clone();
    for point in mesh
        .positions
        .iter_mut()
        .chain(&mut mesh.normals)
        .chain(mesh.edges.iter_mut().flatten())
    {
        point.x = -point.x;
    }
    for triangle in &mut mesh.triangles {
        triangle.swap(1, 2);
    }
    Some(SceneItem {
        id,
        frame,
        mesh: Arc::new(mesh),
        ghost: true,
        selected: false,
        ..item.clone()
    })
}

/// Where a frame comes to lie that goes along from one place to the other.
fn carried(frame: &Frame, was: &Frame, will: &Frame) -> Option<Frame> {
    let turned = |v: DVec3| will.vector_to_world(was.vector_to_local(v));
    let origin = will.point_to_world(was.point_to_local(frame.origin()));
    Frame::new(origin, turned(frame.x()), turned(frame.y())).ok()
}

#[derive(Default)]
pub struct Hanging {
    /// The command and what it brings, as long as it is running.
    what: Option<(String, Value, u64)>,
    /// The parts as a drawing of their own, which builds their solids.
    parts: Option<Session>,
    /// Their base point.
    base: DVec3,
    /// The revision of that drawing that `items` shows.
    shown: Option<u64>,
    items: Vec<SceneItem>,
    /// How many of them are in the view, and where.
    drawn: usize,
    at: Option<(DVec3, DVec3, f64)>,
}

impl Hanging {
    /// Shows what the running command would place at this point. True while there is more to come.
    pub fn show(
        &mut self,
        session: &Session,
        running: Option<&Running>,
        place: Option<DVec3>,
        scene: &mut Scene,
    ) -> bool {
        let of = |name: &str| {
            running
                .and_then(|running| running.params.get(name))
                .cloned()
        };
        let source = of("path").or_else(|| of("part")).unwrap_or_default();
        let what = running.filter(|running| frato_ui::places(running.command));
        let what = what.map(|own| (own.command.to_owned(), source, session.clipboard_state()));
        if self.what != what {
            self.leave(scene);
            *self = Self::default();
            if let Some((parts, base)) = running
                .filter(|_| what.is_some())
                .and_then(|own| session.hanging(own.command, &own.params))
            {
                self.parts = Some(parts);
                self.base = base;
            }
            self.what = what;
        }
        let Some(mut parts) = self.parts.take() else {
            return false;
        };
        parts.poll();
        if self.shown != Some(parts.scene_revision()) {
            self.shown = Some(parts.scene_revision());
            self.leave(scene);
            self.items = ghosts(&mut parts);
        }
        let is_busy = parts.busy();
        self.parts = Some(parts);
        let Some(place) = place else {
            self.leave(scene);
            return is_busy;
        };
        let turn = of("turn").and_then(|turn| turn.as_f64()).unwrap_or(0.0);
        let base = of("base").and_then(|base| serde_json::from_value::<[f64; 3]>(base).ok());
        let base = base.map_or(self.base, DVec3::from);
        if self.at != Some((place, base, turn)) || self.drawn != self.items.len() {
            for item in &self.items {
                let Some(frame) = placed(&item.frame, base, place, turn) else {
                    continue;
                };
                if !scene.update(item.id, |old| old.frame = frame) {
                    scene.insert(SceneItem {
                        frame,
                        ..item.clone()
                    });
                }
            }
            self.drawn = self.items.len();
            self.at = Some((place, base, turn));
        }
        is_busy
    }

    /// Whether some of them cannot be seen yet.
    pub fn is_busy(&self) -> bool {
        self.parts.as_ref().is_some_and(Session::busy)
    }

    /// Takes them out of the view. They are no part of the drawing, and nothing that looks at the drawing may
    /// count them.
    pub fn leave(&mut self, scene: &mut Scene) {
        for item in &self.items {
            scene.remove(item.id);
        }
        self.drawn = 0;
        self.at = None;
    }
}

/// Everything that can be seen of these parts, bolts too.
fn ghosts(parts: &mut Session) -> Vec<SceneItem> {
    let mut model = Scene::new();
    scene::carry_over(&parts.scene(), &mut model);
    let items = model.entries().iter().map(|entry| entry.item.clone());
    let bolts = model
        .parts()
        .map(|part| SceneItem::new(0, part.mesh.clone(), part.frame, part.color));
    let all = (FIRST..).zip(items.chain(bolts));
    all.map(|(id, item)| SceneItem {
        id,
        ghost: true,
        selected: false,
        ..item
    })
    .collect()
}

/// Where a part comes to lie: turned about the vertical through the base point, which goes to the place.
fn placed(frame: &Frame, base: DVec3, place: DVec3, turn: f64) -> Option<Frame> {
    let (sin, cos) = turn.sin_cos();
    let turned = |v: DVec3| DVec3::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos, v.z);
    let origin = place + turned(frame.origin() - base);
    Frame::new(origin, turned(frame.x()), turned(frame.y())).ok()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use frato_command::CommandHost;
    use frato_geom::Aabb;
    use frato_session::KernelGeometry;
    use serde_json::json;

    use super::*;

    #[test]
    fn parts_hang_where_the_command_puts_them() {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let beam =
            json!({"start": [100, 50, 0], "end": [3100, 50, 0], "width": 100, "height": 100});
        session.execute("beam.create", &beam).unwrap();
        session.wait_idle();
        session
            .execute(
                "clipboard.copy",
                &json!({"elements": [1], "base": [0, 0, 0]}),
            )
            .unwrap();
        let running = |turn: f64| Running {
            command: "clipboard.paste",
            params: json!({ "turn": turn }),
            asked: Some("to"),
            wanted: frato_ui::Wanted::Point,
            reference: None,
            anchor: None,
            lock: None,
            distance: None,
            target: None,
            measures: None,
        };
        let (mut hanging, mut scene) = (Hanging::default(), Scene::new());
        let place = DVec3::new(5000.0, 0.0, 0.0);
        for turn in [0.0, std::f64::consts::FRAC_PI_2] {
            let running = running(turn);
            while hanging.show(&session, Some(&running), Some(place), &mut scene) {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let shown: Vec<Aabb> = scene
                .entries()
                .iter()
                .filter_map(|entry| entry.world_bounds().copied())
                .collect();
            let mut placed = Session::new(Arc::new(KernelGeometry));
            placed.set_clipboard(&session.clipboard().unwrap()).unwrap();
            let to = json!({"to": place.to_array(), "turn": turn});
            placed.execute("clipboard.paste", &to).unwrap();
            placed.wait_idle();
            let mut there = Scene::new();
            scene::carry_over(&placed.scene(), &mut there);
            let there = there.entries()[0].world_bounds().copied().unwrap();
            assert_eq!(shown.len(), 1);
            assert!((shown[0].min - there.min).length() < 1e-3, "{turn}");
            assert!((shown[0].max - there.max).length() < 1e-3, "{turn}");
        }
        hanging.show(&session, None, Some(place), &mut scene);
        assert!(scene.is_empty());
    }
}
