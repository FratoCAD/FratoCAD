//! Where a floor is taken apart into elements: along the joists at joints that somebody put or that limits
//! want, and across them over walls and girders. Specification: `docs/specs/elements.md`, section 3.

use frato_geom::{DVec2, DVec3};
use frato_wall::{
    Cause, Cuts, Cutting, ElementLimits, Laid, Layer, LayerRole, Limits, Load, Weighed, has_room,
    membranes,
};
use i_overlay::core::overlay_rule::OverlayRule;

use crate::area::{Area, Bound, EPS, Place, Range, nexts, overlap, spans, without};
use crate::error::Note;
use crate::joists::{Hole, Timber, raster};
use crate::laying::{Shapes, area_of, bounds, combine, rectangle, step, unstep};
use crate::output::{Bays, FloorElement, LayerPlace, LayerRoom, Member, Panel, Role};
use crate::plan::{AtJoint, Floor, Section};
use crate::walls::{Of, Wall};

/// A floor lies on a wall over its whole width if no more than this is missing at the ends: a girder ends at the
/// faces of the walls.
const NEARLY: f64 = 400.0;
/// Less than this of a floor is no element, in square millimetres.
const SMALLEST: f64 = 10_000.0;

/// What a cubic metre weighs: of a layer, or of the timbers of the floor if there is none.
pub type Density<'a> = &'a dyn Fn(Option<&Layer>) -> f64;

/// An element in the plan of the floor.
#[derive(Debug, Clone)]
pub(crate) struct Cell {
    /// Comes before the names of its parts; empty for the first one.
    pub name: String,
    /// The number of the joint at its first edge if somebody put it there.
    joint: Option<u32>,
    pub x: Range,
    pub y: Range,
    /// The layers on the joists lie from here to there.
    pub laid: Range,
    /// What of the floor lies in it, openings filled.
    pub shape: Shapes,
    /// The other parts of the floor between the same joints, which are elements of their own.
    others: Shapes,
}

impl Cell {
    /// The name as a step of a key.
    pub fn prefix(&self) -> String {
        match self.name.as_str() {
            "" => String::new(),
            name => format!("{name}/"),
        }
    }

    /// What the layers on its joists may cover.
    pub fn laid(&self) -> Shapes {
        combine(
            &[rectangle(self.laid, self.y)],
            &self.others,
            OverlayRule::Difference,
        )
    }

    fn contains(&self, point: DVec2) -> bool {
        let mut rings = self.shape.iter().filter_map(|shape| shape.first());
        rings.any(|ring| {
            let ring: Vec<DVec2> = ring.iter().map(|point| unstep(*point)).collect();
            let crossed = nexts(&ring).filter(|(a, b)| {
                (a.y > point.y) != (b.y > point.y)
                    && point.x < a.x + (b.x - a.x) * (point.y - a.y) / (b.y - a.y)
            });
            crossed.count() % 2 == 1
        })
    }
}

/// A line across the joists at which the floor ends.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RowEnd {
    by: Of,
    pub at: f64,
}

/// A joint along the joists.
#[derive(Debug, Clone)]
pub(crate) struct Joint {
    /// The first step of the keys of its joists.
    pub name: String,
    by_hand: Option<u32>,
    pub at: f64,
}

/// How a floor is taken apart; empty if it stays in one piece.
#[derive(Debug, Clone, Default)]
pub(crate) struct Cells {
    pub cells: Vec<Cell>,
    pub joints: Vec<Joint>,
    pub rows: Vec<RowEnd>,
    /// The lines on which a joint has room, if there were no other one.
    free: Vec<f64>,
    pub are_too_many: bool,
}

impl Cells {
    /// The element in which a point of the plan lies. A place on a joint belongs to the element before it.
    pub fn at(&self, point: DVec2) -> Option<usize> {
        let is_in = |[from, to]: Range, at: f64| at > from + EPS / 2.0 && at <= to + EPS / 2.0;
        let cells = self.cells.iter().enumerate();
        let cells = cells.filter(|(_, cell)| is_in(cell.x, point.x) && is_in(cell.y, point.y));
        let place = |found: Option<(usize, &Cell)>| found.map(|(place, _)| place);
        let mut inside = cells.clone().filter(|(_, cell)| cell.contains(point));
        place(inside.next()).or_else(|| place(cells.clone().next()))
    }

