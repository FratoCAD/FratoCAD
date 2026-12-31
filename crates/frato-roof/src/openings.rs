//! Openings for windows, chimneys and dormers. The rafters in the way end at headers, and those reach from one
//! rafter that runs through to the next. Specification: `docs/specs/roof.md`, section 6.

use frato_geom::{DVec2, DVec3, Frame, Plane};
use serde::{Deserialize, Serialize};

use crate::dormers::{Dormer, DormerKind, DormerShape};
use crate::error::{Gap, Hand, Note, Result, RoofError};
use crate::framing::{CutReason, End, OpeningPart, Role, What};
use crate::roof::{LineKind, Roof, Surface, inside};
use crate::rules::FramingRules;
use crate::spread::eaves_direction;
use crate::stick::{Link, Outline, Plan, Stick, StickCut, clip, passes, polygon_area};
use crate::timbers::{Builder, Rafter, Under};

/// More openings than this in one roof are refused, dormers among them.
pub const MAX_OPENINGS: usize = 100;
const SIZES: std::ops::RangeInclusive<f64> = 50.0..=10_000.0;
const MAX_CLEAR: f64 = 1_000.0;
/// A rafter that reaches less than this into an opening touches it only.
pub(crate) const TOUCH: f64 = 0.5;

/// A window or a chimney in a roof surface. It lies with the eaves of that surface.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Opening {
    /// Its number in the roof.
    pub id: u32,
    pub kind: OpeningKind,
    /// Seen from above; for a window the middle on the roof surface.
    pub middle: DVec2,
    /// Along the eaves.
    pub width: f64,
    /// Up the slope: that of a window is measured on the roof surface, that of a chimney is level.
    pub length: f64,
    /// Timbers stay away from it by this much.
    pub clear: f64,
    /// Typed for energy advice, W/(m²K).
    #[serde(
        default,
        deserialize_with = "frato_geom::or_unfit",
        skip_serializing_if = "Option::is_none"
    )]
    pub u_value: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpeningKind {
    /// Goes through the roof square to its surface.
    Window,
    /// Goes through the roof upright.
    Chimney,
}

impl Opening {
    /// The corners of a window on the roof surface, those of its lower edge first; none if it lies beside the roof.
    pub fn corners(&self, roof: &Roof) -> Option<[DVec3; 4]> {
        let mut surfaces = roof.surfaces.iter();
        let surface = surfaces.find(|surface| inside(&surface.polygon, self.middle))?;
        let middle = self.middle.extend(surface.height_at(self.middle));
        let aside = (eaves_direction(surface) * self.width / 2.0).extend(0.0);
        let level = surface.uphill * surface.pitch.cos();
        let up = level.extend(surface.pitch.sin()) * self.length / 2.0;
        Some([
            middle - up - aside,
            middle - up + aside,
            middle + up + aside,
            middle + up - aside,
        ])
    }
}

/// What an opening takes from a surface. Places along the eaves are `eaves . p`, those up the slope
/// `uphill . p`, both on the roof surface unless something else is said.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Hole {
    pub id: Gap,
    pub surface: usize,
    /// Between the timbers beside it, along the eaves.
    pub sides: (f64, f64),
    /// Between the headers.
    pub clear: (f64, f64),
    /// The outer faces of the headers.
    pub outer: (f64, f64),
    /// Seen from above, with the headers down to their lowest edges.
    whole: (f64, f64),
    /// What a purlin under the rafters must leave free.
    below: (f64, f64),
    /// What comes through it stands upright, and the layers keep clear of that.
    upright: bool,
    /// Its front is upright, and its rafters have places of their own.
    pub dormer: Option<(Dormer, DormerShape)>,
    /// What it needs along the eaves: a dormer with the rafters under its cheeks and what is on their outside.
    pub room: (f64, f64),
}

fn overlap(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.1.min(b.1) - a.0.max(b.0)
}

