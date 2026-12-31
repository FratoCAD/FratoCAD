//! From the values of a stair to its parts.
//!
//! Seen from the side a flight is worked out in two numbers: `x` from the front edge of its first step the
//! way up, and `y` upwards from the floor or landing it begins at.

use frato_geom::{DVec2, DVec3, Frame, GeomError};

use crate::edge::Edge;
use crate::error::{Note, Result, StairError, Tight, Works};
use crate::landing::Landing;
use crate::output::{Body, Cut, Loose, Measures, Member, Role, Seat, SeatKind, StairOutput, Unit};
use crate::plan::{Form, Hand, Position, Rules, Side, Stair, Strings, Winders};
use crate::rail::{self, Base, End, Flat, Span};
use crate::room::Stretch;
use crate::steps::{SAME, Steps};
use crate::winding::Winding;
use crate::wound::{self, Piece};

/// Boards for strings come in full centimetres.
const FULL: f64 = 10.0;
/// How far cut strings go on under the exit tread.
const BEARING: f64 = 60.0;
/// The least that has to stay of a cut string under the steps.
const LEFT: f64 = 20.0;

/// The sizes of a stair without its parts.
pub fn measures(stair: &Stair) -> Result<Measures> {
    stair.check()?;
    if let Form::Winding(winders) = stair.form {
        let steps = Steps::of(stair)?;
        let winding = Winding::of(stair, winders, &steps)?;
        return wound_sizes(stair, &steps, &winding).map_err(|error| with_room(stair, error));
    }
    let (steps, layout) = laid_out(stair)?;
    Ok(sizes(stair, &steps, &layout))
}

/// Works out the parts of a stair.
pub fn build(stair: &Stair) -> Result<StairOutput> {
    stair.check()?;
    if matches!(stair.form, Form::Winding(_)) {
        return wound_stair(stair).map_err(|error| with_room(stair, error));
    }
    let mut parts = Parts::new(stair);
    let (steps, layout) = laid_out(stair)?;
    let measures = sizes(stair, &steps, &layout);
    let done = parts.lay(&steps, &layout);
    let (flights, frame, exit) = done.map_err(|_| StairError::Unsolved)?;
    parts.railing(&layout.spans, stair.height)?;
    Ok(StairOutput {
        members: parts.members,
        seats: parts.seats,
        loose: parts.loose,
        measures,
        frame,
        flights,
        exit,
        way: way(stair, &steps, &layout),
        railing: rail::reach(&layout.spans, &stair.rules, stair.bottom),
        notes: steps.notes(stair),
    })
}

fn wound_stair(stair: &Stair) -> Result<StairOutput> {
    let Form::Winding(winders) = stair.form else {
        return Err(StairError::Unsolved);
    };
    let steps = &Steps::of(stair)?;
    let winding = &Winding::of(stair, winders, steps)?;
    let mut parts = Parts::new(stair);
    let measures = wound_sizes(stair, steps, winding)?;
    let place = Place::of(stair);
    let spans = wound::spans(winding, steps, &place)?;
    let blunt = wound::lay(&mut parts, winding, steps, &place, &spans);
    let blunt = blunt.map_err(|_| StairError::Unsolved)?;
    parts.railing(&spans, stair.height)?;
    let middle = winding.track(0.0).legs;
    let flights = middle.first().into_iter().chain(middle.last());
    let flights = flights.map(|leg| {
        let along = place.direction(leg.way, winding.hand);
        let begin = place.seen(leg.from, 0.0, winding.hand);
        Frame::new(begin, along, DVec3::Z.cross(along))
    });
    let last = winding.last().ok_or(StairError::Unsolved)?;
    let end = last.moved(stair.rules.behind()).at;
    let on = place.direction(last.onwards(), winding.hand);
    let exit = Frame::new(
        place.seen(end, stair.height, winding.hand),
        on,
        DVec3::Z.cross(on),
    );
    let frame = Frame::new(place.start, place.along, place.left);
    let unsolved = |_: GeomError| StairError::Unsolved;
    let mut notes = steps.notes(stair);
    let least = stair.limits.least_inner;
    if winding.narrowest < least - SAME {
        notes.push(Note::Inner {
            going: winding.narrowest,
            clear: winding.clear,
            least,
        });
    }
    if !blunt.is_empty() {
        notes.push(Note::Blunt {
            risers: blunt,
            lower: stair.rules.groove,
        });
    }
    Ok(StairOutput {
        members: parts.members,
        seats: parts.seats,
        loose: parts.loose,
        measures,
        frame: frame.map_err(unsolved)?,
        flights: flights.collect::<Built<_>>().map_err(unsolved)?,
        exit: exit.map_err(unsolved)?,
        way: wound::way(winding, steps, &place),
        railing: rail::reach(&spans, &stair.rules, stair.bottom),
        notes,
    })
}

