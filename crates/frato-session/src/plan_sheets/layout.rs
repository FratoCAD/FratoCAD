//! Which views and sections a set of parts gets, told from the corners of its parts.
//!
//! `auto` looks at the corners of all blanks. If one extent is a small part of the second largest,
//! the parts lie in a plane: an upright one is a truss (beams only) or a wall (with panels, or all of
//! one wall of the document), a level one is a floor, a tilted one a wall seen square to its plane.
//! Otherwise the parts are a house. A truss or wall is seen from its front, **square to its own
//! plane**, whatever angle it stands at; the sections are cut through the middle of the set, looking
//! along its length. Those of a floor go by its timbers, along them and across. The parts of one stair
//! are seen the way it goes up: from above, cut along it, and from its foot.

use std::collections::{BTreeMap, HashMap};

use frato_command::CommandError;
use frato_drawing::{Blank, Dimensions, Direction, PlanPart, PlanView};
use frato_geom::{Aabb, DVec3, Frame};
use serde::{Deserialize, Serialize};

use crate::params::bad;
use crate::plan_marks::{Own, marks_for, rafters_by_hand, without_place};

/// A set of parts is flat if its smallest extent is at most this share of the middle one.
const FLAT: f64 = 0.3;
/// Parts that stand upright and are at least so long are none of a floor, in mm.
const STUD: f64 = 1000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum SetKind {
    Truss,
    Wall,
    Floor,
    House,
    /// An element of a roof.
    Slope,
    Stair,
    /// One window, see `window_sheet.rs`.
    Window,
}

/// How a set of parts lies.
#[derive(Debug, Clone, Copy)]
pub(super) struct Layout {
    pub(super) kind: SetKind,
    /// Towards the viewer of the front.
    pub(super) normal: DVec3,
    /// Horizontal, in the plane of the parts.
    pub(super) along: DVec3,
    /// In the plane, square to `along`: level for floors, up the slope of a roof.
    across: DVec3,
    centre: DVec3,
    /// Those of a stair, each from its start.
    flights: [Option<Frame>; 2],
}

/// Second moments of a cloud of points.
struct Moments {
    xx: f64,
    xy: f64,
    xz: f64,
    yy: f64,
    yz: f64,
    zz: f64,
}

impl Moments {
    fn of(points: &[DVec3]) -> Self {
        let n = points.len().max(1) as f64;
        let mean = points.iter().fold(DVec3::ZERO, |sum, p| sum + *p) / n;
        let mut m = Self {
            xx: 0.0,
            xy: 0.0,
            xz: 0.0,
            yy: 0.0,
            yz: 0.0,
            zz: 0.0,
        };
        for point in points {
            let d = *point - mean;
            m.xx += d.x * d.x;
            m.xy += d.x * d.y;
            m.xz += d.x * d.z;
            m.yy += d.y * d.y;
            m.yz += d.y * d.z;
            m.zz += d.z * d.z;
        }
        m
    }

    fn apply(&self, v: DVec3) -> DVec3 {
        DVec3::new(
            self.xx * v.x + self.xy * v.y + self.xz * v.z,
            self.xy * v.x + self.yy * v.y + self.yz * v.z,
            self.xz * v.x + self.yz * v.y + self.zz * v.z,
        )
    }

    /// The direction of most spread, and how much, by power iteration; `away` is left out.
    fn dominant(&self, away: Option<(DVec3, f64)>) -> (DVec3, f64) {
        let mut v = DVec3::new(0.61, 0.52, 0.43).normalize();
        let mut size = 0.0;
        for _ in 0..200 {
            let mut next = self.apply(v);
            if let Some((axis, weight)) = away {
                next -= axis * (weight * axis.dot(v));
            }
            size = next.length();
            match next.try_normalize() {
                Some(unit) => v = unit,
                None => return (v, 0.0),
            }
        }
        (v, size)
    }
}

