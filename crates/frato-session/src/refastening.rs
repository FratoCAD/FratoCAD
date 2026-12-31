//! Crossings of a wall, floor, roof or the like that somebody fastened: new ones get what all the others have, and those that were
//! left out are found. Specification: `docs/specs/fasteners.md`, "Moving", and `docs/specs/checks.md`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_command::{Language, Message, plural};
use frato_geom::DVec3;
use frato_timber::crossing::{
    Place, Through, Unfastened, fasten, places, places_on, places_together,
};
use frato_timber::{
    ElementId, FastenerKind, FastenerParts, Joint, JointId, JointParams, Model, Washers,
};

use crate::braces::mm;
use crate::checks::{Finding, Severity};
use crate::constructions::Construction;
use crate::crossings::{kind_names, sizes};
use crate::doc::Doc;
use crate::passed_by::{MORE, by_hand, listed};
use crate::recipe::Recipe;

/// From so many equal ones on, the check asks about the crossings without any.
const ASKED_FROM: usize = 4;
/// Most fasteners that a change sets by itself.
const MOST: usize = 1_000;

/// How a crossing is fastened, as far as `fastener.crossings` can do it.
#[derive(Debug, Clone, PartialEq)]
struct How {
    parts: FastenerParts,
    through: Through,
    /// Not so if there are several, or one that is not in the middle.
    is_as_set: bool,
}

/// What is at a crossing.
enum State {
    Empty(Place),
    /// One fastener, and whether it is where each of [`WAYS`] would have it.
    One(FastenerParts, [bool; 2]),
    /// Several, or something else that holds, and what kind of fastener is among them.
    Other(Option<FastenerParts>),
}

const WAYS: [Through; 2] = [Through::Square, Through::Plumb];

/// All timbers of a crossing.
type Timbers = BTreeSet<ElementId>;

/// All crossings of one timber with those of one name, or of those of one name with each other, all of the same construction.
struct Group {
    construction: u64,
    /// The timber that stays. Two rafters that cross at the ridge are both new.
    host: Option<ElementId>,
    under: Option<ElementId>,
    name: String,
    host_name: String,
    /// The one that stays is outside this construction.
    is_loose: bool,
    crossings: BTreeMap<Timbers, State>,
    /// Those that no fastener holds.
    bare: Timbers,
}

impl Group {
    /// How its crossings are fastened, and how many in each way.
    fn ways(&self) -> Vec<(How, usize)> {
        let mut found: Vec<(How, usize)> = Vec::new();
        let mut count = |how: How| match found.iter_mut().find(|(known, _)| *known == how) {
            Some((_, n)) => *n += 1,
            None => found.push((how, 1)),
        };
        for state in self.crossings.values() {
            let (parts, fits, is_as_set) = match state {
                State::One(parts, fits) => (parts, *fits, true),
                State::Other(Some(parts)) => (parts, [true, false], false),
                State::Other(None) | State::Empty(_) => continue,
            };
            for (through, _) in WAYS.into_iter().zip(fits).filter(|(_, fits)| *fits) {
                count(How {
                    parts: parts.clone(),
                    through,
                    is_as_set,
                });
            }
        }
        found
    }

    /// What most of its crossings have, and how many do.
    fn common(&self) -> Option<(How, usize)> {
        most(self.ways())
    }

    /// How many crossings have none because a cut leaves no room for it.
    fn without_wood(&self, parts: &FastenerParts) -> usize {
        let states = self.crossings.values();
        let states = states.filter(|state| match state {
            State::Empty(place) => place.without_wood(parts).is_some(),
            State::One(..) | State::Other(_) => false,
        });
        states.count()
    }

    /// Through how many timbers its fasteners go.
    fn is_usual_count(&self, count: usize) -> bool {
        let mut known = self.crossings.iter();
        known.any(|(timbers, state)| matches!(state, State::One(..)) && timbers.len() == count)
    }
}

/// The first one of the best.
fn most(ways: Vec<(How, usize)>) -> Option<(How, usize)> {
    let best = ways.iter().map(|(_, n)| *n).max()?;
    ways.into_iter().find(|(_, n)| *n == best)
}

/// The places where these timbers cross this one, or without one each other.
fn places_of(
    model: &Model,
    host: Option<ElementId>,
    guests: &[ElementId],
    through: Through,
) -> Vec<Place> {
    match host {
        Some(host) => places_together(model, host, guests, through),
        None => places(model, guests, through, MOST).unwrap_or_default(),
    }
}

// A double plate is two parallel hosts. Merge the two crossings by axis
// just as fastener.crossings does, without searching unrelated rafters.
fn on_support(
    model: &Model,
    host: Option<ElementId>,
    under: Option<ElementId>,
    guests: &[ElementId],
    through: Through,
) -> Vec<Place> {
    let (Some(top), Some(bottom)) = (host, under) else {
        return places_of(model, host, guests, through);
    };
    guests
        .iter()
        .filter(|id| **id != top && **id != bottom)
        .flat_map(|id| places_together(model, *id, &[top, bottom], through))
        .filter(|place| place.timbers.len() == 3)
        .collect()
}