fn wound_sizes(stair: &Stair, steps: &Steps, winding: &Winding) -> Result<Measures> {
    let strings = wound::strings(winding, steps);
    let strings = strings.ok_or_else(|| {
        let refused = winding.tight().map(|(place, length)| StairError::NoRoom {
            place,
            length,
            behind: stair.rules.behind(),
            has_riser: stair.rules.risers,
            works: None,
        });
        refused.unwrap_or(StairError::Unsolved)
    })?;
    let spans = wound::spans(winding, steps, &Place::of(stair))?;
    let [low, high] = winding.around(stair.rules.room_of_posts(&spans));
    Ok(Measures {
        inner: Some(winding.narrowest),
        clear: winding.clear,
        string_width: strings.iter().map(Piece::width).fold(0.0, f64::max),
        outer_width: stair.half_width(Hand::Left) + stair.half_width(Hand::Right),
        length: high.x - low.x,
        breadth: high.y - low.y,
        ..steps.measures()
    })
}

/// Adds to a refusal of winding steps the value that gives them room: a longer first flight or a wider gap, or a
/// smaller nosing if neither is enough.
fn with_room(stair: &Stair, mut error: StairError) -> StairError {
    let Form::Winding(winders) = stair.form else {
        return error;
    };
    let StairError::NoRoom {
        place,
        length,
        works,
        ..
    } = &mut error
    else {
        return error;
    };
    let is_built = |winders: Winders, nosing: f64| {
        let mut other = stair.clone();
        other.form = Form::Winding(winders);
        other.rules.nosing = nosing;
        other.check().is_ok() && wound_stair(&other).is_ok()
    };
    let nosing = stair.rules.nosing;
    let longer = |place: Tight, length: f64| {
        let mut longer = (1..=100).map(|more| ((length / FULL).floor() + f64::from(more)) * FULL);
        let found = longer.find(|length| {
            let mut winders = winders;
            match place {
                Tight::First => winders.position = Position::At(*length),
                Tight::Gap => winders.gap = Some(*length),
            }
            is_built(winders, nosing)
        })?;
        Some(match place {
            Tight::First => Works::First(found),
            Tight::Gap => Works::Gap(found),
        })
    };
    *works = longer(*place, *length);
    if works.is_none() && winders.half && *place == Tight::First {
        // Both can be too short, and the gap alone be enough.
        let gap = stair.gap(winders.gap);
        if let Some(wider) = longer(Tight::Gap, gap) {
            (*place, *length, *works) = (Tight::Gap, gap, Some(wider));
        }
    }
    if works.is_none() {
        let mut less = (1..=50).map(|less| ((nosing / FULL).ceil() - f64::from(less)) * FULL);
        let less = less.find(|nosing| *nosing > 0.0 && is_built(winders, *nosing));
        *works = less.map(Works::Nosing);
    }
    error
}

/// One flight: its place, its strings, and the steps it has.
struct Flight {
    place: Place,
    outline: Outline,
    /// The rises before it and its own.
    before: u32,
    rises: u32,
    from_landing: bool,
    to_landing: bool,
}

struct Layout {
    flights: Vec<Flight>,
    landing: Option<Landing>,
    spans: Vec<Span>,
}

fn laid_out(stair: &Stair) -> Result<(Steps, Layout)> {
    let steps = Steps::of(stair)?;
    Outline::needed(&stair.rules, &steps)?;
    let flight = |place: Place, before: u32, rises: u32| Flight {
        place,
        outline: Outline::of_flight(&stair.rules, &steps, rises, before + rises == steps.count),
        before,
        rises,
        from_landing: before > 0,
        to_landing: before + rises < steps.count,
    };
    let mut layout = match (stair.form, steps.first) {
        (Form::Landing(turn), Some(first)) => {
            let landing = Landing::of(stair, turn, &steps, first);
            let place = Place::of(stair);
            let (start, along) = landing.second();
            let along = place.direction(along, turn.hand);
            let second = Place {
                start: place.start,
                middle: place.seen(start, landing.level, turn.hand),
                along,
                left: DVec3::Z.cross(along),
            };
            Layout {
                flights: vec![
                    flight(place, 0, first),
                    flight(second, first, steps.count - first),
                ],
                landing: Some(landing),
                spans: Vec::new(),
            }
        }
        _ => Layout {
            flights: vec![flight(Place::of(stair), 0, steps.count)],
            landing: None,
            spans: Vec::new(),
        },
    };
    for side in [Hand::Left, Hand::Right] {
        if stair.rules.has_railing(side) {
            let spans = spans(&stair.rules, &steps, &layout, side);
            layout.spans.extend(spans);
        }
    }
    rail::check(&layout.spans, &stair.rules)?;
    Ok((steps, layout))
}

