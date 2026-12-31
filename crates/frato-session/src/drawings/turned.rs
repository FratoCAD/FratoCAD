//! What was put on a ground plan or changed there by hand, when the house is turned. The plan always lies along the
//! walls, so after a quarter turn the front of the house is at another side of the paper. The plan remembers how each
//! wall lay on the paper, and what is level then becomes upright.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_drawing::{LineFrom, OwnWay};
use frato_geom::DVec2;
use frato_timber::ElementId;
use serde::Deserialize;
use serde_json::Value;

use super::own::{Angle, Between, Dimension, Kind, Round, id_in};
use super::stored::{Drawing, request_in, source_of, view_of};
use super::storey;
use crate::doc::Doc;
use crate::ground_plan::Lie;
use crate::plan_sheets::Request;
use crate::recipe::Recipe;
use crate::rooms::WallKey;
use crate::session::Session;
use crate::timberwall_plan::TimberwallPlan;
use crate::wall_plan::direction;

/// Under this name it stands in what the plan was asked for.
pub(super) const LIES: &str = "lies";

/// By the numbers of the walls the ways they run in on the paper, in degrees.
type Lies = BTreeMap<u64, f64>;
const WALL_MASK: u64 = u32::MAX as u64;

/// The sides of a view, each a quarter turn to the left from the one before.
const SIDES: [&str; 4] = ["below", "right", "above", "left"];

pub(super) fn remembers_frame(recipe: &Value) -> bool {
    recipe
        .get(LIES)
        .and_then(Value::as_array)
        .is_some_and(|ways| {
            ways.iter()
                .filter_map(|pair| pair.get(0)?.as_u64())
                .any(|id| id > u64::from(u32::MAX))
        })
}

fn lies_in(recipe: &Value) -> Lies {
    let all = recipe.get(LIES).map(Vec::<(u64, f64)>::deserialize);
    all.and_then(Result::ok)
        .map(|all| all.into_iter().collect())
        .unwrap_or_default()
}

/// Those that are not on the plan now are kept as they were.
fn say_lies(recipe: &mut Value, now: &Lies) {
    let mut all = lies_in(recipe);
    all.extend(now);
    write_lies(recipe, all);
}

fn write_lies(recipe: &mut Value, all: Lies) {
    let all: Vec<_> = all.into_iter().collect();
    if let (Some(recipe), Ok(all)) = (recipe.as_object_mut(), serde_json::to_value(all)) {
        recipe.insert(LIES.to_owned(), all);
    }
}

/// How many quarters to the left a plan was turned.
struct Turned {
    walls: BTreeMap<u64, u8>,
    frames: BTreeMap<u64, u8>,
    /// What can move with the house rather than a particular wall.
    most: u8,
}

impl Turned {
    fn of(then: &Lies, now: &Lies) -> Self {
        let turns = then.iter().filter_map(|(wall, then)| {
            let turn = ((now.get(wall)? - then) / 90.0).round().rem_euclid(4.0);
            let quarters = [1.0, 2.0, 3.0].into_iter().position(|own| turn == own);
            let quarters = quarters.and_then(|own| u8::try_from(own + 1).ok());
            Some((*wall, quarters.unwrap_or(0)))
        });
        let mut walls = BTreeMap::new();
        let mut frames = BTreeMap::new();
        for (id, quarters) in turns {
            if id <= WALL_MASK {
                walls.insert(id, quarters);
            } else {
                // A frame speaks only for itself, and only if all its sides agree.
                let own = frames.entry(id & WALL_MASK).or_insert(quarters);
                if *own != quarters {
                    *own = 0;
                }
            }
        }
        let count = |quarters: &u8| walls.values().filter(|own| *own == quarters).count();
        // Among equal ones the smaller turn counts.
        let mut most = (0..4).rev().max_by_key(count).unwrap_or(0);
        if walls.is_empty() {
            most = frames.values().next().copied().unwrap_or(0);
        }
        if frames.values().any(|own| *own != most) {
            most = 0;
        }
        Self {
            walls,
            frames,
            most,
        }
    }

