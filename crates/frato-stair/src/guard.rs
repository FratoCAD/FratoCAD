//! A level railing along the edge of a floor: posts, a handrail over them, a lower rail, and what fills the room between.
//!
//! The line is the edge. Each straight piece of it is a leg. On a leg everything is worked out in one number, the distance
//! from the beginning of the leg along the edge; all timbers of a leg lie over one axis that runs beside the edge.
//! Behaviour and decisions are in `docs/specs/railing.md`.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

use frato_geom::{DVec2, DVec3, Frame, GeomError};
use serde::{Deserialize, Serialize};

use crate::error::plain;
use crate::even::fewest;
use crate::footprint::Footprint;
use crate::output::{Body, Cut};
use crate::plan::{Hand, MAX_COORDINATE};

/// Points nearer than this are one, in mm.
const SAME: f64 = 1.0;
/// A line that turns by less than this runs on, in radians.
const STRAIGHT: f64 = 1.0e-4;
/// A line that turns by more than this comes back beside itself: 150 degrees.
const SHARPEST: f64 = 5.0 / 6.0 * std::f64::consts::PI;
/// The edge of a gate this near to the face of a post lies at it.
const FACE: f64 = 0.5;
/// The least room between the lower rail and the handrail.
const OPEN: f64 = 50.0;
const ROUNDING: f64 = 1.0e-6;
const MAX_POINTS: usize = 200;
const MAX_GATES: usize = 200;
/// So many timbers no railing has.
const MAX_PARTS: usize = 5000;
/// So often a piece is made longer to find the length that works.
const MAX_TRIES: usize = 60;

/// What fills the room under the handrail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Infill {
    #[default]
    Balusters,
    /// Upright boards.
    Boards,
    /// Lying ones.
    Rails,
    None,
}

/// The sizes of a railing, in millimetres.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GuardRules {
    /// From the floor to the upper edge of the handrail.
    pub height: f64,
    /// From the edge to the outer faces of the posts.
    pub inset: f64,
    /// Square.
    pub post: f64,
    /// From middle to middle of two posts at most.
    pub spacing: f64,
    /// So many posts between the ends of each straight piece, however far apart.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub posts: Option<u32>,
    pub rail_width: f64,
    pub rail_thickness: f64,
    /// No piece of a handrail is longer.
    pub longest: f64,
    /// The height of the lower rail; 0 for none.
    pub lower_rail: f64,
    pub lower_width: f64,
    /// From the floor to its underside.
    pub lower_gap: f64,
    pub infill: Infill,
    /// Square.
    pub baluster: f64,
    /// Between balusters and between lying rails at most.
    pub baluster_gap: f64,
    pub board_width: f64,
    pub board_thickness: f64,
    pub board_gap: f64,
    /// Of a lying rail.
    pub bar_height: f64,
    pub bar_width: f64,
}

impl Default for GuardRules {
    fn default() -> Self {
        Self {
            height: 900.0,
            inset: 20.0,
            post: 80.0,
            spacing: 1500.0,
            posts: None,
            rail_width: 80.0,
            rail_thickness: 40.0,
            longest: 13_000.0,
            lower_rail: 60.0,
            lower_width: 40.0,
            lower_gap: 80.0,
            infill: Infill::Balusters,
            baluster: 30.0,
            baluster_gap: 120.0,
            board_width: 120.0,
            board_thickness: 20.0,
            board_gap: 20.0,
            bar_height: 60.0,
            bar_width: 30.0,
        }
    }
}

impl GuardRules {
    /// The width of the widest rail that runs past a post at which the line ends.
    pub fn widest_rail(&self) -> f64 {
        let lower = if self.lower_rail > 0.0 {
            self.lower_width
        } else {
            0.0
        };
        let lying = if self.infill == Infill::Rails {
            self.bar_width
        } else {
            0.0
        };
        self.rail_width.max(lower).max(lying)
    }
}

/// What an open line ends at.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineEnd {
    /// A post of its own.
    #[default]
    Post,
    /// A post that is there already. The rails run beside it on the last `by` millimetres, or end at its face if that is 0.
    Held { by: f64 },
}

/// A railing by its values.
#[derive(Debug, Clone, PartialEq)]
pub struct Guard {
    /// The edge, as [`clean_line`] gives it.
    pub line: Vec<DVec2>,
    pub closed: bool,
    /// The height of the floor.
    pub bottom: f64,
    /// The side of the line on which the railing stands, seen from above the way the line goes.
    pub side: Hand,
    /// Where there is no railing, by two distances along the line. The room between the posts there.
    pub gates: Vec<[f64; 2]>,
    /// Of an open line.
    pub ends: [LineEnd; 2],
    pub rules: GuardRules,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardRole {
    Post,
    Handrail,
    LowerRail,
    Baluster,
    Board,
    Rail,
}

impl GuardRole {
    pub fn name(self) -> &'static str {
        match self {
            Self::Post => "post",
            Self::Handrail => "handrail",
            Self::LowerRail => "lower rail",
            Self::Baluster => "baluster",
            Self::Board => "railing board",
            Self::Rail => "railing rail",
        }
    }

