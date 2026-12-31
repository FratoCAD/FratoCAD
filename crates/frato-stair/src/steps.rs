//! How many steps, and how high and deep they are.

use frato_geom::DVec2;

use crate::error::{Note, Result, StairError};
use crate::output::Measures;
use crate::plan::{Form, Goings, MAX_RISES, Rises, Stair};

/// Two rises and a going: the length of a step on the stair.
const STRIDE: f64 = 630.0;
/// The rise that is looked for if nothing else is given.
const USUAL_RISE: f64 = 180.0;
/// Values that differ by less than this are the same to a person.
pub(crate) const SAME: f64 = 0.05;

/// Equal steps. Each flight has a going less than rises, because the last step is a floor or a landing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Steps {
    pub count: u32,
    /// How many of them lead to a landing.
    pub first: Option<u32>,
    pub rise: f64,
    pub going: f64,
}

impl Steps {
    pub fn of(stair: &Stair) -> Result<Self> {
        let count = count(stair);
        if !(2..=MAX_RISES).contains(&count) {
            return Err(StairError::Count(count));
        }
        let first = match stair.form {
            Form::Straight => None,
            Form::Landing(_) | Form::Winding(_) if count < 4 => {
                return Err(StairError::FewForLanding);
            }
            Form::Landing(turn) => {
                let first = turn.first.unwrap_or(count.div_ceil(2));
                let most = count - 2;
                if !(2..=most).contains(&first) {
                    return Err(StairError::First { most });
                }
                Some(first)
            }
            Form::Winding(_) => None,
        };
        let rise = stair.height / f64::from(count);
        let going = going(stair, count);
        let rules = &stair.rules;
        if rise < rules.tread_thickness + 10.0 {
            return Err(StairError::LowRise { rise });
        }
        let least = 50.0_f64.max(rules.riser()).max(rules.nosing);
        if going < least {
            return Err(StairError::ShortGoing { going, least });
        }
        Ok(Self {
            count,
            first,
            rise,
            going,
        })
    }

    /// The rises of each flight.
    pub fn flights(&self) -> Vec<u32> {
        match self.first {
            Some(first) => vec![first, self.count - first],
            None => vec![self.count],
        }
    }

    /// All goings together.
    pub fn run(&self) -> f64 {
        let goings = self.flights().into_iter().map(|rises| rises - 1);
        f64::from(goings.sum::<u32>()) * self.going
    }

    /// Two rises and a going.
    pub fn stride(&self) -> f64 {
        2.0 * self.rise + self.going
    }

    /// The sizes that follow from the steps alone.
    pub fn measures(&self) -> Measures {
        Measures {
            rises: self.count,
            first: self.first,
            rise: self.rise,
            going: self.going,
            run: self.run(),
            inner: None,
            clear: None,
            stride: self.stride(),
            pitch: DVec2::new(self.going, self.rise).to_angle(),
            string_width: 0.0,
            outer_width: 0.0,
            length: 0.0,
            breadth: 0.0,
        }
    }

    /// Which of the limits are missed.
    pub fn notes(&self, stair: &Stair) -> Vec<Note> {
        let limits = &stair.limits;
        let is_in =
            |value: f64, least: f64, most: f64| (least - SAME..=most + SAME).contains(&value);
        let mut notes = Vec::new();
        let (rise, least, most) = (self.rise, limits.least_rise, limits.most_rise);
        if !is_in(rise, least, most) {
            notes.push(Note::Rise { rise, least, most });
        }
        let (going, least) = (self.going, limits.least_going);
        if !is_in(going, least, f64::MAX) {
            notes.push(Note::Going { going, least });
        }
        let (stride, least, most) = (self.stride(), limits.least_stride, limits.most_stride);
        if !is_in(stride, least, most) {
            notes.push(Note::Stride {
                stride,
                least,
                most,
            });
        }
        let (width, least) = (stair.rules.width, limits.least_width);
        if !is_in(width, least, f64::MAX) {
            notes.push(Note::Width { width, least });
        }
        let most = limits.most_flight;
        let long = self.flights().into_iter().filter(|rises| *rises > most);
        notes.extend(long.map(|rises| Note::Flight { rises, most }));
        notes
    }
}

/// The depth of the steps for this many rises. The step rule gives none that is too small to stand on.
fn going(stair: &Stair, count: u32) -> f64 {
    let rise = stair.height / f64::from(count);
    match stair.goings {
        Goings::Auto => (STRIDE - 2.0 * rise).max(stair.limits.least_going),
        Goings::Size(going) => going,
        Goings::Run(run) => {
            let flights = match stair.form {
                Form::Straight | Form::Winding(_) => 1,
                Form::Landing(_) => 2,
            };
            run / f64::from(count.saturating_sub(flights).max(1))
        }
    }
}

/// The number of rises. What is not possible comes out too large or too small.
fn count(stair: &Stair) -> u32 {
    let height = stair.height;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to a small positive number"
    )]
    let nearest = |rise: f64| {
        let count = (height / rise).round();
        count.clamp(2.0, f64::from(MAX_RISES) + 1.0) as u32
    };
    let count = match (stair.rises, stair.goings) {
        (Rises::Count(count), _) => return count,
        (Rises::Near(rise), _) => return nearest(rise),
        (Rises::Auto, Goings::Auto) => nearest(USUAL_RISE),
        (Rises::Auto, _) => {
            let away = |count: &u32| {
                let stride = 2.0 * height / f64::from(*count) + going(stair, *count);
                (stride - STRIDE).abs()
            };
            let mut all = 2..=MAX_RISES;
            let first = all.next().unwrap_or(2);
            all.fold(first, |best, count| {
                if away(&count) < away(&best) {
                    count
                } else {
                    best
                }
            })
        }
    };
    // Rather one step more than a rise that is too high, as far as there is a choice.
    let is_low = |count: &u32| height / f64::from(*count) <= stair.limits.most_rise + SAME;
    (count..=MAX_RISES).find(is_low).unwrap_or(count)
}
