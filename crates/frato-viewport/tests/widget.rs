#![allow(clippy::unwrap_used)] // test helpers

//! The widget with real input and a graphics device, but without a window.

use std::f64::consts::PI;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, pos2, vec2};
use egui_kittest::wgpu::create_render_state;
use egui_wgpu::{RenderState, RendererOptions, WgpuSetupCreateNew};
use frato_geom::{Aabb, DVec2, DVec3, Frame};
use frato_viewport::gpu::with_windows_compiler;
use frato_viewport::primitives::{box_mesh, cylinder_mesh};
use frato_viewport::{
    Aid, AidShape, Camera, Dimension, DisplayMode, Highlight, Language, LockDirection, Marker,
    Part, PartAxes, RenderView, Scene, SceneItem, SnapKind, SnapKinds, StandardView, Target,
    TargetClick, Theme, ViewportEvent, ViewportState, WorkPlane,
};

const SIZE: egui::Vec2 = vec2(800.0, 600.0);

/// The device is opened once, and one test at a time draws with it.
static GPU: Mutex<Option<RenderState>> = Mutex::new(None);

struct Desk {
    ctx: egui::Context,
    gpu: MutexGuard<'static, Option<RenderState>>,
    state: ViewportState,
    scene: Scene,
    time: f64,
    theme: Theme,
    /// Where the pointer goes in the next frame.
    pointer: Option<Pos2>,
    /// Of the view, in points, and the pixels for one of them.
    size: egui::Vec2,
    pixels_per_point: f32,
}

/// What came of one frame.
struct Frames {
    events: Vec<ViewportEvent>,
    clicked: Option<TargetClick>,
    is_new: bool,
    /// What is written over the picture, and where the middle of it is.
    texts: Vec<(String, Pos2)>,
}

/// Seen from the front, X points to the right and Z up; Y points away and cannot be hit. The cross stands 56
/// from the left and from the bottom of the view, and its arms are 32 long.
#[test]
fn a_press_on_the_axis_cross_says_which_axis() {
    let mut state = ViewportState::default();
    state.set_view(StandardView::Front);
    let view = egui::Rect::from_min_size(pos2(100.0, 50.0), SIZE);
    for (right, up, expected) in [
        (20.0, 3.0, Some(LockDirection::X)),
        (-4.0, 40.0, Some(LockDirection::Z)),
        (0.0, 0.0, None),
        (30.0, 30.0, None),
        (-20.0, 0.0, None),
    ] {
        let at = pos2(100.0 + 56.0 + right, 50.0 + 600.0 - 56.0 - up);
        assert_eq!(state.axis_at(view, at), expected, "{right} {up}");
    }
}

/// Every arm is met on the side of the view where its axis goes, the timber lies behind the cross.
#[test]
fn a_click_on_the_axis_cross_turns_the_view_and_chooses_nothing() {
    let mut desk = Desk::new();
    let cross = pos2(56.0, SIZE.y - 56.0);
    let (right, up) = (vec2(20.0, 0.0), vec2(0.0, -20.0));
    let forward = |desk: &Desk| desk.state.camera.forward();
    for (name, beside, wanted) in [
        ("X from the front", right, -DVec3::X),
        ("Y from the right", right, -DVec3::Y),
        ("Z from the back", up, -DVec3::Z),
        (
            "the middle",
            egui::Vec2::ZERO,
            DVec3::new(-1.0, 1.0, -1.0).normalize(),
        ),
    ] {
        // Two quick clicks would be a double click.
        desk.time += 2.0;
        let middle = desk.state.camera.target;
        let way = cross - (SIZE / 2.0).to_pos2();
        let depth = desk.state.camera.depth_of(middle);
        let camera = &mut desk.state.camera;
        camera.pan(way.x.into(), way.y.into(), SIZE.y.into(), depth);
        assert!(desk.place(middle).distance(cross) < 1.0, "{name}");
        let done = desk.click(cross + beside);
        assert!(
            done.events.iter().all(is_no_click),
            "{name}: {:?}",
            done.events
        );
        assert!(
            done.clicked.is_none() && desk.state.active().is_none(),
            "{name}"
        );
        assert!(
            (forward(&desk) - wanted).length() < 1e-9,
            "{name}: {}",
            forward(&desk)
        );
    }
    // The second press of a double click meets another arm, and it counts as little as empty space.
    desk.time += 2.0;
    desk.state.set_view(StandardView::Front);
    desk.frame(vec![]);
    for _ in 0..2 {
        let done = desk.click(cross + right);
        assert!(done.events.iter().all(is_no_click), "{:?}", done.events);
        assert!((forward(&desk) + DVec3::X).length() < 1e-9);
    }
    // A command that asks for a direction gets the arm, and the view stays.
    desk.time += 2.0;
    desk.state.asks_point = true;
    let done = desk.click(cross + right);
    assert!(!done.events.iter().all(is_no_click));
    assert!((forward(&desk) + DVec3::X).length() < 1e-9);
}

fn is_no_click(event: &ViewportEvent) -> bool {
    !matches!(
        event,
        ViewportEvent::Clicked { .. } | ViewportEvent::ClickedEmpty { .. }
    )
}