    pub fn german(self) -> &'static str {
        match self {
            Self::Post => "Pfosten",
            Self::Handrail => "Handlauf",
            Self::LowerRail => "Untergurt",
            Self::Baluster => "Geländerstab",
            Self::Board => "Geländerbrett",
            Self::Rail => "Geländerriegel",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GuardPart {
    /// What the part is, not where it lies: `corner2/post`, `leg1/post3`, `leg1/rail1`, `leg1/field2/baluster5`.
    pub key: String,
    pub role: GuardRole,
    /// Its own place, whatever its section: the middle of its section, at its foot or at its beginning. X along the
    /// edge, Z up.
    pub anchor: Frame,
    /// Rails lie along X with Y to the left. Posts, balusters and boards stand along X.
    pub frame: Frame,
    pub body: Body,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GuardMeasures {
    /// Of the edge, without the gates.
    pub length: f64,
    pub posts: usize,
    /// Balusters, boards or lying rails.
    pub infill: usize,
    /// The widest room between two of them or beside a post, in the middle of the railing. None without an infill.
    pub gap: Option<f64>,
    /// The furthest from middle to middle of two posts.
    pub spacing: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GuardOutput {
    pub parts: Vec<GuardPart>,
    pub measures: GuardMeasures,
    pub notes: Vec<GuardNote>,
}

/// What is not as the rules ask. The railing was built all the same.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GuardNote {
    /// Two posts are further apart than a piece of the handrail may be long.
    LongRail { length: f64, longest: f64 },
    /// At a sharp corner the infill is too thick to stand near enough to the post.
    WideGap { gap: f64, widest: f64 },
}

/// A measure that was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum GuardMeasure {
    #[error("the height of the railing")]
    Height,
    #[error("the distance from the edge")]
    Inset,
    #[error("the thickness of the posts")]
    Post,
    #[error("the distance between the posts")]
    Spacing,
    #[error("the width or thickness of the handrail")]
    Handrail,
    #[error("the longest piece of the handrail")]
    Longest,
    #[error("a measure of the lower rail")]
    Lower,
    #[error("the thickness of the balusters")]
    Baluster,
    #[error("the most room between balusters")]
    Gap,
    #[error("a measure of the boards")]
    Board,
    #[error("a measure of the lying rails")]
    Bar,
}

impl GuardMeasure {
    fn german(self) -> &'static str {
        match self {
            Self::Height => "Die Höhe der Umwehrung",
            Self::Inset => "Der Abstand von der Kante",
            Self::Post => "Die Pfostendicke",
            Self::Spacing => "Der Pfostenabstand",
            Self::Handrail => "Die Breite oder Dicke des Handlaufs",
            Self::Longest => "Die größte Länge eines Handlaufs",
            Self::Lower => "Ein Maß des Untergurts",
            Self::Baluster => "Die Dicke der Geländerstäbe",
            Self::Gap => "Der größte Abstand zwischen Geländerstäben",
            Self::Board => "Ein Maß der Bretter",
            Self::Bar => "Ein Maß der liegenden Riegel",
        }
    }
}

/// Why a railing could not be worked out. Nothing is built then. Distances count along the line from its beginning.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum GuardError {
    #[error("a number is infinite or not a number")]
    NotFinite,
    #[error("a place is too far away")]
    TooLarge,
    #[error("the line needs at least two points in different places")]
    Points,
    #[error("a closed line needs at least three corners")]
    Closed,
    #[error("the line has more than {MAX_POINTS} points")]
    ManyPoints,
    #[error(
        "the line crosses itself or comes too near to itself, so that the railing would stand in its own way"
    )]
    Crossing,
    #[error(
        "the line turns too sharply at {at:.0} mm; the two sides of a corner have to be at least 30° apart"
    )]
    Sharp { at: f64 },
    #[error("{measure} is {value} mm, allowed is {low} to {high} mm")]
    Outside {
        measure: GuardMeasure,
        value: f64,
        low: f64,
        high: f64,
    },
    /// Nothing of `high` would stay for what lies between the lower rail and the handrail.
    #[error(
        "the lower rail reaches up to {lower:.0} mm and the handrail begins at {under:.0} mm; at least 50 mm have to lie between them"
    )]
    LowRail { lower: f64, under: f64 },
    #[error(
        "the piece of the line from {from:.0} to {to:.0} mm is too short for the posts at its ends; it needs about {least:.0} mm"
    )]
    Short { from: f64, to: f64, least: f64 },
    /// Too much room for nothing, and too little for a whole baluster beside a slanting post.
    #[error(
        "on the piece of the line from {from:.0} to {to:.0} mm an opening of {open:.0} mm would stay, and beside the slanting post there is no room for a baluster; it needs about {least:.0} mm"
    )]
    Open {
        from: f64,
        to: f64,
        open: f64,
        least: f64,
    },
    #[error("so many posts do not fit between {from:.0} and {to:.0} mm; there is room for {most}")]
    ManyPosts { from: f64, to: f64, most: u32 },
    #[error("a gap needs two distances, the smaller one first, between 0 and {length:.0} mm")]
    Gate { length: f64 },
    #[error(
        "the gap from {from:.0} to {to:.0} mm goes round the corner at {corner:.0} mm; a gap lies on one straight piece"
    )]
    GateAtCorner { from: f64, to: f64, corner: f64 },
    /// Its post would stand in another one.
    #[error(
        "the gap that begins or ends at {at:.0} mm leaves no room for its post; {nearest:.0} mm or {next:.0} mm works"
    )]
    GateNearPost { at: f64, nearest: f64, next: f64 },
    #[error("there would be more than {MAX_PARTS} timbers")]
    TooMany,
    #[error("the railing cannot be worked out with these values")]
    Unsolved,
}

impl From<GeomError> for GuardError {
    fn from(_: GeomError) -> Self {
        Self::Unsolved
    }
}

impl GuardError {
    pub fn german(&self) -> String {
        match self {
            Self::NotFinite => "Eine Zahl ist unendlich oder keine Zahl.".to_owned(),
            Self::TooLarge => "Ein Punkt liegt zu weit weg.".to_owned(),
            Self::Points => {
                "Die Linie braucht mindestens zwei Punkte an verschiedenen Stellen.".to_owned()
            }
            Self::Closed => "Eine geschlossene Linie braucht mindestens drei Ecken.".to_owned(),
            Self::ManyPoints => format!("Die Linie hat mehr als {MAX_POINTS} Punkte."),
            Self::Crossing => "Die Linie kreuzt sich oder kommt sich selbst zu nahe, die Umwehrung stünde sich im Weg.".to_owned(),
            Self::Sharp { at } => format!(
                "Die Linie knickt bei {at:.0} mm zu spitz ab: Zwischen beiden Seiten einer Ecke müssen mindestens 30° liegen."
            ),
            Self::Outside {
                measure,
                value,
                low,
                high,
            } => {
                let (value, low, high) = (plain(*value), plain(*low), plain(*high));
                let measure = measure.german();
                format!("{measure} ist {value} mm; erlaubt ist von {low} bis {high} mm.")
            }
            Self::LowRail { lower, under } => format!(
                "Der Untergurt reicht bis {lower:.0} mm hinauf, und der Handlauf beginnt bei {under:.0} mm; dazwischen müssen mindestens 50 mm bleiben."
            ),
            Self::Short { from, to, least } => format!(
                "Das Stück der Linie von {from:.0} bis {to:.0} mm ist zu kurz für die Pfosten an seinen Enden, nötig sind etwa {least:.0} mm."
            ),
            Self::Open {
                from,
                to,
                open,
                least,
            } => format!(
                "Auf dem Stück der Linie von {from:.0} bis {to:.0} mm bliebe eine Öffnung von {open:.0} mm, und neben dem schrägen Pfosten ist kein Platz für einen Stab; nötig sind etwa {least:.0} mm."
            ),
            Self::ManyPosts { from, to, most } => format!(
                "So viele Pfosten passen zwischen {from:.0} und {to:.0} mm nicht; Platz ist für {most}."
            ),
            Self::Gate { length } => format!(
                "Eine Lücke braucht zwei Abstände, den kleineren zuerst, zwischen 0 und {length:.0} mm."
            ),
            Self::GateAtCorner { from, to, corner } => format!(
                "Die Lücke von {from:.0} bis {to:.0} mm geht um die Ecke bei {corner:.0} mm; eine Lücke liegt auf einem geraden Stück."
            ),
            Self::GateNearPost { at, nearest, next } => format!(
                "Neben der Lücke ist bei {at:.0} mm kein Platz für ihren Pfosten; {nearest:.0} mm oder {next:.0} mm geht."
            ),
            Self::TooMany => format!("Das wären mehr als {MAX_PARTS} Hölzer."),
            Self::Unsolved => {
                "Mit diesen Werten lässt sich die Umwehrung nicht berechnen.".to_owned()
            }
        }
    }
}

impl GuardError {
    /// Where the piece that is too short begins, and how long it has to be.
    fn too_short(&self) -> Option<(f64, f64)> {
        match self {
            Self::Short { from, least, .. } | Self::Open { from, least, .. } => {
                Some((*from, *least))
            }
            _ => None,
        }
    }

    fn with_least(mut self, length: f64) -> Self {
        if let Self::Short { least, .. } | Self::Open { least, .. } = &mut self {
            *least = length;
        }
        self
    }
}

