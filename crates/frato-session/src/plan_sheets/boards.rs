//! Boards that somebody laid one by one: side by side on other timbers they are a layer, as if the program had made it.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use frato_command::{Message, plural};
use frato_drawing::Blank;
use frato_geom::{DVec3, Frame};
use frato_timber::ElementId;

use crate::constructions::Side;
use crate::engine::Plan;
use crate::session::Session;
use crate::sheets::blank_of;

/// A board or batten is no thicker than this, in mm.
pub(crate) const THICKEST: f64 = 40.0;
/// So many side by side are a layer.
pub(crate) const FEWEST: usize = 4;
/// The widest joint between two boards of a layer. What lies farther apart is no closed layer.
const JOINT: f64 = 20.0;
/// What is nearer than this touches.
const TOUCH: f64 = 2.0;
/// A building reaches farther than this from its middle to its layers; a frame that lies in one plane does not.
const BESIDE: f64 = 300.0;

/// A layer of boards laid by hand.
pub(super) struct Laid {
    pub(super) boards: Vec<ElementId>,
    pub(super) side: Side,
}

/// A timber as a box.
struct Timber {
    id: ElementId,
    frame: Frame,
    middle: DVec3,
    size: DVec3,
    is_loose: bool,
}

impl Timber {
    /// Its extent along a direction.
    fn span(&self, along: DVec3) -> (f64, f64) {
        let sides = [
            self.frame.x() * self.size.x,
            self.frame.y() * self.size.y,
            self.frame.z() * self.size.z,
        ];
        let half: f64 = sides.iter().map(|side| side.dot(along).abs()).sum::<f64>() / 2.0;
        let middle = self.middle.dot(along);
        (middle - half, middle + half)
    }

    /// The direction square to its face and its thickness, if it is a board.
    fn face(&self) -> Option<(DVec3, f64)> {
        let (thin, wide, normal) = if self.size.y < self.size.z {
            (self.size.y, self.size.z, self.frame.y())
        } else {
            (self.size.z, self.size.y, self.frame.z())
        };
        (thin <= THICKEST && wide > thin + TOUCH).then_some((normal, thin))
    }
}

/// How far two extents are apart; less than nothing if they share something.
fn gap(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0.max(b.0) - a.1.min(b.1)
}

fn hull(spans: impl Iterator<Item = (f64, f64)>) -> (f64, f64) {
    spans.fold((f64::MAX, f64::MIN), |all, own| {
        (all.0.min(own.0), all.1.max(own.1))
    })
}

/// A board with its extent across and along.
type Spans = (usize, (f64, f64), (f64, f64));

/// Boards of one thickness and direction in one plane.
struct Plane {
    normal: DVec3,
    along: DVec3,
    thickness: f64,
    at: f64,
    boards: Vec<usize>,
}

impl Plane {
    /// Its boards in groups in which each touches another one, at its side or at its end.
    fn fields(&self, timbers: &[Timber]) -> Vec<Vec<usize>> {
        let across = self.normal.cross(self.along);
        let own = self.boards.iter();
        let own = own.filter_map(|index| {
            let timber = timbers.get(*index)?;
            Some((*index, timber.span(across), timber.span(self.along)))
        });
        let mut all: Vec<Spans> = own.collect();
        all.sort_by(|a, b| a.1.0.total_cmp(&b.1.0));
        // The number of the group that each is in: that of its first board.
        let mut groups: Vec<usize> = (0..all.len()).collect();
        let first = |groups: &[usize], mut at: usize| {
            while let Some(next) = groups.get(at).copied().filter(|next| *next != at) {
                at = next;
            }
            at
        };
        for (at, (_, side, length)) in all.iter().enumerate() {
            let near = all.iter().enumerate().skip(at + 1);
            let near = near.take_while(|(_, (_, other, _))| other.0 <= side.1 + JOINT);
            for (other, (_, side_2, length_2)) in near {
                let gaps = [gap(*side, *side_2), gap(*length, *length_2)];
                if gaps.iter().all(|gap| *gap <= JOINT) && gaps.iter().any(|gap| *gap < 0.0) {
                    let (a, b) = (first(&groups, at), first(&groups, other));
                    if let Some(group) = groups.get_mut(a.max(b)) {
                        *group = a.min(b);
                    }
                }
            }
        }
        let mut fields: BTreeMap<usize, (Vec<usize>, f64, usize)> = BTreeMap::new();
        for (at, (index, side, _)) in all.iter().enumerate() {
            let own = fields.entry(first(&groups, at));
            let own = own.or_insert((Vec::new(), f64::MIN, 0));
            own.0.push(*index);
            // Boards that go on behind each other are one row.
            if side.0 > own.1 + TOUCH {
                own.1 = side.0;
                own.2 += 1;
            }
        }
        let fields = fields.into_values();
        let fields = fields.filter(|(.., rows)| *rows >= FEWEST);
        fields.map(|(boards, ..)| boards).collect()
    }
}

