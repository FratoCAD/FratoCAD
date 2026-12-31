//! Railings: a handrail over the strings of a side, balusters under it, and posts at the foot and at the head of
//! the stair.
//!
//! A railing is made of spans, each between two posts. Seen from the side a span is worked out in two numbers:
//! `x` along the way up, and `y` upwards from the lower floor.

use frato_geom::{DVec2, DVec3, Frame};

use crate::build::{Built, Parts};
use crate::edge::{Edge, Line};
use crate::error::{Result, StairError};
use crate::even::{evenly, fewest};
use crate::output::{Body, Cut, Role, Unit};
use crate::plan::{Hand, Rules};
use crate::room::Reach;

/// How far a post stands out over the strings and handrails that end at it.
pub(crate) const OVER: f64 = 50.0;
/// The least room between a handrail and what is under it.
const OPEN: f64 = 50.0;
/// Distances between balusters that are no further from their mean than this look even: 15 from one to another.
const EVEN: f64 = 7.5;
/// So often the range is halved in which the most even way lies.
const STEPS: u32 = 40;
const ROUNDING: f64 = 1.0e-6;

/// What a span ends at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum End {
    /// Posts that are there for the railing.
    Foot,
    Head,
    /// One of the landing or the turn, by its name there.
    Post(String),
}

/// What the balusters stand on.
#[derive(Debug, Clone)]
pub(crate) enum Base {
    /// The upper edge of a string, or a landing.
    Edge(Edge),
    /// The steps on cut strings.
    Steps(Vec<Flat>),
}

/// A level piece.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Flat {
    pub from: f64,
    pub to: f64,
    pub height: f64,
}

#[derive(Debug, Clone)]
pub(crate) struct Span {
    /// The end of the keys of its parts.
    pub key: String,
    pub side: Hand,
    pub ends: [End; 2],
    /// On the lower floor under the middle of the handrail, where `x` is 0.
    pub zero: DVec3,
    /// The way up in plan.
    pub along: DVec3,
    /// The faces of the posts.
    pub from: f64,
    pub to: f64,
    /// Through the front edges of the steps.
    pub fronts: Edge,
    pub base: Base,
}

impl Span {
    /// Between two posts that stand no further apart than two balusters there is nothing.
    pub fn is_needed(&self, rules: &Rules) -> bool {
        self.to - self.from > rules.baluster_gap
    }

    /// The upper edge of the handrail: straight, and nowhere lower over a front edge than the rules ask for.
    fn upper(&self, rules: &Rules) -> Line {
        self.fronts
            .over(self.from, self.to)
            .raised(rules.rail_height)
    }

    fn under(&self, rules: &Rules) -> Line {
        let upper = self.upper(rules);
        upper.raised(-rules.rail_thickness / upper.way().x)
    }

    /// Whether the handrail lies over everything that is under it.
    fn is_open(&self, rules: &Rules) -> bool {
        let under = self.under(rules);
        let is_over = |place: DVec2| under.height(place.x) - place.y >= OPEN;
        match &self.base {
            Base::Edge(edge) => {
                let edge = edge.over(self.from, self.to);
                [self.from, self.to]
                    .iter()
                    .all(|at| is_over(edge.point(*at)))
            }
            Base::Steps(steps) => {
                let mut steps = steps.iter();
                steps.all(|step| is_over(DVec2::new(step.from, step.height)))
            }
        }
    }

    /// The middles of the balusters and what each stands on.
    fn balusters(&self, rules: &Rules) -> Vec<(f64, Line)> {
        let (size, gap) = (rules.baluster, rules.baluster_gap);
        if size <= 0.0 {
            return Vec::new();
        }
        let least = fewest(self.to - self.from, size, gap);
        let evenly = |count: u32| evenly(self.from, self.to, size, count);
        match &self.base {
            Base::Edge(edge) => {
                let stand = |at: f64| (at, edge.over(at - size / 2.0, at + size / 2.0));
                evenly(least).map(stand).collect()
            }
            // Each stands on one step with its whole foot.
            Base::Steps(steps) => {
                let half = size / 2.0;
                let rooms = steps.iter().filter_map(|step| {
                    let (from, to) = (step.from.max(self.from), step.to.min(self.to));
                    let room = (from + half, to - half);
                    let stand = Edge::level(step.height).over(from, to);
                    (room.0 <= room.1).then_some((room, stand))
                });
                let rooms: Vec<((f64, f64), Line)> = rooms.collect();
                let places: Vec<(f64, f64)> = rooms.iter().map(|room| room.0).collect();
                let row = Row {
                    from: self.from,
                    to: self.to,
                    size,
                    gap,
                    rooms: &places,
                };
                let aside = |at: f64, room: &(f64, f64)| (at.clamp(room.0, room.1) - at).abs();
                let nearest = |at: f64| {
                    let near = rooms.iter();
                    near.min_by(|a, b| aside(at, &a.0).total_cmp(&aside(at, &b.0)))
                };
                let found = row.even(least).unwrap_or_else(|| {
                    // The rule cannot be kept on these steps: as near to it as they allow.
                    let mut near: Vec<f64> = evenly(least)
                        .filter_map(|at| nearest(at).map(|(room, _)| at.clamp(room.0, room.1)))
                        .collect();
                    near.dedup_by(|next, last| *next - *last < size);
                    near
                });
                let stand = |at: f64| Some((at, nearest(at)?.1));
                found.into_iter().filter_map(stand).collect()
            }
        }
    }