/// The railing of one side, flight by flight and around the landing.
fn spans(rules: &Rules, steps: &Steps, layout: &Layout, side: Hand) -> Vec<Span> {
    let is_inner = layout.landing.as_ref().is_some_and(|l| l.hand == side);
    let [before, behind] = match &layout.landing {
        Some(landing) => landing.ends(is_inner),
        None => ["", ""],
    };
    let post = |name: &str| End::Post(name.to_owned());
    let axis = match side {
        Hand::Left => rules.post_axis(),
        Hand::Right => -rules.post_axis(),
    };
    let of_flight = |(number, flight): (u32, &Flight)| {
        let floor = f64::from(flight.before) * steps.rise;
        let front = |step: u32| f64::from(step - 1) * steps.going;
        let height = |step: u32| floor + f64::from(step) * steps.rise;
        let outline = &flight.outline;
        let line = |at_first: f64| {
            let last = flight.rises;
            let to = DVec2::new(front(last), at_first + height(last) - height(1));
            Edge::between(DVec2::new(0.0, at_first), to)
        };
        let flat = |step: u32| Flat {
            from: front(step),
            to: if step == flight.rises {
                outline.end
            } else {
                front(step + 1)
            },
            height: height(step),
        };
        // Without an exit tread there is nothing at the height of the upper floor.
        let steps = if flight.to_landing || rules.exit_tread {
            flight.rises
        } else {
            flight.rises - 1
        };
        Span {
            key: format!("flight{number}/{}", side.name()),
            side,
            ends: [
                if flight.from_landing {
                    post(behind)
                } else {
                    End::Foot
                },
                if flight.to_landing {
                    post(before)
                } else {
                    End::Head
                },
            ],
            zero: flight.place.at(DVec2::NEG_Y * floor, axis),
            along: flight.place.along,
            // In front of the stair the post stands before the first step.
            from: if flight.from_landing {
                outline.front
            } else {
                outline.front.min(0.0)
            },
            to: outline.end,
            fronts: line(height(1)),
            base: match rules.strings {
                Strings::Closed => Base::Edge(line(floor + outline.upper_edge(0.0))),
                Strings::Cut => Base::Steps((1..=steps).map(flat).collect()),
            },
        }
    };
    let mut spans: Vec<Span> = (1..).zip(&layout.flights).map(of_flight).collect();
    if let (Some(landing), Some(first)) = (&layout.landing, layout.flights.first()) {
        let posts = landing.posts();
        for beam in landing.sides(is_inner) {
            let [Some(from), Some(to)] = beam.posts.map(|index| posts.get(index)) else {
                continue;
            };
            let way = (to.at - from.at).normalize_or(DVec2::X);
            spans.push(Span {
                key: format!("landing1/{}", beam.name),
                side,
                ends: [post(from.name), post(to.name)],
                zero: first.place.seen(from.at, 0.0, landing.hand),
                along: first.place.direction(way, landing.hand),
                from: rules.post / 2.0,
                to: from.at.distance(to.at) - rules.post / 2.0,
                fronts: Edge::level(landing.level),
                base: Base::Edge(Edge::level(landing.level)),
            });
        }
    }
    spans.retain(|span| span.is_needed(rules));
    spans
}

fn sizes(stair: &Stair, steps: &Steps, layout: &Layout) -> Measures {
    let outlines = || layout.flights.iter().map(|flight| &flight.outline);
    let mut ends = outlines().map(|outline| outline.end);
    // Closed strings begin before the first front edge, cut ones behind it.
    let front = outlines().next().map_or(0.0, |outline| -outline.front);
    let [foot, head] = stair.rules.room_of_posts(&layout.spans);
    let ahead = front.max(0.0) + foot;
    let string_width = layout.flights.first().map_or(0.0, |f| f.outline.width);
    let outer_width = stair.half_width(Hand::Left) + stair.half_width(Hand::Right);
    let (first, last) = (ends.next().unwrap_or(0.0), ends.next().unwrap_or(0.0));
    let last = last + head;
    let (length, breadth) = match &layout.landing {
        None => (first + ahead + head, outer_width),
        Some(landing) => {
            let [low, high] = landing.square();
            let breadth = if landing.is_half() {
                high.y - low.y
            } else {
                high.y - low.y + front + last
            };
            // A longer second flight of a half turn ends before the first one begins.
            let begin = if landing.is_half() {
                (landing.second().0.x - last).min(-ahead)
            } else {
                -ahead
            };
            (high.x - begin, breadth)
        }
    };
    Measures {
        string_width,
        outer_width,
        length,
        breadth,
        ..steps.measures()
    }
}

