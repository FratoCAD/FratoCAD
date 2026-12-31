//! Bolts, screws, dowels, rods and steel parts on a plan: what the caller says of them, how each view is to show them,
//! and which of them it shows. The signs are our own, see `docs/specs/plans.md`, "Fasteners".

mod distances;
mod signs;
mod together;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_geom::{DVec2, DVec3};

use super::input::PlanView;
use super::picture::Placed;
use crate::error::{DrawingError, Result};
use crate::fingerprint::{Fnv, rounded};
use crate::hidden::{Budget, Span, Surface, Viewer, keep_positive};
use crate::row::sane;
pub(super) use distances::{Edges, Row, distances, rows};
pub use signs::FreeFastener;
pub(super) use signs::{free, labels, point_out, symbols};

/// Most fasteners of one plan.
const MAX_FASTENERS: usize = 100_000;
/// Most of its settings for single views and joints.
const MAX_LOOKS: usize = 20_000;
/// Between two ends at most, in mm.
const LONGEST: f64 = 100_000.0;
/// Of a fastener that runs from side to side, so many pieces are looked at whether something lies over them.
const PIECES: u32 = 24;
/// What lies less than this before a fastener does not cover it, in mm.
const OVER: f64 = 0.5;

/// How fasteners are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FastenerLook {
    /// As they are, as far as they are seen.
    True,
    /// A sign for each, also in the wood.
    Symbol,
    None,
}

/// Which fasteners have their distances written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FastenersMeasured {
    #[default]
    No,
    /// The first and the last one of each joint.
    Groups,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FastenerShape {
    Bolt,
    Rod,
    Screw,
    Dowel,
    Peg,
    /// A hole in which nothing sits.
    Hole,
    Plate,
    /// A hanger or a bracket.
    Folded,
}

impl FastenerShape {
    /// Whether it is shown true to shape also among signs.
    pub(crate) fn is_sheet(self) -> bool {
        matches!(self, Self::Plate | Self::Folded)
    }

    /// The piece of a key that names the kind. Plans are kept with it.
    fn key(self) -> &'static str {
        match self {
            Self::Bolt => "bolt",
            Self::Rod => "rod",
            Self::Screw => "screw",
            // The key carries hand-placed labels in older drawings, not the article name.
            Self::Dowel | Self::Peg => "dowel",
            Self::Hole => "hole",
            Self::Plate => "plate",
            Self::Folded => "folded",
        }
    }
}

/// Where the axis of a fastener goes into a part and where it comes out, in mm from its first end on. It ends in the wood if the
/// way out lies beyond its other end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drilled {
    /// [`PlanPart::id`](super::PlanPart::id).
    pub part: u64,
    pub from: f64,
    pub to: f64,
}

/// One fastener or steel part in the building.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanFastener {
    /// The joint it belongs to. It names what stands on the plan and does not count for the fingerprint.
    pub joint: u64,
    /// Which one of the joint it is. It keeps the number when others go or come. It does not count for the fingerprint either.
    pub line: u32,
    pub shape: FastenerShape,
    pub diameter: f64,
    /// The ends of its axis, the head first. For a sheet both are its middle.
    pub ends: [DVec3; 2],
    /// Where on the axis a head and nuts sit, from the first end on, in mm. A bolt and a screw have the head first.
    pub seats: Vec<f64>,
    /// The parts it joins, by [`PlanPart::id`](super::PlanPart::id). They never cover it.
    pub joins: Vec<u64>,
    /// Where it goes into them. Distances are measured to these places; without one there is none.
    pub wood: Vec<Drilled>,
    /// Its body among [`PlanInput::parts`](super::PlanInput::parts), if it has one.
    pub part: Option<usize>,
    /// What its label says behind the count: `M12×240`.
    pub text: String,
}