    /// Where a line in the plan crosses joints and ends of rows, measured along it.
    pub fn crossings(&self, from: DVec2, along: DVec2) -> impl Iterator<Item = f64> {
        let joints = self
            .joints
            .iter()
            .map(move |joint| (joint.at - from.x) / along.x);
        let rows = self.rows.iter().map(move |row| (row.at - from.y) / along.y);
        // A line along them crosses none.
        joints.chain(rows).filter(|at| at.is_finite())
    }

    /// The pieces of a timber along the joists that ends where rows of elements do.
    pub fn rows_of(&self, timber: Timber) -> Vec<Timber> {
        let [low, high] = timber.y();
        let ends = self.rows.iter().map(|row| row.at);
        let ends = ends.filter(|at| *at > low + EPS && *at < high - EPS);
        let ends = ends.map(Bound::at).chain([timber.high]);
        let mut from = timber.low;
        let pieces = ends.map(|to| Timber {
            low: std::mem::replace(&mut from, Bound::at(to.square)),
            high: to,
            ..timber.clone()
        });
        pieces.collect()
    }

    /// The element of a timber between the joists or along them. A girder that parts the floor is in none.
    pub fn of(&self, timber: &Timber) -> Option<usize> {
        let y = timber.y();
        let parts = |row: &RowEnd| overlap(y, [row.at - 2.0 * EPS, row.at + 2.0 * EPS]);
        if timber.role == Role::Girder && self.rows.iter().any(parts) {
            return None;
        }
        self.at(DVec2::new(
            f64::midpoint(timber.x[0], timber.x[1]),
            f64::midpoint(y[0], y[1]),
        ))
    }
}

/// What is known of a floor in one piece.
pub(crate) struct Whole<'a> {
    pub floor: &'a Floor,
    pub place: &'a Place,
    /// With the rim.
    pub area: &'a Area,
    pub timbers: &'a [Timber],
    pub holes: &'a [Hole],
    /// Those of the floor, and the girders under the joists.
    pub walls: &'a [Wall],
    pub members: &'a [Member],
    pub panels: &'a [Panel],
    pub bays: &'a [Bays],
    pub rooms: &'a [LayerRoom],
}

/// Whether a timber is part of an element, and not put up before.
fn stays(member: &Member) -> bool {
    !matches!(member.role, Role::Girder | Role::Post)
}

/// Where a timber or a sheet lies in the plan.
fn extent(place: &Place, corners: impl Iterator<Item = DVec3>) -> (Range, Range) {
    let (low, high) = corners
        .map(|corner| place.plan(corner.truncate()))
        .fold((DVec2::MAX, DVec2::MIN), |(low, high), at| {
            (low.min(at), high.max(at))
        });
    ([low.x, high.x], [low.y, high.y])
}

fn extent_of(place: &Place, member: &Member) -> (Range, Range) {
    let Section { width, height } = member.section;
    let ends = [DVec3::ZERO, DVec3::X * member.length].into_iter();
    let corners = ends.flat_map(|end| {
        let sides = [DVec3::ZERO, DVec3::Y * width, DVec3::Z * height];
        let sides = sides.into_iter().chain([DVec3::new(0.0, width, height)]);
        sides.map(move |side| member.frame.point_to_world(end + side))
    });
    extent(place, corners)
}

/// What a floor weighs, by its parts.
pub(crate) struct Weights<'a> {
    pub floor: &'a Floor,
    pub density: Density<'a>,
    /// To divide by; what an element may weigh with all that is in it is in [`Division::limits`].
    pub heaviest: f64,
}

