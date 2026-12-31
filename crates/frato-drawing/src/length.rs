//! From the length of the part to the paper, with long uncut stretches taken out.

use frato_geom::{DVec2, DVec3, Mesh};

use crate::things::ViewPiece;

/// A stretch of the part that is drawn, and where on the paper it starts.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stretch {
    from: f64,
    to: f64,
    at: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LengthMap {
    scale: f64,
    stretches: Vec<Stretch>,
}

impl LengthMap {
    pub(crate) fn whole(from: f64, to: f64, at: f64, scale: f64) -> Self {
        Self {
            scale,
            stretches: vec![Stretch { from, to, at }],
        }
    }

    /// Fits the part between `low` and `high` into `width` on the paper. If it is too long, the
    /// longest of the `plain` stretches lose their middle, all down to the same length, but never
    /// below `keep`. The two sides of a break stand `gap` apart.
    pub(crate) fn fit(
        (low, high): (f64, f64),
        plain: &[(f64, f64)],
        width: f64,
        scale: f64,
        keep: f64,
        gap: f64,
    ) -> Option<Self> {
        let full = (high - low) / scale;
        if full <= width {
            return Some(Self::whole(low, high, 0.0, scale));
        }
        let lengths: Vec<f64> = plain.iter().map(|(a, b)| (b - a) / scale).collect();
        let needed = |cap: f64| {
            full - lengths
                .iter()
                .map(|l| (l - cap - gap).max(0.0))
                .sum::<f64>()
        };
        if needed(keep) > width {
            return None;
        }
        let (mut fits, mut too_long) = (keep, lengths.iter().copied().fold(keep, f64::max));
        for _ in 0..60 {
            let middle = (fits + too_long) / 2.0;
            if needed(middle) <= width {
                fits = middle;
            } else {
                too_long = middle;
            }
        }
        let mut stretches = Vec::new();
        let (mut from, mut at) = (low, 0.0);
        for ((start, end), length) in plain.iter().zip(&lengths) {
            if *length <= fits + gap {
                continue;
            }
            let half = fits / 2.0 * scale;
            let to = start + half;
            stretches.push(Stretch { from, to, at });
            at += (to - from) / scale + gap;
            from = end - half;
        }
        stretches.push(Stretch { from, to: high, at });
        Some(Self { scale, stretches })
    }

    /// The part as short as [`Self::fit`] can make it.
    pub(crate) fn shortest(
        (low, high): (f64, f64),
        plain: &[(f64, f64)],
        scale: f64,
        keep: f64,
        gap: f64,
    ) -> Option<Self> {
        let left_out = plain
            .iter()
            .map(|(from, to)| ((to - from) / scale - keep - gap).max(0.0));
        let width = (high - low) / scale - left_out.sum::<f64>();
        // A hair more, so that rounding does not say no.
        Self::fit((low, high), plain, width + 1e-6, scale, keep, gap)
    }

    /// The part with these stretches left out, which come in order and lie within it.
    pub(crate) fn broken(
        (low, high): (f64, f64),
        breaks: &[(f64, f64)],
        scale: f64,
        gap: f64,
    ) -> Self {
        let mut stretches = Vec::new();
        let (mut from, mut at) = (low, 0.0);
        for (to, next) in breaks {
            stretches.push(Stretch { from, to: *to, at });
            at += (to - from) / scale + gap;
            from = *next;
        }
        stretches.push(Stretch { from, to: high, at });
        Self { scale, stretches }
    }

    /// The pieces of a view that begins at `low`, if it has a break.
    pub(crate) fn pieces(&self, low: f64) -> Vec<ViewPiece> {
        let own = self.stretches.iter().filter(|_| self.is_shortened());
        let own = own.map(|own| ViewPiece {
            from: own.from - low,
            to: own.to - low,
            at: own.at,
        });
        own.collect()
    }

