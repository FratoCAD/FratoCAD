//! Orbit camera, Z up. All maths in `f64`; the renderer turns it into eye-relative `f32` matrices.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use frato_geom::{Aabb, DVec2, DVec3};
use glam::{DMat4, DVec4};

use crate::workplane::WorkPlane;

const MIN_DISTANCE: f64 = 0.5;
const MAX_DISTANCE: f64 = 1.0e9;
const MARGIN: f64 = 1.08;
/// How far before the eye the middle of the view lies while one walks.
const WALKING: f64 = 3000.0;
/// Views up to this shape, width to height, open 45 degrees over the height. Wider ones open no further to the
/// sides than this shape does, 60 degrees; beyond, what lies far from the middle would be pulled askew.
const WIDEST: f64 = 1.4;
/// A strip narrower than this counts as this shape, or the eye would go away without end.
const NARROWEST_STRIP: f64 = 10.0;

fn usual_opening() -> f64 {
    45f64.to_radians()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Projection {
    Perspective,
    Parallel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StandardView {
    Top,
    Bottom,
    Front,
    Back,
    Left,
    Right,
    Isometric,
}

/// A ray in world space. `dir` is a unit vector.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray {
    pub origin: DVec3,
    pub dir: DVec3,
}

impl Ray {
    pub fn at(&self, t: f64) -> DVec3 {
        self.origin + self.dir * t
    }
}

/// The eye looks at `target` from `distance`. `yaw` turns about Z (0 puts the eye on +X), `pitch`
/// lifts the eye above the horizon (+90 degrees looks straight down).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub target: DVec3,
    pub distance: f64,
    pub yaw: f64,
    pub pitch: f64,
    pub projection: Projection,
    /// Vertical field of view in radians, which follows the shape of the view, see [`Camera::shape_to`].
    /// The parallel view uses it to relate size and distance, so switching the projection keeps the
    /// picture at the target plane unchanged.
    pub fov_y: f64,
    /// Somebody stands in the model: the eye stays where it is when the view changes its shape. Set by
    /// [`Camera::stand`] and [`Camera::walk`]. A zoom, a move, another projection and a turn of the head leave it;
    /// a turn about the model, a view from outside and a fit end it.
    pub stands: bool,
}

impl Default for Camera {
    fn default() -> Self {
        let mut camera = Self {
            target: DVec3::ZERO,
            distance: 6000.0,
            yaw: 0.0,
            pitch: 0.0,
            projection: Projection::Perspective,
            fov_y: usual_opening(),
            stands: false,
        };
        camera.set_view(StandardView::Isometric);
        camera
    }
}

impl Camera {
    /// Whether nobody could tell the two apart on the screen.
    pub fn is_like(&self, other: &Self) -> bool {
        const LITTLE: f64 = 1e-3;
        // Views of two shapes see the target equally large from different distances.
        let (own, theirs) = if self.stands && other.stands {
            (self.distance, other.distance)
        } else {
            (self.span(), other.span())
        };
        let size = own.abs().max(theirs.abs());
        self.projection == other.projection
            && self.target.distance(other.target) <= LITTLE * size
            && (own - theirs).abs() <= LITTLE * size
            && turn_between(self.yaw, other.yaw).abs() <= LITTLE
            && (self.pitch - other.pitch).abs() <= LITTLE
    }

    /// Gives the camera the opening for a view of this size: 45 degrees over the height and at most 60 over the
    /// width. The distance goes along, so that everything at the target stays as large as it was. Who stands in
    /// the model stays there instead. Everything else reckons with the opening it finds.
    pub fn shape_to(&mut self, size: DVec2) {
        let aspect = size.x / size.y.max(1.0);
        let opening = if aspect > WIDEST {
            let across = (usual_opening() * 0.5).tan() * WIDEST;
            2.0 * (across / aspect.min(NARROWEST_STRIP)).atan()
        } else {
            usual_opening()
        };
        if self.fov_y == opening {
            return;
        }
        let before = self.tan_half();
        self.fov_y = opening;
        if !self.stands {
            self.distance *= before / self.tan_half();
        }
    }

    /// The same view as one of a usual shape sees it, for keeping: with the usual opening and as large at the
    /// target. Whoever stands in the model has the same eye instead, and the target at the distance by which
    /// [`Camera::find_stand`] knows it again.
    #[must_use]
    pub fn as_usual(&self) -> Self {
        let stands = self.stands && self.projection == Projection::Perspective;
        let (target, distance) = if !stands {
            (self.target, self.span())
        } else if self.distance == WALKING {
            (self.target, WALKING)
        } else {
            (self.eye() + self.forward() * WALKING, WALKING)
        };
        Self {
            target,
            distance,
            fov_y: usual_opening(),
            stands,
            ..*self
        }
    }

