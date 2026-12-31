//! The egui widget. It reports what the user does as [`ViewportEvent`]s and never changes the
//! model: selection, hover highlights from the model and everything else stay with the caller.
//!
//! Mouse: given by the [`MouseScheme`] in [`ViewportState::mouse_scheme`] (default: the carpenter
//! scheme). A short press reports a click with its [`SelectMode`]; a held button drags the view.
//! The wheel always zooms to the cursor. After [`ViewportState::start_zoom_box`] the next drag with
//! the left button draws a box that then fills the view.
//! Keys (while the pointer is over the viewport and [`ViewportState::keys`] is set): `F` fit all, `E` fit selection, `1`..`6` top,
//! front, right, back, left, bottom, `0` isometric, `P` perspective or parallel, `M` display mode.

use std::time::Duration;

use egui_wgpu::RenderState;
use frato_geom::{Aabb, DVec2, DVec3};

use crate::aids::AidId;
use crate::axes::{self, PartAxes};
use crate::camera::{Camera, Projection, StandardView};
use crate::can::{Can, Hold};
use crate::corner::nearest_corner;
use crate::flight::Flight;
use crate::input::{Button, DragAction, MouseScheme, SelectMode};
use crate::lasso::{
    LassoDraw, LassoKind, LassoMode, LassoShape, crossing, lasso_select, mode_for_drag,
};
use crate::measure::face_points;
use crate::overlay::{self, OverlayInput, Shape};
use crate::picking::{Target, TargetHit, TargetQuery};
use crate::point_input::{LockDirection, PointInput, ResolvedPoint, resolve_point};
use crate::render::{DisplayMode, RenderView, Renderer, Shading, axis_length};
use crate::report::{PickReport, caught_report, pick_report};
use crate::scene::{ItemId, Scene, world_corners};
use crate::section::NO_FACE;
use crate::snapping::{Snap, SnapQuery, snap};
use crate::theme::{Rgb, Theme};
use crate::workplane::WorkPlane;

/// What happened in the viewport during one frame.
#[derive(Debug, Clone, PartialEq)]
pub enum ViewportEvent {
    /// A short press on an item; `mode` comes from the mouse scheme.
    Clicked {
        /// Element, face, nearest edge and nearest snap point of the click. For `Replace` and
        /// `Add` it is also the viewport's active point.
        report: PickReport,
        mode: SelectMode,
        modifiers: egui::Modifiers,
    },
    /// A short press on empty space.
    ClickedEmpty {
        mode: SelectMode,
        modifiers: egui::Modifiers,
    },
    /// A lasso was released: the elements it takes (for a crossing line, in the order of
    /// crossing). `mode` comes from the mouse scheme; Shift makes it `Add`.
    Lasso {
        items: Vec<ItemId>,
        /// The aids a rectangle or polygon takes. Locked ones are left out.
        aids: Vec<AidId>,
        kind: LassoKind,
        touched: bool,
        mode: SelectMode,
    },
    /// The item under the cursor changed.
    Hovered(Option<ItemId>),
    /// The snap point near the cursor changed.
    Snap(Option<Snap>),
    /// The point the cursor means changed (snap, lock and typed distance applied).
    Point(Option<ResolvedPoint>),
}

/// A short press on something that is no element: a small part, an aid, a marker or a dimension.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TargetClick {
    pub hit: TargetHit,
    pub mode: SelectMode,
    pub modifiers: egui::Modifiers,
}

pub struct ViewportOutput {
    pub response: egui::Response,
    pub events: Vec<ViewportEvent>,
    /// Such a press gives no [`ViewportEvent`]. While a point is asked for
    /// ([`ViewportState::asks_point`]) every press is about the point, so there is none.
    pub clicked: Option<TargetClick>,
    /// The arm of the axis cross that the press is on, while a point is asked for. The press gives its
    /// [`ViewportEvent`] as well.
    pub axis: Option<LockDirection>,
    /// How long the model took to draw, if [`ViewportState::timing`] asked for it.
    pub took: Option<Duration>,
    /// Whether the model was drawn; otherwise the last picture still holds.
    pub is_new: bool,
}

/// Everything that decides the picture of the model. What is not in here must not be used to draw it.
#[derive(Debug, Clone, PartialEq)]
struct Drawn {
    looks: u64,
    camera: Camera,
    size: [u32; 2],
    display: DisplayMode,
    shading: Shading,
    theme: Theme,
    hovered: (Option<ItemId>, Option<Target>),
    grid: bool,
    plane: Option<WorkPlane>,
    pixels_per_point: f32,
    foam: u64,
}

impl Drawn {
    /// The picture is drawn from this, so that nothing can be in it that is missing here.
    fn view(&self) -> RenderView<'_> {
        RenderView {
            camera: &self.camera,
            size: self.size,
            display: self.display,
            theme: &self.theme,
            hovered: self.hovered.0,
            grid: self.grid,
            work_plane: self.plane.as_ref(),
            pixels_per_point: self.pixels_per_point,
        }
    }
}

