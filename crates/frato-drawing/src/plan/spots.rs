//! Marks places in the views: where a sling is fixed, where the centre of gravity is, and where a measure begins.

use frato_geom::DVec2;

use super::block::Block;
use super::input::{PlanSpot, SpotKind};
use crate::canvas::{Canvas, circle};
use crate::sheet::{LineKind, NoRoom};
use crate::things::{Moves, Named, ThingKind};
use crate::words::clean;

/// Height of the text at a spot.
const TEXT: f64 = 2.5;
const RADIUS: f64 = 1.5;
/// How far the cross at the centre of gravity reaches.
const CROSS: f64 = RADIUS * 1.8;
/// How far the line at the start of a measure goes to both sides, and how long the arrow is that shows its direction.
const START: [f64; 2] = [4.0, 7.0];
const HEAD: f64 = 1.5;
/// How far a text may stand from its place. From the second on a line leads there.
const AWAY: [f64; 8] = [1.0, 3.5, 6.0, 9.0, 13.0, 18.0, 24.0, 32.0];
/// A longer text is cut.
const LONGEST: f64 = 60.0;

/// Where a spot is on the paper.
fn place_of(block: &Block<'_>, at: DVec2, spot: &PlanSpot) -> DVec2 {
    block.place(at, block.frame.picture.viewer.flat(spot.at))
}

/// The ways in which one measures from a start, as far as they are none into the picture.
fn ways_of(block: &Block<'_>, spot: &PlanSpot) -> Vec<DVec2> {
    let viewer = &block.frame.picture.viewer;
    let ways = spot.kind.ways().iter();
    let ways = ways.map(|way| viewer.flat(spot.at + *way) - viewer.flat(spot.at));
    let ways = ways.filter(|way| way.length() > 0.5);
    ways.filter_map(DVec2::try_normalize).collect()
}

/// Keeps the marks in a view whose lower left corner is `at` free of what is written later, as far as that has room beside them.
pub(super) fn keep_free(canvas: &mut Canvas<'_>, block: &Block<'_>, at: DVec2, spots: &[PlanSpot]) {
    for spot in spots {
        let half = match spot.kind {
            SpotKind::Sling => RADIUS,
            SpotKind::Centre => CROSS,
            // Its line and arrow are read also where a number stands beside them.
            SpotKind::Start(_) => continue,
        };
        let place = place_of(block, at, spot);
        canvas.keep_ring(place - half, place + half);
    }
}

/// Draws the marks into a view whose lower left corner is `at`.
pub(super) fn mark(canvas: &mut Canvas<'_>, block: &Block<'_>, at: DVec2, spots: &[PlanSpot]) {
    for (number, spot) in (1..).zip(spots) {
        let place = place_of(block, at, spot);
        let name = Named::plain(&format!("spot/{number}"));
        canvas.begin(ThingKind::Spot, Moves::Not, name);
        match &spot.kind {
            SpotKind::Sling => {
                canvas.line(LineKind::Visible, circle(place, RADIUS));
                canvas.dot(place);
            }
            SpotKind::Centre => {
                canvas.line(LineKind::Visible, circle(place, RADIUS));
                for way in [DVec2::X, DVec2::Y].map(|way| way * CROSS) {
                    canvas.line(LineKind::Visible, vec![place - way, place + way]);
                }
            }
            SpotKind::Start(_) => {
                for way in ways_of(block, spot) {
                    let [half, long] = START;
                    let (side, tip) = (way.perp(), place + way * long);
                    canvas.line(
                        LineKind::Visible,
                        vec![place - side * half, place + side * half],
                    );
                    canvas.line(LineKind::Visible, vec![place, tip]);
                    let barb = |side: DVec2| tip - way * HEAD + side * HEAD / 2.0;
                    canvas.line(LineKind::Visible, vec![barb(side), tip, barb(-side)]);
                }
            }
        }
    }
    canvas.draw_as(None);
}

/// Writes the texts of the spots into a view whose lower left corner is `at`, each beside its mark. If that place is taken, a line leads
/// there from farther off.
pub(super) fn name(canvas: &mut Canvas<'_>, block: &Block<'_>, at: DVec2, spots: &[PlanSpot]) {
    for (number, spot) in (1..).zip(spots) {
        let is_start = matches!(spot.kind, SpotKind::Start(_));
        if is_start && ways_of(block, spot).is_empty() {
            continue;
        }
        let place = place_of(block, at, spot);
        let text = canvas.faces.fit(&clean(&spot.text), TEXT, true, LONGEST);
        let half = DVec2::new(canvas.faces.width(&text, TEXT, true), TEXT) / 2.0;
        let mark = match spot.kind {
            SpotKind::Centre => CROSS,
            _ => RADIUS,
        };
        let ways = [
            DVec2::new(0.0, 1.0),
            DVec2::new(1.0, 1.0),
            DVec2::new(-1.0, 1.0),
            DVec2::new(1.0, 0.0),
            DVec2::new(-1.0, 0.0),
            DVec2::new(1.0, -1.0),
            DVec2::new(-1.0, -1.0),
            DVec2::new(0.0, -1.0),
        ];
        let find = |canvas: &Canvas<'_>| {
            let mut best: Option<(f64, DVec2, Option<[DVec2; 2]>)> = None;
            for (step, away) in AWAY.into_iter().enumerate() {
                for way in ways {
                    let middle = place + way * (half + mark + away);
                    let Some(cost) = canvas.cost(middle, half) else {
                        continue;
                    };
                    // The line begins at the ring and ends before the text.
                    let nearest = place.clamp(middle - half - 0.6, middle + half + 0.6);
                    let towards = (nearest - place).normalize_or_zero();
                    let line = [place + towards * (mark + 0.2), nearest];
                    let is_led = step > 0;
                    if is_led && canvas.hits_text(line[0] + towards * 0.1, line[1]) {
                        continue;
                    }
                    // Rather over a line, which is interrupted there, than far away.
                    let cost = cost + if is_led { 6.0 + away } else { 0.0 };
                    if best.is_none_or(|best| cost < best.0) {
                        best = Some((cost, middle, is_led.then_some(line)));
                    }
                }
            }
            best
        };
        let name = Named::plain(&format!("spot/{number}/text"));
        canvas.begin(ThingKind::SpotText, Moves::Freely, name);
        match canvas.beside_rings(find) {
            Some((_, middle, line)) => {
                // Loads are read from it: no line may look like a figure.
                canvas.clear(middle - half - 0.5, middle + half + 0.5);
                if let Some(line) = line {
                    canvas.line_from(LineKind::Dimension, line.to_vec(), &[None]);
                }
                canvas.text(middle - half, false, TEXT, true, &text);
            }
            None => canvas.sheet.leave_out(NoRoom::Text(text.clone())),
        }
    }
    canvas.draw_as(None);
}
