//! What the rules mean for one wall: which boards there are, where the frame lies, and how the size of the
//! frame and that of the rough opening depend on each other.

use std::ops::RangeInclusive;

use crate::error::{Measure, Result, WindowError};
use crate::model::{
    BarLayout, Bars, Board, BoxPlace, Gaps, Host, Installation, Kind, LayerIs, Place, Unit, Wanted,
};

/// Lengths that differ by less are the same.
pub(crate) const EPS: f64 = 1e-6;
/// What would be thinner than this is not made.
pub(crate) const LEAST: f64 = 5.0;
/// The usual gap below a window, which leaves room for its sills.
const USUAL_BELOW: f64 = 30.0;
/// The usual thickness of boards and of the inner sill.
const USUAL_BOARD: f64 = 20.0;
/// The usual thickness of an outer sill of metal.
const USUAL_METAL: f64 = 2.0;
/// The sill gets a timber under it if at least this much of the wall lies in front of the frame.
const WORTH_WEDGE: f64 = 30.0;
/// A layer lies right before the frame if there is not more between them.
const NEAR: f64 = 5.0;
/// The least and the largest side of a frame.
const SMALLEST: f64 = 200.0;
const LARGEST: f64 = 6000.0;
/// A leaf that slides needs this width with the fixed one beside it.
const SMALLEST_SLIDING: f64 = 600.0;
/// So many panes one leaf has at most in one direction.
const LARGEST_GAP: f64 = 300.0;
/// The least depth of a shutter box.
const LEAST_BOX: f64 = 20.0;
const MAX_LAYERS: usize = 16;

/// The gaps at the sides that are usual. What lies beyond is worth a remark.
pub const USUAL_GAPS: RangeInclusive<f64> = 5.0..=40.0;

/// The shutter box across the wall.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BoxRoom {
    pub inner: f64,
    pub outer: f64,
    pub height: f64,
    pub place: BoxPlace,
}

/// The rules worked out for one wall. Depths count from the inner face, thicknesses are nought for what is
/// not made.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Layout {
    /// The inner and the outer face of the studs.
    pub studs: (f64, f64),
    /// The outer face of the wall.
    pub face: f64,
    /// The inner and the outer face of the frame.
    pub inner: f64,
    pub outer: f64,
    pub outer_board: f64,
    pub outer_sill: f64,
    pub wedge: bool,
    pub inner_board: f64,
    pub inner_sill: f64,
    /// How deep the surround is.
    pub surround: f64,
    pub shutter: Option<BoxRoom>,
    tan: f64,
    cos: f64,
    tuck: f64,
}

fn thickness(board: Board, made: bool, usual: f64) -> f64 {
    match board {
        Board::ByWall if made => usual,
        Board::ByWall => 0.0,
        Board::Thick(thickness) => thickness,
    }
}

fn is_wanted(wanted: Wanted, by_wall: bool) -> bool {
    match wanted {
        Wanted::ByWall => by_wall,
        Wanted::Yes => true,
        Wanted::No => false,
    }
}