/// All fasteners of a plan and how it shows them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlanFasteners {
    pub items: Vec<Arc<PlanFastener>>,
    /// `None` shows their bodies and says nothing of them, as plans did before there were signs.
    pub look: Option<FastenerLook>,
    /// The same for single views and joints, by their keys: `front` and `front/fastener/j3`. What says more counts.
    pub looks: BTreeMap<String, FastenerLook>,
    pub measured: FastenersMeasured,
}

impl PlanFasteners {
    pub(crate) fn check(&self, parts: usize) -> Result<()> {
        if self.items.len() > MAX_FASTENERS || self.looks.len() > MAX_LOOKS {
            return Err(DrawingError::Limit("fasteners"));
        }
        let is_sane = |own: &Arc<PlanFastener>| {
            let [from, to] = own.ends;
            let is_length = |value: f64| (0.0..=LONGEST).contains(&value);
            sane(from)
                && sane(to)
                && is_length(from.distance(to))
                && is_length(own.diameter)
                && own.seats.len() <= 8
                && own.seats.iter().all(|at| at.abs() <= LONGEST)
                && own.wood.len() <= own.joins.len()
                && own
                    .wood
                    .iter()
                    .all(|own| own.from.is_finite() && own.to.is_finite())
                && own.part.is_none_or(|part| part < parts)
        };
        if self.items.iter().all(is_sane) {
            Ok(())
        } else {
            Err(DrawingError::BadPlan("fasteners"))
        }
    }

    /// Plans that say nothing of their fasteners keep the fingerprint that they had.
    pub(crate) fn add_to(&self, hash: &mut Fnv) {
        if self.is_plain() {
            return;
        }
        let number = |look: Option<FastenerLook>| match look {
            None => 0,
            Some(FastenerLook::True) => 1,
            Some(FastenerLook::Symbol) => 2,
            Some(FastenerLook::None) => 3,
        };
        hash.text("fasteners");
        hash.whole(number(self.look));
        hash.whole(match self.measured {
            FastenersMeasured::No => 0,
            FastenersMeasured::Groups => 1,
            FastenersMeasured::All => 2,
        });
        for (key, look) in &self.looks {
            hash.text(key);
            hash.whole(number(Some(*look)));
        }
        hash.unordered(&self.items, |one, own| {
            one.text(&own.text);
            one.whole(rounded(own.diameter, 1e-3));
            for end in own.ends {
                one.vector(end);
            }
        });
    }

    fn is_plain(&self) -> bool {
        self.look.is_none() && self.looks.is_empty() && self.measured == FastenersMeasured::No
    }
}

/// The piece of a key that names a joint.
pub(crate) fn joint_key(joint: u64) -> String {
    format!("j{joint}")
}

/// What one view makes of the fasteners.
pub(crate) struct Chosen<'a> {
    all: &'a PlanFasteners,
    /// How each joint is shown.
    looks: BTreeMap<u64, Option<FastenerLook>>,
    /// The fastener of each part that is one.
    by_part: BTreeMap<usize, &'a PlanFastener>,
}

impl<'a> Chosen<'a> {
    /// What the view with this key makes of them.
    pub(crate) fn of(all: &'a PlanFasteners, view: &str) -> Self {
        let of_view = all.looks.get(view).copied().or(all.look);
        let mut looks = BTreeMap::new();
        for own in &all.items {
            looks.entry(own.joint).or_insert_with(|| {
                let key = format!("{view}/fastener/{}", joint_key(own.joint));
                all.looks.get(&key).copied().or(of_view)
            });
        }
        let by_part = all.items.iter();
        let by_part = by_part.filter_map(|own| Some((own.part?, own.as_ref())));
        Self {
            all,
            looks,
            by_part: by_part.collect(),
        }
    }