impl Desk {
    /// A timber of 1000 x 100 x 200 with a bolt that stands out of its front in the middle.
    fn new() -> Self {
        // Devices that are opened and closed at the same time have hung in the driver.
        let mut gpu = GPU.lock().unwrap_or_else(PoisonError::into_inner);
        if gpu.is_none() {
            let mut setup = WgpuSetupCreateNew::without_display_handle();
            setup.instance_descriptor = with_windows_compiler(setup.instance_descriptor);
            *gpu = Some(create_render_state(
                setup.into(),
                RendererOptions::default(),
            ));
        }
        let mut scene = Scene::new();
        let timber = box_mesh(DVec3::ZERO, DVec3::new(1000.0, 100.0, 200.0));
        scene.insert(SceneItem::new(1, Arc::new(timber), Frame::WORLD, [0.7; 3]));
        let bolt = Arc::new(cylinder_mesh(30.0, 150.0, 24));
        let place = DVec3::new(500.0, 110.0, 100.0);
        let frame = Frame::new(place, DVec3::X, DVec3::Z).unwrap();
        scene.insert_part(Part::new(5, 1, bolt, frame, [0.5; 3]));
        let mut desk = Self {
            ctx: egui::Context::default(),
            gpu,
            state: ViewportState::default(),
            scene,
            time: 0.0,
            theme: Theme::dark(),
            pointer: None,
            size: SIZE,
            pixels_per_point: 1.0,
        };
        desk.state.set_view(StandardView::Front);
        desk.state.asks_point = false;
        // The first frame frames the scene, the second one knows where everything is.
        desk.frame(vec![]);
        desk.frame(vec![]);
        desk
    }

    /// One frame, 20 ms after the last one.
    fn frame(&mut self, events: Vec<Event>) -> Frames {
        self.time += 0.02;
        let mut input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..RawInput::default()
        };
        let window = input.viewports.entry(egui::ViewportId::ROOT).or_default();
        window.native_pixels_per_point = Some(self.pixels_per_point);
        let (state, scene, theme) = (&mut self.state, &self.scene, &self.theme);
        let gpu = self.gpu.as_ref().unwrap();
        let mut frames = Frames {
            events: vec![],
            clicked: None,
            is_new: false,
            texts: vec![],
        };
        let output = self.ctx.run_ui(input, |ui| {
            let shown = frato_viewport::show(ui, state, scene, theme, gpu);
            frames.events.extend(shown.events);
            frames.clicked = frames.clicked.or(shown.clicked);
            frames.is_new |= shown.is_new;
        });
        for shown in &output.shapes {
            if let egui::Shape::Text(text) = &shown.shape {
                let middle = text.visual_bounding_rect().center();
                frames.texts.push((text.galley.text().to_owned(), middle));
            }
        }
        output.drop_without_applying_deltas();
        frames
    }

    fn button(at: Pos2, pressed: bool) -> Event {
        Self::press(at, PointerButton::Primary, pressed)
    }

    fn press(at: Pos2, button: PointerButton, pressed: bool) -> Event {
        Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    fn click(&mut self, at: Pos2) -> Frames {
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![Self::button(at, true)]);
        self.frame(vec![Self::button(at, false)])
    }

    fn drag(&mut self, from: Pos2, to: Pos2) -> Vec<ViewportEvent> {
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![Self::button(from, true)]);
        let way = to - from;
        let mut events = Vec::new();
        for step in [0.3, 0.7, 1.0] {
            let at = from + way * step;
            events.extend(self.frame(vec![Event::PointerMoved(at)]).events);
        }
        events.extend(self.frame(vec![Self::button(to, false)]).events);
        events
    }

    /// Where a point is on the screen.
    fn place(&self, point: DVec3) -> Pos2 {
        let size = DVec2::new(f64::from(SIZE.x), f64::from(SIZE.y));
        let (px, _) = self.state.camera.project(point, size).unwrap();
        pos2(px.x as f32, px.y as f32)
    }
}

/// The lists open below and the view is 1980 x 600, 3.3 : 1. By hand: over the height it opens
/// 2 atan(1.4 * tan 22.5 / 3.3) = 19.93 degrees, and a pixel at the target is as many millimetres as before.
#[test]
fn a_wide_window_shapes_the_view_before_anything_reckons_with_it() {
    let wide = |desk: &mut Desk| desk.size = vec2(1980.0, 600.0);
    let opens = |camera: &Camera| (camera.fov_y.to_degrees() - 19.93).abs() < 0.01;
    let seen = |camera: &Camera| camera.pixel_size_at_target(600.0);
    let mut desk = Desk::new();
    let chosen = Camera {
        target: DVec3::new(1000.0, 0.0, 100.0),
        yaw: -1.0,
        projection: frato_viewport::Projection::Perspective,
        ..desk.state.camera
    };
    // Somebody has chosen this view, so that nothing fits it to the window. The pointer is on the other end of the
    // timber already in the frame in which the window becomes wide.
    desk.state.go(chosen);
    desk.frame(vec![]);
    wide(&mut desk);
    let mut then = chosen;
    then.shape_to(DVec2::new(1980.0, 600.0));
    let end = DVec3::new(10.0, 0.0, 100.0);
    let (at, _) = then.project(end, DVec2::new(1980.0, 600.0)).unwrap();
    let at = pos2(at.x as f32, at.y as f32);
    desk.frame(vec![Event::PointerMoved(at)]);
    let camera = desk.state.camera;
    assert!(opens(&camera), "{camera:?}");
    assert!((seen(&camera) / seen(&chosen) - 1.0).abs() < 1e-9);
    let point = desk.state.resolved_point().unwrap().point;
    assert!(point.distance(end) < 15.0, "{point}");

    // In the middle of a movement: it goes on, and ends where it was to end.
    // The first one gives the device back.
    drop(desk);
    let mut desk = Desk::new();
    desk.state.transition = 0.2;
    desk.state.camera.projection = chosen.projection;
    desk.state.go(chosen);
    desk.frame(vec![]);
    desk.frame(vec![]);
    wide(&mut desk);
    desk.frame(vec![]);
    assert!(desk.state.is_flying() && opens(&desk.state.camera));
    desk.time += 1.0;
    desk.frame(vec![]);
    let camera = desk.state.camera;
    assert!(!desk.state.is_flying() && opens(&camera) && camera.is_like(&chosen));

    // Whoever stands in the model and turns the wheel stays there.
    desk.state.transition = 0.0;
    desk.size = SIZE;
    let mut camera = desk.state.camera;
    camera.stand(DVec3::new(500.0, -4000.0, 1650.0), Some(DVec3::ZERO));
    desk.state.go(camera);
    let middle = (SIZE / 2.0).to_pos2();
    desk.frame(vec![Event::PointerMoved(middle)]);
    desk.frame(vec![Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, 60.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    }]);
    for _ in 0..30 {
        desk.frame(vec![]);
    }
    let eye = desk.state.camera.eye();
    assert!(eye.distance(camera.eye()) > 10.0, "the wheel has turned");
    wide(&mut desk);
    desk.frame(vec![]);
    assert!(opens(&desk.state.camera));
    assert!(desk.state.camera.eye().distance(eye) < 1e-6);
}

