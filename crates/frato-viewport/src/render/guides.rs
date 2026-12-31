//! Lines that help to find one's way: the ground grid, the work plane and the aids of the scene.

use std::ops::Range;
use std::sync::Arc;

use frato_geom::DVec3;

use super::buffers::{LineInstance, List};
use super::linear;
use crate::aids::{Aid, AidColor, AidPieces, AidShape, LineStyle, Piece, endless_part};
use crate::camera::Camera;
use crate::labels::aid_color;
use crate::scene::Scene;
use crate::theme::Theme;
use crate::workplane::WorkPlane;

const GRID_PIECES: usize = 8;
const MAX_GRID_LINES: i64 = 220;
/// The two strokes of a point, as the shader numbers them.
const CROSS: [f32; 2] = [3.0, 4.0];

/// What the finest lines would ideally be apart, and the power of ten below that, which they are.
fn finest(camera: &Camera) -> (f64, f64) {
    let raw = (camera.span() / 8.0).max(1e-3);
    (raw, 10f64.powf(raw.log10().floor()))
}

/// How long the axes in the origin are drawn.
pub(crate) fn axis_length(camera: &Camera) -> f64 {
    finest(camera).1 * 5.0
}

/// Ground grid (three decades that fade into each other) and the axis marker, eye-relative.
pub(super) fn grid_instances(camera: &Camera, eye: DVec3, theme: &Theme) -> Vec<LineInstance> {
    let mut out = Vec::new();
    let (raw, s0) = finest(camera);
    let t = (raw / s0).log10() as f32;
    let levels = [
        (s0, 1.0 - t, theme.grid_minor, 0.55f32, 1.0f32),
        (s0 * 10.0, 1.0, theme.grid_minor, 0.8, 1.0),
        (s0 * 100.0, t.max(0.0), theme.grid_major, 0.9, 1.4),
    ];
    let radius_limit = camera.span() * 3.0;
    let (cx0, cy0) = (camera.target.x, camera.target.y);
    for (step, strength, color, alpha, width) in levels {
        if strength < 0.03 {
            continue;
        }
        let n = ((radius_limit / step).floor() as i64).clamp(1, MAX_GRID_LINES / 2);
        let reach = n as f64 * step;
        let (cx, cy) = ((cx0 / step).round() * step, (cy0 / step).round() * step);
        let rgb = linear(color, 1.0);
        let fade = |x: f64, y: f64| {
            let r = ((x - cx0).powi(2) + (y - cy0).powi(2)).sqrt() / reach;
            (1.0 - r * r).clamp(0.0, 1.0) as f32 * strength * alpha
        };
        for i in -n..=n {
            let c = i as f64 * step;
            for along_x in [false, true] {
                for piece in 0..GRID_PIECES {
                    let p0 = -reach + 2.0 * reach * piece as f64 / GRID_PIECES as f64;
                    let p1 = -reach + 2.0 * reach * (piece + 1) as f64 / GRID_PIECES as f64;
                    let pt = |p: f64| {
                        if along_x {
                            DVec3::new(cx + p, cy + c, 0.0)
                        } else {
                            DVec3::new(cx + c, cy + p, 0.0)
                        }
                    };
                    let (a, b) = (pt(p0), pt(p1));
                    let (fa, fb) = (fade(a.x, a.y), fade(b.x, b.y));
                    if fa < 0.01 && fb < 0.01 {
                        continue;
                    }
                    let (ra, rb) = ((a - eye).as_vec3(), (b - eye).as_vec3());
                    out.push(LineInstance {
                        a: [ra.x, ra.y, ra.z, width],
                        b: [rb.x, rb.y, rb.z, fb],
                        color: [rgb[0], rgb[1], rgb[2], fa],
                        run: [0.0; 4],
                    });
                }
            }
        }
    }
    // Axis marker at the world origin.
    let length = axis_length(camera);
    for (dir, color) in [
        (DVec3::X, theme.axis_x),
        (DVec3::Y, theme.axis_y),
        (DVec3::Z, theme.axis_z),
    ] {
        let (ra, rb) = ((-eye).as_vec3(), (dir * length - eye).as_vec3());
        let c = linear(color, 1.0);
        out.push(LineInstance {
            a: [ra.x, ra.y, ra.z, 2.4],
            b: [rb.x, rb.y, rb.z, 1.0],
            color: [c[0], c[1], c[2], 1.0],
            run: [0.0; 4],
        });
    }
    out
}

/// The work plane: a faint grid patch around the view target, an outline and a tick along the
/// normal at the plane origin.
pub(super) fn plane_instances(
    camera: &Camera,
    eye: DVec3,
    theme: &Theme,
    plane: &WorkPlane,
) -> Vec<LineInstance> {
    const LINES: i32 = 4;
    let step = 10f64.powf((camera.span() / 6.0).max(1e-3).log10().floor());
    let local = plane.to_local(camera.target);
    let (cx, cy) = (
        (local.x / step).round() * step,
        (local.y / step).round() * step,
    );
    let reach = f64::from(LINES) * step;
    let rgb = linear(theme.hover, 1.0);
    let rel = |p: DVec3| (p - eye).as_vec3();
    let mut out = Vec::new();
    let mut push = |a: DVec3, b: DVec3, width: f32, alpha: f32| {
        let (ra, rb) = (rel(a), rel(b));
        out.push(LineInstance {
            a: [ra.x, ra.y, ra.z, width],
            b: [rb.x, rb.y, rb.z, alpha],
            color: [rgb[0], rgb[1], rgb[2], alpha],
            run: [0.0; 4],
        });
    };
    let at = |x: f64, y: f64| plane.to_world(DVec3::new(x, y, 0.0));
    for i in -LINES..=LINES {
        let c = f64::from(i) * step;
        let edge = i.abs() == LINES;
        let (width, alpha) = if edge { (1.6, 0.7) } else { (1.0, 0.22) };
        push(at(cx - reach, cy + c), at(cx + reach, cy + c), width, alpha);
        push(at(cx + c, cy - reach), at(cx + c, cy + reach), width, alpha);
    }
    push(plane.origin, plane.origin + plane.normal * step, 2.2, 0.9);
    out
}

