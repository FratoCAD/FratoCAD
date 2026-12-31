//! Stops along a row of timbers, independent of how a recipe numbers its pieces.

use frato_geom::{DVec2, DVec3};

use crate::bound::{Binding, Side, Stop};
use crate::{Chamfer, Element, ElementId, End, Joint, JointParams, Model, RecessSide};

const PLAY: f64 = 0.1;

/// Recipe blanks in order along their common X. An explicit stop (jamb,
/// joint or named roof gap) takes precedence over a feature in the gap.
pub struct Piece<'a> {
    pub blank: &'a Element,
    pub timber: &'a Element,
    pub start: Option<String>,
    pub end: Option<String>,
}

pub struct Line<'a> {
    pub rafter: bool,
    pub pieces: Vec<Piece<'a>>,
    /// Name, centre in plan and half width across the row.
    pub features: &'a [(String, DVec2, f64)],
}

#[derive(PartialEq)]
enum Owner<'a> {
    Outside,
    Feature(&'a str),
}

/// Indices refer to the new line. A freed step is closed before transfer.
pub enum Place {
    Station(usize),
    Here(usize),
    Free(usize),
    Wait,
    Park(usize),
    Lost,
}

/// Transverse centre and width of parallel timbers, in micrometres. A batten
/// need not be as wide as the rafter on which it lies.
pub fn across(wood: &Element) -> (i64, i64) {
    let edge = wood.frame.y().dot(wood.frame.origin());
    let width = wood.section().map_or(0., |s| s.width());
    (
        ((edge + width * 0.5) * 1000.).round() as i64,
        (width * 1000.).round() as i64,
    )
}

fn station(blank: &Element, end: End, axis: DVec3) -> f64 {
    let x = if end == End::End { blank.length() } else { 0. };
    axis.dot(blank.frame.origin() + blank.frame.x() * x)
}

