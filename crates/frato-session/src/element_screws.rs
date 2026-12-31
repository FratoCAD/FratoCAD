//! The rows of screws between elements that follow from the rules of the walls. They are ordinary joints; this knows
//! which joint is which row, and works all of them out anew at the end of every change.
//! Specification: `docs/specs/element-screws.md`, sections 3 to 5.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, OnceLock};

use frato_command::{CommandError, Message, plural};
use frato_geom::{DVec2, DVec3};
use frato_timber::fastener::refit;
use frato_timber::screw_rows::{Ask, Found, Kept, Lack, Row, RowRule, ScrewRows, Whole};
use frato_timber::{
    Axes, Element, ElementId, Fastener, FastenerKind, FastenerParts, Joint, JointId, JointParams,
    Kind, Model, Role, ScrewHead,
};
use frato_wall::{ScrewBore, ScrewRule, Situation, Wall};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::commands::{model_error, refused};
use crate::constructions::{Construction, Constructions};
use crate::doc::Doc;
use crate::fasteners::belongs_in_the_end;
use crate::foot_battens;
use crate::lifting::overlap;
use crate::older_screws::say_older;
use crate::recipe::{Numbers, Recipe, renumber};
use crate::screw_remarks::{Remark, What, remarks_of, say_new};
use crate::screw_tries::{HeldByHand, Tried, Tries};
use crate::screw_wants::Want;

/// Most rows of a drawing.
const MOST_ROWS: usize = 10_000;
/// Longest key that a file may bring.
const MAX_KEY: usize = 200;
/// What was done by hand to a joint that comes from the limits holds as long as the joint is no further from its old place.
const SAME_PLACE: f64 = 300.0;
/// More than this between a plate and what is below or above it, and they have nothing to do with each other.
const MOST_BETWEEN: f64 = 105.0;
/// So far beside a screw that holds in a seam its sheets are at most.
const SEAM: f64 = 20.0;
/// Two faces at one height are no further apart than this.
const LEVEL: f64 = 1.0;
/// Directions with a larger share than this along each other are the same way.
pub(crate) const PARALLEL: f64 = 0.99;

/// Who says how a row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RowState {
    #[default]
    Rule,
    /// Somebody changed it, and since then it is a joint like any other.
    ByHand,
    /// Somebody deleted it, and none comes back.
    Deleted,
}

/// A row, or that there is none on purpose.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct ScrewRow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joint: Option<JointId>,
    pub situation: Situation,
    #[serde(default)]
    pub state: RowState,
    /// It is driven in the workshop and not on the site.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_in_workshop: bool,
    /// Of a joint that comes from the limits: how far from the start of the wall it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<f64>,
    /// Of a piece of a plate: from where to where on the wall it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<(f64, f64)>,
}

/// What came of each want, for as long as nothing that it was worked out from changes. It is no part of the drawing.
#[derive(Debug, Clone, Default)]
struct Known(Arc<BTreeMap<String, Arc<Kept>>>);

impl PartialEq for Known {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// What there is to say about the rows as they are, once somebody asked. It is no part of the drawing.
#[derive(Debug, Clone, Default)]
struct Told(OnceLock<Arc<Vec<Remark>>>);

impl PartialEq for Told {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// All rows by what they are, see section 5 of the specification.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ElementScrews {
    rows: BTreeMap<String, ScrewRow>,
    told: Told,
    known: Known,
}

// ---- keys ----

/// Without what tells the second row and the pieces of a row apart.
pub(crate) fn base_of(key: &str) -> &str {
    let mut key = key;
    for mark in ["/p", "/r"] {
        if let Some((before, number)) = key.rsplit_once(mark)
            && is_count(number)
        {
            key = before;
        }
    }
    key
}

fn is_count(text: &str) -> bool {
    text.len() <= 9 && !text.starts_with('0') && text.parse::<u32>().is_ok()
}

/// Whether it is the row of a joint that comes from the limits: another one can get its number.
fn is_counted(key: &str) -> bool {
    let name = base_of(key).rsplit('/').next();
    key.starts_with("joint/") && name.is_some_and(|name| name.starts_with('a'))
}

fn key_of(base: &str, row: &Row) -> String {
    let second = if row.line == 2 { "/r2" } else { "" };
    match row.piece {
        0 | 1 => format!("{base}{second}"),
        piece => format!("{base}{second}/p{piece}"),
    }
}

/// The end of a wall as it stands in a key, such as `w2-start`.
fn wall_end(step: &str) -> Option<(u32, &str)> {
    let (wall, end) = step.split_once('-')?;
    matches!(end, "start" | "end").then_some((wall_in(wall)?, end))
}

fn wall_in(step: &str) -> Option<u32> {
    let number = step.strip_prefix('w')?;
    number.parse().ok().filter(|_| is_count(number))
}

/// The walls that a key names; none if it is no key.
pub(crate) fn walls_in(key: &str) -> Option<Vec<u32>> {
    let steps: Vec<&str> = base_of(key).split('/').collect();
    let is_joint = |name: &str| name.strip_prefix(['j', 'a']).is_some_and(is_count);
    match *steps.as_slice() {
        ["joint", wall, name] | ["joint", wall, "g", name] if is_joint(name) => {
            Some(vec![wall_in(wall)?])
        }
        ["corner", one, other] => Some(vec![wall_end(one)?.0, wall_end(other)?.0]),
        ["tee", guest, host] => Some(vec![wall_end(guest)?.0, wall_in(host)?]),
        ["foot" | "on_wall" | "head", wall, piece] | ["foot", wall, "g", piece]
            if is_count(piece) =>
        {
            Some(vec![wall_in(wall)?])
        }
        ["batten_floor" | "batten_plate", wall, ref name @ ..] if foot_battens::is_name(name) => {
            Some(vec![wall_in(wall)?])
        }
        _ => None,
    }
}

/// The key of the same row at walls with other numbers; none if one of its walls has none.
fn renamed(key: &str, numbers: &Numbers) -> Option<String> {
    let base = base_of(key);
    let behind = key.get(base.len()..)?;
    if base.starts_with("batten_") {
        return Some(foot_battens::renamed_row(base, numbers)? + behind);
    }
    let steps = base.split('/').map(|step| {
        if wall_in(step).is_some() || wall_end(step).is_some() {
            renumber(step, "w", "wall", numbers)
        } else {
            Some(step.to_owned())
        }
    });
    let mut steps: Vec<String> = steps.collect::<Option<_>>()?;
    if let [word, ends @ ..] = steps.as_mut_slice()
        && word == "corner"
    {
        ends.sort_by_key(|step| wall_end(step).map(|(wall, end)| (wall, end.to_owned())));
    }
    Some(steps.join("/") + behind)
}

// ---- what is kept ----

impl ElementScrews {
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &ScrewRow)> {
        self.rows.iter().map(|(key, row)| (key.as_str(), row))
    }

    /// The joints that the rule sets. Nobody has to look after them.
    pub fn by_rule(&self) -> BTreeSet<JointId> {
        let rows = self.rows.values();
        let rows = rows.filter(|row| row.state == RowState::Rule);
        rows.filter_map(|row| row.joint).collect()
    }

    /// Somebody changed the joint: from now on it is like any other.
    pub fn changed_by_hand(&mut self, joint: JointId) {
        self.mark(joint, RowState::ByHand);
    }

    /// Somebody deleted the joint: the rule makes none in its place.
    pub fn deleted_by_hand(&mut self, joint: JointId) {
        self.mark(joint, RowState::Deleted);
    }

