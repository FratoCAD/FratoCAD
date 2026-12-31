//! From the values of a floor to its parts.

use frato_geom::{DVec2, DVec3, GeomError};
use frato_wall::{MAX_ROUNDS, Weighed, lighter, too_heavy, usual_density};

use crate::area::{Area, EPS, EXACT, Place, Range, covers, overlap};
use crate::bearing::short_bearings;
use crate::division::{self, Cells, Density, Weights, Whole};
use crate::error::{FloorError, Note, Result};
use crate::fringe::noggings;
use crate::joists::{Layout, Timber, lay};
use crate::layers::{covered, layers};
use crate::output::{
    Bays, Connection, End, EndCut, Face, FloorElement, FloorOutput, LayerRoom, Member, Panel, Role,
};
use crate::plan::{Floor, MAX_EXTENT, MAX_PARTS, Section};
use crate::rim::rim;
use crate::sides::{Sides, sides};

/// The outline of a floor and what is left of it for the joists.
struct Plan {
    whole: Area,
    place: Place,
    sides: Sides,
    note: Option<Note>,
}

/// The plan, if the values can be used.
fn checked(floor: &Floor, rise: DVec2) -> Result<Plan> {
    floor.check()?;
    let (whole, place, numbers) = Area::new(floor, rise).ok_or(FloorError::Unsolved)?;
    if whole.size.max_element() > MAX_EXTENT {
        return Err(FloorError::TooLong);
    }
    let (sides, note) = sides(floor, &whole, &numbers)?;
    Ok(Plan {
        whole,
        place,
        sides,
        note,
    })
}

/// The parts of a floor in some elements, or in one piece.
struct Parts {
    layout: Layout,
    members: Vec<Member>,
    panels: Vec<Panel>,
    bays: Vec<Bays>,
    rooms: Vec<LayerRoom>,
}

impl Parts {
    fn whole<'a>(&'a self, floor: &'a Floor, plan: &'a Plan) -> Whole<'a> {
        Whole {
            floor,
            place: &plan.place,
            area: &plan.whole,
            timbers: &self.layout.timbers,
            holes: &self.layout.holes,
            walls: &self.layout.walls,
            members: &self.members,
            panels: &self.panels,
            bays: &self.bays,
            rooms: &self.rooms,
        }
    }
}

fn parts(floor: &Floor, plan: &Plan, cells: &Cells) -> Result<Parts> {
    let place = &plan.place;
    let layout = lay(floor, &plan.sides, place, cells)?;
    let height = floor.rules.joist.height;
    let members = layout.timbers.iter().map(|timber| {
        let member = member(timber, height, place).map_err(|_| FloorError::Unsolved)?;
        let element = cells.of(timber);
        Ok(Member { element, ..member })
    });
    let mut members = members.collect::<Result<Vec<_>>>()?;
    let rim = rim(floor, &plan.sides, place, &layout, cells);
    members.extend(rim.map_err(|_| FloorError::Unsolved)?);
    let noggings = noggings(floor, &plan.sides, place, &layout, cells);
    members.extend(noggings.map_err(|_| FloorError::Unsolved)?);
    members.extend(layout.girders.iter().cloned());
    let bodies = members.iter().filter_map(|own| {
        let origin = own.frame.origin();
        let [low, high] = [0.0, own.section.height].map(|up| place.depth(origin, up));
        let fills = low < 1.0 && high > height - 1.0;
        let corners = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]].map(|[along, across]| {
            let corner = DVec3::new(along * own.length, across * own.section.width, 0.0);
            place.plan(own.frame.point_to_world(corner).truncate())
        });
        fills.then(|| corners.to_vec())
    });
    let bodies: Vec<Vec<DVec2>> = bodies.collect();
    let areas = (&plan.whole, &plan.sides.inner);
    let layers = layers(floor, areas, place, (&layout, &bodies), cells)?;
    members.extend(layers.battens);
    if members.len() + layers.panels.len() > MAX_PARTS {
        return Err(FloorError::TooManyParts);
    }
    Ok(Parts {
        layout,
        members,
        panels: layers.panels,
        bays: layers.bays,
        rooms: layers.rooms,
    })
}

