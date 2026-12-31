//! Winding steps: a stair that turns by a quarter or a half without a landing.
//!
//! All steps are equally deep on the walking line, which runs through the middle and turns in quarter circles
//! around the inner corners. Along the inner strings a turn is that much shorter, and the steps before
//! and after it share the loss: most at the corner, and evenly less and less with the distance from it. The
//! further the loss is spread, the less it is at the corner; it is spread just so far that the narrowest
//! step keeps what the limits ask for.
//!
//! Seen in plan: `x` from the front edge of the first step the way up, `y` from the middle of the first
//! flight to the side the stair turns to.

use std::f64::consts::FRAC_PI_2;

use frato_geom::DVec2;

use crate::error::{Result, StairError, Tight};
use crate::plan::{Hand, Position, Rules, Stair, Strings, Winders};
use crate::steps::{SAME, Steps};

/// The way up in each flight.
const WAYS: [DVec2; 3] = [DVec2::X, DVec2::Y, DVec2::NEG_X];
/// The least length of a string beside a post, and of a flight before or behind a turn.
const SHORT: f64 = 50.0;

/// A straight piece of a [`Track`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct Leg {
    pub from: DVec2,
    pub way: DVec2,
    /// Along the track: at `from`, and where the piece begins and ends.
    zero: f64,
    pub low: f64,
    pub high: f64,
}

impl Leg {
    /// Also before its beginning and behind its end.
    pub fn place(&self, at: f64) -> DVec2 {
        self.from + self.way * (at - self.zero)
    }

    /// How far a line from a place goes until it crosses this piece or what goes on straight at its ends, and
    /// where that is.
    fn crossed(&self, from: DVec2, way: DVec2) -> Option<(f64, f64)> {
        let turn = way.perp_dot(self.way);
        (turn.abs() >= 1e-9).then(|| {
            let far = (self.from - from).perp_dot(self.way) / turn;
            let at = self.zero + (self.from - from).perp_dot(way) / turn;
            (far, at)
        })
    }

    /// The place on it that lies square beside another one.
    pub fn beside(&self, place: DVec2) -> f64 {
        self.zero + (place - self.from).dot(self.way)
    }
}

/// A line beside the middle of the steps, so far to the inner side. It turns with the stair. Places on it are
/// counted from the first front edge.
pub(crate) struct Track {
    pub legs: Vec<Leg>,
}

impl Track {
    /// The piece on which a place lies.
    fn leg(&self, at: f64) -> Option<&Leg> {
        let leg = self.legs.iter().find(|leg| at <= leg.high);
        leg.or(self.legs.last())
    }

    pub fn place(&self, at: f64) -> DVec2 {
        self.leg(at).map_or(DVec2::ZERO, |leg| leg.place(at))
    }

    /// Where somebody first gets to it from a place in a direction.
    pub fn hit(&self, from: DVec2, way: DVec2) -> Option<f64> {
        self.hit_on(from, way).map(|(_, at)| at)
    }

    /// The same with the number of the piece.
    pub fn hit_on(&self, from: DVec2, way: DVec2) -> Option<(usize, f64)> {
        let hits = self.legs.iter().enumerate().filter_map(|(index, leg)| {
            let (far, at) = leg.crossed(from, way)?;
            let is_on = at >= leg.low - 1e-9 && at <= leg.high + 1e-9;
            (far > -1e-9 && is_on).then_some((far, index, at))
        });
        let nearest = hits.min_by(|a, b| a.0.total_cmp(&b.0));
        nearest.map(|(_, index, at)| (index, at))
    }

    /// From one place to another with the corners between them.
    pub fn stretch(&self, from: f64, to: f64) -> Vec<f64> {
        let ends = self.legs.iter().map(|leg| leg.high);
        let corners = ends.filter(|corner| *corner > from + 1e-6 && *corner < to - 1e-6);
        std::iter::once(from).chain(corners).chain([to]).collect()
    }
}

/// One side of the steps: the faces of its strings, and how deep steps are let into them.
pub(crate) struct Flank {
    pub face: Track,
    pub deep: Track,
}

impl Flank {
    /// Where a line ends in the housings, and beside which piece. Between the corners of a half turn a line can
    /// meet the face of the string so near to its end that it passes by the housings. It ends as deep in the
    /// post there.
    pub fn end(&self, from: DVec2, way: DVec2) -> Option<(usize, DVec2)> {
        if let Some((index, at)) = self.deep.hit_on(from, way) {
            return Some((index, self.deep.legs.get(index)?.place(at)));
        }
        let (index, _) = self.face.hit_on(from, way)?;
        let leg = self.deep.legs.get(index)?;
        let (_, at) = leg.crossed(from, way)?;
        Some((index, leg.place(at)))
    }
}