type Result<T> = std::result::Result<T, GuardError>;

/// How far the line turns from one way to the other, to the left positive.
fn turn(from: DVec2, to: DVec2) -> f64 {
    from.perp_dot(to).atan2(from.dot(to))
}

/// The line without points that are there twice and without those on a straight piece. One that ends where it begins is closed.
pub fn clean_line(points: &[DVec2], closed: bool) -> Result<(Vec<DVec2>, bool)> {
    if points.len() > MAX_POINTS + 1 {
        return Err(GuardError::ManyPoints);
    }
    if !points.iter().all(|point| point.is_finite()) {
        return Err(GuardError::NotFinite);
    }
    if points
        .iter()
        .any(|p| p.abs().max_element() > MAX_COORDINATE)
    {
        return Err(GuardError::TooLarge);
    }
    let mut line: Vec<DVec2> = points.to_vec();
    line.dedup_by(|next, last| next.distance(*last) < SAME);
    let ends = line.first().zip(line.last());
    let is_ring = line.len() > 1 && ends.is_some_and(|(a, b)| a.distance(*b) < SAME);
    if is_ring {
        line.pop();
    }
    let closed = closed || is_ring;
    let runs_on =
        |before: DVec2, at: DVec2, after: DVec2| turn(at - before, after - at).abs() < STRAIGHT;
    let mut clean: Vec<DVec2> = Vec::with_capacity(line.len());
    for point in line {
        while let [.., before, at] = clean.as_slice()
            && runs_on(*before, *at, point)
        {
            clean.pop();
        }
        clean.push(point);
    }
    if closed {
        while let [first, .., before, last] = clean.as_slice()
            && runs_on(*before, *last, *first)
        {
            clean.pop();
        }
        while let [first, second, .., last] = clean.as_slice()
            && runs_on(*last, *first, *second)
        {
            clean.remove(0);
        }
    }
    match clean.len() {
        0 | 1 => Err(GuardError::Points),
        2 if closed => Err(GuardError::Closed),
        _ => Ok((clean, closed)),
    }
}

/// The side to which the line bends: the inside of a closed one. A straight line has the railing on its left.
pub fn inner_hand(line: &[DVec2], closed: bool) -> Hand {
    let ways: Vec<DVec2> = ways(line, closed).collect();
    let next = ways.iter().skip(1).chain(ways.first().filter(|_| closed));
    let bend: f64 = ways.iter().zip(next).map(|(a, b)| turn(*a, *b)).sum();
    if bend < -STRAIGHT {
        Hand::Right
    } else {
        Hand::Left
    }
}

/// From each point to the next.
fn ways(line: &[DVec2], closed: bool) -> impl Iterator<Item = DVec2> {
    let next = line.iter().skip(1).chain(line.first().filter(|_| closed));
    line.iter().zip(next).map(|(from, to)| *to - *from)
}

/// Where a timber ends, seen from the middle of a post into the field: `at`, and `slope` more for each millimetre to the
/// left.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Sight {
    at: f64,
    slope: f64,
}

impl Sight {
    const fn square(at: f64) -> Self {
        Self { at, slope: 0.0 }
    }

    fn over(self, left: f64) -> f64 {
        self.at + self.slope * left
    }
}

/// The end of a timber of this half width that keeps behind all of these.
struct Trimmed {
    /// Where its longest and its shortest edge end.
    long: f64,
    short: f64,
    /// The planes it is sawn by, unless its blank ends there.
    cuts: Vec<Sight>,
}

fn trimmed(sights: &[Sight], half: f64) -> Trimmed {
    let end = |left: f64| {
        let ends = sights.iter().map(|sight| sight.over(left));
        ends.fold(f64::NEG_INFINITY, f64::max)
    };
    let mut places = vec![-half, half];
    for (n, one) in sights.iter().enumerate() {
        for other in sights.iter().skip(n + 1) {
            let left = (other.at - one.at) / (one.slope - other.slope);
            if left.abs() < half {
                places.push(left);
            }
        }
    }
    let ends = places.iter().map(|left| end(*left));
    let long = ends.clone().fold(f64::INFINITY, f64::min);
    let short = ends.fold(f64::NEG_INFINITY, f64::max);
    let is_seen = |sight: &&Sight| {
        let mut places = places.iter();
        let counts = places.any(|left| {
            let own = sight.over(*left);
            own > long + ROUNDING && own > end(*left) - ROUNDING
        });
        counts && sight.slope.abs() > ROUNDING
    };
    // Where two planes meet at an edge of the timber, one of them is enough.
    let mut cuts: Vec<Sight> = sights.iter().filter(is_seen).copied().collect();
    cuts.dedup();
    Trimmed { long, short, cuts }
}

/// A post on a leg, or what stands for one at its ends.
#[derive(Debug, Clone)]
struct Station {
    /// Along the edge.
    middle: f64,
    /// How far it reaches along the edge to both sides.
    half: f64,
    /// Where the rails and what is between them end at it.
    faces: Vec<Sight>,
    /// Where the lower rail ends, if it goes on beside the post.
    beside: Option<Sight>,
    /// Where the handrail ends at it.
    top: Sight,
}

impl Station {
    /// A post with a face square to the leg.
    fn square(middle: f64, half: f64) -> Self {
        Self {
            middle,
            half,
            faces: vec![Sight::square(half)],
            beside: None,
            top: Sight::square(-half),
        }
    }

    fn begin(&self) -> f64 {
        self.middle - self.half
    }

    fn end(&self) -> f64 {
        self.middle + self.half
    }

    fn rails(&self) -> &[Sight] {
        self.beside
            .as_ref()
            .map_or(&self.faces, std::slice::from_ref)
    }
}

/// A post at a corner of the line.
#[derive(Debug, Clone, Copy)]
struct Corner {
    /// Of its middle, seen from above.
    middle: DVec2,
    turn: f64,
    /// The way one of its faces looks.
    way: DVec2,
}

/// A straight piece of the line.
#[derive(Debug, Clone)]
struct Leg {
    from: DVec2,
    way: DVec2,
    length: f64,
    /// Of the line before it.
    before: f64,
    first: Station,
    last: Station,
    /// Which of its ends are corners.
    corners: [bool; 2],
    /// Which are posts of the line's own that stand at its end.
    own: [bool; 2],
}

/// What a post is there for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Standing {
    First,
    Last,
    /// On the left (`true`) or the right of this gate.
    Gate(usize, bool),
}

/// Posts that a handrail joins, or one that stands alone.
type Run = Vec<(Station, Standing)>;

impl Guard {
    /// Works out all timbers.
    pub fn build(&self) -> Result<GuardOutput> {
        self.timbers().map_err(|error| self.with_shortest(error))
    }