/// The directions of a surface.
#[derive(Clone, Copy)]
struct Slope<'a> {
    surface: &'a Surface,
    /// Level along the eaves, and level up the slope.
    eaves: DVec2,
    uphill: DVec2,
    /// Up the slope, as the rafters run.
    x: DVec3,
    normal: DVec3,
    cos: f64,
}

/// An end beside an opening. Whatever is beyond the plane goes.
pub(crate) fn square(point: DVec3, normal: DVec3, end: End) -> Result<StickCut> {
    Ok(StickCut {
        plane: Plane::new(point, normal)?,
        end,
        link: Link::None,
        reason: CutReason::Opening,
    })
}

impl<'a> Slope<'a> {
    fn of(roof: &'a Roof, surface: usize) -> Result<Self> {
        let surface = roof.surfaces.get(surface).ok_or(RoofError::Unsolved)?;
        let (sin, cos) = surface.pitch.sin_cos();
        Ok(Self {
            surface,
            eaves: eaves_direction(surface),
            uphill: surface.uphill,
            x: (surface.uphill * cos).extend(sin),
            normal: surface.normal(),
            cos,
        })
    }

    /// The point of the surface at a place along the eaves and one up the slope.
    fn point(&self, along: f64, up: f64) -> DVec3 {
        let point = self.eaves * along + self.uphill * up;
        point.extend(self.surface.height_at(point))
    }
}

/// The holes of all openings, each in one surface.
pub(crate) fn holes(
    roof: &Roof,
    rules: &FramingRules,
    openings: &[Opening],
    dormers: &[Dormer],
) -> Result<Vec<Hole>> {
    if openings.len() + dormers.len() > MAX_OPENINGS {
        return Err(RoofError::TooManyOpenings(MAX_OPENINGS));
    }
    let openings = openings.iter().map(|opening| hole(roof, rules, opening));
    let dormers = dormers
        .iter()
        .map(|dormer| dormer_hole(roof, rules, dormer));
    let holes = openings.chain(dormers).collect::<Result<Vec<Hole>>>()?;
    // What is on the cheeks of a dormer may reach further than the rafters under them.
    for (index, hole) in holes.iter().enumerate() {
        for other in holes.iter().skip(index + 1) {
            hole.check_beside(other, rules)?;
        }
        let mut others = holes.iter().skip(index + 1);
        let has_dormer = |other: &Hole| hole.dormer.is_some() || other.dormer.is_some();
        let meets = |other: &&Hole| {
            has_dormer(other)
                && overlap(hole.reach_up(), other.reach_up()) >= TOUCH
                && hole.surface == other.surface
                && overlap(hole.room, other.room) >= TOUCH
        };
        if let Some(other) = others.find(meets) {
            return Err(hole.meets(other));
        }
    }
    Ok(holes)
}

/// How far the headers above an opening reach up the slope, seen from above: their upper edges, and their
/// lower ones from there.
fn header_above(rules: &FramingRules, pitch: f64) -> (f64, f64) {
    let (sin, cos) = pitch.sin_cos();
    let count = if rules.double_headers { 2.0 } else { 1.0 };
    let thick = count * rules.rafter.width * cos;
    (thick, rules.rafter.height * sin)
}

fn dormer_hole(roof: &Roof, rules: &FramingRules, dormer: &Dormer) -> Result<Hole> {
    let (surface, shape) = dormer.on(roof, rules)?;
    let (thick, lean) = header_above(rules, shape.slope);
    let front = shape.uphill.dot(dormer.place);
    let (inner, top) = (front + dormer.studs, front + shape.opening);
    let middle = shape.right.dot(dormer.place);
    let half = dormer.width / 2.0 - dormer.studs;
    // It may touch what is beside it.
    let reach = dormer.reach(rules, 0.0) - TOUCH;
    let hole = Hole {
        id: dormer.gap(),
        surface,
        sides: (middle - half, middle + half),
        clear: (inner, top),
        outer: (front, top + thick),
        whole: (front, top + thick + lean),
        below: (inner, top + lean),
        upright: true,
        dormer: Some((*dormer, shape)),
        room: (middle - reach, middle + reach),
    };
    hole.check_verge(roof, middle, dormer.reach(rules, 1.0))?;
    hole.check(roof, hole.room)?;
    Ok(hole)
}

