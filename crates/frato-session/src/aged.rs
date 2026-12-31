//! What becomes of a drawing of another version when a construction is worked out anew, only because this version
//! works the same values out in another way. The user changed something else, so it is said which parts have another
//! place, length or cut, and what beside the construction does not go along. See `former.rs` and
//! `docs/specs/constructions.md`, section 5.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_command::{Language, Message, number};
use frato_geom::DVec3;
use frato_timber::{Element, ElementId, Finished, Kind, Model, Part};

use crate::constructions::{Made, named};
use crate::recipe::Built;

/// What differs by no more than this at any corner is sawn and put up as before, in mm.
const SAME: f64 = 0.1;
/// What is this close touches, and what is covered by so much less is covered as before.
const TOUCH: f64 = 1.0;

/// What is another at a part.
#[derive(Debug, Clone, Copy, Default)]
struct Change {
    /// How far it went from its line: level, and up.
    aside: f64,
    up: f64,
    /// How far it went along its line, if it did nothing else.
    along: f64,
    longer: f64,
}

impl Change {
    fn is_elsewhere(&self) -> bool {
        self.aside.hypot(self.up) > SAME
    }

    fn size(&self) -> f64 {
        let sizes = [self.aside.hypot(self.up), self.along, self.longer];
        sizes.map(f64::abs).into_iter().fold(0.0, f64::max)
    }

    /// `70 mm aside, 175.7 mm up`; `cut in another way` if there is nothing else to say.
    fn in_words(&self, language: Language) -> String {
        let words = match language {
            Language::English => [
                "aside",
                "up",
                "down",
                "longer",
                "shorter",
                "lengthways",
                "cut in another way",
            ],
            Language::German => [
                "zur Seite",
                "nach oben",
                "nach unten",
                "länger",
                "kürzer",
                "der Länge nach",
                "anders geschnitten",
            ],
        };
        let [aside, up, down, longer, shorter, along, cut] = words;
        let sizes = [
            (self.aside, aside),
            (self.up, if self.up > 0.0 { up } else { down }),
            (
                self.longer,
                if self.longer > 0.0 { longer } else { shorter },
            ),
            (self.along, along),
        ];
        let sizes = sizes.into_iter().filter(|(by, _)| by.abs() > 0.05);
        let sizes = sizes.map(|(by, word)| {
            let by = number(by.abs(), 1, language);
            let by = by
                .strip_suffix(".0")
                .or(by.strip_suffix(",0"))
                .unwrap_or(&by);
            format!("{by} mm {word}")
        });
        let sizes: Vec<String> = sizes.collect();
        if sizes.is_empty() {
            return cut.to_owned();
        }
        sizes.join(", ")
    }
}

/// The parts of one construction or several that this version makes in another way.
#[derive(Debug, Default)]
pub(crate) struct Aged {
    changed: BTreeMap<ElementId, Change>,
    /// The keys of parts that only this version makes.
    pub added: BTreeSet<String>,
}