impl Stair {
    /// From the middle of a flight to its side: the strings, the treads, or the posts at its ends.
    fn half_width(&self, side: Hand) -> f64 {
        let rules = &self.rules;
        let has_posts = matches!(self.form, Form::Landing(_)) || rules.has_railing(side);
        if has_posts {
            rules.beside().max(rules.post_axis() + rules.post / 2.0)
        } else {
            rules.beside()
        }
    }
}

impl Rules {
    /// What the posts of a railing take in front of the stair and behind it.
    fn room_of_posts(&self, spans: &[Span]) -> [f64; 2] {
        [End::Foot, End::Head].map(|end| {
            let is_there = spans.iter().any(|span| span.ends.contains(&end));
            if is_there { self.post } else { 0.0 }
        })
    }

    /// What a riser takes of the way.
    pub(crate) fn riser(&self) -> f64 {
        if self.risers {
            self.riser_thickness
        } else {
            0.0
        }
    }

    /// From a front edge to the back of the riser under it.
    pub(crate) fn behind(&self) -> f64 {
        self.nosing + self.riser()
    }

    /// How far a post in the corner of a stair with winding steps reaches from the corner of the faces that are
    /// turned to the steps, along the strings that end at it.
    pub(crate) fn beside_corner(&self, is_inner: bool) -> f64 {
        let string = if is_inner {
            self.string_thickness
        } else {
            -self.string_thickness
        };
        f64::midpoint(string, self.post)
    }

    /// From the middle of a flight to the side of its strings or treads.
    pub fn beside(&self) -> f64 {
        match self.strings {
            Strings::Closed => self.width / 2.0 + self.string_thickness,
            Strings::Cut => self.width / 2.0,
        }
    }

    /// From the middle of a flight to the face of its strings that is turned to it.
    fn between(&self) -> f64 {
        match self.strings {
            Strings::Closed => self.width / 2.0,
            Strings::Cut => self.width / 2.0 - self.overhang - self.string_thickness,
        }
    }
}

/// The strings of a flight seen from the side.
pub(crate) struct Outline {
    /// Along the strings, upwards.
    way: DVec2,
    /// Where they are cut plumb: closed ones in front of the first step and behind the last riser, cut ones
    /// behind the first riser and under the exit tread.
    pub front: f64,
    pub end: f64,
    /// Of the board, square to `way`.
    width: f64,
    /// How far the upper edge lies from the start, square to `way`.
    upper: f64,
}

impl Outline {
    /// Refuses strings that are too narrow for the steps.
    fn needed(rules: &Rules, steps: &Steps) -> Result<()> {
        let least = Self::least(rules, steps);
        match rules.string_width {
            Some(width) if width < least => Err(StairError::NarrowString {
                needed: least.ceil(),
            }),
            _ => Ok(()),
        }
    }

    /// The least width, without a margin below.
    fn least(rules: &Rules, steps: &Steps) -> f64 {
        let out = DVec2::new(steps.going, steps.rise)
            .normalize_or(DVec2::X)
            .perp();
        if rules.strings == Strings::Cut {
            return Self::tooth(steps) + LEFT;
        }
        // The front edge of the first tread, and the foot of the riser that stands behind it.
        let nose = DVec2::new(0.0, steps.rise);
        let heel = DVec2::new(
            steps.going + rules.nosing + rules.riser(),
            steps.rise - rules.tread_thickness,
        );
        (nose - heel).dot(out) + rules.margin_above
    }

    /// How deep the steps are sawn into a cut string.
    fn tooth(steps: &Steps) -> f64 {
        steps.going * steps.rise / steps.going.hypot(steps.rise)
    }