impl Layout {
    pub fn new(unit: &Unit, rules: &Installation, host: &Host) -> Result<Self> {
        check(unit, rules, host)?;
        let first = host.layers.iter().position(|l| l.is == LayerIs::Studs);
        let up_to =
            |count: usize| -> f64 { host.layers.iter().take(count).map(|l| l.thickness).sum() };
        let face = up_to(host.layers.len());
        let studs = first.map_or((0.0, face), |index| (up_to(index), up_to(index + 1)));
        let (before, behind) = match first {
            Some(index) => (index, host.layers.len() - index - 1),
            None => (0, 0),
        };
        let has_battens = host
            .layers
            .iter()
            .rev()
            .take(behind)
            .any(|layer| layer.is == LayerIs::Battens);

        let setback = match rules.place {
            Place::Flush => 0.0,
            Place::Middle => (studs.1 - studs.0 - unit.depth) / 2.0,
            Place::Front => -unit.depth,
            Place::Setback(setback) => setback,
        };
        let outer = studs.1 - setback;
        let inner = outer - unit.depth;
        // At least a part of the frame lies in the wall.
        let (least, most) = (studs.1 - face, studs.1 - studs.0 - LEAST);
        if setback < least - EPS || setback > most + EPS {
            return Err(WindowError::Place { least, most });
        }

        let is_window = unit.kind == Kind::Window;
        let is_deep = |depth: f64| depth >= LEAST - EPS;
        let made = |thick: f64, depth: f64| if is_deep(depth) { thick } else { 0.0 };
        let (outside, inside) = (&rules.outside, &rules.inside);
        let sill = |board, by_wall, usual| match is_window {
            true => thickness(board, by_wall, usual),
            false => 0.0,
        };
        let outer_sill = sill(outside.sill, behind > 0, USUAL_METAL);
        let inner_sill = sill(inside.sill, before > 0, USUAL_BOARD);
        let middle = f64::midpoint(inner, outer);
        let surround = is_wanted(rules.surround.made, middle > studs.1) && is_deep(outer - studs.1);
        let shutter = match rules.shutter {
            None => None,
            Some(shutter) => {
                let (from, to) = match shutter.place {
                    BoxPlace::OverFrame => (outer - shutter.depth, outer),
                    BoxPlace::BeforeLintel => {
                        let from = outer.max(studs.1);
                        (from, from + shutter.depth)
                    }
                };
                if from < -EPS || to > face + EPS {
                    let most = match shutter.place {
                        BoxPlace::OverFrame => outer,
                        BoxPlace::BeforeLintel => face - outer.max(studs.1),
                    };
                    return Err(if most < LEAST_BOX {
                        WindowError::NoRoomForBox
                    } else {
                        WindowError::DeepBox { most }
                    });
                }
                Some(BoxRoom {
                    inner: from,
                    outer: to,
                    height: shutter.height,
                    place: shutter.place,
                })
            }
        };
        Ok(Self {
            studs,
            face,
            inner,
            outer,
            outer_board: made(
                thickness(outside.reveal, has_battens, USUAL_BOARD),
                face - outer,
            ),
            outer_sill,
            wedge: outer_sill > 0.0
                && is_wanted(outside.wedge, face - outer >= WORTH_WEDGE - EPS)
                && is_deep(face - outer),
            inner_board: made(thickness(inside.reveal, before > 0, USUAL_BOARD), inner),
            inner_sill: made(inner_sill, inner + inside.overhang),
            surround: if surround { outer - studs.1 } else { 0.0 },
            shutter,
            tan: outside.slope.tan(),
            cos: outside.slope.cos(),
            tuck: outside.tuck,
        })
    }

    /// How much higher the box on the frame makes the opening.
    pub fn box_height(&self) -> f64 {
        match self.shutter {
            Some(room) if room.place == BoxPlace::OverFrame => room.height,
            _ => 0.0,
        }
    }

    /// The lower side of the outer sill below the lower edge of the frame, at a depth of the wall.
    pub fn drop(&self, depth: f64) -> f64 {
        (self.tuck + depth - self.outer) * self.tan + self.outer_sill / self.cos
    }

    /// The upper side of the outer sill below the lower edge of the frame.
    pub fn slope_at(&self, depth: f64) -> f64 {
        (self.tuck + depth - self.outer) * self.tan
    }

    /// The least gap below the frame.
    fn needed(&self) -> f64 {
        let least = if self.wedge { LEAST } else { 0.0 };
        let outside = if self.outer_sill > 0.0 {
            self.drop(self.face.max(self.outer)) + least
        } else {
            0.0
        };
        outside.max(self.inner_sill)
    }

    fn below(&self, unit: &Unit, rules: &Installation) -> Result<f64> {
        let needed = self.needed();
        match rules.gaps.bottom {
            Some(gap) if gap < needed - EPS => Err(WindowError::GapBelow {
                needed: needed.ceil(),
            }),
            Some(gap) => Ok(gap),
            None if unit.kind == Kind::Door => Ok(0.0),
            None => Ok(((needed / 5.0 - EPS).ceil() * 5.0).max(USUAL_BELOW)),
        }
    }

