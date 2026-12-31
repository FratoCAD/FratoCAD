//! What the parts of a construction were when they were worked out last, across a file and across
//! versions of the program.
//!
//! Which part was changed by hand shows when it is held against what its recipe gives. A later version
//! may work the same recipe out in another way, and then every part would look changed. So the version
//! that saves, which is the one that worked the parts out, notes what was changed by hand and what the
//! recipe had given there. Whatever the note does not name is as the recipe made it.
//!
//! Elements belong to their parts, so a file keeps them too (`former_elements.rs`). Those of a roof up to 0.2.0 are found as
//! they were found then. Since both sides of a ridge may have their own joints a file says so ([`BY_SIDES`]).
//! Specification: `docs/specs/constructions.md`, section 5.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use frato_command::Message;
use frato_geom::{DVec2, Frame, OutlineWork};
use frato_timber::{Attributes, Element, ElementId, JointParams, Kind, Model};
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::constructions::Made;
use crate::elements::BuiltElement;
use crate::former_elements::{self, ByUnit, KnownElements, Others, by_unit, say_the_same};
use crate::handwork::{alike, by_hand, is_another, same_length};
use crate::hang::HandLift;
use crate::recipe::{Built, BuiltJoint, BuiltPart, Recipe};

/// Parts and joints that were worked out in another way than the recipe is today. Empty, unless the
/// construction comes from a file of another version and was not changed since.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Former {
    parts: BTreeMap<String, Element>,
    /// Roof parts that only today's recipe makes, not ones taken out by hand.
    pub missing: BTreeSet<String>,
    /// They name elements of the drawing.
    joints: BTreeMap<String, JointParams>,
    /// The elements of a roof are those of versions up to 0.2.0.
    has_former_elements: bool,
    /// Those of walls, floors and roofs that are other ones than this version makes.
    elements: ByUnit,
}

/// In the entry for a file: this version found the joints of the roof.
const BY_SIDES: &str = "by_sides";

/// In the entry for a file: remarks by hand are noted. Up to 0.2.0 they were not.
const REMARKS: &str = "remarks";

/// In the entry for a file: the parts that were changed by hand, as their recipe gave them.
const PARTS: &str = "parts";

/// Only these parts differed from the recipe that actually wrote the file.
/// Differences from today's recipe alone are not evidence of hand edits.
pub(crate) fn hand_parts(note: &Map<String, Value>) -> Option<&Map<String, Value>> {
    note.get(PARTS)?.as_object()
}

/// The entry for a file: what of the parts and joints is not as `built` has it, and how that is.
pub(crate) fn note(built: &Built, made: &Made, model: &Model) -> Value {
    let mut parts = Map::new();
    for part in &built.parts {
        let is = made.parts.get(&part.key).and_then(|id| model.element(*id));
        if is.is_some_and(|is| by_hand(part, is))
            && let Ok(element) = serde_json::to_value(&part.element)
        {
            parts.insert(part.key.clone(), element);
        }
    }
    let ids = ids(built, made);
    let mut joints = Map::new();
    for joint in &built.joints {
        let is = made.joints.get(&joint.key).and_then(|id| model.joint(*id));
        let was = in_drawing(&joint.params, &ids);
        if is.is_some_and(|is| !alike(&was, &is.params))
            && let Ok(params) = serde_json::to_value(&was)
        {
            joints.insert(joint.key.clone(), params);
        }
    }
    let lists = [(PARTS, parts), ("joints", joints)].into_iter();
    let mut remarks = made.parts.values().filter_map(|id| model.element(*id));
    let has_remarks = remarks.any(|is| !is.attributes.comment.is_empty());
    // With remarks the list of parts stands there even if it is empty. One that is missing got lost.
    let lists = lists.filter(|(name, list)| !list.is_empty() || has_remarks && *name == PARTS);
    let mut note: Map<String, Value> = lists
        .map(|(name, list)| (name.to_owned(), list.into()))
        .collect();
    if has_remarks {
        note.insert(REMARKS.to_owned(), true.into());
    }
    Value::Object(note)
}

/// The remarks that a recipe writes, by their words: `2 Balkenschuhe 80 × 200` is like one with other numbers.
struct OwnRemarks {
    words: HashSet<String>,
    /// The timbers of a floor that hang in hangers. Up to 0.4.0 a remark stood there instead of the steel.
    hung: HashSet<String>,
}