/// The model is drawn once for each change that can be seen, and not for a picture of the window in which
/// nothing of it changed.
#[test]
fn the_model_is_drawn_again_only_if_something_in_it_changed() {
    type Change = fn(&mut Desk);
    // Everything that a picture is made of. What comes new to it does not compile here, and wants a change below.
    let _ = |view: RenderView<'_>| {
        let RenderView {
            camera: _,
            size: _,
            display: _,
            theme: _,
            hovered: _,
            grid: _,
            work_plane: _,
            pixels_per_point: _,
        } = view;
    };
    let changes: [(&str, Change); 25] = [
        ("pointer on the timber", |desk| {
            desk.pointer = Some(desk.place(DVec3::new(300.0, 0.0, 100.0)));
        }),
        ("pointer on the bolt", |desk| {
            desk.pointer = Some(desk.place(DVec3::new(500.0, -40.0, 100.0)));
        }),
        ("pointer on nothing", |desk| {
            desk.pointer = Some(pos2(400.0, 5.0));
        }),
        ("choice", |desk| desk.scene.set_selected(1, true)),
        ("choice of nothing", |desk| desk.scene.clear_selection()),
        ("highlight", |desk| {
            desk.scene.set_highlight(1, Some(Highlight::Finding));
        }),
        ("no highlight", |desk| desk.scene.clear_highlights()),
        ("ghost", |desk| desk.scene.set_ghost(1, true)),
        ("hidden", |desk| desk.scene.set_visible(1, false)),
        ("colour", |desk| {
            desk.scene.update(1, |item| item.color = [0.1; 3]);
        }),
        ("bolt", |desk| {
            desk.scene.update_part(5, |part| part.selected = true);
        }),
        ("aid", |desk| {
            let point = AidShape::Point(DVec3::ZERO);
            desk.scene.insert_aid(Aid::new(1, point));
        }),
        ("chosen aid", |desk| desk.scene.select_aids(&[1])),
        ("aid changed", |desk| {
            desk.scene.update_aid(1, |aid| aid.visible = false);
        }),
        ("aid gone", |desk| drop(desk.scene.remove_aid(1))),
        ("marker", |desk| {
            desk.scene.set_markers(vec![Marker {
                id: 1,
                at: DVec3::ZERO,
                text: "1".to_owned(),
                kind: Highlight::Finding,
            }]);
        }),
        ("dimension", |desk| {
            let dimension = Dimension::new(1, DVec3::ZERO, DVec3::X, Language::German);
            desk.scene.set_dimensions(vec![dimension]);
        }),
        ("camera", |desk| {
            // The view no longer follows the size of the window, which is changed next.
            let mut camera = desk.state.camera;
            camera.yaw += 0.1;
            desk.state.go(camera);
        }),
        ("size", |desk| desk.size.x += 100.0),
        ("pixels per point", |desk| {
            // As many pixels as before.
            desk.pixels_per_point *= 2.0;
            desk.size /= 2.0;
        }),
        ("theme", |desk| desk.theme = Theme::light()),
        ("work plane", |desk| {
            desk.state.input.plane = Some(WorkPlane {
                origin: DVec3::ZERO,
                x: DVec3::X,
                normal: DVec3::Z,
            });
        }),
        ("display", |desk| desk.state.display = DisplayMode::Paper),
        ("shading", |desk| desk.state.shading.hidden ^= true),
        ("grid", |desk| desk.state.show_grid ^= true),
    ];
    let mut desk = Desk::new();
    desk.frame(vec![]);
    for (name, change) in changes {
        assert!(!desk.frame(vec![]).is_new, "before {name}");
        change(&mut desk);
        let moved = desk.pointer.take().map(Event::PointerMoved);
        assert!(desk.frame(moved.into_iter().collect()).is_new, "{name}");
    }
}

/// From the front the length runs to the right, the height up, and the width away from the viewer.
#[test]
fn the_axes_of_the_part_give_way_to_the_pointer_and_stay_off_paper() {
    let mut desk = Desk::new();
    let start = desk.place(DVec3::new(0.0, 50.0, 100.0));
    let axes = PartAxes {
        item: 1,
        letters: ["L", "B", "H"],
    };
    let own = |frames: &Frames| {
        let mut own: Vec<(String, Pos2)> = frames.texts.clone();
        own.retain(|(text, _)| axes.letters.contains(&text.as_str()));
        own.dedup_by(|one, other| one.0 == other.0);
        own
    };
    let moved = |to: egui::Vec2| vec![Event::PointerMoved(start + to)];
    assert_eq!(own(&desk.frame(vec![])), []);
    desk.state.part_axes = Some(axes);
    let [(length, right), (height, above)] = &own(&desk.frame(moved(vec2(5.0, 5.0))))[..] else {
        panic!("two of the three are seen from the front");
    };
    assert_eq!((length.as_str(), height.as_str()), ("L", "H"));
    // 46 for the arrow and 9 to the letter, up to the shape of the letter itself.
    assert!(right.distance(start + vec2(55.0, 0.0)) < 4.0, "{right}");
    assert!(above.distance(start - vec2(0.0, 55.0)) < 4.0, "{above}");
    // Only a point that is asked for near them sends them away.
    desk.state.asks_point = true;
    assert_eq!(own(&desk.frame(moved(vec2(6.0, 5.0)))), []);
    assert_eq!(own(&desk.frame(moved(vec2(200.0, 5.0)))).len(), 2);
    desk.state.asks_point = false;
    desk.state.display = DisplayMode::Paper;
    assert_eq!(own(&desk.frame(vec![])), []);
    // Close to the eye none of them gets longer, and no letter lies on another one: 46 for the arrow, and 39 for a
    // letter that made way twice.
    desk.state.display = DisplayMode::default();
    for turn in 0..24 {
        desk.state.camera = Camera {
            target: DVec3::new(100.0, 0.0, 60.0),
            distance: 700.0,
            yaw: f64::from(turn) * 15.0_f64.to_radians(),
            ..Camera::default()
        };
        let start = desk.place(DVec3::new(0.0, 50.0, 100.0));
        let seen = own(&desk.frame(vec![]));
        assert!(seen.len() >= 2, "{turn}: {seen:?}");
        for (at, (text, place)) in seen.iter().enumerate() {
            let far = place.distance(start);
            assert!(far < 46.0 + 39.0 + 4.0, "{turn}: {text} is {far} away");
            for (other, beside) in &seen[..at] {
                assert!(place.distance(*beside) > 9.0, "{turn}: {text} on {other}");
            }
        }
    }
}