    /// Whether layers in front of the studs lie on the frame.
    pub fn is_covered(&self) -> bool {
        self.outer >= self.studs.1 - NEAR
    }
}

fn check(unit: &Unit, rules: &Installation, host: &Host) -> Result<()> {
    let within = |value: f64, least: f64, most: f64, what: Measure| {
        if !value.is_finite() {
            return Err(WindowError::NotFinite);
        }
        let is_in = (least - EPS..=most + EPS).contains(&value);
        let refused = WindowError::Measure { what, least, most };
        is_in.then_some(()).ok_or(refused)
    };
    let size = |value| within(value, 1.0, 100_000.0, Measure::Opening);
    let fine = host.layers.len() <= MAX_LAYERS
        && !host.layers.is_empty()
        && host.layers.iter().all(|layer| {
            layer.thickness.is_finite() && layer.thickness > 0.0 && layer.thickness <= 5000.0
        });
    if !fine {
        return Err(WindowError::Host);
    }
    size(host.width)?;
    size(host.height)?;
    within(unit.depth, 40.0, 200.0, Measure::Depth)?;
    within(f64::from(unit.leaves), 1.0, 2.0, Measure::Leaves)?;
    if let Some(threshold) = unit.threshold {
        within(threshold, 10.0, 100.0, Measure::Threshold)?;
    }
    if let Some(bars) = &unit.bars {
        within(bars.width, 10.0, 100.0, Measure::BarWidth)?;
        if let BarLayout::At { upright, level } = &bars.layout
            && upright.iter().chain(level).any(|at| !at.is_finite())
        {
            return Err(WindowError::NotFinite);
        }
        for count in bars.layout.panes() {
            within(count, 1.0, Bars::MOST_PANES, Measure::Panes)?;
        }
    }
    let gaps = &rules.gaps;
    for gap in [gaps.sides, gaps.top, gaps.bottom.unwrap_or(0.0)] {
        within(gap, 0.0, LARGEST_GAP, Measure::Gap)?;
    }
    let (outside, inside) = (&rules.outside, &rules.inside);
    for cover in [outside.cover, inside.cover] {
        within(cover, 0.0, 200.0, Measure::Cover)?;
    }
    let own = [outside.sheets, outside.facade, inside.sheets, inside.lining];
    for cover in own.into_iter().flatten() {
        within(cover, -300.0, 200.0, Measure::Cover)?;
    }
    for board in [outside.reveal, outside.sill, inside.reveal, inside.sill] {
        if let Board::Thick(thickness) = board {
            within(thickness, 0.0, 100.0, Measure::Board)?;
        }
    }
    within(outside.clear, 0.0, 100.0, Measure::Board)?;
    let steepest = 30_f64.to_radians();
    within(outside.slope, 0.0, steepest, Measure::Slope)?;
    for length in [outside.overhang, inside.overhang, inside.ears] {
        within(length, 0.0, 500.0, Measure::Overhang)?;
    }
    within(outside.tuck, 0.0, unit.depth, Measure::Tuck)?;
    within(rules.support.length, 20.0, 1000.0, Measure::Support)?;
    within(rules.surround.width, 20.0, 300.0, Measure::Surround)?;
    if let Some(shutter) = rules.shutter {
        within(shutter.height, 50.0, 800.0, Measure::Shutter)?;
        within(shutter.depth, LEAST_BOX, 800.0, Measure::Shutter)?;
    }
    if let Place::Setback(setback) = rules.place {
        within(setback, -5000.0, 5000.0, Measure::Gap)?;
    }
    Ok(())
}

fn least_width(unit: &Unit) -> f64 {
    if unit.slides() {
        SMALLEST_SLIDING
    } else {
        SMALLEST
    }
}