/// The remarks of floors up to 0.4.0 without their numbers.
const HANGERS: [&str; 4] = [
    "1 joist hanger 80 × 240",
    "2 joist hangers 80 × 240",
    "1 Balkenschuh 80 × 240",
    "2 Balkenschuhe 80 × 240",
];

impl OwnRemarks {
    fn of(built: &Built) -> Self {
        let texts = built
            .parts
            .iter()
            .map(|part| &part.element.attributes.comment);
        let texts = texts.filter(|text| !text.is_empty());
        let mut words: HashSet<String> = texts.map(|text| Self::words(text)).collect();
        let hung = built.joints.iter().filter_map(|joint| {
            let JointParams::Hanger(hanger) = &joint.params else {
                return None;
            };
            let place = usize::try_from(hanger.guest.0).ok()?;
            Some(built.parts.get(place)?.key.clone())
        });
        let hung: HashSet<String> = hung.collect();
        if !hung.is_empty() {
            words.extend(HANGERS.map(Self::words));
        }
        Self { words, hung }
    }

    fn words(text: &str) -> String {
        let is_number = |c: char| c.is_ascii_digit() || matches!(c, '.' | ',');
        text.chars().filter(|c| !is_number(*c)).collect()
    }

    /// A part that is as its recipe made it, but for a remark that somebody wrote: the file does not say which it is.
    /// Where the recipe gives the same part `today` its remark is known. Elsewhere one like those of the recipe is
    /// taken for its own, so that nobody buys what is not needed any more.
    fn without_others<'a>(&self, is: &'a Element, today: Option<&BuiltPart>) -> Cow<'a, Element> {
        let remark = &is.attributes.comment;
        let own = today.map_or("", |today| &today.element.attributes.comment);
        let is_another = today.is_none_or(|today| is_another(&today.element, is));
        let is_like_own = || self.words.contains(&Self::words(remark));
        let is_own = remark == own
            || is_another && (remark.is_empty() || is_like_own())
            || today.is_some_and(|today| self.hung.contains(&today.key)) && is_like_own();
        if is_own {
            return Cow::Borrowed(is);
        }
        let mut was = is.clone();
        own.clone_into(&mut was.attributes.comment);
        Cow::Owned(was)
    }
}

/// The words of a part.
fn words(attributes: &mut Attributes) -> [&mut String; 6] {
    [
        &mut attributes.name,
        &mut attributes.group,
        &mut attributes.subgroup,
        &mut attributes.storey,
        &mut attributes.material,
        &mut attributes.comment,
    ]
}