    /// Knows a standpoint among kept views, which say nothing about it.
    pub fn find_stand(&mut self) {
        self.stands = self.projection == Projection::Perspective && self.distance == WALKING;
    }

    /// The distance from which a view of a usual shape sees the target as large. It measures what is seen, whatever
    /// the shape of the view.
    pub fn span(&self) -> f64 {
        self.distance * (self.tan_half() / (usual_opening() * 0.5).tan())
    }

    pub fn set_view(&mut self, view: StandardView) {
        use std::f64::consts::FRAC_PI_4;
        let iso_pitch = (1.0f64 / 3f64.sqrt()).asin();
        let (yaw, pitch) = match view {
            StandardView::Top => (-FRAC_PI_2, FRAC_PI_2),
            StandardView::Bottom => (-FRAC_PI_2, -FRAC_PI_2),
            StandardView::Front => (-FRAC_PI_2, 0.0),
            StandardView::Back => (FRAC_PI_2, 0.0),
            StandardView::Left => (PI, 0.0),
            StandardView::Right => (0.0, 0.0),
            StandardView::Isometric => (-FRAC_PI_4, iso_pitch),
        };
        self.yaw = yaw;
        self.pitch = pitch;
        self.stands = false;
    }

    /// Looks square onto a plane, from the side its normal points to. The camera never tilts
    /// sideways; a level plane is turned so that its X runs level in the picture.
    pub fn face(&mut self, plane: &WorkPlane) {
        let normal = plane.normal;
        self.pitch = normal.z.clamp(-1.0, 1.0).asin();
        if normal.truncate().length() > 1e-6 {
            self.yaw = normal.y.atan2(normal.x);
            return;
        }
        // To the right runs (-sin yaw, cos yaw). X and its opposite do; the smaller turn wins.
        let yaw = (-plane.x.x).atan2(plane.x.y);
        let turn = turn_between(self.yaw, yaw);
        self.yaw += if turn.abs() > FRAC_PI_2 {
            turn - PI.copysign(turn)
        } else {
            turn
        };
    }

