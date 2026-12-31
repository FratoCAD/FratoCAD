//! How the viewport shows the model, in the form in which a saved view keeps it. It comes back from
//! files, so nothing in it is taken for granted.

use frato_geom::DVec3;
use frato_viewport::{DisplayMode, Projection, Scene, Section, ViewportState, WorkPlane};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::views;

/// Farther than this no model reaches, in millimetres.
const FARTHEST: f64 = 1e9;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    target: [f64; 3],
    distance: f64,
    yaw: f64,
    pitch: f64,
    opening: f64,
    parallel: bool,
    display: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    plane: Option<WorkPlane>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    section: Option<Section>,
    /// Bolts, screws, dowels and plates are shown.
    #[serde(default = "yes")]
    fasteners: bool,
    /// Hidden edges are dashed.
    #[serde(default, skip_serializing_if = "is_off")]
    hidden: bool,
}

/// The same for `sheet.view`, which draws it on paper.
pub fn look(viewport: &ViewportState, scene: &Scene) -> Value {
    let camera = &viewport.camera;
    let toward = -camera.forward();
    let mut params = Map::new();
    let look = json!({"toward": toward.to_array(), "up": camera.up().to_array()});
    params.insert("look".to_owned(), look);
    if let Some(section) = scene.section() {
        let (at, toward) = (section.point(), section.normal());
        let mut section_params = Map::new();
        section_params.insert("at".to_owned(), json!(at.to_array()));
        section_params.insert("toward".to_owned(), json!(toward.to_array()));
        if let Some((right, width, height)) = section.across() {
            let across = json!({"right": right.to_array(), "width": width, "height": height});
            section_params.insert("across".to_owned(), across);
        }
        params.insert("section".to_owned(), Value::Object(section_params));
        if let Some(depth) = section.depth() {
            params.insert("depth".to_owned(), json!(depth));
        }
    }
    Value::Object(params)
}

fn is_off(switch: &bool) -> bool {
    !switch
}

fn yes() -> bool {
    true
}

const PAPER: &str = "drawing";
/// Paper with dashes, in files of version 0.2.0.
const DASHED: &str = "drawing_dashed";

/// Files of version 0.2.0 have other names for the shaded modes.
fn mode_of(name: &str) -> Option<DisplayMode> {
    match name {
        PAPER | DASHED => Some(DisplayMode::Paper),
        "shaded_edges" | "shaded" => Some(DisplayMode::Material),
        name => views::mode_named(name),
    }
}

impl Kept {
    pub fn of(viewport: &ViewportState, scene: &Scene) -> Self {
        // Every shape of the window writes the same, and older versions find the opening they always have.
        let camera = viewport.camera.as_usual();
        Self {
            target: camera.target.to_array(),
            distance: camera.distance,
            yaw: camera.yaw,
            pitch: camera.pitch,
            opening: camera.fov_y,
            parallel: camera.projection == Projection::Parallel,
            display: views::name_of(viewport.display).unwrap_or(PAPER).to_owned(),
            plane: viewport.input.plane,
            section: scene.section().copied(),
            fasteners: scene.parts_shown(),
            hidden: viewport.shading.hidden,
        }
    }

    /// Goes there and leaves all else as it is. False if the numbers make no picture.
    pub fn apply_camera(&self, viewport: &mut ViewportState) -> bool {
        let target = DVec3::from(self.target);
        let makes_sense = target.is_finite()
            && target.abs().max_element() < FARTHEST
            && (1e-3..FARTHEST).contains(&self.distance)
            && self.yaw.is_finite()
            && self.pitch.abs() <= std::f64::consts::FRAC_PI_2
            && (0.05..2.5).contains(&self.opening);
        if !makes_sense {
            return false;
        }
        let mut camera = viewport.camera;
        camera.target = target;
        camera.distance = self.distance;
        camera.yaw = self.yaw;
        camera.pitch = self.pitch;
        camera.fov_y = self.opening;
        camera.projection = if self.parallel {
            Projection::Parallel
        } else {
            Projection::Perspective
        };
        camera.find_stand();
        viewport.restore(camera);
        true
    }

