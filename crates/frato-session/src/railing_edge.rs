//! Where a railing around the opening of a stair stands: worked out from the stair, the floor on which it ends and what
//! stands on that. After a command that changes one of them, [`remarks`] says so; a railing moves by
//! itself only with its opening (`stairwell.rs`).
//! Specification: `docs/specs/railing.md`, sections 1 and 3.

use frato_command::{Language, Message, number};
use frato_geom::{DVec2, DVec3};
use frato_stair::{Body, GuardRules, Hand, LineEnd, Role, StairOutput};

use crate::floor_plan::FloorPlan;
use crate::floor_plan::Surface;
use crate::floors::floors_of;
use crate::one_level::{AT_RAILING, is_in_storey};
use crate::railing_plan::{Edge, RailingPlan};
use crate::recipe::{Plans, Recipe};
use crate::specs::t;
use crate::stair_plan::StairPlan;
use crate::stair_room::{ceiling, larger_opening};
use crate::stairs::stairs_of;
use crate::wall_outline::inside;
use crate::wall_plan::{direction, inward};
use crate::walls::plans_of;

/// A stair ends on a floor less than this over or under its last step, in mm.
const STEP: f64 = 500.0;
/// So far before the end of the stair is its opening.
const BEFORE: [f64; 3] = [50.0, 200.0, 500.0];
/// What a joiner fills between a post that is there and the handrail.
const PACKING: f64 = 25.0;
/// The rest is measured no better than this.
const NOTHING: f64 = 0.5;
/// How much of a side a wall takes that makes a railing needless.
const MOST: f64 = 0.9;
/// The sine of the angle between things that are taken as parallel: half a degree.
const ASKEW: f64 = 0.009;

pub(crate) fn railings_of(plans: &Plans) -> impl Iterator<Item = &RailingPlan> {
    plans.values().filter_map(|plan| match &plan.recipe {
        Recipe::Railing(railing) => Some(railing.as_ref()),
        _ => None,
    })
}

/// What the opening of a stair needs.
#[derive(Debug)]
pub(crate) struct Around {
    pub edge: Edge,
    /// Pieces that walls part from it, each for a railing of its own along a line, which has posts at both ends.
    pub others: Vec<Edge>,
    /// Sides along a wall.
    pub walled: usize,
    /// Sides where the floor ends.
    pub open: usize,
}

/// A straight piece of the edge on its way around the opening, which it has on its left.
struct Piece {
    from: DVec2,
    to: DVec2,
    /// Why no railing stands there.
    taken: Option<Taken>,
}

#[derive(Clone, Copy)]
enum Taken {
    /// By a wall, so far away from the edge.
    Wall(f64),
    /// There is no floor to stand on.
    NoFloor,
}

impl Piece {
    fn way(&self) -> DVec2 {
        (self.to - self.from).normalize_or_zero()
    }

    /// Away from the opening.
    fn out(&self) -> DVec2 {
        -self.way().perp()
    }
}

/// A post at the head of the stair's own railing, seen from a corner of the opening: `aside` away from the stair along the
/// side where one steps off, `beyond` on over the floor.
#[derive(Clone, Copy)]
struct Head {
    aside: [f64; 2],
    beyond: [f64; 2],
    /// Whether a railing can end at it.
    holds: bool,
}

/// How the railing ends on one side of the place where one steps off, seen from the corner of the opening there.
#[derive(Clone, Copy)]
struct Close {
    /// It goes round the corner, so far up to the stair.
    round: Option<f64>,
    /// So far beyond the corner it ends otherwise.
    beyond: f64,
    end: LineEnd,
    /// So far beyond it with a post of its own.
    alone: f64,
}