impl Line<'_> {
    /// Match each end of a wall batten to the edge of the opening it actually touches.
    /// In particular the first piece can be above a door, with no neighbour below.
    pub fn at_openings(
        &mut self,
        wall: &frato_geom::Frame,
        openings: impl Iterator<Item = (u32, [f64; 2], [f64; 2])> + Clone,
    ) {
        for piece in &mut self.pieces {
            let wood = piece.blank;
            let Some(section) = wood.section() else {
                continue;
            };
            let frame = &wood.frame;
            let up = frame.x().dot(wall.y()) > 0.999;
            if !up && frame.x().dot(wall.x()) < 0.999 {
                continue;
            }
            let along = if up { wall.y() } else { wall.x() };
            let across = if up { wall.x() } else { wall.y() };
            let from = frame.origin() - wall.origin();
            let a = from.dot(across);
            let b = a + frame.y().dot(across) * section.width();
            let start = from.dot(along);
            let owner = |at: f64, end: bool| {
                let mut matches = openings.clone().filter_map(|(id, x, z)| {
                    let ([lo, hi], [first, last]) = if up { (x, z) } else { (z, x) };
                    let edge = if end { first } else { last };
                    (a.min(b) < hi && a.max(b) > lo && (at - edge).abs() < PLAY).then_some(id)
                });
                let id = matches.next()?;
                matches.next().is_none().then(|| format!("o{id}"))
            };
            piece.start = owner(start, false);
            piece.end = owner(start + wood.length(), true);
        }
    }

    fn stop(&self, i: usize, side: End) -> Option<Owner<'_>> {
        let own = self.pieces.get(i)?;
        let end = side == End::End;
        let named = if end { &own.end } else { &own.start };
        // An upper rafter names the opening at its own start. Its
        // neighbour below need not end at that same opening.
        if let Some(name) = named
            && (!end || self.features.is_empty())
        {
            return Some(Owner::Feature(name));
        }
        let next = if end {
            self.pieces.get(i + 1)
        } else {
            i.checked_sub(1).and_then(|j| self.pieces.get(j))
        };
        let a = own.blank;
        let f = &a.frame;
        let Some(axis) = f.x().truncate().try_normalize() else {
            return next.is_none().then_some(Owner::Outside);
        };
        let from = (f.origin() + f.x() * if end { a.length() } else { 0. }).truncate();
        let centre = from + f.y().truncate() * (a.section()?.width() * 0.5);
        let direction = if end { axis } else { -axis };
        // At a missing neighbour, search right up to the edge of the
        // recipe. A stair can leave too little wood for a tail joist.
        let to = next.map(|p| station(p.blank, side.opposite(), direction.extend(0.)));
        // A short piece between openings may have been omitted. Each
        // neighbour then meets a different feature in the same gap.
        let mut here = self.features.iter().filter_map(|(key, p, width)| {
            let on_line = axis.perp_dot(*p - centre).abs() <= *width;
            let inside = (*p - from).dot(direction) > 0. && to.is_none_or(|x| p.dot(direction) < x);
            (on_line && inside).then_some((key, p.dot(direction)))
        });
        let Some((key, at)) = here.clone().min_by(|a, b| a.1.total_cmp(&b.1)) else {
            // The last rafter below a dormer runs on beyond its front.
            let under = || {
                let mut own = self.features.iter().filter(|(key, p, width)| {
                    let along = (*p - from).dot(direction);
                    key.starts_with('d')
                        && axis.perp_dot(*p - centre).abs() <= *width
                        && along <= 0.
                        && -along < a.length() * f.x().truncate().length()
                });
                let (key, ..) = own.next().filter(|_| end && f.x().z > 1e-6)?;
                Some(Owner::Feature(key))
            };
            return named
                .as_deref()
                .map(Owner::Feature)
                .or_else(|| next.is_none().then(|| under().unwrap_or(Owner::Outside)));
        };
        (!here.any(|(k, x)| k != key && (x - at).abs() < PLAY)).then_some(Owner::Feature(key))
    }

    /// How far off the next piece begins. At a splice, which belongs to nothing, it is right where this one ends.
    fn gap(&self, i: usize, end: End) -> Option<f64> {
        let next = match end {
            End::End => i.checked_add(1),
            End::Start => i.checked_sub(1),
        };
        let (own, next) = (self.pieces.get(i)?, self.pieces.get(next?)?);
        let axis = own.blank.frame.x();
        Some((station(own.blank, end, axis) - station(next.blank, end.opposite(), axis)).abs())
    }

    /// Whether this end is gone from the new line with nothing to name it: a splice moves with the
    /// spacing, and a batten that ended at the valley of a dormer goes through without it.
    fn dissolves(&self, i: usize, end: End, new: &Line<'_>) -> bool {
        let Some((own, gap)) = self.pieces.get(i).zip(self.gap(i, end)) else {
            return false;
        };
        let axis = own.blank.frame.x();
        let open = |line: &Line<'_>| {
            let ends = line.pieces.iter().enumerate().filter(|&(j, _)| {
                line.gap(j, end).is_some_and(|gap| gap >= PLAY) && line.stop(j, end).is_none()
            });
            let ends = ends.map(|(_, p)| station(p.blank, end, axis));
            ends.collect::<Vec<_>>()
        };
        let (at, was, is) = (station(own.blank, end, axis), open(self), open(new));
        let stays = |ends: &[f64]| ends.iter().any(|x| (x - at).abs() < PLAY);
        gap < PLAY || stays(&was) && is.len() < was.len() && !stays(&is)
    }

    /// The closed cheek points to the first stop on its waste side.
    /// When the line itself changes another stop can occupy the old
    /// station. With only features changed the station still wins.
    pub fn place(
        &self,
        i: usize,
        end: End,
        step: Option<&crate::Recess>,
        new: &Line<'_>,
        changed: bool,
    ) -> Option<Place> {
        let was = self.pieces.get(i)?.blank;
        let axis = was.frame.x();
        let at = station(was, end, axis);
        // An open cheek beyond the blank is waiting for the outer end.
        let last = new.pieces.len().checked_sub(1)?;
        let outside = if end == End::Start { 0 } else { last };
        if step.is_some_and(|p| p.reach(was).is_none()) {
            return Some(Place::Park(outside));
        }
        let here = || {
            let mut same = new
                .pieces
                .iter()
                .enumerate()
                .filter(|(_, p)| (station(p.blank, end, axis) - at).abs() < PLAY);
            let (j, _) = same.next()?;
            Some(same.next().is_none().then_some(Place::Station(j)))
        };
        if !changed && let Some(place) = here() {
            return place;
        }
        let owner = self.stop(i, end);
        if let Some(owner) = &owner {
            let mut matches =
                (0..new.pieces.len()).filter(|&j| new.stop(j, end).as_ref() == Some(owner));
            if let Some(j) = matches.next() {
                if matches.next().is_none() {
                    return Some(Place::Here(j));
                }
                return here().flatten();
            }
        }
        if changed && let Some(place) = here() {
            return place;
        }
        if owner.is_none() && (step.is_none() || !self.dissolves(i, end, new)) {
            return None;
        }
        if step.is_none() {
            return Some(Place::Lost);
        }
        if owner == Some(Owner::Outside) {
            return Some(Place::Park(outside));
        }
        // The whole step, not just its end: half a notch is another one.
        let (from, to) = step?.reach(was)?;
        let start = station(was, End::Start, axis);
        let mut holds = new.pieces.iter().enumerate().filter(|(_, p)| {
            station(p.blank, End::Start, axis) < start + from + PLAY
                && station(p.blank, End::End, axis) > start + to - PLAY
        });
        let Some((j, _)) = holds.next() else {
            // The piece between two openings can be too short to build.
            // Close the step even when there is no wood there for now.
            return Some(Place::Wait);
        };
        holds.next().is_none().then_some(Place::Free(j))
    }
}

