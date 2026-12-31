//! What a dimension on a plan says shorter than it is, because it lies askew to the view: a wall of 4000 that is turned
//! by 23° is 3682 long from the front. The number stays as it is seen, and this tells the true one.
//!
//! What is measured has a true length only along a timber. So it is looked for an edge or an axis of the parts that the
//! points hang on, which is seen along the line. Points that lie at other depths of a view square to the timbers say
//! nothing.

use frato_command::{Message, plural};
use frato_drawing::{Sheet, SheetView};
use frato_geom::{DVec2, DVec3};

use super::anchor::{Anchor, Away, Scene};
use super::own::{Angle, Between, Dimension, Kind};
use super::words::{listed, quoted};
use crate::tied::SAME_PLACE;

/// Lengths that differ by more are other ones, in mm, and angles, in degrees.
const OTHER_LENGTH: f64 = 0.5;
const OTHER_ANGLE: f64 = 0.1;
/// Two ways are the same if they part by less, as the sine of the angle.
const ALIKE: f64 = 1e-3;
/// And a way lies in the plane of the view if it leaves that by less.
const LEVEL: f64 = 1e-4;

/// The directions of a view.
#[derive(Clone, Copy)]
pub(super) struct Ways {
    pub right: DVec3,
    pub up: DVec3,
}

impl Ways {
    pub fn of(view: &SheetView) -> Self {
        Self {
            right: view.right,
            up: view.up,
        }
    }

    pub(super) fn flat(self, way: DVec3) -> DVec2 {
        DVec2::new(way.dot(self.right), way.dot(self.up))
    }

    /// Whether it looks level, so that heights are upright on the paper.
    fn is_elevation(self) -> bool {
        self.up.z > 1.0 - 1e-6
    }

    /// The part of a way that a line along `along` can measure: only its level part for a level line, since a height is
    /// always as long as it looks.
    fn within(self, way: DVec3, along: DVec2) -> Option<DVec3> {
        let is_level = self.is_elevation() && along.y.abs() < ALIKE;
        let own = if is_level {
            DVec3::new(way.x, way.y, 0.0)
        } else {
            way
        };
        let own = own.try_normalize()?;
        let seen = self.flat(own).try_normalize()?;
        (seen.perp_dot(along).abs() < ALIKE).then_some(own * seen.dot(along).signum())
    }

    fn is_askew(self, way: DVec3) -> bool {
        way.dot(self.right.cross(self.up)).abs() > LEVEL
    }
}

/// What is measured between two points that hang on something: as it is seen, and as it is.
pub(super) enum Shortened {
    /// All lengths of the chain, in mm.
    Lengths(Vec<f64>),
    /// In degrees.
    Angle(f64),
}

impl Shortened {
    /// All of them as numbers, for a program.
    pub fn sizes(&self) -> Vec<f64> {
        let all = match self {
            Self::Lengths(all) => all.clone(),
            Self::Angle(own) => vec![*own],
        };
        all.into_iter()
            .map(|own| (own * 100.0).round() / 100.0)
            .collect()
    }
}

/// The directions of the parts that a point hangs on.
fn axes(own: &Anchor, scene: Scene<'_>) -> Vec<DVec3> {
    let parts = own.parts().into_iter();
    let frames = parts.filter_map(|id| Some(&scene.model.element(id)?.frame));
    frames
        .flat_map(|frame| [frame.x(), frame.y(), frame.z()])
        .collect()
}

type Stations<'a> = (DVec2, Vec<(f64, DVec3, &'a Anchor)>);

/// The same stations in paper order for a notice and the comparison with the true lengths.
pub(super) fn stations(
    own: &Dimension,
    ways: Ways,
    at: impl Fn(&Anchor) -> Result<DVec3, Away>,
) -> Result<Stations<'_>, Away> {
    let edge = own.edge_with(&at)?;
    let edge = edge.map(|edge| edge.map(|at| ways.flat(at)));
    let Some([along, _]) = own.way.ways(edge) else {
        return Err(Away::Piece);
    };
    let mut feet: Vec<(f64, DVec3, &Anchor)> = Vec::new();
    for (point, at) in own.points_with(at)? {
        feet.push((ways.flat(at).dot(along), at, &point.place));
    }
    feet.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Points in one place along the line are one, as on the sheet.
    feet.dedup_by(|next, kept| next.0 - kept.0 < SAME_PLACE);
    if own.overall && feet.len() > 2 {
        let last = feet.pop();
        feet.truncate(1);
        feet.extend(last);
    }
    Ok((along, feet))
}

