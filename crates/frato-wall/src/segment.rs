//! The elements that a wall is taken apart into: at joints that somebody put somewhere, and at others
//! that keep every element as short and as light as it has to be. Specification: `docs/specs/elements.md`.

use std::collections::BTreeMap;

use crate::builder::Op;
use crate::cutting::{Cause, Cuts, Cutting, Limits, Load};
use crate::detail::{Backing, JointRules};
use crate::drawn::Drawn;
use crate::edge::{Edge, Joint as Step};
use crate::fitting::{self, Met};
use crate::junction::{Ends, Zones};
use crate::model::{OpeningId, Wall};
use crate::output::SegmentNote;
use crate::place::grid_lines;

/// A joint between two elements.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Joint {
    /// What the keys of the parts after it begin with: `j3` for the third one that somebody put there, `a1`
    /// for the first one that keeps to the limits.
    pub name: String,
    pub at: f64,
    /// How far a layer can lap over it: half of the element behind it.
    room: f64,
}

/// A stretch of a wall that is built and put up as one element.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Segment {
    /// Counted from the start of the wall.
    pub index: usize,
    /// The joint at its start; none where the wall starts.
    pub start: Option<Joint>,
    pub end: Option<Joint>,
}

impl Segment {
    pub fn is_whole(&self) -> bool {
        self.start.is_none() && self.end.is_none()
    }

    /// What of the wall between two places belongs to the element, for a layer that laps so far over the
    /// joints.
    pub fn range(&self, (u0, u1): (f64, f64), lap: f64) -> (f64, f64) {
        let over = |joint: &Joint| joint.at + lap.min(joint.room);
        (
            self.start.as_ref().map_or(u0, over),
            self.end.as_ref().map_or(u1, over),
        )
    }

    pub fn holds(&self, place: f64) -> bool {
        self.start.as_ref().is_none_or(|joint| place > joint.at)
            && self.end.as_ref().is_none_or(|joint| place <= joint.at)
    }
}

/// What decides where a wall can be taken apart.
pub(crate) struct Site<'a> {
    pub wall: &'a Wall,
    pub rules: JointRules,
    /// From where to where any layer of the wall reaches.
    pub ends: (f64, f64),
    /// From where to where its studs can stand: less than that where the wall ends in a tip.
    pub studs_in: (f64, f64),
    /// The upper edge of the framing.
    pub edge: Option<Edge>,
    pub ops: &'a [Op],
    /// The frames of openings that somebody drew.
    pub drawn: &'a BTreeMap<OpeningId, &'a Drawn>,
    pub met: &'a Ends,
    /// The parts of the wall as one, of what stands on the floor and of a gable on it.
    pub loads: [Vec<Load>; 2],
    /// What the studs of one side of a joint weigh.
    pub studs: f64,
    /// What somebody drew for the joints.
    pub joint: Option<&'a Drawn>,
}

/// A wall in elements.
pub(crate) struct Divided {
    pub segments: Vec<Segment>,
    /// What is to be said about joints that could not stay where they were put.
    pub notes: Vec<SegmentNote>,
    /// The lines on which a joint has room, if there were no other one.
    pub free: Vec<f64>,
    pub are_too_many: bool,
}

/// Where there is no room for a joint, and the lines where one can lie.
struct Room {
    /// From the joint to the outer face of its last stud.
    half: f64,
    taken: Vec<(f64, f64)>,
}