fn check_frame(unit: &Unit, [width, height]: [f64; 2]) -> Result<[f64; 2]> {
    if unit.slides() && (SMALLEST..SMALLEST_SLIDING - EPS).contains(&width) {
        return Err(WindowError::Measure {
            what: Measure::SlidingFrame,
            least: SMALLEST_SLIDING,
            most: LARGEST,
        });
    }
    let fits = |size: f64| (SMALLEST - EPS..=LARGEST + EPS).contains(&size);
    if fits(width) && fits(height) {
        Ok([width, height])
    } else {
        Err(WindowError::Measure {
            what: Measure::Frame,
            least: SMALLEST,
            most: LARGEST,
        })
    }
}

/// The outer size of the frame that goes into the opening of the host with the gaps of the rules. The size of the
/// unit does not count.
pub fn frame_for(unit: &Unit, rules: &Installation, host: &Host) -> Result<[f64; 2]> {
    let layout = Layout::new(unit, rules, host)?;
    let below = layout.below(unit, rules)?;
    let gaps = &rules.gaps;
    let size = [
        host.width - 2.0 * gaps.sides,
        host.height - gaps.top - below - layout.box_height(),
    ];
    let opening_of = |[width, height]: [f64; 2]| {
        let height = height + gaps.top + below + layout.box_height();
        (width + 2.0 * gaps.sides, height)
    };
    check_frame(unit, size).map_err(|_| {
        let least = [least_width(unit), SMALLEST];
        if size.iter().zip(least).any(|(side, least)| *side < least) {
            let (width, height) = opening_of(least);
            return WindowError::SmallOpening { width, height };
        }
        let (width, height) = opening_of([LARGEST; 2]);
        WindowError::LargeOpening {
            width,
            height,
            frame: LARGEST,
        }
    })
}

/// The rough opening that the frame of the unit needs with the gaps of the rules. The opening of the host does
/// not count.
pub fn opening_for(unit: &Unit, rules: &Installation, host: &Host) -> Result<[f64; 2]> {
    let layout = Layout::new(unit, rules, host)?;
    let [width, height] = check_frame(unit, [unit.width, unit.height])?;
    let below = layout.below(unit, rules)?;
    let gaps = &rules.gaps;
    Ok([
        width + 2.0 * gaps.sides,
        height + gaps.top + below + layout.box_height(),
    ])
}

/// The gaps that are left between the frame of the unit and the opening of the host: at the sides in halves, and
/// what is left in the height above the frame.
pub fn gaps_for(unit: &Unit, rules: &Installation, host: &Host) -> Result<Gaps> {
    let fit = fit(unit, rules, host)?;
    if fit.sides.max(fit.top) > LARGEST_GAP + EPS {
        return Err(WindowError::LooseFrame {
            width: unit.width + 2.0 * LARGEST_GAP,
            height: host.height - fit.top + LARGEST_GAP,
            gap: LARGEST_GAP,
        });
    }
    Ok(Gaps {
        sides: fit.sides,
        top: fit.top,
        bottom: rules.gaps.bottom,
    })
}

/// The gaps as they are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub sides: f64,
    /// Between the frame, or the box on it, and the lintel.
    pub top: f64,
    pub bottom: f64,
    /// From the inner face of the wall to that of the frame.
    pub inner: f64,
}

/// As [`gaps_for`], with the gap below the frame worked out.
pub fn fit(unit: &Unit, rules: &Installation, host: &Host) -> Result<Fit> {
    fit_in(&Layout::new(unit, rules, host)?, unit, rules, host)
}

pub(crate) fn fit_in(
    layout: &Layout,
    unit: &Unit,
    rules: &Installation,
    host: &Host,
) -> Result<Fit> {
    let [width, height] = check_frame(unit, [unit.width, unit.height])?;
    let bottom = layout.below(unit, rules)?;
    let least = height + bottom + layout.box_height();
    let (sides, top) = ((host.width - width) / 2.0, host.height - least);
    if sides < -EPS || top < -EPS {
        return Err(WindowError::SmallOpening {
            width: width.ceil(),
            height: least.ceil(),
        });
    }
    Ok(Fit {
        sides: sides.max(0.0),
        top: top.max(0.0),
        bottom,
        inner: layout.inner,
    })
}