fn hole(roof: &Roof, rules: &FramingRules, opening: &Opening) -> Result<Hole> {
    let Opening {
        id,
        middle,
        width,
        length,
        clear,
        ..
    } = *opening;
    if ![width, length].iter().all(|size| SIZES.contains(size))
        || !(0.0..=MAX_CLEAR).contains(&clear)
        || !middle.is_finite()
    {
        return Err(RoofError::OpeningSize { opening: id });
    }
    let mut surfaces = roof.surfaces.iter().enumerate();
    let found = surfaces.find(|(_, surface)| inside(&surface.polygon, middle));
    let Some((surface, slope)) = found else {
        let opening = Gap::Opening(id);
        return Err(RoofError::OpeningOutside { opening });
    };
    let cos = slope.pitch.cos();
    let (thick, lean) = header_above(rules, slope.pitch);
    let at = slope.uphill.dot(middle);
    let (clear_at, below) = match opening.kind {
        OpeningKind::Window => {
            let half = (length / 2.0 + clear) * cos;
            let free = (at - half, at + half);
            (free, (free.0 + lean, free.1 + lean))
        }
        // The lower edge of the header below the chimney comes nearest to it.
        OpeningKind::Chimney => {
            let half = length / 2.0 + clear;
            ((at - half - lean, at + half), (at - half, at + half))
        }
    };
    let outer = (clear_at.0 - thick, clear_at.1 + thick);
    let (place, half) = (eaves_direction(slope).dot(middle), width / 2.0 + clear);
    let hole = Hole {
        id: Gap::Opening(id),
        surface,
        sides: (place - half, place + half),
        clear: clear_at,
        outer,
        whole: (outer.0, outer.1 + lean),
        below,
        upright: opening.kind == OpeningKind::Chimney,
        dormer: None,
        room: (place - half, place + half),
    };
    hole.check(roof, hole.room)?;
    Ok(hole)
}

impl Hole {
    /// Two dormers beside each other need room for both, from middle to middle.
    fn check_beside(&self, other: &Self, rules: &FramingRules) -> Result<()> {
        let (Some((own, _)), Some((next, _))) = (&self.dormer, &other.dormer) else {
            return Ok(());
        };
        let middle = |hole: &Self| (hole.sides.0 + hole.sides.1) / 2.0;
        let least = own.reach_with_layers(rules) + next.reach_with_layers(rules);
        let is_beside = self.surface == other.surface
            && overlap(self.reach_up(), other.reach_up()) >= TOUCH
            && (middle(self) - middle(other)).abs() < least - TOUCH;
        if is_beside {
            return Err(RoofError::DormersMeet {
                first: own.id.min(next.id),
                second: own.id.max(next.id),
                least,
            });
        }
        Ok(())
    }