    fn mark(&mut self, joint: JointId, state: RowState) {
        let mut rows = self.rows.values_mut();
        if let Some(row) = rows.find(|row| row.joint == Some(joint)) {
            row.state = state;
            if state == RowState::Deleted {
                row.joint = None;
            }
        }
    }

    /// Gives rows that were changed or deleted by hand back to the rule. The joints of the former go with the next step.
    pub fn follow_again(&mut self, mut is_meant: impl FnMut(&str, &ScrewRow) -> bool) -> usize {
        let mut count = 0;
        for (key, row) in &mut self.rows {
            if row.state != RowState::Rule && is_meant(key, row) {
                row.state = RowState::Rule;
                count += 1;
            }
        }
        count
    }

    /// The rows of copied walls: those of `from` whose walls and joints have new numbers.
    pub fn copied(from: &Self, numbers: &Numbers, joints: &HashMap<JointId, JointId>) -> Self {
        let rows = from.rows.iter().filter_map(|(key, row)| {
            let joint = match row.joint {
                Some(joint) => Some(*joints.get(&joint)?),
                None => None,
            };
            let row = ScrewRow {
                joint,
                ..row.clone()
            };
            Some((renamed(key, numbers)?, row))
        });
        Self {
            rows: rows.collect(),
            ..Self::default()
        }
    }

    /// Takes in rows that are there already. None of them has the key of another one.
    pub fn append(&mut self, mut more: Self) {
        self.rows.append(&mut more.rows);
    }

    /// Forgets the rows of walls and joints that are not there.
    pub fn prune(&mut self, model: &Model, constructions: &Constructions) {
        let walls = walls_of(constructions);
        self.rows.retain(|key, row| {
            let own = walls_in(key).unwrap_or_default();
            let is_there = |joint: JointId| model.joint(joint).is_some();
            own.iter().all(|wall| walls.contains(wall))
                && row.joint.map_or(row.state == RowState::Deleted, is_there)
        });
    }

    pub fn to_file(&self) -> Value {
        if self.rows.is_empty() {
            Value::Null
        } else {
            json!(self.rows)
        }
    }

    /// Reads the rows of a file. What makes no sense is left out, and its joint is a joint like any other.
    pub fn from_file(value: &Value, model: &Model, constructions: &Constructions) -> Self {
        let mut taken: BTreeSet<JointId> = constructions.iter().flat_map(|c| c.joints()).collect();
        let entries = value.as_object().into_iter().flatten().take(MOST_ROWS);
        let rows = entries.filter_map(|(key, value)| {
            let row = ScrewRow::deserialize(value).ok()?;
            let is_key = key.len() <= MAX_KEY && walls_in(key).is_some();
            let is_sound = match row.joint {
                Some(joint) => {
                    let is_screw = model.joint(joint).is_some_and(|joint| {
                        matches!(&joint.params, JointParams::Fastener(row) if row.parts.kind == FastenerKind::Screw)
                    });
                    row.state != RowState::Deleted && is_screw && taken.insert(joint)
                }
                None => row.state == RowState::Deleted,
            };
            let is_sound = is_sound
                && row.place.is_none_or(f64::is_finite)
                && row.span.is_none_or(|(from, to)| from.is_finite() && to.is_finite())
                && (ScrewRule::preset(row.situation).is_some()
                    || Situation::BATTENS.contains(&row.situation));
            (is_key && is_sound).then(|| (key.clone(), row))
        });
        let mut own = Self {
            rows: rows.collect(),
            ..Self::default()
        };
        own.prune(model, constructions);
        own
    }
}

fn walls_of(constructions: &Constructions) -> BTreeSet<u32> {
    let walls = constructions.iter().filter_map(|own| match &own.recipe {
        Recipe::Walls(plan) => Some(plan.set.walls.iter().map(|wall| wall.id.0)),
        _ => None,
    });
    walls.flatten().collect()
}

// ---- what the rows have to do with ----

/// A level timber or a sheet: what it covers from above, and from where to where it is thick.
struct Flat {
    id: ElementId,
    outline: Vec<DVec2>,
    low: f64,
    high: f64,
}

impl Flat {
    fn of(id: ElementId, element: &Element) -> Option<Self> {
        let own = element.own_bounds()?;
        let frame = &element.frame;
        let axes = [frame.x(), frame.y(), frame.z()];
        let up = axes.iter().position(|axis| axis.z.abs() > 1.0 - 1e-9)?;
        if up == 0 && matches!(element.kind, Kind::Beam { .. }) {
            return None;
        }
        let (min, max) = (own.min.to_array(), own.max.to_array());
        // Round the outline, at the lower and the upper side.
        let around = [(false, false), (true, false), (true, true), (false, true)];
        let corner = |(one, other): (bool, bool), top: bool| {
            let mut far = [one, other].into_iter();
            let local = std::array::from_fn(|axis| {
                let is_far = if axis == up {
                    top
                } else {
                    far.next() == Some(true)
                };
                let end = if is_far { max } else { min };
                end.get(axis).copied().unwrap_or_default()
            });
            frame.point_to_world(DVec3::from_array(local))
        };
        let heights = [false, true].map(|top| corner((false, false), top).z);
        let [one, other] = heights;
        Some(Self {
            id,
            outline: around.map(|at| corner(at, false).truncate()).to_vec(),
            low: one.min(other),
            high: one.max(other),
        })
    }

    fn covers(&self, other: &Self) -> bool {
        overlap(&self.outline, &other.outline)
    }
}

/// What walls stand on and what lies on them.
#[derive(Default)]
pub(crate) struct Around {
    /// The timbers and the sheets of floors.
    joists: Vec<Flat>,
    sheets: Vec<Flat>,
    /// The upper plates of walls that stand level, with the number of the wall.
    plates: Vec<(u32, Flat)>,
}

impl Around {
    pub fn of(doc: &Doc) -> Self {
        let mut own = Self::default();
        let flat = |id: ElementId| Flat::of(id, is_meant(doc, id)?);
        for construction in doc.constructions.iter() {
            match &construction.recipe {
                Recipe::Floor(_) => {
                    let cladding: BTreeSet<ElementId> =
                        construction.cladding().map(|(id, _)| id).collect();
                    for (_, id) in construction.part_keys() {
                        let is_beam = doc.model.element(id).is_some_and(|element| {
                            matches!(element.kind, Kind::Beam { .. }) && !cladding.contains(&id)
                        });
                        let list = if is_beam {
                            &mut own.joists
                        } else {
                            &mut own.sheets
                        };
                        list.extend(flat(id));
                    }
                }
                Recipe::Walls(plan) => {
                    let plates = construction.part_keys().filter(|(key, _)| {
                        let name = key.rsplit('/').next();
                        name.is_some_and(|name| name.starts_with("top-plate"))
                    });
                    let plates =
                        plates.filter_map(|(key, id)| Some((plan.wall_of(key)?, flat(id)?)));
                    own.plates.extend(plates);
                }
                _ => {}
            }
        }
        own
    }

    /// The sheets of floors that a screw of this length goes into from here straight down. In a seam that are those beside it.
    pub fn below(&self, head: DVec3, length: f64) -> Vec<ElementId> {
        let within = |by: f64| -> Vec<ElementId> {
            let near = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                .map(|(x, y)| head.truncate() + DVec2::new(x, y) * by);
            let sheets = self.sheets.iter().filter(|own| {
                own.high <= head.z + LEVEL
                    && own.high >= head.z - length
                    && overlap(&own.outline, &near)
            });
            sheets.map(|own| own.id).collect()
        };
        let met = within(LEVEL);
        if met.is_empty() {
            within(SEAM + LEVEL)
        } else {
            met
        }
    }