fn set_of(place: &Place) -> Timbers {
    place.timbers.iter().copied().collect()
}

/// The joints that can hold timbers together, by timber.
struct Holding<'a>(HashMap<ElementId, Vec<&'a Joint>>);

impl<'a> Holding<'a> {
    fn of(model: &'a Model) -> Self {
        let mut all: HashMap<ElementId, Vec<&Joint>> = HashMap::new();
        for joint in model.joints().filter(|joint| joint.params.is_hardware()) {
            for id in joint.params.elements() {
                all.entry(id).or_default().push(joint);
            }
        }
        Self(all)
    }

    fn on(&self, a: ElementId, b: ElementId) -> impl Iterator<Item = &'a Joint> {
        let of_a = self.0.get(&a).into_iter().flatten().copied();
        of_a.filter(move |joint| joint.params.elements().contains(&b))
    }

    /// The joints that hold some timbers of a crossing together. A screw through two rafters into the ridge purlin is not
    /// the one of the two rafters alone.
    fn at(
        &self,
        host: Option<ElementId>,
        under: Option<ElementId>,
        timbers: &Timbers,
    ) -> Vec<&'a Joint> {
        let mut found: BTreeMap<JointId, &'a Joint> = BTreeMap::new();
        let mut take = |a: ElementId, b: ElementId| {
            found.extend(self.on(a, b).map(|joint| (joint.id, joint)));
        };
        match host {
            Some(host) => {
                // The two plates are shared by every screw in the row.
                let guests = timbers
                    .iter()
                    .filter(|id| **id != host && Some(**id) != under);
                guests.for_each(|guest| take(host, *guest));
            }
            None => {
                for (at, a) in timbers.iter().enumerate() {
                    timbers.iter().skip(at + 1).for_each(|b| take(*a, *b));
                }
                let is_within = |joint: &Joint| {
                    let mut elements = joint.params.elements().into_iter();
                    elements.all(|id| timbers.contains(&id))
                };
                if found.values().any(|joint| is_within(joint)) {
                    found.retain(|_, joint| is_within(joint));
                }
            }
        }
        found.into_values().collect()
    }

    fn state(
        &self,
        model: &Model,
        place: &Place,
        host: Option<ElementId>,
        under: Option<ElementId>,
    ) -> State {
        let timbers = set_of(place);
        let there = self.at(host, under, &timbers);
        // Plates and slotted holes are nothing that is set at crossings.
        let rows = there.iter().filter_map(|joint| match &joint.params {
            JointParams::Fastener(row) => {
                let is_plain = row.parts.plate.is_none() && row.parts.slot.is_none();
                is_plain.then_some(row)
            }
            _ => None,
        });
        let rows: Vec<_> = rows.collect();
        let row = match (there.len(), rows.as_slice()) {
            (0, _) => return State::Empty(place.clone()),
            (1, [row]) => row,
            (_, rows) => return State::Other(rows.first().map(|row| row.parts.clone())),
        };
        // Both rafters are held at the ridge by one in the joint between them, as it was set before.
        let is_there = |place: &Place| row.is_at(model, place) || row.is_in_seam(model, place);
        let is_plumb = || {
            let guests: Vec<ElementId> = timbers.iter().copied().collect();
            let plumb = on_support(model, host, under, &guests, Through::Plumb);
            plumb.iter().any(is_there)
        };
        match [is_there(place), is_plumb()] {
            [false, false] => State::Other(Some(row.parts.clone())),
            fits => State::One(row.parts.clone(), fits),
        }
    }

    /// Those of a crossing that nothing holds there.
    fn bare(
        &self,
        host: Option<ElementId>,
        under: Option<ElementId>,
        timbers: &Timbers,
    ) -> Timbers {
        let held = self.at(host, under, timbers);
        let held: Timbers = held.iter().flat_map(|own| own.params.elements()).collect();
        let bare = timbers.iter().copied();
        bare.filter(|id| Some(*id) != host && Some(*id) != under && !held.contains(id))
            .collect()
    }
}

/// The one of `hosts` that all other timbers of a fastener cross on one line, or beside the joint at which they end there. The
/// lowest if there are several.
fn host_of(model: &Model, elements: &[ElementId], hosts: &[ElementId]) -> Option<ElementId> {
    let mut first = None;
    for host in hosts {
        let others: Vec<ElementId> = elements.iter().copied().filter(|id| id != host).collect();
        let each = places_on(model, *host, &others, Through::Square);
        if each.is_empty() || each.len() != others.len() {
            continue;
        }
        if !each.iter().all(|(_, place)| place.seam.is_some())
            && places_together(model, *host, &others, Through::Square).len() != 1
        {
            continue;
        }
        let mut below = each.iter();
        if below.all(|(_, place)| place.timbers.first() == Some(host)) {
            return Some(*host);
        }
        first = first.or(Some(*host));
    }
    first
}

