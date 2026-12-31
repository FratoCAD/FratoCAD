//! Dimensions between points: a chain, or one from the first to the last of them.

use frato_geom::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

use super::super::block::{Stretch, dimension_line, reserve_values};
use super::{Own, Spot, ValueText, Waiting, half_of};
use crate::canvas::Canvas;
use crate::chain::{Chain, Edge, FIGURE, GAP, Item};
use crate::sheet::{LineKind, NoRoom};
use crate::things::{Moves, Named, ThingKind};

/// Points closer than this along the line are in the same place, in mm of the model.
const SAME_PLACE: f64 = 0.1;
/// Two points this close on the paper are one, in mm.
const SAME_ON_PAPER: f64 = 1e-6;
/// So far the values of a running dimension may stand beyond its ends.
const BEYOND: f64 = 40.0;

/// A measured point, and which one it is of those that were clicked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OwnPoint {
    pub number: usize,
    pub at: DVec3,
}

/// Along which way it measures.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnWay {
    #[default]
    Level,
    Upright,
    /// From the one to the other of two points.
    Straight,
    /// Square to the edge through two points.
    Square,
}

/// What the place of the line is told from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineFrom {
    #[default]
    First,
    /// The lower or left edge of what is seen of the parts. It is for level and upright lines.
    Low,
    /// The upper or right edge.
    High,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnShows {
    #[default]
    Each,
    /// How far each point is from the end that it began with.
    Running,
    Both,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct OwnDimension {
    pub points: Vec<OwnPoint>,
    pub way: OwnWay,
    /// The two points that give the direction of [`OwnWay::Straight`] and [`OwnWay::Square`]. They need not be measured.
    pub edge: Option<[DVec3; 2]>,
    pub from: LineFrom,
    /// So far the line lies from there, on the paper: up or to the right, along the edge for [`OwnWay::Square`], and to
    /// the left of the way from the first to the last point for [`OwnWay::Straight`].
    pub off: f64,
    pub shows: OwnShows,
    /// Only from the outermost point to the other one.
    pub is_overall: bool,
    pub text: ValueText,
}

impl OwnWay {
    /// The way it measures along, and the way its line is put aside. None if it needs an edge and there is none.
    pub fn ways(self, edge: Option<[DVec2; 2]>) -> Option<[DVec2; 2]> {
        let edge = || {
            let [from, to] = edge?;
            (to - from).try_normalize()
        };
        Some(match self {
            Self::Level => [DVec2::X, DVec2::Y],
            Self::Upright => [DVec2::Y, DVec2::X],
            Self::Straight => {
                let along = edge()?;
                [along, along.perp()]
            }
            Self::Square => {
                let edge = edge()?;
                [edge.perp(), edge]
            }
        })
    }

    /// Whether it goes by an edge of its own.
    pub fn has_edge(self) -> bool {
        matches!(self, Self::Straight | Self::Square)
    }

    fn moves(self) -> Moves {
        match self {
            Self::Level => Moves::Up,
            Self::Upright => Moves::Right,
            Self::Straight | Self::Square => Moves::Freely,
        }
    }
}

/// A measured place.
struct Foot {
    number: usize,
    /// Along the line, in mm of the model.
    value: f64,
    /// The point and its place on the line, on the canvas.
    point: DVec2,
    on_line: DVec2,
}

impl Foot {
    fn name(&self) -> String {
        self.number.to_string()
    }
}

impl OwnDimension {
    pub(super) fn draw(
        &self,
        canvas: &mut Canvas<'_>,
        own: &Own,
        spot: Spot<'_>,
    ) -> Option<Vec<Waiting>> {
        let flat: Vec<DVec2> = self.points.iter().map(|own| spot.flat(own.at)).collect();
        let points: Vec<DVec2> = self.points.iter().map(|own| spot.see(own.at)).collect();
        let edge = self.edge.filter(|_| self.way.has_edge());
        let ends = edge.map(|edge| edge.map(|at| spot.flat(at)));
        let [along, out] = self.way.ways(ends)?;
        // The points of the edge can be pulled as well.
        let mut pulled = points.clone();
        for at in edge.into_iter().flatten().map(|at| spot.see(at)) {
            if points.iter().all(|own| own.distance(at) > SAME_ON_PAPER) {
                pulled.push(at);
            }
        }
        let from = match self.from {
            LineFrom::First => match edge {
                Some([from, _]) => spot.see(from),
                None => *points.first()?,
            },
            LineFrom::Low => spot.at,
            LineFrom::High => spot.at + spot.block.size,
        };
        let line = from.dot(out) + self.off * spot.zoom;
        let feet = self.points.iter().zip(flat.iter().zip(&points));
        let feet = feet.map(|(own, (flat, point))| Foot {
            number: own.number,
            value: flat.dot(along),
            point: *point,
            on_line: *point + out * (line - point.dot(out)),
        });
        let mut feet: Vec<Foot> = feet.collect();
        let first = feet.first()?.value;
        feet.sort_by(|a, b| a.value.total_cmp(&b.value));
        feet.dedup_by(|next, kept| next.value - kept.value < SAME_PLACE);
        if feet.len() < 2 {
            return None;
        }
        if self.is_overall {
            let last = feet.pop()?;
            feet.truncate(1);
            feet.push(last);
        }
        // It counts from the end where the first point is.
        let is_from_end = (feet.last()?.value - first).abs() < SAME_PLACE;
        let start = if is_from_end {
            feet.last()
        } else {
            feet.first()
        }?
        .value;

        let thing = canvas.begin_own(
            own.id,
            ThingKind::OwnDimension,
            self.way.moves(),
            &own.parts,
        );
        canvas.measured(thing, pulled);
        let middle = feet.first()?.point.midpoint(feet.last()?.point);
        let side = if line >= middle.dot(out) { 1.0 } else { -1.0 };
        let is_running = self.shows != OwnShows::Each;
        let running = |foot: &Foot| {
            let value = (foot.value - start).abs();
            if value < SAME_PLACE {
                "0".to_owned()
            } else {
                spot.length(&self.text, value)
            }
        };
        let edge = match self.way {
            OwnWay::Level if side < 0.0 => Some(Edge::Below),
            OwnWay::Level => Some(Edge::Above),
            OwnWay::Upright if side < 0.0 => Some(Edge::Left),
            OwnWay::Upright => Some(Edge::Right),
            OwnWay::Straight | OwnWay::Square => None,
        };
        let mut waiting = Vec::new();
        // Values that stand in a row beside a level or upright line, as in the chains of the program.
        let chain = edge.filter(|_| is_running).and_then(|edge| {
            let base = line - side * GAP;
            let items = feet.iter().map(|foot| Item {
                along: foot.on_line.dot(along),
                inset: (base - foot.point.dot(out)) * side,
                text: running(foot),
                name: Named::plain(&foot.name()),
            });
            let ends = [feet.first()?, feet.last()?].map(|foot| foot.on_line.dot(along));
            let origin = Some(if is_from_end { ends[1] } else { ends[0] });
            let limits = (ends[0] - BEYOND, ends[1] + BEYOND);
            let chain = Chain::plan(edge, items.collect(), origin, limits, canvas.faces)?;
            Some((chain, base))
        });
        if let Some((chain, base)) = &chain {
            canvas.chain(chain, *base);
            reserve_values(canvas, chain, *base);
        } else {
            for foot in &feet {
                strokes(canvas, foot, out, 0.8 * side, self.way);
            }
            if is_running && edge.is_some() {
                for foot in feet.iter().filter(|foot| foot.value != start) {
                    canvas.sheet.leave_out(NoRoom::Value(running(foot)));
                }
            } else if is_running {
                let away = out * side;
                for foot in feet.iter().filter(|foot| foot.value != start) {
                    let text = running(foot);
                    let half = half_of(canvas, &text);
                    let near = foot.on_line + away * (1.4 + half.dot(away.abs()));
                    let aside = |by: f64| near + along * by;
                    let places = [0.0, 1.2, -1.2, 2.4, -2.4].map(aside).to_vec();
                    let name = Named::plain(&foot.name());
                    let value = canvas.add_in(thing, ThingKind::Value, Moves::Freely, name);
                    waiting.push(Waiting::At(places, foot.on_line, text, [thing, value]));
                }
            }
        }
        let count = feet.len();
        let pairs = (1..).zip(feet.iter().zip(feet.iter().skip(1)));
        for (at, (from, to)) in pairs {
            canvas.draw_as(thing);
            if chain.is_none() {
                dimension_line(canvas, from.on_line, to.on_line);
            }
            if self.shows == OwnShows::Running {
                continue;
            }
            let piece = Stretch {
                from: from.on_line,
                to: to.on_line,
                goes_on: [at > 1, at + 1 < count],
            };
            let name = Named::between(&Named::plain(&from.name()), &Named::plain(&to.name()));
            let value = canvas.add_in(thing, ThingKind::Length, Moves::Freely, name);
            let text = spot.length(&self.text, to.value - from.value);
            waiting.push(Waiting::Over(piece, text, [thing, value]));
        }
        if edge.is_some() && chain.is_none() {
            let ends = [feet.first()?.on_line, feet.last()?.on_line];
            // The values stand over a level line and left of an upright one.
            let (under, over) = match self.way {
                OwnWay::Upright => (DVec2::X, DVec2::NEG_X),
                _ => (DVec2::NEG_Y, DVec2::Y),
            };
            canvas.reserve(ends[0] + under, ends[1] + over * (0.9 + FIGURE + 0.4));
        }
        Some(waiting)
    }
}

/// The line from a point to its place on the dimension line and a little beyond.
fn strokes(canvas: &mut Canvas<'_>, foot: &Foot, out: DVec2, beyond: f64, way: OwnWay) {
    let far = (foot.on_line - foot.point).dot(out);
    let end = foot.on_line + out * beyond;
    // A small gap sets it off from the part. On the point itself there is only a stroke.
    let start = if far.abs() > 1.5 {
        foot.point + out * 0.7 * far.signum()
    } else {
        foot.on_line - out * beyond
    };
    if way == OwnWay::Straight && far.abs() > 1.5 && canvas.hits_text(start, end) {
        // At the first automatic row there may be only 1.9 mm before its number.
        // Leave a smaller gap at the wall, but keep a full mm of stroke at either end.
        let near = foot.point + out * 0.3 * far.signum();
        let pieces = canvas.beside_texts(&[near, end]);
        if let [first, .., last] = pieces.as_slice()
            && first.first() == Some(&near)
            && last.last() == Some(&end)
            && crate::canvas::length(first) >= 1.0
            && crate::canvas::length(last) >= 1.0
        {
            for piece in pieces {
                // Only the very last point follows a move of the dimension line.
                if piece.last() == Some(&end) {
                    canvas.line_from(LineKind::Dimension, piece, &[None]);
                } else {
                    canvas.line_from(LineKind::Dimension, piece, &[None, None]);
                }
            }
            return;
        }
        // Keep the crossing visible to the placement check rather than lose an end.
    }
    canvas.line_from(LineKind::Dimension, vec![start, end], &[None]);
}
