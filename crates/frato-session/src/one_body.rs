//! Whether what a cut leaves of a timber still hangs together, told without its solid.
//!
//! What is left of a timber between planes is convex. Tools that touch each other form a group, and a group that touches
//! neither the plane of the cut nor another one adds no body that the timber did not have. So each group at the plane is
//! looked at alone.

use frato_geom::{Convex, Cut, DVec3, Plane, Shape};
use frato_timber::PartCut;
use frato_timber::wood::sides;

use crate::splitting::TOLERANCE;

/// By how much a tool counts as larger than it is, so that a skin of wood holds nothing together (mm).
const SKIN: f64 = 0.01;

/// A round tool is taken as one with flat sides that lie inside the round by less than this share of its radius.
const ROUND: f64 = 0.01;

/// Of more pieces than this the solid is quicker: each is compared with the others. A bore alone gives up to 26.
const MOST_PIECES: usize = 60;

/// What a cut takes out of a timber.
pub(crate) struct Tool<'a> {
    pub cut: &'a PartCut,
    /// All looking into it.
    sides: Vec<Plane>,
    gone: Convex,
    /// Whether the sides are the tool itself, and do not only stand for it.
    is_exact: bool,
}

impl<'a> Tool<'a> {
    /// `None` if it takes nothing out of this wood.
    pub fn of(cut: &'a PartCut, wood: &Convex) -> Option<Self> {
        let Cut::Remove(shape) = &cut.cut else {
            return None;
        };
        let (flat, is_exact) = sides(shape);
        let (more, is_exact) = match shape {
            Shape::Cylinder { radius, .. } => (radius * ROUND + SKIN, true),
            _ => (SKIN, is_exact),
        };
        let wider = flat.iter().filter_map(|side| {
            let inwards = side.away.try_normalize()?;
            Plane::new(side.point - inwards * more, inwards).ok()
        });
        let sides: Vec<Plane> = wider.collect();
        let gone = within(&sides, wood)?;
        Some(Self {
            cut,
            sides,
            gone,
            is_exact,
        })
    }

    fn is_at(&self, point: DVec3, normal: DVec3) -> bool {
        let mut sides = self.gone.corners().iter();
        let mut others = sides.clone();
        let side = |corner: &DVec3| (*corner - point).dot(normal);
        sides.any(|corner| side(corner) < TOLERANCE)
            && others.any(|corner| side(corner) > -TOLERANCE)
    }
}

fn within(sides: &[Plane], wood: &Convex) -> Option<Convex> {
    let mut sides = sides.iter();
    sides.try_fold(wood.clone(), |wood, side| wood.in_front(side))
}

/// Takes the first, all that it reaches, all that those reach and so on out of the list.
fn reached<T>(first: T, left: &mut Vec<T>, meets: impl Fn(&T, &T) -> bool) -> Vec<T> {
    let (mut found, mut open) = (Vec::new(), vec![first]);
    while let Some(next) = open.pop() {
        let (more, rest) = std::mem::take(left)
            .into_iter()
            .partition::<Vec<T>, _>(|other| meets(&next, other));
        *left = rest;
        open.extend(more);
        found.push(next);
    }
    found
}

/// The tools that touch a plane, each with all that it reaches.
pub(crate) fn groups_at<'t, 'a>(
    tools: &'t [Tool<'a>],
    (point, normal): (DVec3, DVec3),
) -> Vec<Vec<&'t Tool<'a>>> {
    let mut left: Vec<&Tool> = tools.iter().collect();
    let mut groups = Vec::new();
    while let Some(at) = left.iter().position(|tool| tool.is_at(point, normal)) {
        let first = left.swap_remove(at);
        let meets = |a: &&Tool, b: &&Tool| within(&b.sides, &a.gone).is_some();
        groups.push(reached(first, &mut left, meets));
    }
    groups
}

/// Whether this wood is surely still one body without what these tools take. `false` also means: ask the solid.
pub(crate) fn hangs_together(wood: &Convex, tools: &[&Tool]) -> bool {
    let mut pieces = vec![wood.clone()];
    for tool in tools {
        if !tool.is_exact {
            return false;
        }
        let mut next = Vec::new();
        for piece in pieces {
            if within(&tool.sides, &piece).is_none() {
                next.push(piece);
            } else {
                // They overlap, each being all that lies beyond one of the sides.
                next.extend(tool.sides.iter().filter_map(|side| piece.behind(side)));
            }
            if next.len() > MOST_PIECES {
                return false;
            }
        }
        pieces = next;
    }
    let Some(first) = pieces.pop() else {
        return false;
    };
    let overlap = |a: &Convex, b: &Convex| {
        let mut around = b.planes();
        around
            .try_fold(a.clone(), |rest, plane| rest.behind(&plane))
            .is_some()
    };
    reached(first, &mut pieces, overlap);
    pieces.is_empty()
}
