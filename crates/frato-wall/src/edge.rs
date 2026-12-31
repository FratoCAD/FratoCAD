//! The upper edge of a layer: straight pieces with kinks and steps between them, seen square to the wall.
//! A point is the distance along the wall and the height above its foot.

use frato_geom::DVec2;

use crate::place::EPS;

/// Steps lower than this are none, in millimetres.
const STEP: f64 = 0.5;
/// A low piece beside a step that is no wider than this is a pocket: a purlin lies in it.
const POCKET: f64 = 300.0;
/// What rises beside a step is at least this wide; a narrower part of a layer would only break off.
const NIB: f64 = 100.0;
/// Shortest plate along a piece of the edge; the check of the model calls timbers under 50 too short.
const SHORTEST_PLATE: f64 = 50.0;

/// A straight piece, from left to right.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Piece {
    pub from: DVec2,
    pub to: DVec2,
}

impl Piece {
    pub fn width(&self) -> f64 {
        self.to.x - self.from.x
    }

    fn length(&self) -> f64 {
        self.from.distance(self.to)
    }

    pub fn slope(&self) -> f64 {
        (self.to.y - self.from.y) / self.width()
    }

    pub fn at(&self, u: f64) -> f64 {
        self.from.y + (u - self.from.x) * self.slope()
    }

    pub fn direction(&self) -> DVec2 {
        if self.to.y == self.from.y {
            return DVec2::X;
        }
        (self.to - self.from).normalize_or(DVec2::X)
    }

    pub fn is_level(&self) -> bool {
        (self.to.y - self.from.y).abs() < EPS
    }

    /// The same line between other places.
    fn between(&self, from: f64, to: f64) -> Self {
        Self {
            from: DVec2::new(from, self.at(from)),
            to: DVec2::new(to, self.at(to)),
        }
    }

    fn overlaps(&self, (lo, hi): (f64, f64)) -> bool {
        self.from.x < hi - EPS && self.to.x > lo + EPS
    }
}

/// How one piece goes on in the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Joint {
    Kink,
    Up,
    Down,
}

fn joint(left: &Piece, right: &Piece) -> Joint {
    let step = right.from.y - left.to.y;
    if step.abs() <= STEP {
        Joint::Kink
    } else if step > 0.0 {
        Joint::Up
    } else {
        Joint::Down
    }
}

/// The lower edge of a layer: a straight line that is level or slopes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Foot {
    on: DVec2,
    slope: f64,
}

impl Foot {
    pub fn level(height: f64) -> Self {
        Self {
            on: DVec2::Y * height,
            slope: 0.0,
        }
    }

    /// The line through two places, the first one left of the second, higher by `more`.
    pub fn through((from, to): (DVec2, DVec2), more: f64) -> Self {
        let line = Piece { from, to };
        Self {
            on: from + DVec2::Y * more,
            slope: line.slope(),
        }
    }

    pub fn at(&self, u: f64) -> f64 {
        self.on.y + (u - self.on.x) * self.slope
    }

    /// Where a line that slopes is at a height.
    pub fn place_at(&self, height: f64) -> f64 {
        self.on.x + (height - self.on.y) / self.slope
    }

    pub fn is_level(&self) -> bool {
        self.slope == 0.0
    }

    pub fn direction(&self) -> DVec2 {
        DVec2::new(1.0, self.slope).normalize_or(DVec2::X)
    }

    /// The upper side of what lies on it, `thick` square to it.
    pub fn raised(&self, thick: f64) -> Self {
        Self {
            on: self.on + DVec2::Y * (thick / self.direction().x),
            slope: self.slope,
        }
    }

    pub fn lowest(&self, (lo, hi): (f64, f64)) -> f64 {
        self.at(lo).min(self.at(hi))
    }

    pub fn highest(&self, (lo, hi): (f64, f64)) -> f64 {
        self.at(lo).max(self.at(hi))
    }

    /// What of a convex shape lies above it.
    pub fn above(&self, shape: &[DVec2]) -> Vec<DVec2> {
        clip(shape, self.on, -self.direction().perp())
    }

    /// As seen from another point.
    pub fn seen_from(&self, u: f64, h: f64) -> Self {
        Self {
            on: self.on - DVec2::new(u, h),
            slope: self.slope,
        }
    }
}