    /// A place seen from the side, so far to the left of the middle.
    fn at(&self, place: DVec2, left: f64) -> DVec3 {
        self.zero + self.along * place.x + DVec3::Z * place.y + DVec3::Z.cross(self.along) * left
    }
}

/// The balusters between two posts whose middles have to lie in some rooms, in a row from the lowest to the highest.
struct Row<'a> {
    from: f64,
    to: f64,
    size: f64,
    /// No distance is wider.
    gap: f64,
    rooms: &'a [(f64, f64)],
}

impl Row<'_> {
    /// So many balusters with every distance, also those to the posts, in this range. None if there is no way.
    fn within(&self, count: u32, [least, most]: [f64; 2]) -> Option<Vec<f64>> {
        let half = self.size / 2.0;
        // Where the first can be, the second, and so on.
        let mut reached = vec![vec![(self.from - half, self.from - half)]];
        for _ in 0..count {
            let last = reached.last()?;
            let mut next: Vec<(f64, f64)> = Vec::new();
            for (low, high) in last {
                for room in self.rooms {
                    let low = (low + self.size + least).max(room.0);
                    let high = (high + self.size + most).min(room.1);
                    if low > high + ROUNDING {
                        continue;
                    }
                    match next.last_mut() {
                        Some(before) if low <= before.1 + ROUNDING => {
                            *before = (before.0.min(low), before.1.max(high));
                        }
                        _ => next.push((low, high)),
                    }
                }
            }
            next.sort_by(|a, b| a.0.total_cmp(&b.0));
            reached.push(next);
        }
        // Back from the upper post, each as near to the middle of the range as it can be.
        let mut places = Vec::new();
        let mut after = self.to + half;
        for reached in reached.iter().rev() {
            let (low, high) = (after - self.size - most, after - self.size - least);
            let wanted = f64::midpoint(low, high);
            let near = reached.iter().filter_map(|own| {
                let (low, high) = (own.0.max(low), own.1.min(high));
                (low <= high + ROUNDING).then(|| wanted.max(low).min(high))
            });
            after = near.min_by(|a, b| (a - wanted).abs().total_cmp(&(b - wanted).abs()))?;
            places.push(after);
        }
        // The last one is the lower post.
        places.pop();
        places.reverse();
        Some(places)
    }

    /// The most even way for this number, and how far its distances are from the mean.
    fn evenest(&self, count: u32) -> Option<(f64, Vec<f64>)> {
        let clear = self.to - self.from - self.size * f64::from(count);
        let mean = clear / f64::from(count + 1);
        if mean < 0.0 {
            return None;
        }
        let by = |off: f64| self.within(count, [(mean - off).max(0.0), (mean + off).min(self.gap)]);
        let (mut low, mut high) = (0.0, self.gap);
        let mut best = by(high)?;
        for _ in 0..STEPS {
            let middle = f64::midpoint(low, high);
            if let Some(found) = by(middle) {
                (best, high) = (found, middle);
            } else {
                low = middle;
            }
        }
        Some((high, best))
    }

    /// The fewest that keep the rule, from `least` on. One more if they are more even then, and those are not even.
    fn even(&self, least: u32) -> Option<Vec<f64>> {
        let (count, first) = (least..=2 * least + 2)
            .find_map(|count| self.evenest(count).map(|found| (count, found)))?;
        if first.0 <= EVEN {
            return Some(first.1);
        }
        let more = self.evenest(count + 1).filter(|more| more.0 < first.0);
        Some(more.unwrap_or(first).1)
    }
}

/// Refuses handrails that lie too low.
pub(crate) fn check(spans: &[Span], rules: &Rules) -> Result<()> {
    if spans.iter().all(|span| span.is_open(rules)) {
        Ok(())
    } else {
        Err(StairError::LowRail)
    }
}

/// How high posts of a landing or a turn have to be for the handrails that end at them.
pub(crate) fn top_of(spans: &[Span], post: &str, rules: &Rules) -> Option<f64> {
    let is_it = |end: &End| matches!(end, End::Post(name) if name == post);
    let tops = spans.iter().flat_map(|span| {
        let upper = span.upper(rules);
        let ends = span.ends.iter().zip([span.from, span.to]);
        let ends = ends.filter(move |(end, _)| is_it(end));
        ends.map(move |(_, at)| upper.height(at) + OVER)
    });
    tops.reduce(f64::max)
}