    /// Of a piece that is too short, the shortest longer one that works. Each refusal names a length that is needed at least, so
    /// the first one that is not refused is it. In a closed line other pieces would change with it, and there it is what the
    /// first refusal says.
    fn with_shortest(&self, error: GuardError) -> GuardError {
        let Some((from, mut least)) = error.too_short() else {
            return error;
        };
        let Ok((line, false)) = clean_line(&self.line, self.closed) else {
            return error;
        };
        let mut longer = Self {
            line,
            ..self.clone()
        };
        for _ in 0..MAX_TRIES {
            longer.lengthen(from, least);
            match longer.timbers().map_err(|error| error.too_short()) {
                Err(Some((at, more))) if (at - from).abs() < SAME => least = more.max(least + 1.0),
                // It works, or something else is in the way.
                _ => return error.with_least(least),
            }
        }
        // What stands in the way stays there however long the piece is, as beside a gate.
        GuardError::Crossing
    }

    /// Gives the piece that begins so far along the line another length. What follows moves along.
    fn lengthen(&mut self, from: f64, length: f64) {
        let mut before = 0.0;
        let ways: Vec<DVec2> = ways(&self.line, false).collect();
        for (number, way) in ways.iter().enumerate() {
            let own = way.length();
            if (before - from).abs() >= SAME {
                before += own;
                continue;
            }
            let by = length - own;
            for point in self.line.iter_mut().skip(number + 1) {
                *point += way.normalize_or_zero() * by;
            }
            for place in self.gates.iter_mut().flatten() {
                if *place > before + own - FACE {
                    *place += by;
                }
            }
            return;
        }
    }

    fn timbers(&self) -> Result<GuardOutput> {
        let rules = &self.rules;
        self.check()?;
        let (line, closed) = clean_line(&self.line, self.closed)?;
        let (corners, legs) = self.legs(&line, closed)?;
        self.keep_clear(&legs, closed)?;
        let total: f64 = legs.iter().map(|leg| leg.length).sum();
        let gates = self.gates(&legs, total)?;
        let mut runs: Vec<Vec<Run>> = Vec::with_capacity(legs.len());
        for (number, leg) in legs.iter().enumerate() {
            let own = gates.iter().enumerate();
            let own = own.filter(|(_, (leg, _))| *leg == number);
            let own: Vec<(usize, [f64; 2])> = own.map(|(at, (_, gate))| (at, *gate)).collect();
            runs.push(self.runs(leg, &own)?);
        }
        let under = rules.height - rules.rail_thickness;
        let mut work = Work {
            guard: self,
            parts: Vec::new(),
            posts: 0,
            infill: 0,
            gap: None,
            spacing: 0.0,
            notes: Vec::new(),
        };
        // Whether a handrail lies on the post at the beginning and at the end of each leg.
        let covers = |runs: &Vec<Run>| {
            let first = runs.first().filter(|run| run.len() > 1);
            let last = runs.last().filter(|run| run.len() > 1);
            let is_first = |run: &Run| run.first().is_some_and(|own| own.1 == Standing::First);
            let is_last = |run: &Run| run.last().is_some_and(|own| own.1 == Standing::Last);
            [first.is_some_and(is_first), last.is_some_and(is_last)]
        };
        let covered: Vec<[bool; 2]> = runs.iter().map(covers).collect();
        let count = legs.len();
        let before = |number: usize| (number + count - 1) % count;
        // Where the post of each corner is in the list.
        let mut posts: Vec<Option<usize>> = Vec::with_capacity(count);
        for (number, corner) in corners.iter().enumerate() {
            let Some(corner) = corner else {
                posts.push(None);
                continue;
            };
            let is_covered = covered.get(number).is_some_and(|own| own[0])
                || covered.get(before(number)).is_some_and(|own| own[1]);
            let top = if is_covered { under } else { rules.height };
            let along = legs.get(number).map_or(DVec2::X, |leg| leg.way);
            let key = format!("corner{}/post", number + 1);
            work.post(key, along, corner.middle, corner.way, top)?;
            posts.push(work.parts.len().checked_sub(1));
        }
        let mut own_parts = Vec::with_capacity(count);
        for (number, (leg, runs)) in legs.iter().zip(&runs).enumerate() {
            let own = covered.get(number).copied().unwrap_or_default();
            let next = covered.get((number + 1) % count).copied();
            let last = covered.get(before(number)).copied();
            // Without a handrail on the other side of a corner there is no mitre.
            let mitres = [
                own[0] && last.is_some_and(|last| last[1]),
                own[1] && next.is_some_and(|next| next[0]),
            ];
            let begin = work.parts.len();
            work.leg(number + 1, leg, runs, mitres)?;
            own_parts.push(begin..work.parts.len());
        }
        for (number, corner) in corners.iter().enumerate() {
            let Some(corner) = corner else { continue };
            let last = before(number);
            // With the post at the other end of each.
            let of = |leg: usize, far: usize| -> Vec<Footprint> {
                let own = own_parts.get(leg).cloned().unwrap_or_default();
                let own = work.parts.get(own).unwrap_or_default().iter();
                let far = posts.get(far).copied().flatten();
                let far = far.and_then(|far| work.parts.get(far));
                own.chain(far).filter_map(Footprint::of).collect()
            };
            if let (Some(one), Some(other)) = (legs.get(last), legs.get(number)) {
                let sides = [of(last, last), of(number, (number + 1) % count)];
                keep_apart(corner, [one, other], &sides)?;
            }
        }
        let open: f64 = self.gates.iter().map(|[from, to]| to - from).sum();
        Ok(GuardOutput {
            parts: work.parts,
            measures: GuardMeasures {
                length: total - open,
                posts: work.posts,
                infill: work.infill,
                gap: work.gap,
                spacing: work.spacing,
            },
            notes: work.notes,
        })
    }

    fn check(&self) -> Result<()> {
        use GuardMeasure as M;
        if !self.bottom.is_finite() {
            return Err(GuardError::NotFinite);
        }
        if self.bottom.abs() > MAX_COORDINATE {
            return Err(GuardError::TooLarge);
        }
        if self.line.len() > MAX_POINTS + 1 {
            return Err(GuardError::ManyPoints);
        }
        let rules = &self.rules;
        let mut all = vec![
            (rules.height, 200.0, 2000.0, M::Height),
            (rules.inset, -1000.0, 5000.0, M::Inset),
            (rules.post, 20.0, 400.0, M::Post),
            (rules.spacing, 200.0, 10_000.0, M::Spacing),
            (rules.rail_width, 20.0, 400.0, M::Handrail),
            (rules.rail_thickness, 10.0, 200.0, M::Handrail),
            (rules.longest, 500.0, 50_000.0, M::Longest),
        ];
        if rules.lower_rail != 0.0 {
            all.push((rules.lower_rail, 10.0, 400.0, M::Lower));
            all.push((rules.lower_width, 10.0, rules.post, M::Lower));
            all.push((rules.lower_gap, 0.0, 1000.0, M::Lower));
        }
        match rules.infill {
            Infill::Balusters => {
                all.push((rules.baluster, 10.0, rules.post, M::Baluster));
                all.push((rules.baluster_gap, 20.0, 2000.0, M::Gap));
            }
            Infill::Boards => {
                all.push((rules.board_width, 30.0, 1000.0, M::Board));
                all.push((rules.board_thickness, 5.0, rules.post, M::Board));
                all.push((rules.board_gap, 1.0, 1000.0, M::Board));
            }
            Infill::Rails => {
                all.push((rules.bar_height, 10.0, 400.0, M::Bar));
                all.push((rules.bar_width, 5.0, rules.post, M::Bar));
                all.push((rules.baluster_gap, 20.0, 2000.0, M::Gap));
            }
            Infill::None => {}
        }
        // A value that is no number is in no range.
        let is_out = |(value, low, high, _): &(f64, f64, f64, M)| !(low..=high).contains(&value);
        if let Some((value, low, high, measure)) = all.into_iter().find(is_out) {
            return Err(GuardError::Outside {
                measure,
                value,
                low,
                high,
            });
        }
        let (lower, under) = (self.lower_edge(), rules.height - rules.rail_thickness);
        if lower + OPEN > under {
            return Err(GuardError::LowRail { lower, under });
        }
        let held = self.ends.iter().all(|end| match end {
            LineEnd::Post => true,
            LineEnd::Held { by } => (0.0..=2000.0).contains(by),
        });
        if held {
            Ok(())
        } else {
            Err(GuardError::Unsolved)
        }
    }