/// A piece along which plates run, and where these end.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Strip {
    pub piece: Piece,
    /// A place on each plane that cuts them, and the direction in which nothing of them is left.
    pub cuts: Vec<(DVec2, DVec2)>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Edge {
    pieces: Vec<Piece>,
}

impl Edge {
    pub fn level(u0: f64, u1: f64, height: f64) -> Self {
        let (from, to) = (DVec2::new(u0, height), DVec2::new(u1, height));
        Self {
            pieces: vec![Piece { from, to }],
        }
    }

    /// The edge along a line between `u0` and `u1`, lower by `drop`. Beyond its ends the line goes on
    /// as it comes there. The points are in order; without two that lie beside each other the line says
    /// nothing, and there is no edge.
    pub fn along(line: &[DVec2], drop: f64, u0: f64, u1: f64) -> Option<Self> {
        let nexts = line.iter().skip(1);
        let mut pieces: Vec<Piece> = line
            .iter()
            .zip(nexts)
            .filter(|(from, to)| to.x - from.x > EPS)
            .map(|(from, to)| Piece {
                from: *from - DVec2::Y * drop,
                to: *to - DVec2::Y * drop,
            })
            .collect();
        if let Some(first) = pieces.first_mut().filter(|first| first.from.x > u0) {
            *first = first.between(u0, first.to.x);
        }
        if let Some(last) = pieces.last_mut().filter(|last| last.to.x < u1) {
            *last = last.between(last.from.x, u1);
        }
        Self::of(pieces).within(u0, u1)
    }

    fn of(pieces: Vec<Piece>) -> Self {
        let mut edge = Self { pieces };
        edge.tidy();
        edge
    }

    pub fn pieces(&self) -> &[Piece] {
        &self.pieces
    }

    pub fn start(&self) -> f64 {
        self.pieces.first().map_or(0.0, |piece| piece.from.x)
    }

    pub fn end(&self) -> f64 {
        self.pieces.last().map_or(0.0, |piece| piece.to.x)
    }

    pub fn highest(&self) -> f64 {
        let ends = self.pieces.iter().flat_map(|p| [p.from.y, p.to.y]);
        ends.fold(f64::NEG_INFINITY, f64::max)
    }

    /// The lowest place over a stretch.
    pub fn lowest(&self, over: (f64, f64)) -> f64 {
        lowest(&self.pieces, over)
    }

    /// The area between the foot of the wall and the edge over a stretch.
    pub fn area(&self, foot: &Foot, (lo, hi): (f64, f64)) -> f64 {
        let over = self.pieces.iter().filter(|piece| piece.overlaps((lo, hi)));
        let over = over.map(|piece| piece.between(piece.from.x.max(lo), piece.to.x.min(hi)));
        let height = |point: DVec2| (point.y - foot.at(point.x)).max(0.0);
        over.flat_map(|piece| split_at(&piece, foot))
            .map(|part| (height(part.from) + height(part.to)) / 2.0 * part.width())
            .sum()
    }

    /// The pieces as seen from another point.
    pub fn seen_from(&self, u: f64, h: f64) -> Vec<Piece> {
        let origin = DVec2::new(u, h);
        let moved = self.pieces.iter().map(|piece| Piece {
            from: piece.from - origin,
            to: piece.to - origin,
        });
        moved.collect()
    }

    /// The part between two places.
    pub fn within(&self, u0: f64, u1: f64) -> Option<Self> {
        let over = self.pieces.iter().filter(|piece| piece.overlaps((u0, u1)));
        let pieces: Vec<Piece> = over
            .map(|piece| piece.between(piece.from.x.max(u0), piece.to.x.min(u1)))
            .collect();
        (!pieces.is_empty()).then(|| Self::of(pieces))
    }

    /// The edge where it is lower than `height`, elsewhere level at that height.
    pub fn capped(&self, height: f64) -> Self {
        Self::of(self.pieces.iter().flat_map(|p| capped(p, height)).collect())
    }