/// What may go through a floor: the handrails that rise, and the posts between them. `bottom`: of the lower floor. A post
/// at the head stands on the upper floor, and the handrails around a landing lie between its posts.
pub(crate) fn reach(spans: &[Span], rules: &Rules, bottom: f64) -> Vec<Reach> {
    let mut all = Vec::new();
    for span in spans {
        let upper = span.upper(rules);
        let flat = |from: DVec2, to: DVec2, width: f64| {
            let half = width / 2.0;
            let corners = [(from, -half), (to, -half), (to, half), (from, half)];
            corners.map(|(place, left)| span.at(place, left)).to_vec()
        };
        if !upper.is_level() {
            all.push(Reach {
                top: flat(
                    upper.point(span.from),
                    upper.point(span.to),
                    rules.rail_width,
                ),
                foot: None,
            });
        }
        let ends = span.ends.iter().zip([span.from - rules.post, span.to]);
        for (end, begin) in ends {
            if let End::Post(name) = end
                && let Some(top) = top_of(spans, name, rules)
            {
                let corners = [begin, begin + rules.post].map(|at| DVec2::new(at, top));
                all.push(Reach {
                    top: flat(corners[0], corners[1], rules.post),
                    foot: Some(bottom),
                });
            }
        }
    }
    all
}

/// The posts at the foot and at the head, the handrails and the balusters. `height`: of the upper floor.
pub(crate) fn lay(parts: &mut Parts, spans: &[Span], rules: &Rules, height: f64) -> Built<()> {
    for span in spans {
        parts.unit = Unit::Railing(span.side);
        let side = span.side.name();
        let ends = span.ends.iter().zip([span.from - rules.post, span.to]);
        for ((end, begin), at) in ends.zip([span.from, span.to]) {
            let (key, role, bottom) = match end {
                End::Foot => ("foot", Role::FootPost, 0.0),
                End::Head => ("head", Role::HeadPost, height),
                End::Post(_) => continue,
            };
            let body = Body::Timber {
                length: span.upper(rules).height(at) + OVER - bottom,
                width: rules.post,
                height: rules.post,
                cuts: Vec::new(),
            };
            let corner = span.at(DVec2::new(begin, bottom), -rules.post / 2.0);
            let frame = Frame::new(corner, DVec3::Z, span.along)?;
            parts.add(format!("{key}/{side}"), role, frame, body);
        }
        handrail(parts, span, rules)?;
        for (number, (at, stand)) in (1..).zip(span.balusters(rules)) {
            let key = format!("baluster/{}/{number}", span.key);
            baluster(parts, span, rules, key, at, stand)?;
        }
    }
    Ok(())
}

fn handrail(parts: &mut Parts, span: &Span, rules: &Rules) -> Built<()> {
    let (upper, under) = (span.upper(rules), span.under(rules));
    let (foot, peak) = (under.point(span.from), upper.point(span.to));
    let way = upper.way();
    let out = way.perp();
    let (begin, low) = (foot.dot(way), foot.dot(out));
    let left = DVec3::Z.cross(span.along);
    let corner = span.at(foot, -rules.rail_width / 2.0);
    let frame = Frame::new(corner, span.along * way.x + DVec3::Z * way.y, left)?;
    let ends = [("front", foot, -1.0), ("top", peak, 1.0)];
    let cuts = ends.map(|(key, at, away)| Cut {
        key,
        point: DVec3::new(at.dot(way) - begin, 0.0, at.dot(out) - low),
        normal: DVec3::new(way.x, 0.0, out.x) * away,
    });
    let body = Body::Timber {
        length: peak.dot(way) - begin,
        width: rules.rail_width,
        height: rules.rail_thickness,
        cuts: if upper.is_level() {
            Vec::new()
        } else {
            cuts.to_vec()
        },
    };
    parts.add(format!("rail/{}", span.key), Role::Handrail, frame, body);
    Ok(())
}

/// Plumb, its ends sawn to what it stands on and to the handrail.
fn baluster(
    parts: &mut Parts,
    span: &Span,
    rules: &Rules,
    key: String,
    middle: f64,
    stand: Line,
) -> Built<()> {
    let half = rules.baluster / 2.0;
    let under = span.under(rules);
    let low = stand.height(middle - half);
    let high = under.height(middle + half);
    let mut cuts = Vec::new();
    for (key, line, away) in [("foot", stand, -1.0), ("head", under, 1.0)] {
        if !line.is_level() {
            let up = line.way().perp() * away;
            cuts.push(Cut {
                key,
                point: DVec3::new(line.height(middle) - low, half, half),
                normal: DVec3::new(up.y, up.x, 0.0),
            });
        }
    }
    let frame = Frame::new(
        span.at(DVec2::new(middle - half, low), -half),
        DVec3::Z,
        span.along,
    )?;
    let body = Body::Timber {
        length: high - low,
        width: rules.baluster,
        height: rules.baluster,
        cuts,
    };
    parts.add(key, Role::Baluster, frame, body);
    Ok(())
}
