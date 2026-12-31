//! What the boards and battens on the rafters lie on: how far their ends reach beyond the last support, and how far
//! apart the supports are. Measured on the finished parts, whatever rule laid them.

use frato_geom::{DVec3, Frame};
use frato_wall::LayerRole;

use crate::error::Note;
use crate::faces::{Solid, solids};
use crate::framing::{Framing, Role};
use crate::layers::{Covering, EDGE, LaidOn, LayerPlace, RoofLayers};

/// No board and no batten ends further beyond its last support than this.
pub const LONGEST_END: f64 = 100.0;
/// A hip rafter that is not backed, or a valley rafter, may lie this much below a board on it.
const BELOW: f64 = 100.0;
const TOUCH: f64 = 1.0;
/// A strip of boarding that is narrower lies on the timbers with one edge or stands over their ends, as the last one below a
/// ridge. Nobody puts a timber under it, so it is not counted.
const NARROW: f64 = 60.0;

/// How a board or a batten lies.
#[derive(Debug, Clone, PartialEq)]
pub struct Bearing {
    pub key: String,
    pub on: LaidOn,
    pub layer: LayerPlace,
    pub length: f64,
    pub width: f64,
    /// How far both ends reach beyond the last support.
    pub ends: [f64; 2],
    /// The longest stretch between two supports.
    pub widest: f64,
    /// The end that reaches further.
    pub place: DVec3,
}

impl Bearing {
    /// Whether it is a batten along a cheek or a valley of a dormer. It lies on the boards and across the rafters.
    pub fn is_along_edge(&self) -> bool {
        let name = self.key.rsplit('/').next();
        name.is_some_and(|name| name.starts_with(EDGE))
    }

    /// How far the end that reaches further is free.
    pub fn free(&self) -> f64 {
        self.ends[0].max(self.ends[1])
    }
}

/// A part whose bearing is asked for.
struct Piece<'a> {
    key: &'a str,
    on: LaidOn,
    layer: LayerPlace,
    /// X runs along it, Z out of the roof. The origin lies in its underside.
    frame: Frame,
    /// From where to where it lies along X, and its middle line across that.
    along: [f64; 2],
    across: f64,
    /// Half of how wide a board is: under its middle that is too long between two timbers it may lie on a header with its edge.
    half: f64,
    width: f64,
}