    /// The upper edge of the lower rail over the floor, or the floor.
    fn lower_edge(&self) -> f64 {
        if self.rules.lower_rail > 0.0 {
            self.rules.lower_gap + self.rules.lower_rail
        } else {
            0.0
        }
    }

    /// How far the axis of the railing lies to the left of the edge.
    fn aside(&self) -> f64 {
        let away = self.rules.inset + self.rules.post / 2.0;
        match self.side {
            Hand::Left => away,
            Hand::Right => -away,
        }
    }

    /// The place of a part, so high over the floor.
    fn frame(&self, place: DVec2, way: DVec2, up: f64) -> Result<Frame> {
        let left = way.perp().extend(0.0);
        Ok(Frame::new(
            place.extend(self.bottom + up),
            way.extend(0.0),
            left,
        )?)
    }

    /// The straight pieces with what stands at their ends, and the corner at the beginning of each.
    fn legs(&self, line: &[DVec2], closed: bool) -> Result<(Vec<Option<Corner>>, Vec<Leg>)> {
        let half = self.rules.post / 2.0;
        let aside = self.aside();
        let ways: Vec<DVec2> = ways(line, closed).collect();
        let lengths: Vec<f64> = ways.iter().map(|way| way.length()).collect();
        let ways: Vec<DVec2> = ways.iter().map(|way| way.normalize_or(DVec2::X)).collect();
        let count = ways.len();
        let mut corners: Vec<Option<Corner>> = Vec::with_capacity(count);
        let mut before = 0.0;
        for (number, (way, length)) in ways.iter().zip(&lengths).enumerate() {
            let last = match number.checked_sub(1) {
                Some(last) => ways.get(last),
                None => ways.last().filter(|_| closed),
            };
            let place = line.get(number).copied().unwrap_or_default();
            let corner = last.map(|last| {
                let turn = turn(*last, *way);
                if turn.abs() > SHARPEST + ROUNDING {
                    return Err(GuardError::Sharp { at: before });
                }
                let along = -aside * (turn / 2.0).tan();
                let middle = place - *way * along + way.perp() * aside;
                let mean = DVec2::from_angle(-turn / 2.0).rotate(*way);
                // A post stands square to both sides of a right angle, and askew by the same angle to those of another.
                let is_far = turn.abs() > FRAC_PI_4 + ROUNDING;
                let askew = DVec2::from_angle(if is_far { FRAC_PI_4 } else { 0.0 });
                Ok(Corner {
                    middle,
                    turn,
                    way: askew.rotate(mean),
                })
            });
            corners.push(corner.transpose()?);
            before += length;
        }
        let at_corner = |corner: &Corner, is_first: bool| {
            // How the post stands to the leg: at most 45 degrees to either side.
            let half_turn = if is_first {
                -corner.turn / 2.0
            } else {
                corner.turn / 2.0
            };
            let is_far = corner.turn.abs() > FRAC_PI_4 + ROUNDING;
            let angle = half_turn + if is_far { FRAC_PI_4 } else { 0.0 };
            let angle = angle - (angle / FRAC_PI_2).round() * FRAC_PI_2;
            let angle = if angle.abs() < ROUNDING { 0.0 } else { angle };
            let slope = if is_first { -angle.tan() } else { angle.tan() };
            let mitre = Sight {
                at: 0.0,
                slope: (corner.turn / 2.0).tan(),
            };
            let half = half * (angle.cos().abs() + angle.sin().abs());
            let face = Sight {
                at: self.rules.post / 2.0 / angle.cos(),
                slope,
            };
            (half, vec![face, mitre], mitre)
        };
        let mut legs = Vec::with_capacity(count);
        let mut before = 0.0;
        for (number, (way, length)) in ways.iter().zip(&lengths).enumerate() {
            let own = corners.get(number).and_then(Option::as_ref);
            let next = match corners.get(number + 1) {
                Some(next) => next.as_ref(),
                None => corners.first().and_then(Option::as_ref),
            };
            let station = |corner: Option<&Corner>, end: LineEnd, is_first: bool| {
                let from_end = |inwards: f64| {
                    if is_first { inwards } else { length - inwards }
                };
                let Some(corner) = corner else {
                    return match end {
                        LineEnd::Post => Station::square(from_end(half), half),
                        LineEnd::Held { by } => Station {
                            beside: Some(Sight::square(-by / 2.0)),
                            ..Station::square(from_end(by / 2.0), by / 2.0)
                        },
                    };
                };
                let inwards = aside * (corner.turn / 2.0).tan();
                let (half, faces, top) = at_corner(corner, is_first);
                Station {
                    middle: from_end(inwards),
                    half,
                    faces,
                    beside: None,
                    top,
                }
            };
            legs.push(Leg {
                from: line.get(number).copied().unwrap_or_default(),
                way: *way,
                length: *length,
                before,
                first: station(own, self.ends[0], true),
                last: station(next, self.ends[1], false),
                corners: [own.is_some(), next.is_some()],
                own: [
                    own.is_none() && self.ends[0] == LineEnd::Post,
                    next.is_none() && self.ends[1] == LineEnd::Post,
                ],
            });
            before += length;
        }
        for leg in &legs {
            let room = leg.last.begin() - leg.first.end();
            if room < -ROUNDING {
                return Err(GuardError::Short {
                    from: leg.before,
                    to: leg.before + leg.length,
                    least: (leg.length - room).ceil(),
                });
            }
        }
        Ok((corners, legs))
    }

    /// Refuses a line that crosses itself, or comes back so near that timbers would stand in each other.
    fn keep_clear(&self, legs: &[Leg], closed: bool) -> Result<()> {
        let aside = self.aside();
        let wide = (self.rules.post * std::f64::consts::SQRT_2).max(self.rules.rail_width);
        let axis = |leg: &Leg| {
            let at = |along: f64| leg.from + leg.way * along + leg.way.perp() * aside;
            [at(leg.first.middle), at(leg.last.middle)]
        };
        let edge = |leg: &Leg| [leg.from, leg.from + leg.way * leg.length];
        for (n, one) in legs.iter().enumerate() {
            for (m, other) in legs.iter().enumerate().skip(n + 2) {
                if closed && n == 0 && m + 1 == legs.len() {
                    continue;
                }
                if apart(axis(one), axis(other)) < wide - ROUNDING
                    || apart(edge(one), edge(other)) <= SAME
                {
                    return Err(GuardError::Crossing);
                }
            }
        }
        Ok(())
    }

