//! The bought window as a simple picture: frame, casements, panes with their bars, a handle and how it opens. Its real profiles are
//! those of the joiner.

use frato_geom::{DVec2, DVec3};

use crate::build::{OUT, Parts, RIGHT, UP};
use crate::error::{Result, WindowError};
use crate::model::{BarKind, BarLayout, Bars, Hand, Opens, Unit};
use crate::output::{Role, rectangle};
use crate::sizes::EPS;

/// Seen from the front.
const FRAME: f64 = 70.0;
const CASEMENT: f64 = 75.0;
/// Between a casement and the frame or the other casement.
const PLAY: f64 = 4.0;
/// So much nearer to the room lies the casement than the frame.
const PROUD: f64 = 15.0;
const PANE: f64 = 28.0;
const LEAF: f64 = 68.0;
/// Between the leaf of a door and the floor.
const DOOR_FOOT: f64 = 5.0;
/// Length, height over the casement and width of a handle.
const HANDLE: [f64; 3] = [130.0, 40.0, 30.0];
/// Over the lower edge of a door.
const DOOR_HANDLE: f64 = 1050.0;

/// How far a glued bar stands out of the pane.
const GLUED: f64 = 10.0;
/// So much glass is left between two bars and beside them.
const LEAST_GLASS: f64 = 50.0;

const WOOD: &str = "";

/// A rectangle in the wall, seen from inside.
#[derive(Clone, Copy)]
struct Field {
    low: DVec2,
    high: DVec2,
}

impl Field {
    fn inset(self, by: f64) -> Self {
        Self {
            low: self.low + by,
            high: self.high - by,
        }
    }

    fn corners(self) -> Vec<DVec2> {
        rectangle(self.low, self.high)
    }

    fn middle(self) -> DVec2 {
        self.low.midpoint(self.high)
    }
}

/// Adds a flat part, whose outline runs to the right and up and which grows into the room. The grain follows the
/// longer side: that of a door leaf stands upright.
fn flat(
    parts: &mut Parts,
    what: (&str, Role, &str),
    origin: DVec3,
    (outline, hole): (Vec<DVec2>, Option<Vec<DVec2>>),
    thickness: f64,
) -> Result<()> {
    let reach = |of: fn(&DVec2) -> f64| {
        let all = || outline.iter().map(of);
        all().fold(f64::MIN, f64::max) - all().fold(f64::MAX, f64::min)
    };
    let is_upright = reach(|p| p.y) > reach(|p| p.x);
    let holes: Vec<Vec<DVec2>> = hole.into_iter().collect();
    if !is_upright {
        return parts.board(what, (origin, RIGHT, UP), (outline, holes), thickness);
    }
    let turn = |points: Vec<DVec2>| points.iter().map(|p| DVec2::new(p.y, -p.x)).collect();
    let holes = holes.into_iter().map(turn).collect();
    parts.board(
        what,
        (origin, UP, -RIGHT),
        (turn(outline), holes),
        thickness,
    )
}

/// The stretches of glass between bars across a pane, from its lower end.
fn stretches(length: f64, panes: u8, places: Option<&[f64]>, bar: f64) -> Option<Vec<(f64, f64)>> {
    let stretches: Vec<(f64, f64)> = if let Some(places) = places {
        let mut places = places.to_vec();
        places.sort_by(f64::total_cmp);
        let starts = places.iter().map(|at| at + bar / 2.0);
        let ends = places.iter().map(|at| at - bar / 2.0);
        let starts = std::iter::once(0.0).chain(starts);
        starts.zip(ends.chain([length])).collect()
    } else {
        let count = f64::from(panes.max(1));
        let clear = (length - (count - 1.0) * bar) / count;
        let starts = (0..panes.max(1)).map(|index| f64::from(index) * (clear + bar));
        starts.map(|from| (from, from + clear)).collect()
    };
    let is_whole = stretches.len() == 1;
    let is_wide = |(from, to): &(f64, f64)| is_whole || to - from >= LEAST_GLASS - EPS;
    stretches.iter().all(is_wide).then_some(stretches)
}