fn corners(part: &PlanPart) -> impl Iterator<Item = DVec3> + '_ {
    let Aabb { min, max } = part.blank.bounds();
    (0..8_u8).map(move |i| {
        let pick = |bit: u8, low: f64, high: f64| if i & bit == 0 { low } else { high };
        let local = DVec3::new(
            pick(1, min.x, max.x),
            pick(2, min.y, max.y),
            pick(4, min.z, max.z),
        );
        part.frame.point_to_world(local)
    })
}

fn extent(points: &[DVec3], along: DVec3) -> f64 {
    let (low, high) = points.iter().fold((f64::MAX, f64::MIN), |(low, high), p| {
        let at = p.dot(along);
        (low.min(at), high.max(at))
    });
    (high - low).max(0.0)
}

fn horizontal(v: DVec3) -> Option<DVec3> {
    DVec3::new(v.x, v.y, 0.0).try_normalize()
}

/// The level direction that most of the timbers run in or square to, by their lengths. In a floor the
/// spread of the corners is often as wide one way as the other; openings and short joists then turn
/// it to any side, too far for [`snap`].
fn timber_axis(parts: &[PlanPart]) -> Option<DVec3> {
    // By the angle to X in tenths of a degree, a quarter turn being the same direction.
    let mut axes: BTreeMap<i64, (f64, DVec3)> = BTreeMap::new();
    for part in parts {
        let (Blank::Rect { length, .. } | Blank::Round { length, .. }) = &part.blank else {
            continue;
        };
        let Some(axis) = horizontal(part.frame.x()) else {
            continue;
        };
        let tenths = (axis.y.atan2(axis.x).to_degrees() * 10.0).round() as i64;
        let entry = axes.entry(tenths.rem_euclid(900)).or_insert((0.0, axis));
        entry.0 += length;
    }
    let most = axes.into_values().max_by(|a, b| a.0.total_cmp(&b.0));
    most.map(|(_, axis)| axis)
}

/// The axis of a part that lies nearest to `axis`, which was found from the moments of the corners.
/// An unsymmetrical set (a door on one side, battens on one) turns the moments by a fraction of a
/// degree, but its timbers stand exactly: the frame axis that most of the volume shares, within five
/// degrees of `axis`, is the true one. Without such an axis, `axis` stays.
fn snap(parts: &[PlanPart], axis: DVec3) -> DVec3 {
    const NEAR: f64 = 0.9961; // cos 5 degrees
    let mut buckets: HashMap<[i64; 3], (f64, DVec3)> = HashMap::new();
    for part in parts {
        let size = part.blank.bounds().max - part.blank.bounds().min;
        let volume = size.x * size.y * size.z;
        for v in [part.frame.x(), part.frame.y(), part.frame.z()] {
            let v = if v.dot(axis) < 0.0 { -v } else { v };
            if v.dot(axis) < NEAR {
                continue;
            }
            let key = [
                (v.x * 1e5).round() as i64,
                (v.y * 1e5).round() as i64,
                (v.z * 1e5).round() as i64,
            ];
            let entry = buckets.entry(key).or_insert((0.0, v));
            entry.0 += volume;
        }
    }
    buckets
        .into_values()
        .max_by(|a, b| {
            let nearness = a.1.dot(axis).total_cmp(&b.1.dot(axis));
            a.0.total_cmp(&b.0).then(nearness)
        })
        .map_or(axis, |(_, found)| found)
}