    /// The sheets of floors in the gap between two heights there, each with what of its thickness lies in it.
    fn between<'a>(
        &'a self,
        over: &'a Flat,
        (low, high): (f64, f64),
    ) -> impl Iterator<Item = (ElementId, (f64, f64))> + 'a {
        let sheets = self.sheets.iter();
        sheets
            .map(move |sheet| (sheet, (sheet.low.max(low), sheet.high.min(high))))
            .filter(|(sheet, (low, high))| high - low > 1e-6 && sheet.covers(over))
            .map(|(sheet, span)| (sheet.id, span))
    }

    /// How much of the gap between two heights sheets of floors fill there.
    fn filled(&self, over: &Flat, gap: (f64, f64)) -> f64 {
        let mut spans: Vec<(f64, f64)> = self.between(over, gap).map(|own| own.1).collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut sum, mut reached) = (0.0, f64::MIN);
        for (low, high) in spans {
            sum += (high - low.max(reached)).max(0.0);
            reached = reached.max(high);
        }
        sum
    }
}

/// The part, if it is one that a screw may hold.
fn is_meant(doc: &Doc, id: ElementId) -> Option<&Element> {
    let element = doc.model.element(id)?;
    (doc.role(element) == Role::Production).then_some(element)
}

pub(crate) fn row_rule(rule: &ScrewRule) -> RowRule {
    let mut parts = FastenerParts::new(FastenerKind::Screw, rule.diameter);
    parts.length = rule.length;
    parts.screw_head = Some(match rule.head {
        frato_wall::ScrewHead::Countersunk => ScrewHead::Countersunk,
        frato_wall::ScrewHead::Flange => ScrewHead::Flange,
    });
    // Above 6 mm a screw is bored for without a word.
    (parts.hole, parts.thread_hole) = match rule.bore() {
        ScrewBore::None => (Some(0.0), Some(0.0)),
        ScrewBore::First => ((rule.diameter <= 6.0).then_some(rule.diameter), Some(0.0)),
        ScrewBore::Both => ((rule.diameter <= 6.0).then_some(rule.diameter), None),
    };
    RowRule {
        parts,
        spacing: rule.spacing,
        ends: rule.ends,
        has_two_rows: rule.rows > 1,
        is_staggered: rule.is_staggered,
    }
}

// ---- working them out ----

/// A row where the rule wants it.
pub(crate) struct Placed<'a> {
    pub want: &'a Want,
    pub row: Row,
    /// The timbers that may hold the thread. All others are below the head or between.
    pub last: BTreeSet<ElementId>,
}

/// All that follows from the rules, and what of the marks still counts.
pub(crate) struct Worked<'a> {
    pub wants: Vec<&'a Want>,
    pub rows: BTreeMap<String, Placed<'a>>,
    pub remarks: Vec<Remark>,
    pub known: BTreeMap<String, Arc<Kept>>,
}

fn has_wants(doc: &Doc) -> bool {
    doc.constructions.iter().any(|own| !own.screws.is_empty())
}

/// Each row keeps clear of those before it.
const ORDER: [Situation; 9] = [
    Situation::Head,
    Situation::Joint,
    Situation::InnerCorner,
    Situation::Corner,
    Situation::Tee,
    Situation::Foot,
    Situation::OnWall,
    Situation::BattenFloor,
    Situation::BattenPlate,
];

/// What the rules want in this drawing. Rows in `marks` that are not left to the rule are not set, and nothing keeps
/// clear of where they would be; `out` are joints that count for nothing. `is_said` if somebody wants to know what there is
/// to say about them.
fn work_out<'a>(
    doc: &'a Doc,
    marks: &BTreeMap<String, ScrewRow>,
    out: &BTreeSet<JointId>,
    is_said: bool,
) -> Worked<'a> {
    let walls = doc.constructions.iter();
    let wants = walls.flat_map(|own| own.screws.iter().map(move |want| (own, want)));
    let mut wants: Vec<(&Construction, &Want)> = wants.collect();
    wants.sort_by_key(|(_, want)| {
        let place = ORDER.iter().position(|own| *own == want.situation);
        (place, want.key.as_str())
    });
    let is_open = |want: &Want| want.first.is_empty() || want.second.is_empty();
    let around = wants.iter().any(|(_, want)| is_open(want));
    let around = if around {
        Around::of(doc)
    } else {
        Around::default()
    };
    let mut by_hand: BTreeMap<&str, Vec<(&str, &ScrewRow)>> = BTreeMap::new();
    for (key, row) in marks.iter().filter(|(_, row)| row.state != RowState::Rule) {
        by_hand.entry(base_of(key)).or_default().push((key, row));
    }
    let hand = marks.values().filter(|row| row.state == RowState::ByHand);
    let hand = hand.filter_map(|row| doc.model.joint(row.joint?));
    let hand: Vec<(JointId, &Fastener)> = hand
        .filter_map(|joint| match &joint.params {
            JointParams::Fastener(row) if joint.enabled => Some((joint.id, row.as_ref())),
            _ => None,
        })
        .collect();
    let known = &doc.element_screws.known.0;
    let mut finder = ScrewRows::new(&doc.model, out);
    let mut worked = Worked {
        wants: wants.iter().map(|(_, want)| *want).collect(),
        rows: BTreeMap::new(),
        remarks: Vec::new(),
        known: BTreeMap::new(),
    };
    let held = OnceCell::new();
    let mut for_all = Vec::new();
    for &(construction, want) in &wants {
        let ask = match ask(doc, construction, want, &around) {
            Asked::Row(ask) => ask,
            Asked::None(what) => {
                let own = Remark::new(doc, want, what, &Tried::default());
                worked.remarks.push(own);
                continue;
            }
            Asked::Nothing => continue,
        };
        let own = by_hand
            .get(want.key.as_str())
            .map_or(&[][..], Vec::as_slice);
        // What somebody left in these timbers is in nobody's way: where it stands, no other row comes.
        let holds =
            |all: &[ElementId], row: &Fastener| all.iter().any(|id| row.elements.contains(id));
        let hand = hand.iter();
        let hand = hand.filter(|(_, row)| holds(&ask.first, row) && holds(&ask.second, row));
        let hand: Vec<&(JointId, &Fastener)> = hand.collect();
        let mut ignored: Vec<JointId> = own.iter().filter_map(|(_, row)| row.joint).collect();
        ignored.extend(hand.iter().map(|(id, _)| *id));
        ignored.sort_unstable();
        ignored.dedup();
        let last: BTreeSet<ElementId> = ask.second.iter().copied().collect();
        let ask = Ask { ignored, ..*ask };
        let ends = [ask.first.clone(), ask.second.clone()];
        let look = |ask: Ask| finder.look_again(ask, row_rule(&want.rule), known.get(&want.key));
        let mut kept = look(ask.clone());
        let mut rows = kept.found.rows.clone();
        let taken = match want.situation {
            Situation::BattenFloor => taken(&doc.model, want, &kept.found, own),
            _ => Vec::new(),
        };
        let is_joined = is_joined(want, &kept.found, own, marks, &taken);
        if is_joined {
            let without = taken.iter().map(|(at, _)| (at - LEVEL, at + LEVEL));
            let without = without.collect();
            kept = look(Ask { without, ..ask });
            rows.clone_from(&kept.found.rows);
            // Those by hand keep their keys.
            let is_free = |piece: &u32| {
                let key = |row: &Row| {
                    let mut row = row.clone();
                    row.piece = *piece;
                    key_of(&want.key, &row)
                };
                let mut hand = own.iter().filter(|(_, row)| row.state == RowState::ByHand);
                let key = kept.found.rows.first().map(key);
                !hand.any(|(own, _)| key.as_deref() == Some(*own))
            };
            for (row, piece) in rows.iter_mut().zip((1..).filter(is_free)) {
                row.piece = piece;
            }
        }
        worked.known.insert(want.key.clone(), Arc::clone(&kept));
        let found = &kept.found;
        let is_second = |key: &str| key.contains("/r2");
        let was_rule = |line: &bool| {
            let mut pieces = marks
                .range(want.key.clone()..)
                .take_while(|(key, _)| key.starts_with(&want.key));
            pieces.any(|(key, row)| {
                base_of(key) == want.key && is_second(key) == *line && row.state == RowState::Rule
            })
        };
        // Where a row falls into pieces for want of a sheet, somebody has decided about all of them who decided about each
        // that was there.
        let is_decided = found.is_air.is_some() && !own.is_empty() && !was_rule(&false);
        // Which piece was deleted is known only as long as there are pieces.
        let counts =
            |state: RowState| !is_joined || found.is_air.is_some() && state == RowState::Deleted;
        let is_open = |row: &&Row| {
            let key = key_of(&want.key, row);
            let mut marked = own.iter();
            !is_decided
                && !marked.any(|(own, row)| *own == key && counts(row.state))
                && !hand
                    .iter()
                    .any(|(_, own)| is_in_place(&doc.model, own, row))
        };
        let open: Vec<Row> = rows.iter().filter(is_open).cloned().collect();
        // Where somebody decided there is nothing to say, but for the rest of the place.
        let lines = if want.rule.rows > 1 && found.is_single.is_none() {
            &[false, true][..]
        } else {
            &[false][..]
        };
        let has_line = |second: &bool| own.iter().any(|(key, _)| is_second(key) == *second);
        let mut lines = lines.iter();
        // Who screwed them together in another way knows that no rule could.
        let is_held = || {
            let [first, second] = &ends;
            let held = held.get_or_init(|| HeldByHand::of(doc, out));
            held.is_between(|id| first.contains(&id), |id| second.contains(&id))
        };
        let is_told = !open.is_empty() || lines.any(|line| !has_line(line) || was_rule(line));
        if is_said && is_told && !(found.rows.is_empty() && is_held()) {
            let is_partly = !found.rows.is_empty() || !hand.is_empty();
            let left = Found {
                rows: open.clone(),
                ..found.clone()
            };
            let tried = if left.lacks.is_empty() {
                Tried::default()
            } else {
                let mut tries = Tries {
                    doc,
                    around: &around,
                    wants: &wants,
                    known,
                    kept: &mut worked.known,
                    rows: &worked.rows,
                    for_all: &mut for_all,
                };
                tries.of(&mut finder, (construction, want), &left, is_partly)
            };
            let said = remarks_of(doc, want, &left, is_partly, &tried);
            worked.remarks.extend(said);
        }
        for row in open {
            let key = key_of(&want.key, &row);
            finder.place(&row);
            let last = last.clone();
            worked.rows.insert(key, Placed { want, row, last });
        }
    }
    worked
}

