//! What a stair is made from: place, height, steps and rules, and whether they can be used.

use frato_geom::DVec2;
use serde::{Deserialize, Serialize};

use crate::error::{Measure, Result, StairError};

/// Most rises of a stair.
pub const MAX_RISES: u32 = 100;
pub(crate) const MAX_COORDINATE: f64 = 1.0e7;

/// How many rises the height is divided into.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rises {
    /// By the step rule and a usual rise.
    #[default]
    Auto,
    Count(u32),
    /// As many as bring the rise nearest to this one.
    Near(f64),
}

/// How deep the steps are, from front edge to front edge.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Goings {
    /// By the step rule.
    #[default]
    Auto,
    Size(f64),
    /// All of them together, from the first front edge to the edge of the upper floor.
    Run(f64),
}

/// Where the stair lies, seen from below along its line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    /// The line runs through the middle.
    #[default]
    Middle,
    Right,
}

/// The way a stair turns, for somebody who goes up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hand {
    #[default]
    Left,
    Right,
}

impl Hand {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    pub(crate) fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

/// How the flights of a stair follow each other.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    /// One flight.
    #[default]
    Straight,
    /// Two flights with a landing between them.
    Landing(Turn),
    /// Steps that turn, narrower at the inner side.
    Winding(Winders),
}

/// Where a stair with winding steps turns.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Position {
    /// One step after the first front edge.
    Start,
    #[default]
    Middle,
    /// One step before the last front edge.
    End,
    /// So far from the first front edge to the inner corner.
    At(f64),
}

/// The turn of a stair with winding steps.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Winders {
    pub hand: Hand,
    /// Back beside the first flight, in two quarters. Otherwise the stair turns by one.
    pub half: bool,
    pub position: Position,
    /// Between the flights of a half turn. `None`: as is usual.
    pub gap: Option<f64>,
}

/// The turn of a stair on its landing.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Turn {
    pub hand: Hand,
    /// Back beside the first flight. Otherwise the second flight is square to it.
    pub half: bool,
    /// How many rises there are up to the landing. `None`: half of them.
    pub first: Option<u32>,
    /// Between the flights of a half turn. `None`: as is usual.
    pub gap: Option<f64>,
}

/// How the strings carry the steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Strings {
    /// Treads and risers are let into them.
    #[default]
    Closed,
    /// They are sawn to the shape of the steps, and the treads lie on them.
    Cut,
}

/// On which sides there is a railing, for somebody who goes up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Railing {
    #[default]
    None,
    Left,
    Right,
    Both,
}

/// What a stair is made of. The defaults are usual ones and no proof of strength.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub strings: Strings,
    /// Clear, between closed strings. On cut ones the treads are as long as this.
    pub width: f64,
    pub string_thickness: f64,
    /// The width of the boards for the strings, square to the pitch. `None`: as wide as the margins
    /// ask for, in full centimetres.
    pub string_width: Option<f64>,
    /// From the front edges of the treads to the upper edge of the strings, square to it.
    pub margin_above: f64,
    /// From treads and risers to the lower edge of the strings.
    pub margin_below: f64,
    /// How deep treads and risers are let into the strings.
    pub housing: f64,
    /// The wood that stays of cut strings under the steps, square to the pitch.
    pub rest: f64,
    /// How far treads reach beyond cut strings.
    pub overhang: f64,
    pub tread_thickness: f64,
    /// How far a tread stands out beyond the riser below it.
    pub nosing: f64,
    pub risers: bool,
    pub riser_thickness: f64,
    /// How deep a riser is let into the tread above it.
    pub groove: f64,
    /// A last tread, level with the upper floor.
    pub exit_tread: bool,
    /// How far it reaches beyond the strings, onto the floor.
    pub exit_rest: f64,
    /// The posts of a landing, a turn or a railing are square.
    pub post: f64,
    /// How far they reach over the landing. `None`: as far as the strings need.
    pub post_above: Option<f64>,
    /// The section of the beams under a landing.
    pub beam_width: f64,
    pub beam_height: f64,
    pub railing: Railing,
    /// The upper edge of the handrail, plumb over the front edges of the steps and over a landing.
    pub rail_height: f64,
    /// The section of the handrail.
    pub rail_width: f64,
    pub rail_thickness: f64,
    /// Balusters are square. 0: there are none.
    pub baluster: f64,
    /// Between two of them at most.
    pub baluster_gap: f64,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            strings: Strings::Closed,
            width: 900.0,
            string_thickness: 50.0,
            string_width: None,
            margin_above: 40.0,
            margin_below: 40.0,
            housing: 15.0,
            rest: 150.0,
            overhang: 40.0,
            tread_thickness: 45.0,
            nosing: 40.0,
            risers: true,
            riser_thickness: 20.0,
            groove: 10.0,
            exit_tread: true,
            exit_rest: 0.0,
            post: 100.0,
            post_above: None,
            beam_width: 60.0,
            beam_height: 160.0,
            railing: Railing::None,
            rail_height: 900.0,
            rail_width: 60.0,
            rail_thickness: 40.0,
            baluster: 30.0,
            baluster_gap: 120.0,
        }
    }
}