/// How all boards and battens above the rafters lie: battens across the slope on the battens below them, all others on
/// the timbers.
pub fn bearings(framing: &Framing, covering: &Covering, layers: &RoofLayers) -> Vec<Bearing> {
    let timbers = solids(framing, |member| {
        member.role.carries_roof() || member.role == Role::ValleyBoard
    });
    let role = |index: usize| layers.above.get(index).map(|layer| layer.role);
    let low = |index: usize| -> f64 {
        let below = layers.above.iter().take(index);
        below.map(|layer| layer.thickness).sum()
    };
    // What the battens of a layer lie on, if on other battens.
    let under = |index: usize| {
        let mut below = (0..index).rev();
        let is_part = |index: &usize| role(*index) != Some(LayerRole::Membrane);
        let below = below.find(is_part);
        below.filter(|below| {
            role(index) == Some(LayerRole::BattensHorizontal)
                && role(*below) == Some(LayerRole::BattensVertical)
        })
    };
    let battens = covering.battens.iter().map(|batten| Piece {
        key: &batten.key,
        on: batten.on,
        layer: batten.layer,
        frame: batten.frame,
        along: [0.0, batten.length],
        across: batten.section.width / 2.0,
        half: TOUCH,
        width: batten.section.width,
    });
    let boards = covering.sheets.iter().filter_map(|sheet| {
        let LayerPlace::Above(index) = sheet.layer else {
            return None;
        };
        role(index).filter(|role| *role == LayerRole::Boards)?;
        let ring = sheet.outline.outer();
        let (low, high) = ring.iter().fold((f64::MAX, f64::MIN), |(low, high), c| {
            (low.min(c.y), high.max(c.y))
        });
        let across = f64::midpoint(low, high);
        let nexts = ring.iter().cycle().skip(1);
        let cuts = ring.iter().zip(nexts).filter_map(|(a, b)| {
            let share = (across - a.y) / (b.y - a.y);
            ((a.y > across) != (b.y > across)).then_some(a.x + (b.x - a.x) * share)
        });
        let along = cuts.fold([f64::MAX, f64::MIN], |[low, high], x| {
            [low.min(x), high.max(x)]
        });
        Some(Piece {
            key: &sheet.key,
            on: sheet.on,
            layer: sheet.layer,
            frame: sheet.frame,
            along,
            across,
            half: (high - low) / 2.0,
            width: high - low,
        })
    });
    let carriers = covering.battens.iter().filter_map(|batten| {
        let body = Solid::batten(batten)?;
        Some((batten.on, batten.layer, body))
    });
    let carriers: Vec<(LaidOn, LayerPlace, Solid)> = carriers.collect();
    let pieces = battens.chain(boards).filter_map(|piece| {
        let LayerPlace::Above(index) = piece.layer else {
            return None;
        };
        let below = under(index).map(LayerPlace::Above);
        let held = |half: f64| {
            let wide = [piece.across - half, piece.across + half];
            let lies = |body: &Solid, deep| body.under(&piece.frame, piece.along, wide, deep);
            let mut held: Vec<[f64; 2]> = if let Some(below) = below {
                let own = carriers.iter();
                let own = own.filter(|(on, layer, _)| *on == piece.on && *layer == below);
                own.filter_map(|(.., body)| lies(body, [-10.0, 0.0]))
                    .collect()
            } else {
                let top = -low(index);
                let own = timbers.iter();
                own.filter_map(|body| lies(body, [top - BELOW, top]))
                    .collect()
            };
            held.sort_by(|a, b| a[0].total_cmp(&b[0]));
            held
        };
        let [from, to] = piece.along;
        // Up to where it is held, where that begins, and the widest gap from there on.
        let walk = |held: Vec<[f64; 2]>| {
            let start = (from, None, 0.0_f64);
            held.into_iter()
                .fold(start, |(at, first, widest), [low, high]| {
                    let gap = if first.is_some() { low - at } else { 0.0 };
                    (at.max(high), first.or(Some(low - from)), widest.max(gap))
                })
        };
        let (at, first, _) = walk(held(TOUCH));
        let (.., widest) = walk(held(piece.half));
        let ends = match first {
            Some(first) => [first.max(0.0), (to - at).max(0.0)],
            None => [to - from; 2],
        };
        let far = if ends[0] > ends[1] { from } else { to };
        Some(Bearing {
            key: piece.key.to_owned(),
            on: piece.on,
            layer: piece.layer,
            length: to - from,
            width: piece.width,
            ends,
            widest,
            place: piece
                .frame
                .point_to_world(DVec3::new(far, piece.across, 0.0)),
        })
    });
    pieces.collect()
}

/// Says how many boards and battens end too far beyond their last support, and where.
pub(crate) fn loose_ends(
    framing: &Framing,
    covering: &Covering,
    layers: &RoofLayers,
) -> Option<Note> {
    let role = |place: LayerPlace| match place {
        LayerPlace::Above(index) => layers.above.get(index).map(|layer| layer.role),
        LayerPlace::Between(_) | LayerPlace::Below(_) => None,
    };
    let loose = bearings(framing, covering, layers).into_iter();
    let loose = loose.filter(|own| own.free() > LONGEST_END + TOUCH && !own.is_along_edge());
    let (mut boards, mut battens, mut longest) = (0, 0, 0.0_f64);
    let (mut sides, mut dormers) = (Vec::new(), Vec::new());
    for own in loose {
        if role(own.layer) == Some(LayerRole::Boards) {
            if own.width < NARROW {
                continue;
            }
            boards += 1;
        } else {
            battens += 1;
        }
        longest = longest.max(own.free());
        match own.on {
            LaidOn::Ceiling => {}
            LaidOn::Side((side, _)) => sides.push(side),
            LaidOn::Dormer(dormer, _) => dormers.push(dormer),
        }
    }
    sides.sort_unstable();
    sides.dedup();
    dormers.sort_unstable();
    dormers.dedup();
    (boards + battens > 0).then_some(Note::LooseEnds {
        boards,
        battens,
        longest,
        sides,
        dormers,
    })
}