/// Whether a row down into a floor was in other pieces when somebody changed or deleted one of them, as before a sheet came
/// on the joists. What was done to a piece is then not about the one that has its key now.
fn is_joined(
    want: &Want,
    found: &Found,
    by_hand: &[(&str, &ScrewRow)],
    marks: &BTreeMap<String, ScrewRow>,
    taken: &[(f64, bool)],
) -> bool {
    if want.situation != Situation::BattenFloor || by_hand.is_empty() {
        return false;
    }
    let keys: BTreeSet<String> = found
        .rows
        .iter()
        .map(|row| key_of(&want.key, row))
        .collect();
    let pieces = marks
        .range(want.key.clone()..)
        .take_while(|(key, _)| key.starts_with(&want.key));
    let of_rule =
        pieces.filter(|(key, row)| base_of(key) == want.key && row.state == RowState::Rule);
    let of_rule: Vec<&String> = of_rule.map(|(key, _)| key).collect();
    let is_lost = of_rule.iter().any(|key| !keys.contains(*key));
    is_lost && by_hand.iter().any(|(key, _)| keys.contains(*key))
        // As long as there are pieces, who changed or deleted all of them gets no further ones.
        || (found.is_air.is_none() || !of_rule.is_empty()) && taken.iter().any(|(_, is_other)| *is_other)
}

/// Where the screws of a row stand along a direction.
pub(crate) fn places_of(model: &Model, row: &Fastener, along: DVec3) -> Vec<f64> {
    let axes = row.world_axes(model);
    let places = axes.map(|axes| {
        let place = move |at| (axes.start + axes.step * f64::from(at)).dot(along);
        (0..axes.count).map(place)
    });
    places.into_iter().flatten().collect()
}

/// The places of a row that the screws of changed pieces take: each the one nearest to it. And whether that is in a piece
/// with another key.
fn taken(
    model: &Model,
    want: &Want,
    found: &Found,
    by_hand: &[(&str, &ScrewRow)],
) -> Vec<(f64, bool)> {
    let along = want.along.normalize_or_zero();
    let set = found.rows.iter().flat_map(|row| {
        let key = key_of(&want.key, row);
        let places = places_of(model, &row.fastener, along).into_iter();
        places.map(move |at| (at, key.clone()))
    });
    let set: Vec<(f64, String)> = set.collect();
    let mut taken = Vec::new();
    for (key, row) in by_hand {
        let joint = row.joint.filter(|_| row.state == RowState::ByHand);
        let joint = joint.and_then(|id| model.joint(id));
        let Some(JointParams::Fastener(row)) = joint.map(|own| &own.params) else {
            continue;
        };
        let room = room_of(row, want.rule.spacing);
        taken.extend(places_of(model, row, along).into_iter().filter_map(|at| {
            let away = |own: &&(f64, String)| (own.0 - at).abs();
            let nearest = set.iter().min_by(|a, b| away(a).total_cmp(&away(b)));
            let (place, own) = nearest.filter(|own| away(own) < room)?;
            Some((*place, own != key))
        }));
    }
    taken
}

/// Closer than this to a changed screw no other one of the rule is set.
pub(crate) fn room_of(row: &Fastener, spacing: f64) -> f64 {
    (12.0 * row.parts.diameter).min(spacing / 2.0)
}

/// Whether a row by hand stands in the same two timbers on the line of another one, and at least partly beside it.
fn is_in_place(model: &Model, hand: &Fastener, row: &Row) -> bool {
    let (Some(own), Some(other)) = (hand.world_axes(model), row.fastener.world_axes(model)) else {
        return false;
    };
    let is_there = |id: ElementId| hand.elements.contains(&id);
    let (along, into) = (
        other.step.normalize_or_zero(),
        other.direction.normalize_or_zero(),
    );
    let away = (own.start - other.start).dot(along.cross(into)).abs();
    let (d, e) = (hand.parts.diameter, row.fastener.parts.diameter);
    let ends = |axes: &Axes| {
        let start = axes.start.dot(along);
        let end = start + axes.step.dot(along) * f64::from(axes.count.saturating_sub(1));
        (start.min(end), start.max(end))
    };
    let ((from, to), (low, high)) = (ends(&own), ends(&other));
    is_there(row.first)
        && is_there(row.second)
        && own.direction.normalize_or_zero().dot(into).abs() > PARALLEL
        // Closer than this, no second screw goes beside one.
        && away < f64::midpoint(d, e) + e
        && from <= high
        && to >= low
}