fn name_of(model: &Model, id: ElementId) -> &str {
    let element = model.element(id);
    element.map_or("", |element| element.attributes.name.as_str())
}

/// Everything that belongs to one of these constructions.
fn parts_of<'a>(constructions: impl Iterator<Item = &'a Construction>) -> BTreeSet<ElementId> {
    let parts = constructions.flat_map(Construction::part_keys);
    parts.map(|(_, id)| id).collect()
}

/// The groups in which somebody fastened a crossing by hand. `made` are the joints that nobody made by hand, `built` the timbers
/// of all constructions, also of others.
fn groups<'a>(
    model: &Model,
    constructions: impl Iterator<Item = &'a Construction>,
    made: &BTreeSet<JointId>,
    built: &BTreeSet<ElementId>,
) -> Vec<Group> {
    let seeds = by_hand(model, made).filter(|joint| joint.enabled);
    let seeds = seeds.filter_map(|joint| match &joint.params {
        JointParams::Fastener(row) if row.elements.len() > 1 => Some(row.elements.as_slice()),
        _ => None,
    });
    let seeds: Vec<&[ElementId]> = seeds.collect();
    if seeds.is_empty() {
        return Vec::new();
    }
    let holding = Holding::of(model);
    let mut found = Vec::new();
    for construction in constructions {
        let own: BTreeSet<ElementId> = construction.part_keys().map(|(_, id)| id).collect();
        let mut known: BTreeSet<(Option<ElementId>, &str)> = BTreeSet::new();
        for elements in &seeds {
            let others = elements.iter().copied().filter(|id| !own.contains(id));
            let others: Vec<ElementId> = others.collect();
            let is_loose = !others.is_empty();
            let (low, under) = match others.as_slice() {
                [] => {
                    let Some(low) = host_of(model, elements, elements) else {
                        continue;
                    };
                    (low, None)
                }
                [one] if elements.len() > 1 => {
                    if (elements.len() > 2 && elements.first() == Some(one) && built.contains(one))
                        || host_of(model, elements, &others).is_none()
                        || built.contains(one) && host_of(model, elements, elements) != Some(*one)
                    {
                        continue;
                    }
                    (*one, None)
                }
                [top, bottom]
                    if elements.len() == 3
                        && elements.first().is_some_and(|id| own.contains(id))
                        && name_of(model, *top) == name_of(model, *bottom)
                        && model.element(*top).zip(model.element(*bottom)).is_some_and(
                            |(a, b)| a.frame.x().dot(b.frame.x()).abs() > 1. - 1e-8,
                        ) =>
                {
                    (*top, Some(*bottom))
                }
                _ => continue,
            };
            let host_name = name_of(model, low);
            for guest in elements.iter().filter(|id| **id != low && own.contains(id)) {
                let name = name_of(model, *guest);
                let is_one = is_loose || elements.len() > 2 || name != host_name;
                let host = is_one.then_some(low);
                if !known.insert((host, name)) {
                    continue;
                }
                let guests = guests(model, &own, name);
                let places = on_support(model, host, under, &guests, Through::Square);
                let bare = places.iter().flat_map(|place| {
                    let timbers = set_of(place);
                    holding.bare(host, under, &timbers)
                });
                let bare = bare.collect();
                let crossings = places.iter();
                let crossings = crossings
                    .map(|place| (set_of(place), holding.state(model, place, host, under)));
                found.push(Group {
                    construction: construction.id,
                    host,
                    under,
                    name: name.to_owned(),
                    host_name: host_name.to_owned(),
                    is_loose,
                    crossings: crossings.collect(),
                    bare,
                });
            }
        }
    }
    found
}

fn guests(model: &Model, own: &BTreeSet<ElementId>, name: &str) -> Vec<ElementId> {
    let guests = own.iter().copied();
    guests.filter(|id| name_of(model, *id) == name).collect()
}

/// `#1-3,#7`, as the command line takes it.
fn numbers(ids: &BTreeSet<ElementId>) -> String {
    let mut runs: Vec<(u64, u64)> = Vec::new();
    for ElementId(id) in ids {
        match runs.last_mut() {
            Some((_, last)) if last.checked_add(1) == Some(*id) => *last = *id,
            _ => runs.push((*id, *id)),
        }
    }
    let run = |(from, to): (u64, u64)| match to - from {
        0 => format!("#{from}"),
        1 => format!("#{from},#{to}"),
        _ => format!("#{from}-{to}"),
    };
    runs.into_iter().map(run).collect::<Vec<_>>().join(",")
}