    /// The edge from the first to the last place where it is higher than a foot.
    pub fn above(&self, foot: &Foot) -> Option<Self> {
        let parts = self.pieces.iter().flat_map(|p| split_at(p, foot));
        let height = |point: DVec2| point.y - foot.at(point.x);
        let mut high = parts.filter(|part| height(part.from).max(height(part.to)) > EPS);
        let first = high.next()?;
        let last = high.next_back().unwrap_or(first);
        self.within(first.from.x, last.to.x)
    }

    /// The stretches over which it is higher than `height`, from left to right. Where it only touches that, one ends.
    pub fn stretches_above(&self, height: f64) -> Vec<(f64, f64)> {
        let level = Foot::level(height);
        let parts = self.pieces.iter().flat_map(|p| split_at(p, &level));
        let mut out: Vec<(f64, f64)> = Vec::new();
        let mut is_open = false;
        for part in parts {
            if part.from.y.max(part.to.y) <= height + EPS {
                is_open = false;
                continue;
            }
            match out.last_mut() {
                Some(last) if is_open && part.from.y > height + EPS => last.1 = part.to.x,
                _ => out.push((part.from.x, part.to.x)),
            }
            is_open = part.to.y > height + EPS;
        }
        out
    }

    /// The highest place over a stretch.
    pub fn highest_over(&self, (lo, hi): (f64, f64)) -> f64 {
        let over = self.pieces.iter().filter(|piece| piece.overlaps((lo, hi)));
        over.flat_map(|p| [p.at(p.from.x.max(lo)), p.at(p.to.x.min(hi))])
            .fold(f64::NEG_INFINITY, f64::max)
    }

    pub fn joint_after(&self, index: usize) -> Option<Joint> {
        Some(joint(self.pieces.get(index)?, self.pieces.get(index + 1)?))
    }

    /// Whether the plates along this piece meet those along the next one.
    pub fn goes_on(&self, index: usize) -> bool {
        self.joint_after(index) == Some(Joint::Kink)
            && !self.is_pocket(index)
            && !self.is_pocket(index + 1)
    }

    /// Whether a purlin lies on this piece: it is narrow, and what is beside it rises above it.
    pub fn is_pocket(&self, index: usize) -> bool {
        let before = index.checked_sub(1).and_then(|n| self.joint_after(n));
        let after = self.joint_after(index);
        let narrow = self.pieces.get(index).map(Piece::width);
        narrow.is_some_and(|width| width <= POCKET)
            && (before == Some(Joint::Down) || after == Some(Joint::Up))
            && before != Some(Joint::Up)
            && after != Some(Joint::Down)
    }

    /// Whether the plates along this piece meet those along the next one, and these do not rise more.
    fn is_arch(&self, index: usize) -> bool {
        let (left, right) = (self.pieces.get(index), self.pieces.get(index + 1));
        let turns = |(left, right): (&Piece, &Piece)| left.slope() - right.slope() > 1e-9;
        self.goes_on(index) && left.zip(right).is_some_and(turns)
    }

    /// In how many of the rows of plates under the edge, counted from the top, a piece gets a plate of its own. Between two
    /// slopes each row is shorter than the one above. Where it would be too short, the plates beside it go on over the
    /// piece, meet if there is one on both sides, and are sawn off along it.
    fn rows_along(&self, index: usize, rows: u8, thick: f64) -> u8 {
        let Some(own) = self.pieces.get(index) else {
            return 0;
        };
        // How much shorter a row is than the one above, at the corner with another piece.
        let less = |corner: Option<usize>| {
            let corner = corner.filter(|corner| self.is_arch(*corner))?;
            let (left, right) = (self.pieces.get(corner)?, self.pieces.get(corner + 1)?);
            let turn = left.direction().angle_to(right.direction()).abs();
            Some(thick * (turn / 2.0).tan())
        };
        match (less(index.checked_sub(1)), less(Some(index))) {
            (Some(before), Some(after)) => {
                let lengths = (0..rows).map(|row| own.length() - f64::from(row) * (before + after));
                let long = lengths.take_while(|length| *length > SHORTEST_PLATE - EPS);
                u8::try_from(long.count()).unwrap_or(rows)
            }
            (None, None) => rows,
            _ if own.length() < SHORTEST_PLATE - EPS => 0,
            _ => rows,
        }
    }