enum Asked {
    Row(Box<Ask>),
    /// A wall that stands on nothing that holds a screw, and why.
    None(What),
    /// There is nothing to be screwed, or another situation is meant.
    Nothing,
}

/// The timbers that a row would hold together, if there are any.
pub(crate) fn asked_row(
    doc: &Doc,
    construction: &Construction,
    want: &Want,
    around: &Around,
) -> Option<Ask> {
    match ask(doc, construction, want, around) {
        Asked::Row(ask) => Some(*ask),
        Asked::None(_) | Asked::Nothing => None,
    }
}

/// The timbers of a want as they are in the drawing.
fn ask(doc: &Doc, construction: &Construction, want: &Want, around: &Around) -> Asked {
    let ids = |keys: &[String]| -> Vec<ElementId> {
        let ids = keys.iter().filter_map(|key| construction.part(key));
        ids.filter(|id| is_meant(doc, *id).is_some()).collect()
    };
    let mut ask = Ask {
        direction: want.direction,
        along: want.along,
        first: ids(&want.first),
        second: ids(&want.second),
        through: ids(&want.through),
        between: want.between,
        without: want.without.clone(),
        whole: match want.situation {
            Situation::BattenFloor => Some(Whole::Open),
            Situation::BattenPlate => Some(Whole::Between),
            _ => None,
        },
        ..Ask::default()
    };
    if Situation::BATTENS.contains(&want.situation) && ask.first.is_empty() {
        // Somebody took the timber away.
        return Asked::Nothing;
    }
    let flat = |all: &[ElementId]| -> Option<Flat> {
        let id = *all.first()?;
        Flat::of(id, doc.model.element(id)?)
    };
    let is_other = want.rule.is_from_other;
    if want.second.is_empty() {
        let Some(plate) = flat(&ask.first) else {
            return Asked::Nothing;
        };
        let is_below = |own: &&Flat| {
            own.high <= plate.low + LEVEL
                && own.high >= plate.low - MOST_BETWEEN
                && own.covers(&plate)
        };
        let joists: Vec<&Flat> = around.joists.iter().filter(is_below).collect();
        let is_on_floor = !joists.is_empty();
        let below: Vec<&Flat> = if is_on_floor {
            joists
        } else {
            let others = around.plates.iter().filter(|(wall, _)| *wall != want.by);
            let plates: Vec<&(u32, Flat)> = others.filter(|(_, plate)| is_below(&plate)).collect();
            // Of each wall only the plate that lies on top.
            let is_covered = |(wall, own): &(u32, Flat)| {
                let mut others = plates.iter();
                others.any(|(other, plate)| {
                    other == wall && plate.high > own.high + LEVEL && plate.covers(own)
                })
            };
            let top = plates.iter().filter(|own| !is_covered(own));
            top.map(|(_, plate)| plate).collect()
        };
        if want.situation == Situation::BattenFloor && !is_on_floor {
            // Between two joists it holds in what lies on them.
            let gap = (plate.low - MOST_BETWEEN, plate.low);
            ask.between = around.filled(&plate, gap);
            ask.sheets = around.between(&plate, gap).map(|own| own.0).collect();
            if ask.between < LEVEL {
                let middle =
                    (plate.outline.iter().sum::<DVec2>()) / plate.outline.len().max(1) as f64;
                let has_floor =
                    foot_battens::has_floor(&doc.constructions, middle.extend(plate.low));
                return Asked::None(match has_floor {
                    true => What::Lack(Lack::NoSecond),
                    false => What::NoTimber,
                });
            }
            return Asked::Row(Box::new(ask));
        }
        match (want.situation, below.is_empty(), is_on_floor) {
            (Situation::Foot, true, _) => return Asked::None(What::NoTimber),
            (Situation::Foot | Situation::BattenFloor, false, true)
            | (Situation::OnWall, false, false) => {}
            _ => return Asked::Nothing,
        }
        let top = below.iter().map(|own| own.high).fold(f64::MIN, f64::max);
        ask.between = around.filled(&plate, (top, plate.low));
        if want.situation == Situation::BattenFloor {
            let sheets = around.between(&plate, (top, plate.low));
            ask.sheets = sheets.map(|own| own.0).collect();
        }
        ask.second = below.into_iter().map(|own| own.id).collect();
        ask.carried = (want.situation != Situation::BattenFloor).then_some(plate.id);
    } else if want.first.is_empty() {
        let Some(plate) = flat(&ask.second) else {
            return Asked::Nothing;
        };
        let above: Vec<&Flat> = around
            .joists
            .iter()
            .filter(|own| {
                own.low >= plate.high - LEVEL
                    && own.low <= plate.high + MOST_BETWEEN
                    && own.covers(&plate)
            })
            .collect();
        if above.is_empty() {
            return Asked::Nothing;
        }
        let low = above.iter().map(|own| own.low).fold(f64::MAX, f64::min);
        ask.between = around.filled(&plate, (plate.high, low));
        ask.is_free = !is_other;
        if !is_other {
            // The head lies on the sheet, which is there before the wall above.
            let is_over = |sheet: &&Flat| {
                let mut own = above.iter();
                own.any(|own| (sheet.low - own.high).abs() <= LEVEL && sheet.covers(own))
                    && sheet.covers(&plate)
            };
            let sheets = around.sheets.iter().filter(is_over);
            ask.over = sheets.map(|sheet| sheet.id).collect();
        }
        ask.first = above.into_iter().map(|own| own.id).collect();
    }
    if is_other {
        std::mem::swap(&mut ask.first, &mut ask.second);
        ask.direction = -ask.direction;
    }
    Asked::Row(Box::new(ask))
}

// ---- the step at the end of every change ----

/// What becomes of the rows that are there, before new ones are looked for.
#[derive(Default)]
struct Settled {
    rows: BTreeMap<String, ScrewRow>,
    /// Joints that go in any case.
    gone: Vec<JointId>,
    /// Rows by hand that the rule sets again.
    again: usize,
    /// Marks at a joint of elements that is at another place now, and at a piece of a plate that is not there any more.
    moved: usize,
    homeless: usize,
}

impl Settled {
    /// The joints that count for nothing while new rows are looked for.
    fn out(&self) -> BTreeSet<JointId> {
        let rule = self.rows.values();
        let rule = rule.filter(|row| row.state == RowState::Rule);
        let joints = rule.filter_map(|row| row.joint);
        joints.chain(self.gone.iter().copied()).collect()
    }
}

/// Walls whose start is at another place while what is in them stayed, and how far it went along the wall.
fn moved_starts<'a>(
    before: impl Iterator<Item = &'a Recipe>,
    after: &Constructions,
) -> BTreeMap<u32, f64> {
    fn walls(recipe: &Recipe) -> &[Wall] {
        match recipe {
            Recipe::Walls(plan) => &plan.set.walls,
            _ => &[],
        }
    }
    let after: BTreeMap<_, _> = after
        .iter()
        .flat_map(|own| walls(&own.recipe))
        .map(|wall| (wall.id, wall))
        .collect();
    let moved = before.flat_map(walls).filter_map(|old| {
        let new = after.get(&old.id)?;
        let by = crate::neighbours::start_shift(old, new.start, new.end);
        (by != 0.0).then_some((old.id.0, by))
    });
    moved.collect()
}