fn style(style: LineStyle) -> f32 {
    match style {
        LineStyle::Solid => 0.0,
        LineStyle::Dashed => 1.0,
        LineStyle::DashDotted => 2.0,
    }
}

fn width(aid: &Aid) -> f32 {
    match aid.shape {
        AidShape::Plan(_) | AidShape::Texts(_) => 1.0,
        AidShape::Point(_) => 1.8,
        AidShape::Strokes(_) => 1.2,
        _ => 1.4,
    }
}

/// The aids on the graphics card. They stay there until they change.
pub(super) struct AidLines {
    /// Keeps the address used as key unique.
    source: Arc<AidPieces>,
    colors: [[u8; 3]; 3],
    pub list: List,
    /// Which lines belong to which aid.
    pub ranges: Vec<Range<u32>>,
    /// The lines are stored relative to this point, for f32 precision.
    pub origin: DVec3,
}

impl AidLines {
    /// The lines for this scene: the old ones if nothing has changed.
    pub fn renew(old: Option<Self>, device: &wgpu::Device, scene: &Scene, theme: &Theme) -> Self {
        let source = scene.aid_pieces();
        let colors = [AidColor::Aid, AidColor::Axis, AidColor::Plan].map(|c| aid_color(theme, c));
        if let Some(old) = old
            && Arc::ptr_eq(&old.source, source)
            && old.colors == colors
        {
            return old;
        }
        let origin = source.bounds.map_or(DVec3::ZERO, |bounds| bounds.centre());
        let mut lines = Vec::with_capacity(source.pieces.len());
        let mut ranges = Vec::new();
        for (aid, range) in scene.aids().zip(&source.ranges) {
            let first = u32::try_from(lines.len()).unwrap_or(u32::MAX);
            let range = range.start as usize..range.end as usize;
            for piece in source.pieces.get(range).unwrap_or_default() {
                push_piece(aid, piece, origin, theme, &mut lines);
            }
            ranges.push(first..u32::try_from(lines.len()).unwrap_or(u32::MAX));
        }
        Self {
            source: Arc::clone(source),
            colors,
            list: List::new(device, "aids", wgpu::BufferUsages::VERTEX, &lines),
            ranges,
            origin,
        }
    }

    /// The lines of the wanted aids, neighbours in one range.
    pub fn of(&self, scene: &Scene, wanted: impl Fn(&Aid) -> bool) -> Vec<Range<u32>> {
        let mut found: Vec<Range<u32>> = Vec::new();
        for (aid, range) in scene.aids().zip(&self.ranges) {
            if !wanted(aid) || range.is_empty() {
                continue;
            }
            match found.last_mut().filter(|last| last.end == range.start) {
                Some(last) => last.end = range.end,
                None => found.push(range.clone()),
            }
        }
        found
    }
}

fn push_piece(aid: &Aid, piece: &Piece, origin: DVec3, theme: &Theme, out: &mut Vec<LineInstance>) {
    let color = linear(aid_color(theme, aid.color), 1.0);
    let line = LineInstance::between(piece.a - origin, piece.b - origin, width(aid), color);
    if matches!(aid.shape, AidShape::Point(_)) {
        out.extend(CROSS.map(|stroke| line.with_run(0.0, 0.0, stroke)));
    } else {
        let end = piece.start + piece.a.distance(piece.b);
        out.push(line.with_run(piece.start, end, style(aid.style)));
    }
}

/// The aids without ends, as far as this camera can see them, relative to the eye.
pub(super) fn endless_lines(
    scene: &Scene,
    camera: &Camera,
    theme: &Theme,
    hovered: Option<u64>,
) -> Vec<LineInstance> {
    /// Dashes repeat at powers of two, so whole multiples of this can be left out of the length.
    const LAP: f64 = 1_048_576.0;
    let eye = camera.eye();
    let aids = scene.aids().filter(|aid| aid.visible);
    aids.filter_map(|aid| {
        let AidShape::Endless { point, direction } = aid.shape else {
            return None;
        };
        let [a, b] = endless_part(camera, point, direction)?;
        let (rgb, factor) = if aid.selected {
            (theme.selection, 1.8)
        } else if hovered == Some(aid.id) {
            (theme.hover, 1.8)
        } else {
            (aid_color(theme, aid.color), 1.0)
        };
        let start = (a - point).dot((b - a).normalize_or_zero()).rem_euclid(LAP);
        let line = LineInstance::between(a - eye, b - eye, width(aid) * factor, linear(rgb, 1.0));
        Some(line.with_run(start, start + a.distance(b), style(aid.style)))
    })
    .collect()
}