/// How the parts lie. `wall` says that they are the parts of one wall.
pub(super) fn analyse(parts: &[PlanPart], wall: bool) -> Option<Layout> {
    let points: Vec<DVec3> = parts.iter().flat_map(corners).collect();
    let bounds = Aabb::around(points.iter().copied())?;
    let centre = (bounds.min + bounds.max) / 2.0;
    let moments = Moments::of(&points);
    let (first, weight) = moments.dominant(None);
    let (second, _) = moments.dominant(Some((first, weight)));
    let third = first.cross(second).try_normalize()?;
    let mut axes = [
        (first, extent(&points, first)),
        (second, extent(&points, second)),
        (third, extent(&points, third)),
    ];
    axes.sort_by(|a, b| b.1.total_cmp(&a.1));
    let [(long_axis, _), (_, middle), (thin, thinnest)] = axes;
    let (long_axis, thin) = (snap(parts, long_axis), snap(parts, thin));
    let has_panel = parts
        .iter()
        .any(|part| matches!(part.blank, Blank::Panel { .. }));
    let flat = thinnest <= FLAT * middle;
    // The walls of a wide house are flat, too.
    let stands = |part: &PlanPart| {
        let Aabb { min, max } = part.blank.bounds();
        part.frame.x().z.abs() > 0.9 && max.x - min.x >= STUD
    };
    if !flat || thin.z.abs() >= 0.85 && parts.iter().any(stands) {
        return Some(Layout::of_house(centre));
    }
    if thin.z.abs() >= 0.85 {
        return Some(Layout::of_floor(
            level_way(parts, &points, long_axis),
            centre,
        ));
    }
    let (normal, kind) = if thin.z.abs() <= 0.3 {
        let kind = if wall || has_panel {
            SetKind::Wall
        } else {
            SetKind::Truss
        };
        (horizontal(thin)?, kind)
    } else {
        (if thin.z < 0.0 { -thin } else { thin }, SetKind::Wall)
    };
    let is_upright = thin.z.abs() <= 0.3;
    Layout::of_wall(kind, normal, is_upright, centre)
}

/// The level way that parts run which lie or stand in a plane: that of most timbers, or square to it if they reach
/// farther there.
fn level_way(parts: &[PlanPart], points: &[DVec3], long_axis: DVec3) -> DVec3 {
    let along = timber_axis(parts).or_else(|| horizontal(long_axis));
    let along = along.unwrap_or(DVec3::X);
    let across = DVec3::Z.cross(along);
    if extent(points, along) >= extent(points, across) {
        along
    } else {
        across
    }
}

/// The same for a kept plan of the kind `settled`: a wall stays one when a plate of it was pulled out so far that its
/// parts do not lie in a plane any more.
pub(super) fn analyse_as(
    settled: Option<SetKind>,
    parts: &[PlanPart],
    wall: bool,
) -> Option<Layout> {
    let found = analyse(parts, wall)?;
    let Some(kind) = settled.filter(|kind| *kind != found.kind) else {
        return Some(found);
    };
    let points: Vec<DVec3> = parts.iter().flat_map(corners).collect();
    let way = level_way(parts, &points, found.along);
    match kind {
        SetKind::House => Some(Layout::of_house(found.centre)),
        SetKind::Floor => Some(Layout::of_floor(way, found.centre)),
        SetKind::Truss | SetKind::Wall => match found.kind {
            SetKind::Truss | SetKind::Wall => Some(Layout { kind, ..found }),
            _ => Layout::of_wall(kind, way.cross(DVec3::Z), true, found.centre),
        },
        // What makes them so is not told from their corners.
        SetKind::Slope | SetKind::Stair | SetKind::Window => Some(found),
    }
}

/// Named directions where they are exact, a free one otherwise.
pub(super) fn direction_of(toward: DVec3) -> Direction {
    let t = toward.normalize_or_zero();
    for (axis, direction) in [
        (DVec3::NEG_Y, Direction::Front),
        (DVec3::Y, Direction::Back),
        (DVec3::NEG_X, Direction::Left),
        (DVec3::X, Direction::Right),
        (DVec3::Z, Direction::Top),
        (DVec3::NEG_Z, Direction::Bottom),
    ] {
        if t.dot(axis) > 1.0 - 1e-9 {
            return direction;
        }
    }
    let up = if t.z.abs() > 0.999 {
        DVec3::Y
    } else {
        DVec3::Z
    };
    Direction::Free { toward: t, up }
}

pub(super) fn single(key: &str) -> Option<Direction> {
    Some(match key {
        "top" => Direction::Top,
        "front" => Direction::Front,
        "back" => Direction::Back,
        "left" => Direction::Left,
        "right" => Direction::Right,
        "bottom" => Direction::Bottom,
        "iso" | "isometric" => Direction::Isometric,
        _ => return None,
    })
}