impl Weights<'_> {
    fn layer(&self, place: LayerPlace) -> Option<&Layer> {
        let layers = if place.is_below {
            &self.floor.below
        } else {
            &self.floor.above
        };
        layers.get(place.index)
    }

    pub fn member(&self, member: &Member) -> f64 {
        let layer = member.layer.and_then(|place| self.layer(place));
        member.volume() * (self.density)(layer).max(0.0) / 1.0e9
    }

    pub fn panel(&self, panel: &Panel) -> f64 {
        let density = self.layer(panel.layer);
        let density = density.map_or(0.0, |layer| (self.density)(Some(layer)));
        panel.outline.area() * panel.thickness * density.max(0.0) / 1.0e9
    }

    /// What lies between the joists of an element and the layers that make no parts weigh. `free` is what the timbers
    /// leave of it.
    fn unmade(
        &self,
        (members, panels): (&[&Member], &[&Panel]),
        rooms: &[&LayerRoom],
        free: f64,
    ) -> f64 {
        let height = self.floor.rules.joist.height;
        let mut up = 0.0;
        let between = self.floor.between.iter().map(|layer| {
            let from: f64 = up;
            up += layer.thickness.max(0.0);
            let high = (up.min(height) - from).max(0.0);
            high * free * (self.density)(Some(layer)).max(0.0) / 1.0e9
        });
        let between: f64 = between.sum();
        let room = |place: LayerPlace| -> f64 {
            let own = rooms.iter().filter(|own| own.layer == place);
            own.map(|own| own.area).sum()
        };
        let mut filled = 0.0;
        let mut laid = |is_below: bool| {
            let layers = if is_below {
                &self.floor.below
            } else {
                &self.floor.above
            };
            let laid = layers.iter().enumerate().map(|(index, layer)| {
                let place = LayerPlace { is_below, index };
                let sheets = || panels.iter().filter(|own| own.layer == place);
                let battens = || members.iter().filter(|own| own.layer == Some(place));
                if layer.has_filled_battens() {
                    let battens: f64 = battens().map(|own| own.volume()).sum();
                    let left = (room(place) * layer.thickness - battens).max(0.0);
                    let density = (self.density)(Some(&layer.filling()));
                    filled += left * density.max(0.0) / 1.0e9;
                }
                Laid {
                    room: room(place),
                    is_membrane: layer.role == LayerRole::Membrane,
                    thickness: layer.thickness,
                    density: (self.density)(Some(layer)),
                    is_there: sheets().next().is_some() || battens().next().is_some(),
                    area: sheets().map(|own| own.outline.area()).sum(),
                }
            });
            laid.collect::<Vec<Laid>>()
        };
        let mut all = laid(true);
        all.reverse();
        all.push(Laid {
            is_there: true,
            ..Laid::default()
        });
        all.extend(laid(false));
        between + filled + membranes(&all)
    }
}