    /// The other way round, for what may also be drawn beyond both ends.
    pub(crate) fn of_pieces(pieces: &[ViewPiece], scale: f64) -> Self {
        const BEYOND: f64 = 1.0e6;
        let last = pieces.len().saturating_sub(1);
        let stretches = pieces.iter().enumerate().map(|(index, own)| {
            let before = if index == 0 { BEYOND } else { 0.0 };
            let after = if index == last { BEYOND } else { 0.0 };
            Stretch {
                from: own.from - before,
                to: own.to + after,
                at: own.at - before / scale,
            }
        });
        Self {
            scale,
            stretches: stretches.collect(),
        }
    }

    /// The stretches that are left out.
    pub(crate) fn left_out(&self) -> Vec<(f64, f64)> {
        let pairs = self.stretches.iter().zip(self.stretches.iter().skip(1));
        pairs.map(|(a, b)| (a.to, b.from)).collect()
    }

    pub(crate) fn moved(mut self, by: f64) -> Self {
        for stretch in &mut self.stretches {
            stretch.at += by;
        }
        self
    }

    /// A length across the part on the paper.
    pub(crate) fn across(&self, length: f64) -> f64 {
        length / self.scale
    }

    pub(crate) fn is_shortened(&self) -> bool {
        self.stretches.len() > 1
    }

    /// The place of a length on the paper. A place that is left out moves to the nearest break;
    /// beyond the ends the scale goes on.
    pub(crate) fn place(&self, x: f64) -> f64 {
        let last = self.stretches.len().saturating_sub(1);
        let mut place = 0.0;
        for (index, stretch) in self.stretches.iter().enumerate() {
            if index > 0 && x < stretch.from {
                break;
            }
            let x = if index < last { x.min(stretch.to) } else { x };
            place = stretch.at + (x - stretch.from) / self.scale;
        }
        place
    }

    /// The width of the whole part on the paper.
    pub(crate) fn width(&self) -> f64 {
        match (self.stretches.first(), self.stretches.last()) {
            (Some(first), Some(last)) => last.at + (last.to - last.from) / self.scale - first.at,
            _ => 0.0,
        }
    }

    /// The left and the right side of every break on the paper.
    pub(crate) fn breaks(&self) -> Vec<(f64, f64)> {
        self.stretches
            .iter()
            .zip(self.stretches.iter().skip(1))
            .map(|(a, b)| (a.at + (a.to - a.from) / self.scale, b.at))
            .collect()
    }

    /// The parts of a line that are drawn, on the paper. `height` turns heights into paper.
    pub(crate) fn line(&self, points: &[DVec2], height: impl Fn(f64) -> f64) -> Vec<Vec<DVec2>> {
        let on_paper = |p: DVec2| DVec2::new(self.place(p.x), height(p.y));
        if !self.is_shortened() {
            return vec![points.iter().map(|p| on_paper(*p)).collect()];
        }
        let mut lines = Vec::new();
        for stretch in &self.stretches {
            let on_stretch =
                |p: DVec2| DVec2::new(stretch.at + (p.x - stretch.from) / self.scale, height(p.y));
            let mut line: Vec<DVec2> = Vec::new();
            for (a, b) in points.iter().zip(points.iter().skip(1)) {
                let Some((from, to)) = within(*a, *b, stretch) else {
                    continue;
                };
                let (from, to) = (on_stretch(from), on_stretch(to));
                match line.last() {
                    Some(last) if last.distance(from) < 1e-6 => line.push(to),
                    _ => {
                        if line.len() > 1 {
                            lines.push(std::mem::take(&mut line));
                        }
                        line = vec![from, to];
                    }
                }
            }
            if line.len() > 1 {
                lines.push(line);
            }
        }
        lines
    }