/// Camera and display settings owned by the viewport, plus its GPU resources.
pub struct ViewportState {
    pub camera: Camera,
    pub display: DisplayMode,
    pub show_grid: bool,
    /// The part whose axes are drawn, see [`crate::part_with_axes`]. Paper shows none.
    pub part_axes: Option<PartAxes>,
    pub shading: Shading,
    /// Whether the shader for the patterns of the materials is made at all. Counts before the first picture.
    pub patterns: bool,
    /// Takes the time of the next picture, see [`Renderer::time`]. Not for lines alone, which have no
    /// [`Shading`].
    pub timing: bool,
    pub mouse_scheme: MouseScheme,
    /// Whether the viewport has keys of its own. Off where a command line takes what is typed.
    pub keys: bool,
    /// Whether a point is asked for. Otherwise only snap points are marked under the pointer.
    pub asks_point: bool,
    /// The next click means something else than the point under the cursor, such as an edge: that point is not marked.
    pub hides_mark: bool,
    /// Locks and typed distance for point input; the window sets them while a command runs.
    pub input: PointInput,
    /// Snap search radius in points.
    pub snap_radius: f32,
    /// How long the view takes from one position to the next, in seconds. At 0, as it is at first,
    /// it jumps. Input never waits: it works with what is seen and ends the movement.
    pub transition: f32,
    /// Views from one side are parallel, as on a drawing: what lies behind something does not peep out.
    pub sides_parallel: bool,
    /// So much of the left side lies under something, in points. What the view is moved to keeps clear of it.
    pub covered: f64,
    /// The projection before the first view from a side, for the corner view.
    before_side: Option<Projection>,
    /// Where one looked from before the first step closer, and where the last step went.
    closer: Option<[Camera; 2]>,
    flight: Option<Flight>,
    before_paper: DisplayMode,
    zoom_box: bool,
    /// Whether the last short press went to the axis cross.
    on_cross: bool,
    hovered: Option<ItemId>,
    target: Option<Target>,
    snap: Option<Snap>,
    resolved: Option<ResolvedPoint>,
    active: Option<PickReport>,
    /// The element that the active point was taken to, and where.
    carrier: Option<(ItemId, DVec3)>,
    renderer: Option<Renderer>,
    texture: Option<(egui::TextureId, u64)>,
    /// What the picture in `texture` shows.
    drawn: Option<Drawn>,
    drag: Option<DragAction>,
    lasso: Option<LassoDraw>,
    lasso_start: DVec2,
    lasso_select: SelectMode,
    /// W pressed during this lasso, and W with Ctrl kept for the next ones.
    lasso_flip: bool,
    lasso_sticky_flip: bool,
    pivot: DVec3,
    pivot_depth: f64,
    needs_fit: bool,
    /// While true the view is re-framed when the viewport is resized (until the user moves it).
    follow_resize: bool,
    fitted_for: DVec2,
    /// What [`Self::covered`] was then.
    fitted_beside: f64,
    /// The box around everything when [`ViewportState::follow`] looked last.
    extent: Option<Aabb>,
    /// Size of the viewport in points, as last seen.
    size: DVec2,
    pub(crate) can: Option<Box<Can>>,
    /// The can has just gone, and what is still pressed belonged to it.
    pub(crate) is_spent: bool,
}

impl Default for ViewportState {
    fn default() -> Self {
        Self {
            camera: Camera::default(),
            display: DisplayMode::default(),
            show_grid: true,
            part_axes: None,
            shading: Shading::default(),
            patterns: true,
            timing: false,
            mouse_scheme: MouseScheme::carpenter(),
            keys: true,
            asks_point: true,
            hides_mark: false,
            input: PointInput::default(),
            snap_radius: 12.0,
            transition: 0.0,
            sides_parallel: true,
            covered: 0.0,
            before_side: None,
            closer: None,
            flight: None,
            before_paper: DisplayMode::default(),
            zoom_box: false,
            on_cross: false,
            hovered: None,
            target: None,
            snap: None,
            resolved: None,
            active: None,
            carrier: None,
            renderer: None,
            texture: None,
            drawn: None,
            drag: None,
            lasso: None,
            lasso_start: DVec2::ZERO,
            lasso_select: SelectMode::Replace,
            lasso_flip: false,
            lasso_sticky_flip: false,
            pivot: DVec3::ZERO,
            pivot_depth: 1.0,
            needs_fit: true,
            follow_resize: true,
            fitted_for: DVec2::ZERO,
            fitted_beside: 0.0,
            extent: None,
            size: DVec2::new(800.0, 600.0),
            can: None,
            is_spent: false,
        }
    }
}

/// So far from its middle no arm of the axis cross is meant, in points.
const CROSS_MIDDLE: f32 = 8.0;

/// The axis cross in the lower left corner: its middle and where the arms end, as the camera sees them.
fn axis_cross(camera: &Camera, rect: egui::Rect) -> (egui::Pos2, [(LockDirection, egui::Vec2); 3]) {
    let centre = egui::pos2(rect.min.x + 56.0, rect.max.y - 56.0);
    let arms = [LockDirection::X, LockDirection::Y, LockDirection::Z].map(|lock| {
        let axis = lock.direction().unwrap_or(DVec3::Z);
        let (right, up) = (axis.dot(camera.right()), axis.dot(camera.up()));
        (lock, egui::vec2(right as f32, -up as f32) * 32.0)
    });
    (centre, arms)
}