    fn is_none(&self) -> bool {
        self.walls
            .values()
            .chain(self.frames.values())
            .all(|own| *own == 0)
    }

    /// For something that somebody put there: that of the wall that its first point hangs on.
    fn of_own(&self, kind: &Kind, frame_of: impl Fn(ElementId) -> Option<u64>) -> u8 {
        let places = kind.places();
        let mut walls = places.iter().filter_map(|own| own.on_wall());
        if let Some(turn) = walls.find_map(|(wall, _)| self.walls.get(&u64::from(wall))) {
            return *turn;
        }
        if !self.frames.is_empty() {
            let mut parts = places.iter().flat_map(|own| own.parts());
            if let Some(number) = parts.find_map(frame_of) {
                return self.frames.get(&number).copied().unwrap_or(0);
            }
        }
        // A turned annex tells us nothing about two loose posts on the same plan.
        if self.walls.is_empty() || places.iter().all(|own| own.is_free()) {
            return 0;
        }
        self.most
    }
}

fn turned(way: DVec2, quarters: u8) -> DVec2 {
    (0..quarters).fold(way, |way, _| way.perp())
}

fn turned_place(at: [f64; 2], quarters: u8) -> [f64; 2] {
    turned(DVec2::from_array(at), quarters).to_array()
}

impl Dimension {
    /// Its line stays on the same side of what it measures.
    fn turn(&mut self, quarters: u8) {
        let ([_, out], next) = match self.way {
            OwnWay::Level => ([DVec2::X, DVec2::Y], OwnWay::Upright),
            OwnWay::Upright => ([DVec2::Y, DVec2::X], OwnWay::Level),
            // These go by their points.
            OwnWay::Straight | OwnWay::Square => return,
        };
        let mut to = out;
        if quarters % 2 == 1 {
            self.way = next;
            to = out.perp().abs();
        }
        let is_flipped = turned(out, quarters).dot(to) < 0.0;
        if is_flipped {
            self.off = -self.off;
            self.from = match self.from {
                LineFrom::First => LineFrom::First,
                LineFrom::Low => LineFrom::High,
                LineFrom::High => LineFrom::Low,
            };
        }
    }
}

impl Angle {
    fn turn(&mut self, quarters: u8) {
        let (way, next) = match self.between {
            Between::Level => (DVec2::X, Between::Plumb),
            Between::Plumb => (DVec2::Y, Between::Level),
            Between::Edges | Between::Points => return,
        };
        let mut to = way;
        if quarters % 2 == 1 {
            self.between = next;
            to = way.perp().abs();
        }
        let [first, _] = &mut self.against;
        *first ^= turned(way, quarters).dot(to) < 0.0;
    }
}

impl Kind {
    fn turn(&mut self, quarters: u8) {
        match self {
            Self::Dimension(own) => own.turn(quarters),
            Self::Angle(own) => own.turn(quarters),
            Self::Round(Round { place, .. }) => *place = turned_place(*place, quarters),
            // A ground plan has no heights.
            Self::Level(_) | Self::Newer => {}
            // What is drawn goes along with its wall and is not turned itself.
            Self::Shape(_)
            | Self::Area(_)
            | Self::Text(_)
            | Self::Note(_)
            | Self::Sign(_)
            | Self::Picture(_) => {}
        }
    }
}

fn is_of_paper(key: &str) -> bool {
    matches!(key.strip_prefix(view_of(key)), Some("/name" | "/north"))
}

/// The key of a dimension line of the program at the side of the paper where it is after some quarter turns.
fn turned_key(key: &str, quarters: u8) -> String {
    let view = view_of(key);
    let rest = key.get(view.len()..).unwrap_or_default();
    if !rest.starts_with("/length/") {
        return key.to_owned();
    }
    let step = |step: &str| {
        for (at, side) in SIDES.into_iter().enumerate() {
            let next = SIDES.into_iter().cycle().nth(at + usize::from(quarters));
            let row = step
                .strip_prefix(side)
                .and_then(|row| row.strip_prefix('-'));
            if let (Some(row), Some(next)) = (row, next) {
                return format!("{next}-{row}");
            }
        }
        let is_odd = quarters % 2 == 1;
        for (old, next) in [
            ("across-up-", "across-right-"),
            ("across-right-", "across-up-"),
        ] {
            if let Some(walls) = step.strip_prefix(old).filter(|_| is_odd) {
                return format!("{next}{walls}");
            }
        }
        step.to_owned()
    };
    let rest: Vec<String> = rest.split('/').map(step).collect();
    format!("{view}{}", rest.join("/"))
}