    /// The pieces of a closed outline that are drawn, on the paper, whose heights are those of the paper already.
    pub(crate) fn outline(&self, outline: &[DVec2]) -> Vec<Vec<DVec2>> {
        let corners: Vec<Corner> = outline
            .iter()
            .map(|at| (at.extend(0.0), DVec3::ZERO))
            .collect();
        let pieces = self.stretches.iter().map(|stretch| {
            let right = cut(&corners, |x| x - stretch.from);
            let piece = cut(&right, |x| stretch.to - x).into_iter();
            let on_paper = |at: f64| stretch.at + (at - stretch.from) / self.scale;
            piece
                .map(|(at, _)| DVec2::new(on_paper(at.x), at.y))
                .collect()
        });
        pieces.filter(|piece: &Vec<_>| piece.len() > 2).collect()
    }

    /// Whether all of these places lie in one break.
    pub(crate) fn is_left_out(&self, low: f64, high: f64) -> bool {
        let mut gaps = self.left_out().into_iter();
        gaps.any(|(from, to)| from < low && high < to)
    }

    /// The solid with the same stretches taken out. All its faces there run along the length, so
    /// only their length changes.
    pub(crate) fn squeeze(&self, mesh: &Mesh) -> Mesh {
        if !self.is_shortened() {
            return mesh.clone();
        }
        let squeezed = |p: DVec3| p.with_x(self.place(p.x));
        let mut out = Mesh {
            edges: mesh
                .edges
                .iter()
                .map(|line| line.iter().map(|p| squeezed(*p)).collect())
                .collect(),
            ..Mesh::default()
        };
        let last = self.stretches.len().saturating_sub(1);
        for (triangle, face) in mesh.triangles.iter().zip(&mesh.triangle_faces) {
            let corners: Vec<Corner> = triangle
                .iter()
                .filter_map(|index| {
                    let index = usize::try_from(*index).ok()?;
                    let normal = mesh.normals.get(index).copied().unwrap_or_default();
                    Some((*mesh.positions.get(index)?, normal))
                })
                .collect();
            for (index, stretch) in self.stretches.iter().enumerate() {
                // The ends stay whole even if rounding puts them a hair outside.
                let from = if index == 0 { f64::MIN } else { stretch.from };
                let to = if index == last { f64::MAX } else { stretch.to };
                let right = cut(&corners, |x| x - from);
                let piece = cut(&right, |x| to - x);
                let start = out.positions.len();
                for (place, normal) in &piece {
                    out.positions.push(squeezed(*place));
                    out.normals.push(*normal);
                }
                for second in 1..piece.len().saturating_sub(1) {
                    let corners = [start, start + second, start + second + 1];
                    let index = corners.map(|corner| u32::try_from(corner).unwrap_or(u32::MAX));
                    out.triangles.push(index);
                    out.triangle_faces.push(*face);
                }
            }
        }
        out
    }
}

/// The piece of a line inside a stretch.
fn within(a: DVec2, b: DVec2, stretch: &Stretch) -> Option<(DVec2, DVec2)> {
    let slack = 1e-6;
    let (low, high) = (stretch.from - slack, stretch.to + slack);
    if a.x.max(b.x) < low || a.x.min(b.x) > high {
        return None;
    }
    let run = b.x - a.x;
    if run.abs() < 1e-9 {
        return Some((a, b));
    }
    let limit = |p: DVec2| {
        let x = p.x.clamp(stretch.from, stretch.to);
        a.lerp(b, (x - a.x) / run)
    };
    let (from, to) = (limit(a), limit(b));
    (from.distance(to) > 1e-9).then_some((from, to))
}

/// A corner with the normal of the surface there.
type Corner = (DVec3, DVec3);

/// The part of a convex polygon where `inside`, a function of the length, is not negative.
fn cut(corners: &[Corner], inside: impl Fn(f64) -> f64) -> Vec<Corner> {
    let mut kept = Vec::new();
    for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        let (at_a, at_b) = (inside(a.0.x), inside(b.0.x));
        if at_a >= 0.0 {
            kept.push(*a);
        }
        if (at_a > 0.0 && at_b < 0.0) || (at_a < 0.0 && at_b > 0.0) {
            let share = at_a / (at_a - at_b);
            kept.push((a.0.lerp(b.0, share), a.1.lerp(b.1, share)));
        }
    }
    kept
}