/// After walls were worked out anew: places are counted from the start of the wall, so they are other numbers if that went.
pub(crate) fn go_with_starts(before: &[Arc<Construction>], doc: &mut Doc) {
    let recipes = before.iter().map(|own| &own.recipe);
    let moved = moved_starts(recipes, &doc.constructions);
    if moved.is_empty() {
        return;
    }
    for (key, row) in &mut doc.element_screws.rows {
        // Only single-wall rows carry a measure along the wall. A corner or tee has no such owner.
        if let Some(walls) = walls_in(key)
            && let [wall] = walls.as_slice()
            && let Some(by) = moved.get(wall)
        {
            row.place = row.place.map(|at| at - by);
            row.span = row.span.map(|(from, to)| (from - by, to - by));
        }
    }
}

/// The wants of a drawing by their keys, each with what its timbers belong to.
struct Wanted<'a>(BTreeMap<&'a str, (&'a Construction, &'a Want)>);

impl<'a> Wanted<'a> {
    fn of(doc: &'a Doc) -> Self {
        let all = doc.constructions.iter();
        let all = all.flat_map(|own| own.screws.iter().map(move |want| (own, want)));
        Self(
            all.map(|(own, want)| (want.key.as_str(), (own, want)))
                .collect(),
        )
    }

    fn want(&self, key: &str) -> Option<&'a Want> {
        self.0.get(base_of(key)).map(|(_, want)| *want)
    }

    /// Whether a joint holds the timbers of a want, as far as these are known without looking around.
    fn is_held(&self, base: &str, joint: &Joint) -> bool {
        let Some((construction, want)) = self.0.get(base) else {
            return false;
        };
        let elements = joint.elements();
        let holds = |keys: &[String]| {
            let mut ids = keys.iter().filter_map(|key| construction.part(key));
            keys.is_empty() || ids.any(|id| elements.contains(&id))
        };
        holds(&want.first) && holds(&want.second)
    }

    /// The plate that a want at one piece of a plate is about.
    fn plate(&self, base: &str) -> Option<ElementId> {
        let (construction, want) = self.0.get(base).filter(|(_, want)| want.span.is_some())?;
        let own = match want.situation {
            Situation::Head => &want.second,
            _ => &want.first,
        };
        construction.part(own.first()?)
    }

    /// The other pieces, or the other joints, of the same wall in the same situation.
    fn beside(&self, base: &str) -> impl Iterator<Item = &'a Want> {
        let family = family_of(base).to_owned();
        let all = self.0.iter();
        let all = all.filter(move |(key, _)| family_of(key) == family);
        all.map(|(_, (_, want))| *want)
    }
}

/// The key of a piece without its number.
fn family_of(base: &str) -> &str {
    match base.split('/').next() {
        Some("joint" | "foot" | "on_wall" | "head") => {
            base.rsplit_once('/').map_or(base, |(family, _)| family)
        }
        Some("batten_floor" | "batten_plate") => {
            let mut steps = base.match_indices('/').map(|(at, _)| at);
            steps.nth(1).and_then(|at| base.get(..at)).unwrap_or(base)
        }
        _ => base,
    }
}