    /// A chimney or dormer keeps its footprint clear down to the ties.
    /// A window takes only the depth of the rafters, square to the slope.
    /// Its headers and trimmers are checked separately as finished timbers.
    pub(crate) fn blocks_tie(
        &self,
        roof: &Roof,
        depth: f64,
        boards: &[Stick],
        plans: &[Plan],
    ) -> Result<bool> {
        if !self.upright && self.dormer.is_none() {
            let slope = Slope::of(roof, self.surface)?;
            let side = slope.eaves.extend(0.0);
            let low = slope.point(self.sides.0, self.clear.0) - slope.normal * depth;
            let high = slope.point(self.sides.1, self.clear.1);
            let mut cuts = Vec::new();
            for axis in [side, slope.x, slope.normal] {
                cuts.push(square(low + axis * 1e-5, -axis, End::Start)?);
                cuts.push(square(high - axis * 1e-5, axis, End::End)?);
            }
            return Ok(boards.iter().any(|board| {
                let mut inside = board.clone();
                inside.cuts.extend_from_slice(&cuts);
                inside.range().is_some()
            }));
        }
        let span = if let Some((dormer, shape)) = &self.dormer {
            let at = shape.right.dot(dormer.place);
            (at - dormer.width / 2.0, at + dormer.width / 2.0)
        } else {
            self.sides
        };
        let space = Plan::new(self.outline(roof, span, self.below));
        Ok(plans.iter().any(|plan| plan.shared(&space).is_some()))
    }

    fn outline(&self, roof: &Roof, along: (f64, f64), up: (f64, f64)) -> Outline {
        let Some(surface) = roof.surfaces.get(self.surface) else {
            return Vec::new();
        };
        let (eaves, uphill) = (eaves_direction(surface), surface.uphill);
        let corners = [
            (along.0, up.0),
            (along.1, up.0),
            (along.1, up.1),
            (along.0, up.1),
        ];
        corners
            .map(|(place, height)| eaves * place + uphill * height)
            .to_vec()
    }

    /// From where to where it goes up the slope in the layers, seen from above at the upper edge of the
    /// rafters, and whether it is upright there or square to the roof.
    pub fn in_layers(&self) -> [(f64, bool); 2] {
        match &self.dormer {
            Some(_) => [(self.clear.0, true), (self.clear.1, false)],
            None if self.upright => [(self.below.0, true), (self.below.1, true)],
            None => [(self.clear.0, false), (self.clear.1, false)],
        }
    }

    /// What it takes with its headers, seen from above.
    pub fn place(&self, roof: &Roof) -> Outline {
        self.footprint(roof, self.room)
    }

    /// From where to where it reaches up the slope: with its headers, and with the roof of a dormer behind them.
    fn reach_up(&self) -> (f64, f64) {
        let top = self.dormer.as_ref().map(|(_, shape)| shape.top);
        let top = top.map_or(self.whole.1, |top| self.whole.0 + top);
        (self.whole.0, top.max(self.whole.1))
    }

    /// With its headers, which reach along the eaves as given. Behind a dormer with a ridge it narrows to the tip
    /// of its roof.
    fn footprint(&self, roof: &Roof, along: (f64, f64)) -> Outline {
        let mut outline = self.outline(roof, along, self.whole);
        if let Some((dormer, shape)) = &self.dormer
            && dormer.kind != DormerKind::Shed
        {
            let up = (self.whole.0, self.whole.1.max(self.whole.0 + shape.depth));
            outline = self.outline(roof, along, up);
            if shape.top > up.1 - up.0 {
                outline.insert(3, dormer.place + shape.uphill * shape.top);
            }
        }
        outline
    }

    /// Beside a dormer there is room up to the verge: `reach` from its middle, with the rafter there.
    fn check_verge(&self, roof: &Roof, middle: f64, reach: f64) -> Result<()> {
        let (Some((dormer, shape)), wide) = (&self.dormer, reach - TOUCH) else {
            return Ok(());
        };
        let outline = self.outline(roof, (middle - wide, middle + wide), self.whole);
        let verges = roof.lines.iter().filter(|line| {
            let own = [Some(line.surface), line.other].contains(&Some(self.surface));
            own && line.kind == LineKind::Verge
        });
        for verge in verges {
            let (from, to) = (verge.start.truncate(), verge.end.truncate());
            let way = to - from;
            let climb = shape.uphill.dot(way);
            if climb.abs() < TOUCH || !passes(&outline, from, to) {
                continue;
            }
            // A slanting verge may come nearer further up.
            let [front, top] = [self.whole.0, self.whole.1].map(|up| {
                let place = from + way * ((up - shape.uphill.dot(from)) / climb);
                shape.right.dot(place) - middle
            });
            let nearer = ((front - top) * front.signum()).max(0.0);
            return Err(RoofError::DormerAtVerge {
                dormer: dormer.id,
                least: reach + nearer,
            });
        }
        Ok(())
    }

