//! Connector axes: a line with a bolt, a screw or an anchor and, for each part on it, the hole. The
//! file does not say which parts these are, and none of them has the hole in its shape. So the
//! parts are found by their place, and what fits becomes a fastener or bores of ours.

use std::collections::HashMap;

use frato_command::Message;
use frato_geom::DVec3;
use frato_io_cadwork::{
    Counterbore, Drilling as Hole, Element as Given, Fastener as Steel, FastenerKind as Is,
};
use frato_timber::fastener::{Crossing, crossings, place};
use frato_timber::{
    Drilling, ElementId, FastenerKind, FastenerParts, JointParams, Model, Placement, Sink, Washers,
};

use super::vector;

/// Places on an axis closer than this are the same, in mm.
const SAME: f64 = 1.0;
/// A file with more lines and parts than this, multiplied, is not worth the wait.
const MOST_CHECKS: usize = 50_000_000;

#[derive(Debug, Clone)]
pub(super) struct Axis {
    pub(super) start: DVec3,
    direction: DVec3,
    length: f64,
    /// The steel parts of a connector have the same number.
    joined: Option<i64>,
    /// For each part, in the order of the axis.
    holes: Vec<Hole>,
    steel: Vec<Steel>,
    diameter: f64,
}

/// How many axes became what.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Taken {
    /// Everything of them is there.
    pub(super) whole: usize,
    /// Only the holes, without the steel.
    pub(super) holes_only: usize,
    /// Of these, the ones with fewer holes than parts.
    pub(super) guessed: usize,
    /// No part lies on them.
    pub(super) loose: usize,
    /// Their holes do not go with the parts on them.
    pub(super) unfit: usize,
}

impl Taken {
    pub(super) fn missing(&self) -> usize {
        self.holes_only + self.loose + self.unfit
    }

    pub(super) fn details(&self) -> Vec<Message> {
        let lines = [
            (
                self.whole,
                "Bolts, screws and bores that are such here, too",
                "Bolzen, Schrauben und Bohrungen, die auch hier welche sind",
            ),
            (
                self.holes_only,
                "Bolts and anchors of which only the holes are taken over; they are in no list",
                "Bolzen und Anker, von denen nur die Löcher übernommen sind; sie stehen in keiner Liste",
            ),
            (
                self.guessed,
                "Of these, with more parts on the axis than holes in the file. Please check the holes",
                "Davon mit mehr Bauteilen auf der Achse als Löchern in der Datei. Bitte die Löcher prüfen",
            ),
            (
                self.loose,
                "Bolts and screws left out, because no part lies there",
                "Bolzen und Schrauben, die fehlen, weil dort kein Bauteil liegt",
            ),
            (
                self.unfit,
                "Bolts and screws left out, because their holes do not go with the parts there",
                "Bolzen und Schrauben, die fehlen, weil ihre Löcher nicht zu den Bauteilen dort passen",
            ),
        ];
        let lines = lines.into_iter().filter(|(count, ..)| *count > 0);
        let said = lines.map(|(count, en, de)| {
            Message::new(format!("{en}: {count}."), format!("{de}: {count}."))
        });
        said.collect()
    }
}

/// Adds what fits of the axes to the model. `parts` are the ones that can have a hole, with the number
/// of the group in which cadwork joined them.
pub(super) fn add(model: &mut Model, axes: &[Axis], parts: &[(ElementId, Option<i64>)]) -> Taken {
    let mut taken = Taken::default();
    if axes.len().saturating_mul(parts.len()) > MOST_CHECKS {
        taken.unfit = axes.len();
        return taken;
    }
    let joined: HashMap<ElementId, i64> = (parts.iter())
        .filter_map(|(id, joined)| Some((*id, (*joined)?)))
        .collect();
    let among: Vec<ElementId> = parts.iter().map(|(id, _)| *id).collect();
    let lines = axes.iter().map(|axis| (axis.start, axis.end()));
    let found = crossings(model, &lines.collect::<Vec<_>>(), &among);
    for (axis, found) in axes.iter().zip(found) {
        let Some(found) = found else {
            taken.unfit += 1;
            continue;
        };
        let is_own = |c: &Crossing| {
            let number = joined.get(&c.element);
            number.is_some() && number == axis.joined.as_ref()
        };
        // The connector itself lies on its axis but gets no hole. Where nothing else is on it, the
        // timbers were joined with it.
        let (own, others): (Vec<_>, Vec<_>) = found.into_iter().partition(is_own);
        let through = if others.is_empty() { own } else { others };
        if through.is_empty() {
            taken.loose += 1;
        } else if axis.fasten(model, &through) {
            taken.whole += 1;
        } else if let Some(guessed) = axis.bore(model, &through) {
            if axis.steel.is_empty() {
                taken.whole += 1;
            } else {
                taken.holes_only += 1;
            }
            taken.guessed += usize::from(guessed);
        } else {
            taken.unfit += 1;
        }
    }
    taken
}