impl Site<'_> {
    fn room(&self) -> Room {
        let framing = &self.wall.framing;
        let width = framing.stud_width;
        let several = |studs: u8, gap: f64| {
            f64::from(studs) * width + f64::from(studs.saturating_sub(1)) * gap
        };
        let depth = self.wall.layers.iter();
        let depth = depth.map(|layer| layer.thickness).fold(width, f64::max);
        let mut taken = Vec::new();
        for op in self.ops {
            let beside = f64::from(op.rules.jacks) + f64::from(op.rules.kings);
            let ruled = (op.x0 - beside * width, op.x1 + beside * width);
            let drawn = self.drawn.get(&op.id);
            taken.push(drawn.map_or(ruled, |drawn| fitting::taken(self.wall, op, drawn)));
        }
        for tee in &self.met.tees {
            let wide = match tee.rules.base {
                Backing::Flat => (depth - (tee.hi - tee.lo)).max(0.0) / 2.0,
                _ => (width - (tee.hi - tee.lo)).max(0.0) / 2.0,
            };
            let more = wide.max(tee.rules.reach);
            taken.push((tee.lo - more, tee.hi + more));
        }
        // The studs at the ends of the wall and the nailing base beside them.
        for (at_start, corner) in [true, false].into_iter().zip(self.met.corners) {
            let end = self.wall.end_rules(at_start);
            let (studs, base, reach) = match corner {
                Some(rules) => {
                    let base = match rules.base {
                        Backing::None => 0.0,
                        Backing::Flat => depth,
                        _ => width,
                    };
                    (several(rules.studs, rules.gap), base, rules.reach)
                }
                None => (several(end.studs, end.gap), 0.0, 0.0),
            };
            let more = (studs + base).max(reach);
            taken.push(if at_start {
                (f64::NEG_INFINITY, self.studs_in.0.max(0.0) + more)
            } else {
                (
                    self.studs_in.1.min(self.wall.length()) - more,
                    f64::INFINITY,
                )
            });
        }
        let [first, last] = &self.met.met;
        let reach = |met: &Option<Met>| met.as_ref().map(Met::reach);
        let length = self.wall.length();
        taken.extend(reach(first).map(|reach| (f64::NEG_INFINITY, reach)));
        taken.extend(reach(last).map(|reach| (length - reach, f64::INFINITY)));
        // Purlins in the wall and steps in its upper edge have studs of their own.
        let edge = self.edge.iter();
        for (index, piece) in edge.flat_map(|edge| edge.pieces().iter().enumerate()) {
            let edge = self.edge.as_ref();
            if edge.is_some_and(|edge| edge.is_pocket(index)) {
                taken.push((piece.from.x - width, piece.to.x + width));
            }
            let after = edge.and_then(|edge| edge.joint_after(index));
            if after.is_some_and(|after| after != Step::Kink) {
                taken.push((piece.to.x - width, piece.to.x + width));
            }
        }
        Room {
            half: match self.joint {
                Some(drawn) => fitting::half_of_joint(drawn).max(width),
                None => several(self.rules.studs, self.rules.gap),
            },
            taken,
        }
    }

    /// The elements of the wall.
    pub fn divide(&self) -> Divided {
        let (low, high) = self.ends;
        let Room { half, taken } = self.room();
        let framing = &self.wall.framing;
        let length = self.wall.length();
        let lines = grid_lines(framing.start_edge, length, framing.spacing, 0.0, low, high);
        let cutting = Cutting {
            ends: self.ends,
            lines: lines.into_iter().map(|(_, line)| line).collect(),
            half,
            taken,
            limits: Limits {
                longest: self.rules.longest,
                heaviest: self.rules.heaviest,
                lap: (self.rules)
                    .longest_lap(Zones::new(self.wall).framing, self.wall.layers.len()),
            },
            is_full: false,
            loads: self.loads.to_vec(),
            beside: self.studs,
        };
        let given = self.wall.joints.iter();
        let given = given.map(|joint| (joint.id, joint.position)).collect();
        let Cuts {
            cuts,
            missed,
            are_too_many,
        } = cutting.joints(given);
        let notes = missed.into_iter().map(|missed| SegmentNote::NoRoom {
            wall: self.wall.id,
            joint: missed.joint,
            from: missed.from,
            to: missed.to,
        });

        let nexts = cuts.iter().skip(1).map(|cut| cut.at);
        let nexts: Vec<f64> = nexts.chain(std::iter::once(high)).collect();
        let joints = cuts.into_iter().zip(nexts).map(|(cut, next)| Joint {
            name: match cut.cause {
                Cause::Hand(number) => format!("j{number}"),
                Cause::Limit(number) => format!("a{number}"),
            },
            at: cut.at,
            room: (next - cut.at) / 2.0,
        });
        let mut segments = vec![Segment::default()];
        for joint in joints {
            let index = segments.len();
            if let Some(last) = segments.last_mut() {
                last.end = Some(joint.clone());
            }
            segments.push(Segment {
                index,
                start: Some(joint),
                end: None,
            });
        }
        Divided {
            segments,
            notes: notes.collect(),
            free: cutting.free_lines(),
            are_too_many,
        }
    }
}