    /// Fills the picture with the box between two of its points. The box is meant to frame what lies
    /// `depth` from the eye plane. A box without any size changes nothing.
    pub fn zoom_to_box(&mut self, a: DVec2, b: DVec2, size: DVec2, depth: f64) {
        const LEAST: f64 = 3.0;
        let share = (b - a).abs() / size.max(DVec2::ONE);
        if (b - a).abs().max_element() < LEAST || !share.is_finite() {
            return;
        }
        let ray = self.ray((a + b) * 0.5, size);
        let along = ray.dir.dot(self.forward());
        if (self.projection == Projection::Perspective && depth <= 0.0) || along <= 1e-9 {
            return;
        }
        self.target = ray.at((depth - self.depth_of(ray.origin)) / along);
        let from = match self.projection {
            Projection::Perspective => depth,
            Projection::Parallel => self.distance,
        };
        self.distance = (from * share.max_element()).clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    /// The view at a share of the way from one camera to another. It turns the short way round.
    pub fn between(from: &Self, to: &Self, share: f64) -> Self {
        Self {
            target: from.target.lerp(to.target, share),
            distance: from.distance * (to.distance / from.distance).powf(share),
            yaw: from.yaw + turn_between(from.yaw, to.yaw) * share,
            pitch: from.pitch + (to.pitch - from.pitch) * share,
            ..*to
        }
    }

    /// The part of a segment that lies before the eye and can be drawn on the screen.
    pub(crate) fn before_the_eye(&self, a: DVec3, b: DVec3) -> Option<[DVec3; 2]> {
        if self.projection == Projection::Parallel {
            return Some([a, b]);
        }
        let near = self.distance * 1e-3;
        let (da, db) = (self.depth_of(a) - near, self.depth_of(b) - near);
        let cut = || a + (b - a) * (da / (da - db));
        match (da > 0.0, db > 0.0) {
            (true, true) => Some([a, b]),
            (true, false) => Some([a, cut()]),
            (false, true) => Some([cut(), b]),
            (false, false) => None,
        }
    }

    /// Unit vector from the target to the eye.
    fn eye_dir(&self) -> DVec3 {
        let (sp, cp) = self.pitch.sin_cos();
        let (sy, cy) = self.yaw.sin_cos();
        DVec3::new(cp * cy, cp * sy, sp)
    }

    pub fn forward(&self) -> DVec3 {
        -self.eye_dir()
    }

    pub fn right(&self) -> DVec3 {
        let (sy, cy) = self.yaw.sin_cos();
        DVec3::new(-sy, cy, 0.0)
    }

    pub fn up(&self) -> DVec3 {
        self.right().cross(self.forward())
    }

    pub fn eye(&self) -> DVec3 {
        self.target + self.eye_dir() * self.distance
    }

    fn tan_half(&self) -> f64 {
        (self.fov_y * 0.5).tan()
    }

    /// World length of one pixel on the plane through the target, perpendicular to the view.
    pub fn pixel_size_at_target(&self, viewport_height: f64) -> f64 {
        2.0 * self.distance * self.tan_half() / viewport_height.max(1.0)
    }

    /// World length of one pixel at the given depth along the view direction.
    pub fn pixel_size_at_depth(&self, depth: f64, viewport_height: f64) -> f64 {
        match self.projection {
            Projection::Perspective => {
                2.0 * depth.max(0.0) * self.tan_half() / viewport_height.max(1.0)
            }
            Projection::Parallel => self.pixel_size_at_target(viewport_height),
        }
    }

    /// Distance of a world point from the eye plane, along the view direction.
    pub fn depth_of(&self, point: DVec3) -> f64 {
        (point - self.eye()).dot(self.forward())
    }

    /// The ray through a pixel with the default clip range. For a populated view use
    /// [`Scene::ray`](crate::Scene::ray) so that the range covers its contents.
    pub fn ray(&self, px: DVec2, size: DVec2) -> Ray {
        self.ray_in(px, size, None)
    }

    /// The ray through a pixel, starting on the near plane in a parallel view.
    pub(crate) fn ray_in(&self, px: DVec2, size: DVec2, bounds: Option<&Aabb>) -> Ray {
        let aspect = size.x / size.y.max(1.0);
        let nx = 2.0 * px.x / size.x.max(1.0) - 1.0;
        let ny = 1.0 - 2.0 * px.y / size.y.max(1.0);
        let t = self.tan_half();
        let (f, r, u) = (self.forward(), self.right(), self.up());
        match self.projection {
            Projection::Perspective => Ray {
                origin: self.eye(),
                dir: (f + r * (nx * t * aspect) + u * (ny * t)).normalize(),
            },
            Projection::Parallel => {
                let h = self.distance * t;
                let (near, _) = self.depth_range(bounds);
                Ray {
                    origin: self.eye() + f * near + r * (nx * h * aspect) + u * (ny * h),
                    dir: f,
                }
            }
        }
    }

    /// Pixel position and depth along the view direction. `None` for points behind the eye.
    pub fn project(&self, world: DVec3, size: DVec2) -> Option<(DVec2, f64)> {
        self.projector(size).project(world)
    }

    /// Projects many points quicker than [`Camera::project`]: the axes of the view are worked out once.
    pub fn projector(&self, size: DVec2) -> Projector {
        Projector {
            eye: self.eye(),
            right: self.right(),
            up: self.up(),
            forward: self.forward(),
            size,
            aspect: size.x / size.y.max(1.0),
            tan_half: self.tan_half(),
            parallel_half: self.distance * self.tan_half(),
            projection: self.projection,
        }
    }

    /// How much of a box can be seen in the picture, from 0 to 1, by the rectangle around it on the
    /// screen. What goes through the whole picture is seen, however far it goes on outside.
    pub fn share_seen(&self, bounds: &Aabb, size: DVec2) -> f64 {
        let (corners, projector) = (corners(bounds), self.projector(size));
        let (mut low, mut high) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        for (at, from) in corners.iter().enumerate() {
            for bit in [1, 2, 4] {
                let to = corners.get(at | bit).filter(|_| at & bit == 0);
                let edge = to.and_then(|to| self.before_the_eye(*from, *to));
                for (place, _) in edge
                    .into_iter()
                    .flatten()
                    .filter_map(|end| projector.project(end))
                {
                    (low, high) = (low.min(place), high.max(place));
                }
            }
        }
        // Half a pixel more on each side, so that a line has a width as well.
        let (low, high) = (low - 0.5, high + 0.5);
        let inside = high.min(size) - low.max(DVec2::ZERO);
        let share = inside.max(DVec2::ZERO) / (high - low).min(size).max(DVec2::ONE);
        share.x * share.y
    }

    /// Where the ray through a pixel meets the plane through the target facing the viewer.
    pub fn point_on_target_plane(&self, px: DVec2, size: DVec2) -> DVec3 {
        let ray = self.ray(px, size);
        let along = ray.dir.dot(self.forward());
        let t = if along.abs() < 1e-12 {
            0.0
        } else {
            (self.target - ray.origin).dot(self.forward()) / along
        };
        ray.at(t)
    }

    /// Turns the camera about `pivot`. The pivot keeps its place in the world and on the screen.
    pub fn orbit(&mut self, pivot: DVec3, d_yaw: f64, d_pitch: f64) {
        self.stands = false;
        self.turn(pivot, d_yaw, d_pitch);
    }

    fn turn(&mut self, pivot: DVec3, d_yaw: f64, d_pitch: f64) {
        let (r, u, f) = (self.right(), self.up(), self.forward());
        let offset = self.eye() - pivot;
        let (a, b, c) = (offset.dot(r), offset.dot(u), offset.dot(f));
        self.yaw += d_yaw;
        self.pitch = (self.pitch + d_pitch).clamp(-FRAC_PI_2, FRAC_PI_2);
        let (r, u, f) = (self.right(), self.up(), self.forward());
        let eye = pivot + r * a + u * b + f * c;
        self.target = eye + f * self.distance;
    }

    /// Puts the eye there and looks level at a point, or the way it looked before.
    pub fn stand(&mut self, eye: DVec3, toward: Option<DVec3>) {
        let way = toward.map(|toward| (toward - eye).truncate());
        if let Some(way) = way.filter(|way| way.length() > 1e-6) {
            // The yaw is that of the eye seen from the target.
            self.yaw = (-way.y).atan2(-way.x);
        }
        self.pitch = 0.0;
        self.distance = WALKING;
        self.target = eye + self.forward() * WALKING;
        self.stands = true;
    }

    /// Goes level the way it looks, or back.
    pub fn walk(&mut self, by: f64) {
        let (sy, cy) = self.yaw.sin_cos();
        self.target += DVec3::new(-cy, -sy, 0.0) * by;
        self.stands = true;
    }

    /// Turns the head to the left; the eye stays where it is.
    pub fn look_aside(&mut self, angle: f64) {
        self.turn(self.eye(), angle, 0.0);
    }

    /// Moves the view by a pixel offset. `depth` is the distance of the grabbed point from the
    /// eye plane (use `distance` when unknown).
    pub fn pan(&mut self, dx_px: f64, dy_px: f64, viewport_height: f64, depth: f64) {
        let per_pixel = self.pixel_size_at_depth(depth, viewport_height);
        self.target += -self.right() * (dx_px * per_pixel) + self.up() * (dy_px * per_pixel);
    }

    /// Scales the view about a world point, which stays where it is on the screen.
    /// `factor` below 1 zooms in.
    pub fn zoom_about(&mut self, point: DVec3, factor: f64) {
        let factor = factor.clamp(1e-3, 1e3);
        let distance = (self.distance * factor).clamp(MIN_DISTANCE, MAX_DISTANCE);
        let factor = distance / self.distance;
        self.target = point + (self.target - point) * factor;
        self.distance = distance;
    }

    /// Frames points, for example [`Scene::corners`](crate::Scene::corners): centres them and
    /// chooses the distance so that all of them are inside the picture, with the opening for this
    /// size. Without points the camera shows what it showed.
    pub fn fit(&mut self, points: &[DVec3], size: DVec2) {
        self.fit_beside(points, size, 0.0);
    }

    /// Like [`Camera::fit`], but keeps a strip of this width at the left side of the picture free.
    pub fn fit_beside(&mut self, points: &[DVec3], size: DVec2, covered: f64) {
        self.shape_to(size);
        let Some(bounds) = Aabb::around(points.iter().copied()) else {
            return;
        };
        self.stands = false;
        let centre = bounds.centre();
        let (f, r, u) = (self.forward(), self.right(), self.up());
        let tan = self.tan_half() / MARGIN;
        // How far the points reach past the four sides of the view, seen from their centre.
        let mut reach = [f64::NEG_INFINITY; 4];
        let whole = tan * size.x / size.y.max(1.0);
        let free = (size.x - 2.0 * covered) / size.x.max(1.0);
        let slope = [whole, whole * free, tan];
        for point in points {
            let rel = *point - centre;
            let depth = match self.projection {
                Projection::Perspective => rel.dot(f),
                Projection::Parallel => 0.0,
            };
            let (x, y) = (rel.dot(r), rel.dot(u));
            let sides = [
                x - slope[0] * depth,
                -x - slope[1] * depth,
                y - slope[2] * depth,
                -y - slope[2] * depth,
            ];
            for (most, side) in reach.iter_mut().zip(sides) {
                *most = most.max(side);
            }
        }
        let [right, left, top, bottom] = reach;
        let mut distance =
            ((right + left) / (slope[0] + slope[1])).max((top + bottom) / (slope[2] * 2.0));
        if self.projection == Projection::Perspective {
            // Never put the eye inside the box: keep it outside the bounding sphere's near side.
            distance = distance.max(bounds.size().length() * 0.5 * 1.05);
        }
        // Half of what one side reaches further than the other brings the points to the middle.
        let aside = (slope[0] - slope[1]) * distance;
        self.target = centre + r * ((right - left - aside) / 2.0) + u * ((top - bottom) / 2.0);
        self.distance = distance.clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    /// Near and far clip distances along the view direction.
    pub fn depth_range(&self, bounds: Option<&Aabb>) -> (f64, f64) {
        match self.projection {
            Projection::Perspective => ((self.distance * 1e-3).max(1e-2), f64::INFINITY),
            Projection::Parallel => {
                let reach = bounds
                    .map(|b| {
                        corners(b)
                            .iter()
                            .map(|c| (*c - self.target).length())
                            .fold(0.0, f64::max)
                    })
                    .unwrap_or(0.0)
                    .max(self.distance * 3.0)
                    * 1.1;
                (self.distance - reach, self.distance + reach)
            }
        }
    }

    /// View-projection matrix with the eye at the origin (add `world - eye` before using it).
    /// Depth is reversed: 1 at the near plane, 0 at the far plane (infinitely far for
    /// perspective). This keeps float depth precise from millimetres to hundreds of metres.
    pub fn view_proj(&self, size: DVec2, bounds: Option<&Aabb>) -> DMat4 {
        let aspect = size.x / size.y.max(1.0);
        let (near, far) = self.depth_range(bounds);
        let view = DMat4::look_to_rh(DVec3::ZERO, self.forward(), self.up());
        let proj = match self.projection {
            Projection::Perspective => {
                DMat4::perspective_infinite_reverse_rh(self.fov_y, aspect, near)
            }
            Projection::Parallel => {
                let h = self.distance * self.tan_half();
                // Swapped near and far give the reversed depth.
                DMat4::orthographic_rh(-h * aspect, h * aspect, -h, h, far, near)
            }
        };
        proj * view
    }

    /// Clip-space position of a world point (for tests and overlays).
    pub fn clip(&self, world: DVec3, size: DVec2, bounds: Option<&Aabb>) -> DVec4 {
        self.view_proj(size, bounds) * (world - self.eye()).extend(1.0)
    }
}

/// The screen place and depth of points, see [`Camera::projector`].
#[derive(Debug, Clone, Copy)]
pub struct Projector {
    eye: DVec3,
    right: DVec3,
    up: DVec3,
    forward: DVec3,
    size: DVec2,
    aspect: f64,
    tan_half: f64,
    parallel_half: f64,
    projection: Projection,
}

impl Projector {
    /// Where a point is in the picture, in pixels from the top left, and how far in front of the eye
    /// it is along the view direction. None for a point behind the eye in a perspective view.
    pub fn project(&self, world: DVec3) -> Option<(DVec2, f64)> {
        let rel = world - self.eye;
        let (x, y, z) = (rel.dot(self.right), rel.dot(self.up), rel.dot(self.forward));
        let (nx, ny) = match self.projection {
            Projection::Perspective => {
                if z <= 1e-9 {
                    return None;
                }
                (
                    x / (z * self.tan_half * self.aspect),
                    y / (z * self.tan_half),
                )
            }
            Projection::Parallel => {
                let h = self.parallel_half;
                (x / (h * self.aspect), y / h)
            }
        };
        Some((
            DVec2::new(
                (nx + 1.0) * 0.5 * self.size.x,
                (1.0 - ny) * 0.5 * self.size.y,
            ),
            z,
        ))
    }
}

/// The shorter turn from one direction to another, between -π and π.
fn turn_between(from: f64, to: f64) -> f64 {
    let turn = (to - from).rem_euclid(TAU);
    if turn > PI { turn - TAU } else { turn }
}

/// The eight corners of a box.
pub fn corners(b: &Aabb) -> [DVec3; 8] {
    let pick = |i: u32, bit: u32, lo: f64, hi: f64| if i & bit == 0 { lo } else { hi };
    std::array::from_fn(|i| {
        let i = i as u32;
        DVec3::new(
            pick(i, 1, b.min.x, b.max.x),
            pick(i, 2, b.min.y, b.max.y),
            pick(i, 4, b.min.z, b.max.z),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: DVec2 = DVec2::new(1280.0, 800.0);

    fn cameras() -> Vec<Camera> {
        let mut out = Vec::new();
        for projection in [Projection::Perspective, Projection::Parallel] {
            for (yaw, pitch) in [(0.3, 0.4), (-2.0, -0.7), (1.0, 1.5)] {
                out.push(Camera {
                    target: DVec3::new(1200.0, -300.0, 450.0),
                    distance: 5000.0,
                    yaw,
                    pitch,
                    projection,
                    fov_y: 0.8,
                    stands: false,
                });
            }
        }
        out
    }

    #[test]
    fn project_and_ray_are_inverse() {
        for camera in cameras() {
            for p in [
                DVec3::new(1500.0, 200.0, 100.0),
                DVec3::new(900.0, -700.0, 900.0),
                camera.target,
            ] {
                let (px, depth) = camera.project(p, SIZE).unwrap();
                let ray = camera.ray(px, SIZE);
                // The ray passes through the point.
                let to_point = p - ray.origin;
                let off = (to_point - ray.dir * to_point.dot(ray.dir)).length();
                assert!(off < 1e-6, "{camera:?} off by {off}");
                assert!(depth > 0.0);
            }
        }
    }

    #[test]
    fn matrix_agrees_with_analytic_projection() {
        let bounds = Aabb {
            min: DVec3::new(-1000.0, -1000.0, 0.0),
            max: DVec3::new(3000.0, 1000.0, 2000.0),
        };
        for camera in cameras() {
            let p = DVec3::new(1500.0, 200.0, 100.0);
            let clip = camera.clip(p, SIZE, Some(&bounds));
            let (px, _) = camera.project(p, SIZE).unwrap();
            let sx = (clip.x / clip.w + 1.0) * 0.5 * SIZE.x;
            let sy = (1.0 - clip.y / clip.w) * 0.5 * SIZE.y;
            assert!((sx - px.x).abs() < 1e-6 && (sy - px.y).abs() < 1e-6);
            let depth = clip.z / clip.w;
            assert!((0.0..=1.0).contains(&depth));
        }
    }

    #[test]
    fn fit_contains_every_point_and_fills_the_picture() {
        let points = corners(&Aabb {
            min: DVec3::new(-3000.0, -500.0, 0.0),
            max: DVec3::new(9000.0, 4000.0, 6500.0),
        });
        // Without the lower front edge of the box the rest fills the picture again.
        for points in [&points[..], &points[2..]] {
            for projection in [Projection::Perspective, Projection::Parallel] {
                for view in [
                    StandardView::Top,
                    StandardView::Front,
                    StandardView::Right,
                    StandardView::Isometric,
                ] {
                    let sizes = [
                        (1280.0, 800.0, 0.0),
                        (400.0, 900.0, 0.0),
                        (400.0, 900.0, 100.0),
                    ];
                    for (width, height, covered) in sizes {
                        let size = DVec2::new(width, height);
                        let mut camera = Camera {
                            projection,
                            ..Camera::default()
                        };
                        camera.set_view(view);
                        camera.fit_beside(points, size, covered);
                        let free = 1.0 - 2.0 * covered / width;
                        let mut reach = [0.0_f64; 4];
                        for point in points {
                            let (px, depth) = camera.project(*point, size).unwrap();
                            assert!(depth > 0.0);
                            let from_centre = (px / size - 0.5) * 2.0 * MARGIN;
                            for (most, side) in reach.iter_mut().zip([
                                from_centre.x,
                                -from_centre.x / free,
                                from_centre.y,
                                -from_centre.y,
                            ]) {
                                *most = most.max(side);
                            }
                        }
                        // One pair of opposite sides is reached exactly, the other one not passed.
                        let [right, left, down, up] = reach;
                        let filled = right.min(left).max(down.min(up));
                        let widest = reach.iter().copied().fold(0.0, f64::max);
                        assert!(
                            (filled - 1.0).abs() < 1e-9 && widest < 1.0 + 1e-9,
                            "{projection:?} {view:?} {size:?} {covered} {reach:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_wide_view_opens_no_further_to_the_sides_and_shows_the_target_as_large() {
        // tan 22.5 = 0.41421. Up to 1.4 : 1 that is half the height at distance 1; 1.4 times it, 0.57990, is half
        // the width of all wider views: 2 atan 0.57990 = 60.22 degrees.
        // (width, height, opening over the height, over the width, distance)
        let cases = [
            (800.0, 800.0, 45.0, 45.0, 6000.0),
            // 0.41421 / 2 = 0.20711
            (400.0, 800.0, 45.0, 23.40, 6000.0),
            // 0.57990 / 1.8 = 0.32217; 6000 * 1.8 / 1.4
            (1440.0, 800.0, 35.72, 60.22, 7714.286),
            // 0.57990 / 3.3 = 0.17573; 6000 * 3.3 / 1.4
            (2640.0, 800.0, 19.93, 60.22, 14142.857),
        ];
        for projection in [Projection::Perspective, Projection::Parallel] {
            // One camera goes through all shapes, as when somebody drags the edge of the lists.
            let mut camera = Camera {
                projection,
                ..Camera::default()
            };
            for (width, height, over_height, over_width, distance) in cases {
                let size = DVec2::new(width, height);
                camera.shape_to(size);
                let near = |value: f64, wanted: f64| (value - wanted).abs() < 0.01;
                assert!(near(camera.distance, distance), "{size:?} {camera:?}");
                // 2 * 6000 * 0.414214 / 800 = 6.21320 mm for a pixel, in every shape.
                let pixel = camera.pixel_size_at_target(height);
                assert!((pixel - 6.21320).abs() < 1e-5, "{size:?} {pixel}");
                // The upper right corner lies so many pixels from the middle, on the plane through the target.
                let corner = DVec2::new(width, 0.0);
                let wanted = camera.target
                    + (camera.right() * width / 2.0 + camera.up() * height / 2.0) * pixel;
                let point = camera.point_on_target_plane(corner, size);
                assert!(point.distance(wanted) < 1e-6, "{size:?} {point}");
                let clip = camera.clip(point, size, None);
                assert!(
                    (clip.x / clip.w - 1.0).abs() < 1e-9 && (clip.y / clip.w - 1.0).abs() < 1e-9
                );
                if projection == Projection::Perspective {
                    let between = |a: DVec2, b: DVec2| {
                        let (a, b) = (camera.ray(a, size), camera.ray(b, size));
                        a.dir.angle_between(b.dir).to_degrees()
                    };
                    let (x, y) = (width / 2.0, height / 2.0);
                    let high = between(DVec2::new(x, 0.0), DVec2::new(x, height));
                    let wide = between(DVec2::new(0.0, y), DVec2::new(width, y));
                    assert!(near(high, over_height), "{size:?} {high}");
                    assert!(near(wide, over_width), "{size:?} {wide}");
                }
            }
            camera.shape_to(DVec2::new(800.0, 800.0));
            assert!(camera.is_like(&Camera {
                projection,
                ..Camera::default()
            }));
        }
    }

    #[test]
    fn whoever_stands_in_the_model_stays_there_when_the_view_changes_its_shape() {
        type Step = fn(&mut Camera);
        let (closed, open) = (DVec2::new(2640.0, 1200.0), DVec2::new(2640.0, 800.0));
        // (what comes between the standpoint and the opening of the lists, whether the eye stays)
        let cases: [(&str, bool, Step); 9] = [
            ("nothing", true, |_| {}),
            ("the wheel", true, |c| c.zoom_about(c.target, 0.9)),
            ("a move", true, |c| c.pan(50.0, 20.0, 1200.0, c.distance)),
            ("a turn of the head", true, |c| c.look_aside(0.3)),
            ("a step", true, |c| c.walk(500.0)),
            ("another direction", true, |c| c.yaw += 0.5),
            ("a turn about the model", false, |c| {
                c.orbit(DVec3::ZERO, 0.3, 0.1)
            }),
            ("a view from outside", false, |c| {
                c.set_view(StandardView::Isometric)
            }),
            ("a fit", false, |c| {
                c.fit(
                    &[DVec3::ZERO, DVec3::ONE * 5000.0],
                    DVec2::new(2640.0, 1200.0),
                );
            }),
        ];
        for (name, stays, step) in cases {
            let mut camera = Camera::default();
            camera.shape_to(closed);
            camera.stand(DVec3::new(1000.0, 2000.0, 1650.0), None);
            step(&mut camera);
            let eye = camera.eye();
            camera.shape_to(open);
            assert_eq!(camera.eye().distance(eye) < 1e-6, stays, "{name}");
        }
        // Parallel and back, with the lists opened in between.
        let mut camera = Camera::default();
        camera.stand(DVec3::new(1000.0, 2000.0, 1650.0), None);
        let eye = camera.eye();
        camera.projection = Projection::Parallel;
        camera.shape_to(open);
        camera.projection = Projection::Perspective;
        assert!(camera.eye().distance(eye) < 1e-6);
    }

    #[test]
    fn standard_views_look_the_right_way() {
        let mut camera = Camera::default();
        camera.set_view(StandardView::Top);
        assert!((camera.forward() - -DVec3::Z).length() < 1e-12);
        assert!((camera.up() - DVec3::Y).length() < 1e-12);
        camera.set_view(StandardView::Front);
        assert!((camera.forward() - DVec3::Y).length() < 1e-12);
        assert!((camera.up() - DVec3::Z).length() < 1e-12);
        camera.set_view(StandardView::Right);
        assert!((camera.forward() - -DVec3::X).length() < 1e-12);
        assert!((camera.right() - DVec3::Y).length() < 1e-12);
    }

    #[test]
    fn a_face_is_seen_square_and_level() {
        use std::f64::consts::{FRAC_PI_4, FRAC_PI_6};
        // (normal, X in the plane, yaw before, yaw after, pitch after)
        let up = DVec3::Z;
        let cases = [
            // The front of a house: seen from -Y, so the eye stands at yaw -90 degrees.
            (-DVec3::Y, DVec3::X, 0.3, -FRAC_PI_2, 0.0),
            // A roof of 30 degrees that falls towards +X: its normal leans 60 degrees up from X.
            (
                DVec3::new(0.5, 0.0, 0.75f64.sqrt()),
                DVec3::Y,
                2.0,
                0.0,
                2.0 * FRAC_PI_6,
            ),
            // From above onto a timber along X: X runs to the right, as in the standard top view.
            (up, DVec3::X, -1.4, -FRAC_PI_2, FRAC_PI_2),
            // From the other side the same timber is level after a turn to +90 degrees.
            (up, DVec3::X, 1.4, FRAC_PI_2, FRAC_PI_2),
            // A timber at 45 degrees in plan: right is (1,1), so yaw is 45 - 90 degrees.
            (up, DVec3::new(1.0, 1.0, 0.0), -0.5, -FRAC_PI_4, FRAC_PI_2),
            // From below, right is still along the timber.
            (-up, DVec3::X, -1.0, -FRAC_PI_2, -FRAC_PI_2),
        ];
        for (normal, x, before, yaw, pitch) in cases {
            let mut camera = Camera {
                yaw: before,
                ..Camera::default()
            };
            camera.face(&WorkPlane::new(DVec3::ZERO, x, normal).unwrap());
            assert!((camera.forward() + normal).length() < 1e-9, "{normal:?}");
            assert!((camera.yaw - yaw).abs() < 1e-9, "{normal:?} {}", camera.yaw);
            assert!((camera.pitch - pitch).abs() < 1e-9, "{normal:?}");
        }
    }

    #[test]
    fn a_box_drawn_by_hand_fills_the_picture() {
        // A quarter of the width and a tenth of the height: the width decides, so the picture shows
        // a quarter of what it showed, and the middle of the box is in the middle.
        let (a, b) = (DVec2::new(900.0, 200.0), DVec2::new(580.0, 280.0));
        for camera in cameras() {
            let depth = match camera.projection {
                Projection::Perspective => camera.distance * 0.7,
                // This slice is in front of the virtual eye and is still in the picture.
                Projection::Parallel => -camera.distance * 0.7,
            };
            let at = |px: DVec2| {
                let middle = camera.point_on_target_plane(px, SIZE);
                let eye = camera.eye();
                match camera.projection {
                    Projection::Perspective => eye + (middle - eye) * (depth / camera.distance),
                    Projection::Parallel => middle + camera.forward() * (depth - camera.distance),
                }
            };
            let mut near = camera;
            near.zoom_to_box(a, b, SIZE, depth);
            for (before, after) in [
                ((a + b) * 0.5, SIZE * 0.5),
                (DVec2::new(580.0, 240.0), DVec2::new(0.0, 400.0)),
                (DVec2::new(900.0, 240.0), DVec2::new(1280.0, 400.0)),
            ] {
                let (px, _) = near.project(at(before), SIZE).unwrap();
                assert!((px - after).length() < 1e-6, "{camera:?} {px:?}");
            }
            // A slip of the hand is no box.
            let mut same = camera;
            same.zoom_to_box(a, a + DVec2::splat(2.0), SIZE, depth);
            assert_eq!(same, camera);
        }
    }

    #[test]
    fn zoom_keeps_point_under_cursor() {
        for mut camera in cameras() {
            let px = DVec2::new(300.0, 200.0);
            let p = camera.point_on_target_plane(px, SIZE);
            camera.zoom_about(p, 0.6);
            let (after, _) = camera.project(p, SIZE).unwrap();
            assert!((after - px).length() < 1e-6);
        }
    }

    #[test]
    fn orbit_keeps_pivot_fixed_on_screen() {
        for mut camera in cameras() {
            let pivot = DVec3::new(1700.0, 100.0, 300.0);
            let (before, depth) = camera.project(pivot, SIZE).unwrap();
            camera.orbit(pivot, 0.4, -0.2);
            let (after, depth_after) = camera.project(pivot, SIZE).unwrap();
            assert!((after - before).length() < 1e-6);
            assert!((depth - depth_after).abs() < 1e-6);
        }
    }

    #[test]
    fn orbit_pitch_stops_at_the_poles() {
        let mut camera = Camera::default();
        camera.orbit(camera.target, 0.0, 10.0);
        assert!((camera.pitch - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert!(camera.eye().is_finite());
    }

    #[test]
    fn pan_moves_scene_with_the_cursor() {
        let mut camera = Camera::default();
        let p = camera.target;
        let (before, _) = camera.project(p, SIZE).unwrap();
        camera.pan(-50.0, 20.0, SIZE.y, camera.distance);
        let (after, _) = camera.project(p, SIZE).unwrap();
        // Dragging right and down moves the scene right and down.
        assert!(((after - before) - DVec2::new(-50.0, 20.0)).length() < 1e-6);
    }
}