/// The line that fastens the crossings of these timbers in this way.
fn line(how: &How, ids: &BTreeSet<ElementId>) -> Message {
    let parts = &how.parts;
    let (en, de) = match parts.kind {
        FastenerKind::Bolt => ("bolt", "bolzen"),
        FastenerKind::Screw => ("screw", "holzschraube"),
        FastenerKind::Dowel => ("dowel", "dowel"),
        FastenerKind::Peg => ("peg", "peg"),
        FastenerKind::Rod => ("rod", "gewindestange"),
        FastenerKind::Bore => ("bore", "bore"),
    };
    let washers = parts.washers.map(|washers| match washers {
        Washers::Both => "both",
        Washers::Head => "head",
        Washers::Nut => "nut",
        Washers::None => "none",
    });
    let values = |language: Language| {
        let mut values = vec![mm(parts.diameter, language)];
        values.extend(parts.length.map(|length| mm(length, language)));
        for (name, depth) in [
            ("head_depth", parts.head.depth),
            ("nut_depth", parts.nut.depth),
        ] {
            if depth > 0.0 {
                values.push(format!("{name}={}", mm(depth, language)));
            }
        }
        values.extend(washers.map(|washers| format!("washers={washers}")));
        if how.through == Through::Plumb {
            values.push("direction=plumb".to_owned());
        }
        values.join(" ")
    };
    let ids = numbers(ids);
    Message::new(
        format!("“fasten {ids} {en} {}”", values(Language::English)),
        format!("„verschrauben {ids} {de} {}“", values(Language::German)),
    )
}

/// Changes the value that goes with this one, a new one if there is none.
fn with<K: PartialEq, T: Default>(all: &mut Vec<(K, T)>, key: K, change: impl FnOnce(&mut T)) {
    match all.iter_mut().find(|(known, _)| *known == key) {
        Some((_, own)) => change(own),
        None => {
            let mut own = T::default();
            change(&mut own);
            all.push((key, own));
        }
    }
}

/// Crossings without a fastener.
#[derive(Default)]
struct Left {
    crossings: usize,
    guests: BTreeSet<ElementId>,
    hosts: BTreeSet<ElementId>,
}

impl Left {
    fn add(&mut self, host: Option<ElementId>, timbers: &Timbers) {
        self.crossings += 1;
        self.hosts.extend(host);
        let guests = timbers.iter().filter(|id| Some(**id) != host);
        self.guests.extend(guests);
    }

    fn all(&self) -> BTreeSet<ElementId> {
        self.guests.union(&self.hosts).copied().collect()
    }

    /// `#12 Rafter and #13 Rafter on #3 Purlin`, in both languages.
    fn named(&self, model: &Model) -> (String, String) {
        let names = |ids: &BTreeSet<ElementId>| {
            let ids: Vec<ElementId> = ids.iter().copied().collect();
            listed(model, &ids, MORE)
        };
        let (guests, hosts) = (names(&self.guests), names(&self.hosts));
        if self.hosts.is_empty() {
            return guests;
        }
        (
            format!("{} on {}", guests.0, hosts.0),
            format!("{} auf {}", guests.1, hosts.1),
        )
    }
}

/// Fasteners that a change set.
#[derive(Default)]
struct Set {
    lengths: Vec<f64>,
    at: Left,
}

/// A rafter that an opening divides keeps its number in one of its pieces only. The fasteners of the other piece go over to that.
fn hand_over(was: &Model, groups: &[Group], made: &BTreeSet<JointId>, doc: &mut Doc) {
    let model = &doc.model;
    let holding = Holding::of(model);
    let mut next = Vec::new();
    for joint in by_hand(model, made).filter(|joint| joint.enabled) {
        let JointParams::Fastener(row) = &joint.params else {
            continue;
        };
        let old = match was.joint(joint.id).map(|joint| &joint.params) {
            Some(JointParams::Fastener(old)) if old.elements == row.elements => old,
            _ => continue,
        };
        let timbers: Timbers = row.elements.iter().copied().collect();
        let over = groups.iter().find_map(|group| {
            let mut known = group.crossings.keys();
            if !known.any(|own| own.is_subset(&timbers)) {
                return None;
            }
            let gone = timbers.iter().copied().find(|gone| {
                let mut others = timbers.iter().filter(|id| *id != gone);
                Some(*gone) != group.host
                    && others.all(|id| places_on(model, *id, &[*gone], Through::Square).is_empty())
            })?;
            let mut all = doc.constructions.iter();
            let construction = all.find(|own| own.id == group.construction)?;
            let own: BTreeSet<ElementId> = construction.part_keys().map(|(_, id)| id).collect();
            let guests = guests(model, &own, &group.name);
            let rest: Timbers = timbers.iter().copied().filter(|id| *id != gone).collect();
            WAYS.into_iter().find_map(|through| {
                let places = on_support(model, group.host, group.under, &guests, through);
                places.iter().find_map(|place| {
                    let there = set_of(place);
                    let mut new = there.difference(&rest);
                    let (Some(next), None) = (new.next(), new.next()) else {
                        return None;
                    };
                    if *next == gone
                        || rest
                            .iter()
                            .any(|id| holding.on(*id, *next).next().is_some())
                    {
                        return None;
                    }
                    let pair = (gone, *next);
                    let there = [
                        row.handed_over(model, model, pair),
                        old.handed_over(was, model, pair),
                    ];
                    there
                        .into_iter()
                        .flatten()
                        .find(|row| row.is_at(model, place) || row.is_in_seam(model, place))
                })
            })
        });
        next.extend(over.map(|row| (joint.id, JointParams::Fastener(Box::new(row)))));
    }
    for (id, params) in next {
        // Where it is refused, it stays as it was and is told as one that lost its timber.
        let _ = doc.model.replace_joint(id, params);
    }
}