/// A shortened blank can end inside a closed notch. Only a genuinely
/// missing plane makes a step, never a cheek beyond the blank.
pub fn reference(params: &JointParams, model: &Model) -> Option<(ElementId, End)> {
    let JointParams::Recess(p) = params else {
        return params.cut_end(model);
    };
    let blank = model.element(p.element)?;
    if Chamfer::of(p, blank).is_some() {
        return None;
    }
    let above = p.sides.iter().any(|s| s.away.x > 1e-9);
    let below = p.sides.iter().any(|s| s.away.x < -1e-9);
    let end = match (above, below) {
        (true, false) => End::End,
        (false, true) => End::Start,
        _ => return None,
    };
    Some((p.element, end))
}

/// Whether a notch is open at both ends, as a groove or a chamfer. It has two references.
pub fn through(p: &crate::Recess, wood: &Element) -> bool {
    p.sides.iter().all(|s| s.away.x.abs() < 1e-9) || Chamfer::of(p, wood).is_some()
}

/// Whether it is the same blank elsewhere, neither resized nor turned.
fn displaced(was: &Element, is: &Element) -> bool {
    let same = |a: DVec3, b: DVec3| a.distance(b) <= 1e-8;
    was.kind == is.kind && same(was.frame.x(), is.frame.x()) && same(was.frame.y(), is.frame.y())
}

/// Where an axis comes into a timber, along its length: the point somebody gave can lie in front of the wood. One that
/// misses the timber has the place where it passes beside or beyond it.
fn entry(wood: &Element, start: DVec3, way: DVec3, from: f64) -> f64 {
    let Some(section) = wood.section() else {
        return start.x;
    };
    let size = DVec3::new(wood.length(), section.width(), section.height());
    let [x, y, z] = [0, 1, 2].map(|i| {
        let (p, d, size) = (start[i], way[i], size[i]);
        if d.abs() > 1e-9 {
            let (a, b) = (-p / d, (size - p) / d);
            [a.min(b), a.max(b)]
        } else if (-PLAY..=size + PLAY).contains(&p) {
            [f64::NEG_INFINITY, f64::INFINITY]
        } else {
            [f64::INFINITY, f64::NEG_INFINITY]
        }
    });
    let beside = y[0].max(z[0]).max(from);
    let into = beside.max(x[0]);
    let meets = into <= y[1].min(z[1]).min(x[1]);
    let at = if meets { into } else { beside };
    start.x + if at.is_finite() { way.x * at } else { 0. }
}