impl Former {
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
            && self.missing.is_empty()
            && self.joints.is_empty()
            && !self.has_former_elements
            && self.elements.is_empty()
    }

    /// Whether some elements are other ones than those of today.
    pub fn has_former_elements(&self) -> bool {
        self.has_former_elements || !self.elements.is_empty()
    }

    /// Whether something of these walls, floors or roofs is remembered.
    pub fn knows(&self, unit_of: impl Fn(&str) -> Option<u32>, units: &BTreeSet<u32>) -> bool {
        let mut keys = self
            .parts
            .keys()
            .chain(self.joints.keys())
            .chain(&self.missing);
        self.has_former_elements
            || self.elements.keys().any(|unit| units.contains(unit))
            || keys.any(|key| unit_of(key).is_some_and(|unit| units.contains(&unit)))
    }

    /// The remembered elements by their wall, floor or roof.
    pub fn elements(&self) -> &ByUnit {
        &self.elements
    }

    /// What such a recipe gave then, but for the parts that are remembered.
    pub fn build(&self, recipe: &Recipe) -> Result<Built, Message> {
        let former = self.has_former_elements.then_some(recipe);
        former
            .and_then(Recipe::former)
            .as_ref()
            .unwrap_or(recipe)
            .build()
    }

    /// The same for the entry of a file, and what to remember before that is read. `today` is what the recipe gives now.
    pub fn begin(
        note: Option<&Map<String, Value>>,
        recipe: &Recipe,
        today: Built,
    ) -> (Self, Built) {
        let is_today = note.is_some_and(|note| note.get(BY_SIDES).is_some());
        let then = recipe.former().filter(|_| !is_today);
        let then = then.and_then(|recipe| recipe.build().ok());
        match then.filter(|then| !then.is_like(&today)) {
            Some(then) => {
                let former = Self {
                    has_former_elements: true,
                    ..Self::default()
                };
                (former, then)
            }
            None => (Self::default(), today),
        }
    }

    /// Says in the entry for a file which elements the roof has.
    pub fn say_elements(&self, note: &mut Value, recipe: &Recipe) {
        if let Some(note) = note.as_object_mut()
            && !self.has_former_elements
            && recipe.former().is_some()
        {
            note.insert(BY_SIDES.to_owned(), true.into());
        }
    }

    /// Forgets the parts, joints and elements of other walls.
    pub fn retain(&mut self, wall_of: impl Fn(&str) -> Option<u32>, walls: &BTreeSet<u32>) {
        let meant = |key: &str| wall_of(key).is_some_and(|wall| walls.contains(&wall));
        self.parts.retain(|key, _| meant(key));
        self.missing.retain(|key| meant(key));
        self.joints.retain(|key, _| meant(key));
        self.elements.retain(|wall, _| walls.contains(wall));
    }

    pub fn append(&mut self, mut more: Self) {
        self.parts.append(&mut more.parts);
        self.missing.append(&mut more.missing);
        self.joints.append(&mut more.joints);
        self.has_former_elements |= more.has_former_elements;
        self.elements.append(&mut more.elements);
    }

    /// The elements that the drawing has where this version gives those of `today`. `lifts` are the points by hand.
    pub fn shown(&self, today: Vec<BuiltElement>, lifts: &[HandLift]) -> Vec<BuiltElement> {
        former_elements::shown(&self.elements, today, lifts)
    }

    /// The units with remembered elements of which this version made something else after a change.
    pub fn redivided<'a>(
        &'a self,
        before: &[BuiltElement],
        after: &[BuiltElement],
    ) -> impl Iterator<Item = u32> + 'a {
        let mut before = by_unit(before.to_vec());
        let mut after = by_unit(after.to_vec());
        self.elements.keys().copied().filter(move |unit| {
            let [before, after] = [&mut before, &mut after].map(|all| all.remove(unit));
            !say_the_same(&before.unwrap_or_default(), &after.unwrap_or_default())
        })
    }

    /// Finds the elements of a construction in a file. `built` is what [`Former::begin`] gave, and [`Former::read`] comes first.
    pub fn find_elements(
        &mut self,
        note: Option<&Map<String, Value>>,
        recipe: &Recipe,
        built: &Built,
        made: &Made,
        drawing: (&Model, KnownElements<'_>),
    ) {
        if matches!(recipe, Recipe::Roof(_)) {
            let keys = built.parts.iter().map(|part| &part.key);
            self.missing
                .extend(keys.filter(|key| !made.has_part(key)).cloned());
        }
        let today = built.elements.as_slice();
        let noted = note.and_then(|note| former_elements::noted(note, recipe, today, made));
        self.elements = noted.unwrap_or_else(|| {
            let others = self.others(built, made);
            former_elements::as_they_were(recipe, today, &others, made, drawing)
        });
    }

    fn others(&self, built: &Built, made: &Made) -> Others {
        let is_sheet = |element: &Element| matches!(element.kind, Kind::Panel { .. });
        let today = built.parts.iter();
        let today: HashMap<&str, &Element> =
            today.map(|own| (own.key.as_str(), &own.element)).collect();
        let missing = today.iter().filter(|(key, _)| !made.has_part(key));
        let mut others: Others = missing
            .map(|(key, own)| ((*key).to_owned(), is_sheet(own)))
            .collect();
        for (key, was) in &self.parts {
            let own = today.get(key.as_str());
            if own.is_none_or(|own| is_another(own, was)) {
                let is_sheet = is_sheet(was) && own.is_none_or(|own| is_sheet(own));
                others.insert(key.clone(), is_sheet);
            }
        }
        others
    }

    /// After a change that only gives the parts other words, such as a new name of the roof: the parts and
    /// joints that are there, as they `were`, with the words that the change brings. `today` is what the
    /// recipe gives today, before the change and after it. What it gives today and did not then does not come.
    /// Also gives back what to remember now. `lifts` are the points by hand after the change.
    pub fn reworded(
        &self,
        mut were: Built,
        today: (Built, Built),
        made: &Made,
        lifts: &[HandLift],
    ) -> (Built, Self) {
        let (mut before, mut after) = today;
        let mut changed: HashMap<String, (Attributes, Attributes)> = HashMap::new();
        // For a part that is not made any more: what became of such a word elsewhere.
        let mut others: HashMap<(usize, String), String> = HashMap::new();
        let now = after.parts.iter_mut();
        let now = now.map(|part| (part.key.clone(), &mut part.element.attributes));
        let mut now: HashMap<String, &mut Attributes> = now.collect();
        for part in &mut before.parts {
            let Some(now) = now.get_mut(part.key.as_str()) else {
                continue;
            };
            let (old, new) = (&mut part.element.attributes, &mut **now);
            let pairs = words(old).into_iter().zip(words(new)).enumerate();
            for (n, (old, new)) in pairs.filter(|(_, (old, new))| old != new) {
                others.insert((n, old.clone()), new.clone());
            }
            if old != new {
                changed.insert(part.key.clone(), (old.clone(), new.clone()));
            }
        }
        let today: HashSet<&str> = before.parts.iter().map(|part| part.key.as_str()).collect();
        for part in &mut were.parts {
            let own = &mut part.element.attributes;
            if let Some((old, new)) = changed.get_mut(&part.key) {
                if old.colour != new.colour {
                    own.colour = new.colour;
                }
                let pairs = words(old).into_iter().zip(words(new));
                for (own, (old, new)) in words(own).into_iter().zip(pairs) {
                    if old != new {
                        own.clone_from(new);
                    }
                }
            } else if !today.contains(part.key.as_str()) {
                for (n, own) in words(own).into_iter().enumerate() {
                    if let Some(new) = others.get(&(n, own.clone())) {
                        own.clone_from(new);
                    }
                }
            }
        }
        were.only(|key| made.has_part(key), |key| made.has_joint(key));
        let mut former = self.clone();
        if !former.elements.is_empty() {
            let (before, after) = (by_unit(before.elements), by_unit(after.elements.clone()));
            for (unit, own) in &mut former.elements {
                let of = |all: &'_ ByUnit| all.get(unit).cloned().unwrap_or_default();
                *own = former_elements::reworded(own, &of(&before), &of(&after));
            }
        }
        were.elements = former.shown(after.elements, lifts);
        were.outlines = after.outlines;
        were.screws = after.screws;
        for part in &were.parts {
            if let Some(own) = former.parts.get_mut(&part.key) {
                own.clone_from(&part.element);
            }
        }
        (were, former)
    }

    /// Reads such an entry. `built` is what [`Former::begin`] gave. A part whose note cannot be read is held against
    /// that.
    pub fn read(&mut self, note: &Map<String, Value>, built: &Built, made: &Made, model: &Model) {
        let noted = |list: &str, key: &String| note.get(list).and_then(|list| list.get(key));
        let former = self;

        let today = built.parts.iter().map(|part| (part.key.as_str(), part));
        let today: HashMap<&str, &BuiltPart> = today.collect();
        let mut work = OutlineWork::default();
        // Without the parts nobody knows which remarks are by hand, whatever the note says of them.
        let knows_remarks = note.get(REMARKS).and_then(Value::as_bool) == Some(true)
            && note.get(PARTS).is_some_and(Value::is_object);
        let remarks = (!knows_remarks).then(|| OwnRemarks::of(built));
        for (key, id) in &made.parts {
            let was = match noted(PARTS, key) {
                None => model.element(*id).map(|is| match &remarks {
                    Some(remarks) => remarks.without_others(is, today.get(key.as_str()).copied()),
                    None => Cow::Borrowed(is),
                }),
                Some(note) => Element::deserialize(note)
                    .ok()
                    .filter(|element| element.validate().is_ok())
                    .and_then(|mut element| {
                        element.check_outline(&mut work).ok()?;
                        Some(element)
                    })
                    .map(Cow::Owned),
            };
            let same = |was: &Element| {
                let today = today.get(key.as_str());
                today.is_some_and(|today| !by_hand(today, was))
            };
            if let Some(was) = was.filter(|was| !same(was)) {
                former.parts.insert(key.clone(), was.into_owned());
            }
        }

        let ids = ids(built, made);
        let today = built.joints.iter();
        let today: HashMap<&str, &BuiltJoint> =
            today.map(|joint| (joint.key.as_str(), joint)).collect();
        for (key, id) in &made.joints {
            // These joints are fitted between two recipes, not missing from the wall's own build.
            if key.contains("/collar/") {
                continue;
            }
            let was = match noted("joints", key) {
                None => model.joint(*id).map(|joint| Cow::Borrowed(&joint.params)),
                Some(note) => JointParams::deserialize(note).ok().map(Cow::Owned),
            };
            let same = |was: &JointParams| {
                let today = today.get(key.as_str());
                today.is_some_and(|today| alike(&in_drawing(&today.params, &ids), was))
            };
            if let Some(was) = was.filter(|was| !same(was)) {
                former.joints.insert(key.clone(), was.into_owned());
            }
        }
    }

    /// Makes of what the recipe gives today what it gave then, as far as `made` knows the parts.
    pub fn restore(&self, built: &mut Built, made: &Made) {
        if self.parts.is_empty() && self.joints.is_empty() {
            return;
        }
        let places = built.parts.iter().enumerate();
        let mut places: HashMap<String, usize> =
            places.map(|(n, part)| (part.key.clone(), n)).collect();
        // Parts of one side of a roof share their anchor, and so do all of a wall or a floor.
        let mut anchors: HashMap<String, (Frame, DVec2)> = HashMap::new();
        for part in &built.parts {
            for steps in [1, 2] {
                let beginning = beginning(&part.key, steps).to_owned();
                anchors.entry(beginning).or_insert((part.anchor, part.hold));
            }
        }
        for (key, element) in &self.parts {
            if let Some(part) = places.get(key).and_then(|n| built.parts.get_mut(*n)) {
                // The run is measured from where the part begins, and that may be elsewhere now. An end that goes with
                // the part as laid still does.
                let by = element.frame.point_to_local(part.element.frame.origin()).x;
                let (laid, own) = (part.element.length(), element.length());
                let shifted = |at: f64, laid: f64, own: f64| {
                    if same_length(at, laid) { own } else { at + by }
                };
                part.run = part
                    .run
                    .map(|[begin, end]| [shifted(begin, 0.0, 0.0), shifted(end, laid, own)]);
                part.element.clone_from(element);
                continue;
            }
            let mut beside = [2, 1].into_iter().map(|steps| beginning(key, steps));
            if let Some((anchor, hold)) = beside.find_map(|beginning| anchors.get(beginning)) {
                places.insert(key.clone(), built.parts.len());
                built.parts.push(BuiltPart {
                    key: key.clone(),
                    element: element.clone(),
                    anchor: *anchor,
                    hold: *hold,
                    run: None,
                });
            }
        }

        let keys: HashMap<ElementId, &String> =
            made.parts.iter().map(|(key, id)| (*id, key)).collect();
        let place = |id: ElementId| Some(ElementId(*places.get(*keys.get(&id)?)? as u64));
        let mut known: HashMap<String, usize> = HashMap::new();
        for (n, joint) in built.joints.iter().enumerate() {
            known.insert(joint.key.clone(), n);
        }
        for (key, params) in &self.joints {
            if params.elements().into_iter().any(|id| place(id).is_none()) {
                continue;
            }
            let params = params.remapped(&|id| place(id).unwrap_or(id));
            match known.get(key).and_then(|n| built.joints.get_mut(*n)) {
                Some(joint) => joint.params = params,
                None => built.joints.push(BuiltJoint {
                    key: key.clone(),
                    params,
                }),
            }
        }
    }
}

/// The element each part became, in the order of the parts; 0, which none has, if it is not there.
fn ids(built: &Built, made: &Made) -> Vec<ElementId> {
    let ids = built.parts.iter().map(|part| made.parts.get(&part.key));
    ids.map(|id| id.copied().unwrap_or(ElementId(0))).collect()
}

/// The joint of a recipe with the elements that its parts became.
fn in_drawing(params: &JointParams, ids: &[ElementId]) -> JointParams {
    params.remapped(&|place| {
        let place = usize::try_from(place.0).ok();
        let id = place.and_then(|place| ids.get(place));
        id.copied().unwrap_or(ElementId(0))
    })
}

/// The first steps of a key, all of it if it has no more.
pub(crate) fn beginning(key: &str, steps: usize) -> &str {
    let mut ends = key.match_indices('/').skip(steps.saturating_sub(1));
    let end = ends.next().map_or(key.len(), |(at, _)| at);
    key.get(..end).unwrap_or(key)
}