    /// The pieces along which the plates of a row run, in order, with their number among those that are no pockets. `above`
    /// rows, each `thick`, lie over it. Where two of them meet in a kink the plates are mitred, elsewhere they end plumb.
    pub fn strips(&self, above: u8, thick: f64) -> Vec<(usize, Strip)> {
        let own = self.pieces.iter().enumerate();
        let own = own.filter(|(index, _)| !self.is_pocket(*index)).enumerate();
        let own = own.filter(|(_, (index, _))| self.is_built(*index, above, thick));
        let strips = own.map(|(number, (index, piece))| {
            let mut cuts = self.cuts((index, piece), false, (above, thick));
            cuts.extend(self.cuts((index, piece), true, (above, thick)));
            let piece = *piece;
            (number, Strip { piece, cuts })
        });
        strips.collect()
    }

    /// Whether a piece gets a plate of its own in the row under so many others.
    fn is_built(&self, index: usize, above: u8, thick: f64) -> bool {
        self.rows_along(index, above.saturating_add(1), thick) > above
    }

    /// The planes that end the plates along a piece on one side.
    fn cuts(
        &self,
        (index, own): (usize, &Piece),
        is_after: bool,
        (above, thick): (u8, f64),
    ) -> Vec<(DVec2, DVec2)> {
        let far = |piece: &Piece| if is_after { piece.to } else { piece.from };
        let away = if is_after { 1.0 } else { -1.0 };
        let (mut corner, mut out) = (far(own), Vec::new());
        let (mut at, mut last, mut meets) = (index, own, false);
        loop {
            let (joint, next) = if is_after {
                (Some(at), at + 1)
            } else {
                (at.checked_sub(1), at.wrapping_sub(1))
            };
            let goes_on = joint.is_some_and(|joint| self.goes_on(joint));
            let Some(other) = self.pieces.get(next).filter(|_| goes_on) else {
                break;
            };
            let (left, right) = if is_after {
                (last, other)
            } else {
                (other, last)
            };
            let is_arch = is_arched(left, right);
            if !self.is_built(next, above, thick) {
                if !is_arch {
                    break;
                }
                // Over it lie the plates of the rows in which it has some.
                let over = f64::from(self.rows_along(next, above, thick)) * thick;
                let out_of = other.direction().perp();
                out.push((other.from - out_of * over, out_of));
                corner = far(other);
            } else {
                // The plane that halves the corner. Beside a short piece it does so with the one after that as well.
                let is_first = at == index;
                if !is_first && !is_arch {
                    break;
                }
                let on = is_first.then_some(corner).or_else(|| meeting(own, other));
                let normal = (own.direction() + other.direction()).normalize() * away;
                out.extend(on.map(|on| (on, normal)));
                meets = true;
                if !is_arch {
                    break;
                }
            }
            (at, last) = (next, other);
        }
        if !meets {
            out.push((corner, DVec2::X * away));
        }
        out
    }

    /// Where the pieces beside one that is too short for a plate meet if they take its place, neither rising above it.
    fn closed_at(&self, index: usize) -> Option<f64> {
        let own = self.pieces.get(index)?;
        let joints = (index.checked_sub(1), Some(index));
        let bends = |arch: Option<usize>, other: Option<usize>| {
            arch.is_some_and(|n| self.is_arch(n)) && other.is_some_and(|n| self.goes_on(n))
        };
        // Where it bends down on one side the plate from there goes on over it, see `rows_along`.
        let is_tip = bends(joints.0, joints.1) || bends(joints.1, joints.0);
        if is_tip || self.is_pocket(index) || own.length() > SHORTEST_PLATE - EPS {
            return None;
        }
        let (from, to) = (own.from.x, own.to.x);
        let beside = |index: Option<usize>| {
            let index = index.filter(|index| !self.is_pocket(*index))?;
            let is_below =
                |piece: &&Piece| piece.at(from) < own.from.y + EPS && piece.at(to) < own.to.y + EPS;
            self.pieces.get(index).filter(is_below)
        };
        match (beside(index.checked_sub(1)), beside(Some(index + 1))) {
            (Some(left), Some(right)) => {
                let place = meeting(left, right).map(|place| place.x);
                let is_left_higher = left.at(from) + left.at(to) > right.at(from) + right.at(to);
                let higher = if is_left_higher { to } else { from };
                let place = place.filter(|place| (from..=to).contains(place));
                Some(place.unwrap_or(higher))
            }
            (Some(_), None) => Some(to),
            (None, Some(_)) => Some(from),
            (None, None) => None,
        }
    }