impl Axis {
    pub(super) fn of(given: &Given) -> Option<Self> {
        let frame = given.frame.as_ref()?;
        let start = vector(frame.origin);
        let direction = vector(frame.x).try_normalize()?;
        let sound = |size: &f64| size.is_finite() && *size > 0.0;
        let diameter = given.bore.as_ref().map(|bore| bore.diameter);
        start.is_finite().then_some(Self {
            start,
            direction,
            length: given.length.filter(sound)?,
            joined: given.joined,
            holes: given.drillings.clone(),
            steel: given.fasteners.clone(),
            diameter: diameter.filter(sound).unwrap_or(0.0),
        })
    }

    fn end(&self) -> DVec3 {
        self.start + self.direction * self.length
    }

    /// As one of our fasteners, if it is one: a screw that holds in the last part, or a bolt or a rod
    /// with its nuts outside.
    fn fasten(&self, model: &mut Model, through: &[Crossing]) -> bool {
        let Some(parts) = self.parts(through) else {
            return false;
        };
        let at = Placement {
            start: self.start,
            direction: self.direction,
            reach: Some(self.length),
            along: None,
            across: None,
            count: 1,
            spacing: None,
            rows: 1,
            row_spacing: None,
            slot: None,
        };
        let among: Vec<ElementId> = through.iter().map(|c| c.element).collect();
        let Ok(fastener) = place(model, &parts, &at, Some(&among)) else {
            return false;
        };
        fastener.elements.len() == among.len()
            && (model.add_joint(JointParams::Fastener(Box::new(fastener)))).is_ok()
    }

    fn parts(&self, through: &[Crossing]) -> Option<FastenerParts> {
        let is_nut = |steel: &&Steel| matches!(steel.kind, Is::Nut | Is::Washer);
        let (nuts, bolts): (Vec<_>, Vec<_>) = self.steel.iter().partition(is_nut);
        let [bolt] = bolts.as_slice() else {
            return None;
        };
        // Its head sits on the face of the first part, or so deep below.
        let sunk = -through.first()?.from;
        let holes = &self.holes;
        let (last, before) = holes.split_last()?;
        let thread_hole = last.diameter.unwrap_or(0.0);
        let hole = (before.first()).map_or(thread_hole, |hole| hole.diameter.unwrap_or(0.0));
        let is_drilled = holes.iter().any(|hole| hole.diameter.is_some());
        let is_fitting = (-SAME..=self.length).contains(&sunk)
            && (!is_drilled || holes.len() == through.len())
            && before.iter().all(|h| h.diameter.unwrap_or(0.0) == hole)
            && before.iter().all(|h| h.counterbore_end.is_none())
            && holes.iter().skip(1).all(|h| h.counterbore_start.is_none());
        if !is_fitting {
            return None;
        }
        let mut parts = FastenerParts::new(FastenerKind::Screw, nominal(self.diameter, &bolt.name));
        parts.length = Some(self.length);
        parts.hole = Some(hole);
        parts.head = sink(holes.first()?.counterbore_start)?;
        parts.nut = sink(last.counterbore_end)?;
        if bolt.kind == Is::Screw {
            parts.thread_hole = Some(thread_hole);
            if sunk > SAME {
                // The hole for a connector has room for the head as well.
                let is_wide = hole >= 2.0 * parts.diameter;
                parts.head = Sink {
                    depth: sunk,
                    diameter: is_wide.then_some(hole),
                };
            }
            return (nuts.is_empty() && parts.nut.depth == 0.0).then_some(parts);
        }
        // Nuts between the parts are none of ours.
        let count = holes.len();
        let is_outside = |steel: &&Steel| matches!(steel.part, Some(at) if at == 0 || at == count);
        let sits = |kind: Is, at: usize| {
            let mut nuts = nuts.iter();
            nuts.any(|steel| steel.kind == kind && steel.part == Some(at))
        };
        let is_even = hole == thread_hole && hole >= parts.diameter;
        if !nuts.iter().all(is_outside) || sunk > SAME || !is_even {
            return None;
        }
        parts.kind = match (bolt.kind, sits(Is::Nut, 0), sits(Is::Nut, count)) {
            (Is::Bolt, false, true) => FastenerKind::Bolt,
            (Is::Rod, true, true) => FastenerKind::Rod,
            _ => return None,
        };
        parts.washers = Some(match (sits(Is::Washer, 0), sits(Is::Washer, count)) {
            (true, true) => Washers::Both,
            (true, false) => Washers::Head,
            (false, true) => Washers::Nut,
            (false, false) => Washers::None,
        });
        Some(parts)
    }