pub(super) fn view_error(what: &'static str) -> CommandError {
    bad(
        "views",
        format!("the {what} cannot be drawn"),
        format!("{what} lässt sich nicht zeichnen"),
    )
}

pub(super) fn section_view(
    toward: DVec3,
    at: DVec3,
    depth: Option<f64>,
) -> Result<PlanView, CommandError> {
    PlanView::section(direction_of(toward), at, depth).map_err(|_| view_error("section"))
}

impl Layout {
    /// The views of a house look along the axes.
    fn of_house(centre: DVec3) -> Self {
        Self {
            kind: SetKind::House,
            normal: DVec3::NEG_Y,
            along: DVec3::X,
            across: DVec3::Y,
            centre,
            flights: [None; 2],
        }
    }

    fn of_floor(along: DVec3, centre: DVec3) -> Self {
        Self {
            kind: SetKind::Floor,
            normal: DVec3::Z,
            along,
            across: DVec3::Z.cross(along),
            centre,
            flights: [None; 2],
        }
    }

    /// A wall or a truss, square to `normal`. If it is upright, its front looks at the low Y side.
    fn of_wall(kind: SetKind, normal: DVec3, is_upright: bool, centre: DVec3) -> Option<Self> {
        let flip = is_upright && (normal.y > 1e-9 || (normal.y.abs() <= 1e-9 && normal.x > 0.0));
        let normal = if flip { -normal } else { normal };
        let along = DVec3::Z.cross(normal).try_normalize()?;
        Some(Self {
            kind,
            normal,
            along,
            across: DVec3::Z,
            centre,
            flights: [None; 2],
        })
    }

    /// An element of a roof, seen square to its slope from outside or from `inside`.
    pub(super) fn on_slope(slope: &Frame, parts: &[PlanPart], inside: bool) -> Option<Self> {
        let bounds = Aabb::around(parts.iter().flat_map(corners))?;
        Some(Self {
            kind: SetKind::Slope,
            normal: if inside { -slope.z() } else { slope.z() },
            along: slope.x(),
            across: slope.y(),
            centre: (bounds.min + bounds.max) / 2.0,
            flights: [None; 2],
        })
    }

    /// A stair by the places of its flights, seen from its right-hand side.
    pub(super) fn of_stair(flights: &[Frame], layout: Self) -> Self {
        let Some(first) = flights.first() else {
            return layout;
        };
        Self {
            kind: SetKind::Stair,
            normal: -first.y(),
            along: first.x(),
            across: DVec3::Z,
            flights: [Some(*first), flights.get(1).copied()],
            ..layout
        }
    }

    /// A railing by the way of its longest side, seen from outside.
    pub(super) fn of_railing(along: DVec3, away: DVec3, layout: Self) -> Self {
        Self {
            kind: SetKind::Wall,
            normal: away,
            along,
            across: DVec3::Z,
            ..layout
        }
    }

    /// The way up the slope of an element of a roof.
    pub(super) fn up_the_slope(&self) -> DVec3 {
        self.across
    }