/// Finds the layers among timbers.
fn layers(timbers: &[Timber]) -> Vec<Laid> {
    let mut planes: Vec<Plane> = Vec::new();
    for (index, timber) in timbers.iter().enumerate() {
        let Some((normal, thickness)) = timber.face().filter(|_| timber.is_loose) else {
            continue;
        };
        let along = timber.frame.x();
        let own = planes.iter_mut().find(|plane| {
            (plane.thickness - thickness).abs() < 0.1
                && plane.normal.dot(normal).abs() > 1.0 - 1e-6
                && plane.along.dot(along).abs() > 1.0 - 1e-6
                && (plane.normal.dot(timber.middle) - plane.at).abs() < TOUCH
        });
        match own {
            Some(plane) => plane.boards.push(index),
            None => planes.push(Plane {
                normal,
                along,
                thickness,
                at: normal.dot(timber.middle),
                boards: vec![index],
            }),
        }
    }
    let mut found = Vec::new();
    let mut boards: BTreeSet<usize> = BTreeSet::new();
    for plane in &planes {
        for field in plane.fields(timbers) {
            boards.extend(&field);
            found.push((plane, field));
        }
    }
    let rest = timbers.iter().enumerate();
    let rest = rest.filter(|(index, _)| !boards.contains(index));
    let rest: Vec<&Timber> = rest.map(|(_, timber)| timber).collect();
    let whole = [DVec3::X, DVec3::Y, DVec3::Z].map(|axis| {
        let (low, high) = hull(rest.iter().map(|timber| timber.span(axis)));
        axis * f64::midpoint(low, high)
    });
    let middle: DVec3 = whole.into_iter().sum();
    let laid = found.into_iter().filter_map(|(plane, field)| {
        let away = away_from(plane, &field, timbers)?;
        let own = field.iter().filter_map(|index| timbers.get(*index));
        Some(Laid {
            side: side_of(away, away.dot(plane.normal) * plane.at - middle.dot(away)),
            boards: own.map(|timber| timber.id).collect(),
        })
    });
    laid.collect()
}

/// From the timbers that a field of boards lies on towards the boards, or none if it lies on nothing.
fn away_from(plane: &Plane, field: &[usize], timbers: &[Timber]) -> Option<DVec3> {
    let across = plane.normal.cross(plane.along);
    let spans = [plane.along, across].map(|axis| {
        let own = field.iter().filter_map(|index| timbers.get(*index));
        (axis, hull(own.map(|timber| timber.span(axis))))
    });
    let half = plane.thickness / 2.0;
    let slab = (plane.at - half, plane.at + half);
    let mut below = 0i64;
    let mut has_one = false;
    for timber in timbers {
        let own = timber.span(plane.normal);
        let is_at = gap(own, slab) <= TOUCH
            && (own.0 < slab.0 - TOUCH || own.1 > slab.1 + TOUCH)
            && spans
                .iter()
                .all(|(axis, span)| gap(timber.span(*axis), *span) < 0.0);
        if is_at {
            has_one = true;
            below += if f64::midpoint(own.0, own.1) < plane.at {
                1
            } else {
                -1
            };
        }
    }
    has_one.then_some(if below < 0 {
        -plane.normal
    } else {
        plane.normal
    })
}

/// Whether a layer is on the inner side, by the way from its timbers and how far that leads out of the middle of all.
fn side_of(away: DVec3, out: f64) -> Side {
    let inside = if away.z.abs() > 0.3 {
        // The upper side of a floor or a roof is the outer one.
        away.z < 0.0
    } else if out.abs() > BESIDE {
        out < 0.0
    } else {
        // A frame by itself is seen from its front, see `analyse`.
        away.y > 1e-9 || (away.y.abs() <= 1e-9 && away.x > 0.0)
    };
    Side {
        inside,
        outward: if inside { -away } else { away },
    }
}

impl Session {
    /// The layers of boards laid one by one in the whole drawing.
    pub(super) fn laid_boards(&self, plan: &Plan) -> Vec<Laid> {
        let doc = self.history.state();
        let bought = doc.bought();
        let owned: HashSet<ElementId> = doc.constructions.owners().into_keys().collect();
        let timbers = doc.model.elements().filter_map(|(id, element)| {
            let is_loose = !owned.contains(&id);
            let planned = plan.part(id).filter(|_| doc.is_built(id, &bought))?;
            let (blank, start) = blank_of(&planned.part);
            if is_loose && !matches!(blank, Blank::Rect { .. } | Blank::Round { .. }) {
                return None;
            }
            let bounds = blank.bounds();
            let middle = (bounds.min + bounds.max) / 2.0 - DVec3::X * start;
            Some(Timber {
                id,
                frame: element.frame,
                middle: element.frame.point_to_world(middle),
                size: bounds.max - bounds.min,
                is_loose: is_loose && matches!(blank, Blank::Rect { .. }),
            })
        });
        let timbers: Vec<Timber> = timbers.collect();
        // Most drawings have no loose board.
        let boards = timbers.iter().filter(|own| own.is_loose);
        if boards.filter(|own| own.face().is_some()).count() < FEWEST {
            return Vec::new();
        }
        layers(&timbers)
    }
}

/// Says that boards are missing from the plan of the framing.
pub(super) fn said_left_out(count: usize) -> Message {
    Message::new(
        format!(
            "{count} {} side by side like a layer and {} left out of the plan of the framing. layers=all draws {} as well.",
            plural(
                count,
                "board laid one by one lies",
                "boards laid one by one lie"
            ),
            plural(count, "is", "are"),
            plural(count, "it", "them"),
        ),
        format!(
            "{count} einzeln verlegte {} nebeneinander wie eine Schalung und {} auf dem Plan der Hölzer. „inhalt=alles“ zeichnet sie mit.",
            plural(count, "Brett liegt", "Bretter liegen"),
            plural(count, "fehlt", "fehlen"),
        ),
    )
}