    /// `to_floor`: the flight ends at the upper floor.
    pub fn of_flight(rules: &Rules, steps: &Steps, rises: u32, to_floor: bool) -> Self {
        let way = DVec2::new(steps.going, steps.rise).normalize_or(DVec2::X);
        let out = way.perp();
        let riser = rules.behind();
        let end = f64::from(rises - 1) * steps.going + riser;
        let (front, end, upper, needed) = match rules.strings {
            Strings::Closed => {
                let upper = steps.rise * out.y + rules.margin_above;
                let needed = Self::least(rules, steps) + rules.margin_below;
                (-rules.margin_above, end, upper, needed)
            }
            // The upper edge runs through the corners on which the treads begin to lie.
            Strings::Cut => {
                let bearing = if to_floor && rules.exit_tread {
                    BEARING
                } else {
                    0.0
                };
                let corner = DVec2::new(riser, steps.rise - rules.tread_thickness);
                let needed = Self::tooth(steps) + rules.rest;
                (riser, end + bearing, corner.dot(out), needed)
            }
        };
        Self {
            way,
            front,
            end,
            // What is a hair more than a full centimetre is one.
            width: rules
                .string_width
                .unwrap_or_else(|| (needed / FULL - 1e-9).ceil() * FULL),
            upper,
        }
    }

    /// The height of a line along the strings, so far from the start square to them.
    fn height(&self, off: f64, x: f64) -> f64 {
        let out = self.way.perp();
        (off - x * out.x) / out.y
    }

    /// The height of the upper edge.
    pub fn upper_edge(&self, x: f64) -> f64 {
        self.height(self.upper, x)
    }
}

/// Where a flight lies.
pub(crate) struct Place {
    /// At the front edge of the first step of the stair: on its line.
    start: DVec3,
    /// At the front edge of the first step of the flight, in its middle.
    middle: DVec3,
    pub along: DVec3,
    pub left: DVec3,
}

impl Place {
    fn of(stair: &Stair) -> Self {
        let along = stair.along.normalize_or(DVec2::X);
        let left = along.perp();
        let beside = match stair.side {
            Side::Left => stair.half_width(Hand::Right),
            Side::Middle => 0.0,
            Side::Right => -stair.half_width(Hand::Left),
        };
        Self {
            start: stair.start.extend(stair.bottom),
            middle: (stair.start + left * beside).extend(stair.bottom),
            along: along.extend(0.0),
            left: left.extend(0.0),
        }
    }

    /// A direction in the plan of a landing.
    pub fn direction(&self, way: DVec2, hand: Hand) -> DVec3 {
        let side = match hand {
            Hand::Left => self.left,
            Hand::Right => -self.left,
        };
        self.along * way.x + side * way.y
    }

    /// A place in the plan of a landing.
    pub fn seen(&self, place: DVec2, height: f64, hand: Hand) -> DVec3 {
        self.middle + self.direction(place, hand) + DVec3::Z * height
    }

    /// A direction seen from the side.
    fn towards(&self, way: DVec2) -> DVec3 {
        self.along * way.x + DVec3::Z * way.y
    }

    /// A place seen from the side, so far to the left of the middle.
    fn at(&self, place: DVec2, left: f64) -> DVec3 {
        self.middle + self.towards(place) + self.left * left
    }
}

/// The way over the front edges of all steps and over the landing.
fn way(stair: &Stair, steps: &Steps, layout: &Layout) -> Vec<Stretch> {
    let half = stair.rules.width / 2.0;
    let mut way = Vec::new();
    for flight in &layout.flights {
        let run = f64::from(flight.rises - 1) * steps.going;
        let strip = |to: f64, half: f64| {
            let line = |x: f64| DVec2::new(x, steps.rise + x * steps.rise / steps.going);
            let (low, high) = (line(0.0), line(to));
            [(low, -half), (high, -half), (high, half), (low, half)]
                .map(|(place, left)| flight.place.at(place, left))
                .to_vec()
        };
        way.push(Stretch {
            walk: strip(run, half),
            whole: strip(
                if flight.to_landing {
                    run
                } else {
                    flight.outline.end
                },
                stair.rules.beside(),
            ),
        });
    }
    if let (Some(landing), Some(first)) = (&layout.landing, layout.flights.first()) {
        let level = |[low, high]: [DVec2; 2]| {
            let corners = [
                low,
                DVec2::new(high.x, low.y),
                high,
                DVec2::new(low.x, high.y),
            ];
            let place = |corner| first.place.seen(corner, landing.level, landing.hand);
            corners.map(place).to_vec()
        };
        way.insert(
            1,
            Stretch {
                walk: level(landing.walk()),
                whole: level(landing.whole()),
            },
        );
    }
    way
}

pub(crate) struct Parts {
    rules: Rules,
    /// To what the next parts belong.
    pub unit: Unit,
    members: Vec<Member>,
    seats: Vec<Seat>,
    loose: Vec<Loose>,
}

pub(crate) type Built<T> = std::result::Result<T, GeomError>;

