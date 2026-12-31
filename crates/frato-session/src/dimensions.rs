//! Dimensions that stay in the drawing: single or as a chain, tied to the parts they measure. They are kept among
//! the construction aids. Specification: `docs/specs/assemblies-and-views.md`, section 4.

use std::collections::{BTreeSet, HashMap};

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
    ParamSpec,
};
use frato_geom::{Aabb, DVec3, Frame};
use frato_timber::{ElementId, Finished, Model, Part, PartCut, Section};
use serde::{Deserialize, Serialize};

use crate::commands::refused;
use crate::doc::Doc;
use crate::params::{Args, bad, need};
use crate::scene::{DimensionPiece, SceneDimension};
use crate::session::Session;
use crate::specs::{choice, p, spec, t};
use crate::tied::{Hold, MAX_POINTS, Measured, Mirrored, ON_PART, Place, SAME_PLACE, is_near};

static ALONG: [Choice; 4] = [
    choice(
        "straight",
        "From the first to the last point",
        "Vom ersten zum letzten Punkt",
    ),
    choice("x", "X", "X"),
    choice("y", "Y", "Y"),
    choice("z", "Z, the height", "Z, die Höhe"),
];

static SHOW: [Choice; 3] = [
    choice("each", "Each distance", "Jeden Abstand"),
    choice("running", "Running sum", "Laufende Summe"),
    choice("both", "Both", "Beides"),
];

static PARAMS: &[ParamSpec] = &[
    p(
        "points",
        "Points",
        "Punkte",
        ParamKind::Points,
        Fallback::Required,
    ),
    p(
        "through",
        "Where the line goes",
        "Wo die Maßlinie liegt",
        ParamKind::Point,
        Fallback::Required,
    ),
    p(
        "along",
        "Measured along",
        "Gemessen entlang",
        ParamKind::Choice(&ALONG),
        Fallback::Text("straight"),
    ),
    p(
        "show",
        "Shows",
        "Zeigt",
        ParamKind::Choice(&SHOW),
        Fallback::Text("each"),
    ),
];

pub(crate) const SPEC: CommandSpec = spec(
    "aid.dimension",
    t("dimension", "bemaßung"),
    t("Dimension", "Bemaßung"),
    t(
        "Draws the distances between two or more points and keeps them. Corners and ends follow the part. A point on a face follows a change of section but stays in place on a new cut.",
        "Zeichnet die Abstände zwischen zwei oder mehr Punkten und behält sie. Ecken und Enden gehen mit dem Teil mit. Ein Punkt auf einer Fläche geht beim Ändern des Querschnitts mit, bleibt beim neuen Zuschnitt aber stehen.",
    ),
    CommandGroup::Create,
    None,
    PARAMS,
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Show {
    Each,
    Running,
    Both,
}

/// How a part lay when it was measured, so that direction and line can turn with it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Stand {
    element: u64,
    x: [f64; 3],
    y: [f64; 3],
}