impl Aged {
    /// `was` is what the version made that worked the parts out, `today` what this one makes of the same
    /// values. Only parts with a key that is `meant` count, and the last word on each.
    pub fn add(&mut self, was: &Built, today: &Built, made: &Made, meant: impl Fn(&str) -> bool) {
        // What somebody took out is in neither, and what only today's rules make was not there.
        let mut was = was.clone();
        was.only(
            |key| made.parts.contains_key(key),
            |key| made.joints.contains_key(key),
        );
        let mut today = today.clone();
        today.only(|key| !made.lacks_part(key), |key| !made.lacks_joint(key));
        let added = today.parts.iter().map(|part| &part.key);
        let added = added.filter(|key| !made.has_part(key) && meant(key));
        self.added.extend(added.cloned());
        let (Some(before), Some(after)) = (parts(&was), parts(&today)) else {
            return;
        };
        let after = today.parts.iter().zip(&after);
        let after: HashMap<&str, _> = after
            .filter_map(|(built, part)| {
                Some((built.key.as_str(), (&built.element, part.as_ref()?)))
            })
            .collect();
        let before = was.parts.iter().zip(&before);
        for (built, part) in before.filter(|(built, _)| meant(&built.key)) {
            let now = after.get(built.key.as_str());
            if let (Some(part), Some(now), Some(id)) = (part, now, made.parts.get(&built.key)) {
                match change((&built.element, part), *now) {
                    Some(change) => self.changed.insert(*id, change),
                    None => self.changed.remove(id),
                };
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.added.is_empty()
    }

    /// Says what is another, what of the others was left behind, and what came. `made` are the parts of the constructions
    /// that were worked out, and `own` these with those that went; they all go along.
    pub fn say(
        &self,
        before: &Model,
        model: &Model,
        made: &BTreeMap<String, ElementId>,
        own: &BTreeSet<ElementId>,
    ) -> Option<Message> {
        let changed = self.say_changed(before, model, own);
        let added = self.added.iter().filter_map(|key| made.get(key));
        let mut added: Vec<ElementId> = added.copied().collect();
        added.sort_unstable();
        if added.is_empty() {
            return changed;
        }
        let names = added
            .iter()
            .map(|id| (model.called(*id), model.called(*id)));
        let (en, de) = named(names);
        Some(match changed {
            Some(text) => Message::new(
                format!("{} New for the same reason: {en}.", text.en),
                format!("{} Neu aus demselben Grund: {de}.", text.de),
            ),
            None => Message::new(
                format!(
                    "This drawing comes from another version of the program, which did not make some parts. New with this edit for that reason: {en}."
                ),
                format!(
                    "Die Zeichnung kommt aus einer anderen Version des Programms, die einige Teile nicht gemacht hat. Mit dieser Änderung deshalb neu: {de}."
                ),
            ),
        })
    }

    fn say_changed(
        &self,
        before: &Model,
        model: &Model,
        own: &BTreeSet<ElementId>,
    ) -> Option<Message> {
        // What was made in its way by hand stays so.
        let changed = self.changed.iter().filter(|(id, _)| {
            let state =
                |model: &Model| Some((model.element(**id)?.clone(), model.part(**id).ok()?));
            let (was, is) = (state(before), state(model));
            was.zip(is)
                .is_some_and(|(was, is)| change((&was.0, &was.1), (&is.0, &is.1)).is_some())
        });
        let mut changed: Vec<(ElementId, Change)> = changed.map(|(id, by)| (*id, *by)).collect();
        if changed.is_empty() {
            return None;
        }
        changed.sort_by(|(a, by), (b, other)| other.size().total_cmp(&by.size()).then(a.cmp(b)));
        let (en, de) = named(changed.iter().map(|(id, by)| {
            let name = model.called(*id);
            let [en, de] = [Language::English, Language::German].map(|l| by.in_words(l));
            (format!("{name} ({en})"), format!("{name} ({de})"))
        }));
        let mut text = Message::new(
            format!(
                "This drawing comes from another version of the program, which placed or cut some parts in another way. Changed with this edit for that reason: {en}."
            ),
            format!(
                "Die Zeichnung kommt aus einer anderen Version des Programms, die einige Teile anders gelegt oder geschnitten hat. Mit dieser Änderung deshalb anders: {de}."
            ),
        );
        let moved = changed.iter().filter(|(_, change)| change.is_elsewhere());
        let moved = moved.filter_map(|(id, _)| {
            Some((*id, Pair::of(before.element(*id)?, model.element(*id)?)?))
        });
        let moved: Vec<(ElementId, Pair)> = moved.collect();
        let left = left_behind(&moved, before, model, own);
        if !left.is_empty() {
            let names = left.iter().map(|id| (model.called(*id), model.called(*id)));
            let (en, de) = named(names);
            text.en = format!(
                "{} Not joined to them or under them as before: {en}.",
                text.en
            );
            text.de = format!(
                "{} Nicht mehr wie vorher daran oder darunter: {de}.",
                text.de
            );
        }
        Some(text)
    }
}

/// The parts of a construction with all their cuts, in their order; `None` for one that cannot be worked out.
fn parts(built: &Built) -> Option<Vec<Option<Part>>> {
    let mut model = Model::new();
    let elements = built.parts.iter().map(|part| part.element.clone());
    let ids: Result<Vec<ElementId>, _> = elements.map(|own| model.add_element(own)).collect();
    let ids = ids.ok()?;
    let id = |place: ElementId| {
        let place = usize::try_from(place.0).ok();
        let id = place.and_then(|place| ids.get(place));
        id.copied().unwrap_or(ElementId(0))
    };
    for joint in &built.joints {
        // One that cannot be made cuts nothing.
        let _ = model.add_joint(joint.params.remapped(&id));
    }
    let parts = model.parts().into_iter();
    let mut parts: HashMap<ElementId, Part> = parts
        .filter_map(|(id, part)| Some((id, part.ok()?)))
        .collect();
    Some(ids.iter().map(|id| parts.remove(id)).collect())
}

/// What is another at the finished part, if anything is.
fn change(was: (&Element, &Part), is: (&Element, &Part)) -> Option<Change> {
    let ((old, was), (new, is)) = (was, is);
    let cuts = |part: &Part| {
        part.cuts
            .iter()
            .map(|own| own.cut.clone())
            .collect::<Vec<_>>()
    };
    if (&old.frame, &was.blank) == (&new.frame, &is.blank) && cuts(was) == cuts(is) {
        return None;
    }
    let view = &old.frame;
    let [before, after] =
        [(was, &old.frame), (is, &new.frame)].map(|(part, frame)| Finished::of(part, frame, view));
    let mut change = Change::default();
    let (Some(before), Some(after)) = (before, after) else {
        // A body from another program has its shape and only its place can be another.
        let by = new.frame.origin() - old.frame.origin();
        (change.aside, change.up) = (by.x.hypot(by.y), by.z);
        return change.is_elsewhere().then_some(change);
    };
    if !before.differs(&after, SAME) {
        return None;
    }
    let by = way(old, new);
    if by.length() > SAME {
        (change.aside, change.up) = (by.x.hypot(by.y), by.z);
    }
    if let Kind::Beam { .. } = new.kind {
        let (from, to) = before.reach(DVec3::X);
        let (from_now, to_now) = after.reach(view.vector_to_local(new.frame.x()));
        let longer = (to_now - from_now) - (to - from);
        if longer.abs() > SAME {
            change.longer = longer;
        } else if !change.is_elsewhere() && (from_now - from).abs() > SAME {
            change.along = from_now - from;
        }
    }
    Some(change)
}

/// How far a beam went from its own line, at the end that went further; or how far a panel went that is the same.
fn way(was: &Element, is: &Element) -> DVec3 {
    let origin = was.frame.origin();
    let Kind::Beam { length, .. } = &is.kind else {
        let went = is.frame.origin() - origin;
        return if was.kind == is.kind {
            went
        } else {
            DVec3::ZERO
        };
    };
    let along = was.frame.x();
    let [a, b] = [0.0, *length].map(|x| {
        let end = is.frame.point_to_world(DVec3::X * x) - origin;
        end - along * end.dot(along)
    });
    if a.length() > b.length() { a } else { b }
}

/// The box of a beam in its own frame, and its corners in the world.
struct Block<'a> {
    element: &'a Element,
    size: DVec3,
    corners: [DVec3; 8],
}

impl<'a> Block<'a> {
    fn of(element: &'a Element) -> Option<Self> {
        let Kind::Beam { section, length } = &element.kind else {
            return None;
        };
        let size = DVec3::new(*length, section.width(), section.height());
        let corners = std::array::from_fn(|n| {
            let bit = |bit: usize| f64::from(u8::from(n & bit != 0));
            let corner = DVec3::new(bit(1), bit(2), bit(4));
            element.frame.point_to_world(corner * size)
        });
        Some(Self {
            element,
            size,
            corners,
        })
    }