impl Close {
    /// `free` is what the stair leaves open beside it.
    fn of(free: f64, head: Option<Head>, rules: &GuardRules) -> Self {
        let axis = rules.inset + rules.post / 2.0;
        // Whatever runs past the post of the stair keeps clear of it, and the handrail touches it.
        let widest = rules.widest_rail();
        let holder = head.filter(|head| head.holds);
        // Its own post keeps away from that of the stair.
        let nearest = rules.inset.min(axis - widest / 2.0);
        let in_the_way = head.filter(|head| head.aside[1] > nearest + NOTHING);
        let alone = in_the_way.map_or(0.0, |head| head.beyond[0].min(0.0));
        let takes = |[low, high]: [f64; 2]| (low..=high).contains(&axis);
        if free > rules.baluster_gap.max(rules.post) {
            let held = holder.filter(|head| takes(head.beyond));
            return Self {
                round: Some(held.map_or(free, |head| -head.aside[1])),
                beyond: 0.0,
                end: held.map_or(LineEnd::Post, |_| LineEnd::Held { by: 0.0 }),
                alone: 0.0,
            };
        }
        if let Some(head) = holder {
            let [near, far] = head.beyond;
            let away = |width: f64| axis - width / 2.0 - head.aside[1];
            let touches = away(widest) >= -NOTHING && away(rules.rail_width) <= PACKING;
            if touches && far > NOTHING {
                return Self {
                    round: None,
                    beyond: far,
                    end: LineEnd::Held { by: far - near },
                    alone,
                };
            }
            if takes(head.aside) {
                return Self {
                    round: None,
                    beyond: near,
                    end: LineEnd::Held { by: 0.0 },
                    alone,
                };
            }
        }
        Self {
            round: None,
            beyond: alone,
            end: LineEnd::Post,
            alone,
        }
    }
}

fn no_opening(stair: &StairPlan) -> Message {
    let [en, de] = [Language::English, Language::German].map(|language| stair.title(language));
    Message::new(
        format!(
            "There is no floor with an opening where {en} ends. Make the opening first with `stairwell`, or give the railing a line of its own."
        ),
        format!(
            "Wo {de} endet, gibt es keine Decke mit einer Öffnung. Erst die Öffnung mit „treppenloch“ anlegen, oder der Umwehrung eine eigene Linie geben."
        ),
    )
}

/// The floor on which the stair ends, and the corners of the opening it comes up through, to the left around.
fn opening(plans: &Plans, stair: &StairPlan, output: &StairOutput) -> Option<(f64, Vec<DVec2>)> {
    let floors =
        floors_of(plans).filter(|floor| (floor.lowest(Surface::Top) - stair.top()).abs() < STEP);
    let found = floors.filter_map(|floor| {
        let rings = ceiling(floor).openings;
        let at = BEFORE.map(|by| output.exit.point_to_world(-DVec3::X * by).truncate());
        let holds = |ring: &Vec<DVec2>| at.iter().any(|at| inside(ring, *at));
        Some((floor.lowest(Surface::Top), rings.into_iter().find(holds)?))
    });
    found.min_by(|(a, _), (b, _)| (a - stair.top()).abs().total_cmp(&(b - stair.top()).abs()))
}

/// The posts at the head of the stair, by their corners in plan and the height of their tops.
fn heads(output: &StairOutput) -> impl Iterator<Item = ([DVec2; 4], f64)> {
    let posts = output.members.iter();
    let posts = posts.filter(|member| member.role == Role::HeadPost);
    posts.filter_map(|member| {
        let Body::Timber {
            length,
            width,
            height,
            ..
        } = &member.body
        else {
            return None;
        };
        let at = |x: f64, y: f64, z: f64| member.frame.point_to_world(DVec3::new(x, y, z));
        let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        let corners = corners.map(|(y, z)| at(0.0, y * width, z * height).truncate());
        Some((corners, at(*length, 0.0, 0.0).z))
    })
}

/// The least and the most of some values.
fn reach(values: impl Iterator<Item = f64>) -> [f64; 2] {
    values.fold([f64::MAX, f64::MIN], |[low, high], value| {
        [low.min(value), high.max(value)]
    })
}