/// Retain the distance to the chosen stop. A groove instead stays in
/// the building, with a second cheek where the stop used to be.
pub fn placed(
    joint: &Joint,
    was: &Element,
    target: ElementId,
    is: &Element,
    end: End,
    place: &Place,
) -> Option<Joint> {
    let mut next = joint.clone();
    next.params = joint.params.remapped(&|_| target);
    let dx = if end == End::End {
        is.length() - was.length()
    } else {
        0.
    };
    match &mut next.params {
        JointParams::Recess(p) => {
            let [y, z] = p.beside(was, is).unwrap_or_default();
            let x = if matches!(place, Place::Park(_)) {
                is.frame.point_to_local(was.frame.origin()).x
            } else if matches!(place, Place::Free(_) | Place::Wait) {
                let closed = p.up_to(was, end);
                if closed.sides.len() == p.sides.len() {
                    return None;
                }
                *p = closed;
                // Only what refers to a line waits for a piece that holds it all.
                let waits = matches!(place, Place::Wait);
                next.bound = waits.then_some(Binding::Single { to: Stop::Free });
                is.frame.point_to_local(was.frame.origin()).x
            } else {
                dx
            };
            *p = p.shifted(DVec3::new(x, y.unwrap_or_default(), z.unwrap_or_default()));
        }
        // A timber that was only displaced takes its cut along.
        JointParams::PlaneCut(p) if matches!(place, Place::Station(_)) && !displaced(was, is) => {
            let (a, b) = (&was.frame, &is.frame);
            let local = |v| b.point_to_local(a.point_to_world(v));
            p.point = local(p.point);
            p.keep = local(p.keep);
            p.normal = b.vector_to_local(a.vector_to_world(p.normal));
        }
        JointParams::PlaneCut(p) => {
            p.point += DVec3::X * dx;
            p.keep += DVec3::X * dx;
        }
        _ => {}
    }
    Some(next)
}