    /// With its headers, which reach along the eaves as given, it lies in one surface.
    fn check(&self, roof: &Roof, along: (f64, f64)) -> Result<()> {
        let outline = self.footprint(roof, along);
        let own = |surface: Option<usize>| surface == Some(self.surface);
        let crossed = roof.lines.iter().filter(|line| {
            (own(Some(line.surface)) || own(line.other))
                && passes(&outline, line.start.truncate(), line.end.truncate())
        });
        let mut leaves = false;
        for line in crossed {
            leaves = true;
            if let Some((dormer, shape)) = &self.dormer
                && matches!(line.kind, LineKind::Ridge | LineKind::TopEdge)
            {
                let ridge = [line.start, line.end].map(|end| shape.uphill.dot(end.truncate()));
                let by = self.reach_up().1 - ridge[0].min(ridge[1]);
                let dormer_id = dormer.id;
                return Err(if dormer.kind == DormerKind::Shed {
                    RoofError::DormerOverRidge {
                        dormer: dormer_id,
                        by,
                    }
                } else {
                    RoofError::DormerRoofOverRidge {
                        dormer: dormer_id,
                        by,
                    }
                });
            }
        }
        if leaves {
            return Err(RoofError::OpeningOutside { opening: self.id });
        }
        Ok(())
    }

    /// Whether both take a part of the same height in one surface.
    fn lies_beside(&self, other: &Self) -> bool {
        self.id != other.id
            && self.surface == other.surface
            && overlap(self.whole, other.whole) >= TOUCH
    }

    fn meets(&self, other: &Self) -> RoofError {
        RoofError::meeting(self.id, other.id)
    }
}

/// A rafter next to an opening.
#[derive(Debug, Clone, Copy)]
struct Beside {
    /// Its place in the list of rafters.
    rafter: usize,
    /// From it to the opening.
    gap: f64,
}