    /// The edge as plates and studs follow it: without pieces that are too short for a plate where what is beside them can
    /// go on below them, and with room for a stud `width` wide in the pockets at its ends.
    pub fn for_frame(mut self, width: f64) -> Self {
        let mut index = 0;
        while index < self.pieces.len() {
            let Some(place) = self.closed_at(index) else {
                index += 1;
                continue;
            };
            let before = index.checked_sub(1);
            if let Some(left) = before.and_then(|before| self.pieces.get_mut(before)) {
                *left = left.between(left.from.x, place);
            }
            if let Some(right) = self.pieces.get_mut(index + 1) {
                *right = right.between(place, right.to.x);
            }
            self.pieces.remove(index);
            index = before.unwrap_or_default();
        }
        self.tidy();
        self.with_pockets_for(width)
    }

    /// Moves the place where the first or the last piece ends, if it is a pocket narrower than `width`:
    /// a stud has to stand in it.
    fn with_pockets_for(mut self, width: f64) -> Self {
        let last = self.pieces.len().saturating_sub(1);
        for (at, beside) in [(0, 1), (last, last.saturating_sub(1))] {
            if at == beside || !self.is_pocket(at) {
                continue;
            }
            let (Some(pocket), Some(other)) = (
                self.pieces.get(at).copied(),
                self.pieces.get(beside).copied(),
            ) else {
                continue;
            };
            let more = width - pocket.width();
            if more <= EPS || other.width() <= more + width {
                continue;
            }
            let (pocket, other) = if at == 0 {
                let place = pocket.from.x + width;
                (
                    pocket.between(pocket.from.x, place),
                    other.between(place, other.to.x),
                )
            } else {
                let place = pocket.to.x - width;
                (
                    pocket.between(place, pocket.to.x),
                    other.between(other.from.x, place),
                )
            };
            if let Some(slot) = self.pieces.get_mut(at) {
                *slot = pocket;
            }
            if let Some(slot) = self.pieces.get_mut(beside) {
                *slot = other;
            }
        }
        self
    }

    fn tidy(&mut self) {
        // Slivers go, and what is beside them takes their place.
        let (start, end) = (self.start(), self.end());
        let mut pieces: Vec<Piece> = Vec::with_capacity(self.pieces.len());
        for piece in self.pieces.drain(..) {
            let from = pieces.last().map_or(start, |last| last.to.x);
            if piece.to.x - from > STEP {
                pieces.push(piece.between(from, piece.to.x));
            }
        }
        if let Some(last) = pieces.last_mut() {
            *last = last.between(last.from.x, end);
        }
        let mut merged: Vec<Piece> = Vec::with_capacity(pieces.len());
        for mut piece in pieces {
            if let Some(last) = merged
                .last_mut()
                .filter(|l| joint(l, &piece) == Joint::Kink)
            {
                let height = last.to.y.min(piece.from.y);
                last.to.y = height;
                piece.from.y = height;
                if (last.slope() - piece.slope()).abs() < 1e-9 {
                    last.to = piece.to;
                    continue;
                }
            }
            merged.push(piece);
        }
        self.pieces = merged;
        while let Some((from, to, height)) = self.nib() {
            let level = Piece {
                from: DVec2::new(from, height),
                to: DVec2::new(to, height),
            };
            let is_inside = |piece: &Piece| piece.from.x > from - EPS && piece.to.x < to + EPS;
            let at = self.pieces.iter().position(is_inside).unwrap_or(0);
            self.pieces.retain(|piece| !is_inside(piece));
            self.pieces.insert(at, level);
            // What is of one height now is one piece.
            let mut joined: Vec<Piece> = Vec::with_capacity(self.pieces.len());
            for piece in self.pieces.drain(..) {
                match joined.last_mut() {
                    Some(last)
                        if last.is_level()
                            && piece.is_level()
                            && joint(last, &piece) == Joint::Kink =>
                    {
                        last.to.x = piece.to.x;
                    }
                    _ => joined.push(piece),
                }
            }
            self.pieces = joined;
        }
    }