/// After walls, floors, roofs and the like were worked out anew: their new crossings are fastened as the others on the same timber
/// are, if all of these are fastened by hand in the same way. Otherwise a note counts them and gives the line that does it.
/// `before` are the constructions as they were in `was`.
pub(crate) fn fasten_new<'a>(
    was: &Model,
    before: impl Iterator<Item = &'a Construction>,
    doc: &mut Doc,
    notes: &mut Vec<Message>,
) {
    // What the constructions make now was made by them before, or was not there.
    let before: Vec<&Construction> = before.collect();
    let mut made = doc.made_joints();
    made.extend(before.iter().flat_map(|own| own.joints()));
    let mut built = parts_of(doc.constructions.iter());
    built.extend(parts_of(before.iter().copied()));
    let groups = groups(was, before.into_iter(), &made, &built);
    if groups.is_empty() {
        return;
    }
    hand_over(was, &groups, &made, doc);
    let model = doc.model_with_roles();
    let holding = Holding::of(&model);
    // Where one was left out or deleted, somebody decides by hand: that goes for the whole roof, not for one purlin.
    // What was drawn by hand is another matter than what the construction has of its own.
    let uneven: Vec<(u64, bool, How)> = groups
        .iter()
        .filter_map(|group| {
            let mut ways = group.ways();
            ways.retain(|(how, _)| how.is_as_set);
            let (how, count) = most(ways)?;
            let is_uneven = count < group.crossings.len() - group.without_wood(&how.parts);
            is_uneven.then_some((group.construction, group.is_loose, how))
        })
        .collect();
    let seats = |model: &Model| {
        model
            .joints()
            .filter_map(|joint| match &joint.params {
                JointParams::Birdsmouth(cut) if joint.enabled => Some((cut.purlin, cut.rafter)),
                _ => None,
            })
            .collect::<BTreeSet<_>>()
    };
    let (old_seats, now_seats) = (seats(was), seats(&model));
    let mut new: Vec<(How, bool, Option<ElementId>, Place)> = Vec::new();
    let mut why: Vec<(Message, Left)> = Vec::new();
    for group in &groups {
        let Some(construction) = doc
            .constructions
            .iter()
            .find(|own| own.id == group.construction)
        else {
            continue;
        };
        let own: BTreeSet<ElementId> = construction.part_keys().map(|(_, id)| id).collect();
        let is_there = group.host.is_none_or(|host| match group.is_loose {
            true => model.element(host).is_some(),
            false => own.contains(&host),
        });
        let Some((how, _)) = group.common().filter(|_| is_there) else {
            continue;
        };
        let is_usual = how.is_as_set
            && !uneven.iter().any(|(id, is_loose, other)| {
                *id == group.construction && *is_loose == group.is_loose && *other == how
            });
        let guests = guests(&model, &own, &group.name);
        let seated = group.host.is_some_and(|host| {
            let neighbours = group
                .crossings
                .iter()
                .filter(|(_, state)| !matches!(state, State::Empty(_)))
                .flat_map(|(ids, _)| ids.iter())
                .filter(|id| **id != host && Some(**id) != group.under);
            let total = neighbours.clone().count();
            neighbours
                .filter(|id| old_seats.contains(&(host, **id)))
                .count()
                > total / 2
        });
        for place in on_support(&model, group.host, group.under, &guests, how.through) {
            let timbers = set_of(&place);
            let bare = holding.bare(group.host, group.under, &timbers);
            if bare.is_subset(&group.bare) {
                continue;
            }
            if holding.at(group.host, group.under, &timbers).is_empty() {
                if let Some(host) = group.host
                    && seated
                    && let Some(id) = bare
                        .iter()
                        .find(|id| Some(**id) != group.under && !now_seats.contains(&(host, **id)))
                {
                    let (rafter, plate) = (model.called(*id), model.called(host));
                    notes.push(Message::new(
                        format!("{rafter} has no birdsmouth on {plate}, unlike most neighbouring rafters. Cut the seat before fastening it."),
                        format!("{rafter} hat anders als die meisten Nachbarn keine Kerve auf {plate}. Vor dem Verschrauben die Kerve schneiden."),
                    ));
                    continue;
                }
                let is_usual = is_usual && group.is_usual_count(timbers.len());
                new.push((how.clone(), is_usual, group.host, place));
            } else {
                let reason = partial();
                with(&mut why, reason, |left| left.add(group.host, &timbers));
            }
        }
    }
    let mut set: Vec<(How, Set)> = Vec::new();
    let mut left: Vec<(How, Left)> = Vec::new();
    let mut count = 0;
    for (how, is_usual, host, place) in new {
        let timbers = set_of(&place);
        if !is_usual || count >= MOST {
            with(&mut left, how, |left| left.add(host, &timbers));
            continue;
        }
        let one = fasten(&model, std::slice::from_ref(&place), &how.parts).pop();
        let reason = match one {
            Some(Ok(one)) => {
                let params = JointParams::Fastener(Box::new(one.fastener));
                match doc.model.add_joint(params) {
                    Ok(id) => {
                        if how.parts.kind == FastenerKind::Bolt {
                            doc.centred_bolts.insert(id);
                        }
                        count += 1;
                        with(&mut set, how, |set| {
                            set.lengths.push(one.length);
                            set.at.add(host, &timbers);
                        });
                        continue;
                    }
                    Err(error) => Message::from(&error),
                }
            }
            Some(Err(why)) => match reason(&model, &why) {
                Some(reason) => reason,
                None => continue,
            },
            None => continue,
        };
        with(&mut why, reason, |left| left.add(host, &timbers));
    }
    for (how, set) in &set {
        let (n, at) = (set.lengths.len(), set.at.named(&model));
        let (kind, size) = (
            kind_names(how.parts.kind, n),
            sizes(&how.parts, &set.lengths),
        );
        notes.push(Message::new(
            format!(
                "{n} {} set at new crossings, as at the others: {}. {}.",
                kind.0, size.en, at.0
            ),
            format!(
                "{n} {} an neuen Kreuzungen gesetzt, wie an den anderen: {}. {}.",
                kind.1, size.de, at.1
            ),
        ));
    }
    for (reason, left) in &why {
        let (n, at) = (left.crossings, left.named(&model));
        let (en, de) = (
            reason.en.trim_end_matches('.'),
            reason.de.trim_end_matches('.'),
        );
        notes.push(Message::new(
            format!(
                "{n} new {} not fastened as the others are, {}: {en}.",
                plural(n, "crossing is", "crossings are"),
                at.0
            ),
            format!(
                "{n} neue {} nicht verbunden wie die anderen, {}: {de}.",
                plural(n, "Kreuzung ist", "Kreuzungen sind"),
                at.1
            ),
        ));
    }
    for (how, left) in &left {
        let (n, at, line) = (left.crossings, left.named(&model), line(how, &left.all()));
        let why = why_left(how);
        notes.push(Message::new(
            format!(
                "{n} new {} no fastener, as {}: {}. {} sets {}.",
                plural(n, "crossing has", "crossings have"),
                why.en,
                at.0,
                line.en,
                each_one(how, n).en
            ),
            format!(
                "{n} neue {} kein Verbindungsmittel, weil {}: {}. {} setzt {}.",
                plural(n, "Kreuzung hat", "Kreuzungen haben"),
                why.de,
                at.1,
                line.de,
                each_one(how, n).de
            ),
        ));
    }
}

