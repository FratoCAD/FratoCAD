//! Two ways of `list.assign` that go by where numbers and parts lie: a whole range of numbers is shifted, and
//! parts are counted in the order in which a line across the model meets them. See `docs/specs/checks.md`.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{CommandError, Message, Outcome, plural};
use frato_geom::DVec3;
use frato_timber::ElementId;

use crate::commands::refused;
use crate::diffs::points_of;
use crate::numbers::MOST_NUMBER;
use crate::params::{Args, bad, need};
use crate::session::Session;

/// A line shorter than this, in millimetres, as it is seen, has no direction.
const SHORTEST: f64 = 1.0;
/// What the line passes by at less than this still counts as met, in millimetres.
const TOUCHES: f64 = 0.01;

/// A line on a plane that is seen square to it.
struct Line {
    start: DVec3,
    along: DVec3,
    aside: DVec3,
    length: f64,
}

impl Line {
    fn new(start: DVec3, end: DVec3, seen: DVec3) -> Option<Self> {
        let seen = seen.try_normalize()?;
        let way = (end - start).reject_from_normalized(seen);
        let length = way.length();
        (length >= SHORTEST).then(|| {
            let along = way / length;
            Self {
                start,
                along,
                aside: seen.cross(along),
                length,
            }
        })
    }

    /// How far along the line the body with these corners begins, 0 if the line begins in it. The outline of a convex
    /// body is met where the lines between its corners are, the outermost of them.
    fn meets(&self, corners: &[DVec3]) -> Option<f64> {
        let seen = corners.iter().map(|corner| {
            let from = *corner - self.start;
            (from.dot(self.along), from.dot(self.aside))
        });
        let seen: Vec<(f64, f64)> = seen.collect();
        let (mut low, mut high) = (f64::MAX, f64::MIN);
        for (index, (x, y)) in seen.iter().enumerate() {
            if y.abs() <= TOUCHES {
                (low, high) = (low.min(*x), high.max(*x));
            }
            for (other_x, other_y) in seen.iter().skip(index + 1) {
                if y * other_y < 0.0 {
                    let at = x + (other_x - x) * y / (y - other_y);
                    (low, high) = (low.min(at), high.max(at));
                }
            }
        }
        (low <= self.length + TOUCHES && high >= -TOUCHES).then_some(low.max(0.0))
    }
}

impl Session {
    /// Those of the chosen parts that the line from `start` to `end` meets, seen in the direction `seen` (from above
    /// without one), in the order in which it does; all of them as they are without a line.
    pub(crate) fn met_by_line(
        &self,
        args: &Args,
        chosen: Vec<ElementId>,
        notes: &mut Vec<Message>,
    ) -> Result<Vec<ElementId>, CommandError> {
        let (start, end) = match (args.vector("start"), args.vector("end")) {
            (None, None) => return Ok(chosen),
            (start, end) => (need(start, "start")?, need(end, "end")?),
        };
        if args.vector("along").is_some() {
            return Err(bad(
                "along",
                "a line gives the order already; leave out `along` or the line",
                "Eine Linie gibt die Reihenfolge schon vor; „along“ oder die Linie weglassen",
            ));
        }
        if args.choice("mode") != Some("count") {
            return Err(bad(
                "start",
                "a line is for counting, `mode=count`",
                "Eine Linie ist zum Zählen da, „wie=hochzählen“",
            ));
        }
        let seen = args.vector("seen").unwrap_or(DVec3::NEG_Z);
        let line = Line::new(start, end, seen).ok_or_else(|| {
            bad(
                "end",
                "seen from there, the line has no length",
                "Von dort gesehen hat die Linie keine Länge",
            )
        })?;
        let corners = self.part_corners();
        let met = chosen.iter().filter_map(|id| {
            let at = line.meets(corners.get(id)?)?;
            // Parts that begin at the same place count in the order of the choice.
            Some(((at * 100.0).round(), *id))
        });
        let mut met: Vec<(f64, ElementId)> = met.collect();
        met.sort_by(|a, b| a.0.total_cmp(&b.0));
        let missed = chosen.len() - met.len();
        if met.is_empty() {
            return Err(refused(
                "The line meets none of these parts.",
                "Die Linie trifft keines dieser Teile.",
            ));
        }
        if missed > 0 {
            notes.push(Message::new(
                format!(
                    "The line does not meet {missed} of the chosen parts; {}.",
                    plural(missed, "it stays as it is", "they stay as they are")
                ),
                format!(
                    "{missed} der gewählten Teile trifft die Linie nicht; {}.",
                    plural(missed, "es bleibt, wie es ist", "sie bleiben, wie sie sind")
                ),
            ));
        }
        Ok(met.into_iter().map(|(_, id)| id).collect())
    }

    /// The corners of the blank of each part in the world.
    fn part_corners(&self) -> BTreeMap<ElementId, Vec<DVec3>> {
        let plan = self.with_engine(|engine| {
            engine.wait_for_plan();
            engine.plan().cloned()
        });
        let Some(plan) = plan.flatten() else {
            return BTreeMap::new();
        };
        let doc = self.history.state();
        let parts = plan.parts.iter().filter_map(|planned| {
            let frame = &doc.model.element(planned.id)?.frame;
            let corners = points_of(&planned.part.blank).into_iter();
            let corners = corners.map(|corner| frame.point_to_world(corner));
            Some((planned.id, corners.collect()))
        });
        parts.collect()
    }