impl Line<'_> {
    fn mark(&self, i: usize, end: End) -> Stop {
        use Side::{After, Before};
        let side = if end == End::Start { After } else { Before };
        match self.stop(i, end) {
            Some(Owner::Outside) if end == End::Start => Stop::LineStart,
            Some(Owner::Outside) => Stop::LineEnd,
            Some(Owner::Feature(key)) => {
                if let Some(name) = key.strip_prefix('w').and_then(|k| k.split('/').nth(1)) {
                    let name = name.into();
                    return Stop::Joint { name, side };
                }
                let Some(number) = key.get(1..).and_then(|n| n.parse().ok()) else {
                    return Stop::Free;
                };
                match key.chars().next() {
                    Some('o') => Stop::Opening { number, side },
                    Some('d') => Stop::Dormer { number, side },
                    Some('g') => Stop::Girder { number, side },
                    _ => Stop::Free,
                }
            }
            None => Stop::Free,
        }
    }
    pub fn binding(
        &self,
        i: usize,
        joint: &Joint,
        model: &Model,
        named: Option<End>,
    ) -> Option<Binding> {
        let mut to = Stop::Free;
        if let JointParams::Recess(p) = &joint.params {
            let wood = model.element(p.element)?;
            if through(p, wood) {
                return Some(self.pair(i));
            }
            if reference(&joint.params, model).is_some() {
                return None;
            }
            if let Some(end) = named.or_else(|| p.end(wood)) {
                to = self.mark(i, end);
            }
            // On an undivided slope the older roof words already name the wall, ridge and break, but no dormer.
            if self.rafter
                && self.pieces.len() == 1
                && matches!(to, Stop::Free | Stop::LineStart | Stop::LineEnd)
                && matches!(joint.bound, Some(Binding::Roof(_)))
            {
                return None;
            }
        }
        Some(Binding::Single { to })
    }

    pub fn pair(&self, i: usize) -> Binding {
        Binding::Edge {
            to: self.mark(i, End::Start),
            far: self.mark(i, End::End),
        }
    }
    fn locate(&self, stop: &Stop, end: End) -> Option<usize> {
        (*stop != Stop::Free).then_some(())?;
        let mut places = (0..self.pieces.len()).filter(|&i| self.mark(i, end) == *stop);
        let i = places.next()?;
        places.next().is_none().then_some(i)
    }
    pub fn missing(&self, bound: &Binding) -> bool {
        let gone = |s: &Stop, e| *s != Stop::Free && self.locate(s, e).is_none();
        match bound {
            Binding::Edge { to, far } => gone(to, End::Start) || gone(far, End::End),
            Binding::Single { to } => gone(to, to.end()),
            Binding::Roof(_) => false,
        }
    }

    /// Keep the actual limits, not the clipped reach on the current piece.
    /// A limit may lie beyond an opening, even across a save and reload.
    pub fn carry(
        &self,
        joint: &Joint,
        index: usize,
        new: &Line<'_>,
        change: Option<bool>,
        roof: impl FnOnce() -> Option<[DVec2; 3]>,
    ) -> Option<(usize, Joint, Option<EdgeNote>)> {
        // An older bore already has an anchor but no line binding to borrow.
        if joint.bound.is_none() {
            return self.single(joint, index, new, change, roof);
        }
        let same = |i: usize| {
            let (a, b) = (self.pieces.get(i)?.timber, new.pieces.get(i)?.timber);
            Some(a.frame == b.frame && a.kind == b.kind && self.pair(i) == new.pair(i))
        };
        if self.pieces.len() == new.pieces.len()
            && (0..self.pieces.len()).all(|i| same(i) == Some(true))
            && !self.missing(joint.bound.as_ref()?)
        {
            return Some((index, joint.clone(), None));
        }
        let mut next = joint.clone();
        let was = self.pieces.get(index)?.timber;
        let Binding::Edge { to, far } = next.bound.as_mut()? else {
            return self.single(joint, index, new, change, roof);
        };
        let JointParams::Recess(p) = &mut next.params else {
            return None;
        };
        let axis = was.frame.x();
        let frame = &new.pieces.first()?.timber.frame;
        let along = frame.x();
        let plan = along.truncate();
        let mut freed = false;
        let mut limit = |stop: &mut Stop, end: End, x: f64| {
            let old = station(was, End::Start, axis) + x;
            if let Some(i) = self.locate(stop, end)
                && let Some(Place::Here(j) | Place::Station(j)) =
                    self.place(i, end, None, new, change.is_some())
            {
                *stop = new.mark(j, end);
                let offset = old - station(self.pieces.get(i)?.timber, end, axis);
                return Some(station(new.pieces.get(j)?.timber, end, along) + offset);
            }
            freed |= *stop != Stop::Free;
            *stop = Stop::Free;
            if change == Some(true)
                && let Some(piece) = new.pieces.get(index)
            {
                return Some(station(piece.timber, End::Start, along) + x);
            }
            if plan.length_squared() < 1e-12 {
                return Some(station(was, End::Start, along) + x);
            }
            let delta = (was.frame.origin() + axis * x - frame.origin()).truncate();
            Some(frame.origin().dot(along) + delta.dot(plan) / plan.length_squared())
        };
        let [left, right] = limits(p, was.length());
        let a = limit(to, End::Start, left)?;
        let b = limit(far, End::End, right)?;
        let holds = |q: &Piece<'_>| {
            station(q.timber, End::End, along) > a + PLAY
                && station(q.timber, End::Start, along) < b - PLAY
        };
        let i = new.pieces.iter().position(holds).unwrap_or_default();
        let is = new.pieces.get(i)?.timber;
        let from = station(is, End::Start, along);
        let until = from + is.length();
        let partial = a < from - PLAY || b > until + PLAY;
        let free = *to == Stop::Free && *far == Stop::Free;
        let empty = b <= a || a >= until || b <= from || (partial && free);
        let note = match (empty, freed, partial) {
            (true, _, _) if !waits(joint, p, was.length()) && p.reach(was).is_some() => {
                Some(EdgeNote::Off)
            }
            (_, true, _) => Some(EdgeNote::Freed),
            (_, _, true) if left >= -PLAY && right <= was.length() + PLAY => Some(EdgeNote::Part),
            _ => None,
        };
        let [y, z] = p.beside(was, is).unwrap_or_default();
        *p = p.shifted(DVec3::new(0., y.unwrap_or_default(), z.unwrap_or_default()));
        p.sides.retain(|s| s.away.x.abs() < 1e-9);
        for (x, at, away) in [(a, from, DVec3::X), (b, until, DVec3::NEG_X)] {
            if (x - at).abs() > 1e-8 {
                let point = DVec3::X * (x - from);
                p.sides.push(RecessSide { point, away });
            }
        }
        if p.sides.len() == 1 {
            p.sides.push(*p.sides.first()?);
        }
        Some((i, next, note))
    }
}