    /// How much of its length, width and height lies beside the other one; below zero it is the gap.
    fn beside(&self, other: &Self) -> DVec3 {
        let local = other.corners.map(|c| self.element.frame.point_to_local(c));
        let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for corner in local {
            (low, high) = (low.min(corner), high.max(corner));
        }
        high.min(self.size) - low.max(DVec3::ZERO)
    }

    fn touches(&self, other: &Self) -> bool {
        self.beside(other).min_element() >= -TOUCH && other.beside(self).min_element() >= -TOUCH
    }
}

/// A timber as it was and as it is.
struct Pair<'a> {
    was: Block<'a>,
    is: Block<'a>,
}

impl<'a> Pair<'a> {
    fn of(was: &'a Element, is: &'a Element) -> Option<Self> {
        Some(Self {
            was: Block::of(was)?,
            is: Block::of(is)?,
        })
    }

    /// Whether another timber has lost something of what it had of this one. Those that are `joined` get as
    /// long as it takes; the others also have to be at the same height.
    fn has_left(&self, other: &Self, joined: bool) -> bool {
        if !joined && !self.was.touches(&other.was) {
            return false;
        }
        let less = other.was.beside(&self.was) - other.is.beside(&self.is);
        if less.y > TOUCH || less.z > TOUCH {
            return true;
        }
        let height = self.was.beside(&other.was).z - self.is.beside(&other.is).z;
        !joined && (height.abs() > TOUCH || !self.is.touches(&other.is))
    }
}

/// The timbers outside that were joined to one that went or touched it, and do not any more as they did.
fn left_behind(
    moved: &[(ElementId, Pair)],
    before: &Model,
    model: &Model,
    own: &BTreeSet<ElementId>,
) -> BTreeSet<ElementId> {
    let mut joined: BTreeSet<(ElementId, ElementId)> = BTreeSet::new();
    for joint in before.joints().filter(|joint| joint.enabled) {
        let elements = joint.elements();
        for one in &elements {
            joined.extend(elements.iter().map(|other| (*one, *other)));
        }
    }
    let outside = before.elements().filter(|(id, _)| !own.contains(id));
    let outside = outside.filter_map(|(id, was)| Some((id, Pair::of(was, model.element(id)?)?)));
    let left = outside.filter(|(id, other)| {
        let mut moved = moved.iter();
        moved.any(|(timber, pair)| pair.has_left(other, joined.contains(&(*timber, *id))))
    });
    left.map(|(id, _)| id).collect()
}