    /// Only the holes. `None` if they do not go with the parts, else whether that was a guess.
    fn bore(&self, model: &mut Model, through: &[Crossing]) -> Option<bool> {
        let (holes, is_guess) = match self.holes.as_slice() {
            holes if holes.len() == through.len() => (holes.to_vec(), false),
            // A thin layer beside the one in the middle has no hole of its own in the file, but the
            // bolt goes through it. Which of them has the wider hole is not certain.
            [first, middle, last] if through.len() > 3 => {
                let middle = Hole {
                    diameter: middle.diameter,
                    counterbore_start: None,
                    counterbore_end: None,
                };
                let mut holes = vec![middle; through.len()];
                *holes.first_mut()? = *first;
                *holes.last_mut()? = *last;
                (holes, true)
            }
            _ => return None,
        };
        let mut bores: Vec<Drilling> = Vec::new();
        for (hole, crossing) in holes.iter().zip(through) {
            for bore in self.bores(hole, crossing)? {
                match bores.last_mut() {
                    // One bore through both parts.
                    Some(last)
                        if last.depth.is_none()
                            && bore.depth.is_none()
                            && last.diameter == bore.diameter =>
                    {
                        last.elements.extend(bore.elements);
                    }
                    _ => bores.push(bore),
                }
            }
        }
        if bores.is_empty() {
            return None;
        }
        // All of them or none.
        let mut added = Vec::new();
        for bore in bores {
            match model.add_joint(JointParams::Drilling(bore)) {
                Ok(id) => added.push(id),
                Err(_) => {
                    for id in added {
                        let _ = model.remove_joint(id);
                    }
                    return None;
                }
            }
        }
        Some(is_guess)
    }

    /// The hole in one part, and the wider ones at its faces. `None` if it would reach none of them.
    fn bores(&self, hole: &Hole, crossing: &Crossing) -> Option<Vec<Drilling>> {
        let bore = |from: f64, forward: bool, diameter: f64, depth: Option<f64>| Drilling {
            elements: vec![crossing.element],
            origin: self.start + self.direction * from,
            direction: if forward {
                self.direction
            } else {
                -self.direction
            },
            diameter,
            depth,
            anchor: None,
        };
        let Crossing { from, to, .. } = *crossing;
        let mut found = Vec::new();
        if let Some(diameter) = hole.diameter {
            // A bolt is put in from outside, unless the face is further away than the bolt is long.
            let from_face = from >= -self.length;
            let to_face = to <= self.length + SAME;
            found.push(match (from_face, to_face) {
                (true, true) => bore(from, true, diameter, None),
                (true, false) => bore(from, true, diameter, Some(self.length - from)),
                (false, true) => bore(to, false, diameter, Some(to)),
                (false, false) => return None,
            });
        }
        let start = hole.counterbore_start.map(|wide| (from, true, wide));
        let end = hole.counterbore_end.map(|wide| (to, false, wide));
        for (face, forward, wide) in start.into_iter().chain(end) {
            if wide.is_conical {
                return None;
            }
            found.push(bore(face, forward, wide.diameter, Some(wide.depth)));
        }
        Some(found)
    }
}

/// `None` for a conical one, which ours never are.
fn sink(bore: Option<Counterbore>) -> Option<Sink> {
    match bore {
        None => Some(Sink::default()),
        Some(bore) if bore.is_conical => None,
        Some(bore) => Some(Sink {
            depth: bore.depth,
            diameter: Some(bore.diameter),
        }),
    }
}

/// Of some screws the file has only the core. The size they are sold by stands in the name, such as
/// `Ø8` or `M12`.
fn nominal(stored: f64, name: &str) -> f64 {
    let mut before = ' ';
    for (at, letter) in name.char_indices() {
        let is_sign = matches!(letter, 'Ø' | 'ø') || (letter == 'M' && !before.is_alphanumeric());
        before = letter;
        let Some(rest) = name.get(at + letter.len_utf8()..).filter(|_| is_sign) else {
            continue;
        };
        let rest = rest.trim_start().replace(',', ".");
        let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.');
        let number = rest.get(..end.unwrap_or(rest.len()));
        let size = number.and_then(|n| n.trim_end_matches('.').parse::<f64>().ok());
        if let Some(size) = size.filter(|size| (stored..=2.0 * stored).contains(size)) {
            return size;
        }
    }
    stored
}