/// The two ends beside the place where one steps off, over the side of the opening `from` one corner `to` the next: first
/// that at `to`, where the way around the opening begins.
fn closes(
    stair: &StairPlan,
    output: &StairOutput,
    (from, to): (DVec2, DVec2),
    bottom: f64,
    rules: &GuardRules,
) -> [Close; 2] {
    let way = (to - from).normalize_or_zero();
    let on = -way.perp();
    let middle = output.exit.origin().truncate();
    let square = output.exit.y().truncate().dot(way).abs();
    let half = stair.rules.beside() * square;
    [(to, way), (from, -way)].map(|(corner, aside)| {
        let mut side = (middle - corner).dot(aside) + half;
        let mut head = None;
        for (corners, top) in heads(output) {
            let centre = corners.iter().sum::<DVec2>() / 4.0;
            if (centre - middle).dot(aside) <= 0.0 {
                continue;
            }
            let along = |way: DVec2| reach(corners.iter().map(|at| (*at - corner).dot(way)));
            let own = Head {
                aside: along(aside),
                beyond: along(on),
                holds: square > 1.0 - ASKEW * ASKEW && top >= bottom + rules.height - NOTHING,
            };
            side = side.max(own.aside[1]);
            head = Some(own);
        }
        Close::of(-side, head, rules)
    })
}

/// Which walls and floors stand in the way of a railing on a piece of the edge.
struct Site {
    walls: Vec<([DVec2; 4], DVec2)>,
    floors: Vec<(Vec<DVec2>, Vec<Vec<DVec2>>)>,
}

impl Site {
    fn at(plans: &Plans, bottom: f64) -> Self {
        let walls = plans_of(plans).flat_map(|(_, plan)| &plan.set.walls);
        let walls = walls.filter(|wall| is_in_storey(wall, bottom, AT_RAILING));
        let walls = walls.map(|wall| {
            let into = inward(wall) * wall.thickness();
            let ring = [wall.start, wall.end, wall.end + into, wall.start + into];
            (ring, direction(wall))
        });
        let floors = floors_of(plans)
            .filter(|floor: &&FloorPlan| (floor.lowest(Surface::Top) - bottom).abs() <= NOTHING);
        Self {
            walls: walls.collect(),
            floors: floors
                .map(|floor| (floor.corners.clone(), ceiling(floor).openings))
                .collect(),
        }
    }

    fn taken(&self, piece: &Piece, rules: &GuardRules) -> Option<Taken> {
        let (way, out) = (piece.way(), piece.out());
        let length = piece.from.distance(piece.to);
        let deep = rules.inset + rules.post;
        let (mut spans, mut nearest) = (Vec::new(), f64::MAX);
        for (ring, along) in &self.walls {
            if along.perp_dot(way).abs() > ASKEW {
                continue;
            }
            let of = |way: DVec2| reach(ring.iter().map(|at| (*at - piece.from).dot(way)));
            let ([near, far], [low, high]) = (of(out), of(way));
            if near < deep.max(rules.baluster_gap) && far > NOTHING {
                let span = (low.max(0.0), high.min(length));
                if span.0 < span.1 {
                    spans.push(span);
                    nearest = nearest.min(near);
                }
            }
        }
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut covered, mut until) = (0.0, 0.0);
        for (low, high) in spans {
            covered += (high - f64::max(low, until)).max(0.0);
            until = high.max(until);
        }
        if covered >= length * MOST {
            return Some(Taken::Wall(nearest));
        }
        let middle = out * (rules.inset + rules.post / 2.0);
        let is_floor = |share: f64| {
            let at = piece.from.lerp(piece.to, share) + middle;
            let mut floors = self.floors.iter();
            floors.any(|(outline, openings)| {
                inside(outline, at) && !openings.iter().any(|ring| inside(ring, at))
            })
        };
        let is_carried = [0.1, 0.5, 0.9].into_iter().any(is_floor);
        (!is_carried).then_some(Taken::NoFloor)
    }
}