fn why_left(how: &How) -> Message {
    match how.is_as_set {
        true => Message::new(
            "the others are not all fastened alike",
            "die anderen nicht alle gleich verbunden sind",
        ),
        false => Message::new(
            "the others do not have exactly one in the middle",
            "an den anderen nicht genau eins in der Mitte sitzt",
        ),
    }
}

/// What the line sets at so many crossings.
fn each_one(how: &How, n: usize) -> Message {
    match how.is_as_set {
        true => Message::new(plural(n, "it", "them"), plural(n, "es", "sie")),
        false => Message::new("one in the middle of each", "je eins in die Mitte"),
    }
}

fn partial() -> Message {
    Message::new(
        "a fastener that does not go through all of its timbers sits there",
        "Dort sitzt ein Verbindungsmittel, das nicht durch alle Hölzer geht",
    )
}

/// Why a crossing gets none. `None` if there is one.
fn reason(model: &Model, why: &Unfastened) -> Option<Message> {
    let reason = match why {
        Unfastened::Fastened => return None,
        Unfastened::NoSpace { timber, is_head } => {
            let name = model.called(*timber);
            let (en, de) = match is_head {
                true => ("the head", "den Kopf"),
                false => ("the nut", "die Mutter"),
            };
            Message::new(
                format!("there is no room for {en}, {name} is there"),
                format!("Für {de} ist kein Platz, dort sitzt {name}"),
            )
        }
        Unfastened::NoWood(timber) => {
            let name = model.called(*timber);
            Message::new(
                format!("{name} has no wood at the middle of the crossing"),
                format!("In der Mitte der Kreuzung hat {name} kein Holz"),
            )
        }
        Unfastened::TooShort { timber, .. } => {
            let name = model.called(*timber);
            Message::new(
                format!("it does not get into {name}"),
                format!("Sie reicht nicht bis in {name}"),
            )
        }
        Unfastened::Other(error) => Message::from(error),
    };
    Some(reason)
}

/// What the check says of crossings that have none.
#[derive(Debug, Clone, PartialEq)]
enum Lack {
    /// None. This is told with the line that sets them.
    Nothing,
    /// A cut has taken the wood of the timber on which the others lie, or of one of these.
    NoWood {
        is_host: bool,
    },
    Other(Message),
}