/// The origin is close to the upper edge, so the end of Z is outside.
#[test]
fn an_axis_that_leaves_the_picture_has_its_letter_at_the_edge() {
    let mut desk = Desk::new();
    desk.scene = Scene::new();
    desk.state.camera.distance = 1000.0;
    desk.state.camera.target = DVec3::new(0.0, 0.0, -330.0);
    let origin = desk.place(DVec3::ZERO);
    let frames = desk.frame(vec![]);
    let place = |letter: &str| {
        let mut texts = frames.texts.iter().filter(|(text, _)| text == letter);
        // The other one stands at the cross in the corner.
        texts.find(|(_, at)| at.x > 200.0).map(|(_, at)| *at)
    };
    let above = place("Z").expect("a letter");
    assert!(above.y > 0.0 && above.y < 40.0, "{above}");
    assert!((above.x - origin.x).abs() < 15.0, "{above} {origin}");
    assert!(place("X").is_some());
}

#[test]
fn a_point_that_is_held_to_an_axis_says_to_which() {
    let mut desk = Desk::new();
    desk.state.asks_point = true;
    desk.state.input.from = Some(DVec3::new(500.0, 0.0, 200.0));
    let at = desk.place(DVec3::new(500.0, 0.0, 330.0));
    let letters = |desk: &mut Desk| {
        // The second frame draws what the first one has found.
        desk.frame(vec![Event::PointerMoved(at)]);
        let mut texts = desk.frame(vec![]).texts;
        texts.retain(|(_, place)| place.distance(at) < 40.0);
        texts.dedup_by(|one, other| one.0 == other.0);
        texts.into_iter().map(|(text, _)| text).collect::<Vec<_>>()
    };
    desk.state.input.lock = Some(LockDirection::Z);
    assert_eq!(letters(&mut desk), ["Z"]);
    // Without the lock the pointer is caught by the parallel to the axis.
    desk.state.input.lock = None;
    assert_eq!(letters(&mut desk), ["Z"]);
    desk.state.input.from = None;
    assert!(letters(&mut desk).is_empty());
}

#[test]
fn a_click_on_a_bolt_is_about_the_bolt_unless_a_point_is_asked_for() {
    let mut desk = Desk::new();
    // The head of the bolt is at y = -40.
    let bolt = desk.place(DVec3::new(500.0, -40.0, 100.0));
    let timber = desk.place(DVec3::new(300.0, 0.0, 100.0));
    let done = desk.click(bolt);
    assert_eq!(done.clicked.map(|c| c.hit.target), Some(Target::Part(5)));
    assert!(done.events.is_empty(), "{:?}", done.events);
    assert_eq!(desk.state.hovered_target(), Some(Target::Part(5)));
    assert_eq!(desk.state.hovered(), None);
    let done = desk.click(timber);
    assert!(done.clicked.is_none());
    assert!(
        matches!(&done.events[..], [ViewportEvent::Clicked { report, .. }] if report.item == 1)
    );
    // Now the bolt is only something in front of the point.
    desk.state.asks_point = true;
    let done = desk.click(bolt);
    assert!(done.clicked.is_none());
    assert!(
        matches!(&done.events[..], [ViewportEvent::Clicked { report, .. }] if report.item == 1)
    );
}

/// The circle reaches 12 points around the pointer.
#[test]
fn a_click_beside_a_timber_takes_the_one_whose_point_is_caught() {
    let mut desk = Desk::new();
    // Its right end, seen from the front. Up there the nearest point is the upper corner.
    let end = desk.place(DVec3::new(1000.0, 0.0, 50.0));
    let corner = desk.place(DVec3::new(1000.0, 0.0, 200.0));
    for (at, caught) in [
        (end + vec2(5.0, 0.0), true),
        (corner + vec2(6.0, -6.0), true),
        (end + vec2(16.0, 0.0), false),
    ] {
        let done = desk.click(at);
        assert_eq!(desk.state.current_snap().is_some(), caught, "{at:?}");
        assert_eq!(desk.state.hovered(), caught.then_some(1), "{at:?}");
        match &done.events[..] {
            [ViewportEvent::Clicked { report, .. }] => {
                let point = desk.state.current_snap().unwrap().point;
                assert!(caught && report.item == 1, "{at:?}");
                assert_eq!(report.snap.unwrap().point, point);
                // A click like that is good for the view onto the face beside it, too.
                assert!(desk.state.view_face(&desk.scene, 1, report.face), "{at:?}");
                desk.state.set_view(StandardView::Front);
                desk.state.request_fit();
                desk.frame(vec![]);
            }
            [ViewportEvent::ClickedEmpty { .. }] => assert!(!caught, "{at:?}"),
            other => panic!("{at:?}: {other:?}"),
        }
    }
}