impl Around {
    /// The railing around the opening of the stair with this number.
    pub fn of(plans: &Plans, number: u32, rules: &GuardRules) -> Result<Self, Message> {
        let stair = stairs_of(plans).find(|stair| stair.number == number);
        let stair = stair.ok_or_else(|| {
            Message::new(
                format!("There is no stair {number}."),
                format!("Es gibt keine Treppe {number}."),
            )
        })?;
        let output = stair.output()?;
        let (bottom, ring) = opening(plans, stair, &output).ok_or_else(|| no_opening(stair))?;
        let way = output.exit.x().truncate();
        let nexts = ring.iter().cycle().skip(1);
        let sides: Vec<(DVec2, DVec2)> = ring.iter().copied().zip(nexts.copied()).collect();
        // One steps off over the side that lies most square to the way on.
        let facing = sides.iter().map(|(from, to)| {
            let out = -(*to - *from).normalize_or_zero().perp();
            out.dot(way)
        });
        let off = facing.enumerate().max_by(|a, b| a.1.total_cmp(&b.1));
        let off = off.map_or(0, |(at, _)| at);
        let mut around = sides.iter().cycle().skip(off).take(sides.len()).copied();
        let off = around.next().ok_or_else(|| no_opening(stair))?;
        let [begin, end] = closes(stair, &output, off, bottom, rules);
        let along = (off.1 - off.0).normalize_or_zero();
        let round = begin.round.map(|free| (off.1 - along * free, off.1));
        let back = end.round.map(|free| (off.0, off.0 + along * free));
        let all = round.into_iter().chain(around).chain(back);
        let mut pieces: Vec<Piece> = all
            .map(|(from, to)| Piece {
                from,
                to,
                taken: None,
            })
            .collect();
        let site = Site::at(plans, bottom);
        for piece in &mut pieces {
            piece.taken = site.taken(piece, rules);
        }
        let beyond = |by: f64| -along.perp() * by;
        let first = (beyond(begin.beyond), begin.end);
        let last = (beyond(end.beyond), end.end);
        let mut edges = joined(&pieces, first, last, bottom);
        let [first, last] = [&begin, &end].map(|close| (beyond(close.alone), LineEnd::Post));
        let mut others = joined(&pieces, first, last, bottom);
        let longest = edges.iter().enumerate().max_by(|(a, one), (b, other)| {
            let of = |edge: &Edge| edge.lengths().iter().sum::<f64>();
            // Of two that are as long the first one.
            of(one).total_cmp(&of(other)).then(b.cmp(a))
        });
        let Some(longest) = longest.map(|(at, _)| at) else {
            return Err(Message::new(
                "There is a wall on every side of the opening, or no floor beside it. No railing is needed there.",
                "An allen Seiten der Öffnung steht eine Wand, oder daneben ist kein Boden. Eine Umwehrung ist dort nicht nötig.",
            ));
        };
        let edge = edges.remove(longest);
        if longest < others.len() {
            others.remove(longest);
        }
        let count = |is: fn(&Taken) -> bool| {
            let taken = pieces.iter().filter_map(|piece| piece.taken.as_ref());
            taken.filter(|taken| is(taken)).count()
        };
        Ok(Self {
            edge,
            others,
            walled: count(|taken| matches!(taken, Taken::Wall(_))),
            open: count(|taken| matches!(taken, Taken::NoFloor)),
        })
    }