/// Where a joint between elements has room, on lines of the joists, measured from the first edge. Joints that are
/// there do not count.
pub fn free_lines(floor: &Floor) -> Result<Vec<f64>> {
    let plan = checked(floor, DVec2::ZERO)?;
    let parts = parts(floor, &plan, &Cells::default())?;
    let weights = Weights {
        floor,
        density: &|_| 0.0,
        heaviest: 0.0,
    };
    let whole = parts.whole(floor, &plan);
    Ok(whole.cutting(&[], &weights).free_lines())
}

/// A way to take a floor apart: its parts if it does not stay in one piece, its elements, and what is to be said.
type Attempt = (Option<Parts>, Vec<FloorElement>, Vec<Note>);

/// Works out the parts of a floor.
pub fn build(floor: &Floor) -> Result<FloorOutput> {
    build_with(floor, &|layer| layer.map_or(420.0, usual_density))
}

/// The same with what a cubic metre weighs, for elements that must not get too heavy.
pub fn build_with(floor: &Floor, density: Density) -> Result<FloorOutput> {
    build_sloping(floor, density, DVec2::ZERO)
}

/// Rise per horizontal millimetre. The level is at the first corner.
/// Only a floor in one piece without beams on posts can be inclined.
pub fn build_sloping(floor: &Floor, density: Density, rise: DVec2) -> Result<FloorOutput> {
    if !rise.is_finite()
        || rise.length() > 0.05 + 1e-12
        || (rise != DVec2::ZERO
            && (!floor.girders.is_empty()
                || floor.division.is_wanted()
                || !floor.openings.is_empty()))
    {
        return Err(FloorError::Unsolved);
    }
    let plan = checked(floor, rise)?;
    let place = &plan.place;
    // In one piece first: that is what it weighs.
    let mut parts_of = parts(floor, &plan, &Cells::default())?;
    let mut notes = Vec::new();
    let mut elements = Vec::new();
    if floor.division.is_wanted() {
        let heaviest = floor.division.limits.map_or(0.0, |own| own.heaviest);
        let mut weights = Weights {
            floor,
            density,
            heaviest,
        };
        // With all that is in them some may be too heavy yet.
        let mut best: Option<(usize, Attempt)> = None;
        for _ in 0..MAX_ROUNDS {
            let whole = parts_of.whole(floor, &plan);
            let (cells, mut said, alone) = whole.divide(&weights);
            let mut own = None;
            let mut found = Vec::new();
            let mut weighed: Vec<Weighed> = vec![alone];
            if !cells.cells.is_empty() {
                let mut parts = parts(floor, &plan, &cells)?;
                let (elements, too_large, own_weights) = division::elements(
                    &cells,
                    &weights,
                    (&mut parts.members, &mut parts.panels),
                    (&mut parts.bays, &mut parts.rooms),
                );
                weighed = own_weights;
                found = elements;
                said.extend(too_large);
                own = Some(parts);
            }
            let over = too_heavy(heaviest, &weighed);
            let is_better = best.as_ref();
            if is_better.is_none_or(|best| over < best.0 && !cells.are_too_many) {
                best = Some((over, (own, found, said)));
            }
            match lighter(weights.heaviest, heaviest, &weighed) {
                Some(next) if !cells.are_too_many => weights.heaviest = next,
                _ => break,
            }
        }
        if let Some((_, (own, found, said))) = best {
            parts_of = own.unwrap_or(parts_of);
            elements = found;
            notes.extend(said);
        }
    }
    let Parts {
        layout,
        members,
        panels,
        bays,
        rooms,
    } = parts_of;
    let thickness: f64 = floor.above.iter().map(|layer| layer.thickness).sum();
    notes.extend(plan.note.clone());
    notes.extend(short_bearings(&plan.sides, &layout));
    notes.extend(layout.notes);
    if layout.short > 0 {
        notes.push(Note::ShortJoists(layout.short));
    }
    if layout.long > 0 {
        notes.push(Note::LongJoists(layout.long));
    }
    if !layout.butted.is_empty() {
        notes.push(Note::Butted(layout.butted));
    }
    Ok(FloorOutput {
        members,
        panels,
        bays,
        rooms,
        connections: connections(&layout.timbers),
        splices: layout.splices,
        elements,
        frame: place
            .frame(0.0, 0.0, 0.0, false)
            .map_err(|_| FloorError::Unsolved)?,
        area: covered(floor, &plan.whole, place),
        top: if rise == DVec2::ZERO {
            floor.level + floor.rules.joist.height + thickness
        } else {
            floor.level + (floor.rules.joist.height + thickness) * rise.extend(1.0).length()
        },
        span: layout.span,
        notes,
    })
}