    /// `list.assign` with `mode=shift`: the numbers of the chosen parts, all or those from `number` to `last`, go up or
    /// down by `by`. A number stays one: every part that carries it goes along.
    pub(crate) fn shift_numbers(
        &mut self,
        args: &Args,
        purpose: &'static str,
        chosen: &BTreeSet<ElementId>,
    ) -> Result<Outcome, CommandError> {
        let by = need(args.number("by"), "by")?;
        if by == 0.0 || by.fract() != 0.0 || by.abs() > MOST_NUMBER as f64 {
            return Err(bad(
                "by",
                "a whole number other than 0 is needed, such as 100 or -20",
                "Es braucht eine ganze Zahl außer 0, etwa 100 oder -20",
            ));
        }
        let by = by as i64;
        let first = args.count("number").map_or(1, |n| n as u64);
        let last = args.count("last").map_or(MOST_NUMBER, |n| n as u64);
        if last < first {
            return Err(bad(
                "last",
                "the last number of the range lies before the first",
                "Die letzte Nummer des Bereichs liegt vor der ersten",
            ));
        }
        let doc = self.history.state();
        let existing = doc.numbers.get(purpose).cloned().unwrap_or_default();
        let is_meant = |number: u32| (first..=last).contains(&u64::from(number));
        let moved = existing.iter().filter(|(id, _)| chosen.contains(id));
        let moved: BTreeSet<u32> = moved.map(|(_, n)| *n).filter(|n| is_meant(*n)).collect();
        let (Some(low), Some(high)) = (moved.first().copied(), moved.last().copied()) else {
            return Err(refused(
                "None of these parts has a number in this range.",
                "Keines dieser Teile hat eine Nummer in diesem Bereich.",
            ));
        };
        let target = |number: u32| i64::from(number) + by;
        if target(low) < 1 || target(high) > MOST_NUMBER as i64 {
            return Err(refused(
                format!(
                    "Numbers go from 1 to {MOST_NUMBER}; {low} to {high} would become {} to {}.",
                    target(low),
                    target(high)
                ),
                format!(
                    "Nummern gehen von 1 bis {MOST_NUMBER}; aus {low} bis {high} würden {} bis {}.",
                    target(low),
                    target(high)
                ),
            ));
        }
        let targets: BTreeSet<i64> = moved.iter().map(|n| target(*n)).collect();
        let stay = existing.iter().filter(|(_, n)| !moved.contains(n));
        let highest = stay.clone().map(|(_, n)| *n).max().unwrap_or(0);
        let taken = stay
            .filter(|(_, n)| targets.contains(&i64::from(**n)))
            .min_by_key(|(id, n)| (**n, **id));
        if let (Some((holder, number)), false) = (taken, args.flag("force") == Some(true)) {
            let holder = doc.model.called(*holder);
            let free = i64::from(highest) + 1 - i64::from(low);
            return Err(refused(
                format!(
                    "Number {number} is taken already, by element {holder}. Behind all others the numbers would lie with by={free}. Use force to do it anyway."
                ),
                format!(
                    "Die Nummer {number} ist schon vergeben, an das Holz {holder}. Hinter allen anderen lägen die Nummern mit um={free}. Mit trotzdem=ja geht es trotzdem."
                ),
            ));
        }
        let going: BTreeMap<ElementId, u32> = existing
            .iter()
            .filter(|(_, number)| moved.contains(number))
            .filter_map(|(id, number)| Some((*id, u32::try_from(target(*number)).ok()?)))
            .collect();
        let along = going.keys().filter(|id| !chosen.contains(id)).count();
        let count = going.len();
        let mut outcome = self.edit(
            Message::new("Shift numbers", "Nummern verschieben"),
            None,
            move |doc, _| {
                // Who gave a number stays as it was: one by hand is still one by hand.
                doc.numbers
                    .entry(purpose.to_owned())
                    .or_default()
                    .extend(going);
                Ok(())
            },
        )?;
        let (from, to) = (target(low), target(high));
        outcome.notes.push(if low == high {
            Message::new(
                format!(
                    "Number {low} is now {from}, on {count} {}.",
                    plural(count, "part", "parts")
                ),
                format!(
                    "Die Nummer {low} ist jetzt {from}, an {count} {}.",
                    plural(count, "Teil", "Teilen")
                ),
            )
        } else {
            Message::new(
                format!("The numbers {low} to {high} are now {from} to {to}, on {count} parts."),
                format!(
                    "Die Nummern {low} bis {high} sind jetzt {from} bis {to}, an {count} Teilen."
                ),
            )
        });
        if along > 0 {
            outcome.notes.push(Message::new(
                format!(
                    "{along} {} not chosen went along, as {} one of these numbers.",
                    plural(along, "part", "parts"),
                    plural(along, "it carries", "they carry")
                ),
                format!(
                    "{along} nicht {} mit, weil {} eine dieser Nummern {}.",
                    plural(along, "gewähltes Teil ging", "gewählte Teile gingen"),
                    plural(along, "es", "sie"),
                    plural(along, "trägt", "tragen")
                ),
            ));
        }
        Ok(outcome)
    }
}