impl Stand {
    /// That of the first part that one of the points is tied to.
    fn of(places: &[Place], model: &Model) -> Option<Self> {
        let part = places.iter().find_map(Place::part)?;
        let frame = model.element(part)?.frame;
        Some(Self {
            element: part.0,
            x: frame.x().to_array(),
            y: frame.y().to_array(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Dimension {
    places: Vec<Place>,
    /// Without one it runs from the first to the last point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    along: Option<[f64; 3]>,
    /// From the first point to the line.
    aside: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stand: Option<Stand>,
    show: Show,
}

/// Compare finished bodies in their own frames, not their positions in the building.
/// Identical cuts are common. The same wood can also be left by different cuts.
fn same_body(old: &Part, new: &Part) -> bool {
    if old.blank == new.blank
        && old
            .cuts
            .iter()
            .map(|c| &c.cut)
            .eq(new.cuts.iter().map(|c| &c.cut))
    {
        return true;
    }
    if old.cuts.is_empty() && new.cuts.is_empty() {
        return false;
    }
    let body = |part| Finished::of(part, &Frame::WORLD, &Frame::WORLD);
    matches!((body(old),body(new)), (Some(a),Some(b)) if !a.differs(&b, 1e-4))
}

/// Even if the measured beam itself is untouched, moving the other timber
/// in a joint can change its finished end. Include both sides of changed
/// joints (also those just removed), without solving the rest of the drawing.
fn affected(before: &Model, after: &Model) -> BTreeSet<ElementId> {
    let changed = |id: &ElementId| match (before.element(*id), after.element(*id)) {
        (Some(a), Some(b)) => !std::ptr::eq(a, b) && (a.frame != b.frame || a.kind != b.kind),
        _ => true,
    };
    let mut ids: BTreeSet<_> = after.elements().map(|(id, _)| id).filter(changed).collect();
    ids.extend(
        before
            .elements()
            .map(|(id, _)| id)
            .filter(|id| after.element(*id).is_none()),
    );
    for joint in after.joints() {
        let own = joint.elements();
        if let Some(old) = before.joint(joint.id) {
            if std::ptr::eq(old, joint) || old == joint {
                if own.iter().any(changed) {
                    ids.extend(own);
                }
                continue;
            }
            ids.extend(old.elements());
        }
        ids.extend(own);
    }
    for joint in before.joints().filter(|j| after.joint(j.id).is_none()) {
        ids.extend(joint.elements());
    }
    ids
}

/// The first piece often keeps the number of the whole timber. If a second
/// piece occupies some of its former run, that is a division, not a stretch.
/// Looking the other way round also finds a weld or a closed doorway.
fn divided(
    whole: &Model,
    pieces: &Model,
    affected: &BTreeSet<ElementId>,
    replaced: &mut BTreeSet<ElementId>,
) {
    const EPS: f64 = 1e-4;
    let mut changed = Vec::new();
    let mut shorter = Vec::new();
    for &id in affected {
        let Some(piece) = pieces.element(id) else {
            continue;
        };
        let Some(section) = piece.section() else {
            continue;
        };
        if let Some(old) = whole.element(id) {
            if old.frame == piece.frame && old.length() == piece.length() {
                continue;
            }
            if old.length() > piece.length() + EPS && old.section() == Some(section) {
                shorter.push((id, old));
            }
        }
        changed.push((id, piece));
    }
    for (id, old) in shorter {
        let shared = changed.iter().any(|&(other, piece)| {
            if id == other
                || old.section() != piece.section()
                || old.frame.x().distance(piece.frame.x()) > 1e-6
                || old.frame.y().distance(piece.frame.y()) > 1e-6
            {
                return false;
            }
            let at = old.frame.point_to_local(piece.frame.origin());
            at.y.abs() < EPS
                && at.z.abs() < EPS
                && at.x < old.length() - EPS
                && at.x + piece.length() > EPS
        });
        if shared {
            replaced.insert(id);
        }
    }
}

/// Compare in one frame. A wider stud laid out anew may keep a side or
/// its centre, but a stud at the next pitch is not the measured one.
const SECTION_EPS: f64 = 0.01;

fn stays(shift: f64, change: f64) -> bool {
    [0., 0.5, 1.]
        .into_iter()
        .any(|share| (shift + share * change).abs() <= SECTION_EPS)
}

/// A plumb cut on a rafter is still the same plane even though the lower
/// corner of its blank is now farther down the slope.
fn section_only(
    was: &mut Measured<'_>,
    now: &mut Measured<'_>,
    id: ElementId,
    old: &Model,
    new: &Model,
) -> Option<bool> {
    let (a, b) = (old.element(id)?, new.element(id)?);
    let (first, last) = (a.section()?, b.section()?);
    let shift = a.frame.point_to_local(b.frame.origin());
    if first == last
        || !a.has_free_length()
        || !b.has_free_length()
        || a.profile().is_some() != b.profile().is_some()
        || a.frame.x().distance(b.frame.x()) > 1e-8
        || a.frame.y().distance(b.frame.y()) > 1e-8
        || !stays(shift.y, last.width() - first.width())
        || !stays(shift.z, last.height() - first.height())
    {
        return Some(false);
    }
    let (before, after) = (was.part(id)?, now.part(id)?);
    // A bore, a chamfer or a ridge cut can change size with the section.
    // Require the same cuts, not the same tools. Check their effect at the
    // measured point, not at a distant end or the centre of the timber.
    // A splice can cease to fit when only one beam grows. Its cuts
    // disappear from the solution, but the joint is still at the same end.
    let resting = |joint| {
        before
            .issues
            .iter()
            .chain(&after.issues)
            .any(|issue| issue.joint == joint)
            && old
                .joint(joint)
                .zip(new.joint(joint))
                .is_some_and(|(x, y)| {
                    x.enabled && y.enabled && x.params == y.params && x.pieces == y.pieces
                })
    };
    let key = |cut: &PartCut| (!resting(cut.joint)).then_some((cut.joint, cut.place));
    if !before
        .cuts
        .iter()
        .filter_map(key)
        .eq(after.cuts.iter().filter_map(key))
    {
        return Some(false);
    }
    if shift.x.abs() <= SECTION_EPS && (shift.x + b.length() - a.length()).abs() <= SECTION_EPS {
        return Some(true);
    }
    if before.cuts.is_empty() {
        return Some(false);
    }
    // Compare the two finished ends on the very same line in the world,
    // through the common part of the sections, not through two moving axes.
    let middle = |u: f64, v: f64, by: f64| (by.max(0.) + u.min(v + by)) / 2.;
    let at = DVec3::new(
        0.,
        middle(first.width(), last.width(), shift.y),
        middle(first.height(), last.height(), shift.z),
    );
    let (lo, hi) = was.ends(id, at)?;
    let (start, end) = now.ends(id, at - shift)?;
    Some((start + shift.x - lo).abs() <= SECTION_EPS && (end + shift.x - hi).abs() <= SECTION_EPS)
}

fn across(at: DVec3, before: Aabb, after: Aabb) -> DVec3 {
    let side = |p: f64, lo: f64, hi: f64, start: f64, end: f64| {
        let off = p - (lo + hi) / 2.;
        if off.abs() <= SECTION_EPS {
            (start + end) / 2. + off
        } else if off < 0. {
            start + (p - lo)
        } else {
            end + (p - hi)
        }
    };
    DVec3::new(
        at.x,
        side(at.y, before.min.y, before.max.y, after.min.y, after.max.y),
        side(at.z, before.min.z, before.max.z, after.min.z, after.max.z),
    )
}

/// One set of solved parts for all the dimensions of the edit, including the ones
/// that lie on a partner of a changed joint rather than on the edited timber.
pub(crate) struct Edit<'a> {
    before: &'a Doc,
    model: &'a Model,
    was: Measured<'a>,
    now: Measured<'a>,
    same: HashMap<ElementId, bool>,
    resized: HashMap<ElementId, bool>,
    affected: BTreeSet<ElementId>,
    replaced: BTreeSet<ElementId>,
    visibility: &'a crate::visibility::Visibility,
    mirror: Option<Mirrored<'a>>,
}

impl<'a> Edit<'a> {
    pub fn new(
        before: &'a Doc,
        after: &'a Doc,
        mirror: Option<Mirrored<'a>>,
        mut replaced: BTreeSet<ElementId>,
        visibility: &'a crate::visibility::Visibility,
    ) -> Self {
        let model = &after.model;
        let affected = affected(&before.model, model);
        divided(&before.model, model, &affected, &mut replaced);
        divided(model, &before.model, &affected, &mut replaced);
        if let Some(by) = &mirror {
            replaced.retain(|id| !by.ids.contains(id));
        }
        Self {
            before,
            model,
            was: Measured::new(&before.model),
            now: Measured::new(model),
            same: HashMap::new(),
            resized: HashMap::new(),
            affected,
            replaced,
            visibility,
            mirror,
        }
    }

    fn resized(&mut self, id: ElementId) -> bool {
        *self.resized.entry(id).or_insert_with(|| {
            section_only(
                &mut self.was,
                &mut self.now,
                id,
                &self.before.model,
                self.model,
            ) == Some(true)
        })
    }

    pub(crate) fn lost(&mut self, id: ElementId) -> bool {
        self.model.element(id).is_none() || self.replaced.contains(&id) && !self.resized(id)
    }

    fn on_section(&mut self, id: ElementId, world: DVec3) -> Option<Place> {
        let (a, b) = (self.before.model.element(id)?, self.model.element(id)?);
        let at = a.frame.point_to_local(world);
        let here = b.frame.point_to_local(world);
        let hold = self.was.hold(id, at)?;
        let (first, last) = (a.own_bounds()?, b.own_bounds()?);
        let mut next;
        if let (Section::Round { diameter: old }, Section::Round { diameter: new }) =
            (a.section()?, b.section()?)
        {
            let radius = DVec3::new(0., at.y - old / 2., at.z - old / 2.);
            next = DVec3::new(here.x, new / 2., new / 2.) + radius;
            if radius.length() > SECTION_EPS {
                next += radius.normalize_or_zero() * ((new - old) / 2.);
            }
        } else {
            // Start the transverse probes on the corresponding sides of the
            // blank. On a cheek or seat the finished limits can differ.
            let was = self.was.sides(id, at)?;
            let mut probe = across(at, first, last);
            probe.x = here.x;
            let now = self
                .now
                .sides(id, probe)
                .or_else(|| self.now.sides(id, here))?;
            // Follow an outside face or a cheek at the same depth. A fixed
            // plane can also trim both blanks at the same world coordinate.
            let shift = at - here;
            let same = |old: f64, new: f64, from: f64, to: f64, by: f64| {
                let (u, v) = (old - from, new - to);
                (u - v).abs() <= SECTION_EPS
                    || (u.abs() > SECTION_EPS
                        && v.abs() > SECTION_EPS
                        && (old - new - by).abs() <= SECTION_EPS)
            };
            let middle = (was.min + was.max) / 2.;
            if (at.y < middle.y && !same(was.min.y, now.min.y, first.min.y, last.min.y, shift.y))
                || (at.y > middle.y
                    && !same(was.max.y, now.max.y, first.max.y, last.max.y, shift.y))
                || (at.z < middle.z
                    && !same(was.min.z, now.min.z, first.min.z, last.min.z, shift.z))
                || (at.z > middle.z
                    && !same(was.max.z, now.max.z, first.max.z, last.max.z, shift.z))
            {
                return None;
            }
            next = across(at, was, now);
            next.x = here.x;
        }
        if self.now.hold(id, next)? > hold {
            return None;
        }
        Place::on(id, next, self.model)
    }

    /// Plan anchors already went through the mirror together with the other things on their sheet.
    pub(crate) fn needs_follow(&self, id: ElementId) -> bool {
        (self.affected.contains(&id) || self.replaced.contains(&id))
            && !self.mirror.as_ref().is_some_and(|by| by.ids.contains(&id))
    }

    fn unchanged(&mut self, id: ElementId) -> bool {
        *self.same.entry(id).or_insert_with(|| {
            self.was
                .part(id)
                .zip(self.now.part(id))
                .is_some_and(|(a, b)| same_body(a, b))
        })
    }

    /// The new attachment after this edit, or None to keep the original tie.
    /// Use the same rule for a model point or a point measured on a plan.
    pub(crate) fn follow(&mut self, place: &Place) -> Option<Place> {
        self.follow_with_note(place, &mut false)
    }

    fn follow_with_note(&mut self, place: &Place, lost: &mut bool) -> Option<Place> {
        let id = place.part()?;
        let old = &self.before.model;
        if self.needs_follow(id)
            && self.resized(id)
            && let Some(next) = self.on_section(id, place.now(old)?)
        {
            return Some(next);
        }
        // A rebuilt member can keep its number even where the old face
        // has gone. Pick again and tell the user, just as on a deletion.
        if self.replaced.contains(&id) || self.model.element(id).is_none() {
            *lost = true;
            let at = place.now(old)?;
            let grid = self.before.aids.on_grid(at);
            return Some(
                self.now
                    .pick(at, grid, |id| self.visibility.is_hidden(id))
                    .0,
            );
        }
        if let Some(by) = &self.mirror
            && by.ids.contains(&id)
        {
            let mut next = place.clone();
            next.mirror(by);
            return Some(next);
        }
        if !self.affected.contains(&id) {
            return None;
        }
        let (was, now) = (old.element(id)?, self.model.element(id)?);
        let world = place.now(old)?;
        let local = was.frame.point_to_local(world);
        let Some(hold) = self.was.hold(id, local) else {
            return Some(Place::free(world));
        };
        let here = now.frame.point_to_local(world);
        if self.unchanged(id) {
            // The blank may have changed even though the finished part has not.
            return Place::on(id, local, self.model);
        }
        // A sloping end follows its cut, not a fixed station.
        if hold != Hold::Material {
            let mut next = now.frame.point_to_local(place.now(self.model)?);
            // The finished end need not be the end of the blank. Follow the same
            // end across a plane cut or a change to the length of a joint.
            if was.section().is_some()
                && let Some((low, high)) = self.was.ends(id, local)
                && let Some((start, end)) = self.now.ends(id, next)
            {
                let (left, right) = (local.x - low, local.x - high);
                if left.abs() <= ON_PART && left.abs() <= right.abs() {
                    next.x = start + left;
                } else if right.abs() <= ON_PART {
                    next.x = end + right;
                }
            }
            if self
                .now
                .hold(id, next)
                .is_some_and(|at| at != Hold::Material)
            {
                return Place::on(id, next, self.model);
            }
        }
        // A face station must not travel with a new origin or a nearer blank end.
        if !self.before.aids.on_grid(world) && self.now.hold(id, here).is_some() {
            return Place::on(id, here, self.model);
        }
        Some(Place::free(world))
    }
}

impl Dimension {
    pub fn is_sound(&self) -> bool {
        let stand = self.stand.iter().flat_map(|stand| [&stand.x, &stand.y]);
        let mut all = self.along.iter().chain(stand).chain([&self.aside]);
        (2..=MAX_POINTS).contains(&self.places.len())
            && self.places.iter().all(Place::is_sound)
            && all.all(is_near)
    }

    /// Never bridge a missing station. Even one free point keeps a chain alive.
    pub fn settle(&mut self, edit: &mut Edit<'_>, number: u64, notes: &mut Vec<Message>) -> bool {
        let mut lost = false;
        if self.places.iter().all(|p| p.is_gone(edit.model)) {
            return false;
        }
        let before = &edit.before.model;
        let mirror = edit.mirror.as_ref().filter(|by| {
            self.stand
                .as_ref()
                .is_some_and(|s| by.ids.contains(&ElementId(s.element)))
        });
        let way = |v: [f64; 3]| {
            let turned = self.turned(v.into(), before);
            mirror.map_or(turned, |by| by.way(turned)).to_array()
        };
        let (aside, along) = (way(self.aside), self.along.map(way));
        let mut rebase = mirror.is_some();
        for place in &mut self.places {
            if let Some(next) = edit.follow_with_note(place, &mut lost) {
                rebase |= next.part() != place.part();
                *place = next;
            }
        }
        if rebase || lost {
            self.aside = aside;
            self.along = along;
            self.stand = Stand::of(&self.places, edit.model);
        }
        if lost {
            notes.push(Message::new(
                format!("Dimension #{number} lost its hold on a part. Its points there stayed in place."),
                format!("Bemaßung #{number} hat den Halt an einem Teil verloren. Die Punkte dort sind stehen geblieben."),
            ));
        }
        true
    }

    /// Lets go of the points on parts that are gone. False if too few are left to measure anything.
    pub fn prune(&mut self, model: &Model) -> bool {
        let places = &mut self.places;
        places.retain(|place| !place.is_gone(model));
        places.len() >= 2
    }

    pub fn parts(&self) -> impl Iterator<Item = ElementId> {
        self.places.iter().filter_map(Place::part)
    }

    /// Turns a direction as the part has turned since it was measured.
    fn turned(&self, way: DVec3, model: &Model) -> DVec3 {
        let part = self.stand.as_ref().and_then(|stand| {
            let now = model.element(ElementId(stand.element))?.frame;
            let (x, y) = (DVec3::from(stand.x), DVec3::from(stand.y));
            let own = [way.dot(x), way.dot(y), way.dot(x.cross(y))];
            Some(now.vector_to_world(DVec3::from(own)))
        });
        part.unwrap_or(way)
    }

    /// The measured points in order, each with its place on the line. Empty if there is nothing to measure any more.
    pub fn feet(&self, model: &Model) -> Vec<(DVec3, DVec3)> {
        let points: Vec<DVec3> = (self.places.iter())
            .filter_map(|place| place.now(model))
            .collect();
        let (Some(first), Some(last)) = (points.first(), points.last()) else {
            return Vec::new();
        };
        let along = self
            .along
            .map_or(*last - *first, |way| self.turned(DVec3::from(way), model));
        let Some(along) = along.try_normalize() else {
            return Vec::new();
        };
        let line = *first + self.turned(DVec3::from(self.aside), model);
        let mut feet: Vec<(f64, DVec3)> = (points.iter())
            .map(|point| ((*point - line).dot(along), *point))
            .collect();
        feet.sort_by(|a, b| a.0.total_cmp(&b.0));
        feet.dedup_by(|next, kept| next.0 - kept.0 < SAME_PLACE);
        if feet.len() < 2 {
            return Vec::new();
        }
        let feet = feet.into_iter();
        feet.map(|(way, point)| (point, line + along * way))
            .collect()
    }

    pub fn scene(&self, id: u64, model: &Model) -> SceneDimension {
        let feet = self.feet(model);
        let start = feet.first().map_or(DVec3::ZERO, |(_, foot)| *foot);
        let pieces = feet.windows(2).filter_map(|pair| {
            let [from, to] = pair else {
                return None;
            };
            Some(DimensionPiece {
                points: [from.0, to.0],
                line: [from.1, to.1],
                distance: (self.show != Show::Running).then(|| from.1.distance(to.1)),
                sum: (self.show != Show::Each).then(|| start.distance(to.1)),
            })
        });
        SceneDimension {
            id,
            pieces: pieces.collect(),
        }
    }
}

impl Session {
    pub(crate) fn aid_dimension(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let points = need(args.points("points"), "points")?;
        let through = need(args.vector("through"), "through")?;
        let (Some(first), Some(last)) = (points.first(), points.last()) else {
            return Err(too_few());
        };
        if points.len() > MAX_POINTS {
            return Err(bad(
                "points",
                format!("at most {MAX_POINTS} points"),
                format!("höchstens {MAX_POINTS} Punkte"),
            ));
        }
        let along = match args.choice("along") {
            Some("x") => Some(DVec3::X),
            Some("y") => Some(DVec3::Y),
            Some("z") => Some(DVec3::Z),
            _ => None,
        };
        let way = along.unwrap_or(*last - *first);
        let Some(way) = way.try_normalize() else {
            return Err(too_few());
        };
        let doc = self.history.state();
        let is_hidden = |id| self.visibility.is_hidden(id);
        let mut measured = Measured::new(&doc.model);
        let mut notes = Vec::new();
        let places: Vec<Place> = points
            .iter()
            .enumerate()
            .map(|(index, &point)| {
                let (place, both) = measured.pick(point, doc.aids.on_grid(point), is_hidden);
                if both {
                    let n = index + 1;
                    notes.push(if let Some(id) = place.part() {
                        let name = doc.model.called(id);
                        Message::new(
                            format!("Point {n} on the grid follows {name}."),
                            format!("Punkt {n} auf dem Raster geht mit {name} mit."),
                        )
                    } else {
                        Message::new(
                            format!("Point {n} stays here on the grid, not on the part."),
                            format!("Punkt {n} bleibt hier auf dem Raster, nicht am Teil."),
                        )
                    });
                }
                place
            })
            .collect();
        let stand = Stand::of(&places, &doc.model);
        let aside = through - *first;
        let dimension = Dimension {
            places,
            along: along.map(|way| way.to_array()),
            aside: (aside - way * aside.dot(way)).to_array(),
            stand,
            show: match args.choice("show") {
                Some("running") => Show::Running,
                Some("both") => Show::Both,
                _ => Show::Each,
            },
        };
        if dimension.feet(&doc.model).is_empty() {
            return Err(too_few());
        }
        let mut outcome = self.add_dimension(dimension)?;
        outcome.notes.extend(notes);
        Ok(outcome)
    }
}

fn too_few() -> CommandError {
    refused(
        "There is nothing to measure: at least two points in different places along the direction are needed.",
        "Es gibt nichts zu messen: Nötig sind mindestens zwei Punkte an verschiedenen Stellen entlang der Richtung.",
    )
}