    /// A stretch that is too narrow to rise above what is beside it, and the height it gets.
    fn nib(&self) -> Option<(f64, f64, f64)> {
        let mut first = 0;
        for (index, piece) in self.pieces.iter().enumerate() {
            let after = self.joint_after(index);
            if after == Some(Joint::Kink) {
                continue;
            }
            let start = self.pieces.get(first)?.from.x;
            let left = first.checked_sub(1);
            let before = left.and_then(|n| self.joint_after(n));
            let rises = before != Some(Joint::Down) && after != Some(Joint::Up);
            if rises && piece.to.x - start < NIB && (before, after) != (None, None) {
                let left = left.and_then(|n| self.pieces.get(n)).map(|p| p.to.y);
                let right = self.pieces.get(index + 1).map(|p| p.from.y);
                let height = left.into_iter().chain(right).fold(f64::MIN, f64::max);
                return Some((start, piece.to.x, height));
            }
            first = index + 1;
        }
        None
    }
}

/// A piece in two where it passes a line.
fn split_at(piece: &Piece, line: &Foot) -> Vec<Piece> {
    let (a, b) = (
        piece.from.y - line.at(piece.from.x),
        piece.to.y - line.at(piece.to.x),
    );
    if a * b >= 0.0 || a.abs() < EPS || b.abs() < EPS {
        return vec![*piece];
    }
    let place = piece.from.x + piece.width() * a / (a - b);
    let middle = DVec2::new(place, line.at(place));
    vec![
        Piece {
            from: piece.from,
            to: middle,
        },
        Piece {
            from: middle,
            to: piece.to,
        },
    ]
}

/// The piece where it is lower than `height`, elsewhere level at that height.
fn capped(piece: &Piece, height: f64) -> impl Iterator<Item = Piece> + use<> {
    let parts = split_at(piece, &Foot::level(height)).into_iter();
    parts.map(move |part| {
        if part.from.y.max(part.to.y) <= height {
            return part;
        }
        Piece {
            from: DVec2::new(part.from.x, height),
            to: DVec2::new(part.to.x, height),
        }
    })
}

/// Where the lines of two pieces meet, unless they run alike.
fn meeting(a: &Piece, b: &Piece) -> Option<DVec2> {
    let turn = a.slope() - b.slope();
    let place = b.from.x + (b.from.y - a.at(b.from.x)) / turn;
    (turn.abs() > 1e-9).then(|| DVec2::new(place, a.at(place)))
}

/// Whether one piece goes on in the next without a step and without sagging.
fn is_arched(left: &Piece, right: &Piece) -> bool {
    joint(left, right) == Joint::Kink && left.slope() - right.slope() > -1e-9
}

fn lowest(pieces: &[Piece], (lo, hi): (f64, f64)) -> f64 {
    let over = pieces.iter().filter(|piece| piece.overlaps((lo, hi)));
    over.flat_map(|p| [p.at(p.from.x.max(lo)), p.at(p.to.x.min(hi))])
        .fold(f64::INFINITY, f64::min)
}

/// What lies under the plates along an edge.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Soffit {
    pieces: Vec<Piece>,
    /// The number of the plate over each piece, counted from the left; none in a pocket.
    plates: Vec<Option<usize>>,
}