impl ViewportState {
    /// The arm of the axis cross at this place of the view that fills `rect`, its letter included. None in the
    /// middle, where all of them begin, and for one that points at the viewer.
    pub fn axis_at(&self, rect: egui::Rect, at: egui::Pos2) -> Option<LockDirection> {
        let (centre, arms) = axis_cross(&self.camera, rect);
        let from = at - centre;
        let near = arms.into_iter().filter_map(|(lock, arm)| {
            let length = arm.length();
            let along = from.dot(arm.normalized());
            let across = (from - arm.normalized() * along).length();
            let is_on = length > CROSS_MIDDLE
                && (CROSS_MIDDLE..=length + 16.0).contains(&along)
                && across < 9.0;
            is_on.then_some((across, lock))
        });
        near.min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, lock)| lock)
    }

    /// The view that a click at this place of the axis cross goes to: from the side an arm points to, or from the
    /// corner in the middle. None while a point is asked for, since the arms answer that, or a box to zoom to.
    fn view_at(&self, rect: egui::Rect, at: egui::Pos2) -> Option<StandardView> {
        if self.asks_point || self.zoom_box {
            return None;
        }
        let (centre, _) = axis_cross(&self.camera, rect);
        if centre.distance(at) < CROSS_MIDDLE {
            return Some(StandardView::Isometric);
        }
        match self.axis_at(rect, at)? {
            LockDirection::X => Some(StandardView::Right),
            LockDirection::Y => Some(StandardView::Back),
            LockDirection::Z => Some(StandardView::Top),
            LockDirection::Edge { .. } => None,
        }
    }

    pub fn hovered(&self) -> Option<ItemId> {
        self.hovered
    }

    /// What is under the cursor if it is no element: a small part, an aid, a marker or a dimension.
    /// Always `None` while a point is asked for.
    pub fn hovered_target(&self) -> Option<Target> {
        self.target
    }

    /// The report of the last click that made an element active.
    pub fn active(&self) -> Option<&PickReport> {
        self.active.as_ref()
    }

    /// The reference point for move, copy and cut: the active snap point.
    pub fn active_point(&self) -> Option<DVec3> {
        self.active.as_ref().map(PickReport::active_point)
    }

    /// Puts the active point where a command took it, on this element. What was clicked stays known otherwise, the
    /// element and its face, as long as that is there.
    pub fn place_active(&mut self, carrier: ItemId, point: DVec3) {
        let clicked = self.active.take().map(|own| (own.item, own.face));
        let (item, face) = clicked.unwrap_or((carrier, NO_FACE));
        self.active = Some(PickReport {
            item,
            face,
            point,
            edge: None,
            snap: None,
            corner: None,
            unfinished: false,
        });
        self.carrier = Some((carrier, point));
    }

    /// The mark of the last click goes with its element, unless a command took it to another one.
    fn keep_active(&mut self, scene: &Scene) {
        let is_there = |item: ItemId| scene.entry(item).is_some();
        let Some(active) = self.active.as_mut().filter(|own| !is_there(own.item)) else {
            return;
        };
        match self.carrier {
            Some((item, point)) if point == active.point && is_there(item) => {
                active.item = item;
                active.face = NO_FACE;
            }
            _ => self.active = None,
        }
    }

    /// Forgets the active point, for example when the window clears the selection.
    pub fn clear_active(&mut self) {
        self.active = None;
    }

    /// The point under the cursor with locks applied, for the `to` of a command.
    pub fn resolved_point(&self) -> Option<&ResolvedPoint> {
        self.resolved.as_ref()
    }

    /// The colour for a line between these points, if it runs along the axis that the point under the pointer is
    /// held to.
    pub fn held_colour(&self, (from, to): (DVec3, DVec3), theme: &Theme) -> Option<Rgb> {
        let (snap, start) = (self.snap.as_ref(), self.input.from);
        let (axis, _) = overlay::held_axis(self.resolved.as_ref(), snap, start)?;
        if axes::axis_through(to, [from]) != Some(axis) {
            return None;
        }
        let on_paper = (self.display == DisplayMode::Paper).then(|| theme.on_paper());
        let theme = on_paper.as_ref().unwrap_or(theme);
        theme.axes().get(axis).copied()
    }

    /// Whether a held button is turning, moving or drawing something in the view.
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Sets the work plane that point input is projected onto (`None` for free input).
    pub fn set_work_plane(&mut self, plane: Option<WorkPlane>) {
        self.input.plane = plane;
    }

    pub fn current_snap(&self) -> Option<Snap> {
        self.snap
    }

    /// Frames the whole scene at the next frame (also when the viewport size is not yet known).
    pub fn request_fit(&mut self) {
        self.needs_fit = true;
        self.follow_resize = true;
    }

    /// Frames the scene again, unless somebody has moved the view since it was framed.
    pub fn refit(&mut self) {
        self.needs_fit |= self.follow_resize;
    }

    /// Keeps up with a model that grows, without jumping about. As long as nobody has moved the view
    /// since it was framed, it shows the whole model, so it is framed again as soon as something
    /// sticks out. A view that somebody has chosen stays, unless less than half of the `new` boxes can
    /// be seen in it.
    pub fn follow(&mut self, scene: &Scene, new: &[Aabb]) {
        let before = std::mem::replace(&mut self.extent, scene.solid_extent());
        if self.drag.is_some() {
            return;
        }
        let (camera, size) = (self.destination(), self.size);
        let least = DVec2::new(self.covered, 0.0);
        let is_lost = if self.follow_resize {
            let projector = camera.projector(size);
            let is_inside = |corner: &DVec3| {
                let place = projector.project(*corner);
                place.is_some_and(|(at, _)| at.cmpge(least).all() && at.cmple(size).all())
            };
            before != self.extent && !scene.all_corners().iter().all(is_inside)
        } else {
            let shares = new.iter().map(|bounds| camera.share_seen(bounds, size));
            let (seen, all) =
                shares.fold((0.0, 0.0), |(seen, all), share| (seen + share, all + 1.0));
            seen < all * 0.5
        };
        if is_lost {
            self.request_fit();
        }
    }

    /// Goes to a view from one side or from the corner. One that looks along an axis is parallel, unless
    /// [`ViewportState::sides_parallel`] is off, and the corner view then has the projection from before.
    pub fn set_view(&mut self, view: StandardView) {
        let mut camera = self.destination();
        camera.set_view(view);
        if view == StandardView::Isometric {
            if let Some(before) = self.before_side.take() {
                camera.projection = before;
            }
        } else if self.sides_parallel {
            self.before_side.get_or_insert(camera.projection);
            camera.projection = Projection::Parallel;
        }
        // Between two projections there is no way that could be shown.
        self.camera.projection = camera.projection;
        self.move_to(camera);
        self.needs_fit = true;
        self.follow_resize = true;
    }

    /// Lines on white paper, or back to what was shown before.
    pub fn toggle_paper(&mut self) {
        self.display = if self.display.on_paper() {
            self.before_paper
        } else {
            self.before_paper = self.display;
            DisplayMode::Paper
        };
    }

    pub fn toggle_projection(&mut self) {
        // A movement would go on with the old projection.
        self.camera = self.destination();
        self.flight = None;
        // Somebody has chosen, and no view changes it back.
        self.before_side = None;
        self.camera.projection = match self.camera.projection {
            Projection::Perspective => Projection::Parallel,
            Projection::Parallel => Projection::Perspective,
        };
    }

    /// Looks square onto a face of an element and frames the element. False if the face is not flat.
    pub fn view_face(&mut self, scene: &Scene, item: ItemId, face: u32) -> bool {
        let Some(plane) = WorkPlane::from_face(scene, item, face) else {
            return false;
        };
        self.view_square(scene, item, &plane);
        true
    }

    /// Looks along an axis of an element, 0 to 2 of its frame, from the side one is on now, and shows
    /// all of it. Returns false if there is no such element.
    pub fn view_along(&mut self, scene: &Scene, item: ItemId, axis: usize) -> bool {
        let axes = |frame: &frato_geom::Frame| [frame.x(), frame.y(), frame.z()];
        let axes = scene.entry(item).map(|entry| axes(&entry.item.frame));
        let axis = axes.and_then(|axes| axes.get(axis).copied());
        let camera = self.destination();
        let normal = axis.map(|axis| {
            let side = -axis.dot(camera.forward());
            // Whoever looks past the element sees it from the front, the right or above.
            let usual = axis.dot(DVec3::new(1.0, -2.0, 4.0));
            let side = if side.abs() > 1e-6 { side } else { usual };
            if side < 0.0 { -axis } else { axis }
        });
        let plane = normal.and_then(|normal| {
            let aside = if normal.z.abs() < 0.9 {
                DVec3::Z
            } else {
                camera.right()
            };
            WorkPlane::new(camera.target, aside.cross(normal), normal)
        });
        if let Some(plane) = &plane {
            self.view_square(scene, item, plane);
        }
        plane.is_some()
    }

    fn view_square(&mut self, scene: &Scene, item: ItemId, plane: &WorkPlane) {
        let mut camera = self.destination();
        camera.face(plane);
        if let Some(entry) = scene.entry(item)
            && let Some(bounds) = entry.local_bounds()
        {
            let corners = world_corners(bounds, &entry.item.frame);
            camera.fit(&corners, self.size);
        }
        self.go(camera);
    }

    /// The first step fills the view with what is chosen, the next one with the face that was clicked,
    /// the last one goes back. The direction stays. Returns false if nothing is chosen.
    pub fn step_closer(&mut self, scene: &Scene) -> bool {
        let now = self.destination();
        let begun = self.closer.take().filter(|[_, last]| last.is_like(&now));
        let filled = |points: &[DVec3]| {
            let mut camera = now;
            camera.fit(points, self.size);
            (!points.is_empty()).then_some(camera)
        };
        let whole = filled(&scene.selection_corners());
        let face = self.active.as_ref();
        let face = face.and_then(|own| filled(&face_points(scene, own.item, own.face)));
        let is_here = |place: Option<Camera>| place.is_some_and(|place| place.is_like(&now));
        let next = if begun.is_some() && is_here(face) {
            None
        } else if is_here(whole) {
            face
        } else {
            whole
        };
        match (next, begun) {
            (Some(next), _) => {
                self.closer = Some([begun.map_or(now, |[from, _]| from), next]);
                self.go(next);
            }
            (None, Some([from, _])) => self.go(from),
            (None, None) if whole.is_some() => self.request_fit(),
            (None, None) => return false,
        }
        true
    }

    /// Goes to a stored view with its own projection.
    pub fn restore(&mut self, camera: Camera) {
        self.before_side = None;
        self.camera.projection = camera.projection;
        self.go(camera);
    }

    /// Turns the view to an angle about the vertical and one above the horizon, in radians, and scales it by
    /// `zoom`, where 2 shows everything twice as large, about the middle of the view or `at`. What is not
    /// said stays. The angle about the vertical counts from the front to the right.
    pub fn look_from(
        &mut self,
        from: Option<f64>,
        up: Option<f64>,
        zoom: Option<f64>,
        at: Option<DVec3>,
    ) {
        use std::f64::consts::{FRAC_PI_2, TAU};
        let mut camera = self.destination();
        if from.or(up).is_some()
            && let Some(before) = self.before_side.take()
        {
            // No longer from a side.
            camera.projection = before;
            self.camera.projection = before;
        }
        if let Some(from) = from.filter(|from| from.is_finite()) {
            camera.yaw = (from % TAU) - FRAC_PI_2;
        }
        if let Some(up) = up.filter(|up| up.is_finite()) {
            camera.pitch = up.clamp(-FRAC_PI_2, FRAC_PI_2);
        }
        if let Some(at) = at.filter(|at| at.is_finite()) {
            camera.target = at;
        }
        if let Some(zoom) = zoom.filter(|zoom| zoom.is_finite() && *zoom > 0.0) {
            camera.zoom_about(camera.target, 1.0 / zoom);
        }
        self.go(camera);
    }

    /// Goes to a view with its projection, which stays also after a view from a side.
    pub fn take(&mut self, camera: Camera) {
        self.before_side = None;
        self.camera.projection = camera.projection;
        self.go(camera);
    }

    /// Goes to another view, for example that of a part, in the time of [`ViewportState::transition`].
    pub fn go(&mut self, camera: Camera) {
        self.needs_fit = false;
        self.follow_resize = false;
        self.move_to(camera);
    }

    /// The next drag with the left button draws a box that then fills the view. A press without a
    /// drag or the Escape key calls it off.
    pub fn start_zoom_box(&mut self) {
        self.zoom_box = true;
    }

    /// Nobody wants to draw the box any more.
    pub fn stop_zoom_box(&mut self) {
        self.zoom_box = false;
    }

    /// Whether the view waits for such a box.
    pub fn asks_zoom_box(&self) -> bool {
        self.zoom_box
    }

    /// Where the view will be when a movement has ended.
    pub fn destination(&self) -> Camera {
        self.flight.map_or(self.camera, |flight| flight.to)
    }

    /// Whether the view is on its way from one place to another.
    pub fn is_flying(&self) -> bool {
        self.flight.is_some()
    }

    fn move_to(&mut self, mut camera: Camera) {
        // It may come from a view of another shape.
        camera.shape_to(self.size);
        // Before the first picture there is nowhere to come from.
        if self.transition > 0.0 && self.fitted_for != DVec2::ZERO {
            self.flight = Some(Flight::new(self.camera, camera));
        } else {
            self.flight = None;
            self.camera = camera;
        }
    }

    /// Follows a movement. True while it goes on.
    fn fly(&mut self, now: f64) -> bool {
        let Some(flight) = &mut self.flight else {
            return false;
        };
        let place = flight.at(&self.camera, now, f64::from(self.transition));
        let goes_on = place.is_some_and(|(_, goes_on)| goes_on);
        if let Some((camera, _)) = place {
            self.camera = camera;
        }
        if !goes_on {
            self.flight = None;
        }
        goes_on
    }
}