/// Crossings without a fastener for one reason.
#[derive(Default)]
struct Lacking {
    left: Left,
    /// How many others have one.
    there: usize,
    /// Those that have no wood.
    short: BTreeSet<ElementId>,
    place: Option<DVec3>,
}

/// The crossings of a group that have none, what stands against the usual one there, and the timber that has no wood.
fn lacking(
    model: &Model,
    holding: &Holding<'_>,
    group: &Group,
    how: &How,
) -> Vec<(Lack, Option<ElementId>, Place)> {
    let guests: BTreeSet<ElementId> = group.crossings.keys().flatten().copied().collect();
    let guests: Vec<ElementId> = guests.into_iter().collect();
    // The same places that the line finds.
    let mut places = on_support(model, group.host, group.under, &guests, how.through);
    places.retain(|place| {
        holding
            .at(group.host, group.under, &set_of(place))
            .is_empty()
    });
    // Rafters without a seat on the ridge purlin can be held by those of the other side.
    let is_held = |place: &Place| {
        let mut own = place.timbers.iter().filter(|id| Some(**id) != group.host);
        group.host.is_some()
            && own.all(|own| {
                let mut others = guests.iter();
                others.any(|id| {
                    id != own && Some(*id) != group.host && holding.on(*own, *id).next().is_some()
                })
            })
    };
    let tried = fasten(model, &places, &how.parts);
    let found = tried.into_iter().zip(places).filter_map(|(one, place)| {
        let (lack, short) = match one {
            Ok(_) => (Lack::Nothing, None),
            Err(Unfastened::NoWood(_)) if is_held(&place) => return None,
            Err(Unfastened::NoWood(timber)) => {
                let is_host = Some(timber) == group.host;
                (Lack::NoWood { is_host }, Some(timber))
            }
            Err(why) => (Lack::Other(reason(model, &why)?), None),
        };
        Some((lack, short, place))
    });
    found.collect()
}

/// One finding for the crossings that were left out where many of the same kind have the same fastener, with the line that sets
/// them, and another one for those at which it cannot be set.
pub(crate) fn left_out(doc: &Doc, is_in_scope: impl Fn(u64) -> bool) -> Vec<Finding> {
    let built = parts_of(doc.constructions.iter());
    let groups = groups(
        &doc.model,
        doc.constructions.iter(),
        &doc.made_joints(),
        &built,
    );
    if groups.iter().all(|group| group.bare.is_empty()) {
        return Vec::new();
    }
    let model = &doc.model_with_roles();
    let holding = Holding::of(model);
    // By construction and by the names of host and guest.
    type Kinds<'a> = BTreeMap<(u64, &'a str, &'a str), Vec<((How, Lack), Lacking)>>;
    let mut kinds = Kinds::new();
    let mut findings = Vec::new();
    let mut told = BTreeSet::new();
    for group in &groups {
        // Unlike a missing row, a fastener that leaves timber loose can be seen
        // without four neighbours to compare it with.
        for (timbers, state) in &group.crossings {
            if timbers.len() < 3
                || matches!(state, State::Empty(_))
                || !timbers.iter().any(|id| is_in_scope(id.0))
                || holding.bare(group.host, group.under, timbers).is_empty()
            {
                continue;
            }
            let held = holding.at(group.host, group.under, timbers);
            if !held
                .iter()
                .any(|j| j.enabled && matches!(j.params, JointParams::Fastener(_)))
                || !told.insert(timbers)
            {
                continue;
            }
            let mut left = Left::default();
            left.add(group.host, timbers);
            let (en, de) = left.named(model);
            let reason = partial();
            let text = Message::new(
                format!("Crossing {en}: {}.", reason.en),
                format!("Kreuzung {de}: {}.", reason.de),
            );
            let mut finding = Finding::new("joint", Severity::Warning, text);
            finding.elements = timbers.iter().map(|id| id.0).collect();
            findings.push(finding);
        }
        let Some((how, count)) = group.common().filter(|(_, count)| *count >= ASKED_FROM) else {
            continue;
        };
        let key = (
            group.construction,
            group.host_name.as_str(),
            group.name.as_str(),
        );
        for (why, short, place) in lacking(model, &holding, group, &how) {
            let found = kinds.entry(key).or_default();
            with(found, (how.clone(), why), |own| {
                let hosts = &own.left.hosts;
                if own.left.crossings == 0 || group.host.is_some_and(|id| !hosts.contains(&id)) {
                    own.there += count;
                }
                own.left.add(group.host, &set_of(&place));
                own.short.extend(short);
                own.place = own.place.or(Some(place.on));
            });
        }
    }
    for ((construction, ..), found) in kinds {
        for ((how, why), own) in found {
            if !own.left.all().iter().any(|id| is_in_scope(id.0)) {
                continue;
            }
            let said = match why {
                Lack::Nothing => says_line(model, &how, &own),
                Lack::Other(reason) => says_reason(model, &how, &own, &reason),
                Lack::NoWood { is_host } => {
                    let help = help_without_wood(doc, construction, &own, is_host);
                    says_no_wood(model, &how, &own, &help)
                }
            };
            let mut finding = Finding::new("joint", Severity::Warning, said);
            let (guests, hosts) = (own.left.guests.iter(), own.left.hosts.iter());
            finding.elements = guests.chain(hosts).map(|id| id.0).collect();
            finding.place = own.place;
            findings.push(finding);
        }
    }
    findings
}