/// How the steps on one side of a corner lose their depth at the inner strings.
#[derive(Debug, Clone, Copy)]
struct Fade {
    /// So far from the corner, along the walking line, steps lose something.
    reach: f64,
    /// Where the loss would come down to nothing.
    end: f64,
    /// The share of the depth that is lost at the corner.
    share: f64,
}

impl Fade {
    /// `room`: how much of the walking line there is on this side of the corner. `loss`: by how much it is
    /// longer there than the inner strings. `share`: what may get lost at the corner, enough for all of it.
    fn new(room: f64, loss: f64, share: f64) -> Self {
        let end = 2.0 * loss / share;
        if end <= room {
            return Self {
                reach: end,
                end,
                share,
            };
        }
        // The stair ends before the loss comes down to nothing, in the end with the same loss for all steps.
        let left = (room - loss / share).max(0.0);
        Self {
            reach: room,
            end: room * room / (2.0 * left),
            share,
        }
    }

    /// How far from the corner something lies along the inner strings that is `away` from it on the
    /// walking line.
    fn inner(&self, away: f64) -> f64 {
        let near = away.min(self.reach);
        away - self.share * (near - near * near / (2.0 * self.end))
    }
}

/// The loss on both sides of a corner, `before` and `after` being the room there, and how much more than its half
/// the first side takes: a side that is too short for its half leaves something to the other one.
fn shared(before: f64, after: f64, loss: f64, least: f64) -> (Fade, Fade, f64) {
    // What a side can lose if all of its steps keep what should stay. If that is too little on both sides
    // together, all steps lose the same.
    let share = (1.0 - least).max(2.0 * loss / (before + after));
    let most = [before, after].map(|room| share * room);
    let more = if most[0] < loss {
        most[0] - loss
    } else {
        (loss - most[1]).max(0.0)
    };
    let first = Fade::new(before, loss + more, share);
    (first, Fade::new(after, loss - more, share), more)
}

/// A corner that the stair turns around.
#[derive(Debug, Clone, Copy)]
struct Corner {
    /// Its place on the walking line and along the inner strings.
    walk: f64,
    inner: f64,
    before: Fade,
    after: Fade,
}

/// The front edge of a step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Front {
    /// On the walking line.
    pub at: DVec2,
    /// Along the edge to the inner side.
    pub inwards: DVec2,
}

impl Front {
    /// The way up, square to the edge.
    pub fn onwards(self) -> DVec2 {
        DVec2::new(self.inwards.y, -self.inwards.x)
    }

    /// A line beside it, so far on the way up.
    pub fn moved(self, by: f64) -> Self {
        Self {
            at: self.at + self.onwards() * by,
            ..self
        }
    }

    /// Square to one of the flights.
    pub fn is_square(self) -> bool {
        WAYS.contains(&self.onwards())
    }
}

/// The plan of a stair with winding steps.
pub(crate) struct Winding {
    pub hand: Hand,
    pub rules: Rules,
    /// From the first front edge to the first inner corner.
    first: f64,
    /// Between both corners of a half turn.
    middle: Option<f64>,
    /// Along the inner strings.
    inner_run: f64,
    pub fronts: Vec<Front>,
    /// The least depth of a step at the inner strings.
    pub narrowest: f64,
    /// The least depth of a step that ends at a post in the corner, between the ends of its front edges. The posts
    /// stand out into the stair, so it is mostly less than at the strings; else there is none.
    pub clear: Option<f64>,
}