/// Which want each place with marks belongs to now: what somebody did hangs on the place and not on its number.
/// `None` is a mark whose place is no more.
fn homes<'a>(doc: &'a Doc, wanted: &Wanted<'_>) -> BTreeMap<&'a str, Option<String>> {
    let mut marked: BTreeMap<&str, Vec<&ScrewRow>> = BTreeMap::new();
    for (key, row) in doc.element_screws.iter() {
        if row.state != RowState::Rule {
            marked.entry(base_of(key)).or_default().push(row);
        }
    }
    let mut homes = BTreeMap::new();
    let mut taken: BTreeSet<String> = BTreeSet::new();
    // A row at a joint is where its timbers are.
    let has_span = |rows: &[&ScrewRow]| rows.iter().any(|row| row.span.is_some());
    for (base, rows) in marked.iter().filter(|(_, rows)| !has_span(rows)) {
        let joints = rows.iter().filter_map(|row| doc.model.joint(row.joint?));
        let joints: Vec<&Joint> = joints.collect();
        let is_held = |key: &str| joints.iter().any(|joint| wanted.is_held(key, joint));
        let mut others = wanted.beside(base).map(|want| want.key.as_str());
        let home = match is_held(base) {
            true => Some(*base),
            false => others.find(|key| is_held(key)),
        };
        if let Some(home) = home
            && taken.insert(home.to_owned())
        {
            homes.insert(*base, Some(home.to_owned()));
        }
    }
    // The others stay where most of the piece is that they were at.
    let mut pairs: Vec<(f64, &str, &str)> = Vec::new();
    for (base, rows) in marked.iter().filter(|(base, _)| !homes.contains_key(*base)) {
        let Some((from, to)) = rows.iter().find_map(|row| row.span) else {
            continue;
        };
        for want in wanted.beside(base) {
            let common = want
                .span
                .map_or(0.0, |(low, high)| high.min(to) - low.max(from));
            if common > LEVEL {
                pairs.push((common, base, &want.key));
            }
        }
    }
    pairs.sort_by(|a, b| b.0.total_cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    for (_, base, home) in pairs {
        if !homes.contains_key(base) && taken.insert(home.to_owned()) {
            homes.insert(base, Some(home.to_owned()));
        }
    }
    for (base, rows) in &marked {
        homes.entry(*base).or_insert_with(|| {
            // Nothing is known about its place, or no rule asks for anything there.
            let stays = !has_span(rows) || wanted.beside(base).next().is_none();
            (stays && !taken.contains(*base)).then(|| (*base).to_owned())
        });
    }
    homes
}

/// After walls were worked out anew: a row by hand at a plate that lies there in other pieces now stays where it was in the
/// world and holds the piece that lies there, also if its own went. `before` is the model as it was. These are the joints
/// that this is about.
pub(crate) fn go_with_pieces(
    before: &Model,
    doc: &mut Doc,
) -> Result<BTreeSet<JointId>, CommandError> {
    let rows = doc.element_screws.iter();
    let rows = rows.filter(|(_, row)| row.state == RowState::ByHand && row.span.is_some());
    let rows: Vec<(&str, JointId)> = rows
        .filter_map(|(key, row)| Some((key, row.joint?)))
        .collect();
    if rows.is_empty() {
        return Ok(BTreeSet::new());
    }
    let model = &doc.model;
    let wanted = Wanted::of(doc);
    let homes = homes(doc, &wanted);
    let next = rows.into_iter().filter_map(|(key, id)| {
        let base = base_of(key);
        let home = homes.get(base)?.as_deref().filter(|home| *home != base)?;
        let plate = wanted.plate(home)?;
        let others = wanted
            .beside(base)
            .filter_map(|want| wanted.plate(&want.key));
        let others: BTreeSet<ElementId> = others.collect();
        let old = before.joint(id)?;
        let JointParams::Fastener(row) = &old.params else {
            return None;
        };
        let mut elements: Vec<ElementId> = Vec::new();
        for id in &row.elements {
            let is_joist = model.element(*id).is_some() && !others.contains(id);
            let id = if is_joist { *id } else { plate };
            if !elements.contains(&id) {
                elements.push(id);
            }
        }
        let params = refit(model, row, &row.world_axes(before)?, &elements);
        Some(Joint {
            params: JointParams::Fastener(Box::new(params)),
            pieces: Vec::new(),
            ..old.clone()
        })
    });
    let next: Vec<Joint> = next.collect();
    let ids = next.iter().map(|joint| joint.id).collect();
    for joint in next {
        let is_there = doc.model.joint(joint.id).is_some();
        let done = if is_there {
            doc.model.rename_joint(joint)
        } else {
            doc.model.put_back_joint(joint)
        };
        done.map_err(model_error)?;
    }
    Ok(ids)
}

fn settled(before: &Doc, doc: &Doc) -> Settled {
    let wanted = Wanted::of(doc);
    let homes = homes(doc, &wanted);
    let walls = walls_of(&doc.constructions);
    let mut out = Settled::default();
    let is_rule = |row: &ScrewRow| row.state == RowState::Rule;
    for (key, row) in doc.element_screws.iter().filter(|(_, row)| !is_rule(row)) {
        let base = base_of(key);
        let joint = row.joint.and_then(|id| doc.model.joint(id));
        let is_by_hand = row.state == RowState::ByHand;
        if is_by_hand && joint.is_none() {
            out.again += usize::from(wanted.want(key).is_some());
            continue;
        }
        let home = homes.get(base).cloned().flatten();
        let Some(home) = home.filter(|home| is_by_hand || wanted.want(home).is_some()) else {
            // Without a rule a deleted row is nothing. One that is there stays, and is known as long as its key is free.
            if is_by_hand && wanted.want(base).is_none() {
                out.rows.insert(key.to_owned(), row.clone());
            } else if wanted.beside(base).next().is_some() {
                match row.span {
                    Some(_) => out.homeless += 1,
                    None => out.moved += 1,
                }
            }
            continue;
        };
        let want = wanted.want(&home);
        let mut own = row.clone();
        if let Some(want) = want {
            let far = |(was, is): (f64, f64)| (was - is).abs() > SAME_PLACE;
            let is_held = joint.is_some_and(|joint| wanted.is_held(&home, joint));
            if is_held {
                own.place = want.place.filter(|_| is_counted(&home));
            } else if row.place.zip(want.place).is_some_and(far) {
                out.moved += 1;
                continue;
            }
            own.span = want.span;
        }
        out.rows
            .insert(home + key.get(base.len()..).unwrap_or_default(), own);
    }
    for (key, row) in doc.element_screws.iter().filter(|(_, row)| is_rule(row)) {
        let joint = row.joint.filter(|id| doc.model.joint(*id).is_some());
        if wanted.want(key).is_some() {
            if out.rows.contains_key(key) {
                out.gone.extend(joint);
            } else {
                let row = ScrewRow {
                    joint,
                    ..row.clone()
                };
                out.rows.insert(key.to_owned(), row);
            }
            continue;
        }
        let Some(joint) = joint else { continue };
        // What is left of a wall that was taken apart into plain parts keeps its screws, if it is whole.
        let own = walls_in(key).unwrap_or_default();
        let is_plain = own.iter().any(|wall| !walls.contains(wall));
        let elements = |model: &Model| model.joint(joint).map(Joint::elements);
        let was = elements(&before.model);
        let is_whole = was.is_none() || was == elements(&doc.model);
        if !(is_plain && is_whole) {
            out.gone.push(joint);
        }
    }
    out
}

/// Sets, changes and takes away the rows so that they are what the rules want now. `before` is the drawing before the
/// change; what is new to say about the rows is told.
pub(crate) fn follow(
    before: &Doc,
    doc: &mut Doc,
    notes: &mut Vec<Message>,
) -> Result<(), CommandError> {
    if doc.element_screws.is_empty() && !has_wants(doc) {
        doc.element_screws = ElementScrews::default();
        return Ok(());
    }
    let by_rule = doc.element_screws.by_rule();
    let mut settled = settled(before, doc);
    let out = settled.out();
    let mut rows = std::mem::take(&mut settled.rows);
    let mut gone = std::mem::take(&mut settled.gone);
    let worked = work_out(doc, &rows, &out, true);
    if worked.rows.len() > MOST_ROWS {
        return Err(refused(
            format!("The rules would make more than {MOST_ROWS} rows of screws."),
            format!("Die Regeln ergäben mehr als {MOST_ROWS} Schraubenreihen."),
        ));
    }
    rows.retain(|key, row| {
        let stays = row.state != RowState::Rule || worked.rows.contains_key(key);
        if !stays {
            gone.extend(row.joint);
        }
        stays
    });
    let mut model = doc.model.clone();
    for id in gone {
        model.remove_joint(id).map_err(model_error)?;
    }
    for (key, placed) in &worked.rows {
        let params = JointParams::Fastener(Box::new(placed.row.fastener.clone()));
        let known = rows.get(key).and_then(|row| row.joint);
        let joint = match known.and_then(|id| model.joint(id)) {
            Some(old) => {
                let (id, is_off) = (old.id, !old.enabled);
                if old.params != params || !old.pieces.is_empty() {
                    let next = Joint {
                        params,
                        pieces: Vec::new(),
                        ..old.clone()
                    };
                    model.rename_joint(next).map_err(model_error)?;
                }
                if is_off {
                    // Somebody had switched it off and gave it back to the rule.
                    model.set_joint_enabled(id, true).map_err(model_error)?;
                }
                id
            }
            None => model.add_joint(params).map_err(model_error)?,
        };
        let row = ScrewRow {
            joint: Some(joint),
            situation: placed.want.situation,
            state: RowState::Rule,
            is_in_workshop: placed.want.rule.is_in_workshop,
            place: placed.want.place.filter(|_| is_counted(key)),
            span: placed.want.span,
        };
        rows.insert(key.clone(), row);
    }
    for joint in by_rule {
        belongs_in_the_end(&before.model, &model, joint, notes);
    }
    say_again(&settled, notes);
    // Nobody has worked them out since the drawing was opened: another version may have set them otherwise.
    let is_opened = before.element_screws.known.0.is_empty() && has_battens(before);
    let was = is_opened.then(|| self::worked(before));
    if let Some(was) = &was {
        let told = &before.element_screws.told.0;
        told.get_or_init(|| Arc::new(was.remarks.clone()));
    }
    let known = told(before);
    let by_hand = rows.iter().filter(|(_, row)| row.state != RowState::Rule);
    let by_hand = by_hand.map(|(key, _)| base_of(key)).collect();
    say_new(before, doc, &worked, &known, &by_hand, notes);
    if let Some(was) = &was {
        notes.extend(say_older(before, was, doc, &worked));
    }
    let told = Told(Arc::new(worked.remarks).into());
    let known = Known(Arc::new(worked.known));
    doc.model = model;
    doc.element_screws = ElementScrews { rows, told, known };
    notes.extend(say_stays(before, doc));
    notes.extend(say_left(before, doc));
    Ok(())
}

fn has_battens(doc: &Doc) -> bool {
    let mut rows = doc.element_screws.iter();
    rows.any(|(_, row)| row.situation == Situation::BattenFloor && row.state == RowState::Rule)
}

/// What there is to say about the rows as they are. After opening a drawing nobody has looked yet.
pub(crate) fn told(doc: &Doc) -> Arc<Vec<Remark>> {
    let look = || match has_wants(doc) {
        true => Arc::new(worked(doc).remarks),
        false => Arc::default(),
    };
    Arc::clone(doc.element_screws.told.0.get_or_init(look))
}

/// What the rules want in a drawing whose rows are as they should be, for the lists.
pub(crate) fn worked(doc: &Doc) -> Worked<'_> {
    let rule = doc.element_screws.by_rule();
    work_out(doc, &doc.element_screws.rows, &rule, true)
}