/// The timber is 1000 x 100 x 200 and seen from the front, so of two corners behind each other the one at y = 0
/// counts. The view is parallel to its front, so the nearer half says which corner it is.
#[test]
fn a_click_means_the_nearest_corner_and_a_double_click_the_place() {
    let mut desk = Desk::new();
    desk.state.input.snap_kinds = SnapKind::PRIORITY
        .iter()
        .fold(SnapKinds::ALL, |kinds, kind| kinds.without(*kind));
    let active = |desk: &Desk| desk.state.active_point().unwrap().round();
    for (x, z, corner) in [
        (300.0, 60.0, DVec3::ZERO),
        (300.0, 140.0, DVec3::new(0.0, 0.0, 200.0)),
        (700.0, 60.0, DVec3::new(1000.0, 0.0, 0.0)),
    ] {
        let at = desk.place(DVec3::new(x, 0.0, z));
        desk.click(at);
        assert_eq!(active(&desk), corner, "{x} {z}");
        desk.click(at);
        let place = active(&desk);
        assert!(place.distance(DVec3::new(x, 0.0, z)) < 3.0, "{place}");
        // So that the next click is not the third one.
        desk.time += 1.0;
    }
    // A command that asks for a point gets what is under the pointer.
    desk.state.asks_point = true;
    let done = desk.click(desk.place(DVec3::new(300.0, 0.0, 60.0)));
    let [ViewportEvent::Clicked { report, .. }] = &done.events[..] else {
        panic!("{:?}", done.events);
    };
    assert_eq!(report.corner, None);
    desk.state.asks_point = false;
    desk.time += 1.0;

    // What the timber itself hides is no answer, unless one sees through it. From the front and above
    // the lower corner at the back lies on the screen inside the upper face.
    desk.state.set_view(StandardView::Front);
    desk.state.camera.pitch = 0.5;
    let back = desk.place(DVec3::new(0.0, 100.0, 0.0));
    let inside = desk.place(DVec3::new(30.0, 100.0, 0.0));
    for (display, expected) in [
        (DisplayMode::Material, false),
        (DisplayMode::Wireframe, true),
    ] {
        desk.state.display = display;
        desk.click(inside);
        let is_back = active(&desk) == DVec3::new(0.0, 100.0, 0.0);
        assert_eq!(is_back, expected, "{display:?} {back:?}");
        desk.time += 1.0;
    }

    // A panel 30 thick, seen from its corner (1000, 0). The place lies left of the corner on the right and as high on the
    // screen as the one below it, which is a little nearer. The upper face was clicked, so its corner is meant.
    desk.state.display = DisplayMode::Material;
    desk.scene.remove(1);
    desk.scene.remove_part(5);
    let panel = Arc::new(box_mesh(DVec3::ZERO, DVec3::new(1000.0, 1000.0, 30.0)));
    desk.scene
        .insert(SceneItem::new(1, panel, Frame::WORLD, [0.7; 3]));
    desk.state.set_view(StandardView::Isometric);
    desk.state.request_fit();
    desk.frame(vec![]);
    desk.frame(vec![]);
    let corner = |z: f64| DVec3::new(1000.0, 1000.0, z);
    let place = desk.place(DVec3::new(990.0, 930.0, 30.0));
    let far = |z: f64| place.distance(desk.place(corner(z)));
    assert!(far(0.0) < far(30.0), "{} {}", far(0.0), far(30.0));
    desk.click(place);
    assert_eq!(active(&desk), corner(30.0));

    // Of round timber the middle of an end, or the place on its edge next to the pointer: radius 100, 45 degrees up.
    drop(desk);
    let mut desk = Desk::new();
    let around = |angle: f64| DVec3::new(0.0, 100.0 * angle.cos(), 100.0 * angle.sin());
    let ring = |x: f64| (0..=12).map(move |k| DVec3::X * x + around(f64::from(k) * PI / 6.0));
    let mut post = box_mesh(
        DVec3::new(0.0, -100.0, -100.0),
        DVec3::new(500.0, 100.0, 100.0),
    );
    post.edges = vec![ring(0.0).collect(), ring(500.0).collect()];
    desk.scene.remove(1);
    desk.scene.remove_part(5);
    desk.scene
        .insert(SceneItem::new(2, Arc::new(post), Frame::WORLD, [0.7; 3]));
    desk.state.set_view(StandardView::Right);
    desk.state.request_fit();
    desk.frame(vec![]);
    desk.frame(vec![]);
    let side = 100.0 * (PI / 4.0).sin();
    for (at, expected) in [
        ((20.0, 10.0), DVec3::new(500.0, 0.0, 0.0)),
        ((60.0, 60.0), DVec3::new(500.0, side, side)),
    ] {
        let at = desk.place(DVec3::new(500.0, at.0, at.1));
        desk.click(at);
        let point = desk.state.active_point().unwrap();
        assert!(point.distance(expected) < 1.0, "{point} for {expected}");
        desk.time += 1.0;
    }
}

/// The plane of the target lies 20 m behind the timber, as after a look past it.
#[test]
fn a_turn_beside_the_model_keeps_it_in_the_picture() {
    let mut desk = Desk::new();
    let size = DVec2::new(f64::from(SIZE.x), f64::from(SIZE.y));
    let mut start = desk.state.camera;
    start.target += start.forward() * 20_000.0;
    start.distance += 20_000.0;
    let middle = DVec3::new(500.0, 50.0, 100.0);
    for from in [(10.0, 10.0), (790.0, 10.0), (10.0, 590.0), (790.0, 590.0)] {
        let from = pos2(from.0, from.1);
        desk.state.camera = start;
        let before = desk.place(middle);
        desk.frame(vec![Event::PointerMoved(from)]);
        desk.frame(vec![Desk::press(from, PointerButton::Secondary, true)]);
        // 150 points towards the middle of the picture, 110 each way.
        let way = vec2(
            110.0_f32.copysign(400.0 - from.x),
            110.0_f32.copysign(300.0 - from.y),
        );
        for step in [0.3, 0.7, 1.0] {
            desk.frame(vec![Event::PointerMoved(from + way * step)]);
        }
        let to = from + way;
        desk.frame(vec![Desk::press(to, PointerButton::Secondary, false)]);
        assert_ne!(desk.state.camera.yaw, start.yaw, "{from:?}: it turns");
        // The pivot is on the front, 50 before the middle. The looks are 50 points apart, so the box
        // around them is off by half of that at most.
        let after = desk.place(middle);
        assert!((after - before).length() < 100.0, "{from:?}: {after:?}");
        let bounds = Aabb::around([DVec3::ZERO, DVec3::new(1000.0, 100.0, 200.0)]).unwrap();
        let seen = desk.state.camera.share_seen(&bounds, size);
        assert!(seen > 0.9, "{from:?}: {seen}");
    }
}