impl Rules {
    pub(crate) fn has_railing(&self, side: Hand) -> bool {
        match self.railing {
            Railing::None => false,
            Railing::Left => side == Hand::Left,
            Railing::Right => side == Hand::Right,
            Railing::Both => true,
        }
    }

    /// From the middle of a flight to that of its posts: in line with closed strings, and under the ends of the
    /// treads on cut ones.
    pub(crate) fn post_axis(&self) -> f64 {
        match self.strings {
            Strings::Closed => f64::midpoint(self.width, self.string_thickness),
            Strings::Cut => (self.width - self.post) / 2.0,
        }
    }
}

/// What a stair should keep to. It is built all the same if it does not, and a note says so. The
/// building rules of the place decide.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limits {
    pub least_rise: f64,
    pub most_rise: f64,
    pub least_going: f64,
    pub least_width: f64,
    /// Of winding steps at the inner strings.
    pub least_inner: f64,
    /// Rises of one flight; then there should be a landing.
    pub most_flight: u32,
    /// Two rises and a going.
    pub least_stride: f64,
    pub most_stride: f64,
    /// Plumb over the plane through the front edges of the steps.
    pub least_headroom: f64,
    /// How thick the floor over the stair is taken to be as long as there is none.
    pub ceiling: f64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            least_rise: 140.0,
            most_rise: 200.0,
            least_going: 230.0,
            least_width: 800.0,
            least_inner: 100.0,
            most_flight: 18,
            least_stride: 590.0,
            most_stride: 650.0,
            least_headroom: 2000.0,
            ceiling: 300.0,
        }
    }
}

/// A stair of one or more flights.
#[derive(Debug, Clone, PartialEq)]
pub struct Stair {
    /// The front edge of the first step, on the line of the stair.
    pub start: DVec2,
    /// The way up.
    pub along: DVec2,
    pub side: Side,
    /// The height of the lower floor.
    pub bottom: f64,
    /// From floor to floor.
    pub height: f64,
    pub rises: Rises,
    pub goings: Goings,
    pub form: Form,
    pub rules: Rules,
    pub limits: Limits,
}

/// Between the flights of a half turn: room for a hand on a rail and for two posts.
const USUAL_GAP: f64 = 150.0;

impl Stair {
    /// The flights of a half turn need a post each. Those of cut strings stand under the treads.
    fn least_gap(&self) -> f64 {
        match (self.rules.strings, self.form) {
            // Winding steps between the posts need a string there.
            (_, Form::Winding(_)) => self.rules.post,
            (Strings::Closed, _) => (self.rules.post - self.rules.string_thickness).max(0.0),
            (Strings::Cut, _) => 0.0,
        }
    }

    /// Between the flights of a half turn.
    pub(crate) fn gap(&self, given: Option<f64>) -> f64 {
        given.unwrap_or(USUAL_GAP.max(self.least_gap()))
    }