/// How many screws would be at which place if a drawing were like this.
pub(crate) fn counted(before: &Doc, doc: &Doc) -> BTreeMap<String, u32> {
    let settled = settled(before, doc);
    let worked = work_out(doc, &settled.rows, &settled.out(), false);
    let mut out = BTreeMap::new();
    for own in worked.rows.values() {
        *out.entry(own.want.key.clone()).or_default() += own.row.count();
    }
    out
}

/// Rows that somebody changed: joint and key, before and now.
fn by_hand_before<'a>(
    before: &'a Doc,
    doc: &'a Doc,
) -> Vec<(JointId, [(&'a str, &'a ScrewRow); 2])> {
    let hand = |doc: &'a Doc| {
        let rows = doc.element_screws.iter();
        let rows = rows.filter(|(_, row)| row.state == RowState::ByHand);
        rows.filter_map(|(key, row)| Some((row.joint?, (key, row))))
    };
    let was: BTreeMap<JointId, (&str, &ScrewRow)> = hand(before).collect();
    let now = hand(doc);
    now.filter_map(|(joint, own)| Some((joint, [*was.get(&joint)?, own])))
        .collect()
}

fn named(joints: &[JointId]) -> String {
    let names = joints.iter().map(JointId::to_string);
    names.collect::<Vec<_>>().join(", ")
}

/// Says which rows by hand stand where the rule wanted one at another place before the change, or none at all.
pub(crate) fn say_stays(before: &Doc, doc: &Doc) -> Option<Message> {
    let (was, now) = (Wanted::of(before), Wanted::of(doc));
    let recipes = before.constructions.iter().map(|own| &own.recipe);
    let moved = moved_starts(recipes, &doc.constructions);
    let rows = by_hand_before(before, doc).into_iter();
    let rows = rows.filter(|(_, [(old, old_row), (key, row)])| {
        let wall = walls_in(old).and_then(|walls| walls.first().copied());
        let by = wall.and_then(|wall| moved.get(&wall)).copied();
        let far = |(is, was): (f64, f64)| (was - by.unwrap_or(0.0) - is).abs() > SAME_PLACE;
        let is_new = was.want(old).is_none() || row.place.zip(old_row.place).is_some_and(far);
        now.want(key).is_some() && is_new
    });
    let joints: Vec<JointId> = rows.map(|(joint, _)| joint).collect();
    let (count, names) = (joints.len(), named(&joints));
    (count > 0).then(|| {
        Message::new(
            format!(
                "{} changed by hand ({names}) {} where the rule wants one, so it sets none there. “elementscrews joint=NUMBER follow=yes” gives one back to the rule.",
                plural(count, "A row", "Rows"),
                plural(count, "stands", "stand"),
            ),
            format!(
                "{} ({names}) {} dort, wo die Regel eine will, also setzt sie da keine zweite. „elementschrauben stoß=NUMMER folgen=ja“ gibt eine wieder der Regel.",
                plural(count, "Eine von Hand geänderte Reihe", "Von Hand geänderte Reihen"),
                plural(count, "steht", "stehen"),
            ),
        )
    })
}

/// Says which rows by hand are left where no rule wants any more.
fn say_left(before: &Doc, doc: &Doc) -> Option<Message> {
    let (was, now) = (Wanted::of(before), Wanted::of(doc));
    let rows = by_hand_before(before, doc).into_iter();
    let rows =
        rows.filter(|(_, [(old, _), (key, _)])| was.want(old).is_some() && now.want(key).is_none());
    let joints: Vec<JointId> = rows.map(|(joint, _)| joint).collect();
    let (count, names) = (joints.len(), named(&joints));
    (count > 0).then(|| {
        Message::new(
            format!(
                "{} changed by hand {} ({names}), though no rule wants {} any more.",
                plural(count, "A row", "Rows"),
                plural(count, "stays", "stay"),
                plural(count, "it", "them"),
            ),
            format!(
                "{} ({names}), auch wenn keine Regel {} mehr verlangt.",
                plural(
                    count,
                    "Eine von Hand geänderte Reihe bleibt",
                    "Von Hand geänderte Reihen bleiben"
                ),
                plural(count, "sie", "sie"),
            ),
        )
    })
}

fn say_again(settled: &Settled, notes: &mut Vec<Message>) {
    let Settled {
        again,
        moved,
        homeless,
        ..
    } = *settled;
    if homeless > 0 {
        notes.push(Message::new(
            format!(
                "{homeless} {} deleted or changed by hand {} no more: that piece of the plate is not there now.",
                plural(homeless, "row", "rows"),
                plural(homeless, "counts", "count")
            ),
            format!(
                "Für {homeless} {} gilt nicht mehr, was dort von Hand gemacht war: Dieses Stück der Schwelle oder des Rähms gibt es nicht mehr.",
                plural(homeless, "Schraubenreihe", "Schraubenreihen")
            ),
        ));
    }
    if again > 0 {
        notes.push(Message::new(
            format!(
                "{again} {} of screws changed by hand went with a timber; the rule sets {} again.",
                plural(again, "row", "rows"),
                plural(again, "it", "them")
            ),
            format!(
                "{again} von Hand geänderte {} mit einem Holz entfallen; die Regel setzt sie neu.",
                plural(again, "Schraubenreihe ist", "Schraubenreihen sind")
            ),
        ));
    }
    if moved > 0 {
        notes.push(Message::new(
            format!(
                "At {moved} {} between elements what was done to the screws by hand counts no more: the joint is at another place now.",
                plural(moved, "joint", "joints")
            ),
            format!(
                "An {moved} {} gilt nicht mehr, was dort von Hand an den Schrauben gemacht war: Der Stoß liegt jetzt woanders.",
                plural(moved, "Elementstoß", "Elementstößen")
            ),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_of_rows() {
        // The key, the walls in it, and what it is called at walls with other numbers: 1 is 7, 2 is 5.
        let numbers: Numbers = [(("wall", 1), 7), (("wall", 2), 5)].into();
        for (key, walls, renamed_to) in [
            ("joint/w1/j2", Some(vec![1]), Some("joint/w7/j2")),
            (
                "joint/w1/g/a1/r2/p3",
                Some(vec![1]),
                Some("joint/w7/g/a1/r2/p3"),
            ),
            // The lower wall stands first, also after they changed places.
            (
                "corner/w1-end/w2-start/p2",
                Some(vec![1, 2]),
                Some("corner/w5-start/w7-end/p2"),
            ),
            ("tee/w2-start/w1", Some(vec![2, 1]), Some("tee/w5-start/w7")),
            ("tee/w3-start/w1", Some(vec![3, 1]), None),
            ("foot/w1/g/1", Some(vec![1]), Some("foot/w7/g/1")),
            ("head/w1/g/1", None, None),
            ("on_wall/w1/0", None, None),
            ("joint/w1/x2", None, None),
            ("tee/w1/w2", None, None),
            ("corner/w1-end", None, None),
            ("", None, None),
        ] {
            assert_eq!(walls_in(key), walls, "{key}");
            if walls.is_some() {
                assert_eq!(renamed(key, &numbers).as_deref(), renamed_to, "{key}");
            }
        }
    }
}