#[test]
fn the_marks_of_a_timber_go_with_it() {
    let mut desk = Desk::new();
    let at = desk.place(DVec3::new(980.0, 0.0, 190.0));
    desk.click(at);
    let state = &mut desk.state;
    assert!(state.active().is_some() && state.current_snap().is_some());
    assert_eq!(state.hovered(), Some(1));
    // A command took the point to a copy: there it stays without the original.
    let on_copy = DVec3::new(1000.0, 600.0, 200.0);
    let copy = box_mesh(DVec3::ZERO, DVec3::new(1000.0, 100.0, 200.0));
    let frame = Frame::new(DVec3::new(0.0, 600.0, 0.0), DVec3::X, DVec3::Z).unwrap();
    let copy = SceneItem::new(2, Arc::new(copy), frame, [0.7; 3]);
    desk.scene.insert(copy);
    state.place_active(2, on_copy);
    desk.scene.remove(1);
    desk.frame(vec![]);
    assert_eq!(desk.state.active_point(), Some(on_copy));
    desk.scene.remove(2);
    // The pointer has not moved.
    desk.frame(vec![]);
    let state = &desk.state;
    assert!(state.active().is_none() && state.active_point().is_none());
    assert!(state.current_snap().is_none() && state.hovered().is_none());
}

#[test]
fn a_zoom_box_is_drawn_once_and_can_be_called_off() {
    let mut desk = Desk::new();
    let lasso = |events: &[ViewportEvent]| {
        let is_lasso = |event: &ViewportEvent| matches!(event, ViewportEvent::Lasso { .. });
        events.iter().any(is_lasso)
    };
    let before = desk.state.camera;
    // The left end of the timber: 0..250 of the 1000 at its front.
    let (a, b) = (DVec3::new(0.0, 0.0, 200.0), DVec3::new(250.0, 0.0, 0.0));
    let (from, to) = (desk.place(a), desk.place(b));
    desk.state.start_zoom_box();
    let events = desk.drag(from, to);
    assert!(!lasso(&events) && !desk.state.asks_zoom_box());
    // 250 x 200 is less wide than the view with 4 x 3, so the height of the box fills it.
    let (top, bottom) = (desk.place(a), desk.place(b));
    assert!(
        top.y.abs() < 2.0 && (bottom.y - SIZE.y).abs() < 2.0,
        "{top:?} {bottom:?}"
    );
    let middle = top + (bottom - top) * 0.5;
    assert!((middle.x - SIZE.x / 2.0).abs() < 2.0, "{middle:?}");
    // The next drag is a lasso again.
    let zoomed = desk.state.camera;
    assert!(lasso(&desk.drag(pos2(100.0, 100.0), pos2(300.0, 300.0))));
    assert_eq!(desk.state.camera, zoomed);
    // A press without a drag calls it off and selects nothing.
    desk.state.camera = before;
    desk.state.start_zoom_box();
    let done = desk.click(pos2(300.0, 300.0));
    assert!(done.events.is_empty() && !desk.state.asks_zoom_box());
    assert_eq!(desk.state.camera, before);
}

#[test]
fn a_movement_ends_at_the_view_or_where_somebody_takes_over() {
    let mut desk = Desk::new();
    let front = desk.state.camera;
    // Without a transition the view is there in the next frame.
    desk.state.set_view(StandardView::Top);
    desk.frame(vec![]);
    let top = desk.state.camera;
    assert!((top.forward() + DVec3::Z).length() < 1e-9);
    desk.state.go(front);
    assert_eq!(desk.state.camera, front);

    // With 0.2 s it takes ten frames of 20 ms, and ends at the very same view.
    desk.state.transition = 0.2;
    desk.state.set_view(StandardView::Top);
    let way: Vec<Camera> = (0..12)
        .map(|_| {
            desk.frame(vec![]);
            desk.state.camera
        })
        .collect();
    assert!(way[4].pitch > 0.3 && way[4].pitch < 1.3, "{:?}", way[4]);
    assert_eq!(way[11], top);

    // A turn of the wheel in the middle of the way works at once on what is seen, and the rest of
    // the movement is dropped.
    desk.state.go(front);
    for _ in 0..5 {
        desk.frame(vec![Event::PointerMoved(pos2(400.0, 300.0))]);
    }
    let seen = desk.state.camera;
    assert!(seen != front && seen != top);
    desk.frame(vec![Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: vec2(0.0, 3.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    }]);
    let turned = desk.state.camera;
    assert!(turned.distance < seen.distance, "zoomed in");
    // The way is a quarter turn in ten frames, in its middle 1.5 times as fast: 0.236 a frame.
    assert!(
        (turned.pitch - seen.pitch).abs() < 0.24,
        "from where it was"
    );
    for _ in 0..20 {
        desk.frame(vec![]);
    }
    assert!((desk.state.camera.pitch - turned.pitch).abs() < 1e-12);
}