    pub(crate) fn check(&self) -> Result<()> {
        let place = [self.start.x, self.start.y, self.bottom];
        if !place.iter().all(|value| value.is_finite()) {
            return Err(StairError::NotFinite);
        }
        if place.iter().any(|value| value.abs() > MAX_COORDINATE) {
            return Err(StairError::TooLarge);
        }
        if !self.along.is_finite() || self.along.length() < 1e-9 {
            return Err(StairError::Direction);
        }
        // A value that is no number is in no range.
        let is_in = |(value, low, high): (f64, f64, f64)| (low..=high).contains(&value);
        let (rules, limits) = (&self.rules, &self.limits);
        let string = rules.string_thickness;
        let board = rules.string_width.unwrap_or(300.0);
        let tread = rules.tread_thickness;
        let (above, beam) = (rules.post_above.unwrap_or(0.0), rules.beam_height);
        let steps = [
            match self.rises {
                Rises::Near(rise) => ((rise, 20.0, 1000.0), Measure::Rise),
                _ => ((self.height, 100.0, 30_000.0), Measure::Height),
            },
            match self.goings {
                Goings::Size(going) => ((going, 50.0, 2000.0), Measure::Going),
                Goings::Run(run) => ((run, 50.0, 100_000.0), Measure::Run),
                Goings::Auto => ((self.height, 100.0, 30_000.0), Measure::Height),
            },
        ];
        let sizes = [
            ((self.height, 100.0, 30_000.0), Measure::Height),
            ((rules.width, 200.0, 10_000.0), Measure::Width),
            ((string, 10.0, 500.0), Measure::String),
            ((board, 10.0, 5000.0), Measure::String),
            ((rules.margin_above, 0.0, 1000.0), Measure::Margin),
            ((rules.margin_below, 0.0, 1000.0), Measure::Margin),
            ((rules.housing, 1.0, string - 5.0), Measure::Housing),
            ((tread, 10.0, 500.0), Measure::Tread),
            ((rules.nosing, 0.0, 500.0), Measure::Nosing),
            ((rules.riser_thickness, 5.0, 200.0), Measure::Riser),
            ((rules.groove, 0.0, tread - 5.0), Measure::Groove),
            ((rules.exit_rest, 0.0, 5000.0), Measure::ExitRest),
            ((above, 0.0, 5000.0), Measure::PostAbove),
            ((beam, 10.0, 1000.0), Measure::Beam),
            ((limits.least_rise, 0.0, limits.most_rise), Measure::Limits),
            ((limits.most_rise, 0.0, 1000.0), Measure::Limits),
            ((limits.least_going, 0.0, 2000.0), Measure::Limits),
            ((limits.least_width, 0.0, 10_000.0), Measure::Limits),
            (
                (limits.least_stride, 0.0, limits.most_stride),
                Measure::Limits,
            ),
            ((limits.most_stride, 0.0, 5000.0), Measure::Limits),
            ((limits.least_headroom, 0.0, 10_000.0), Measure::Limits),
            ((limits.ceiling, 0.0, 5000.0), Measure::Limits),
        ];
        let half = rules.width / 2.0;
        let (most_overhang, most_post) = match rules.strings {
            Strings::Closed => (5000.0, rules.width + string - 50.0),
            // Strings end at the posts, whose outer faces stand under the ends of the treads.
            Strings::Cut => match self.form {
                Form::Landing(_) => (rules.post - string, half - 25.0),
                _ => (half - string - 10.0, half - 25.0),
            },
        };
        let cut = [
            ((rules.rest, 20.0, 2000.0), Measure::Rest),
            ((rules.overhang, 0.0, most_overhang), Measure::Overhang),
        ];
        let gap = |gap: Option<f64>, half: bool| match gap.filter(|_| half) {
            Some(gap) => ((gap, self.least_gap(), 5000.0), Measure::Gap),
            None => ((0.0, 0.0, 0.0), Measure::Gap),
        };
        // Beams on two sides of a post must not meet in it.
        let between = rules.post - 2.0 * rules.housing;
        let post = ((rules.post, string, most_post.min(500.0)), Measure::Post);
        let landing = match self.form {
            Form::Straight if rules.railing != Railing::None => [post; 3],
            Form::Straight => [((0.0, 0.0, 0.0), Measure::Post); 3],
            Form::Landing(turn) => [
                post,
                ((rules.beam_width, 10.0, between), Measure::Beam),
                gap(turn.gap, turn.half),
            ],
            Form::Winding(winders) => {
                let inner = ((limits.least_inner, 0.0, 2000.0), Measure::Limits);
                [post, inner, gap(winders.gap, winders.half)]
            }
        };
        let least_baluster = if rules.baluster == 0.0 { 0.0 } else { 10.0 };
        let railing = [
            (rules.rail_height, 200.0, 2000.0),
            (rules.rail_width, 10.0, rules.post),
            (rules.rail_thickness, 10.0, 200.0),
            (rules.baluster, least_baluster, rules.rail_width),
            (rules.baluster_gap, 50.0, 2000.0),
        ];
        let railing = railing.map(|range| (range, Measure::Railing)).into_iter();
        let railing = railing.filter(|_| rules.railing != Railing::None);
        let all = steps.into_iter().chain(sizes).chain(landing).chain(cut);
        let mut all = all.chain(railing);
        match all.find(|(range, _)| !is_in(*range)) {
            Some(((value, low, high), measure)) => Err(StairError::Outside {
                measure,
                value,
                low,
                high,
            }),
            None => Ok(()),
        }
    }
}