impl Soffit {
    /// Under so many rows of plates, each `thick` square to the edge. They leave out the pockets.
    pub fn new(edge: &Edge, rows: u8, thick: f64) -> Self {
        struct Line {
            on: DVec2,
            slope: f64,
            from: f64,
            to: f64,
            plate: Option<usize>,
            /// Its plates meet those of the next piece in a kink.
            goes_on: bool,
        }
        let depth = f64::from(rows) * thick;
        let mut count = 0;
        let mut lines: Vec<Line> = Vec::with_capacity(edge.pieces.len());
        // Where the plates of the next piece begin, if they go on over the one before it.
        let mut start = None;
        for (index, piece) in edge.pieces.iter().enumerate() {
            let is_pocket = edge.is_pocket(index);
            if rows > 0 && !is_pocket && !edge.is_built(index, rows - 1, thick) {
                count += 1;
                if edge.is_arch(index) {
                    let is_over = index.checked_sub(1).is_some_and(|n| edge.is_arch(n));
                    start = start.or((!is_over).then_some(piece.from.x));
                } else if let Some(last) = lines.last_mut() {
                    (last.to, last.goes_on) = (piece.to.x, false);
                }
                continue;
            }
            let drop = if is_pocket {
                0.0
            } else {
                depth / piece.direction().x
            };
            lines.push(Line {
                on: piece.from - DVec2::Y * drop,
                slope: piece.slope(),
                from: start.take().unwrap_or(piece.from.x),
                to: piece.to.x,
                plate: (!is_pocket).then_some(count),
                goes_on: edge.goes_on(index),
            });
            count += usize::from(!is_pocket);
        }
        // Where the undersides meet; one that is too short to be seen from below goes.
        loop {
            for index in 1..lines.len() {
                let (head, tail) = lines.split_at_mut(index);
                let (Some(left), Some(right)) = (head.last_mut(), tail.first_mut()) else {
                    continue;
                };
                let turn = left.slope - right.slope;
                if left.goes_on && turn.abs() > 1e-9 {
                    let height = left.on.y + (right.on.x - left.on.x) * left.slope;
                    let place = right.on.x + (right.on.y - height) / turn;
                    left.to = place;
                    right.from = place;
                }
            }
            let Some(gone) = lines.iter().position(|line| line.to - line.from <= EPS) else {
                break;
            };
            let goes_on = lines.remove(gone).goes_on;
            if let Some(before) = gone.checked_sub(1).and_then(|n| lines.get_mut(n)) {
                before.goes_on &= goes_on;
            }
        }
        let piece = |line: &Line| {
            let at = |u: f64| DVec2::new(u, line.on.y + (u - line.on.x) * line.slope);
            Piece {
                from: at(line.from),
                to: at(line.to),
            }
        };
        Self {
            pieces: lines.iter().map(piece).collect(),
            plates: lines.iter().map(|line| line.plate).collect(),
        }
    }

    pub fn highest(&self) -> f64 {
        let ends = self.pieces.iter().flat_map(|p| [p.from.y, p.to.y]);
        ends.fold(f64::NEG_INFINITY, f64::max)
    }

    /// The most room there is over a foot.
    pub fn room_over(&self, foot: &Foot) -> f64 {
        let ends = self.pieces.iter().flat_map(|p| [p.from, p.to]);
        ends.map(|end| end.y - foot.at(end.x))
            .fold(f64::NEG_INFINITY, f64::max)
    }

    pub fn lowest(&self, over: (f64, f64)) -> f64 {
        lowest(&self.pieces, over)
    }

    pub fn under(&self, across: (f64, f64), from: f64) -> Vec<DVec2> {
        under(&self.pieces, across, (from, f64::INFINITY))
    }

    /// What of a row between two heights lies under the plates: a shape for each stretch where it does,
    /// cut by the slopes at its ends. Where the row does not get its full height it is left out.
    pub fn bands(&self, (lo, hi): (f64, f64), (low, high): (f64, f64)) -> Vec<Vec<DVec2>> {
        let mut runs: Vec<Vec<Piece>> = Vec::new();
        let over = self.pieces.iter().filter(|piece| piece.overlaps((lo, hi)));
        let over = over.map(|piece| piece.between(piece.from.x.max(lo), piece.to.x.min(hi)));
        for piece in over.flat_map(|piece| capped(&piece, high)) {
            match runs.last_mut() {
                Some(run) if run.last().is_some_and(|last| is_arched(last, &piece)) => {
                    run.push(piece);
                }
                _ => runs.push(vec![piece]),
            }
        }
        let shapes = runs.iter().filter_map(|run| {
            let across = (run.first()?.from.x, run.last()?.to.x);
            Some(under(run, across, (low, high)))
        });
        shapes
            .filter(|shape| extent(shape, DVec2::Y).1 > high - EPS)
            .collect()
    }

    /// The plate over a stretch, if it is only one and slopes.
    pub fn sloping_plate(&self, across: (f64, f64)) -> Option<usize> {
        let mut over = self
            .pieces
            .iter()
            .zip(&self.plates)
            .filter(|(piece, _)| piece.overlaps(across));
        match (over.next(), over.next()) {
            (Some((piece, plate)), None) if !piece.is_level() => *plate,
            _ => None,
        }
    }