impl Stop {
    /// The end of a piece at which it lies.
    pub fn end(&self) -> End {
        use Side::Before;
        match self {
            Self::LineEnd
            | Self::Opening { side: Before, .. }
            | Self::Dormer { side: Before, .. }
            | Self::Girder { side: Before, .. }
            | Self::Joint { side: Before, .. } => End::End,
            _ => End::Start,
        }
    }
}

impl Joint {
    /// Whether a replacement timber covers the work at its old station.
    /// Plane and end cuts have no such span; their stop alone decides.
    pub fn fits_on(&self, was: &Element, new: &Element) -> bool {
        let Some((_, from, to)) = self.span(was) else {
            return true;
        };
        let offset = new.frame.point_to_local(was.frame.origin()).x;
        from + offset >= -PLAY && to + offset <= new.length() + PLAY
    }

    /// Local X to keep, and the interval which must fit on a single timber.
    fn span(&self, wood: &Element) -> Option<(f64, f64, f64)> {
        match &self.params {
            JointParams::Recess(p) => {
                let (a, b) = p.whole_reach(wood)?;
                Some((a, a, b))
            }
            JointParams::Drilling(bore) => {
                let (start, way) = bore.anchor.as_ref()?.axis(wood);
                let from = bore.depth.map_or(f64::NEG_INFINITY, |_| 0.);
                // The mouth can lie on the end face. The solid clips the circle.
                let x = entry(wood, start, way, from);
                Some((x, x, x))
            }
            JointParams::Fastener(row) => {
                let a = row.axes;
                let seat = |i: u32, j: u32| {
                    let by = a.step * f64::from(i) + a.row_step * f64::from(j);
                    entry(wood, a.start + by, a.direction, f64::NEG_INFINITY)
                };
                let x = seat(0, 0);
                // Layout clips a bore row on every timber it crosses. A screw row needs
                // one piece large enough for all its seats.
                if row.parts.kind == crate::FastenerKind::Bore {
                    return Some((x, x, x));
                }
                // As with a bore the axis counts: the solid clips the hole at the end.
                let (i, j) = (a.count.saturating_sub(1), a.rows.saturating_sub(1));
                let ends = [x, seat(i, 0), seat(0, j), seat(i, j)];
                let (low, high) = (f64::min, f64::max);
                Some((
                    x,
                    ends.into_iter().fold(x, low),
                    ends.into_iter().fold(x, high),
                ))
            }
            _ => None,
        }
    }

    /// Whether it cuts nothing until its piece is long enough again.
    pub fn rests(&self, model: &Model) -> bool {
        let groove = || match &self.params {
            JointParams::Recess(p) => Some(waits(self, p, model.element(p.element)?.length())),
            _ => None,
        };
        self.waiting(model) || groove().unwrap_or_default()
    }

    /// What to say of screws or a bore that wait.
    pub fn waits(&self, model: &Model) -> Option<crate::IssueKind> {
        let waits = |off, of| Some(crate::IssueKind::Waits { off, of });
        let row = match &self.params {
            JointParams::Fastener(row) if self.waiting(model) => row.axes.lines(),
            JointParams::Drilling(_) if self.waiting(model) => return waits("1".to_owned(), 1),
            _ => return None,
        };
        let wood = model.element(self.carrier()?)?;
        let on = -PLAY..=wood.length() + PLAY;
        let at = |l: &crate::spans::Line| entry(wood, l.origin, l.direction, f64::NEG_INFINITY);
        let off = (1_u32..).zip(&row).filter(|(_, l)| !on.contains(&at(l)));
        let off: Vec<String> = off.map(|(n, _)| n.to_string()).collect();
        let more = if off.len() > 10 { ", …" } else { "" };
        waits(off.get(..10).unwrap_or(&off).join(", ") + more, row.len())
    }