/// The true lengths of a dimension, if any of them is another one than it seems.
fn of_dimension(own: &Dimension, ways: Ways, scene: Scene<'_>) -> Result<Option<Shortened>, Away> {
    let (along, feet) = stations(own, ways, |place| place.now(scene))?;
    let mut is_other = false;
    let pairs = feet.iter().zip(feet.iter().skip(1));
    let lengths = pairs.map(|((from, a, one), (to, b, other))| {
        let seen = to - from;
        let normal = ways.right.cross(ways.up);
        let depth = (*b - *a).dot(normal);
        if depth.abs() < SAME_PLACE {
            return seen;
        }
        let others = axes(other, scene);
        let shared = axes(one, scene).into_iter().filter(|way| {
            let mut others = others.iter();
            others.any(|other| other.cross(*way).length() < ALIKE)
        });
        // Opposite corners of the same timber can be a whole section
        // width apart. For different timbers a shared twist alone says
        // nothing: the spacing must also follow the axis in line and depth.
        let same =
            matches!((one.parts().as_slice(), other.parts().as_slice()), ([a], [b]) if a == b);
        let span = DVec2::new(seen, depth);
        let way = shared
            .filter_map(|way| ways.within(way, along))
            .find(|way| {
                let axis = DVec2::new(ways.flat(*way).dot(along), way.dot(normal));
                same || axis.perp_dot(span).abs() < ALIKE * span.length()
            });
        let way = way.filter(|way| ways.is_askew(*way));
        let is = way.map_or(seen, |way| (*b - *a).dot(way).abs());
        is_other |= (is - seen).abs() > OTHER_LENGTH;
        is
    });
    let lengths = lengths.collect();
    Ok(is_other.then_some(Shortened::Lengths(lengths)))
}

/// The true size of an angle, if it is another one than it seems.
fn of_angle(own: &Angle, ways: Ways, scene: Scene<'_>) -> Result<Option<Shortened>, Away> {
    let points = own.points.iter().map(|place| place.now(scene));
    let points = points.collect::<Result<Vec<DVec3>, Away>>()?;
    let Some(angle) = own.at_points(&points) else {
        return Ok(None);
    };
    let Some((_, sides)) = angle.sides(|at| ways.flat(at)) else {
        return Ok(None);
    };
    // The way of the timber that is seen along a side, of the parts that its points hang on.
    let along = |side: DVec2, places: &[Anchor]| {
        let axes = places.iter().flat_map(|place| axes(place, scene));
        let mut ways = axes.filter_map(|way| {
            let seen = ways.flat(way).try_normalize()?;
            (seen.perp_dot(side).abs() < ALIKE).then(|| way * seen.dot(side).signum())
        });
        ways.next()
    };
    let true_ways = match (own.between, own.points.as_slice()) {
        (Between::Level | Between::Plumb, edge) if ways.is_elevation() => {
            let [against, side] = sides;
            along(side, edge).and_then(|way| {
                let level = DVec3::new(way.x, way.y, 0.0).try_normalize();
                let against = match own.between {
                    Between::Plumb => DVec3::Z * against.y.signum(),
                    _ => {
                        let level = level?;
                        level * (ways.flat(level).dot(against)).signum()
                    }
                };
                Some([against, way])
            })
        }
        (Between::Points, [a, tip, b]) => {
            let [one, other] = sides;
            let one = along(one, std::slice::from_ref(a))
                .or_else(|| along(one, std::slice::from_ref(tip)));
            let other = along(other, std::slice::from_ref(b))
                .or_else(|| along(other, std::slice::from_ref(tip)));
            one.zip(other).map(|(one, other)| [one, other])
        }
        (Between::Edges, [a, b, c, d]) => {
            let [one, other] = sides;
            let one = along(one, &[a.clone(), b.clone()]);
            let other = along(other, &[c.clone(), d.clone()]);
            one.zip(other).map(|(one, other)| [one, other])
        }
        _ => None,
    };
    let Some([one, other]) = true_ways else {
        return Ok(None);
    };
    let is = one.angle_between(other).to_degrees();
    let seen = sides[0].angle_to(sides[1]).abs().to_degrees();
    Ok(((is - seen).abs() > OTHER_ANGLE).then_some(Shortened::Angle(is)))
}

/// The true sizes of a dimension or an angle that says less or more than that. None if it says what is, or sleeps.
pub(super) fn shortened(own: &Kind, ways: Ways, scene: Scene<'_>) -> Option<Shortened> {
    let found = match own {
        Kind::Dimension(own) => of_dimension(own, ways, scene),
        Kind::Angle(own) => of_angle(own, ways, scene),
        _ => Ok(None),
    };
    found.ok().flatten()
}

/// Views in which no timber lies square to where one looks from, so that all their lengths are shortened.
pub(super) fn said_of_views(sheet: &Sheet) -> Option<Message> {
    let names: Vec<&str> = sheet.askew.iter().map(String::as_str).collect();
    let (en, de) = quoted(&names);
    let count = names.len();
    (count > 0).then(|| {
        Message::new(
            format!(
                "{en} {}, so that lengths in {} are drawn shorter than they are.",
                plural(
                    count,
                    "sees all of its timber askew",
                    "see all of their timber askew"
                ),
                plural(count, "it", "them"),
            ),
            format!(
                "{de} {} nur schräg stehendes Holz, Längen sind darin verkürzt.",
                plural(count, "zeigt", "zeigen"),
            ),
        )
    })
}

/// Dimensions and angles that say less than what is, with their true sizes.
pub(super) fn said_of_own(names: &[Message]) -> Option<Message> {
    let (en, de) = listed(names);
    (!names.is_empty()).then(|| {
        Message::new(
            format!("Seen shortened, because the timbers lie askew to the view: {en}."),
            format!("Verkürzt zu sehen, weil die Hölzer schräg zur Ansicht liegen: {de}."),
        )
    })
}