    /// What was left out, for whoever makes the railing. `sizes` are those of the railing that are not the usual ones, as one
    /// types them.
    pub fn notes(&self, sizes: &Message) -> Vec<Message> {
        let mut notes = Vec::new();
        if self.walled > 0 {
            notes.push(Message::new(
                format!(
                    "Where a wall stands along the opening there is no railing (sides: {}).",
                    self.walled
                ),
                format!(
                    "Wo eine Wand an der Öffnung entlangläuft, steht keine Umwehrung (Seiten: {}).",
                    self.walled
                ),
            ));
        }
        if self.open > 0 {
            notes.push(Message::new(
                format!(
                    "Where there is no floor beside the opening there is no railing (sides: {}).",
                    self.open
                ),
                format!(
                    "Wo neben der Öffnung kein Boden ist, steht keine Umwehrung (Seiten: {}).",
                    self.open
                ),
            ));
        }
        notes.extend(self.others.iter().map(|edge| {
            let line = |language| {
                let points = edge.line.iter().map(|point| {
                    let places = [point.x, point.y, edge.bottom];
                    places.map(|place| short(place, language)).join(";")
                });
                points.collect::<Vec<_>>().join(" ")
            };
            let en = format!(
                "guardrail {} side=right{}",
                line(Language::English),
                sizes.en
            );
            let de = format!(
                "umwehrung {} seite=rechts{}",
                line(Language::German),
                sizes.de
            );
            Message::new(
                format!("The rest of the opening needs a railing of its own: `{en}`."),
                format!("Der Rest der Öffnung braucht eine eigene Umwehrung: „{de}“."),
            )
            .with_line(en, de)
        }));
        notes
    }
}

/// With one decimal place, if there is something behind the point. Never `-0`.
pub(crate) fn short(value: f64, language: Language) -> String {
    let tenths = (value * 10.0).round() / 10.0 + 0.0;
    number(tenths, usize::from(tenths.fract() != 0.0), language)
}

/// The lines of pieces that follow each other with a railing on them. One that is parted by a wall ends at its face. `first`
/// and `last` say how far the whole goes beyond its ends, and at what it ends.
fn joined(
    pieces: &[Piece],
    first: (DVec2, LineEnd),
    last: (DVec2, LineEnd),
    bottom: f64,
) -> Vec<Edge> {
    let at_wall = |piece: Option<&Piece>| {
        let piece = piece?;
        let away = match piece.taken? {
            Taken::Wall(away) => away,
            Taken::NoFloor => 0.0,
        };
        Some((piece.out() * away, LineEnd::Post))
    };
    let mut edges: Vec<Edge> = Vec::new();
    let mut open: Option<Edge> = None;
    for (at, piece) in pieces.iter().enumerate() {
        if piece.taken.is_some() {
            edges.extend(open.take());
            continue;
        }
        let edge = open.get_or_insert_with(|| {
            let before = at.checked_sub(1).and_then(|before| pieces.get(before));
            let (by, end) = at_wall(before).unwrap_or(first);
            Edge {
                line: vec![piece.from + by],
                closed: false,
                bottom,
                // The opening is on the left.
                side: Hand::Right,
                ends: [end, LineEnd::Post],
            }
        });
        let next = pieces.get(at + 1);
        let (by, end) = match next {
            Some(next) if next.taken.is_none() => (DVec2::ZERO, LineEnd::Post),
            Some(next) => at_wall(Some(next)).unwrap_or((DVec2::ZERO, LineEnd::Post)),
            None => last,
        };
        edge.line.push(piece.to + by);
        edge.ends[1] = end;
    }
    edges.extend(open);
    edges
}