    /// Where the plates meet in a kink that wants a stud under it: more than 5 degrees.
    pub fn kinks(&self) -> Vec<f64> {
        let nexts = self.pieces.iter().zip(&self.plates).skip(1);
        let pairs = self.pieces.iter().zip(&self.plates).zip(nexts);
        pairs
            .filter(|((left, a), (right, b))| {
                let turn = left.direction().angle_to(right.direction()).abs();
                a.is_some() && b.is_some() && joint(left, right) == Joint::Kink && turn > 0.087
            })
            .map(|((left, _), _)| left.to.x)
            .collect()
    }
}

/// What of a rectangle lies under an edge, anticlockwise from its lower left corner; nothing if it lies
/// above. Where that would not be convex, because the edge steps or sags over the rectangle, it ends
/// level at the lowest place.
pub(crate) fn under(pieces: &[Piece], across: (f64, f64), (bottom, top): (f64, f64)) -> Vec<DVec2> {
    let over: Vec<&Piece> = pieces.iter().filter(|p| p.overlaps(across)).collect();
    let nexts = over.iter().skip(1);
    let arched = over
        .iter()
        .zip(nexts)
        .all(|(left, right)| is_arched(left, right));
    let ends = over
        .iter()
        .flat_map(|p| [p.at(p.from.x.max(across.0)), p.at(p.to.x.min(across.1))]);
    let highest = if arched {
        ends.fold(f64::NEG_INFINITY, f64::max)
    } else {
        lowest(pieces, across)
    };
    let top = top.min(highest);
    if !top.is_finite() || top - bottom < EPS || across.1 - across.0 < EPS {
        return Vec::new();
    }
    let mut shape = vec![
        DVec2::new(across.0, bottom),
        DVec2::new(across.1, bottom),
        DVec2::new(across.1, top),
        DVec2::new(across.0, top),
    ];
    if arched {
        for piece in over.iter().filter(|piece| !piece.is_level()) {
            shape = clip(&shape, piece.from, piece.direction().perp());
        }
    }
    shape
}

/// What of a convex shape lies on the side of a line that its normal points away from.
pub(crate) fn clip(shape: &[DVec2], on: DVec2, normal: DVec2) -> Vec<DVec2> {
    let beyond = |point: DVec2| {
        let distance = (point - on).dot(normal);
        if distance.abs() < 1e-9 { 0.0 } else { distance }
    };
    let mut out: Vec<DVec2> = Vec::with_capacity(shape.len() + 1);
    for (a, b) in shape.iter().zip(shape.iter().cycle().skip(1)) {
        let (from, to) = (beyond(*a), beyond(*b));
        if from <= 0.0 {
            out.push(*a);
        }
        if from * to < 0.0 {
            let mut point = *a + (*b - *a) * (from / (from - to));
            // Without rounding where the line is plumb or level.
            if normal.y == 0.0 {
                point.x = on.x;
            } else if normal.x == 0.0 {
                point.y = on.y;
            }
            out.push(point);
        }
    }
    out.dedup_by(|a, b| a.distance(*b) < EPS);
    if out.len() > 1
        && out
            .first()
            .zip(out.last())
            .is_some_and(|(a, b)| a.distance(*b) < EPS)
    {
        out.pop();
    }
    if out.len() < 3 {
        out.clear();
    }
    out
}

/// The area of a shape that runs anticlockwise.
pub(crate) fn area(shape: &[DVec2]) -> f64 {
    let origin = shape.first().copied().unwrap_or_default();
    let nexts = shape.iter().cycle().skip(1);
    let twice = shape
        .iter()
        .zip(nexts)
        .map(|(a, b)| (*a - origin).perp_dot(*b - origin));
    twice.sum::<f64>() / 2.0
}

/// The lowest and the highest place of a shape in a direction.
pub(crate) fn extent(shape: &[DVec2], along: DVec2) -> (f64, f64) {
    let places = shape.iter().map(|point| point.dot(along));
    places.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| {
        (low.min(at), high.max(at))
    })
}