/// Side numbers survive a rigid motion, not a new order of the corners or a change of shape.
fn same_sides(old: &TimberwallPlan, new: &TimberwallPlan, moved: bool) -> bool {
    if old.closed != new.closed
        || old.backward != new.backward
        || old.points.len() != new.points.len()
    {
        return false;
    }
    if old.points == new.points {
        return true;
    }
    let ([a, b, ..], [c, d, ..]) = (old.points.as_slice(), new.points.as_slice()) else {
        return false;
    };
    // A turn of a square can land on the same corners as a new first corner.
    // Only the command knows which it was. Still check the shape below.
    if !moved
        && let Some(first) = old.points.iter().position(|p| p == c)
        && old
            .points
            .iter()
            .cycle()
            .skip(first)
            .take(new.points.len())
            .eq(&new.points)
    {
        return false;
    }
    let turn = DVec2::from_angle((*d - *c).to_angle() - (*b - *a).to_angle());
    old.points
        .iter()
        .zip(&new.points)
        .all(|(from, to)| turn.rotate(*from - *a).distance(*to - *c) < 1e-5)
}

fn frames(doc: &Doc) -> BTreeMap<u64, (u64, &TimberwallPlan)> {
    doc.constructions
        .iter()
        .filter_map(|own| {
            let Recipe::Timberwall(wall) = &own.recipe else {
                return None;
            };
            Some((u64::from(wall.number), (own.id, wall.as_ref())))
        })
        .collect()
}

/// A new first corner is not a quarter turn. Forget the old sides on this edit,
/// even on deletion: a later frame can have the same number.
pub(super) fn recount_frames(
    plans: &mut [Arc<Drawing>],
    before: &Doc,
    doc: &Doc,
    moved: &BTreeSet<u64>,
) {
    if plans.is_empty() {
        return;
    }
    let (old, new) = (frames(before), frames(doc));
    let mut changed: BTreeSet<_> = old.keys().chain(new.keys()).copied().collect();
    changed.retain(|id| match (old.get(id), new.get(id)) {
        (Some((a, first)), Some((b, last))) => {
            a != b || !same_sides(first, last, moved.contains(a))
        }
        _ => true,
    });
    if changed.is_empty() {
        return;
    }
    let reset = |id: u64| id > WALL_MASK && changed.contains(&(id & WALL_MASK));
    let mut storeys = None;
    for plan in plans {
        let recipes = plan
            .recipes()
            .filter(|(_, recipe)| recipe.get(LIES).is_some());
        let updates = recipes.filter_map(|(source, recipe)| {
            let mut active = recipe.clone();
            if storey::is_level(recipe) {
                storey::follow(
                    &mut active,
                    storeys.get_or_insert_with(|| storey::storeys_now(doc)),
                );
            }
            let now = doc.lies_now(&request_in(&active)?)?;
            let saved = lies_in(recipe);
            if !saved.keys().chain(now.keys()).any(|id| reset(*id)) {
                return None;
            }
            let mut kept = saved.clone();
            kept.retain(|id, _| !reset(*id));
            // Its annotations still refer to the original paper. Carry over this
            // frame's own earlier turn, never the turn of a neighbouring building.
            let then = before.lies_now(&request_in(recipe)?)?;
            let previous = Turned::of(&saved, &then);
            for (id, way) in now {
                if reset(id) {
                    let quarters = previous.frames.get(&(id & WALL_MASK)).copied().unwrap_or(0);
                    kept.insert(id, way - 90.0 * f64::from(quarters));
                }
            }
            (saved != kept).then_some((source, kept))
        });
        let updates: Vec<_> = updates.collect();
        for (source, kept) in updates {
            if let Some(recipe) = Arc::make_mut(plan).recipe_mut(source) {
                write_lies(recipe, kept);
            }
        }
    }
}