    /// The gates in their order, each with its leg and its place on it.
    fn gates(&self, legs: &[Leg], total: f64) -> Result<Vec<(usize, [f64; 2])>> {
        if self.gates.len() > MAX_GATES {
            return Err(GuardError::TooMany);
        }
        let mut gates = self.gates.clone();
        gates.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut found = Vec::with_capacity(gates.len());
        let mut last = 0.0;
        for [from, to] in gates {
            // A value that is no number is in no order.
            let is_right = from >= last - ROUNDING && to > from && to <= total + ROUNDING;
            if !is_right {
                return Err(GuardError::Gate { length: total });
            }
            last = to;
            let mut legs = legs.iter().enumerate();
            let ends = |leg: &Leg| leg.before + leg.length;
            let Some((number, leg)) = legs.find(|(_, leg)| from < ends(leg) - ROUNDING) else {
                return Err(GuardError::Gate { length: total });
            };
            if to > ends(leg) + ROUNDING {
                let corner = ends(leg);
                return Err(GuardError::GateAtCorner { from, to, corner });
            }
            found.push((number, [from - leg.before, to - leg.before]));
        }
        Ok(found)
    }

    /// The posts at the ends of what is left of a leg between its gates.
    fn runs(&self, leg: &Leg, gates: &[(usize, [f64; 2])]) -> Result<Vec<Run>> {
        let thick = self.rules.post;
        let near = |at: f64, nearest: f64, next: f64| GuardError::GateNearPost {
            at: leg.before + at,
            nearest: leg.before + nearest,
            next: leg.before + next,
        };
        let mut runs = Vec::with_capacity(gates.len() + 1);
        // What stands at the beginning of the run, and none where the line itself begins with a gate.
        let mut begin = Some((leg.first.clone(), Standing::First));
        let mut open_from = 0.0;
        for (number, [from, to]) in gates.iter().copied() {
            if let Some((station, standing)) = begin {
                let is_alone = (from - station.end()).abs() <= FACE;
                let post = Station::square(from - thick / 2.0, thick / 2.0);
                if standing == Standing::First && leg.own[0] && from <= FACE {
                    // Nothing before it.
                } else if is_alone {
                    runs.push(vec![(station, standing)]);
                } else if post.begin() < station.end() - ROUNDING {
                    return Err(near(from, station.end(), station.end() + thick));
                } else {
                    runs.push(vec![
                        (station, standing),
                        (post, Standing::Gate(number, true)),
                    ]);
                }
            } else if (from - open_from - thick).abs() <= FACE {
                // One post between two gates.
                let post = Station::square((from + open_from) / 2.0, thick / 2.0);
                runs.push(vec![(post, Standing::Gate(number, true))]);
            } else {
                let first = Station::square(open_from + thick / 2.0, thick / 2.0);
                let post = Station::square(from - thick / 2.0, thick / 2.0);
                if post.begin() < first.end() - ROUNDING {
                    return Err(near(from, open_from + thick, open_from + 2.0 * thick));
                }
                let before = number.saturating_sub(1);
                runs.push(vec![
                    (first, Standing::Gate(before, false)),
                    (post, Standing::Gate(number, true)),
                ]);
            }
            begin = None;
            open_from = to;
        }
        let last = (leg.last.clone(), Standing::Last);
        match (begin, gates.last()) {
            (Some(begin), _) => runs.push(vec![begin, last]),
            (None, None) => {}
            (None, Some((number, [_, to]))) => {
                let post = Station::square(to + thick / 2.0, thick / 2.0);
                if leg.own[1] && leg.length - to <= FACE {
                    // Nothing behind it.
                } else if (leg.last.begin() - to).abs() <= FACE {
                    runs.push(vec![last]);
                } else if post.end() > leg.last.begin() + ROUNDING {
                    let face = leg.last.begin();
                    return Err(near(*to, face, face - thick));
                } else {
                    runs.push(vec![(post, Standing::Gate(*number, false)), last]);
                }
            }
        }
        Ok(runs)
    }
}

/// Refuses two sides of a corner whose timbers stand in each other. Each keeps to its half, but what stands on a short side can
/// reach over the mitre.
fn keep_apart(corner: &Corner, legs: [&Leg; 2], sides: &[Vec<Footprint>; 2]) -> Result<()> {
    let [one, other] = legs;
    let [first, second] = sides;
    // The way through the corner, square to the mitre.
    let mean = (one.way + other.way).normalize_or(one.way);
    for (leg, own, others, out) in [(one, first, second, -1.0), (other, second, first, 1.0)] {
        let strays = own
            .iter()
            .filter(|own| own.beyond(corner.middle, -mean * out) > ROUNDING);
        let ways = strays.flat_map(|own| {
            let others = others.iter();
            others.filter_map(|other| own.way_out(other, leg.way * out))
        });
        let by = ways.fold(0.0, f64::max);
        if by > 0.0 {
            return Err(GuardError::Short {
                from: leg.before,
                to: leg.before + leg.length,
                least: (leg.length + by).ceil(),
            });
        }
    }
    Ok(())
}

/// The least distance between two straight lines; 0 if they cross.
fn apart([a, b]: [DVec2; 2], [c, d]: [DVec2; 2]) -> f64 {
    let side = |from: DVec2, to: DVec2, point: DVec2| (to - from).perp_dot(point - from);
    let crosses = side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0;
    if crosses {
        return 0.0;
    }
    let to_line = |point: DVec2, from: DVec2, to: DVec2| {
        let way = to - from;
        let along = (point - from).dot(way) / way.length_squared().max(ROUNDING);
        point.distance(from + way * along.clamp(0.0, 1.0))
    };
    [
        to_line(a, c, d),
        to_line(b, c, d),
        to_line(c, a, b),
        to_line(d, a, b),
    ]
    .into_iter()
    .fold(f64::INFINITY, f64::min)
}

/// A rail along a leg.
struct Rail<'a> {
    key: String,
    role: GuardRole,
    /// The middles of the posts at its ends, and how it ends at them.
    from: (f64, &'a [Sight]),
    to: (f64, &'a [Sight]),
    /// The underside over the floor.
    low: f64,
    width: f64,
    thickness: f64,
}

/// What was laid so far.
struct Work<'a> {
    guard: &'a Guard,
    parts: Vec<GuardPart>,
    posts: usize,
    infill: usize,
    gap: Option<f64>,
    spacing: f64,
    notes: Vec<GuardNote>,
}