fn says_line(model: &Model, how: &How, own: &Lacking) -> Message {
    let (n, at, line) = (
        own.left.crossings,
        own.left.named(model),
        line(how, &own.left.all()),
    );
    let (there, kind) = (own.there, kind_names(how.parts.kind, own.there));
    Message::new(
        format!(
            "{n} {} no fastener, {there} of the same kind have {}: {}. {} sets {}.",
            plural(n, "crossing has", "crossings have"),
            kind.0,
            at.0,
            line.en,
            each_one(how, n).en
        ),
        format!(
            "{n} {} kein Verbindungsmittel, {there} gleiche haben {}: {}. {} setzt {}.",
            plural(n, "Kreuzung hat", "Kreuzungen haben"),
            kind.1,
            at.1,
            line.de,
            each_one(how, n).de
        ),
    )
}

fn says_reason(model: &Model, how: &How, own: &Lacking, reason: &Message) -> Message {
    let (n, at) = (own.left.crossings, own.left.named(model));
    let (there, kind) = (own.there, kind_names(how.parts.kind, own.there));
    let (en, de) = (
        reason.en.trim_end_matches('.'),
        reason.de.trim_end_matches('.'),
    );
    Message::new(
        format!(
            "{n} {} no fastener, {there} of the same kind have {}: {}. The same one cannot be set there: {en}.",
            plural(n, "crossing has", "crossings have"),
            kind.0,
            at.0,
        ),
        format!(
            "{n} {} kein Verbindungsmittel, {there} gleiche haben {}: {}. Das gleiche lässt sich dort nicht setzen: {de}.",
            plural(n, "Kreuzung hat", "Kreuzungen haben"),
            kind.1,
            at.1,
        ),
    )
}

/// `#4 Rafter and #5 Rafter have no wood for the hole at #9 Ridge purlin`.
fn says_no_wood(model: &Model, how: &How, own: &Lacking, help: &Message) -> Message {
    let all = own.left.all();
    let names = |ids: Vec<ElementId>| listed(model, &ids, MORE);
    let short = names(own.short.iter().copied().collect());
    let others: Vec<ElementId> = all.difference(&own.short).copied().collect();
    let others = match others.is_empty() {
        true => ("the crossing".to_owned(), "der Kreuzung".to_owned()),
        false => names(others),
    };
    let (n, there) = (own.short.len(), own.there);
    let kind = kind_names(how.parts.kind, there);
    Message::new(
        format!(
            "{} {} no wood for a fastener at {}, a cut or a notch has taken it; {there} {} {}. {}",
            short.0,
            plural(n, "has", "have"),
            others.0,
            plural(
                there,
                "crossing of the same kind has",
                "crossings of the same kind have"
            ),
            kind.0,
            help.en
        ),
        format!(
            "{} {} an {} kein Holz für ein Verbindungsmittel, ein Schnitt oder eine Kerbe hat es genommen; {there} gleiche {} {}. {}",
            short.1,
            plural(n, "hat", "haben"),
            others.1,
            plural(there, "Kreuzung hat", "Kreuzungen haben"),
            kind.1,
            help.de
        ),
    )
}

/// What helps where a timber has no wood on the other one. For rafters without a seat it is a wider ridge purlin.
fn help_without_wood(doc: &Doc, construction: u64, own: &Lacking, is_host: bool) -> Message {
    let mut all = doc.constructions.iter();
    let construction = all.find(|known| known.id == construction);
    let is_ridge = construction.is_some_and(|known| {
        let mut parts = known.part_keys();
        parts.any(|(key, id)| key.ends_with("/ridge") && own.left.hosts.contains(&id))
    });
    if is_host || !is_ridge {
        return Message::new(
            "Hold them there in another way, such as with a plate or an angle bracket.",
            "Dort anders halten, etwa mit einem Blech oder einem Winkel.",
        );
    }
    let width = construction.and_then(|known| match &known.recipe {
        Recipe::Roof(plan) => plan.wider_ridge(),
        _ => None,
    });
    match width {
        Some(width) => Message::new(
            format!(
                "Hold the rafters at the ridge, such as with a plate across both, or take a ridge purlin {width:.0} mm wide, which gives both sides a seat."
            ),
            format!(
                "Die Sparren am First halten, etwa mit einer Lasche über beide, oder eine {width:.0} mm breite Firstpfette nehmen, dann haben beide Seiten Auflager."
            ),
        ),
        None => Message::new(
            "Hold the rafters at the ridge, such as with a plate across both.",
            "Die Sparren am First halten, etwa mit einer Lasche über beide.",
        ),
    }
}