    /// The views of a set; an `auto` set takes the kind from the parts.
    pub(super) fn set(
        &self,
        key: &str,
        measured: &[usize],
        parts: &[PlanPart],
        owns: &[Own],
    ) -> Result<Vec<PlanView>, CommandError> {
        let kind = match key {
            "truss" => SetKind::Truss,
            "wall" => SetKind::Wall,
            "floor" => SetKind::Floor,
            "house" => SetKind::House,
            _ => self.kind,
        };
        // Each is called by what it is on its plan, so that it is the same view when the parts were turned.
        let front = PlanView::new(direction_of(self.normal)).called("front");
        let top = PlanView::new(Direction::Top).called("top");
        let side = |toward: DVec3| {
            let view = section_view(toward, self.centre, None)?;
            Ok::<_, CommandError>(view.called("section"))
        };
        Ok(match kind {
            SetKind::Truss => vec![front, side(self.along)?],
            SetKind::Wall => vec![front, top, side(self.along)?],
            SetKind::Slope => {
                let (toward, up) = (self.normal, self.across);
                let square = PlanView::new(Direction::Free { toward, up }).called("front");
                // Its places up the slope are in the other view.
                let mut section = side(self.along)?;
                section.dimensions = Dimensions::Overall;
                vec![square, section]
            }
            SetKind::Stair => {
                let toward = DVec3::Z;
                let up = -self.normal;
                let above = match direction_of(self.along) {
                    Direction::Right => Direction::Top,
                    _ => Direction::Free { toward, up },
                };
                let mut views = vec![PlanView::new(above).called("top")];
                for flight in self.flights.iter().flatten() {
                    // Each is cut along its middle and rises to the right.
                    let along = section_view(-flight.y(), flight.origin(), None)?;
                    views.push(along.called("section"));
                }
                if let [_, None] = self.flights {
                    // The steps have their heights and numbers in the section.
                    views.push(PlanView {
                        id: "foot".to_owned(),
                        numbers: false,
                        dimensions: Dimensions::Overall,
                        ..PlanView::new(direction_of(-self.along))
                    });
                }
                for view in &mut views {
                    view.equal_runs = true;
                }
                views
            }
            SetKind::Floor => {
                // Joists at one axis distance are written as `n × e` along the line.
                let across = side(self.across)?.called("across");
                let mut views = vec![top, side(self.along)?, across];
                for view in &mut views {
                    view.equal_runs = true;
                }
                views
            }
            SetKind::House | SetKind::Window => {
                // A house is dimensioned by what a plan of the whole needs: its openings, plates,
                // rafters and purlins. The studs, battens and sheets have their wall plans.
                let sides = [
                    (Direction::Front, "front"),
                    (Direction::Right, "right"),
                    (Direction::Back, "back"),
                    (Direction::Left, "left"),
                ];
                let mut views = vec![top];
                views.extend(sides.map(|(from, name)| PlanView::new(from).called(name)));
                let placeless = without_place(parts, owns);
                for view in &mut views {
                    view.numbers_if_room = true;
                    // A house with walls is dimensioned at chosen places; one without, by its parts.
                    match marks_for(view.direction, parts, owns) {
                        Some(marks) => {
                            view.marks = Some(marks);
                            view.dimensions = Dimensions::Overall;
                            if view.direction != Direction::Top {
                                view.placeless.clone_from(&placeless);
                            }
                        }
                        None => {
                            view.marks = rafters_by_hand(view.direction, parts, owns);
                            view.measured = Some(measured.to_vec());
                            view.equal_runs = true;
                        }
                    }
                }
                same_rafters_once(&mut views);
                views
            }
        })
    }
}

/// The rafters are dimensioned in the front view; the rear view has the same distances and leaves
/// them out.
fn same_rafters_once(views: &mut [PlanView]) {
    let gaps = |view: &PlanView| -> Option<Vec<f64>> {
        let mut places = view.marks.as_ref()?.above.clone();
        places.sort_by(f64::total_cmp);
        let gaps = places.iter().zip(places.iter().skip(1));
        Some(gaps.map(|(a, b)| b - a).collect())
    };
    let front = views.iter().find(|v| v.direction == Direction::Front);
    let back = views.iter().find(|v| v.direction == Direction::Back);
    let (Some(front), Some(back)) = (front.and_then(gaps), back.and_then(gaps)) else {
        return;
    };
    let mirrored = back.iter().rev();
    let same =
        front.len() == back.len() && front.iter().zip(mirrored).all(|(a, b)| (a - b).abs() < 0.5);
    if !same || front.is_empty() {
        return;
    }
    for view in views.iter_mut().filter(|v| v.direction == Direction::Back) {
        if let Some(marks) = view.marks.as_mut() {
            marks.above.clear();
        }
    }
}