/// A timber lies on one that carries it with its whole width, but for that much.
const LEAST_MISSING: f64 = 0.5;

/// What ends at headers and girders, and headers at trimmers. The places are those of the timbers. Where two pieces of a
/// girder meet at a joist, the one that has more of it carries.
fn connections(timbers: &[Timber]) -> Vec<Connection> {
    let mut out: Vec<Connection> = Vec::new();
    let shared = |a: Range, b: Range| a[1].min(b[1]) - a[0].max(b[0]);
    let headers = timbers.iter().enumerate();
    let headers = headers.filter(|(_, t)| matches!(t.role, Role::Header | Role::Girder));
    for (header, across) in headers {
        let [low, high] = across.y();
        let mut ends = Vec::new();
        for (joist, along) in timbers.iter().enumerate().filter(|(_, t)| !t.is_across) {
            let [from, to] = along.y();
            if overlap(along.x, across.x) {
                // The faces of a header are counted along the joists.
                let (guest_end, host_face) = if (to - low).abs() < EPS {
                    (End::End, Face::YMin)
                } else if (from - high).abs() < EPS {
                    (End::Start, Face::YMax)
                } else {
                    continue;
                };
                let on_it = shared(along.x, across.x);
                let own = Connection {
                    guest: joist,
                    guest_end,
                    host: header,
                    host_face,
                    is_whole: on_it > along.x[1] - along.x[0] - LEAST_MISSING,
                };
                let mut known = out.iter_mut();
                match known.find(|hung| hung.guest == joist && hung.guest_end == guest_end) {
                    Some(other) => {
                        let theirs = timbers.get(other.host).map(|host| shared(along.x, host.x));
                        if theirs.is_none_or(|theirs| on_it > theirs + EPS) {
                            *other = own;
                        }
                    }
                    None => out.push(own),
                }
            } else if covers([from, to], [low, high]) {
                // Those of a joist are counted from the right.
                if (along.x[1] - across.x[0]).abs() < EPS {
                    ends.push((joist, End::Start, Face::YMin));
                } else if (along.x[0] - across.x[1]).abs() < EPS {
                    ends.push((joist, End::End, Face::YMax));
                }
            }
        }
        out.extend(
            ends.into_iter()
                .map(|(host, guest_end, host_face)| Connection {
                    guest: header,
                    guest_end,
                    host,
                    host_face,
                    is_whole: true,
                }),
        );
    }
    out
}

fn member(timber: &Timber, height: f64, place: &Place) -> std::result::Result<Member, GeomError> {
    let key = timber.key.clone();
    let role = timber.role;
    let ([x0, x1], [y0, y1]) = (timber.x, timber.y());
    // What is left of adding and taking away is no width.
    let width = |from: f64, to: f64| ((to - from) * 1.0e6).round() / 1.0e6;
    if timber.is_across {
        return Ok(Member {
            key,
            role,
            frame: place.frame(x0, y0, -timber.drop, false)?,
            length: x1 - x0,
            section: Section {
                width: width(y0, y1),
                height: height + timber.drop,
            },
            cuts: Vec::new(),
            layer: None,
            element: None,
        });
    }
    let section = Section {
        width: width(x0, x1),
        height,
    };
    // Where an edge of the floor crosses the timber, the timber reaches to its farthest point.
    let from = timber.low.tip(f64::max, f64::min);
    let to = timber.high.tip(f64::min, f64::max);
    let low = timber.low.edges().map(|edge| (End::Start, edge, -1.0));
    let high = timber.high.edges().map(|edge| (End::End, edge, 1.0));
    let cuts = low.chain(high);
    let cuts = cuts.filter(|(_, [a, b], _)| (a - b).abs() > EXACT);
    let cuts = cuts.map(|(end, [a, b], sign)| EndCut {
        end,
        // Seen from the timber its left side, at `x0`, is the far one.
        point: DVec3::new(b - from, 0.0, 0.0),
        normal: DVec3::new(section.width, b - a, 0.0).normalize_or_zero() * sign,
    });
    Ok(Member {
        key,
        role,
        frame: place.frame(x1, from, 0.0, true)?,
        length: to - from,
        section,
        cuts: cuts.collect(),
        layer: None,
        element: None,
    })
}