/// What to say of railings around openings after a change of what they stand by. No railing moves by itself.
pub(crate) fn remarks(before: &Plans, after: &Plans) -> Vec<Message> {
    let mut remarks = Vec::new();
    for railing in railings_of(after) {
        let Some(old) = railings_of(before).find(|old| old.number == railing.number) else {
            continue;
        };
        let Some(stair) = railing.stair else {
            continue;
        };
        let has_moved = !old.edge.is_like(&railing.edge);
        let wanted = |plans| Around::of(plans, stair, &railing.rules).map(|around| around.edge);
        let own = [Language::English, Language::German].map(|language| railing.title(language));
        let number = railing.number;
        match (wanted(before), wanted(after)) {
            (Ok(was), Ok(is)) if was.is_like(&is) => {}
            (_, Ok(is)) if railing.edge.is_like(&is) => {}
            (_, Ok(_)) => {
                let title = |language| {
                    let mut stairs = stairs_of(after).filter(|own| own.number == stair);
                    let title = stairs.next().map(|own| own.title(language));
                    title.unwrap_or_else(|| t("the stair", "der Treppe").get(language).to_owned())
                };
                let (stair_en, stair_de) = (title(Language::English), title(Language::German));
                // One that went along with the floor or the stair did not stay.
                let [stays, bleibt] = if has_moved {
                    ["", ""]
                } else {
                    [" stays where it is and", " bleibt, wo sie ist, und"]
                };
                let en = format!("guardraildata {number} from_stair=yes");
                let de = format!("umwehrungsdaten {number} um_treppe=ja");
                let note = Message::new(
                    format!(
                        "{}{stays} does not fit the opening of {stair_en} any more. `{en}` puts it around the opening again.",
                        own[0]
                    ),
                    format!(
                        "{}{bleibt} passt nicht mehr zur Öffnung von {stair_de}. „{de}“ stellt sie neu um die Öffnung.",
                        own[1]
                    ),
                );
                remarks.push(note.with_line(en, de));
            }
            (Ok(_), Err(_)) => {
                let gone = || {
                    Message::new(
                        format!(
                            "{} stays where it is, but the opening with the stair it was made for is not there any more. `removeguardrail {number}` deletes it.",
                            own[0]
                        ),
                        format!(
                            "{} bleibt, wo sie ist, aber die Öffnung mit der Treppe, für die sie da ist, gibt es so nicht mehr. „umwehrungweg {number}“ löscht sie.",
                            own[1]
                        ),
                    )
                };
                remarks.push(outgrown(after, railing, stair).unwrap_or_else(gone));
            }
            (Err(_), Err(_)) => {}
        }
    }
    remarks
}

/// A stair that ends on the floor of its railing, but beyond the opening that it had there: the line for the opening.
fn outgrown(plans: &Plans, railing: &RailingPlan, stair: u32) -> Option<Message> {
    let stair = stairs_of(plans).find(|own| own.number == stair)?;
    let output = stair.output().ok()?;
    let is_its =
        |floor: &&FloorPlan| (floor.lowest(Surface::Top) - railing.edge.bottom).abs() <= NOTHING;
    let floor = floors_of(plans)
        .filter(is_its)
        .find(|floor| (floor.lowest(Surface::Top) - stair.top()).abs() < STEP)?;
    let (line, has_room) = larger_opening(stair, floor, &output)?;
    let names = |language| (stair.title(language), railing.title(language));
    let ((en, own), (de, eigen)) = (names(Language::English), names(Language::German));
    let number = railing.number;
    if !has_room {
        let (floor_en, floor_de) = (
            floor.title(Language::English),
            floor.title(Language::German),
        );
        return Some(Message::new(
            format!(
                "{en} has outgrown its opening, and {own} does not fit it any more. There is no room for a larger one in {floor_en}: change or move the stair first, then its opening."
            ),
            format!(
                "{de} ist aus ihrer Öffnung herausgewachsen, und {eigen} passt nicht mehr dazu. Für eine größere ist in {floor_de} kein Platz: Erst die Treppe ändern oder verschieben, dann ihre Öffnung."
            ),
        ));
    }
    let (larger_en, larger_de) = line.quoted();
    Some(Message::new(
        format!(
            "{en} has outgrown its opening, and {own} does not fit it any more. First {larger_en} makes the opening large enough, then `guardraildata {number} from_stair=yes` puts the railing around it."
        ),
        format!(
            "{de} ist aus ihrer Öffnung herausgewachsen, und {eigen} passt nicht mehr dazu. Erst macht {larger_de} die Öffnung groß genug, dann stellt „umwehrungsdaten {number} um_treppe=ja“ die Umwehrung darum."
        ),
    ))
}