#[test]
fn steps_closer_go_to_the_choice_then_to_its_face_and_back() {
    let mut desk = Desk::new();
    let other = box_mesh(DVec3::ZERO, DVec3::splat(100.0));
    let far = Frame::new(DVec3::new(9000.0, 0.0, 0.0), DVec3::X, DVec3::Y).unwrap();
    let other = SceneItem::new(2, Arc::new(other), far, [0.7; 3]);
    desk.scene.insert(other);
    desk.state.transition = 0.0;
    desk.state.set_view(StandardView::Isometric);
    desk.state.request_fit();
    desk.frame(vec![]);
    let start = desk.state.camera;
    assert!(!desk.state.step_closer(&desk.scene), "nothing is chosen");

    // The right end, 100 wide and 200 high.
    desk.click(desk.place(DVec3::new(1000.0, 50.0, 100.0)));
    desk.scene.set_selected(1, true);
    // How much of the height or width of the view a box takes, whichever is more.
    let filled = |desk: &Desk, from: DVec3, to: DVec3| {
        let ends = frato_viewport::camera::corners(&Aabb { min: from, max: to });
        let places = ends.map(|end| desk.place(end));
        let all = egui::Rect::from_points(&places);
        assert!(egui::Rect::from_min_size(Pos2::ZERO, SIZE).contains_rect(all));
        (all.width() / SIZE.x).max(all.height() / SIZE.y)
    };
    let end = DVec3::new(1000.0, 100.0, 200.0);
    assert!(desk.state.step_closer(&desk.scene));
    assert!(filled(&desk, DVec3::ZERO, end) > 0.8);
    assert!(desk.state.step_closer(&desk.scene));
    assert!(filled(&desk, DVec3::new(1000.0, 0.0, 0.0), end) > 0.8);
    assert!(desk.state.camera.forward().distance(start.forward()) < 1e-9);
    assert!(desk.state.step_closer(&desk.scene));
    assert!(desk.state.camera.is_like(&start));

    // Moved by hand on the way: it begins anew, and leads back to there.
    assert!(desk.state.step_closer(&desk.scene));
    let mut moved = desk.state.camera;
    moved.distance *= 3.0;
    desk.state.go(moved);
    for _ in 0..3 {
        assert!(desk.state.step_closer(&desk.scene));
    }
    assert!(desk.state.camera.is_like(&moved));
}

#[test]
fn a_picked_face_is_seen_square_with_the_whole_element() {
    let mut desk = Desk::new();
    // Face 1 is the right end (+X), 100 wide and 200 high.
    assert!(desk.state.view_face(&desk.scene, 1, 1));
    desk.frame(vec![]);
    assert!((desk.state.camera.forward() + DVec3::X).length() < 1e-9);
    let (low, high) = (
        desk.place(DVec3::new(1000.0, 0.0, 0.0)),
        desk.place(DVec3::new(1000.0, 100.0, 200.0)),
    );
    // Seen from the right, Y runs to the right; the end fills the height but for the margin.
    assert!(low.x < high.x && low.y > high.y);
    assert!(high.y > 0.0 && low.y < SIZE.y && low.y - high.y > 0.8 * SIZE.y);
    assert!(!desk.state.view_face(&desk.scene, 1, 99));

    // Along its axes it is seen from the side one is on, and else from the front and from above.
    for (axis, forward) in [(0, -DVec3::X), (1, DVec3::Y), (2, -DVec3::Z), (1, DVec3::Y)] {
        assert!(desk.state.view_along(&desk.scene, 1, axis));
        desk.frame(vec![]);
        let camera = &desk.state.camera;
        assert!((camera.forward() - forward).length() < 1e-9, "{axis}");
        for end in [DVec3::ZERO, DVec3::new(1000.0, 100.0, 200.0)] {
            let place = desk.place(end);
            assert!(place.x > 0.0 && place.x < SIZE.x && place.y > 0.0 && place.y < SIZE.y);
        }
    }
    assert!(!desk.state.view_along(&desk.scene, 7, 0));
}

#[test]
fn the_view_grows_with_what_comes_in_until_somebody_moves_it() {
    let mut desk = Desk::new();
    let come = |desk: &mut Desk, id: u64, x: f64| {
        let timber = box_mesh(DVec3::ZERO, DVec3::new(1000.0, 100.0, 200.0));
        let frame = Frame::WORLD.moved(DVec3::X * x).unwrap();
        desk.scene
            .insert(SceneItem::new(id, Arc::new(timber), frame, [0.7; 3]));
        desk.state.refit();
        desk.frame(vec![]);
        // The far end of the new timber is in the picture.
        let end = desk.place(DVec3::new(x + 1000.0, 0.0, 0.0));
        (0.0..SIZE.x).contains(&end.x)
    };
    // A preview comes and goes with the pointer, so the point somebody aims at stays where it is.
    let aim = DVec3::new(500.0, 0.0, 100.0);
    let aimed = desk.place(aim);
    let timber = box_mesh(DVec3::ZERO, DVec3::new(9000.0, 100.0, 200.0));
    desk.scene.insert(SceneItem {
        ghost: true,
        ..SceneItem::new(9, Arc::new(timber), Frame::WORLD, [0.7; 3])
    });
    desk.state.follow(&desk.scene, &[]);
    desk.frame(vec![]);
    desk.state.refit();
    for _ in 0..3 {
        desk.frame(vec![]);
    }
    assert!(desk.place(aim).distance(aimed) < 0.5);
    desk.scene.remove(9);
    assert!(come(&mut desk, 2, 9000.0));
    desk.frame(vec![Event::PointerMoved(pos2(400.0, 300.0))]);
    desk.frame(vec![Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: vec2(0.0, 1.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    }]);
    // The wheel is smoothed over some frames.
    for _ in 0..20 {
        desk.frame(vec![]);
    }
    let mine = desk.state.camera;
    assert!(!come(&mut desk, 3, 90_000.0));
    assert_eq!(desk.state.camera, mine);
}