impl Work<'_> {
    fn add(&mut self, part: GuardPart) -> Result<()> {
        if self.parts.len() >= MAX_PARTS {
            return Err(GuardError::TooMany);
        }
        self.parts.push(part);
        Ok(())
    }

    /// Something that stands: its middle in plan, the way its width runs, its feet and its top over the floor.
    fn upright(
        &mut self,
        (key, role): (String, GuardRole),
        along: DVec2,
        (middle, way): (DVec2, DVec2),
        [low, high]: [f64; 2],
        [width, thickness]: [f64; 2],
    ) -> Result<()> {
        let corner = middle - way * (width / 2.0) - way.perp() * (thickness / 2.0);
        let corner = corner.extend(self.guard.bottom + low);
        let frame = Frame::new(corner, DVec3::Z, way.extend(0.0))?;
        let anchor = self.guard.frame(middle, along, low)?;
        self.add(GuardPart {
            key,
            role,
            anchor,
            frame,
            body: Body::Timber {
                length: high - low,
                width,
                height: thickness,
                cuts: Vec::new(),
            },
        })
    }

    fn post(
        &mut self,
        key: String,
        along: DVec2,
        middle: DVec2,
        way: DVec2,
        top: f64,
    ) -> Result<()> {
        let thick = self.guard.rules.post;
        self.posts += 1;
        let place = (middle, way);
        self.upright((key, GuardRole::Post), along, place, [0.0, top], [thick; 2])
    }

    fn rail(&mut self, leg: &Leg, rail: Rail<'_>) -> Result<()> {
        let half = rail.width / 2.0;
        let (from, to) = (trimmed(rail.from.1, half), trimmed(rail.to.1, half));
        let (begin, end) = (rail.from.0 + from.long, rail.to.0 - to.long);
        if rail.to.0 - to.short - rail.from.0 - from.short < 1.0 {
            return Err(GuardError::Short {
                from: leg.before,
                to: leg.before + leg.length,
                least: (leg.length + from.short + to.short - (rail.to.0 - rail.from.0)).ceil(),
            });
        }
        let mut cuts = Vec::new();
        let starts = ["start", "start_mitre"].into_iter().zip(&from.cuts);
        for (key, sight) in starts {
            cuts.push(Cut {
                key,
                point: DVec3::new(rail.from.0 + sight.at - begin, half, 0.0),
                normal: DVec3::new(-1.0, sight.slope, 0.0).normalize_or(DVec3::NEG_X),
            });
        }
        for (key, sight) in ["end", "end_mitre"].into_iter().zip(&to.cuts) {
            cuts.push(Cut {
                key,
                point: DVec3::new(rail.to.0 - sight.at - begin, half, 0.0),
                normal: DVec3::new(1.0, sight.slope, 0.0).normalize_or(DVec3::X),
            });
        }
        let left = leg.way.perp();
        let axis = leg.from + leg.way * begin + left * self.guard.aside();
        let anchor = self
            .guard
            .frame(axis, leg.way, rail.low + rail.thickness / 2.0)?;
        let corner = axis - left * half;
        let corner = corner.extend(self.guard.bottom + rail.low);
        self.add(GuardPart {
            key: rail.key,
            role: rail.role,
            anchor,
            frame: Frame::new(corner, leg.way.extend(0.0), left.extend(0.0))?,
            body: Body::Timber {
                length: end - begin,
                width: rail.width,
                height: rail.thickness,
                cuts,
            },
        })
    }

    fn leg(&mut self, number: usize, leg: &Leg, runs: &[Run], mitres: [bool; 2]) -> Result<()> {
        let guard = self.guard;
        let rules = &guard.rules;
        let under = rules.height - rules.rail_thickness;
        let axis = |along: f64| leg.from + leg.way * along + leg.way.perp() * guard.aside();
        let (mut posts, mut rails, mut fields) = (0, 0, 0);
        for run in runs {
            let is_alone = run.len() == 1;
            for (station, standing) in run {
                let is_corner = match standing {
                    Standing::First => leg.corners[0],
                    Standing::Last => leg.corners[1],
                    Standing::Gate(..) => false,
                };
                let is_held = match standing {
                    Standing::First => !leg.own[0],
                    Standing::Last => !leg.own[1],
                    Standing::Gate(..) => false,
                };
                // Posts at corners stand already, and others were there before.
                if is_corner || is_held {
                    continue;
                }
                let key = match standing {
                    Standing::First => "first/post".to_owned(),
                    Standing::Last => "last/post".to_owned(),
                    Standing::Gate(gate, true) => format!("gate{}/post1", gate + 1),
                    Standing::Gate(gate, false) => format!("gate{}/post2", gate + 1),
                };
                let top = if is_alone { rules.height } else { under };
                self.post(key, leg.way, axis(station.middle), leg.way, top)?;
            }
            let [(first, begins), (last, ends)] = run.as_slice() else {
                continue;
            };
            let between = self.between(leg, first, last)?;
            for station in &between {
                posts += 1;
                let key = format!("leg{number}/post{posts}");
                self.post(key, leg.way, axis(station.middle), leg.way, under)?;
            }
            // The handrail runs over the posts between and is joined over one of them if it gets too long.
            let top = |station: &Station, is_mitred: bool, is_corner: bool| {
                if is_mitred || !is_corner {
                    station.top
                } else {
                    Sight::square(-station.half)
                }
            };
            let is_first = *begins == Standing::First;
            let is_last = *ends == Standing::Last;
            let start = [top(
                first,
                is_first && mitres[0],
                is_first && leg.corners[0],
            )];
            let end = [top(last, is_last && mitres[1], is_last && leg.corners[1])];
            let half = rules.rail_width / 2.0;
            let mut from = (first.middle, start.as_slice());
            let mut begin = first.middle + trimmed(&start, half).long;
            let finish = last.middle - trimmed(&end, half).long;
            let butt: &[Sight] = &[Sight::square(0.0)];
            loop {
                let to = if finish - begin <= rules.longest + ROUNDING {
                    None
                } else {
                    let ahead = between.iter().map(|station| station.middle);
                    let mut ahead = ahead.filter(|at| *at > begin + ROUNDING);
                    let next = ahead.clone().next();
                    let within = ahead.rfind(|at| *at - begin <= rules.longest + ROUNDING);
                    within.or(next)
                };
                let length = to.unwrap_or(finish) - begin;
                if length > rules.longest + ROUNDING {
                    let longest = rules.longest;
                    self.notes.push(GuardNote::LongRail { length, longest });
                }
                rails += 1;
                let rail = Rail {
                    key: format!("leg{number}/rail{rails}"),
                    role: GuardRole::Handrail,
                    from,
                    to: to.map_or((last.middle, end.as_slice()), |at| (at, butt)),
                    low: under,
                    width: rules.rail_width,
                    thickness: rules.rail_thickness,
                };
                self.rail(leg, rail)?;
                let Some(at) = to else { break };
                (from, begin) = ((at, butt), at);
            }
            let stations = std::iter::once(first).chain(&between);
            let next = between.iter().chain([last]);
            for (one, other) in stations.zip(next) {
                fields += 1;
                self.spacing = self.spacing.max(other.middle - one.middle);
                self.field(&format!("leg{number}/field{fields}"), leg, [one, other])?;
            }
        }
        Ok(())
    }

    /// The posts between two others.
    fn between(&self, leg: &Leg, first: &Station, last: &Station) -> Result<Vec<Station>> {
        let rules = &self.guard.rules;
        let half = rules.post / 2.0;
        let apart = last.middle - first.middle;
        let count = match rules.posts {
            Some(count) => count,
            None => ((apart / rules.spacing - 1e-9).ceil() - 1.0).max(0.0) as u32,
        };
        if count as usize > MAX_PARTS {
            return Err(GuardError::TooMany);
        }
        let step = apart / f64::from(count + 1);
        let widest = first.half.max(last.half);
        if count > 0 && (step < widest + half - ROUNDING || step < rules.post - ROUNDING) {
            let most = (apart / (widest + half).max(rules.post) + 1e-9).floor() as u32;
            return Err(GuardError::ManyPosts {
                from: leg.before + first.middle,
                to: leg.before + last.middle,
                most: most.saturating_sub(1),
            });
        }
        let middle = |n: u32| first.middle + step * f64::from(n);
        let station = |n: u32| Station::square(middle(n), half);
        Ok((1..=count).map(station).collect())
    }

    /// The lower rail and what stands or lies between two posts.
    fn field(&mut self, key: &str, leg: &Leg, [one, other]: [&Station; 2]) -> Result<()> {
        let guard = self.guard;
        let rules = &guard.rules;
        let under = rules.height - rules.rail_thickness;
        let lower = guard.lower_edge();
        // Where the faces of the posts are, so far beside the axis at most.
        let room = |thickness: f64| {
            let half = thickness / 2.0;
            let from = one.middle + trimmed(&one.faces, half).short;
            (from, other.middle - trimmed(&other.faces, half).short)
        };
        let widest = match rules.infill {
            Infill::Boards => rules.board_gap,
            _ => rules.baluster_gap,
        };
        // Openings are measured on the axis. Nobody falls through between posts that stand as near as that.
        let (from, to) = room(0.0);
        if to - from <= widest + ROUNDING {
            if to - from > ROUNDING && rules.infill != Infill::None {
                self.widen(to - from);
            }
            return Ok(());
        }
        let lying = |key: String, role: GuardRole, low: f64, [width, thickness]: [f64; 2]| Rail {
            key,
            role,
            from: (one.middle, one.rails()),
            to: (other.middle, other.rails()),
            low,
            width,
            thickness,
        };
        if rules.lower_rail > 0.0 {
            let size = [rules.lower_width, rules.lower_rail];
            let key = format!("{key}/lower");
            let rail = lying(key, GuardRole::LowerRail, rules.lower_gap, size);
            self.rail(leg, rail)?;
        }
        let (role, [size, thickness], word) = match rules.infill {
            Infill::Balusters => (GuardRole::Baluster, [rules.baluster; 2], "baluster"),
            Infill::Boards => {
                let size = [rules.board_width, rules.board_thickness];
                (GuardRole::Board, size, "board")
            }
            Infill::Rails => {
                let (size, gap) = (rules.bar_height, rules.baluster_gap);
                let filled = Filled::of([lower, under], [0.0; 2], size, gap, None)?;
                let filled = filled.map_err(|_| GuardError::Unsolved)?;
                for (number, middle) in (1..).zip(filled.middles) {
                    let size = [rules.bar_width, filled.size];
                    let key = format!("{key}/rail{number}");
                    let low = middle - filled.size / 2.0;
                    self.rail(leg, lying(key, GuardRole::Rail, low, size))?;
                    self.infill += 1;
                }
                self.widen(filled.gap);
                return Ok(());
            }
            Infill::None => return Ok(()),
        };
        // Boards that touch have no room to swell.
        let least = (rules.infill == Infill::Boards).then_some(widest / 2.0);
        // At a slanting post what has a thickness cannot stand as near as its axis could.
        let (begin, end) = room(thickness);
        let near = [begin - from, to - end].map(|near| near.max(0.0));
        let filled = Filled::of([from, to], near, size, widest, least)?;
        let filled = filled.map_err(|missing| GuardError::Open {
            from: leg.before,
            to: leg.before + leg.length,
            open: to - from,
            least: (leg.length + missing).ceil(),
        })?;
        if filled.gap > widest + ROUNDING {
            let is_told = |note: &GuardNote| matches!(note, GuardNote::WideGap { .. });
            self.notes.retain(|note| !is_told(note));
            let gap = self.gap.unwrap_or(0.0).max(filled.gap);
            self.notes.push(GuardNote::WideGap { gap, widest });
        }
        for (number, along) in (1..).zip(filled.middles) {
            let middle = leg.from + leg.way * along + leg.way.perp() * guard.aside();
            let name = (format!("{key}/{word}{number}"), role);
            let size = [filled.size, thickness];
            self.upright(name, leg.way, (middle, leg.way), [lower, under], size)?;
            self.infill += 1;
        }
        self.widen(filled.gap);
        Ok(())
    }

    fn widen(&mut self, gap: f64) {
        self.gap = Some(self.gap.unwrap_or(0.0).max(gap));
    }
}