fn to_vec(p: egui::Pos2, origin: egui::Pos2) -> DVec2 {
    DVec2::new(f64::from(p.x - origin.x), f64::from(p.y - origin.y))
}

fn to_pos(v: DVec2, origin: egui::Pos2) -> egui::Pos2 {
    egui::pos2(origin.x + v.x as f32, origin.y + v.y as f32)
}

fn color(rgb: [u8; 3]) -> egui::Color32 {
    egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

/// Shows the viewport filling the available space.
pub fn show(
    ui: &mut egui::Ui,
    state: &mut ViewportState,
    scene: &Scene,
    theme: &Theme,
    gpu: &RenderState,
) -> ViewportOutput {
    let size = ui.available_size().max(egui::vec2(16.0, 16.0));
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let size_pt = DVec2::new(f64::from(rect.width()), f64::from(rect.height()));
    let mut events = Vec::new();
    let hover_pos = response.hover_pos().map(|p| to_vec(p, rect.min));

    state.keep_active(scene);
    state.size = size_pt;
    state.camera.shape_to(size_pt);
    if let Some(flight) = &mut state.flight {
        flight.shape_to(size_pt);
    }
    // What lies over the view can also come after the model.
    let is_free = state.covered <= state.fitted_beside;
    let resized = state.follow_resize && (state.fitted_for != size_pt || !is_free);
    if state.needs_fit || resized {
        let corners = scene.all_corners();
        if !corners.is_empty() {
            let mut camera = state.destination();
            camera.fit_beside(&corners, size_pt, state.covered);
            if state.needs_fit {
                state.move_to(camera);
            } else {
                state.flight = None;
                state.camera = camera;
            }
            state.fitted_for = size_pt;
            state.fitted_beside = state.covered;
            state.needs_fit = false;
        }
    }
    if state.fly(ui.input(|i| i.time)) {
        ui.ctx().request_repaint();
    }

    let place = Placement {
        size: size_pt,
        origin: rect.min,
        hover: hover_pos,
    };
    let clicked = if let Some(mut can) = state.can.take() {
        match can.hold(ui, &response, &state.mouse_scheme) {
            Hold::Take(action) => {
                take_hold(state, scene, action, hover_pos.unwrap_or(size_pt * 0.5))
            }
            Hold::Go => {}
            Hold::None => state.drag = None,
        }
        let by = ui.input(|input| input.pointer.delta());
        move_view(state, by, size_pt);
        zoom(ui, &response, state, scene, &place);
        let now = ui.input(|input| input.time);
        if can.go_on(scene, &state.camera, rect, now) {
            ui.ctx().request_repaint();
        }
        if response.contains_pointer() {
            ui.set_cursor_icon(egui::CursorIcon::None);
        }
        state.lasso = None;
        state.can = Some(can);
        None
    } else if state.is_spent {
        state.is_spent = ui.input(|input| input.pointer.any_down());
        state.drag = None;
        None
    } else {
        handle_input(ui, &response, state, scene, &place, &mut events)
    };

    // Hover, snap and the point the cursor means.
    let dragging = state.drag.is_some();
    // What lies behind the cross is not what a click there would take.
    let on_cross = response.hover_pos();
    let on_cross = on_cross.is_some_and(|at| state.view_at(rect, at).is_some());
    let (hovered, target, resolved) = match hover_pos {
        Some(cursor) if !dragging && !on_cross && state.can.is_none() => {
            let input = PointInput {
                snap_radius: f64::from(state.snap_radius),
                respect_occlusion: !state.display.see_through(state.shading),
                ..state.input
            };
            let resolved = resolve_point(scene, &state.camera, size_pt, cursor, &input);
            let (hovered, target) = match state.meant(scene, cursor).map(|hit| hit.target) {
                Some(Target::Item(id)) => (Some(id), None),
                other => (None, other),
            };
            (hovered, target, Some(resolved))
        }
        _ => (None, None, None),
    };
    state.target = target;
    let found = resolved.and_then(|r| r.snap);
    if hovered != state.hovered {
        state.hovered = hovered;
        events.push(ViewportEvent::Hovered(hovered));
    }
    if found != state.snap {
        state.snap = found;
        events.push(ViewportEvent::Snap(found));
    }
    if resolved != state.resolved {
        state.resolved = resolved;
        events.push(ViewportEvent::Point(resolved));
    }

    // Draw.
    let ppp = ui.ctx().pixels_per_point();
    let px = [
        (rect.width() * ppp).round().max(1.0) as u32,
        (rect.height() * ppp).round().max(1.0) as u32,
    ];
    let renderer = state.renderer.get_or_insert_with(|| {
        let mut renderer = Renderer::with_patterns(&gpu.device, &gpu.queue, state.patterns);
        // The lettering in the picture looks like that of the window.
        renderer.set_fonts(ui.ctx().fonts(|fonts| fonts.definitions().clone()));
        renderer
    });
    // The window is drawn anew for every move of the mouse and every blink of the command line. The picture of the
    // model stays until something in it is another.
    let now = Drawn {
        looks: scene.looks(),
        camera: state.camera,
        size: px,
        display: state.display,
        shading: state.shading,
        theme: theme.clone(),
        hovered: (state.hovered, state.target),
        grid: state.show_grid,
        plane: state.input.plane,
        pixels_per_point: ppp,
        foam: state.can.as_ref().map_or(0, |can| can.foam.revision()),
    };
    renderer.set_hovered(now.hovered.1);
    renderer.set_shading(now.shading);
    let view = now.view();
    let mut took = None;
    let is_new = state.drawn.as_ref() != Some(&now);
    if state.drawn.as_ref().map(|drawn| drawn.foam) != Some(now.foam) {
        renderer.set_foam(state.can.as_mut().map(|can| &mut can.foam));
    }
    if is_new && state.timing && state.display.is_shaded() {
        took = Some(renderer.time(scene, &view));
    } else if is_new {
        renderer.render(scene, &view);
    }
    state.drawn = Some(now);
    if let Some(view) = renderer.view() {
        let generation = renderer.generation();
        let mut egui_renderer = gpu.renderer.write();
        let id = match state.texture {
            Some((id, g)) if g == generation => id,
            Some((id, _)) => {
                egui_renderer.update_egui_texture_from_wgpu_texture(
                    &gpu.device,
                    view,
                    wgpu::FilterMode::Linear,
                    id,
                );
                state.texture = Some((id, generation));
                id
            }
            None => {
                let id = egui_renderer.register_native_texture(
                    &gpu.device,
                    view,
                    wgpu::FilterMode::Linear,
                );
                state.texture = Some((id, generation));
                id
            }
        };
        drop(egui_renderer);
        let painter = ui.painter_at(rect);
        painter.image(
            id,
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        draw_overlay(&painter, state, scene, theme, rect, size_pt);
    }
    let pressed = response.interact_pointer_pos().filter(|_| state.asks_point);
    let axis = pressed.and_then(|at| state.axis_at(rect, at));
    ViewportOutput {
        axis,
        response,
        events,
        clicked,
        took,
        is_new,
    }
}

impl ViewportState {
    /// How near the pointer must come to a line, in points.
    const LINE_REACH: f64 = 6.0;

    /// What a click at this place is about.
    fn meant(&self, scene: &Scene, cursor: DVec2) -> Option<TargetHit> {
        if self.asks_point {
            let hit = scene.pick_in(
                &scene.ray(&self.camera, cursor, self.size),
                self.camera.projection,
            )?;
            return Some(TargetHit {
                target: Target::Item(hit.item),
                point: hit.point,
            });
        }
        let query = TargetQuery {
            cursor,
            size: self.size,
            radius_px: Self::LINE_REACH,
            respect_occlusion: !self.display.see_through(self.shading),
        };
        let met = scene.target(&self.camera, &query);
        met.or_else(|| {
            let caught = self.caught(scene, cursor)?;
            Some(TargetHit {
                target: Target::Item(caught.item?),
                point: caught.point,
            })
        })
    }

    /// The point that the circle marks at this place.
    fn caught(&self, scene: &Scene, cursor: DVec2) -> Option<Snap> {
        let query = SnapQuery {
            respect_occlusion: !self.display.see_through(self.shading),
            reference: self.input.from,
            kinds: self.input.snap_kinds,
            aids_behind: self.input.aids_behind,
            ..SnapQuery::new(cursor, self.size, f64::from(self.snap_radius))
        };
        snap(scene, &self.camera, &query)
    }

    /// The corner of this element that a click here means.
    fn corner(&self, scene: &Scene, cursor: DVec2, item: ItemId) -> Option<DVec3> {
        let sees_through = self.display.see_through(self.shading);
        nearest_corner(scene, &self.camera, (cursor, self.size), item, sees_through)
    }

    /// What a turn goes about if the pointer is beside the model: the middle of what is seen of it.
    /// The plane of the target under the pointer may be far away, and the model would fly out.
    fn middle_of_seen(&self, scene: &Scene) -> DVec3 {
        /// Looks across and down.
        const LOOKS: (u32, u32) = (16, 12);
        let step = self.size / DVec2::new(LOOKS.0.into(), LOOKS.1.into());
        let looks = (0..LOOKS.0).flat_map(|x| (0..LOOKS.1).map(move |y| (x, y)));
        let places = looks.map(|(x, y)| (DVec2::new(x.into(), y.into()) + 0.5) * step);
        let hits = places.filter_map(|place| {
            scene.pick_in(
                &scene.ray(&self.camera, place, self.size),
                self.camera.projection,
            )
        });
        let seen = Aabb::around(hits.map(|hit| hit.point));
        // A few slim timbers may lie between the looks.
        let slim = || {
            let boxes = scene.entries().iter().filter(|entry| entry.item.solid());
            let boxes = boxes.filter_map(|entry| entry.world_bounds());
            let seen = boxes.filter(|own| self.camera.share_seen(own, self.size) > 0.0);
            seen.copied().reduce(|all, one| all.union(&one))
        };
        let seen = seen.or_else(slim);
        seen.map_or(self.camera.target, |seen| seen.centre())
    }

    /// Fills the view with the box drawn by hand. It frames what lies under its middle, or else
    /// under one of its corners.
    fn zoom_to(&mut self, scene: &Scene, a: DVec2, b: DVec2) {
        let size = self.size;
        let places = [
            (a + b) * 0.5,
            a,
            b,
            DVec2::new(a.x, b.y),
            DVec2::new(b.x, a.y),
        ];
        let mut hits = places.iter().filter_map(|place| {
            scene.pick_in(
                &scene.ray(&self.camera, *place, size),
                self.camera.projection,
            )
        });
        let depth = hits.next().map(|hit| self.camera.depth_of(hit.point));
        let mut camera = self.camera;
        camera.zoom_to_box(a, b, size, depth.unwrap_or(self.camera.distance));
        self.go(camera);
    }
}

/// Where the viewport is on screen and where the pointer is in it.
#[derive(Clone, Copy)]
struct Placement {
    size: DVec2,
    origin: egui::Pos2,
    hover: Option<DVec2>,
}

fn handle_input(
    ui: &egui::Ui,
    response: &egui::Response,
    state: &mut ViewportState,
    scene: &Scene,
    place: &Placement,
    events: &mut Vec<ViewportEvent>,
) -> Option<TargetClick> {
    let Placement {
        size,
        origin,
        hover,
    } = *place;
    use egui::PointerButton::{Middle, Primary, Secondary};
    let modifiers = ui.input(|i| i.modifiers);

    // Which gesture starts here, and the pivot it works about.
    let buttons = [
        (Button::Left, Primary),
        (Button::Middle, Middle),
        (Button::Right, Secondary),
    ];
    if response.drag_started() {
        let started = buttons
            .iter()
            .find(|(_, pointer)| response.dragged_by(*pointer))
            .map(|(button, _)| {
                let usual = state.mouse_scheme.drag_action(*button, modifiers.alt);
                let boxed = state.zoom_box && *button == Button::Left;
                (*button, if boxed { DragAction::ZoomBox } else { usual })
            });
        let cursor_now = response
            .interact_pointer_pos()
            .map_or(size * 0.5, |p| to_vec(p, origin));
        // A drag is known as one only after a few pixels; what is drawn begins at the press.
        let pressed_at = ui.input(|i| i.pointer.press_origin());
        let pressed_at = pressed_at.map_or(cursor_now, |p| to_vec(p, origin));
        if let Some((button, DragAction::Lasso)) = started {
            let kind = match (modifiers.ctrl, modifiers.alt, modifiers.shift) {
                (true, true, _) => LassoKind::Polygon,
                (true, false, true) => LassoKind::Line,
                _ => LassoKind::Rectangle,
            };
            let press = state.mouse_scheme.role(button).press;
            state.lasso_select = if modifiers.shift && kind != LassoKind::Line {
                SelectMode::Add
            } else {
                press.unwrap_or(SelectMode::Replace)
            };
            state.lasso_start = pressed_at;
            state.lasso_flip = false;
            state.lasso = Some(LassoDraw {
                kind,
                points: vec![pressed_at],
                touches: false,
            });
            state.drag = Some(DragAction::Lasso);
        }
        if let Some((_, DragAction::ZoomBox)) = started {
            state.lasso_start = pressed_at;
            state.lasso = Some(LassoDraw {
                kind: LassoKind::Rectangle,
                points: vec![pressed_at],
                touches: true,
            });
            state.drag = Some(DragAction::ZoomBox);
            state.zoom_box = false;
        }
        let kind = started
            .map(|(_, action)| action)
            .filter(|a| matches!(a, DragAction::Orbit | DragAction::Pan));
        if let Some(kind) = kind {
            let cursor = response
                .interact_pointer_pos()
                .map(|p| to_vec(p, origin))
                .unwrap_or(size * 0.5);
            take_hold(state, scene, kind, cursor);
        }
    }
    if state.drag == Some(DragAction::ZoomBox) {
        let finished = response.drag_stopped() || !response.dragged();
        let now = response.interact_pointer_pos().map(|p| to_vec(p, origin));
        if let (Some(draw), Some(now)) = (state.lasso.as_mut(), now.or(hover)) {
            draw.points = vec![state.lasso_start, now];
        }
        if finished
            && let Some(draw) = state.lasso.take()
            && let [a, b] = draw.points.as_slice()
        {
            state.zoom_to(scene, *a, *b);
        }
    }
    if state.drag == Some(DragAction::Lasso) {
        let finished = response.drag_stopped() || !response.dragged();
        let now = response
            .interact_pointer_pos()
            .map(|p| to_vec(p, origin))
            .or(hover);
        if let Some(draw) = state.lasso.as_mut() {
            if let Some(now) = now {
                match draw.kind {
                    LassoKind::Rectangle => draw.points = vec![state.lasso_start, now],
                    _ => draw.points.push(now),
                }
            }
            let base = match draw.kind {
                LassoKind::Rectangle => {
                    now.is_some_and(|n| mode_for_drag(state.lasso_start, n) == LassoMode::Touched)
                }
                _ => false,
            };
            draw.touches = base ^ state.lasso_flip ^ state.lasso_sticky_flip;
        }
        if ui.input(|i| i.key_pressed(egui::Key::W)) {
            if modifiers.ctrl {
                state.lasso_sticky_flip = !state.lasso_sticky_flip;
            } else {
                state.lasso_flip = !state.lasso_flip;
            }
        }
        if finished && let Some(draw) = state.lasso.take() {
            let mode = if draw.touches {
                LassoMode::Touched
            } else {
                LassoMode::Inside
            };
            let shape = match (draw.kind, draw.points.as_slice()) {
                (LassoKind::Rectangle, [a, b]) => Some(LassoShape::Rectangle { a: *a, b: *b }),
                (LassoKind::Polygon, points) => Some(LassoShape::Polygon(points.to_vec())),
                _ => None,
            };
            let camera = &state.camera;
            let (items, aids) = match (shape, draw.kind) {
                (Some(shape), _) => (
                    lasso_select(scene, camera, size, &shape, mode),
                    scene.lasso_aids(camera, size, &shape, mode),
                ),
                (None, LassoKind::Line) => {
                    (crossing(scene, camera, size, &draw.points), Vec::new())
                }
                _ => (Vec::new(), Vec::new()),
            };
            events.push(ViewportEvent::Lasso {
                items,
                aids,
                kind: draw.kind,
                touched: draw.touches,
                mode: state.lasso_select,
            });
        }
    }
    if response.drag_stopped() || !response.dragged() {
        state.drag = None;
        state.lasso = None;
    }
    move_view(state, response.drag_delta(), size);
    zoom(ui, response, state, scene, place);

    // Short press: the mode comes from the scheme. Alt turns a press into part of a view drag.
    let mut clicked = None;
    let called_off = state.zoom_box
        && (response.clicked_by(Primary) || ui.input(|i| i.key_pressed(egui::Key::Escape)));
    if called_off {
        state.zoom_box = false;
    } else if !modifiers.alt {
        for (button, pointer) in buttons {
            let Some(mode) = state.mouse_scheme.role(button).press else {
                continue;
            };
            if !response.clicked_by(pointer) {
                continue;
            }
            if mode == SelectMode::Replace {
                let at = response.interact_pointer_pos().or(response.hover_pos());
                let view = at.and_then(|at| state.view_at(response.rect, at));
                // The cross turns with the view, so the second click of two may meet nothing.
                let is_second =
                    response.double_clicked_by(pointer) || response.triple_clicked_by(pointer);
                state.on_cross = view.is_some() || is_second && state.on_cross;
                if state.on_cross {
                    if let Some(view) = view.filter(|_| !is_second) {
                        state.set_view(view);
                        ui.ctx().request_repaint();
                    }
                    continue;
                }
            }
            let cursor = response
                .interact_pointer_pos()
                .map(|p| to_vec(p, origin))
                .or(hover);
            if let Some(cursor) = cursor {
                let meant = state.meant(scene, cursor);
                if let Some(hit) = meant.filter(|hit| !matches!(hit.target, Target::Item(_))) {
                    clicked = Some(TargetClick {
                        hit,
                        mode,
                        modifiers,
                    });
                    continue;
                }
                let radius = f64::from(state.snap_radius);
                let kinds = state.input.snap_kinds;
                let report = pick_report(scene, &state.camera, cursor, size, radius, kinds);
                let report = report.or_else(|| {
                    let caught = state.caught(scene, cursor)?;
                    caught_report(&state.camera, scene, cursor, size, caught)
                });
                let names_place =
                    response.double_clicked_by(pointer) || response.triple_clicked_by(pointer);
                let report = report.map(|report| {
                    let means_corner = !state.asks_point && !names_place && !report.unfinished;
                    let corner = means_corner.then(|| state.corner(scene, cursor, report.item));
                    PickReport {
                        corner: corner.flatten(),
                        ..report
                    }
                });
                // What a click takes out of the choice says nothing about where the rest is held.
                let leaves = |report: &PickReport| {
                    let entry = scene.entry(report.item);
                    let is_chosen = entry.is_some_and(|entry| entry.item.selected);
                    mode == SelectMode::Remove
                        || mode == SelectMode::Replace && modifiers.command && is_chosen
                };
                match (report, mode) {
                    (Some(r), _) if leaves(&r) => {}
                    (Some(r), _) if !r.unfinished => state.active = Some(r),
                    (_, SelectMode::Replace) => state.active = None,
                    _ => {}
                }
                events.push(match report {
                    Some(report) => ViewportEvent::Clicked {
                        report,
                        mode,
                        modifiers,
                    },
                    None => ViewportEvent::ClickedEmpty { mode, modifiers },
                });
            }
        }
    }

    // Keys.
    if state.keys && response.hovered() {
        let pressed = |k: egui::Key| ui.input(|i| i.key_pressed(k) && !i.modifiers.command);
        if pressed(egui::Key::F) {
            state.needs_fit = true;
            state.follow_resize = true;
        }
        if pressed(egui::Key::E) {
            let mut camera = state.destination();
            camera.fit(&scene.selection_corners(), size);
            state.move_to(camera);
        }
        for (key, view) in [
            (egui::Key::Num1, StandardView::Top),
            (egui::Key::Num2, StandardView::Front),
            (egui::Key::Num3, StandardView::Right),
            (egui::Key::Num4, StandardView::Back),
            (egui::Key::Num5, StandardView::Left),
            (egui::Key::Num6, StandardView::Bottom),
            (egui::Key::Num0, StandardView::Isometric),
        ] {
            if pressed(key) {
                state.set_view(view);
            }
        }
        if pressed(egui::Key::P) {
            state.toggle_projection();
        }
        if pressed(egui::Key::M) {
            state.display = state.display.next();
        }
    }
    clicked
}

/// Begins to turn or move the view at a place of it.
fn take_hold(state: &mut ViewportState, scene: &Scene, kind: DragAction, cursor: DVec2) {
    let size = state.size;
    let hit = scene.pick_in(
        &scene.ray(&state.camera, cursor, size),
        state.camera.projection,
    );
    let pivot = match (hit, kind) {
        (Some(hit), _) => hit.point,
        (None, DragAction::Orbit) => state.middle_of_seen(scene),
        (None, _) => state.camera.point_on_target_plane(cursor, size),
    };
    // Whoever takes hold of the view ends its movement.
    state.flight = None;
    state.pivot = pivot;
    state.pivot_depth = state.camera.depth_of(pivot).max(1e-3);
    state.drag = Some(kind);
}

fn move_view(state: &mut ViewportState, delta: egui::Vec2, size: DVec2) {
    let moves_view = matches!(state.drag, Some(DragAction::Orbit | DragAction::Pan));
    if moves_view && delta != egui::Vec2::ZERO {
        state.follow_resize = false;
    }
    match state.drag {
        Some(DragAction::Orbit) => {
            let speed = 0.0065;
            state.camera.orbit(
                state.pivot,
                -f64::from(delta.x) * speed,
                f64::from(delta.y) * speed,
            );
        }
        Some(DragAction::Pan) => {
            state.camera.pan(
                f64::from(delta.x),
                f64::from(delta.y),
                size.y,
                state.pivot_depth,
            );
        }
        _ => {}
    }
}

/// The wheel zooms to the cursor.
fn zoom(
    ui: &egui::Ui,
    response: &egui::Response,
    state: &mut ViewportState,
    scene: &Scene,
    &Placement { size, hover, .. }: &Placement,
) {
    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.0 {
            let cursor = hover.unwrap_or(size * 0.5);
            let point = scene
                .pick_in(
                    &scene.ray(&state.camera, cursor, size),
                    state.camera.projection,
                )
                .map_or_else(
                    || state.camera.point_on_target_plane(cursor, size),
                    |h| h.point,
                );
            state.follow_resize = false;
            state.flight = None;
            let factor = (-f64::from(scroll) * 0.0015).exp();
            state.camera.zoom_about(point, factor);
        }
    }
}

fn draw_overlay(
    painter: &egui::Painter,
    state: &ViewportState,
    scene: &Scene,
    theme: &Theme,
    rect: egui::Rect,
    size: DVec2,
) {
    let is_paper = state.display == DisplayMode::Paper;
    let on_paper = is_paper.then(|| theme.on_paper());
    let theme = on_paper.as_ref().unwrap_or(theme);
    // Axis triad in the lower left corner, turned with the camera.
    let cam = &state.camera;
    let (centre, arms) = axis_cross(cam, rect);
    let looks = theme.axes().into_iter().zip(axes::LETTERS);
    let place = axes::Place {
        camera: cam,
        rect,
        size,
        theme,
    };
    let mut taken = Vec::new();
    if state.show_grid && !is_paper {
        let sees_through = state.display.see_through(state.shading);
        let hidden = |px, point| !sees_through && scene.hides(cam, size, px, point);
        taken = place.letters_at_origin(painter, axis_length(cam), hidden);
    }
    let pointer = painter
        .ctx()
        .pointer_hover_pos()
        .filter(|_| state.drag.is_none());
    let view = pointer.and_then(|at| state.view_at(rect, at));
    let is_live = state.asks_point || view.is_some();
    let hovered = pointer.filter(|_| is_live);
    let hovered = hovered.and_then(|at| state.axis_at(rect, at));
    if let Some(own) = state.part_axes.as_ref().filter(|_| !is_paper) {
        let pointer = pointer.filter(|_| state.asks_point);
        place.axes_of_part(painter, scene, own, pointer, taken);
    }
    if view == Some(StandardView::Isometric) {
        let ring = egui::Stroke::new(2.2, color(theme.axis_z));
        painter.circle_stroke(centre, CROSS_MIDDLE, ring);
    }
    let mut axes: Vec<_> = arms.into_iter().zip(looks).collect();
    // Far axes first so near ones are drawn on top.
    let far = |lock: &LockDirection| lock.direction().map_or(0.0, |axis| axis.dot(cam.forward()));
    axes.sort_by(|a, b| far(&b.0.0).total_cmp(&far(&a.0.0)));
    for ((lock, end), (rgb, label)) in axes {
        let tip = centre + end;
        let width = if hovered == Some(lock) { 4.5 } else { 2.2 };
        painter.line_segment([centre, tip], egui::Stroke::new(width, color(rgb)));
        painter.text(
            tip + end.normalized() * 8.0,
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(11.0),
            color(rgb),
        );
    }
    let marks = !state.hides_mark;
    let resolved = state.resolved.as_ref().filter(|_| marks);
    let shapes = overlay::build(&OverlayInput {
        camera: cam,
        size,
        theme,
        active: state.active.as_ref(),
        snap: state.snap.as_ref().filter(|_| marks),
        resolved: resolved.filter(|_| state.asks_point),
        from: state.input.from,
        lasso: state.lasso.as_ref(),
    });
    for shape in &shapes {
        if let Shape::Axis { axis, from, at } = shape {
            let at = axes::beside_pointer(*from, *at) + rect.min.to_vec2();
            let own = theme.axes().into_iter().zip(axes::LETTERS).nth(*axis);
            if let Some((ink, text)) = own {
                axes::letter(painter, theme, at, text, ink);
            }
        }
        paint_shape(painter, shape, rect.min);
    }
}

fn rgba(c: overlay::Rgba) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

fn paint_shape(painter: &egui::Painter, shape: &Shape, origin: egui::Pos2) {
    let pts = |points: &[DVec2]| -> Vec<egui::Pos2> {
        points.iter().map(|p| to_pos(*p, origin)).collect()
    };
    let stroke = |s: &Option<(f32, overlay::Rgba)>| {
        s.map_or(egui::Stroke::NONE, |(w, c)| egui::Stroke::new(w, rgba(c)))
    };
    match shape {
        Shape::Axis { .. } => {}
        Shape::Line { a, b, width, color } => {
            painter.line_segment(
                [to_pos(*a, origin), to_pos(*b, origin)],
                egui::Stroke::new(*width, rgba(*color)),
            );
        }
        Shape::Polyline {
            points,
            closed,
            width,
            color,
        } => {
            let stroke = egui::Stroke::new(*width, rgba(*color));
            if *closed {
                painter.add(egui::Shape::closed_line(pts(points), stroke));
            } else {
                painter.add(egui::Shape::line(pts(points), stroke));
            }
        }
        Shape::Polygon {
            points,
            fill,
            stroke: s,
        } => {
            painter.add(egui::Shape::Path(egui::epaint::PathShape {
                points: pts(points),
                closed: true,
                fill: fill.map_or(egui::Color32::TRANSPARENT, rgba),
                stroke: egui::epaint::PathStroke::from(stroke(s)),
            }));
        }
        Shape::Circle {
            centre,
            radius,
            fill,
            stroke: s,
        } => {
            painter.circle(
                to_pos(*centre, origin),
                *radius,
                fill.map_or(egui::Color32::TRANSPARENT, rgba),
                stroke(s),
            );
        }
    }
}