impl Parts {
    fn new(stair: &Stair) -> Self {
        Self {
            rules: stair.rules,
            unit: Unit::Flight(1),
            members: Vec::new(),
            seats: Vec::new(),
            loose: Vec::new(),
        }
    }

    /// Gives the places of the flights, of the stair, and of its end.
    fn lay(&mut self, steps: &Steps, layout: &Layout) -> Built<(Vec<Frame>, Frame, Frame)> {
        let mut last_risers = Vec::new();
        for (number, flight) in (1..).zip(&layout.flights) {
            last_risers.push(self.flight(number, flight, steps)?);
        }
        let (Some(first), Some(last)) = (layout.flights.first(), layout.flights.last()) else {
            return Err(GeomError::DegenerateProfile);
        };
        if let Some(landing) = &layout.landing {
            let next = first.rises + 1;
            let board = self.landing(landing, &first.place, &layout.spans, next)?;
            if let Some(Some(guest)) = last_risers.first() {
                self.groove(board, *guest);
            }
        }
        let flights = layout.flights.iter().map(|flight| {
            let place = &flight.place;
            Frame::new(place.middle, place.along, place.left)
        });
        let flights = flights.collect::<Built<_>>()?;
        let place = &first.place;
        let frame = Frame::new(place.start, place.along, place.left)?;
        let top = f64::from(last.rises) * steps.rise;
        let end = last.place.at(DVec2::new(last.outline.end, top), 0.0);
        let exit = Frame::new(end, last.place.along, last.place.left)?;
        Ok((flights, frame, exit))
    }

    /// The strings and steps of a flight. Gives its last riser.
    fn flight(&mut self, number: u32, flight: &Flight, steps: &Steps) -> Built<Option<usize>> {
        self.unit = Unit::Flight(number);
        let rules = self.rules;
        let is_cut = rules.strings == Strings::Cut;
        let inner = rules.between();
        let right = -inner - rules.string_thickness;
        let strings = [
            self.string(number, Role::LeftString, inner, flight, steps)?,
            self.string(number, Role::RightString, right, flight, steps)?,
        ];
        let front = |step: u32| f64::from(step - 1) * steps.going;
        let top = |step: u32| f64::from(step) * steps.rise;
        let mut treads = Vec::new();
        for step in 1..=flight.rises {
            let is_last = step == flight.rises;
            let (key, role, depth) = if is_last {
                let depth = flight.outline.end - front(step) + rules.exit_rest;
                ("exit".to_owned(), Role::Exit, depth)
            } else {
                // On a cut string the riser of the next step stands on the tread.
                let under = if is_cut { rules.riser() } else { 0.0 };
                let depth = steps.going + rules.nosing + under;
                (format!("tread{}", flight.before + step), Role::Tread, depth)
            };
            // An open stair without a nosing ends where the exit tread would begin.
            if is_last && (flight.to_landing || !rules.exit_tread || depth < 1.0) {
                break;
            }
            let from = DVec2::new(front(step), top(step) - rules.tread_thickness);
            let size = DVec2::new(depth, rules.tread_thickness);
            treads.push(self.step(key, role, &flight.place, from, size, strings)?);
        }
        if !rules.risers {
            return Ok(None);
        }
        // A riser stands behind the tread below it, down to its underside, and in the one above it. On cut
        // strings it stands on what is below it.
        let mut above = treads.into_iter();
        let mut last = None;
        for step in 1..=flight.rises {
            let tread = above.next();
            let from = match step {
                _ if is_cut => top(step - 1),
                1 if !flight.from_landing => 0.0,
                _ => top(step - 1) - rules.tread_thickness,
            };
            let to = if tread.is_some() || flight.to_landing {
                top(step) - rules.tread_thickness + rules.groove
            } else {
                top(step)
            };
            let key = format!("riser{}", flight.before + step);
            let corner = DVec2::new(front(step) + rules.nosing, from);
            let size = DVec2::new(rules.riser_thickness, to - from);
            let guest = self.step(key, Role::Riser, &flight.place, corner, size, strings)?;
            if let Some(host) = tread {
                self.groove(host, guest);
            }
            last = Some(guest);
        }
        Ok(last)
    }

    /// Lets a riser into what lies on it.
    pub fn groove(&mut self, host: usize, guest: usize) {
        if let Some(riser) = self.members.get(guest).filter(|_| self.rules.groove > 0.0) {
            let key = format!("{}/groove", riser.key);
            self.seat(key, host, guest, SeatKind::Housed);
        }
    }