impl Winding {
    pub fn of(stair: &Stair, winders: Winders, steps: &Steps) -> Result<Self> {
        let rules = stair.rules;
        if rules.strings == Strings::Cut {
            return Err(StairError::CutWinding);
        }
        let radius = rules.width / 2.0;
        let arc = radius * FRAC_PI_2;
        let middle = winders
            .half
            .then(|| 2.0 * rules.string_thickness + stair.gap(winders.gap));
        let arcs = arc * if winders.half { 2.0 } else { 1.0 };
        let turns = arcs + middle.unwrap_or(0.0);
        let run = steps.run();
        // Beside a post there has to be something of the inner strings.
        let post = rules.beside_corner(true) + SHORT;
        let least_first = (post - rules.margin_above).max(SHORT);
        let least_last = (post - rules.behind()).max(SHORT);
        let most_first = run - turns - least_last;
        if most_first < least_first {
            return Err(StairError::ShortForWinding {
                needed: turns + least_first + least_last,
            });
        }
        let first = match winders.position {
            Position::Start => steps.going.clamp(least_first, most_first),
            Position::Middle => {
                let middle = (run - turns) / 2.0;
                // No front edge runs into the corner of a quarter turn: a step lies evenly around it.
                let place = (middle + arc / 2.0) / steps.going;
                let place = ((place - 0.5 + 1e-9).floor() + 0.5) * steps.going;
                let first = if winders.half {
                    middle
                } else {
                    place - arc / 2.0
                };
                first.clamp(least_first, most_first)
            }
            Position::End => (run - turns - steps.going).clamp(least_first, most_first),
            Position::At(first) if (least_first..=most_first).contains(&first) => first,
            Position::At(_) => {
                return Err(StairError::WindingPlace {
                    least: least_first,
                    most: most_first,
                });
            }
        };
        let mut winding = Self {
            hand: winders.hand,
            rules,
            first,
            middle,
            inner_run: run - arcs,
            fronts: Vec::new(),
            narrowest: f64::MAX,
            clear: None,
        };
        let least = stair.limits.least_inner / steps.going;
        let corners = winding.corners(run, arc / 2.0, least);
        let track = winding.track(radius);
        let mut last: Option<f64> = None;
        for step in 0..steps.count {
            let at = f64::from(step) * steps.going;
            let inner = inner_place(&corners, at);
            if let Some(last) = last {
                winding.narrowest = winding.narrowest.min(inner - last);
            }
            last = Some(inner);
            let walk = winding.walk(at);
            let inwards = (track.place(inner) - walk).normalize_or(DVec2::Y);
            let mut squares = WAYS.iter().map(|way| way.perp());
            let square = squares.find(|square| square.dot(inwards) > 1.0 - 1e-14);
            winding.fronts.push(Front {
                at: walk,
                inwards: square.unwrap_or(inwards),
            });
        }
        // Between two strings a step is as deep here as there, so what is less lies at a post.
        let clear = winding.least_clear(&track);
        winding.clear = (clear < winding.narrowest - SAME).then_some(clear);
        Ok(winding)
    }

    /// `face`: the faces of the inner strings.
    fn least_clear(&self, face: &Track) -> f64 {
        let posts = self.posts(true);
        let half = DVec2::splat(self.rules.post / 2.0);
        let end = |front: &Front| {
            let string = face.hit_on(front.at, front.inwards);
            let string = string.and_then(|(leg, at)| Some(face.legs.get(leg)?.place(at)));
            let far = string.map_or(0.0, |place| front.at.distance(place));
            let to_post = |middle: &DVec2| {
                let sides = [middle - half - front.at, middle + half - front.at];
                let [a, b] = sides.map(|side| side / front.inwards);
                let (near, away) = (a.min(b).max_element(), a.max(b).min_element());
                (near <= away && near > 0.0).then_some(near)
            };
            let far = posts.iter().filter_map(to_post).fold(far, f64::min);
            front.at + front.inwards * far
        };
        let ends = self.fronts.iter().map(end);
        let nexts = self.fronts.iter().skip(1).map(end);
        let across = ends.zip(nexts).map(|(from, to)| from.distance(to));
        across.fold(f64::MAX, f64::min)
    }

    /// What leaves a front edge, or the foot of the riser behind it, no inner string to stand at, and how long it
    /// is. The flight after the corners goes on behind its last step.
    pub fn tight(&self) -> Option<(Tight, f64)> {
        if self.first < self.rules.behind() {
            return Some((Tight::First, self.first));
        }
        // Between both corners are the strings as well.
        let gap = self.middle? - 2.0 * self.rules.string_thickness;
        Some((Tight::Gap, gap))
    }

    fn corners(&self, run: f64, loss: f64, least: f64) -> Vec<Corner> {
        let (walk, inner) = (self.first + loss, self.first);
        let Some(middle) = self.middle else {
            let (before, after, more) = shared(walk, run - walk, loss, least);
            return vec![Corner {
                walk,
                inner: inner - more,
                before,
                after,
            }];
        };
        // Between two corners each has its half.
        let half = loss + middle / 2.0;
        let second = walk + 2.0 * half;
        let (before, between, more) = shared(walk, half, loss, least);
        let first = Corner {
            walk,
            inner: inner - more,
            before,
            after: between,
        };
        let (after, between, more) = shared(run - second, half, loss, least);
        let second = Corner {
            walk: second,
            inner: inner + middle + more,
            before: between,
            after,
        };
        vec![first, second]
    }