/// The parts of one window, drawn from the lower left corner of its frame.
struct Drawing<'a> {
    unit: &'a Unit,
    left: f64,
    bottom: f64,
    parts: &'a mut Parts,
}

impl Drawing<'_> {
    fn at(&self, depth: f64) -> DVec3 {
        DVec3::new(self.left, depth, self.bottom)
    }

    /// The glass in a field with its bars, in the middle of a casement or frame that is `deep` and has its outer face at
    /// `outer`.
    fn glass(&mut self, number: u8, field: Field, (outer, deep): (f64, f64)) -> Result<()> {
        let thick = PANE.min(deep / 2.0);
        let face = outer - (deep - thick) / 2.0;
        let Some(bars) = &self.unit.bars else {
            let key = format!("pane{number}");
            return self.pane(&key, field, face, thick);
        };
        let size = field.high - field.low;
        let refused = WindowError::TightBars {
            width: size.x,
            height: size.y,
            least: LEAST_GLASS,
        };
        let Bars { layout, width, .. } = bars;
        let (panes, places) = match layout {
            BarLayout::Panes(panes) => (*panes, [None, None]),
            BarLayout::At { upright, level } => {
                ([1, 1], [Some(upright.as_slice()), Some(level.as_slice())])
            }
        };
        let across = stretches(size.x, panes[0], places[0], *width);
        let up = stretches(size.y, panes[1], places[1], *width);
        let (Some(across), Some(up)) = (across, up) else {
            return Err(refused);
        };
        let part = |(left, right): (f64, f64), (low, high): (f64, f64)| Field {
            low: field.low + DVec2::new(left, low),
            high: field.low + DVec2::new(right, high),
        };
        // The upright ones run through, the level ones go from one to the next.
        let between = |all: &[(f64, f64)]| -> Vec<(f64, f64)> {
            let next = all.iter().skip(1);
            all.iter()
                .zip(next)
                .map(|(own, next)| (own.1, next.0))
                .collect()
        };
        let whole = (0.0, size.y);
        let mut pieces: Vec<Field> = between(&across).iter().map(|at| part(*at, whole)).collect();
        for height in between(&up) {
            pieces.extend(across.iter().map(|at| part(*at, height)));
        }
        let kind = bars.kind;
        if kind == BarKind::Glued {
            self.pane(&format!("pane{number}"), field, face, thick)?;
        } else {
            let panes = up
                .iter()
                .flat_map(|up| across.iter().map(|at| part(*at, *up)));
            for (index, pane) in panes.enumerate() {
                let key = format!("pane{number}-{}", index + 1);
                self.pane(&key, pane, face, thick)?;
            }
        }
        let glued = GLUED.min((deep - thick) / 2.0);
        for (index, piece) in pieces.into_iter().enumerate() {
            let own = format!("{number}-{}", index + 1);
            let shape = || (piece.corners(), None);
            match kind {
                BarKind::Dividing => {
                    let key = format!("bar{own}");
                    let what = (key.as_str(), Role::Bar, WOOD);
                    let from = self.at(outer);
                    flat(self.parts, what, from, shape(), deep)?;
                }
                BarKind::Glued => {
                    let sides = [("bar", face + glued), ("inner-bar", face - thick)];
                    for (word, depth) in sides {
                        let key = format!("{word}{own}");
                        let what = (key.as_str(), Role::Bar, WOOD);
                        let from = self.at(depth);
                        flat(self.parts, what, from, shape(), glued)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn pane(&mut self, key: &str, field: Field, face: f64, thick: f64) -> Result<()> {
        let from = self.at(face);
        let what = (key, Role::Pane, "Glas");
        flat(self.parts, what, from, (field.corners(), None), thick)
    }

    /// A casement with its glass, whose profile is so wide.
    fn casement(
        &mut self,
        number: u8,
        own: Field,
        profile: f64,
        (outer, deep): (f64, f64),
    ) -> Result<()> {
        let pane = own.inset(profile);
        let shape = (own.corners(), Some(pane.corners()));
        let key = format!("sash{number}");
        let what = (key.as_str(), Role::Casement, WOOD);
        let from = self.at(outer);
        flat(self.parts, what, from, shape, deep)?;
        self.glass(number, pane, (outer, deep))
    }

    /// An upright handle around this place, or as far over the lower edge as it needs.
    fn handle(&mut self, (x, y): (f64, f64), lowest: f64, room_side: f64) -> Result<()> {
        let [long, high, wide] = HANDLE;
        let corner = DVec3::new(
            self.left + x - wide / 2.0,
            room_side,
            self.bottom + (y - long / 2.0).max(lowest),
        );
        let what = ("handle", Role::Handle, "Metall");
        let place = (corner, UP, -OUT);
        self.parts.timber(what, place, [long, high, wide], None)
    }

    /// How high the handle of a leaf is.
    fn handle_height(&self, leaf: Field) -> f64 {
        let middle = leaf.middle().y;
        if self.unit.is_door() {
            DOOR_HANDLE.min(middle.max(leaf.high.y / 2.0) + 200.0)
        } else {
            middle
        }
    }

    /// Two leaves that overlap in the middle by the profile of a casement, each in its half of the frame: the fixed one
    /// outside, the one that slides inside.
    fn sliding(&mut self, opening: Field, profile: f64, outer: f64) -> Result<Vec<Vec<DVec3>>> {
        let half = (opening.high.x - opening.low.x + profile) / 2.0;
        let deep = (self.unit.depth - PLAY) / 2.0;
        let mut symbols = Vec::new();
        for (number, hand) in [(1, Hand::Left), (2, Hand::Right)] {
            let (from, to) = match hand {
                Hand::Left => (opening.low.x, opening.low.x + half),
                Hand::Right => (opening.high.x - half, opening.high.x),
            };
            let own = Field {
                low: DVec2::new(from, opening.low.y),
                high: DVec2::new(to, opening.high.y),
            };
            let own = own.inset(PLAY);
            let moves = hand == self.unit.hinge;
            let face = if moves { outer - deep - PLAY } else { outer };
            self.casement(number, own, profile, (face, deep))?;
            if !moves {
                continue;
            }
            // It closes against the frame, and there the handle is.
            let (x, way) = match hand {
                Hand::Left => (own.low.x + profile / 2.0, 1.0),
                Hand::Right => (own.high.x - profile / 2.0, -1.0),
            };
            let height = self.handle_height(own);
            self.handle((x, height), own.low.y, outer - self.unit.depth)?;
            let reach = (own.high.x - own.low.x) / 4.0;
            let head = (reach / 3.0).min(80.0);
            let middle = own.middle();
            let arrow = [
                (-reach, 0.0),
                (reach, 0.0),
                (reach - head, head / 2.0),
                (reach, 0.0),
                (reach - head, -head / 2.0),
                // Whoever closes the line goes back over it.
                (reach, 0.0),
            ];
            let base = self.at(outer);
            let arrow =
                arrow.map(|(x, y)| base + DVec3::new(middle.x + way * x, 0.0, middle.y + y));
            symbols.push(arrow.to_vec());
        }
        Ok(symbols)
    }
}

/// Draws the window with the lower left corner of its frame at `left` and `bottom`, its outer face at the depth
/// `outer`. The answer are the symbols.
pub(crate) fn draw(
    unit: &Unit,
    (left, bottom, outer): (f64, f64, f64),
    parts: &mut Parts,
) -> Result<Vec<Vec<DVec3>>> {
    let mut drawing = Drawing {
        unit,
        left,
        bottom,
        parts,
    };
    let frame = Field {
        low: DVec2::ZERO,
        high: DVec2::new(unit.width, unit.height),
    };
    let leaves = f64::from(unit.leaves_across().max(1));
    // Small windows have thinner profiles, so that something of the pane is left.
    let scale = ((unit.width / leaves).min(unit.height) / 500.0).min(1.0);
    let profile = CASEMENT * scale;
    let mut opening = frame.inset(FRAME * scale);
    let is_solid = !unit.is_glazed();
    let (outline, hole) = if is_solid {
        let (low, high) = (opening.low, opening.high);
        let legs = vec![
            frame.low,
            DVec2::new(low.x, 0.0),
            DVec2::new(low.x, high.y),
            high,
            DVec2::new(high.x, 0.0),
            DVec2::new(frame.high.x, 0.0),
            frame.high,
            DVec2::new(0.0, frame.high.y),
        ];
        (legs, None)
    } else {
        opening.low.y = unit.built_threshold().unwrap_or(opening.low.y);
        (frame.corners(), Some(opening.corners()))
    };
    let what = ("frame", Role::Frame, WOOD);
    let from = drawing.at(outer);
    flat(drawing.parts, what, from, (outline, hole), unit.depth)?;

    if unit.slides() {
        return drawing.sliding(opening, profile, outer);
    }
    if unit.opens == Opens::Fixed && !is_solid {
        drawing.glass(1, opening, (outer, unit.depth))?;
        return Ok(Vec::new());
    }

    let mut symbols = Vec::new();
    let width = (opening.high.x - opening.low.x) / leaves;
    for index in 0..unit.leaves.max(1) {
        let number = index + 1;
        let from = opening.low.x + f64::from(index) * width;
        // Two casements hang at the outer sides and meet in the middle.
        let hinge = match (unit.leaves, index) {
            (2.., 0) => Hand::Left,
            (2.., _) => Hand::Right,
            _ => unit.hinge,
        };
        let own = Field {
            low: DVec2::new(from, if is_solid { DOOR_FOOT } else { opening.low.y }),
            high: DVec2::new(from + width, opening.high.y),
        };
        let mut own = own.inset(PLAY);
        let is_first = unit.leaves < 2 || hinge == unit.hinge;
        let room_side = if is_solid {
            own.low.y = DOOR_FOOT;
            let thick = LEAF.min(unit.depth);
            let from = drawing.at(outer - (unit.depth - thick));
            let key = format!("leaf{number}");
            let what = (key.as_str(), Role::Leaf, WOOD);
            flat(drawing.parts, what, from, (own.corners(), None), thick)?;
            outer - unit.depth
        } else {
            drawing.casement(number, own, profile, (outer - PROUD, unit.depth))?;
            outer - PROUD - unit.depth
        };
        let (hinges, tip) = match hinge {
            Hand::Left => (own.low.x, own.high.x),
            Hand::Right => (own.high.x, own.low.x),
        };
        let middle = own.middle();
        let mut symbol = |corners: [DVec2; 3]| {
            let points = corners.map(|p| DVec3::new(left + p.x, outer, bottom + p.y));
            symbols.push(points.to_vec());
        };
        if unit.opens != Opens::Tilt || is_solid {
            symbol([
                DVec2::new(hinges, own.low.y),
                DVec2::new(tip, middle.y),
                DVec2::new(hinges, own.high.y),
            ]);
        }
        // Of two casements only the one that opens first tilts.
        let tilts = matches!(unit.opens, Opens::Tilt | Opens::TiltTurn);
        if tilts && is_first && !is_solid {
            symbol([
                own.low,
                DVec2::new(middle.x, own.high.y),
                DVec2::new(own.high.x, own.low.y),
            ]);
        }
        if is_first {
            let half = profile / 2.0;
            let place = if unit.opens == Opens::Tilt && !is_solid {
                (middle.x, own.high.y - half - HANDLE[0] / 2.0)
            } else {
                let x = tip + (hinges - tip).signum() * half;
                (x, drawing.handle_height(own))
            };
            drawing.handle(place, own.low.y, room_side)?;
        }
    }
    Ok(symbols)
}