impl Doc {
    fn lies_now(&self, request: &Request) -> Option<Lies> {
        let doc = self.at_stage(request.ground.as_ref()?.stage);
        let parts = request.scope.parts_in(&doc);
        let walls = doc.walls_among(&parts);
        let timber = doc.timber_prints_among(|| parts);
        let lie = Lie::along_all(&walls, &timber);
        let angle = |way| (lie.flat(way).to_angle().to_degrees() * 100.0).round() / 100.0;
        let ordinary = walls
            .iter()
            .map(|wall| (u64::from(wall.id.0), angle(direction(wall))));
        let sides = timber.iter().filter_map(|print| {
            let WallKey::Timberwall(number, side) = print.key else {
                return None;
            };
            // Sides are numbered from one. The low word alone belongs to ordinary walls.
            let id = (u64::from(side) << 32) | u64::from(number);
            Some((id, angle(print.way().0)))
        });
        Some(ordinary.chain(sides).collect())
    }
}

impl Session {
    /// The ways of the walls on each ground plan of a drawing, by its sources.
    fn lies_on(&self, drawing: &Drawing) -> BTreeMap<u64, Lies> {
        if drawing.own.is_empty() && drawing.changes.is_empty() {
            return BTreeMap::new();
        }
        let doc = self.history.state();
        let first = drawing.request().map(|own| (1, own));
        let further = drawing.sources.iter();
        let further =
            further.filter_map(|own| Some((own.id, drawing.request_from(own.id, &doc.model)?)));
        let all = first.into_iter().chain(further);
        all.filter_map(|(source, request)| Some((source, doc.lies_now(&request)?)))
            .collect()
    }

    /// A plan with what was done on it by hand as it lies now.
    pub(super) fn as_it_lies(&self, drawing: &Arc<Drawing>) -> Arc<Drawing> {
        let now = self.lies_on(drawing);
        let turns = now.iter().filter_map(|(source, now)| {
            let turned = Turned::of(&lies_in(drawing.recipe_of(*source)?), now);
            (!turned.is_none()).then_some((*source, turned))
        });
        let turns: BTreeMap<u64, Turned> = turns.collect();
        if turns.is_empty() {
            return Arc::clone(drawing);
        }
        let mut next = Drawing::clone(drawing);
        let units = std::cell::OnceCell::new();
        let frame_of = |id| {
            let units = units.get_or_init(|| self.history.state().constructions.units());
            let (kind, number) = units.get(&id)?;
            (*kind == "timberwall").then_some(u64::from(*number))
        };
        let mut by_own: BTreeMap<u64, u8> = BTreeMap::new();
        for own in &mut next.own {
            if let Some(turned) = turns.get(&source_of(&own.view).0) {
                let quarters = turned.of_own(&own.kind, frame_of);
                own.kind.turn(quarters);
                by_own.insert(own.id, quarters);
            }
        }
        for (key, mut change) in std::mem::take(&mut next.changes) {
            let quarters = match id_in(&key) {
                Some(id) => by_own.get(&id).copied(),
                // What stands over a view and the arrow beside it belong to the paper and not to the house.
                None if is_of_paper(&key) => None,
                None => turns.get(&source_of(&key).0).map(|own| own.most),
            };
            let quarters = quarters.unwrap_or(0);
            change.by = turned_place(change.by, quarters);
            for also in &mut change.also {
                *also = turned_key(also, quarters);
            }
            next.changes.insert(turned_key(&key, quarters), change);
        }
        for source in turns.keys() {
            if let (Some(recipe), Some(now)) = (next.recipe_mut(*source), now.get(source)) {
                say_lies(recipe, now);
            }
        }
        Arc::new(next)
    }

    /// Lets a plan remember how its walls lie, if something by hand is on it.
    pub(super) fn remember_lies(&self, next: &mut Drawing) {
        for (source, now) in self.lies_on(next) {
            if let Some(recipe) = next.recipe_mut(source) {
                say_lies(recipe, &now);
            }
        }
    }
}