    /// Whether a view would look the same with these.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        self.looks == other.looks
            && self.all.measured == other.all.measured
            && self.all.is_plain() == other.all.is_plain()
            && self.all.items == other.all.items
    }

    /// Whether a view goes without a part or fastener because it goes without all that it joins.
    pub(crate) fn is_left_out(&self, part: usize, view: &PlanView) -> bool {
        let own = self.by_part.get(&part);
        own.is_some_and(|own| is_without(own, view))
    }

    pub(crate) fn measured(&self) -> FastenersMeasured {
        self.all.measured
    }

    fn look(&self, own: &PlanFastener) -> Option<FastenerLook> {
        self.looks.get(&own.joint).copied().flatten()
    }

    /// Whether the body of a part is drawn. A sign or nothing takes the place of the others.
    pub(crate) fn has_body(&self, part: usize) -> bool {
        self.by_part
            .get(&part)
            .is_none_or(|own| match self.look(own) {
                None | Some(FastenerLook::True) => true,
                Some(FastenerLook::Symbol) => own.shape.is_sheet(),
                Some(FastenerLook::None) => false,
            })
    }

    /// The parts that are fasteners of which something is said.
    pub(crate) fn steel(&self) -> BTreeMap<usize, Steel> {
        let all = self
            .by_part
            .iter()
            .filter(|(_, own)| self.look(own).is_some());
        let all = all.map(|(part, own)| {
            let steel = Steel {
                joint: own.joint,
                joins: own.joins.clone(),
                is_among_signs: self.look(own) == Some(FastenerLook::Symbol),
            };
            (*part, steel)
        });
        all.collect()
    }

    /// The steel parts whose hidden edges are drawn: those among signs that nothing foreign covers.
    pub(crate) fn dashed(
        &self,
        parts: &[Placed],
        viewer: &Viewer,
        surface: (&Surface, &[usize]),
        budget: &mut Budget,
    ) -> Result<BTreeSet<usize>> {
        let mut dashed = BTreeSet::new();
        for (part, own) in &self.by_part {
            if own.shape.is_sheet()
                && self.look(own) == Some(FastenerLook::Symbol)
                && !self.is_covered(own, viewer.see(own.ends[0]), parts, surface, budget)?
            {
                dashed.insert(*part);
            }
        }
        Ok(dashed)
    }

    /// Whether something lies over a place of a fastener that it does not join.
    fn is_covered(
        &self,
        own: &PlanFastener,
        at: DVec3,
        parts: &[Placed],
        (surface, owners): (&Surface, &[usize]),
        budget: &mut Budget,
    ) -> Result<bool> {
        let faces = surface.faces_at(at.truncate(), budget)?;
        let mut over = faces.iter().filter(|(near, _)| *near > at.z + OVER);
        Ok(over.any(|(_, face)| {
            let owner = usize::try_from(*face).ok();
            let owner = owner.and_then(|face| owners.get(face));
            if owner.is_some_and(|part| self.by_part.contains_key(part)) {
                return false;
            }
            // The closed bodies of a ground plan are no parts.
            let part = owner.and_then(|part| parts.get(*part));
            part.is_none_or(|placed| !own.joins.contains(&placed.part.id))
        }))
    }

    /// Those that lie in what the view shows, if something is said of them. Those that something covers and those that are to be
    /// left out are among them, with nothing seen of their axis.
    pub(crate) fn seen(
        &self,
        parts: &[Placed],
        view: &PlanView,
        viewer: &Viewer,
        surface: (&Surface, &[usize]),
        budget: &mut Budget,
    ) -> Result<Vec<SeenFastener>> {
        let mut seen = Vec::new();
        if self.all.is_plain() {
            return Ok(seen);
        }
        for (number, own) in self.all.items.iter().enumerate() {
            if is_without(own, view) {
                continue;
            }
            let look = self.look(own);
            let mut add = |runs| {
                seen.push(SeenFastener {
                    own: Arc::clone(own),
                    number,
                    look,
                    ends: own.ends.map(|end| viewer.flat(end)),
                    runs,
                });
            };
            if look == Some(FastenerLook::None) {
                add(Vec::new());
                continue;
            }
            let Some(left) = left_of(own, view) else {
                continue;
            };
            let [from, to] = own.ends.map(|end| viewer.see(end));
            let share = |at: f64| from.lerp(to, at);
            let is_upright = (to - from).truncate().length() < 1.0;
            let mut runs: Vec<Span> = Vec::new();
            if is_upright {
                let near = if from.z >= to.z { left.0 } else { left.1 };
                if !self.is_covered(own, share(near), parts, surface, budget)? {
                    runs.push(left);
                }
            } else {
                let step = (left.1 - left.0) / f64::from(PIECES);
                for piece in 0..PIECES {
                    let start = left.0 + step * f64::from(piece);
                    let middle = share(start + step / 2.0);
                    if self.is_covered(own, middle, parts, surface, budget)? {
                        continue;
                    }
                    match runs.last_mut() {
                        Some(last) if (last.1 - start).abs() < 1e-9 => last.1 = start + step,
                        _ => runs.push((start, start + step)),
                    }
                }
            }
            add(runs);
        }
        Ok(seen)
    }
}