impl Builder<'_> {
    /// The middle of a rafter, along the eaves of its surface.
    pub fn place_of(&self, rafter: &Rafter) -> Result<f64> {
        let eaves = eaves_direction(self.surface(rafter.surface)?);
        let corner = self.stick(rafter.stick)?.frame.origin().truncate();
        Ok(eaves.dot(corner) - self.rules.rafter.width / 2.0)
    }

    fn strip_of(&self, rafter: &Rafter) -> Result<(f64, f64)> {
        let (at, half) = (self.place_of(rafter)?, self.rules.rafter.width / 2.0);
        Ok((at - half, at + half))
    }

    /// Which share of the stretch between two places up the slope a rafter fills with wood.
    fn fills(&self, rafter: &Rafter, stretch: (f64, f64)) -> Result<f64> {
        let up = self.surface(rafter.surface)?.uphill;
        let outline = self.stick(rafter.stick)?.plan().outline;
        let outline = clip(&outline, up * stretch.0, -up);
        let outline = clip(&outline, up * stretch.1, up);
        let whole = self.rules.rafter.width * (stretch.1 - stretch.0);
        Ok(polygon_area(&outline) / whole)
    }

    /// The nearest rafter beside an opening that is not cut by it.
    fn beside(&self, hole: &Hole, hand: Hand) -> Result<Option<Beside>> {
        let mut nearest: Option<Beside> = None;
        for (index, rafter) in self.rafters.iter().enumerate() {
            if rafter.surface != hole.surface {
                continue;
            }
            let strip = self.strip_of(rafter)?;
            let gap = match hand {
                Hand::Left => hole.sides.0 - strip.1,
                Hand::Right => strip.0 - hole.sides.1,
            };
            let is_nearer = gap > -TOUCH && nearest.is_none_or(|other| gap < other.gap);
            if is_nearer && self.fills(rafter, hole.whole)? >= 1e-6 {
                nearest = Some(Beside { rafter: index, gap });
            }
        }
        Ok(nearest)
    }

    /// Puts a second rafter beside each one that carries headers: on the side of the opening if there is
    /// room, or else on the other one.
    pub fn double_trimmers(&mut self) -> Result<()> {
        if !self.rules.double_trimmers {
            return Ok(());
        }
        let width = self.rules.rafter.width;
        let mut wanted = Vec::new();
        for hole in self.holes.iter().filter(|hole| hole.dormer.is_none()) {
            for hand in [Hand::Left, Hand::Right] {
                if let Some(beside) = self.beside(hole, hand)?
                    && let Some(rafter) = self.rafters.get(beside.rafter)
                {
                    wanted.push((*hole, hand, beside.gap, self.place_of(rafter)?));
                }
            }
        }
        for (hole, hand, gap, at) in wanted {
            let mut places = Vec::new();
            for rafter in self.rafters.iter().filter(|r| r.surface == hole.surface) {
                places.push(self.place_of(rafter)?);
            }
            // One rafter may carry the headers of two openings.
            if places
                .iter()
                .any(|other| ((other - at).abs() - width).abs() < TOUCH)
            {
                continue;
            }
            let (inner, outer) = match hand {
                Hand::Left => (at + width, at - width),
                Hand::Right => (at - width, at + width),
            };
            let is_free = |place: f64| {
                let strip = (place - width / 2.0, place + width / 2.0);
                let mut holes = self.holes.iter().filter(|h| h.surface == hole.surface);
                places
                    .iter()
                    .all(|other| (other - place).abs() > width - TOUCH)
                    && holes.all(|hole| overlap(strip, hole.sides) < TOUCH)
            };
            let inner = Some(inner).filter(|place| gap >= width - 1e-6 && is_free(*place));
            let place = inner.or(Some(outer).filter(|place| is_free(*place)));
            let part = match hand {
                Hand::Left => OpeningPart::TrimmerLeft,
                Hand::Right => OpeningPart::TrimmerRight,
            };
            let what = What::Opening(hole.id, part);
            let is_laid = match place {
                Some(place) => self.lay_row(hole.surface, (place, what), None)?,
                None => false,
            };
            if !is_laid {
                let opening = hole.id;
                self.notes.push(Note::NoSecondRafter { opening });
            }
        }
        Ok(())
    }

    /// Parts the rafters that are in the way and puts the headers in.
    pub fn frame_openings(&mut self) -> Result<()> {
        let holes = self.holes.clone();
        for hole in &holes {
            self.part_rafters_at(hole)?;
        }
        for index in 0..holes.len() {
            self.lay_headers(&holes, index)?;
        }
        Ok(())
    }

    fn part_rafters_at(&mut self, hole: &Hole) -> Result<()> {
        let mut parted = Vec::new();
        for (index, rafter) in self.rafters.iter().enumerate() {
            if rafter.surface != hole.surface {
                continue;
            }
            let strip = self.strip_of(rafter)?;
            if overlap(strip, hole.sides) < TOUCH || self.fills(rafter, hole.whole)? < 1e-6 {
                continue;
            }
            parted.push(index);
            // Moved by this much the opening would leave the rafter whole.
            let (right, left) = (strip.1 - hole.sides.0, hole.sides.1 - strip.0);
            let (by, hand) = if right < left {
                (right, Hand::Right)
            } else {
                (left, Hand::Left)
            };
            let has_room = self.beside(hole, hand)?.is_some_and(|b| b.gap >= by);
            if has_room && by <= self.rules.rafter.width / 2.0 {
                let opening = hole.id;
                self.notes.push(Note::RafterGrazed { opening, by, hand });
            }
        }
        for index in parted {
            self.part_rafter(hole, index)?;
        }
        let gone = &self.gone;
        self.rafters.retain(|rafter| !gone.contains(&rafter.stick));
        Ok(())
    }

    /// Makes two of a rafter, or fewer where one would be too short. The lower one keeps the key.
    fn part_rafter(&mut self, hole: &Hole, index: usize) -> Result<()> {
        let Some(rafter) = self.rafters.get(index).copied() else {
            return Ok(());
        };
        let roof = self.roof;
        let slope = Slope::of(roof, hole.surface)?;
        let shortest = self.rules.shortest.max(1.0) * slope.cos;
        let mut lower = self.stick(rafter.stick)?.clone();
        let mut key = lower.key;
        if hole.outer.0 - rafter.chord.from >= shortest {
            let top = slope.point(0.0, hole.outer.0);
            // Under the front of a dormer the header stands upright.
            let away = match hole.dormer {
                Some(_) => slope.uphill.extend(0.0),
                None => slope.x,
            };
            lower.cuts.push(square(top, away, End::End)?);
            let mut own = rafter;
            own.stick = self.put(lower)?;
            own.chord.to = hole.outer.0;
            own.stops = true;
            self.rafters.push(own);
        } else {
            self.short += 1;
        }
        if rafter.chord.to - hole.whole.1 < shortest {
            self.short += 1;
            self.gone.push(rafter.stick);
            return Ok(());
        }
        if let What::Rafter(row) | What::RafterAbove(row, _) = key.what {
            key.what = What::RafterAbove(row, hole.id);
        }
        let key = self.numbered(key);
        let foot = square(slope.point(0.0, hole.outer.1), -slope.x, End::Start)?;
        if let Some(stick) = self.sticks.get_mut(rafter.stick) {
            stick.key = key;
            stick.cuts.push(foot);
        }
        if let Some(upper) = self.rafters.get_mut(index) {
            upper.chord.from = hole.whole.1;
        }
        Ok(())
    }

    /// The faces along the eaves of the rafter beside an opening that carries its headers: it has to run
    /// through.
    fn trimmer(&self, holes: &[Hole], hole: &Hole, hand: Hand) -> Result<(f64, f64)> {
        let opening = hole.id;
        let missing = RoofError::OpeningNoRafter { opening, hand };
        let beside = self.beside(hole, hand)?;
        let rafter = beside.and_then(|beside| self.rafters.get(beside.rafter));
        let rafter = rafter.ok_or_else(|| missing.clone())?;
        let strip = self.strip_of(rafter)?;
        if self.fills(rafter, hole.whole)? > 0.999 {
            return Ok(strip);
        }
        let mut others = holes.iter().filter(|other| hole.lies_beside(other));
        let cut_by = others.find(|other| overlap(strip, other.sides) >= TOUCH);
        Err(cut_by.map_or(missing, |other| hole.meets(other)))
    }

    fn lay_headers(&mut self, holes: &[Hole], index: usize) -> Result<()> {
        let Some(hole) = holes.get(index) else {
            return Ok(());
        };
        if let Some((dormer, _)) = &hole.dormer {
            // The cheeks stand on all of them.
            let width = self.rules.rafter.width;
            for (_, at) in dormer.trimmers(hole.sides, width) {
                let strip = (at - width / 2.0, at + width / 2.0);
                let mut others = holes.iter().filter(|other| hole.lies_beside(other));
                if let Some(other) = others.find(|other| overlap(strip, other.sides) >= TOUCH) {
                    return Err(hole.meets(other));
                }
            }
        }
        let left = self.trimmer(holes, hole, Hand::Left)?;
        let right = self.trimmer(holes, hole, Hand::Right)?;
        let along = (left.1, right.0);
        hole.check(self.roof, along)?;
        let mut others = holes.iter().filter(|other| hole.lies_beside(other));
        if let Some(other) = others.find(|other| overlap(along, other.sides) >= TOUCH) {
            return Err(hole.meets(other));
        }
        let roof = self.roof;
        let slope = Slope::of(roof, hole.surface)?;
        let section = self.rules.rafter;
        let key = |part| self.key(What::Opening(hole.id, part), hole.surface, None);
        // A header lies across, its lower face at this place up the slope.
        let header = |part: OpeningPart, up: f64| -> Result<Stick> {
            let eaves = slope.eaves.extend(0.0);
            let origin = slope.point(along.0, up) - slope.normal * section.height;
            Ok(Stick {
                key: key(part)?,
                role: Role::Header,
                section,
                surfaces: (hole.surface, None),
                frame: Frame::new(origin, eaves, slope.x)?,
                cuts: vec![
                    square(slope.point(along.0, up), -eaves, End::Start)?,
                    square(slope.point(along.1, up), eaves, End::End)?,
                ],
            })
        };
        let step = section.width * slope.cos;
        let mut headers = vec![header(OpeningPart::HeaderAbove, hole.clear.1)?];
        if self.rules.double_headers {
            headers.push(header(OpeningPart::SecondAbove, hole.clear.1 + step)?);
        }
        if let Some((_, shape)) = &hole.dormer {
            headers.push(self.header_under_front(hole, shape)?);
        } else {
            headers.push(header(OpeningPart::HeaderBelow, hole.clear.0 - step)?);
            if self.rules.double_headers {
                headers.push(header(OpeningPart::SecondBelow, hole.outer.0)?);
            }
        }
        // The one that the rafters of a dormer end at.
        let first = self.sticks.len();
        // Where the rafter beside it is far away, a short one closes the side of the opening.
        let sides = [
            (OpeningPart::SideLeft, hole.sides.0 - along.0, hole.sides.0),
            (
                OpeningPart::SideRight,
                along.1 - hole.sides.1,
                hole.sides.1 + section.width,
            ),
        ];
        for (part, _, high) in sides
            .into_iter()
            .filter(|(_, gap, _)| *gap >= section.width - 1e-6)
        {
            let origin = slope.point(high, hole.clear.0) - slope.normal * section.height;
            headers.push(Stick {
                key: key(part)?,
                role: Role::SideRafter,
                section,
                surfaces: (hole.surface, None),
                frame: Frame::new(origin, slope.x, (-slope.eaves).extend(0.0))?,
                cuts: vec![
                    square(slope.point(high, hole.clear.0), -slope.x, End::Start)?,
                    square(slope.point(high, hole.clear.1), slope.x, End::End)?,
                ],
            });
        }
        for stick in headers {
            let mut lines = self.hips.iter().chain(&self.boards);
            let runs_into = |under: &Under| {
                let other = self.sticks.get(under.stick);
                other.is_some_and(|other| stick.overlaps(other))
            };
            if lines.any(runs_into) {
                return Err(RoofError::OpeningOutside { opening: hole.id });
            }
            let laid = self.add(stick)?;
            self.around_openings.push(laid);
        }
        if let Some((dormer, shape)) = &hole.dormer
            && dormer.kind == DormerKind::Shed
        {
            self.lay_dormer_rafters(hole, (dormer, shape), first)?;
        }
        Ok(())
    }

    /// Says which openings a purlin runs through.
    pub fn look_through_openings(&mut self) {
        for hole in &self.holes {
            let own = Plan::new(hole.outline(self.roof, hole.sides, hole.below));
            let mut purlins = self.purlins.iter().filter_map(|p| self.sticks.get(p.stick));
            if purlins.any(|purlin| purlin.plan().shared(&own).is_some()) {
                let opening = hole.id;
                self.notes.push(Note::PurlinInOpening { opening });
            }
        }
    }
}