impl Whole<'_> {
    /// The lines across the joists at which every element ends: girders that lie between the joists over the whole
    /// floor, and walls or girders under it where it is too long or its joists are in pieces.
    fn rows(&self) -> Vec<RowEnd> {
        let rules = &self.floor.rules;
        let end = self.area.size.y;
        let between = self.timbers.iter().filter(|t| t.role == Role::Girder);
        let between = between.filter_map(|timber| {
            let id = timber.key.strip_prefix('g')?.split('/').next()?;
            let y = timber.y();
            Some((
                Of::Girder(id.parse().ok()?),
                f64::midpoint(y[0], y[1]),
                timber.x,
            ))
        });
        let under = self.walls.iter();
        let under = under.filter(|wall| wall.runs_across() && !wall.is_on_top);
        let under = under.map(|wall| {
            let y = wall.y();
            (wall.id, f64::midpoint(y[0], y[1]), wall.x())
        });
        let between = self.through(between.collect());
        let under = self.through(under.collect());
        let longest = self.floor.division.limits.map_or(0.0, |l| l.longest);
        let longest = if longest > 0.0 {
            longest.min(rules.longest)
        } else {
            rules.longest
        };
        let mut forced: Vec<RowEnd> = between;
        if rules.split {
            forced.extend(&under);
        }
        // The numbers of these joints are their places in the list.
        let given = (0..).zip(&forced).map(|(number, row)| (number, row.at));
        let cutting = Cutting {
            ends: (0.0, end),
            lines: under.iter().map(|row| row.at).collect(),
            taken: self
                .holes
                .iter()
                .map(|hole| (hole.outer[0], hole.outer[1]))
                .collect(),
            limits: Limits {
                longest,
                ..Limits::default()
            },
            ..Cutting::default()
        };
        let Cuts { cuts, .. } = cutting.joints(given.collect());
        let all = forced.iter().chain(&under);
        let ends = cuts.into_iter().filter_map(|cut| {
            let mut own = all.clone().filter(|row| (row.at - cut.at).abs() < EPS);
            own.next().copied()
        });
        ends.collect()
    }

    /// The lines on which something lies over the whole width of the floor there, ascending. Walls in one line
    /// count as one, called after the first of them.
    fn through(&self, mut all: Vec<(Of, f64, Range)>) -> Vec<RowEnd> {
        all.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.number().cmp(&b.0.number())));
        let turned = self.area.corners.iter();
        let turned: Vec<DVec2> = turned
            .map(|corner| DVec2::new(corner.y, corner.x))
            .collect();
        let mut lines: Vec<RowEnd> = Vec::new();
        for (by, at, _) in &all {
            if lines.last().is_some_and(|line| (line.at - at).abs() < 1.0) {
                continue;
            }
            let own = all.iter().filter(|(_, other, _)| (other - at).abs() < 1.0);
            let strip = [at - 1.0, at + 1.0];
            let floor = spans(std::slice::from_ref(&turned), strip);
            let mut left: Vec<Range> = floor.iter().map(|span| span.range()).collect();
            for (.., x) in own {
                left = without(&left, *x);
            }
            if !floor.is_empty() && left.iter().all(|[from, to]| to - from <= NEARLY) {
                lines.push(RowEnd { by: *by, at: *at });
            }
        }
        lines
    }

    /// Where no joint along the joists may lie, as [`Cutting::taken`].
    fn taken(&self) -> Vec<(f64, f64)> {
        let rules = &self.floor.rules;
        let width = rules.joist.width;
        let mut taken: Vec<(f64, f64)> = Vec::new();
        taken.extend(self.holes.iter().map(|hole| (hole.x[0], hole.x[1])));
        let beside = self.timbers.iter().filter(|t| t.opening.is_some());
        taken.extend(beside.map(|timber| (timber.x[0], timber.x[1])));
        let posts = self.members.iter().filter(|own| own.role == Role::Post);
        taken.extend(posts.map(|post| {
            let ([low, high], _) = extent_of(self.place, post);
            (low, high)
        }));
        if !rules.edges {
            return taken;
        }
        let edge = if rules.double.edges { 2.0 } else { 1.0 } * width;
        let size = self.area.size.x;
        taken.extend([(f64::NEG_INFINITY, edge), (size - edge, f64::INFINITY)]);
        let is_own = self.floor.division.joists == AtJoint::Own && !rules.double.edges;
        for (from, to) in nexts(&self.area.corners) {
            let at = from.x;
            let is_inside = at > EPS && at < size - EPS;
            if (from.x - to.x).abs() > EPS || !is_inside {
                continue;
            }
            // The floor lies on the left of its edge.
            let is_right = to.y < from.y;
            taken.extend(match (is_own, is_right) {
                (false, true) => vec![(at, at + edge)],
                (false, false) => vec![(at - edge, at)],
                // A joint may lie exactly at the edge, whose joist is then one of those at the joint.
                (true, true) => vec![(at, at - width), (at + width, at + width)],
                (true, false) => vec![(at - width, at - width), (at + width, at)],
            });
        }
        taken
    }

    /// The parts of every row by where they lie across the joists.
    fn loads(&self, rows: &[Range], weights: &Weights) -> Vec<Vec<Load>> {
        let members = self.members.iter().filter(|own| stays(own));
        let members = members.map(|own| (extent_of(self.place, own), weights.member(own)));
        let panels = self.panels.iter().map(|own| {
            let corners = own.outline.outer().iter();
            let corners = corners.map(|corner| own.frame.point_to_world(corner.extend(0.0)));
            (extent(self.place, corners), weights.panel(own))
        });
        let parts: Vec<((Range, Range), f64)> = members.chain(panels).collect();
        let row = |[low, high]: &Range| {
            let own = parts.iter().filter_map(|((x, y), weight)| {
                let inside = (y[1].min(*high) - y[0].max(*low)) / (y[1] - y[0]).max(EPS);
                (inside > 0.0).then(|| Load {
                    from: x[0],
                    to: x[1],
                    weight: weight * inside.min(1.0),
                })
            });
            own.collect()
        };
        rows.iter().map(row).collect()
    }

    /// What decides where the joints along the joists lie, for a floor that ends at these rows.
    pub fn cutting(&self, rows: &[Range], weights: &Weights) -> Cutting {
        let floor = self.floor;
        let division = &floor.division;
        let size = self.area.size;
        let joist = floor.rules.joist;
        let is_shared = division.joists == AtJoint::Shared;
        let (start, distance) = raster(&floor.rules, self.area, self.place);
        let count = (size.x / distance.abs()).ceil().max(0.0) as i64 + 1;
        let mut lines: Vec<f64> = (-count..=count)
            .map(|number| start + number as f64 * distance)
            .filter(|line| *line > 0.0 && *line < size.x)
            .collect();
        lines.sort_by(f64::total_cmp);
        let longest = rows
            .iter()
            .map(|[low, high]| high - low)
            .fold(0.0, f64::max);
        let whole = joist.width * joist.height * longest * (weights.density)(None) / 1.0e9;
        let limits = division.limits;
        Cutting {
            ends: (0.0, size.x),
            lines,
            half: if is_shared {
                joist.width / 2.0
            } else {
                joist.width
            },
            taken: self.taken(),
            limits: Limits {
                longest: limits.map_or(0.0, |limits| limits.widest),
                heaviest: weights.heaviest,
                lap: division.sheet_lap,
            },
            is_full: limits.is_some_and(|limits| limits.is_full),
            loads: self.loads(rows, weights),
            // Half of the joist of the grid that one of those at the joint takes the place of counts already.
            beside: whole / 2.0,
        }
    }

    /// Takes the floor apart, and says what is to be said about the joints.
    /// Also what it weighs if it stays in one piece, and whether a joint could lie in it.
    pub fn divide(&self, weights: &Weights) -> (Cells, Vec<Note>, Weighed) {
        let division = &self.floor.division;
        let limits = division.limits;
        let size = self.area.size;
        let row_ends = self.rows();
        let lows = std::iter::once(0.0).chain(row_ends.iter().map(|row| row.at));
        let highs = row_ends.iter().map(|row| row.at);
        let highs = highs.chain(std::iter::once(size.y));
        let rows: Vec<Range> = lows.zip(highs).map(|(low, high)| [low, high]).collect();
        let cutting = self.cutting(&rows, weights);
        let given = division.joints.iter();
        let given = given.map(|joint| (joint.id, self.place.plan(joint.at).x));
        let Cuts {
            cuts,
            missed,
            are_too_many,
        } = cutting.joints(given.collect());
        let mut notes: Vec<Note> = missed
            .into_iter()
            .map(|missed| Note::NoRoom {
                joint: missed.joint,
                from: missed.from,
                to: missed.to,
            })
            .collect();
        let joints: Vec<Joint> = cuts
            .into_iter()
            .map(|cut| match cut.cause {
                Cause::Hand(id) => Joint {
                    name: format!("j{id}"),
                    by_hand: Some(id),
                    at: cut.at,
                },
                // `a1` is a layer.
                Cause::Limit(number) => Joint {
                    name: format!("e{number}"),
                    by_hand: None,
                    at: cut.at,
                },
            })
            .collect();
        if are_too_many {
            notes.push(Note::TooManyJoints);
        }
        let mut out = Cells {
            cells: Vec::new(),
            joints,
            rows: row_ends,
            free: cutting.free_lines(),
            are_too_many,
        };
        out.cells = self.cells(&out, &rows);
        if out.cells.len() < 2 {
            let members: Vec<&Member> = self.members.iter().filter(|own| stays(own)).collect();
            let panels: Vec<&Panel> = self.panels.iter().collect();
            let rooms: Vec<&LayerRoom> = self.rooms.iter().collect();
            let free = self.bays.iter().map(|own| own.free).sum();
            let weight = members.iter().map(|own| weights.member(own));
            let weight = weight.chain(panels.iter().map(|own| weights.panel(own)));
            let loads = weight.sum::<f64>();
            let weighed = Weighed {
                weight: loads + weights.unmade((&members, &panels), &rooms, free),
                loads,
                has_room: has_room(&out.free, (0.0, size.x)),
            };
            notes.extend(limits.and_then(|own| too_large(own, None, size, weighed)));
            return (Cells::default(), notes, weighed);
        }
        if !out.rows.is_empty() {
            let of = |wanted: fn(Of) -> Option<u32>| {
                let ids = out.rows.iter().filter_map(|row| wanted(row.by));
                ids.collect()
            };
            notes.push(Note::Rows {
                walls: of(|by| match by {
                    Of::Wall(id) => Some(id),
                    Of::Girder(_) => None,
                }),
                girders: of(|by| match by {
                    Of::Girder(id) => Some(id),
                    Of::Wall(_) => None,
                }),
            });
        }
        (out, notes, Weighed::default())
    }

    /// The pieces of the floor between the joints, row by row.
    fn cells(&self, found: &Cells, rows: &[Range]) -> Vec<Cell> {
        let size = self.area.size;
        let outline = vec![
            self.area
                .corners
                .iter()
                .map(|corner| step(*corner))
                .collect(),
        ];
        let outline: Shapes = vec![outline];
        let nexts = found.joints.iter().map(|joint| joint.at);
        let nexts: Vec<f64> = nexts.chain(std::iter::once(size.x)).collect();
        let lap = self.floor.division.sheet_lap;
        let mut cells = Vec::new();
        let row_names = std::iter::once(None).chain(found.rows.iter().map(|row| Some(row.by)));
        for (y, begins) in rows.iter().zip(row_names) {
            let own = std::iter::once(None).chain(found.joints.iter().map(Some));
            // How far a layer laps over a joint: up to half of the element behind it.
            let over = |at: usize| -> f64 {
                let from = at.checked_sub(1).and_then(|at| nexts.get(at));
                let from = from.copied().unwrap_or(0.0);
                let to = nexts.get(at).copied().unwrap_or(size.x);
                lap.min((to - from) / 2.0)
            };
            for (place, joint) in own.enumerate() {
                let x = [
                    joint.map_or(0.0, |joint| joint.at),
                    nexts.get(place).copied().unwrap_or(size.x),
                ];
                let is_last = place == found.joints.len();
                let laid = [
                    if joint.is_some() {
                        x[0] + over(place)
                    } else {
                        x[0]
                    },
                    if is_last {
                        x[1]
                    } else {
                        x[1] + over(place + 1)
                    },
                ];
                let mut shapes = combine(&outline, &[rectangle(x, *y)], OverlayRule::Intersect);
                shapes.retain(|shape| area_of(shape) >= SMALLEST);
                shapes.sort_by_key(|shape| {
                    let low = shape.first().map(|ring| bounds(ring).0);
                    low.map(|low| (low.y.round() as i64, low.x.round() as i64))
                });
                let row = begins.map_or(String::new(), |by| format!("{by}-"));
                let name = joint.map_or("", |joint| joint.name.as_str());
                for island in 0..shapes.len() {
                    let mut others = shapes.clone();
                    let shape = others.remove(island);
                    let more = match island {
                        0 => String::new(),
                        _ => format!(".{island}"),
                    };
                    cells.push(Cell {
                        name: format!("{row}{name}{more}"),
                        joint: joint.and_then(|joint| joint.by_hand),
                        x,
                        y: *y,
                        laid,
                        shape: vec![shape],
                        others,
                    });
                }
            }
        }
        cells
    }
}

