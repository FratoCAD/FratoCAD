//! Whether one stud lying flat behind a wall that ends at another one holds its screws: tried on a copy of the drawing, as
//! the rule of a group is for all such places and can cost screws at another one.
//! Specification: `docs/specs/element-screws.md`, section 5.

use std::collections::BTreeMap;

use frato_command::Message;
use frato_wall::{Backing, Chosen, Details, Situation, TeeRules, Wall};
use serde_json::json;

use crate::constructions::{Change, rework};
use crate::detail_groups::Group;
use crate::doc::Doc;
use crate::element_screws::counted;
use crate::screw_remarks::wall_of;
use crate::screw_sides::OwnEnd;
use crate::screw_wants::Want;
use crate::walls::plans_mut;

/// So many single places are tried for one answer.
const MOST_PLACES: usize = 8;

/// How many screws there are at which place.
type Screws = BTreeMap<String, u32>;

/// What was tried for one answer.
#[derive(Default)]
pub(crate) struct FlatStuds {
    now: Option<Screws>,
    /// By the group, or by the wall if it has none. None if it cannot be had like that.
    all: BTreeMap<Result<String, u32>, Option<Screws>>,
    places: usize,
}

fn lie_flat(details: &mut Details) {
    details.tee.get_or_insert_with(TeeRules::default).base = Backing::Flat;
}

/// The screws if the walls were like this.
fn screws_with(doc: &Doc, mut change: impl FnMut(&mut Wall)) -> Option<Screws> {
    let mut plans = doc.constructions.plans();
    let walls = plans_mut(&mut plans).flat_map(|plan| &mut plan.set.walls);
    walls.for_each(&mut change);
    let mut copy = doc.clone();
    rework(&mut copy, Change::to(plans), &mut Vec::new()).ok()?;
    copy.prune();
    Some(counted(doc, &copy))
}

/// Whether a drawn detail says what stands there: it has no such value.
fn is_drawn(group: &Group) -> bool {
    let usual = group.of(Situation::Tee).next();
    usual.is_some_and(|own| !own.details.drawn.is_empty())
}

impl FlatStuds {
    /// The line with which such a stud holds the screws at this place, if no other place loses any.
    pub fn way(&mut self, doc: &Doc, key: &str) -> Option<Message> {
        let mut wants = doc.constructions.iter().flat_map(|own| &own.screws);
        let want: &Want = wants.find(|own| own.key == key)?;
        let now = self.now.get_or_insert_with(|| counted(doc, doc));
        let helps = |then: &Screws| {
            let count = |all: &Screws, key: &str| all.get(key).copied().unwrap_or_default();
            count(then, key) > count(now, key)
                && now
                    .iter()
                    .all(|(other, screws)| count(then, other) >= *screws)
        };
        let (_, host) = wall_of(doc, want.walls.1?)?;
        let group = host.group.as_ref();
        let group = group.map(|mark| (doc.details.by_id(&mark.id), mark));
        let stud = Message::new(
            "One stud lying flat behind it holds them",
            "Ein flach liegender Ständer dahinter hält sie",
        );
        let by = group.map_or(Err(host.id.0), |(_, mark)| Ok(mark.id.clone()));
        let for_all = self.all.entry(by.clone()).or_insert_with(|| {
            if group.is_some_and(|(own, _)| own.is_some_and(is_drawn)) {
                return None;
            }
            screws_with(doc, |wall| {
                let is_meant = match &by {
                    Ok(id) => wall.group.as_ref().is_some_and(|own| own.id == *id),
                    Err(number) => wall.id.0 == *number,
                };
                if is_meant {
                    lie_flat(&mut wall.details);
                }
            })
        });
        if for_all.as_ref().is_some_and(helps) {
            return Some(match group {
                Some((_, mark)) => Message::new(
                    format!("{}: “detailrule \"{}\" tee base=flat”.", stud.en, mark.name),
                    format!(
                        "{}: „detailregel \"{}\" T-Stoß nagelbasis=flach“.",
                        stud.de, mark.name
                    ),
                ),
                None => Message::new(stud.en + ".", stud.de + "."),
            });
        }
        let end = OwnEnd::of(doc, want)?;
        if !end.detail().details.drawn.is_empty() || self.places >= MOST_PLACES {
            return None;
        }
        self.places += 1;
        let mut detail: Chosen = end.detail().clone();
        lie_flat(&mut detail.details);
        let (wall, at_start) = end.place();
        let then = screws_with(doc, |own| {
            if own.id == wall {
                let slot = if at_start {
                    &mut own.start_detail
                } else {
                    &mut own.end_detail
                };
                *slot = Some(detail.clone());
            }
        });
        if !then.as_ref().is_some_and(helps) {
            return None;
        }
        let lines = end.lines(&[("base".to_owned(), json!("flat"))]);
        Some(Message::new(
            format!("{}, at this place alone with {}.", stud.en, lines.en),
            format!("{}, nur an dieser Stelle mit {}.", stud.de, lines.de),
        ))
    }
}
