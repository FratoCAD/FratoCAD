//! Lines seen from the side of a flight: places along it as `x`, heights as `y`. The edges of strings run
//! beside the steps, handrails over them.

use frato_geom::DVec2;

/// So far apart steps count at least at the edges of the strings.
const STEEP: f64 = 20.0;

/// A line of straight pieces that goes on beyond both ends as straight as there.
#[derive(Debug, Clone)]
pub(crate) struct Edge(Vec<DVec2>);

impl Edge {
    pub fn between(from: DVec2, to: DVec2) -> Self {
        Self(vec![from, to])
    }

    pub fn level(height: f64) -> Self {
        Self::between(DVec2::new(0.0, height), DVec2::new(1.0, height))
    }

    /// Through points that rise, moved to its upper side, or with less than nothing to its lower one, square to
    /// every piece.
    pub fn beside(points: &[DVec2], by: f64) -> Option<Self> {
        // In a corner the steps can be so narrow that a riser stands before the one below it. The line rises
        // steeply there, on the safe side of both.
        let mut line = points.to_vec();
        if by < 0.0 {
            let mut least = f64::MIN;
            for point in &mut line {
                point.x = point.x.max(least);
                least = point.x + STEEP;
            }
        } else {
            let mut most = f64::MAX;
            for point in line.iter_mut().rev() {
                point.x = point.x.min(most);
                most = point.x - STEEP;
            }
        }
        let mut pieces: Vec<[DVec2; 2]> = Vec::new();
        for (from, to) in line.iter().zip(line.iter().skip(1)) {
            let up = (*to - *from).normalize_or(DVec2::X).perp() * by;
            pieces.push([*from + up, *to + up]);
        }
        loop {
            let nexts = pieces.iter().skip(1);
            let bends = pieces.iter().zip(nexts).map(|(a, b)| meeting(*a, *b));
            let mut moved = vec![pieces.first()?[0]];
            moved.extend(bends);
            moved.push(pieces.last()?[1]);
            // Between two others a short piece can come to nothing.
            let ends = moved.iter().zip(moved.iter().skip(1));
            let mut lost = ends.map(|(from, to)| to.x <= from.x);
            match lost.position(|is_lost| is_lost) {
                Some(index) if pieces.len() > 1 => _ = pieces.remove(index),
                _ => return Some(Self(moved)),
            }
        }
    }

    pub fn height(&self, at: f64) -> f64 {
        let pieces = || self.0.iter().zip(self.0.iter().skip(1));
        let piece = pieces()
            .find(|(_, to)| at <= to.x)
            .or_else(|| pieces().next_back());
        piece.map_or(0.0, |(from, to)| {
            from.y + (to.y - from.y) * (at - from.x) / (to.x - from.x)
        })
    }

    /// The places of its corners.
    pub fn bends(&self) -> impl Iterator<Item = f64> {
        self.0.iter().map(|bend| bend.x)
    }

    /// Parallel to the line between two of its places, and so high that nothing between them is over it.
    pub fn over(&self, from: f64, to: f64) -> Line {
        let [low, high] = [from, to].map(|at| self.height(at));
        let line = Line {
            from: DVec2::new(from, low),
            slope: (high - low) / (to - from),
        };
        let bends = self.0.iter().filter(|bend| bend.x > from && bend.x < to);
        let most = bends.map(|bend| bend.y - line.height(bend.x));
        line.raised(most.fold(0.0, f64::max))
    }
}

/// Where two lines cross.
fn meeting(a: [DVec2; 2], b: [DVec2; 2]) -> DVec2 {
    let (way, other) = (a[1] - a[0], b[1] - b[0]);
    let turn = way.perp_dot(other);
    if turn.abs() < 1e-9 * way.length() * other.length() {
        return a[1].midpoint(b[0]);
    }
    a[0] + way * ((b[0] - a[0]).perp_dot(other) / turn)
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Line {
    from: DVec2,
    slope: f64,
}

impl Line {
    pub fn height(self, at: f64) -> f64 {
        self.from.y + (at - self.from.x) * self.slope
    }

    pub fn point(self, at: f64) -> DVec2 {
        DVec2::new(at, self.height(at))
    }

    pub fn raised(self, by: f64) -> Self {
        let from = self.from + DVec2::Y * by;
        Self { from, ..self }
    }

    /// Upwards along it.
    pub fn way(self) -> DVec2 {
        DVec2::new(1.0, self.slope).normalize_or(DVec2::X)
    }

    pub fn is_level(self) -> bool {
        self.slope.abs() < 1e-9
    }
}