/// A steel part among the parts of a view.
pub(crate) struct Steel {
    pub(crate) joint: u64,
    pub(crate) joins: Vec<u64>,
    pub(crate) is_among_signs: bool,
}

/// Whether somebody left out all that a fastener joins in a view.
fn is_without(own: &PlanFastener, view: &PlanView) -> bool {
    let mut joins = own.joins.iter();
    !own.joins.is_empty() && joins.all(|part| view.without.contains(part))
}

/// What the cuts of a view leave of a fastener, as shares of its axis.
fn left_of(own: &PlanFastener, view: &PlanView) -> Option<Span> {
    let mut left = (0.0, 1.0);
    let [from, to] = own.ends;
    for plane in &view.bounds {
        let [a, b] = [from, to].map(|at| OVER - plane.signed_distance(at));
        keep_positive(&mut left, a, b)?;
    }
    if let Some(cut) = &view.cut {
        // One that is cut along its axis is still there with its half.
        let reach = own.diameter / 2.0 + OVER;
        let [a, b] = [from, to].map(|at| cut.plane.signed_distance(at));
        keep_positive(&mut left, reach - a, reach - b)?;
        if cut.depth.is_some_and(|depth| a.max(b) < -depth) {
            return None;
        }
    }
    Some(left)
}

/// A fastener in a view.
pub(crate) struct SeenFastener {
    pub(crate) own: Arc<PlanFastener>,
    /// Its place among all of the plan.
    number: usize,
    look: Option<FastenerLook>,
    /// The ends of its axis in the picture, the head first.
    ends: [DVec2; 2],
    /// What is seen of the axis. Nothing if it is left out.
    runs: Vec<Span>,
}

impl SeenFastener {
    /// Whether it stands on the plan.
    fn is_there(&self) -> bool {
        !self.runs.is_empty()
    }

    /// Whether it would stand on the plan if nothing lay over it.
    fn is_covered(&self) -> bool {
        self.runs.is_empty() && self.look != Some(FastenerLook::None)
    }
}

/// What a plan does not say of its fasteners, so that somebody can be told.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FastenerGaps {
    /// Covered in every applicable view, counted once per place and grouped by sign.
    pub covered: BTreeMap<FastenerShape, usize>,
    /// The parts in which one of them has no distance to an end, and those in which one has none to an edge, by
    /// [`PlanPart::id`](super::PlanPart::id). Nothing if no distances were asked for.
    pub without_end: Vec<u64>,
    pub without_edge: Vec<u64>,
}

/// What one view tells of the fasteners.
#[derive(Default)]
pub(crate) struct Told {
    /// Those that are seen, and those that are covered, by their place among all.
    seen: BTreeSet<usize>,
    covered: BTreeSet<usize>,
    /// The parts and fasteners with a distance to an end, and those with one to an edge.
    ends: BTreeSet<(u64, usize)>,
    edges: BTreeSet<(u64, usize)>,
}