    pub fn seat(&mut self, key: String, host: usize, guest: usize, kind: SeatKind) {
        self.seats.push(Seat {
            key,
            host,
            guest,
            kind,
        });
    }

    /// Takes a wedge away from a part. The sides are given in the world.
    pub fn lose(&mut self, key: String, host: usize, sides: [(DVec3, DVec3); 3]) {
        if let Some(member) = self.members.get(host) {
            let frame = member.frame;
            let sides = sides
                .map(|(point, into)| (frame.point_to_local(point), frame.vector_to_local(into)));
            self.loose.push(Loose { key, host, sides });
        }
    }

    pub fn add(&mut self, key: String, role: Role, frame: Frame, body: Body) -> usize {
        self.members.push(Member {
            key,
            role,
            unit: self.unit,
            frame,
            body,
        });
        self.members.len() - 1
    }

    /// A string whose right-hand face lies so far to the left of the middle.
    fn string(
        &mut self,
        number: u32,
        role: Role,
        right: f64,
        flight: &Flight,
        steps: &Steps,
    ) -> Built<usize> {
        let outline = &flight.outline;
        let is_cut = self.rules.strings == Strings::Cut;
        let (way, out) = (outline.way, outline.way.perp());
        let lower = outline.upper - outline.width;
        // Along the string the foot of its front is the nearest place, its upper end the farthest.
        let foot = if flight.from_landing {
            outline.height(lower, outline.front)
        } else {
            0.0
        };
        let foot = DVec2::new(outline.front, foot);
        // Cut strings end under a tread: the exit tread, or the last one before the last riser.
        let carries_exit = is_cut && !flight.to_landing && self.rules.exit_tread;
        let top = if is_cut {
            let last = if carries_exit {
                flight.rises
            } else {
                flight.rises - 1
            };
            f64::from(last) * steps.rise - self.rules.tread_thickness
        } else {
            outline.upper_edge(outline.end)
        };
        let peak = DVec2::new(outline.end, top);
        let (from, to) = (foot.dot(way), peak.dot(way));
        let place = &flight.place;
        let frame = Frame::new(
            place.at(way * from + out * lower, right),
            place.towards(way),
            place.left,
        )?;
        let mut cuts = vec![("front", foot, DVec2::NEG_X)];
        if !flight.from_landing {
            cuts.push(("floor", foot, DVec2::NEG_Y));
        }
        if carries_exit {
            cuts.push(("level", peak, DVec2::Y));
        }
        cuts.push(("top", peak, DVec2::X));
        let cuts = cuts.into_iter().map(|(key, at, away)| Cut {
            key,
            point: DVec3::new(at.dot(way) - from, 0.0, at.dot(out) - lower),
            normal: DVec3::new(away.dot(way), 0.0, away.dot(out)),
        });
        let side = if role == Role::LeftString {
            "left"
        } else {
            "right"
        };
        let body = Body::Timber {
            length: to - from,
            width: self.rules.string_thickness,
            height: outline.width,
            cuts: cuts.collect(),
        };
        Ok(self.add(format!("flight{number}/{side}"), role, frame, body))
    }

    /// A tread or a riser from its lower front edge, let into both strings or lying on them. `size` is its
    /// depth and its height. Gives its place among the parts.
    fn step(
        &mut self,
        key: String,
        role: Role,
        place: &Place,
        from: DVec2,
        size: DVec2,
        strings: [usize; 2],
    ) -> Built<usize> {
        let (housing, kind) = match self.rules.strings {
            Strings::Closed => (self.rules.housing, Some(SeatKind::Housed)),
            Strings::Cut if role == Role::Tread => (0.0, Some(SeatKind::Lying)),
            Strings::Cut => (0.0, None),
        };
        let reach = self.rules.width / 2.0 + housing;
        let frame = Frame::new(place.at(from, reach), -place.left, place.along)?;
        let body = Body::Timber {
            length: 2.0 * reach,
            width: size.x,
            height: size.y,
            cuts: Vec::new(),
        };
        let guest = self.add(key.clone(), role, frame, body);
        for (host, side) in strings.into_iter().zip(["left", "right"]) {
            if let Some(kind) = kind {
                self.seat(format!("{key}/{side}"), host, guest, kind);
            }
        }
        Ok(guest)
    }

    fn railing(&mut self, spans: &[Span], height: f64) -> Result<()> {
        let rules = self.rules;
        let laid = rail::lay(self, spans, &rules, height);
        laid.map_err(|_| StairError::Unsolved)
    }