/// Seen from the front. The timbers are 1000 long and lie along X.
#[test]
fn a_view_goes_to_new_parts_only_if_they_cannot_be_seen() {
    let mut desk = Desk::new();
    let mut last = 1;
    // Whether the view moves when timbers come in at these places along X.
    let mut moves = |desk: &mut Desk, places: &[f64], length: f64| {
        let before = desk.state.camera;
        let mut new = Vec::new();
        for x in places {
            last += 1;
            let timber = box_mesh(DVec3::ZERO, DVec3::new(length, 100.0, 200.0));
            let frame = Frame::WORLD.moved(DVec3::X * *x).unwrap();
            let item = SceneItem::new(last, Arc::new(timber), frame, [0.7; 3]);
            desk.scene.insert(item);
            new.extend(desk.scene.entry(last).unwrap().world_bounds().copied());
        }
        desk.state.follow(&desk.scene, &new);
        desk.frame(vec![]);
        desk.state.camera != before
    };
    // While nobody has moved the view, it shows the whole model.
    assert!(!moves(&mut desk, &[200.0], 500.0), "within what is there");
    assert!(moves(&mut desk, &[9000.0], 1000.0), "longer than before");
    let end = desk.place(DVec3::new(10_000.0, 0.0, 0.0));
    assert!((0.0..SIZE.x).contains(&end.x));

    // Somebody chose this one. It shows X from about -400 to 10 400: 1.08 times the model.
    let chosen = |desk: &mut Desk| {
        let camera = Camera {
            target: DVec3::new(5000.0, 0.0, 100.0),
            ..desk.state.camera
        };
        desk.state.go(camera);
        desk.frame(vec![]);
    };
    chosen(&mut desk);
    assert!(!moves(&mut desk, &[9800.0], 1000.0), "600 of 1000 are seen");
    assert!(
        !moves(&mut desk, &[-50_000.0], 100_000.0),
        "it goes through the whole picture"
    );
    assert!(!moves(&mut desk, &[], 0.0), "nothing new");
    assert!(
        !moves(&mut desk, &[1000.0, 3000.0, 90_000.0], 1000.0),
        "two of three are seen"
    );
    assert!(
        moves(&mut desk, &[1000.0, 90_000.0, 95_000.0], 1000.0),
        "two of three are not"
    );
}

/// The can of foam in strange places. It is thrown away with the button held, and then everything is as before.
#[test]
fn a_can_of_foam_works_anywhere_and_leaves_nothing() {
    type Change = fn(&mut Desk);
    let places: [(&str, bool, Change); 6] = [
        ("on the timber", true, |_| {}),
        ("the eye is inside a part", true, |desk| {
            desk.state.camera.target = DVec3::new(500.0, 50.0, 100.0);
            desk.state.camera.distance = 1.0;
        }),
        ("no part at all, on the ground", true, |desk| {
            desk.scene = Scene::new();
            desk.state.set_view(StandardView::Isometric);
        }),
        ("300000 triangles in one place", true, |desk| {
            let bolt = Arc::new(cylinder_mesh(200.0, 300.0, 720));
            for id in 10..120 {
                let place = DVec3::new(500.0, id as f64 * 0.1, 100.0);
                let frame = Frame::new(place, DVec3::X, DVec3::Z).unwrap();
                desk.scene
                    .insert(SceneItem::new(id, Arc::clone(&bolt), frame, [0.5; 3]));
            }
        }),
        ("10 km away", true, |desk| {
            let far = DVec3::new(1e7, 1e7, 0.0);
            let timber = box_mesh(far, far + DVec3::new(1000.0, 100.0, 200.0));
            let timber = SceneItem::new(9, Arc::new(timber), Frame::WORLD, [0.7; 3]);
            desk.scene.insert(timber);
            desk.state.camera.target = far + DVec3::new(500.0, 50.0, 100.0);
        }),
        ("a view without sense", false, |desk| {
            desk.state.camera.distance = f64::NAN;
            desk.state.camera.yaw = f64::NAN;
        }),
    ];
    let middle = (SIZE / 2.0).to_pos2();
    let mut desk = Desk::new();
    let timber = desk.place(DVec3::new(300.0, 0.0, 100.0));
    let untouched = desk.click(timber).events;
    assert!(!untouched.iter().all(is_no_click));
    let camera = desk.state.camera;
    let scene = std::mem::take(&mut desk.scene);
    for (name, makes_sense, change) in places {
        // No double click with the one before.
        desk.time += 2.0;
        desk.scene = scene.clone();
        change(&mut desk);
        // A view that nobody has moved yet goes along with a model that grows.
        desk.frame(vec![]);
        let looks = desk.state.camera;
        desk.state.take_can();
        desk.frame(vec![Event::PointerMoved(middle)]);
        let mut done = desk.frame(vec![Desk::button(middle, true)]).events;
        for step in 0..30 {
            let at = middle + vec2(step as f32, 0.0);
            done.extend(desk.frame(vec![Event::PointerMoved(at)]).events);
        }
        assert!(done.is_empty(), "{name}: {done:?}");
        let can = desk.state.can().unwrap();
        assert!(can.sprays && can.tip.is_some(), "{name}");
        // Foam that grows is drawn again and again. It comes from a thread of its own.
        let grows = (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(5));
            desk.frame(vec![]).is_new
        });
        assert!(grows, "{name}");
        desk.state.put_can_away();
        assert!(desk.state.can().is_none(), "{name}");
        done.extend(desk.frame(vec![]).events);
        done.extend(desk.frame(vec![Desk::button(middle, false)]).events);
        assert!(done.iter().all(is_no_click), "{name}: {done:?}");
        // What is not a number is never the same as before, so such a view is drawn again each time.
        if makes_sense {
            desk.frame(vec![]);
            assert!(!desk.frame(vec![]).is_new, "{name}");
            assert_eq!(desk.state.camera, looks, "{name}");
        }
        desk.state.camera = camera;
    }
    desk.time += 2.0;
    desk.scene = scene;
    assert_eq!(desk.click(timber).events, untouched);
}
