//! The timbers across the ends of the joists: a rim ("Randbohlen") along every side that joists end at, or without one
//! the edge joists along the sides that are askew to the others.

use frato_geom::{DVec2, DVec3, GeomError};

use crate::area::{EPS, EXACT, LEVEL, Place, nexts};
use crate::division::Cells;
use crate::joists::{Layout, Timber};
use crate::output::{End, EndCut, Member, Role};
use crate::plan::{Floor, PieceJoint, Section};
use crate::sides::Sides;
use crate::walls::joints;

/// A strip along one side that a timber fills.
struct Strip {
    /// Its outer edge, in the way of the outline.
    from: DVec2,
    to: DVec2,
    /// How far its inner edge is ahead of that at both ends.
    ahead: [f64; 2],
    width: f64,
    role: Role,
    name: String,
}

/// Where the strips beside a side meet before its own ends, that one runs out in a point.
fn strips(floor: &Floor, sides: &Sides) -> Vec<Strip> {
    let lines = nexts(&sides.outer.corners).zip(nexts(&sides.inner.corners));
    let lines = lines.zip(&sides.all);
    let lines = lines.filter(|(_, side)| side.width > 0.0 && !side.is_end);
    let mut out = Vec::new();
    for (((from, to), (behind_from, behind_to)), side) in lines {
        let (role, count) = match floor.rules.rim {
            Some(_) => (Role::Rim, 1),
            None => (Role::Edge, floor.rules.edge_count()),
        };
        let along = (to - from).normalize_or(DVec2::X);
        let slope = |way: DVec2| way.dot(along) / way.dot(along.perp());
        let slopes = [slope(behind_from - from), slope(behind_to - to)];
        let width = side.width / f64::from(count);
        for (number, letter) in (0..count).zip(["", "b"]) {
            let corner = |corner: DVec2, slope: f64| {
                corner + (along.perp() + along * slope) * width * f64::from(number)
            };
            let (from, to) = (corner(from, slopes[0]), corner(to, slopes[1]));
            if (to - from).dot(along) < 1.0 || !slopes.iter().all(|slope| slope.is_finite()) {
                continue;
            }
            let side = side.number;
            out.push(Strip {
                from,
                to,
                ahead: slopes.map(|slope| slope * width),
                width,
                role,
                name: match role {
                    Role::Rim => format!("s{side}/rim"),
                    _ => format!("s{side}/joist{letter}"),
                },
            });
        }
    }
    out
}

pub(crate) fn rim(
    floor: &Floor,
    sides: &Sides,
    place: &Place,
    layout: &Layout,
    cells: &Cells,
) -> Result<Vec<Member>, GeomError> {
    let mut members = Vec::new();
    let is_beside = floor.rules.joint == PieceJoint::Beside;
    for strip in strips(floor, sides) {
        let Strip {
            from,
            to,
            ahead,
            width,
            ..
        } = strip;
        let section = Section {
            width,
            height: floor.rules.joist.height,
        };
        let along = (to - from).normalize_or(DVec2::X);
        let length = to.distance(from);
        let (first, last) = (ahead[0].min(0.0), length + ahead[1].max(0.0));
        // Of joists whose pieces lie side by side only one of them is there.
        let reach = (width + LEVEL) / along.x.abs().max(EXACT);
        let is_met = |timber: &Timber| {
            let y = from.y + along.y * (timber.middle - from.x) / along.x;
            let [low, high] = timber.y_at(timber.middle);
            low - reach < y && y < high + reach
        };
        // Pieces meet at the middle of a joist.
        let mut middles: Vec<f64> = layout
            .timbers
            .iter()
            .filter(|timber| !timber.is_across && (!is_beside || is_met(timber)))
            .map(|timber| (timber.middle - from.x) / along.x)
            .filter(|at| *at > first + EPS && *at < last - EPS)
            .collect();
        middles.sort_by(f64::total_cmp);
        // It ends where elements do, and in between it may need pieces.
        let mut stops: Vec<f64> = cells.crossings(from, along).collect();
        stops.retain(|at| *at > first + EPS && *at < last - EPS);
        stops.sort_by(f64::total_cmp);
        let mut start = first;
        for stop in stops.into_iter().chain([last]) {
            let inside = middles.iter().copied();
            let inside = inside.filter(|at| *at > start && *at < stop);
            let inside: Vec<(f64, f64)> = inside.map(|at| (at, 0.0)).collect();
            let ends = joints(start, stop, floor.rules.longest, &inside);
            let middle = from + along * f64::midpoint(start, stop) + along.perp() * width / 2.0;
            let element = cells.at(middle);
            let name = element.and_then(|element| cells.cells.get(element));
            let name = name.map_or("", |cell| cell.name.as_str());
            let name = match name {
                "" => strip.name.clone(),
                name => format!("{}/{name}", strip.name),
            };
            for (number, end) in ends.into_iter().chain([stop]).enumerate() {
                let mut cuts = Vec::new();
                for (which, ahead, at, is_there) in [
                    (End::Start, ahead[0], 0.0, start == first),
                    (End::End, ahead[1], length, end == last),
                ] {
                    if is_there && ahead.abs() > EXACT {
                        let out = if which == End::Start { -1.0 } else { 1.0 };
                        cuts.push(EndCut {
                            end: which,
                            point: DVec3::new(at - start, 0.0, 0.0),
                            normal: DVec3::new(width, -ahead, 0.0).normalize_or_zero() * out,
                        });
                    }
                }
                members.push(Member {
                    key: match number {
                        0 => name.clone(),
                        _ => format!("{name}+{number}"),
                    },
                    role: strip.role,
                    frame: place.frame_along(from + along * start, 0.0, along)?,
                    length: end - start,
                    section,
                    cuts,
                    layer: None,
                    element,
                });
                start = end;
            }
        }
    }
    Ok(members)
}