    /// Goes there and shows the model as it was shown. False if the numbers make no picture.
    pub fn apply(&self, viewport: &mut ViewportState, scene: &mut Scene) -> bool {
        if !self.apply_camera(viewport) {
            return false;
        }
        if let Some(mode) = mode_of(&self.display) {
            viewport.display = mode;
            viewport.shading.hidden = self.hidden || self.display == DASHED;
        }
        // Both are put together anew, because a file may hold directions of no length.
        let plane = |plane: WorkPlane| WorkPlane::new(plane.origin, plane.x, plane.normal);
        viewport.set_work_plane(self.plane.and_then(plane));
        scene.set_section(self.section.and_then(Section::checked));
        scene.show_parts(self.fasteners);
        true
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use frato_geom::{Aabb, DVec2};
    use frato_viewport::StandardView;

    use super::*;

    #[test]
    fn the_look_at_the_model_goes_on_a_sheet() {
        let mut viewport = ViewportState::default();
        let mut scene = Scene::new();
        viewport.camera.set_view(StandardView::Front);
        let near = |value: &Value, wanted: [f64; 3]| {
            let own: [f64; 3] = serde_json::from_value(value.clone()).unwrap();
            DVec3::from(own).distance(DVec3::from(wanted)) < 1e-9
        };
        // The front is the side at low Y, so its viewer stands there.
        let front = look(&viewport, &scene);
        assert!(near(&front["look"]["toward"], [0.0, -1.0, 0.0]));
        assert!(near(&front["look"]["up"], [0.0, 0.0, 1.0]));
        assert!(front.get("section").is_none() && front.get("depth").is_none());

        let section = Section::new(DVec3::Y * 500.0, DVec3::NEG_Y).unwrap();
        scene.set_section(Some(section.with_depth(Some(200.0))));
        let cut = look(&viewport, &scene);
        assert!(near(&cut["section"]["at"], [0.0, 500.0, 0.0]));
        assert!(near(&cut["section"]["toward"], [0.0, -1.0, 0.0]));
        assert_eq!(cut["depth"], json!(200.0));
        assert!(cut["section"].get("across").is_none());

        // Of a box 400 wide, 200 deep and 600 high the sides go along.
        let bounds = Aabb::around([DVec3::ZERO, DVec3::new(400.0, 200.0, 600.0)]).unwrap();
        scene.set_section(Section::around(&bounds, DVec3::NEG_Y));
        let cut = look(&viewport, &scene);
        assert!(near(&cut["section"]["at"], [200.0, 0.0, 300.0]));
        assert!(near(&cut["section"]["across"]["right"], [1.0, 0.0, 0.0]));
        assert_eq!(cut["section"]["across"]["width"], json!(400.0));
        assert_eq!(cut["section"]["across"]["height"], json!(600.0));
        assert_eq!(cut["depth"], json!(200.0));
    }

    #[test]
    fn a_kept_view_comes_back_and_a_broken_one_changes_nothing() {
        let mut viewport = ViewportState::default();
        let mut scene = Scene::new();
        viewport.camera.target = DVec3::new(100.0, -20.0, 3000.0);
        viewport.camera.yaw = 1.25;
        viewport.toggle_projection();
        viewport.display = DisplayMode::HiddenLine;
        viewport.shading.hidden = true;
        viewport.set_work_plane(WorkPlane::new(DVec3::X, DVec3::Y, DVec3::Z));
        scene.set_section(Section::new(DVec3::Z, DVec3::Y));
        scene.show_parts(false);
        let kept = Kept::of(&viewport, &scene);
        // By way of a file.
        let file = serde_json::to_string(&kept).unwrap();

        let (mut other, mut empty) = (ViewportState::default(), Scene::new());
        let read: Kept = serde_json::from_str(&file).unwrap();
        assert!(read.apply(&mut other, &mut empty));
        assert_eq!(Kept::of(&other, &empty), kept);
        assert_eq!(other.camera, viewport.camera);

        // The camera alone, without the display and the work plane.
        let (mut near, whole) = (ViewportState::default(), Scene::new());
        let untouched = Kept::of(&near, &whole);
        assert!(kept.apply_camera(&mut near));
        assert_eq!(near.camera, viewport.camera);
        near.camera = ViewportState::default().camera;
        assert_eq!(Kept::of(&near, &whole), untouched);

        // Kept in a window of 3.3 : 1. What lies at the target is as large in one of a usual shape, with 45 degrees; a
        // standpoint, here after a turn of the wheel, has the same eye, and keeps it when the window becomes wide again.
        let wide = DVec2::new(2640.0, 800.0);
        for stands in [false, true] {
            let mut viewport = ViewportState::default();
            let camera = &mut viewport.camera;
            camera.shape_to(wide);
            if stands {
                camera.stand(DVec3::new(900.0, 2500.0, 1650.0), None);
                camera.zoom_about(camera.target, 0.9);
            }
            let (eye, pixel) = (camera.eye(), camera.pixel_size_at_target(800.0));
            let written = Kept::of(&viewport, &whole);
            assert!((written.opening - 45f64.to_radians()).abs() < 1e-12);
            assert!(written.apply_camera(&mut near));
            assert_eq!(near.camera.stands, stands);
            if stands {
                assert!(near.camera.eye().distance(eye) < 1e-6);
                near.camera.shape_to(wide);
                assert!(near.camera.eye().distance(eye) < 1e-6);
            } else {
                assert!((near.camera.pixel_size_at_target(800.0) - pixel).abs() < 1e-9);
            }
        }

        // As version 0.2.0 wrote them.
        for (name, mode, hidden) in [
            ("shaded_edges", DisplayMode::Material, false),
            ("drawing", DisplayMode::Paper, false),
            ("drawing_dashed", DisplayMode::Paper, true),
            ("wireframe", DisplayMode::Wireframe, false),
        ] {
            let mut old = serde_json::to_value(&kept).unwrap();
            let fields = old.as_object_mut().unwrap();
            fields.insert("display".to_owned(), json!(name));
            fields.remove("hidden");
            let old: Kept = serde_json::from_value(old).unwrap();
            assert!(old.apply(&mut other, &mut empty));
            assert_eq!((other.display, other.shading.hidden), (mode, hidden));
        }

        // Numbers of which no picture can be made.
        for (name, value) in [
            ("distance", json!(0.0)),
            ("distance", json!(1e300)),
            ("pitch", json!(9.0)),
            ("target", json!([1e300, 0.0, 0.0])),
            ("opening", json!(0.0)),
        ] {
            let mut broken = serde_json::to_value(&kept).unwrap();
            broken
                .as_object_mut()
                .unwrap()
                .insert(name.to_owned(), value);
            let broken: Kept = serde_json::from_value(broken).unwrap();
            let mut fresh = ViewportState::default();
            assert!(!broken.apply(&mut fresh, &mut empty), "{name}");
            assert_eq!(fresh.camera, ViewportState::default().camera);
        }
    }
}