impl Told {
    pub(crate) fn of(all: &[SeenFastener]) -> Self {
        let numbers = |is_it: fn(&SeenFastener) -> bool| {
            let own = all.iter().filter(|own| is_it(own));
            own.map(|own| own.number).collect()
        };
        Self {
            seen: numbers(SeenFastener::is_there),
            covered: numbers(SeenFastener::is_covered),
            ..Self::default()
        }
    }
}

/// What the views of a plan together tell of the fasteners, also if they come from several sources.
#[derive(Default)]
pub(crate) struct AllTold<'a> {
    /// Each one that is shown, once.
    items: Vec<&'a PlanFastener>,
    /// Where in that list it is, by its joint and its ends. Sources number them each in its own way.
    known: BTreeMap<(u64, [u64; 6]), usize>,
    told: Told,
}

impl<'a> AllTold<'a> {
    fn number(&mut self, own: &'a PlanFastener) -> usize {
        let [[a, b, c], [d, e, f]] = own.ends.map(|end| end.to_array().map(f64::to_bits));
        let next = self.items.len();
        let number = *self
            .known
            .entry((own.joint, [a, b, c, d, e, f]))
            .or_insert(next);
        if number == next {
            self.items.push(own);
        }
        number
    }

    /// Takes in what one view tells of the fasteners of its source.
    pub fn add(&mut self, of: &'a PlanFasteners, view: &Told) {
        let mut number = |at: usize| Some(self.number(of.items.get(at)?));
        let mut numbers = |all: &BTreeSet<usize>| -> Vec<usize> {
            all.iter().filter_map(|at| number(*at)).collect()
        };
        let (seen, covered) = (numbers(&view.seen), numbers(&view.covered));
        let mut pairs = |all: &BTreeSet<(u64, usize)>| -> Vec<(u64, usize)> {
            let all = all.iter();
            all.filter_map(|(part, at)| Some((*part, number(*at)?)))
                .collect()
        };
        let (ends, edges) = (pairs(&view.ends), pairs(&view.edges));
        self.told.seen.extend(seen);
        self.told.covered.extend(covered);
        self.told.ends.extend(ends);
        self.told.edges.extend(edges);
    }

    /// What all of them leave out. `lengths` are the directions of the timbers among the parts.
    pub fn gaps(&self, is_measured: bool, lengths: &BTreeMap<u64, DVec3>) -> FastenerGaps {
        let all = &self.told;
        let mut covered = BTreeMap::new();
        for at in all.covered.difference(&all.seen) {
            if let Some(own) = self.items.get(*at) {
                *covered.entry(own.shape).or_default() += 1;
            }
        }
        let (mut without_end, mut without_edge) = (BTreeSet::new(), BTreeSet::new());
        let shown = all.seen.union(&all.covered).copied();
        let shown = shown.filter(|_| is_measured);
        for (number, own) in shown.filter_map(|at| Some((at, self.items.get(at)?))) {
            if own.shape.is_sheet() {
                continue;
            }
            for part in &own.joins {
                let Some(length) = lengths.get(part) else {
                    continue;
                };
                if !is_lengthwise(own, *length) && !all.ends.contains(&(*part, number)) {
                    without_end.insert(*part);
                }
                if !all.edges.contains(&(*part, number)) {
                    without_edge.insert(*part);
                }
            }
        }
        FastenerGaps {
            covered,
            without_end: without_end.into_iter().collect(),
            without_edge: without_edge.into_iter().collect(),
        }
    }
}

/// Whether a fastener runs along a timber of this direction, as into its end. Then it has no place along it.
fn is_lengthwise(own: &PlanFastener, length: DVec3) -> bool {
    let way = (own.ends[1] - own.ends[0]).normalize_or_zero();
    way.dot(length).abs() > 0.95
}