    pub(crate) fn waiting(&self, model: &Model) -> bool {
        if !matches!(self.bound, Some(Binding::Single { .. }))
            || matches!(&self.params, JointParams::Fastener(p) if p.parts.kind == crate::FastenerKind::Bore)
        {
            return false;
        }
        self.carrier()
            .and_then(|id| model.element(id))
            .is_some_and(|wood| {
                self.span(wood)
                    .is_some_and(|(_, a, b)| a < -PLAY || b > wood.length() + PLAY)
            })
    }
}

/// Project the station on the centre line, not on the underside of a sloping timber.
fn centre(wood: &Element, x: f64, height: f64) -> Option<DVec2> {
    let section = wood.section()?;
    let p = DVec3::new(x, section.width() / 2., section.height() * height);
    Some(wood.frame.point_to_world(p).truncate())
}

impl Line<'_> {
    fn single(
        &self,
        joint: &Joint,
        index: usize,
        new: &Line<'_>,
        change: Option<bool>,
        roof: impl FnOnce() -> Option<[DVec2; 3]>,
    ) -> Option<(usize, Joint, Option<EdgeNote>)> {
        let was = self.pieces.get(index)?.timber;
        let (x, a, b) = joint.span(was)?;
        let to = match joint.bound.as_ref() {
            None if matches!(joint.params, JointParams::Drilling(_)) => Stop::Free,
            Some(Binding::Single { to }) => to.clone(),
            // Older drawings can still carry the notch on the bottom
            // piece, beyond the gap. A named ridge is not that gap.
            Some(Binding::Roof(r)) if r.to == crate::bound::BoundTo::Ridge && a > was.length() => {
                Stop::LineEnd
            }
            Some(Binding::Roof(r)) => r.to.end().map_or(Stop::Free, |end| self.mark(index, end)),
            _ => return None,
        };
        let end = to.end();
        let follow = || {
            let i = self.locate(&to, end)?;
            let (Place::Here(j) | Place::Station(j)) =
                self.place(i, end, None, new, change.is_some())?
            else {
                return None;
            };
            let old = self.pieces.get(i)?.timber;
            let is = new.pieces.get(j)?.timber;
            let dx = station(was, End::Start, was.frame.x()) - station(old, end, was.frame.x());
            Some((new.mark(j, end), station(is, end, is.frame.x()) + dx))
        };
        let tied = follow();
        // On a timber reversed by hand the local end faces the opposite way to the recipe.
        // Keep the place in plan, even when neither of the new pieces covers it.
        let reversed = was.frame.x().dot(self.pieces.get(index)?.blank.frame.x()) < 0.;
        let height = match &joint.params {
            JointParams::Recess(p) if crate::bound::opens_upwards(p, was) => 1.,
            JointParams::Recess(_) => 0.,
            _ => 0.5,
        };
        let mut here = centre(was, x, height)?;
        let mut at = x;
        if change == Some(false)
            && tied.is_none()
            && crate::ends::is_sloping(was)
            && self.rafter
            // Beyond a shortened head the last timber no longer tells us where the ridge is.
            && (self.pieces.len() > 1 || x <= was.length() + PLAY)
            && let Some([wall, old, ridge]) = roof()
        {
            let axis = was.frame.x().truncate();
            let last = match joint.params {
                JointParams::Recess(_) => b,
                _ => x,
            };
            let far = centre(was, last, height)?;
            if (old - far).dot(axis).abs() < (here - wall).dot(axis).abs() {
                here = far + (ridge - old);
                at = last;
            }
        }
        let offset = |i: usize| {
            let wood = new.pieces.get(i)?.timber;
            if let Some((_, at)) = &tied
                && !reversed
            {
                return Some(at - station(wood, End::Start, wood.frame.x()));
            }
            if change == Some(true) {
                let same = new.pieces.get(index)?.timber;
                return Some((same.frame.origin() - wood.frame.origin()).dot(wood.frame.x()));
            }
            let along = wood.frame.x().truncate();
            if along.length_squared() < 1e-12 {
                let axis = wood.frame.x();
                return Some(station(was, End::Start, axis) - station(wood, End::Start, axis));
            }
            Some((here - centre(wood, at, height)?).dot(along) / along.length_squared())
        };
        let fits = |(i, p): (usize, &Piece<'_>)| {
            let d = offset(i)?;
            (a + d >= -PLAY && b + d <= p.timber.length() + PLAY).then_some(i)
        };
        let found = new.pieces.iter().enumerate().find_map(fits);
        let i = found.unwrap_or(index.min(new.pieces.len().checked_sub(1)?));
        // Fit already reports a missing bore or screw.
        let note = if matches!(joint.params, JointParams::Recess(_))
            && found.is_none()
            && a >= -PLAY
            && b <= was.length() + PLAY
        {
            Some(EdgeNote::Off)
        } else if tied.is_none() && to != Stop::Free {
            Some(EdgeNote::Freed)
        } else {
            None
        };
        let d = offset(i)?;
        let mut next = joint.clone();
        let to = tied.map_or(Stop::Free, |(to, _)| to);
        next.bound = Some(Binding::Single { to: to.clone() });
        match &mut next.params {
            JointParams::Recess(p) => {
                let is = new.pieces.get(i)?.timber;
                if new.rafter
                    && new.pieces.len() == 1
                    && matches!(to, Stop::Free | Stop::LineStart | Stop::LineEnd)
                    && crate::ends::is_sloping(is)
                    && found.is_some()
                {
                    use crate::bound::{Bound, BoundTo};
                    let is_named = to != Stop::Free;
                    let to = if is_named {
                        to.end().into()
                    } else {
                        BoundTo::Place
                    };
                    next.bound = Some(Binding::Roof(Bound {
                        to,
                        lie: None,
                        is_named,
                    }));
                }
                let [y, z] = p.beside(was, is).unwrap_or_default();
                *p = p.shifted(DVec3::new(d, y.unwrap_or_default(), z.unwrap_or_default()));
            }
            JointParams::Drilling(p) => {
                let anchor = p.anchor.as_mut()?;
                let to = anchor.station(was) + d;
                // Keep the original end and mouth if that end is still there.
                if (anchor.station(new.pieces.get(i)?.timber) - to).abs() > 1e-6 {
                    anchor.set_station(to);
                }
            }
            JointParams::Fastener(row) => row.axes.start.x += d,
            _ => return None,
        }
        Some((i, next, note))
    }
}

pub enum EdgeNote {
    Freed,
    Off,
    Part,
}

fn limits(p: &crate::Recess, length: f64) -> [f64; 2] {
    let cap = |sign: f64| {
        let sides = p.sides.iter().filter(|s| s.away.x * sign > 0.5);
        sides.map(|s| sign * s.point.x).reduce(f64::max)
    };
    [cap(1.).unwrap_or_default(), -cap(-1.).unwrap_or(-length)]
}

pub(crate) fn waits(j: &Joint, p: &crate::Recess, length: f64) -> bool {
    let Some(Binding::Edge { to, far }) = &j.bound else {
        return false;
    };
    let [a, b] = limits(p, length);
    *to == Stop::Free && *far == Stop::Free && (a < -PLAY || b > length + PLAY)
}

/// Same outline translated or turned, not resized.
pub fn rigid(a: &[DVec2], b: &[DVec2]) -> bool {
    let ([x, y, ..], [u, v, ..]) = (a, b) else {
        return false;
    };
    let (d, e) = (*y - *x, *v - *u);
    let turn = DVec2::new(d.dot(e), d.perp_dot(e)).normalize_or_zero();
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(p, q)| turn.rotate(*p - *x).distance(*q - *u) < 1e-6)
}