/// What fills a room from one side to the other.
struct Filled {
    middles: Vec<f64>,
    size: f64,
    /// The widest one.
    gap: f64,
}

impl Filled {
    /// The fewest pieces with gaps of at most `gap`, all equal, but beside the two sides at least `near`. If too little would
    /// stay between them, they are sawn narrower, and the gaps are as wide as they may be. `boards` need that much between them;
    /// anything else stays whole beside a post that slants. If they do not fit, the error is how much room is missing.
    fn of(
        [from, to]: [f64; 2],
        near: [f64; 2],
        size: f64,
        gap: f64,
        boards: Option<f64>,
    ) -> Result<std::result::Result<Self, f64>> {
        let clear = to - from;
        let count = fewest(clear, size, gap);
        if count as usize > MAX_PARTS {
            return Err(GuardError::TooMany);
        }
        let pieces = f64::from(count);
        let least = boards.unwrap_or(0.0).max(1.0);
        let is_whole = boards.is_none() && near.iter().any(|near| *near > ROUNDING);
        let beside = |own: f64| near.map(|near| near.max(own));
        // All gaps together, if none is wider than this one but where it has to be.
        let sum = |own: f64| beside(own).iter().sum::<f64>() + own * (pieces - 1.0).max(0.0);
        let mut size = size;
        let mut own = even_gap(clear - size * pieces, near, pieces);
        if count > 0 && own < least {
            own = gap.min(clear / (pieces + 1.0) / 2.0);
            let narrower = (clear - sum(own)) / pieces;
            if is_whole {
                return Ok(Err(size * pieces + sum(least) - clear));
            }
            if narrower < 1.0 {
                return Ok(Err((1.0 - narrower) * pieces));
            }
            size = narrower;
        }
        let [begin, end] = if count > 0 { beside(own) } else { [clear; 2] };
        let step = size + own;
        let first = from + begin + size / 2.0;
        Ok(Ok(Self {
            middles: (0..count).map(|n| first + step * f64::from(n)).collect(),
            size,
            gap: begin.max(end).max(if count > 1 { own } else { 0.0 }),
        }))
    }
}

/// The gap between so many pieces that share this room, if beside the two sides at least `near` stays. Less than nothing if
/// they do not fit.
fn even_gap(room: f64, near: [f64; 2], pieces: f64) -> f64 {
    let (low, high) = (near[0].min(near[1]), near[0].max(near[1]));
    let all = room / (pieces + 1.0);
    let without_one = (room - high) / pieces.max(1.0);
    if all >= high {
        all
    } else if without_one >= low {
        without_one
    } else if pieces > 1.0 {
        (room - high - low) / (pieces - 1.0)
    } else {
        -1.0
    }
}