/// The elements with what they weigh, and which of them are too large. Elements without any part are none.
pub(crate) fn elements(
    cells: &Cells,
    weights: &Weights,
    (members, panels): (&mut [Member], &mut [Panel]),
    (bays, rooms): (&mut [Bays], &mut [LayerRoom]),
) -> (Vec<FloorElement>, Vec<Note>, Vec<Weighed>) {
    let mut loads = vec![(0.0, 0_usize); cells.cells.len()];
    {
        let members = members.iter().map(|own| (own.element, weights.member(own)));
        let panels = panels.iter().map(|own| (own.element, weights.panel(own)));
        for (element, weight) in members.chain(panels) {
            if let Some(own) = element.and_then(|element| loads.get_mut(element)) {
                *own = (own.0 + weight, own.1 + 1);
            }
        }
    }
    let unmade = |place: usize| {
        let members = members.iter().filter(|own| own.element == Some(place));
        let panels = panels.iter().filter(|own| own.element == Some(place));
        let bays = bays.iter().filter(|own| own.element == Some(place));
        let free = bays.map(|own| own.free).sum();
        let rooms = rooms.iter().filter(|own| own.element == Some(place));
        weights.unmade(
            (&members.collect::<Vec<_>>(), &panels.collect::<Vec<_>>()),
            &rooms.collect::<Vec<_>>(),
            free,
        )
    };
    let unmade: Vec<f64> = (0..loads.len()).map(unmade).collect();
    let mut places: Vec<Option<usize>> = Vec::with_capacity(loads.len());
    let mut elements: Vec<FloorElement> = Vec::new();
    let mut weighed: Vec<Weighed> = Vec::new();
    for ((cell, (loads, count)), unmade) in cells.cells.iter().zip(loads).zip(unmade) {
        let weight = loads + unmade;
        places.push((count > 0).then_some(elements.len()));
        if count == 0 {
            continue;
        }
        let ends = cell.shape.iter().filter_map(|shape| shape.first());
        let ends = ends.map(|ring| bounds(ring));
        let (low, high) = ends.fold((DVec2::MAX, DVec2::MIN), |(low, high), (from, to)| {
            (low.min(from), high.max(to))
        });
        weighed.push(Weighed {
            weight,
            loads,
            has_room: has_room(&cells.free, (low.x, high.x)),
        });
        elements.push(FloorElement {
            name: cell.name.clone(),
            joint: cell.joint,
            from: low.x,
            to: high.x,
            low: low.y,
            high: high.y,
            weight,
        });
    }
    let new = |old: Option<usize>| old.and_then(|old| places.get(old).copied().flatten());
    members
        .iter_mut()
        .for_each(|own| own.element = new(own.element));
    panels
        .iter_mut()
        .for_each(|own| own.element = new(own.element));
    bays.iter_mut()
        .for_each(|own| own.element = new(own.element));
    rooms
        .iter_mut()
        .for_each(|own| own.element = new(own.element));
    let limits = weights.floor.division.limits;
    let lap = weights.floor.division.sheet_lap;
    let all = elements.iter().zip(&weighed).enumerate();
    let notes = all.filter_map(|(place, (own, weighed))| {
        let is_last = !cells
            .joints
            .iter()
            .any(|joint| (joint.at - own.to).abs() < EPS);
        let width = own.to - own.from + if is_last { 0.0 } else { lap };
        let size = DVec2::new(width, own.high - own.low);
        too_large(limits?, Some(place), size, *weighed)
    });
    let notes = notes.filter(|_| !cells.are_too_many);
    let notes = notes.collect();
    (elements, notes, weighed)
}

/// What is to be said if something is larger than the limits allow.
fn too_large(
    limits: ElementLimits,
    element: Option<usize>,
    size: DVec2,
    Weighed {
        weight, has_room, ..
    }: Weighed,
) -> Option<Note> {
    let is_over = |value: f64, most: f64, spare: f64| most > 0.0 && value > most + spare;
    let is_long = is_over(size.y, limits.longest, EPS);
    let is_large =
        is_over(size.x, limits.widest, EPS) || frato_wall::is_over(weight, limits.heaviest);
    (is_large || is_long).then_some(Note::TooLarge {
        element,
        width: size.x,
        length: size.y,
        weight,
        // None would make it shorter.
        has_room: has_room && is_large,
    })
}