    /// A place on the walking line.
    fn walk(&self, at: f64) -> DVec2 {
        let radius = self.rules.width / 2.0;
        let arc = radius * FRAC_PI_2;
        let first = DVec2::new(self.first, radius);
        if at <= self.first {
            return DVec2::new(at, 0.0);
        }
        let past = at - self.first;
        if past <= arc {
            let angle = past / radius;
            return first + DVec2::new(angle.sin(), -angle.cos()) * radius;
        }
        let past = past - arc;
        let Some(middle) = self.middle.filter(|middle| past > *middle) else {
            return first + DVec2::new(radius, past);
        };
        let second = first + DVec2::Y * middle;
        let past = past - middle;
        if past <= arc {
            let angle = past / radius;
            return second + DVec2::new(angle.cos(), angle.sin()) * radius;
        }
        second + DVec2::new(arc - past, radius)
    }

    /// The line that lies so far to the inner side of the middle of the steps.
    pub fn track(&self, inner: f64) -> Track {
        let half = self.rules.width / 2.0;
        let start = DVec2::new(0.0, inner);
        let mut corners = vec![DVec2::new(self.first + half - inner, inner)];
        if let Some(middle) = self.middle {
            corners.push(DVec2::new(
                self.first + half - inner,
                2.0 * half + middle - inner,
            ));
        }
        let (mut from, mut zero, mut low) = (start, 0.0, f64::NEG_INFINITY);
        let mut legs = Vec::new();
        let ends = corners.into_iter().map(Some).chain([None]);
        for (way, end) in WAYS.into_iter().zip(ends) {
            let high = end.map_or(f64::INFINITY, |end| zero + from.distance(end));
            legs.push(Leg {
                from,
                way,
                zero,
                low,
                high,
            });
            if let Some(end) = end {
                (from, zero, low) = (end, high, high);
            }
        }
        Track { legs }
    }

    pub fn flank(&self, is_inner: bool) -> Flank {
        let side = if is_inner { 1.0 } else { -1.0 };
        let half = self.rules.width / 2.0;
        Flank {
            face: self.track(half * side),
            deep: self.track((half + self.rules.housing) * side),
        }
    }

    /// The middles of the posts in the corners of one side.
    pub fn posts(&self, is_inner: bool) -> Vec<DVec2> {
        let axis = self.rules.post_axis();
        let legs = self.track(if is_inner { axis } else { -axis }).legs;
        legs.iter().skip(1).map(|leg| leg.from).collect()
    }

    /// Whether there are posts in the corners of a side: always in the inner ones, and in the outer ones for a
    /// railing.
    pub fn has_posts(&self, is_inner: bool) -> bool {
        is_inner || self.rules.has_railing(self.hand.other())
    }

    /// The front edge of the upper floor.
    pub fn last(&self) -> Option<Front> {
        self.fronts.last().copied()
    }

    /// Of everything in plan: the lowest and the highest corner. `foot` and `head`: what posts take in front of the
    /// stair and behind it.
    pub fn around(&self, [foot, head]: [f64; 2]) -> [DVec2; 2] {
        let half = self.rules.width / 2.0;
        let side = if self.has_posts(false) {
            self.rules.post_axis() + self.rules.post / 2.0
        } else {
            half + self.rules.string_thickness
        };
        let end = self.inner_run - self.first - self.middle.unwrap_or(0.0) + self.rules.behind();
        let end = end + head;
        let begin = -self.rules.margin_above - foot;
        let high = self.first + half + side;
        match self.middle {
            None => [DVec2::new(begin, -side), DVec2::new(high, half + end)],
            Some(middle) => [
                DVec2::new((self.first - end).min(begin), -side),
                DVec2::new(high, 2.0 * half + middle + side),
            ],
        }
    }
}

/// Where a place of the walking line belongs along the inner strings.
fn inner_place(corners: &[Corner], at: f64) -> f64 {
    let nearest = corners
        .iter()
        .min_by(|a, b| (a.walk - at).abs().total_cmp(&(b.walk - at).abs()));
    let Some(corner) = nearest else { return at };
    let away = at - corner.walk;
    if away < 0.0 {
        corner.inner - corner.before.inner(-away)
    } else {
        corner.inner + corner.after.inner(away)
    }
}