    /// Lets the posts at which a flight on cut strings begins through its first tread and riser.
    fn let_through(&mut self, step: u32, posts: &[(&'static str, usize)]) {
        for part in ["tread", "riser"] {
            let key = format!("{part}{step}");
            let Some(host) = self.members.iter().position(|member| member.key == key) else {
                continue;
            };
            for (name, post) in posts {
                self.seat(format!("{key}/{name}"), host, *post, SeatKind::Housed);
            }
        }
    }

    /// The posts, beams and board of a landing, seen from the first flight. `next`: the first step behind it.
    /// Gives the board.
    fn landing(
        &mut self,
        landing: &Landing,
        place: &Place,
        spans: &[Span],
        next: u32,
    ) -> Built<usize> {
        self.unit = Unit::Landing;
        let rules = self.rules;
        let under = landing.level - rules.tread_thickness;
        let mut posts = landing.posts();
        for post in &mut posts {
            if let Some(top) = rail::top_of(spans, post.name, &rules) {
                post.top = post.top.max(top);
            }
        }
        let mut places = Vec::new();
        for post in &posts {
            let middle = place.seen(post.at, 0.0, landing.hand);
            let corner = middle - (place.along + place.left) * (rules.post / 2.0);
            let body = Body::Timber {
                length: post.top,
                width: rules.post,
                height: rules.post,
                cuts: Vec::new(),
            };
            let frame = Frame::new(corner, DVec3::Z, place.along)?;
            let key = format!("landing1/post/{}", post.name);
            places.push(self.add(key, Role::Post, frame, body));
        }
        for beam in landing.beams() {
            let [Some(from), Some(to)] = beam.posts.map(|index| posts.get(index)) else {
                continue;
            };
            let [Some(first), Some(second)] = beam.posts.map(|index| places.get(index)) else {
                continue;
            };
            let along = place.direction((to.at - from.at).normalize_or(DVec2::X), landing.hand);
            let left = DVec3::Z.cross(along);
            let reach = from.at.distance(to.at) - rules.post + 2.0 * rules.housing;
            let begin = place.seen(from.at, under - rules.beam_height, landing.hand)
                + along * (rules.post / 2.0 - rules.housing)
                - left * (rules.beam_width / 2.0);
            let body = Body::Timber {
                length: reach,
                width: rules.beam_width,
                height: rules.beam_height,
                cuts: Vec::new(),
            };
            let key = format!("landing1/beam/{}", beam.name);
            let frame = Frame::new(begin, along, left)?;
            let guest = self.add(key.clone(), Role::LandingBeam, frame, body);
            for (post, host) in [(from, *first), (to, *second)] {
                let key = format!("{key}/{}", post.name);
                self.seat(key, host, guest, SeatKind::Housed);
            }
        }
        // Seen from above, whatever way the stair turns, and the long side first, as on a sheet.
        let side = match landing.hand {
            Hand::Left => 1.0,
            Hand::Right => -1.0,
        };
        let corners = landing.board().into_iter();
        let corners: Vec<DVec2> = corners.map(|c| DVec2::new(c.x, c.y * side)).collect();
        let first = corners.first().copied().unwrap_or_default();
        let low = corners.iter().copied().fold(first, DVec2::min);
        let high = corners.iter().copied().fold(first, DVec2::max);
        let size = high - low;
        let (origin, along, left, outline): (DVec2, DVec3, DVec3, Vec<DVec2>) = if size.x >= size.y
        {
            let outline = corners.iter().map(|corner| *corner - low);
            (low, place.along, place.left, outline.collect())
        } else {
            let turned = corners.iter();
            let turned = turned.map(|corner| DVec2::new(corner.y - low.y, high.x - corner.x));
            let origin = DVec2::new(high.x, low.y);
            (origin, place.left, -place.along, turned.collect())
        };
        let origin = place.middle + place.along * origin.x + place.left * origin.y;
        let frame = Frame::new(origin + DVec3::Z * under, along, left)?;
        let body = Body::Board {
            outline,
            thickness: rules.tread_thickness,
        };
        let board = self.add("landing1/board".to_owned(), Role::Landing, frame, body);
        let begin = [true, false].map(|is_inner| {
            let [_, begin] = landing.ends(is_inner);
            begin
        });
        let mut through = Vec::new();
        for (post, guest) in posts.iter().zip(places) {
            if post.top > under + 1e-6 {
                let key = format!("landing1/board/{}", post.name);
                self.seat(key, board, guest, SeatKind::Housed);
                if rules.strings == Strings::Cut && begin.contains(&post.name) {
                    through.push((post.name, guest));
                }
            }
        }
        self.let_through(next, &through);
        Ok(board)
    }
}
