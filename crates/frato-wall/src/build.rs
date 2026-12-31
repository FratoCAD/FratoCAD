//! Checks the input and builds all walls.

use std::collections::{BTreeMap, BTreeSet};

use crate::battens::batten_layer;
use crate::builder::{LayerCtx, Op};
use crate::connect;
use crate::cutting::{
    Laid, Load, MAX_JOINTS, MAX_ROUNDS, Weighed, has_room, is_over, lighter, membranes, too_heavy,
};
use crate::detail::{Backing, Details, JointRules, OpeningRules, Situation};
use crate::drawn::Drawn;
use crate::edge::{Edge, Foot};
use crate::error::{Result, WallError};
use crate::fields::{self, Fields, Patch, opening_fields};
use crate::fitting::{Met, patches_beside};
use crate::frame::{FrameInput, FrameOutput, SheetEnd, frame_layer};
use crate::junction::{self, Ends, Zones};
use crate::model::{
    Layer, LayerRole, Opening, OpeningId, PanelRules, Reach, RoofCut, StartEdge, Wall, WallId,
    WallSet,
};
use crate::oblique::{Cut, Slant, finish_battens, finish_framing, finish_sheets};
use crate::output::{
    DrawnNote, EdgeNote, Junction, JunctionKind, LayerSums, Member, Panel, SegmentNote, WallOutput,
    WallSegment, WallSums,
};
use crate::panel::{PanelInput, filling, joint_heights, panel_layer};
use crate::place::{EPS, WallGeo};
use crate::segment::{Divided, Segment, Site};
use frato_geom::{Areas, Convex, DVec2, DVec3, Plane};

/// More walls than this are refused.
pub const MAX_WALLS: usize = 500;
/// More openings than this are refused.
pub const MAX_OPENINGS: usize = 5000;
/// More openings than this in one wall are refused.
const MAX_OPENINGS_PER_WALL: usize = 200;
/// More members and sheets than this in one build are refused.
pub const MAX_MEMBERS: usize = 60_000;
const MAX_LAYERS: usize = 16;
/// So many lengths of sheets a material may have.
const MAX_LENGTHS: usize = 200;
/// So many notches the outer layers of a wall may have.
const MAX_NOTCHES: usize = 1000;
const MAX_LENGTH: f64 = 100_000.0;
const MAX_HEIGHT: f64 = 20_000.0;
const MAX_COORDINATE: f64 = 1.0e7;
/// A layer cannot reach further into an opening, or stay further back from it.
const MAX_REACH: f64 = 1000.0;
/// So much of an opening stays open in every layer.
const LEAST_OPEN: f64 = 1.0;
/// Openings closer than this count as touching, in millimetres.
const OPENING_GAP: f64 = 0.01;
/// The most points an upper edge may have.
const MAX_LINE: usize = 500;
/// The steepest lower edge: 85 degrees.
const STEEPEST: f64 = 11.43;
/// A part above the level plate is made if it gets at least this high.
const LEAST_GABLE: f64 = 400.0;
/// The edge of a sheet that reaches over a joint has so much of the stud on both sides, as a row of fasteners needs it.
const LEAST_BESIDE: f64 = 10.0;
/// Most studs beside each other at an end or at one side of an opening.
const MOST_STUDS: u8 = 3;

/// What a cubic metre of a layer usually weighs, in kilograms: spruce, and sheets of wood or gypsum.
pub fn usual_density(layer: &Layer) -> f64 {
    match layer.role {
        LayerRole::Framing
        | LayerRole::Boards
        | LayerRole::BattensHorizontal
        | LayerRole::BattensVertical => 420.0,
        LayerRole::Panel => 650.0,
        LayerRole::Membrane | LayerRole::Solid => 0.0,
    }
}

/// Builds members, panels and connections for every wall of the set. Nothing is built if
/// anything is wrong with the input.
pub fn build(set: &WallSet) -> Result<WallOutput> {
    build_with(set, &usual_density)
}

/// The same with what a cubic metre of a layer weighs, for elements that must not get too heavy.
pub fn build_with(set: &WallSet, density: &dyn Fn(&Layer) -> f64) -> Result<WallOutput> {
    validate(set)?;
    let geos = set
        .walls
        .iter()
        .map(WallGeo::new)
        .collect::<Result<Vec<_>>>()?;
    let (ends, junctions) = junction::find(set, &geos)?;
    let mut out = WallOutput {
        junctions,
        ..WallOutput::default()
    };
    let mut framing_members: BTreeMap<WallId, Vec<usize>> = BTreeMap::new();
    let mut parts = Vec::with_capacity(set.walls.len());
    for ((wall, geo), ends) in set.walls.iter().zip(&geos).zip(&ends) {
        let place = Place { wall, geo, ends };
        let (halves, elements) = build_elements(set, &place, density)?;
        out.segments.extend(elements.segments);
        out.notes.extend(elements.notes);
        let not_square = ends.not_square.iter().map(|other| DrawnNote::NotSquare {
            wall: wall.id,
            other: *other,
        });
        out.drawn_notes.extend(not_square);
        for (_, built) in &halves {
            out.drawn_notes.extend(built.notes.iter().cloned());
            for note in &built.edges {
                if !out.edge_notes.contains(note) {
                    out.edge_notes.push(*note);
                }
            }
        }
        parts.extend(halves.into_iter().map(|(half, built)| (wall, half, built)));
    }
    for (wall, half, built) in parts {
        // Only what stands on the floor meets other walls.
        let mut main = built.framing_layers.first().copied();
        main = main.filter(|_| half != Half::Above);
        for (layer, members) in built.members {
            let start = out.members.len();
            let count = members.len();
            out.members.extend(members);
            if built.framing_layers.contains(&layer) {
                let indices: Vec<usize> = (start..start + count).collect();
                out.connections
                    .extend(connect::between(&out.members, &indices, &indices));
                if main == Some(layer) {
                    let own: &mut Vec<usize> = framing_members.entry(wall.id).or_default();
                    own.extend(indices);
                }
            }
        }
        out.panels.extend(built.panels);
        out.solids.extend(built.solids);
        out.fillings.extend(built.fillings);
        out.spread.extend(built.spread);
        if out.members.len() + out.panels.len() + out.solids.len() > MAX_MEMBERS {
            return Err(WallError::TooManyParts {
                wall: wall.id,
                limit: MAX_MEMBERS,
            });
        }
    }
    for junction in &out.junctions {
        if let (Some(hosts), Some(guests)) = (
            framing_members.get(&junction.runs_through),
            framing_members.get(&junction.butts),
        ) && junction.kind == JunctionKind::Corner
        {
            let found = connect::between(&out.members, guests, hosts);
            out.connections.extend(found);
        }
    }
    out.sums = set
        .walls
        .iter()
        .zip(&geos)
        .zip(&ends)
        .map(|((wall, geo), ends)| sums(set, &Place { wall, geo, ends }, &out))
        .collect();
    Ok(out)
}

/// Which walls meet and how, without building anything.
pub fn junctions(set: &WallSet) -> Result<Vec<Junction>> {
    validate(set)?;
    let geos = set.walls.iter().map(WallGeo::new);
    let geos = geos.collect::<Result<Vec<_>>>()?;
    Ok(junction::find(set, &geos)?.1)
}

/// How far the layers of a wall reach into each other and into the walls they meet in [`covered`], in mm.
const INTO: f64 = 0.01;

/// What each wall covers of the ground: its layers one by one from end to end, as they are built at corners and tees.
/// Openings leave nothing out. Where layers touch they reach a little into each other, so that no joint stands open;
/// the two faces of the wall lie where they are.
pub fn covered(set: &WallSet) -> Result<Vec<(WallId, Vec<[DVec2; 4]>)>> {
    on_the_ground(set, INTO)
}

/// The same with every layer as far as it goes and no further.
pub fn footprint(set: &WallSet) -> Result<Vec<(WallId, Vec<[DVec2; 4]>)>> {
    on_the_ground(set, 0.0)
}

fn on_the_ground(set: &WallSet, into: f64) -> Result<Vec<(WallId, Vec<[DVec2; 4]>)>> {
    validate(set)?;
    let geos = set.walls.iter().map(WallGeo::new);
    let geos = geos.collect::<Result<Vec<_>>>()?;
    let (ends, _) = junction::find(set, &geos)?;
    let walls = set.walls.iter().zip(&geos).zip(&ends);
    let walls = walls.map(|((wall, geo), ends)| {
        let zones = Zones::new(wall);
        let last = wall.layers.len().saturating_sub(1);
        let layers = wall.layers.iter().enumerate().map(|(index, layer)| {
            let slant = |ends: &[Slant]| ends.get(index).copied().unwrap_or_default();
            let (start, end) = (slant(&ends.start), slant(&ends.end));
            let (near, far) = zones.range(index);
            let side = |depth: f64, start: f64, end: f64, deeper: f64| {
                let from = layer.start - start - into;
                let to = geo.length - layer.end + end + into;
                let middle = f64::midpoint(from, to);
                [from.min(middle), to.max(middle)]
                    .map(|along| geo.world(DVec3::new(along, depth + deeper, 0.0)).truncate())
            };
            let [a, b] = side(
                near,
                start.near,
                end.near,
                if index > 0 { -into } else { 0.0 },
            );
            let [d, c] = side(
                far,
                start.far,
                end.far,
                if index < last { into } else { 0.0 },
            );
            [a, b, c, d]
        });
        (wall.id, layers.collect())
    });
    Ok(walls.collect())
}

/// Which part of a wall is built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Half {
    /// The wall as one part.
    Whole,
    /// What ends level at the height of the wall, or below where its upper edge is lower.
    Below,
    /// What stands on that.
    Above,
}

fn halves(wall: &Wall) -> impl Iterator<Item = Half> + use<> {
    let is_apart =
        !wall.solid_core() && wall.gable_apart && wall.highest() - wall.height >= LEAST_GABLE;
    let halves: &[Half] = if is_apart {
        &[Half::Below, Half::Above]
    } else {
        &[Half::Whole]
    };
    halves.iter().copied()
}

/// The upper edge of a layer between two places, `drop` lower than it is given.
pub(crate) fn edge_of(wall: &Wall, layer: usize, drop: f64, (u0, u1): (f64, f64)) -> Option<Edge> {
    match wall.line_of(layer) {
        Some(line) => Edge::along(line, drop, u0, u1),
        None => Some(Edge::level(u0, u1, wall.height - drop)),
    }
}

/// The lower edge of a layer that begins `more` above that of the wall.
pub(crate) fn foot_of(wall: &Wall, more: f64) -> Foot {
    match wall.foot {
        Some(line) => Foot::through(line, more),
        None => Foot::level(more),
    }
}

/// A wall and where it stands among the others.
struct Place<'a> {
    wall: &'a Wall,
    geo: &'a WallGeo,
    ends: &'a Ends,
}

#[derive(Clone)]
struct BuiltWall {
    /// Members per layer, element by element.
    members: Vec<(usize, Vec<Member>)>,
    panels: Vec<Panel>,
    solids: Vec<Panel>,
    fillings: Vec<Panel>,
    /// The layers that make no parts.
    spread: Vec<Panel>,
    framing_layers: BTreeSet<usize>,
    notes: Vec<DrawnNote>,
    edges: Vec<EdgeNote>,
}

/// The openings of a wall whose frame somebody drew.
fn drawn_in<'a>(set: &'a WallSet, wall: &'a Wall) -> BTreeMap<OpeningId, &'a Drawn> {
    let own = set.openings.iter().filter(|own| own.wall == wall.id);
    let own = own.filter_map(|opening| Some((opening.id, wall.drawn_for(opening)?)));
    own.collect()
}

fn openings_of(set: &WallSet, wall: &Wall) -> Vec<Op> {
    let mut ops: Vec<Op> = set
        .openings
        .iter()
        .filter(|opening| opening.wall == wall.id)
        .map(|opening| Op::new(wall, opening))
        .collect();
    ops.sort_by(|a, b| a.x0.total_cmp(&b.x0).then(a.id.cmp(&b.id)));
    ops
}

/// How far a layer reaches into an opening from below. Under one that goes down to the foot of the layer that would be a piece
/// of its own with nothing behind it: none is made that is lower than the smallest strip.
pub(crate) fn above_foot((wall, layer): (&Wall, usize), sill: f64, reach: f64) -> f64 {
    let foot = wall.offsets(layer).0;
    let is_strip = sill <= foot + EPS && sill + reach - foot < wall.panels.smallest_strip - EPS;
    if is_strip { reach.min(0.0) } else { reach }
}

/// What a layer leaves free: the openings as it sees them, in the order of the ones between the timbers, and what somebody
/// drew into it.
fn openings_in(
    set: &WallSet,
    (wall, layer): (&Wall, usize),
    ops: &[Op],
    (fields, patches): (&BTreeMap<OpeningId, Fields>, &[Patch]),
) -> Vec<Op> {
    let mut seen = Vec::with_capacity(ops.len());
    for op in ops {
        let opening = set.openings.iter().find(|opening| opening.id == op.id);
        if let (Some(opening), Some(fields)) = (opening, fields.get(&op.id)) {
            seen.extend(fields::openings_in(opening, op, fields, (wall, layer)));
            continue;
        }
        let reach = opening.map_or_else(Reach::default, |opening| opening.reach(0, layer));
        seen.push(Op {
            x0: op.x0 + reach.start,
            x1: op.x1 - reach.end,
            zb: op.zb + above_foot((wall, layer), op.zb, reach.bottom),
            zt: op.zt - reach.top,
            ..*op
        });
    }
    let patches = patches.iter().filter(|patch| patch.layer == layer);
    seen.extend(patches.map(Patch::hole));
    let framing = wall.layers.iter();
    let framing = framing.take_while(|own| own.role != LayerRole::Framing);
    if layer > framing.count()
        && let Some(own) = wall.layers.get(layer)
    {
        seen.extend(wall.notches.iter().map(|notch| Op {
            id: OpeningId(0),
            x0: notch.from,
            x1: notch.to,
            zb: own.bottom.min(notch.top) - 1.0,
            zt: notch.top,
            rules: OpeningRules::default(),
        }));
    }
    if wall.is_inside(layer) {
        // What would stand in a door beyond the joint with the other storey.
        let (bottom, top) = wall.offsets(layer);
        let beyond = [
            (bottom - 1.0, wall.inner.foot < 0.0, 0.0),
            (wall.height, wall.inner.head < 0.0, wall.height - top + 1.0),
        ];
        for (low, _, high) in beyond.into_iter().filter(|own| own.1) {
            seen.extend(wall.inner.gaps.iter().map(|gap| Op {
                id: OpeningId(0),
                x0: gap.0,
                x1: gap.1,
                zb: low,
                zt: high,
                rules: OpeningRules::default(),
            }));
        }
    }
    seen
}

/// The elements of a wall that is taken apart, and what is to be said about them.
#[derive(Default)]
struct Elements {
    segments: Vec<WallSegment>,
    notes: Vec<SegmentNote>,
}

/// What a wall weighs, in kilograms: by the parts of its two halves.
struct Weights<'a> {
    wall: &'a Wall,
    density: &'a dyn Fn(&Layer) -> f64,
}

impl Weights<'_> {
    fn of(&self, layer: usize, volume: f64) -> f64 {
        let density = self.wall.layers.get(layer).map_or(0.0, self.density);
        density.max(0.0) * volume / 1e9
    }

    /// The parts of one half with the element that each belongs to.
    fn loads(&self, built: &BuiltWall) -> Vec<(Option<usize>, Load)> {
        let members = built.members.iter().flat_map(|(_, members)| members);
        let members = members.map(|member| {
            let load = Load {
                from: member.wall_min.x,
                to: member.wall_max.x,
                weight: self.of(member.layer, member.volume()),
            };
            (member.segment, load)
        });
        let panels = built.panels.iter().map(|panel| {
            let load = Load {
                from: panel.wall_min.x,
                to: panel.wall_max.x,
                weight: self.of(panel.layer, panel.outline.area() * panel.thickness),
            };
            (panel.segment, load)
        });
        members.chain(panels).collect()
    }

    /// What fills the room between the timbers of an element and the layers that make no parts weigh.
    fn unmade(&self, built: &BuiltWall, segment: usize) -> f64 {
        let members = || {
            let members = built.members.iter().flat_map(|(_, members)| members);
            members.filter(|own| own.segment == Some(segment))
        };
        let panels = || {
            let panels = built.panels.iter();
            panels.filter(|own| own.segment == Some(segment))
        };
        let layers = self.wall.layers.iter().enumerate();
        let filled = layers.clone().map(|(index, layer)| {
            let rooms = built.fillings.iter();
            let rooms = rooms.filter(|own| own.segment == Some(segment) && own.layer == index);
            let room: f64 = rooms.map(|own| own.outline.area() * own.thickness).sum();
            let timbers = members().filter(|own| own.layer == index);
            let timbers: f64 = timbers.map(Member::volume).sum();
            (room - timbers).max(0.0) * (self.density)(&layer.filling()).max(0.0) / 1e9
        });
        let laid = layers.map(|(index, layer)| {
            let sheets = || panels().filter(|own| own.layer == index);
            let is_sheets = matches!(layer.role, LayerRole::Panel | LayerRole::Boards);
            let rooms = built.spread.iter();
            let rooms = rooms.filter(|own| own.segment == Some(segment) && own.layer == index);
            Laid {
                room: rooms.map(|own| own.outline.area()).sum(),
                is_membrane: layer.role == LayerRole::Membrane,
                thickness: layer.thickness,
                density: (self.density)(layer),
                is_there: sheets().next().is_some() || members().any(|own| own.layer == index),
                area: if is_sheets {
                    sheets().map(|own| own.outline.area()).sum()
                } else {
                    0.0
                },
            }
        });
        let laid: Vec<Laid> = laid.collect();
        filled.sum::<f64>() + membranes(&laid)
    }

    /// What hangs in the openings of one half, if it goes along with the elements.
    fn windows(&self, set: &WallSet, half: Half) -> Vec<Load> {
        let wall = self.wall;
        let is_later = wall.joint_rules().is_some_and(|rules| rules.windows_later);
        let own = set.openings.iter();
        let own = own.filter(|own| !is_later && own.wall == wall.id && !own.filled.is_empty());
        let own = own.filter(|own| {
            let is_above = own.sill + own.height / 2.0 > wall.height;
            half == Half::Whole || is_above == (half == Half::Above)
        });
        let load = |own: &Opening| Load {
            from: own.position,
            to: own.position + own.width,
            // A file may hold anything.
            weight: own.filled.iter().sum::<f64>().clamp(0.0, 100_000.0),
        };
        own.map(load).collect()
    }
}

/// Builds a wall in as many elements as it has joints and limits.
fn build_elements(
    set: &WallSet,
    place: &Place,
    density: &dyn Fn(&Layer) -> f64,
) -> Result<(Vec<(Half, BuiltWall)>, Elements)> {
    let wall = place.wall;
    let build = |segments: &[Segment]| -> Result<Vec<(Half, BuiltWall)>> {
        let halves = halves(wall).map(|half| Ok((half, build_wall(set, place, half, segments)?)));
        halves.collect()
    };
    // As one part first: that is what it weighs.
    let as_one = build(&[Segment::default()])?;
    let rules = wall.joint_rules();
    if wall.solid_core() || wall.joints.is_empty() && rules.is_none() {
        return Ok((as_one, Elements::default()));
    }
    // Without rules for it a wall is taken apart where somebody said so and nowhere else.
    let rules = rules.unwrap_or(JointRules {
        longest: 0.0,
        heaviest: 0.0,
        ..JointRules::default()
    });
    let weights = Weights { wall, density };
    let mut loads = [Vec::new(), Vec::new()];
    for ((half, built), loads) in as_one.iter().zip(&mut loads) {
        loads.extend(weights.loads(built).into_iter().map(|(_, load)| load));
        loads.extend(weights.windows(set, *half));
    }
    let main = Zones::new(wall).framing;
    let joint = wall.drawn_joint();
    let studs = wall.layers.get(main).map_or(0.0, |layer| match joint {
        // Half of what was drawn there is on each side.
        Some(drawn) => weights.of(main, drawn.volume() / 2.0),
        None => {
            let depth = wall.framing.stud_depth.unwrap_or(layer.thickness);
            let stud = wall.framing.stud_width * depth * wall.height;
            weights.of(main, stud * f64::from(rules.studs))
        }
    });
    let ends = layer_ends(place);
    let mut site = Site {
        wall,
        rules,
        ends,
        studs_in: layer_range(place, main),
        edge: edge_of(wall, main, 0.0, ends),
        ops: &openings_of(set, wall),
        drawn: &drawn_in(set, wall),
        met: place.ends,
        loads,
        studs,
        joint,
    };
    // With all that is in them some may be too heavy yet.
    let mut best: Option<(usize, Attempt)> = None;
    for _ in 0..MAX_ROUNDS {
        let divided = site.divide();
        let built = if divided.segments.len() > 1 {
            build(&divided.segments)?
        } else {
            as_one.clone()
        };
        let elements = weigh(set, &weights, (&divided, &built), ends);
        let weighed: Vec<Weighed> = elements.iter().map(|own| own.2).collect();
        let over = too_heavy(rules.heaviest, &weighed);
        let are_too_many = divided.are_too_many;
        if best
            .as_ref()
            .is_none_or(|best| over < best.0 && !are_too_many)
        {
            best = Some((over, (divided, built, elements)));
        }
        match lighter(site.rules.heaviest, rules.heaviest, &weighed) {
            Some(next) if !are_too_many => site.rules.heaviest = next,
            _ => break,
        }
    }
    let Some((_, (divided, built, weighed))) = best else {
        return Ok((as_one, Elements::default()));
    };
    let Divided {
        segments,
        mut notes,
        are_too_many,
        ..
    } = divided;
    if are_too_many {
        notes.push(SegmentNote::TooManyJoints { wall: wall.id });
    }
    if let Some((_, own)) = built.first() {
        let main = own.members.iter().filter(|(layer, _)| *layer == main);
        let timbers: Vec<&Member> = main.flat_map(|(_, members)| members).collect();
        notes.extend(laps_beside(wall, rules, &segments, &timbers));
    }
    let longest_lap = rules.longest_lap(main, wall.layers.len());
    let mut elements = Vec::new();
    for (has_end, element, Weighed { has_room, .. }) in weighed {
        let lap = if has_end { longest_lap } else { 0.0 };
        let length = element.to - element.from + lap;
        let is_long = rules.longest > 0.0 && length > rules.longest + EPS;
        if (is_long || is_over(element.weight, rules.heaviest)) && !are_too_many {
            notes.push(SegmentNote::TooLarge {
                wall: wall.id,
                index: element.index,
                length,
                weight: element.weight,
                has_room,
            });
        }
        elements.push(element);
    }
    if segments.len() < 2 {
        elements.clear();
    }
    let segments = elements;
    Ok((built, Elements { segments, notes }))
}

/// Where the edge of sheets that reach over a joint lies on no upright timber, with room for a row on both sides of it.
fn laps_beside(
    wall: &Wall,
    rules: JointRules,
    segments: &[Segment],
    timbers: &[&Member],
) -> Vec<SegmentNote> {
    let main = Zones::new(wall).framing;
    let sides: BTreeSet<bool> = sheets_on(&wall.layers, main)
        .map(|(_, is_outer)| !is_outer)
        .collect();
    let mut notes = Vec::new();
    for is_inside in sides {
        for segment in segments {
            let lap = rules.lap(is_inside);
            let Some(joint) = segment.start.as_ref().filter(|_| lap > 0.0) else {
                continue;
            };
            let (edge, _) = segment.range((joint.at, joint.at), lap);
            let is_held = timbers.iter().any(|own| {
                own.frame.x().z.abs() > 0.5
                    && own.wall_min.x <= edge - LEAST_BESIDE + EPS
                    && own.wall_max.x >= edge + LEAST_BESIDE - EPS
            });
            if !is_held && !timbers.is_empty() {
                notes.push(SegmentNote::LapBeside {
                    wall: wall.id,
                    at: joint.at,
                    is_inside,
                    lap: edge - joint.at,
                });
            }
        }
    }
    notes
}

/// An element, and whether there is another one behind it.
type WeighedSegment = (bool, WallSegment, Weighed);

/// A way to take a wall apart, and what came of it.
type Attempt = (Divided, Vec<(Half, BuiltWall)>, Vec<WeighedSegment>);

/// The elements of a wall with all that hangs at the crane.
fn weigh(
    set: &WallSet,
    weights: &Weights,
    (divided, built): (&Divided, &[(Half, BuiltWall)]),
    ends: (f64, f64),
) -> Vec<WeighedSegment> {
    let mut elements = Vec::new();
    for (half, built) in built {
        let loads = weights.loads(built);
        let windows = weights.windows(set, *half);
        for segment in &divided.segments {
            let own = loads.iter().filter(|(own, _)| *own == Some(segment.index));
            let own = own.map(|(_, load)| load);
            let windows = windows
                .iter()
                .filter(|own| segment.holds(f64::midpoint(own.from, own.to)));
            let (from, to) = segment.range(ends, 0.0);
            let loads = own.chain(windows).map(|load| load.weight).sum::<f64>();
            let weight = loads + weights.unmade(built, segment.index);
            let element = WallSegment {
                wall: weights.wall.id,
                in_gable: *half == Half::Above,
                index: segment.index,
                joint: segment
                    .start
                    .as_ref()
                    .map(|joint| joint.name.clone())
                    .unwrap_or_default(),
                from,
                to,
                weight,
            };
            let weighed = Weighed {
                weight,
                loads,
                has_room: has_room(&divided.free, (from, to)),
            };
            elements.push((segment.end.is_some(), element, weighed));
        }
    }
    elements
}

/// Where a layer ends at both ends of the wall, also where it does not end square.
fn cuts_of(place: &Place, layer: usize) -> [Cut; 2] {
    let slant = |ends: &[Slant]| ends.get(layer).copied().unwrap_or_default();
    let own = place.wall.layers.get(layer);
    let (start, end) = own.map_or((0.0, 0.0), |own| (own.start, own.end));
    let depths = Zones::new(place.wall).range(layer);
    [
        Cut::new(true, start, slant(&place.ends.start), depths),
        Cut::new(
            false,
            place.geo.length - end,
            slant(&place.ends.end),
            depths,
        ),
    ]
}

/// The sheets that lie on the framing with nothing but foil between, each with whether it is on the outer face.
fn sheets_on(layers: &[Layer], main: usize) -> impl Iterator<Item = (usize, bool)> {
    let role = |layer: usize| layers.get(layer).map(|own| own.role);
    let is_part = move |layer: &usize| role(*layer) != Some(LayerRole::Membrane);
    let inner = (0..main.min(layers.len())).rev().find(is_part);
    let outer = (main + 1..layers.len()).find(is_part);
    let on = [(inner, false), (outer, true)].into_iter();
    let on = on.filter_map(|(layer, is_outer)| Some((layer?, is_outer)));
    on.filter(move |(layer, _)| matches!(role(*layer), Some(LayerRole::Panel | LayerRole::Boards)))
}

/// Where the sheets that lie on the framing end at a corner that wants a stud behind them: at the start and at the end
/// of the wall.
fn sheet_ends(place: &Place) -> [Vec<SheetEnd>; 2] {
    let layers = &place.wall.layers;
    let zones = Zones::new(place.wall);
    let main = zones.framing;
    // Where the timbers of this wall end, and those of the other one at the corner.
    let timber = cuts_of(place, main);
    let depths = zones.range(main);
    let [at_first, at_last] = place.ends.others;
    let others = [
        at_first.map(|other| Cut::new(true, 0.0, other, depths)),
        at_last.map(|other| Cut::new(false, place.geo.length, other, depths)),
    ];
    let sheets = sheets_on(layers, main).map(|(layer, is_outer)| {
        let (from, to) = zones.range(layer);
        let face = if is_outer { from } else { to };
        let [start, end] = cuts_of(place, layer).map(|cut| cut.at(face));
        let [first, last] = timber.map(|cut| cut.at(face));
        let others = others.map(|cut| cut.map(|cut| cut.at(face)));
        let first = others[0].map_or(first, |other| first.min(other));
        let last = others[1].map_or(last, |other| last.max(other));
        [(start, first - start), (end, end - last)].map(|(at, past)| SheetEnd {
            at,
            is_outer,
            past,
        })
    });
    let sheets: Vec<[SheetEnd; 2]> = sheets.collect();
    let [start, end] = place.ends.nailed;
    let of = |wants: bool, own: fn(&[SheetEnd; 2]) -> SheetEnd| {
        sheets.iter().filter(|_| wants).map(own).collect()
    };
    [of(start, |ends| ends[0]), of(end, |ends| ends[1])]
}

/// From where to where a layer reaches along the wall: one that stands where it has its whole depth, one that
/// lies up to its tips.
fn layer_range(place: &Place, layer: usize) -> (f64, f64) {
    let role = place.wall.layers.get(layer).map(|own| own.role);
    let stands = matches!(role, Some(LayerRole::Framing | LayerRole::BattensVertical));
    let [start, end] = cuts_of(place, layer).map(|cut| cut.end(stands));
    (start, end)
}

/// From where to where any layer reaches.
fn layer_ends(place: &Place) -> (f64, f64) {
    let layers = (0..place.wall.layers.len()).map(|layer| layer_range(place, layer));
    layers.fold((0.0, place.geo.length), |(low, high), (u0, u1)| {
        (low.min(u0), high.max(u1))
    })
}

/// The guest core within this layer, from the foot and head used to build it.
/// Project each stretch separately: a seat in the head is not a full-height slot.
fn contact(ctx: &mut LayerCtx, tee: &junction::Footprint, guest: &Wall) -> Result<()> {
    let Some(core) = guest.bearing() else {
        return Ok(());
    };
    let Some(layer) = guest.layers.get(core) else {
        return Ok(());
    };
    let geo = WallGeo::new(guest)?;
    let (near, far) = Zones::new(guest).range(core);
    let (bottom, drop) = guest.offsets(core);
    let foot = foot_of(guest, bottom);
    let host = ctx.geo;
    let shift = geo.d.dot(host.d) / geo.d.dot(host.b);
    let face = if tee.outside {
        ctx.wall.thickness()
    } else {
        0.
    };
    let side = |start, x| Cut::contact(start, x - shift * face, shift, ctx.ta, ctx.tb);
    let (left, right) = (side(false, tee.lo), side(true, tee.hi));
    let local = |x, t| (host.world(DVec3::new(x, t, 0.)) - geo.origin).dot(geo.d);
    let ends = [ctx.ta, ctx.tb].map(|t| [local(left.at(t), t), local(right.at(t), t)]);
    let reach = ends
        .into_iter()
        .flatten()
        .fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)));
    let Some(edge) = edge_of(guest, core, drop, reach) else {
        return Ok(());
    };
    let z = guest.base - ctx.wall.base;
    let x = |p: DVec3| (geo.world(p) - host.origin).dot(host.d);
    let mut profiles = Vec::new();
    for piece in edge.pieces() {
        let horizontal = |a: f64, b: f64, h: f64| Plane::new(DVec3::Z * h, DVec3::new(-a, -b, 1.));
        let base = foot.at(0.);
        let sole = guest.cross.foot.unwrap_or_default();
        let lower = horizontal(foot.at(1.) - base, sole, base)?;
        let mut upper = Vec::new();
        match &layer.cross_slope {
            RoofCut::Rise(t) => {
                let t = guest.cross.top.unwrap_or(*t);
                let at = if guest.cross.top.is_some() {
                    0.
                } else if t > 0. {
                    near
                } else {
                    far
                };
                upper.push(horizontal(piece.slope(), t, piece.at(0.) - t * at)?);
            }
            RoofCut::Faces(faces) => {
                upper.push(horizontal(piece.slope(), 0., piece.at(0.))?);
                for &[u, t, c] in faces {
                    upper.push(horizontal(u, t, c - drop - t * near)?);
                }
            }
        }
        let lo = DVec3::new(piece.from.x, near, -MAX_HEIGHT);
        let hi = DVec3::new(piece.to.x, far, 2. * MAX_HEIGHT);
        let Some(body) = Convex::block(lo, hi).and_then(|b| b.in_front(&lower)) else {
            continue;
        };
        let Some(body) = upper.iter().try_fold(body, |b, p| b.behind(p)) else {
            continue;
        };
        for (_, points) in body.faces() {
            profiles.push(
                points
                    .into_iter()
                    .map(|p| DVec2::new(x(p), z + p.z))
                    .collect::<Vec<_>>(),
            );
        }
    }
    let mut patch = Areas::of(profiles.iter().map(Vec::as_slice));
    if shift.abs() > 1e-9 {
        // Leave the two tips on the blanks; each receives its own bevel.
        let (a, b) = (left.end(false), right.end(false));
        let low = ctx.h0;
        let high = ctx.edge.highest_over((a, b));
        let slot = [
            DVec2::new(a, low),
            DVec2::new(b, low),
            DVec2::new(b, high),
            DVec2::new(a, high),
        ];
        let full = Areas::of([slot.as_slice()]);
        if b - a <= EPS || !full.without(&patch).is_empty() {
            return Err(WallError::ObliqueTee {
                host: ctx.wall.id,
                guest: guest.id,
            });
        }
        patch = full;
        ctx.oblique.push((guest.id, [left, right]));
    }
    ctx.contacts = ctx.contacts.with(&patch);
    Ok(())
}

/// One half of a wall, in elements.
fn build_wall(set: &WallSet, place: &Place, half: Half, segments: &[Segment]) -> Result<BuiltWall> {
    let Place { wall, geo, ends } = *place;
    let zones = Zones::new(wall);
    let mut ops = openings_of(set, wall);
    let mut blocking = wall.framing.blocking_heights.clone();
    let mut tees = ends.tees.clone();
    let is_above = |height: f64| height > wall.height - EPS;
    if half != Half::Whole {
        let across = |op: &&Op| !is_above(op.zb) && op.zt > wall.height + EPS;
        if let Some(op) = ops.iter().find(across) {
            return Err(WallError::OpeningAcrossPlate {
                opening: op.id,
                height: wall.height,
            });
        }
        let wanted = half == Half::Above;
        ops.retain(|op| is_above(op.zb) == wanted);
        blocking.retain(|height| is_above(*height) == wanted);
        let reaches =
            |other: &&Wall| other.base + other.highest() >= wall.base + wall.height + LEAST_GABLE;
        let high: BTreeSet<WallId> = set.walls.iter().filter(reaches).map(|w| w.id).collect();
        tees.retain(|tee| !wanted || high.contains(&tee.other));
    }
    let rules = wall.joint_rules().unwrap_or_default();
    let is_apart = segments.len() > 1;
    let one_piece = Segment::default();
    // None for a layer that does not reach above the level plate, or not into the element.
    let stretch = |layer: usize, lap: f64, segment| -> Result<Option<LayerCtx>> {
        if layer >= wall.layers.len() {
            return Err(WallError::OutOfRange { what: "layers" });
        }
        let (ta, tb) = zones.range(layer);
        let (mut bottom, mut top) = wall.offsets(layer);
        if !wall.cross.is_empty() {
            // Frame to the short side. The outer plate alone gets the extra wood.
            // Sheets and battens start at the long side and are trimmed afterwards.
            // Even a thin plaster course follows the floor; the 1 mm allowance is for stock.
            let solid = wall
                .layers
                .get(layer)
                .is_some_and(|l| l.role == LayerRole::Solid);
            let (lo, hi) = wall.across_layer(layer, true);
            top -= if solid || layer != zones.framing && hi - lo > 1.0 {
                hi
            } else {
                lo
            };
            let (lo, hi) = wall.across_layer(layer, false);
            bottom += if solid || layer != zones.framing && hi - lo > 1.0 {
                lo
            } else {
                hi
            };
        }
        let (u0, u1) = Segment::range(segment, layer_range(place, layer), lap);
        let edge = if u1 - u0 < EPS {
            None
        } else {
            edge_of(wall, layer, top, (u0, u1))
        };
        let foot = match half {
            Half::Above => Foot::level(wall.height),
            _ => foot_of(wall, bottom),
        };
        let edge = match half {
            Half::Whole if foot.is_level() => edge,
            Half::Below => edge.map(|edge| edge.capped(wall.height)),
            // As far as it lies above the lower one.
            Half::Whole | Half::Above => edge.and_then(|edge| edge.above(&foot)),
        };
        let h0 = |edge: &Edge| foot.lowest((edge.start(), edge.end()));
        let Some(edge) = edge.filter(|edge| edge.highest() - h0(edge) > EPS) else {
            if half == Half::Above || is_apart {
                return Ok(None);
            }
            return Err(WallError::OutOfRange {
                what: "layer offset",
            });
        };
        let mut ctx = LayerCtx {
            wall,
            geo,
            layer,
            ta,
            tb,
            u0: edge.start(),
            u1: edge.end(),
            foot,
            h0: h0(&edge),
            edge,
            ends: cuts_of(place, layer),
            contacts: Areas::default(),
            oblique: Vec::new(),
            in_gable: half == Half::Above,
            segment,
        };
        if let Some(core) = wall
            .bearing()
            .filter(|&core| wall.solid_core() && core != layer)
        {
            for tee in tees.iter().filter(|tee| (layer > core) == tee.outside) {
                if let Some(other) = set.walls.iter().find(|other| other.id == tee.other) {
                    contact(&mut ctx, tee, other)?;
                }
            }
        }
        Ok(Some(ctx))
    };
    let lap = |layer: usize| {
        if layer == zones.framing || zones.framing >= wall.layers.len() {
            0.0
        } else {
            rules.lap(layer < zones.framing)
        }
    };
    let mut members = Vec::new();
    let mut panels = Vec::new();
    let mut solids = Vec::new();
    let mut fillings = Vec::new();
    let mut spread = Vec::new();
    let mut notes = Vec::new();
    let mut edges = Vec::new();
    let drawn = drawn_in(set, wall);
    let fields = drawn.keys();
    let fields = fields.filter_map(|id| Some((*id, opening_fields(set, *id)?)));
    let fields: BTreeMap<OpeningId, Fields> = fields.collect();
    let of_openings = fields.values().flat_map(|own| &own.patches).cloned();
    let mut patches: Vec<Patch> = of_openings.collect();
    if half != Half::Above {
        let joints = segments.iter().filter_map(|own| own.start.as_ref());
        patches.extend(patches_beside(
            wall,
            geo,
            ends,
            joints.map(|joint| joint.at),
        )?);
    }
    let not_drawn = BTreeMap::new();
    let at_corners = sheet_ends(place);
    for (segment_no, segment) in segments.iter().enumerate() {
        let context = |layer: usize| stretch(layer, lap(layer), segment);
        // Where rows of sheets meet, the framing gets blocking.
        let mut joints: Vec<f64> = Vec::new();
        for (index, layer) in wall.layers.iter().enumerate() {
            if layer.role == LayerRole::Panel
                && let Some(ctx) = context(index)?
            {
                let ops = openings_in(set, (wall, index), &ops, (&fields, &patches));
                joints.extend(joint_heights(&ctx, &wall.panels, &ops));
            }
        }
        let mut framed: BTreeMap<usize, FrameOutput> = BTreeMap::new();
        for (index, layer) in wall.layers.iter().enumerate() {
            if layer.role == LayerRole::Framing
                && let Some(ctx) = context(index)?
            {
                let main = index == zones.framing;
                let nails = main && half != Half::Above;
                let [first, last] = ends.corners;
                let corners = [
                    first.filter(|_| nails && segment.start.is_none()),
                    last.filter(|_| nails && segment.end.is_none()),
                ];
                // Without parts for this wall its end of the corner has the rules.
                let has_parts = |met: &&Met| nails && met.parts().next().is_some();
                let [first, last] = &ends.met;
                let first = first.as_ref().filter(has_parts);
                let last = last.as_ref().filter(has_parts);
                let met = [
                    first.filter(|_| segment.start.is_none()),
                    last.filter(|_| segment.end.is_none()),
                ];
                let [first, last] = &at_corners;
                let own = |ends: &'_ Vec<SheetEnd>, is_end: bool| -> Vec<SheetEnd> {
                    if nails && is_end {
                        ends.clone()
                    } else {
                        Vec::new()
                    }
                };
                let sheet_ends = [
                    own(first, segment.start.is_none()),
                    own(last, segment.end.is_none()),
                ];
                let is_here = |from: f64, to: f64| segment.holds((from + to) / 2.0);
                let own = ops.iter().filter(|op| is_here(op.x0, op.x1));
                let own: Vec<Op> = own.copied().collect();
                let beside = tees.iter().filter(|tee| main && is_here(tee.lo, tee.hi));
                let beside: Vec<_> = beside.copied().collect();
                let is_lapped = main && is_apart && rules.plate_lap > 0.0;
                let upper_plate = if is_lapped && wall.head_rules().pieces > 1 {
                    stretch(index, rules.plate_lap, segment)?.map(|upper| upper.edge)
                } else {
                    None
                };
                let joint = wall.drawn_joint().filter(|_| nails && is_apart);
                let whole = match joint {
                    Some(_) => stretch(index, 0.0, &one_piece)?,
                    None => None,
                };
                let joint = joint.zip(whole.map(|whole| whole.edge));
                let mut result = frame_layer(&FrameInput {
                    ctx: &ctx,
                    rules: &wall.framing,
                    ops: &own,
                    corners,
                    met,
                    sheet_ends: &sheet_ends,
                    drawn: if main { &drawn } else { &not_drawn },
                    joint,
                    tees: &beside,
                    joint_heights: &joints,
                    blocking: &blocking,
                    upper_plate,
                })?;
                finish_framing(&ctx, &mut result.members)?;
                framed.insert(index, result);
            }
        }
        let supports = framed
            .get(&zones.framing)
            .map(|result| result.support_axes.clone());

        let studs = supports.as_deref().unwrap_or_default();
        for (index, layer) in wall.layers.iter().enumerate() {
            let ops = openings_in(set, (wall, index), &ops, (&fields, &patches));
            if !layer.fill.trim().is_empty()
                && let Some(ctx) = context(index)?
            {
                let mut own = filling(&ctx, layer.fill.trim(), &ops)?;
                finish_sheets(&ctx, &mut own)?;
                fillings.extend(own);
            }
            if layer.role == LayerRole::Membrane
                && layer.thickness > 0.0
                && let Some(ctx) = context(index)?
            {
                let mut own = filling(&ctx, layer.material.trim(), &ops)?;
                finish_sheets(&ctx, &mut own)?;
                spread.extend(own);
            }
            match layer.role {
                LayerRole::Framing => {
                    if let Some(result) = framed.remove(&index) {
                        members.push((index, result.members));
                        panels.extend(result.panels);
                        notes.extend(result.notes);
                        edges.extend(result.edges);
                    }
                }
                LayerRole::Panel | LayerRole::Boards => {
                    let Some(ctx) = context(index)? else {
                        continue;
                    };
                    let rules = if layer.role == LayerRole::Boards {
                        &boards(&wall.layers, index)
                    } else {
                        &wall.panels
                    };
                    let supports = if rules.joints_on_studs {
                        supports.as_deref()
                    } else {
                        None
                    };
                    let mut sheets = panel_layer(&PanelInput {
                        ctx: &ctx,
                        rules,
                        ops: &ops,
                        supports,
                    })?;
                    finish_sheets(&ctx, &mut sheets)?;
                    panels.extend(sheets);
                }
                LayerRole::BattensHorizontal | LayerRole::BattensVertical => {
                    let Some(ctx) = context(index)? else {
                        continue;
                    };
                    let (mut battens, wide) =
                        batten_layer(&ctx, &wall.battens, layer.role, (&ops, studs))?;
                    edges.extend(wide.map(|width| EdgeNote::WideField {
                        wall: wall.id,
                        layer: index,
                        width,
                    }));
                    finish_battens(&ctx, &mut battens)?;
                    members.push((index, battens));
                }
                LayerRole::Solid => {
                    // Wall division belongs to the timbers, never to plaster or masonry.
                    if segment_no != 0 {
                        continue;
                    }
                    let Some(mut ctx) = stretch(index, 0.0, &one_piece)? else {
                        continue;
                    };
                    let mut heads = Vec::new();
                    let mut cut = |u: f64, t: f64, h: f64| -> Result<()> {
                        let origin = geo.world(DVec3::new(0.0, ctx.ta, h));
                        let normal = DVec3::Z - geo.d * u - geo.b * t;
                        heads.push(frato_geom::Plane::new(origin, normal)?);
                        Ok(())
                    };
                    match &layer.cross_slope {
                        RoofCut::Rise(0.0) => {}
                        RoofCut::Rise(slope) => {
                            let [piece] = ctx.edge.pieces() else {
                                return Err(WallError::RoofProfile(wall.id));
                            };
                            let rise = slope * layer.thickness;
                            cut(piece.slope(), *slope, piece.at(0.0) - rise.min(0.0))?;
                            let high = within(
                                piece.from.y.max(piece.to.y) + rise.abs(),
                                0.,
                                MAX_HEIGHT,
                                "height",
                            )?;
                            ctx.edge = Edge::level(ctx.u0, ctx.u1, high);
                        }
                        RoofCut::Faces(faces) => {
                            for &[u, t, c] in faces {
                                cut(u, t, c - wall.offsets(index).1)?;
                            }
                        }
                    }
                    let mut bodies = filling(&ctx, &layer.material, &ops)?;
                    finish_sheets(&ctx, &mut bodies)?;
                    for (piece, body) in bodies.iter_mut().enumerate() {
                        body.key = if piece == 0 {
                            ctx.key("solid")
                        } else {
                            ctx.key(&format!("solid-{piece}"))
                        };
                        body.segment = None;
                        body.head.clone_from(&heads);
                    }
                    solids.extend(bodies);
                }
                LayerRole::Membrane => {}
            }
        }
    }
    let framing_layers = wall
        .layers
        .iter()
        .enumerate()
        .filter(|(_, layer)| layer.role == LayerRole::Framing)
        .map(|(index, _)| index)
        .collect();
    Ok(BuiltWall {
        members,
        panels,
        solids,
        fillings,
        spread,
        framing_layers,
        notes,
        edges,
    })
}

/// Whether the boards of a layer stand: they lie across the studs, and upright on level battens.
pub fn boards_stand(layers: &[Layer], index: usize) -> bool {
    let framing = layers.iter().position(|l| l.role == LayerRole::Framing);
    let is_outside = framing.is_none_or(|framing| framing < index);
    let ends = layers.split_at_checked(index).unwrap_or_default();
    let mut towards_studs: Vec<LayerRole> = if is_outside {
        ends.0.iter().rev().map(|layer| layer.role).collect()
    } else {
        ends.1.iter().skip(1).map(|layer| layer.role).collect()
    };
    towards_studs.retain(|role| *role != LayerRole::Membrane);
    towards_studs.first() == Some(&LayerRole::BattensHorizontal)
}

fn boards(layers: &[Layer], index: usize) -> PanelRules {
    let standing = boards_stand(layers, index);
    PanelRules {
        standing,
        joints_on_studs: !standing,
        ..PanelRules::boards()
    }
}

/// The framing can run past the drawn ends or stop short of them. The openings fit between
/// the studs, so they take their full width and height out of the layer in either case.
fn framing_volume(place: &Place, zones: &Zones, gross: f64, openings: f64) -> Option<f64> {
    let wall = place.wall;
    let main = zones.framing;
    let thickness = wall.layers.get(main)?.thickness;
    let depth = wall.framing.stud_depth.unwrap_or(thickness).min(thickness);
    let cuts = cuts_of(place, main);
    let [start, end] = cuts.map(|cut| cut.end(false));
    let (bottom, top) = wall.offsets(main);
    let square = cuts.iter().all(Cut::is_square);
    if square && (start, end, bottom, top) == (0.0, place.geo.length, 0.0, 0.0) {
        return Some((gross - openings) * depth);
    }
    let edge = edge_of(wall, main, top, (start, end))?;
    let foot = foot_of(wall, bottom);
    if square {
        return Some((edge.area(&foot, (start, end)) - openings) * depth);
    }
    let near = zones.range(main).0;
    let across = (near, near + depth);
    let volume = crate::oblique::between_ends(place.geo, cuts, &edge, foot, across)?;
    Some(volume - openings * depth)
}

fn sums(set: &WallSet, place: &Place, output: &WallOutput) -> WallSums {
    let wall = place.wall;
    let zones = Zones::new(wall);
    let along = (0.0, wall.length());
    let edge = edge_of(wall, zones.framing, 0.0, along);
    let foot = foot_of(wall, 0.0);
    let gross = edge.map_or(0.0, |edge| edge.area(&foot, along));
    let opening_area: f64 = set
        .openings
        .iter()
        .filter(|opening| opening.wall == wall.id)
        .map(|opening| opening.width * opening.height)
        .sum();
    let layers: Vec<LayerSums> = wall
        .layers
        .iter()
        .enumerate()
        .map(|(index, layer)| {
            let mine = output
                .members
                .iter()
                .filter(|m| m.wall == wall.id && m.layer == index);
            let sheets = output
                .panels
                .iter()
                .filter(|p| p.wall == wall.id && p.layer == index);
            LayerSums {
                layer: index,
                name: layer.name.clone(),
                member_count: mine.clone().count(),
                panel_count: sheets.clone().count(),
                timber_length: mine.clone().map(|m| m.length).sum(),
                timber_volume: mine.map(Member::volume).sum(),
                panel_area: sheets.map(|p| p.outline.area()).sum(),
            }
        })
        .collect();
    WallSums {
        wall: wall.id,
        gross_area: gross,
        opening_area,
        net_area: gross - opening_area,
        framing_volume: framing_volume(place, &zones, gross, opening_area),
        timber_length: layers.iter().map(|l| l.timber_length).sum(),
        timber_volume: layers.iter().map(|l| l.timber_volume).sum(),
        member_count: layers.iter().map(|l| l.member_count).sum(),
        panel_count: layers.iter().map(|l| l.panel_count).sum(),
        layers,
    }
}

fn number(value: f64, what: &'static str) -> Result<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(WallError::NotFinite { what })
    }
}

fn within(value: f64, low: f64, high: f64, what: &'static str) -> Result<f64> {
    if number(value, what)? >= low && value <= high {
        Ok(value)
    } else {
        Err(WallError::OutsideLimits {
            what,
            value,
            low,
            high,
        })
    }
}

fn rule(wall: &Wall, ok: bool, what: &'static str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(WallError::BadRule {
            wall: wall.id,
            what,
        })
    }
}

fn range(value: f64, low: f64, high: f64) -> bool {
    value.is_finite() && value >= low && value <= high
}

fn line_ok(line: &[DVec2]) -> bool {
    let nexts = line.iter().skip(1);
    let is_place = |point: &DVec2| {
        range(point.x, -2.0 * MAX_LENGTH, 2.0 * MAX_LENGTH)
            && range(point.y, -2.0 * MAX_HEIGHT, 2.0 * MAX_HEIGHT)
    };
    line.is_empty()
        || line.len() <= MAX_LINE
            && line.iter().all(is_place)
            && line.iter().zip(nexts).all(|(a, b)| a.x <= b.x)
            && line
                .first()
                .zip(line.last())
                .is_some_and(|(a, b)| b.x - a.x >= 1.0)
}

/// The lower edge is one line, and what stands on it stands on a slope, not beside a cliff.
fn foot_ok(wall: &Wall) -> bool {
    wall.foot.is_none_or(|(from, to)| {
        line_ok(&[from, to])
            && (to.y - from.y).abs() <= STEEPEST * (to.x - from.x)
            && !wall.gable_apart
    })
}

fn edge_ok(edge: StartEdge) -> bool {
    match edge {
        StartEdge::Grid(x) => x.is_finite() && x.abs() <= MAX_LENGTH,
        _ => true,
    }
}

fn validate_frame(wall: &Wall, rules: &OpeningRules) -> Result<()> {
    let sides = [rules.lintel_small, rules.lintel_large];
    let sides = sides.iter().all(|&side| range(side, 10.0, 1000.0));
    rule(wall, sides, "lintel section")?;
    rule(
        wall,
        (1..=2).contains(&rules.lintel_pieces),
        "lintel pieces",
    )?;
    rule(
        wall,
        range(rules.sill_thickness, 10.0, 500.0),
        "sill thickness",
    )?;
    rule(
        wall,
        rules.kings.max(rules.jacks) <= MOST_STUDS,
        "studs beside openings",
    )
}

fn validate_details(wall: &Wall, details: &Details) -> Result<()> {
    let ends = details.end.map(|end| (end.studs, end.gap));
    let corner = details.corner.map(|corner| (corner.studs, corner.gap));
    for (studs, gap) in ends.into_iter().chain(corner) {
        let ok = studs <= MOST_STUDS && range(gap, 0.0, 1000.0);
        rule(wall, ok, "studs at an end")?;
    }
    if let Some(corner) = details.corner {
        let bases = [Backing::None, Backing::Upright, Backing::Flat];
        let ok = bases.contains(&corner.base) && range(corner.reach, 0.0, 500.0);
        rule(wall, ok, "nailing base")?;
    }
    for tee in [details.tee, details.inner_corner].into_iter().flatten() {
        let ok = tee.base != Backing::Upright
            && range(tee.reach, 0.0, 500.0)
            && range(tee.every, 200.0, 5000.0);
        rule(wall, ok, "nailing base")?;
    }
    for frame in [&details.window, &details.door].into_iter().flatten() {
        validate_frame(wall, frame)?;
    }
    let limit = |value: f64, least: f64, most: f64| value == 0.0 || range(value, least, most);
    if let Some(joint) = &details.joint {
        let ok = limit(joint.longest, 1000.0, MAX_LENGTH)
            && limit(joint.heaviest, 50.0, 1.0e6)
            && (1..=MOST_STUDS).contains(&joint.studs)
            && range(joint.gap, 0.0, 1000.0)
            && range(joint.sheet_lap, 0.0, 300.0)
            && range(joint.sheet_lap_inside, 0.0, 300.0)
            && range(joint.plate_lap, 0.0, 5000.0);
        rule(wall, ok, "joints between elements")?;
    }
    if let Some(joint) = &details.roof_joint {
        let limits = joint.limits;
        let ok = limit(limits.widest, 1000.0, MAX_LENGTH)
            && limit(limits.longest, 1000.0, MAX_LENGTH)
            && limit(limits.heaviest, 50.0, 1.0e6);
        rule(wall, ok, "joints between elements of a roof")?;
    }
    for (plates, least) in [(&details.foot, 0), (&details.head, 1)] {
        if let Some(plates) = plates {
            rule(
                wall,
                (least..=3).contains(&plates.pieces) && range(plates.thickness, 10.0, 500.0),
                "plates",
            )?;
        }
    }
    let is_ruled = |situation| details.situations().any(|own| own == situation);
    let mut drawn = details.drawn.iter();
    let ok = drawn.all(|(situation, drawn)| {
        let is_framed = !matches!(
            situation,
            Situation::RoofJoint
                | Situation::OnWall
                | Situation::BattenFloor
                | Situation::BattenPlate
        );
        drawn.is_sound() && is_ruled(*situation) && is_framed
    });
    rule(wall, ok, "drawn detail")
}

/// Whether the rules of a wall can be used at all, whatever its measures.
pub fn check_rules(wall: &Wall) -> Result<()> {
    validate_rules(wall)
}

fn validate_rules(wall: &Wall) -> Result<()> {
    let f = &wall.framing;
    let p = &wall.panels;
    let b = &wall.battens;
    rule(wall, range(f.stud_width, 10.0, 500.0), "stud width")?;
    rule(
        wall,
        f.stud_depth.is_none_or(|depth| range(depth, 10.0, 1000.0)),
        "stud depth",
    )?;
    rule(
        wall,
        range(f.spacing, f.stud_width + 10.0, 5000.0) && edge_ok(f.start_edge),
        "stud spacing",
    )?;
    rule(wall, range(f.plate_height, 10.0, 500.0), "plate height")?;
    rule(wall, (1..=2).contains(&f.top_plates), "top plates")?;
    validate_frame(wall, &OpeningRules::of(f))?;
    validate_details(wall, &wall.details)?;
    let own = [&wall.start_detail, &wall.end_detail, &wall.joint_detail];
    for own in own.into_iter().flatten() {
        validate_details(wall, &own.details)?;
    }
    rule(
        wall,
        range(f.min_clear, 0.0, 1000.0),
        "minimum clear distance",
    )?;
    rule(
        wall,
        f.blocking_heights.len() <= 20
            && f.blocking_heights
                .iter()
                .all(|&height| range(height, 0.0, MAX_HEIGHT)),
        "blocking height",
    )?;
    rule(
        wall,
        range(p.sheet_width, 100.0, 10_000.0) && range(p.sheet_length, 100.0, 10_000.0),
        "sheet size",
    )?;
    let mut lengths = p.lengths.values();
    rule(
        wall,
        p.lengths.len() <= MAX_LAYERS
            && lengths.all(|own| {
                own.len() <= MAX_LENGTHS && own.iter().all(|&length| range(length, 100.0, 10_000.0))
            }),
        "sheet size",
    )?;
    rule(wall, range(p.smallest_strip, 0.0, 1000.0), "smallest strip")?;
    rule(
        wall,
        range(p.row_offset, 0.0, 10_000.0) && edge_ok(p.start_edge),
        "row offset",
    )?;
    rule(wall, range(b.width, 5.0, 500.0), "batten width")?;
    rule(
        wall,
        range(b.vertical_spacing, b.width + 10.0, 5000.0)
            && range(b.horizontal_spacing, b.width + 10.0, 5000.0)
            && range(b.smallest_piece, 0.0, 5000.0)
            && edge_ok(b.start_edge),
        "batten spacing",
    )?;
    Ok(())
}

fn validate(set: &WallSet) -> Result<()> {
    if set.walls.len() > MAX_WALLS {
        return Err(WallError::TooMany { what: "walls" });
    }
    if set.openings.len() > MAX_OPENINGS {
        return Err(WallError::TooMany { what: "openings" });
    }
    within(set.junction_tolerance, 0.0, 100.0, "tolerance")?;
    let mut seen = BTreeSet::new();
    for wall in &set.walls {
        if !seen.insert(wall.id) {
            return Err(WallError::DuplicateWall(wall.id));
        }
        validate_wall(wall)?;
    }
    let mut seen = BTreeSet::new();
    let mut in_wall: BTreeMap<WallId, usize> = BTreeMap::new();
    for opening in &set.openings {
        let count = in_wall.entry(opening.wall).or_default();
        *count += 1;
        if *count > MAX_OPENINGS_PER_WALL {
            return Err(WallError::TooMany { what: "openings" });
        }
        if !seen.insert(opening.id) {
            return Err(WallError::DuplicateOpening(opening.id));
        }
        let wall = set
            .walls
            .iter()
            .find(|wall| wall.id == opening.wall)
            .ok_or(WallError::UnknownWall {
                opening: opening.id,
                wall: opening.wall,
            })?;
        validate_opening(opening, wall)?;
        if let Some(own) = &opening.detail {
            validate_details(wall, &own.details)?;
        }
    }
    for (i, a) in set.openings.iter().enumerate() {
        for b in set.openings.iter().skip(i + 1).filter(|b| b.wall == a.wall) {
            let across = a.position < b.position + b.width + OPENING_GAP
                && b.position < a.position + a.width + OPENING_GAP;
            let up = a.sill < b.sill + b.height + OPENING_GAP
                && b.sill < a.sill + a.height + OPENING_GAP;
            if across && up {
                return Err(WallError::OpeningsOverlap {
                    first: a.id,
                    second: b.id,
                });
            }
        }
    }
    Ok(())
}

fn validate_wall(wall: &Wall) -> Result<()> {
    for point in [wall.start, wall.end] {
        number(point.x, "start point")?;
        number(point.y, "end point")?;
        within(point.x, -MAX_COORDINATE, MAX_COORDINATE, "position")?;
        within(point.y, -MAX_COORDINATE, MAX_COORDINATE, "position")?;
    }
    within(wall.base, -MAX_COORDINATE, MAX_COORDINATE, "base height")?;
    let length = wall.length();
    if length < 1.0 {
        return Err(WallError::NoLength {
            wall: wall.id,
            length,
        });
    }
    within(length, 1.0, MAX_LENGTH, "length")?;
    within(wall.height, 1.0, MAX_HEIGHT, "height")?;
    if wall.layers.is_empty() {
        return Err(WallError::NoLayers(wall.id));
    }
    if wall.layers.len() > MAX_LAYERS {
        return Err(WallError::TooMany { what: "layers" });
    }
    if let Some(core) = wall.core {
        rule(
            wall,
            wall.layers
                .get(core)
                .is_some_and(|l| matches!(l.role, LayerRole::Solid | LayerRole::Framing)),
            "bearing layer",
        )?;
    }
    for (index, layer) in wall.layers.iter().enumerate() {
        rule(
            wall,
            layer.cross_slope.is_flat()
                || layer.role == LayerRole::Solid
                    && match &layer.cross_slope {
                        RoofCut::Rise(slope) => slope.abs() <= 10.0,
                        RoofCut::Faces(faces) => {
                            (1..=32).contains(&faces.len())
                                && faces.iter().all(|[u, t, c]| {
                                    u.abs() <= STEEPEST
                                        && t.abs() <= 10.
                                        && c.abs() <= MAX_COORDINATE
                                })
                        }
                    },
            "cross slope",
        )?;
        if layer.role == LayerRole::Solid {
            rule(
                wall,
                !layer.material.trim().is_empty()
                    && layer.fill.is_empty()
                    && layer.fixing.is_none(),
                "solid course",
            )?;
        }
        if number(layer.thickness, "thickness")? <= 0.0 {
            return Err(WallError::LayerWithoutThickness {
                wall: wall.id,
                layer: index,
            });
        }
        within(layer.thickness, 0.0, 5000.0, "thickness")?;
        for offset in [layer.bottom, layer.top, layer.start, layer.end] {
            within(offset, -MAX_LENGTH, MAX_LENGTH, "layer offset")?;
        }
    }
    let mut lines = wall.layers.iter().map(|layer| &layer.line);
    rule(
        wall,
        line_ok(&wall.line) && lines.all(|line| line_ok(line)),
        "upper edge",
    )?;
    rule(wall, foot_ok(wall), "lower edge")?;
    let rises = [wall.cross.foot, wall.cross.top];
    rule(
        wall,
        rises
            .into_iter()
            .flatten()
            .all(|v| v.is_finite() && v.abs() <= 0.05 + 1e-12),
        "floor slope",
    )?;
    let is_near = |value: f64| range(value, -MAX_LENGTH, MAX_LENGTH);
    let mut notches = wall.notches.iter();
    rule(
        wall,
        wall.notches.len() <= MAX_NOTCHES
            && notches.all(|own| is_near(own.from) && is_near(own.to) && is_near(own.top)),
        "notches of the outer layers",
    )?;
    let inner = &wall.inner;
    let mut gaps = inner.gaps.iter();
    rule(
        wall,
        range(wall.storey_lap.lap, 0.0, 300.0)
            && [inner.foot, inner.head]
                .iter()
                .all(|own| range(*own, -300.0, 300.0))
            && inner.gaps.len() <= MAX_NOTCHES
            && gaps.all(|own| is_near(own.0) && is_near(own.1)),
        "lap over the joint of the storeys",
    )?;
    let mut joints = BTreeSet::new();
    let mut given = wall.joints.iter();
    rule(
        wall,
        wall.joints.len() <= MAX_JOINTS
            && given.all(|joint| {
                range(joint.position, -MAX_LENGTH, MAX_LENGTH) && joints.insert(joint.id)
            }),
        "joints between elements",
    )?;
    validate_rules(wall)?;
    if wall.layers.iter().any(|l| l.role == LayerRole::Framing) {
        let needed = 2.0 * wall.framing.stud_width;
        if length < needed {
            return Err(WallError::WallTooShort {
                wall: wall.id,
                length,
                needed,
            });
        }
    }
    Ok(())
}

fn validate_opening(opening: &Opening, wall: &Wall) -> Result<()> {
    within(opening.position, -MAX_LENGTH, MAX_LENGTH, "position")?;
    within(opening.width, 0.0, MAX_LENGTH, "width")?;
    within(opening.height, 0.0, MAX_HEIGHT, "height")?;
    within(opening.sill, -MAX_HEIGHT, MAX_HEIGHT, "sill height")?;
    if opening.width <= 0.0 || opening.height <= 0.0 {
        return Err(WallError::OutOfRange { what: "width" });
    }
    let is_near = |reach: &Reach| {
        let all = [reach.start, reach.end, reach.bottom, reach.top];
        all.iter().all(|end| range(*end, -MAX_REACH, MAX_REACH))
    };
    let mut further = opening.further.iter();
    if opening.further.len() >= fields::MOST
        || !further.all(|own| own.len() <= MAX_LAYERS && own.iter().all(is_near))
    {
        return Err(WallError::OutOfRange {
            what: "layer at an opening",
        });
    }
    let ends = |reach: &Reach| {
        is_near(reach)
            && opening.width - reach.start - reach.end >= LEAST_OPEN
            && opening.height - reach.bottom - reach.top >= LEAST_OPEN
    };
    if opening.reaches.len() > MAX_LAYERS || !opening.reaches.iter().all(ends) {
        return Err(WallError::OutOfRange {
            what: "layer at an opening",
        });
    }
    let beyond = WallError::OpeningBeyondWall {
        opening: opening.id,
        wall: wall.id,
    };
    let (from, to) = (opening.position, opening.position + opening.width);
    let along = (from.min(0.0), to.max(wall.length()));
    let edge = edge_of(
        wall,
        wall.bearing().unwrap_or(wall.layers.len()),
        0.0,
        along,
    );
    for (i, layer) in wall
        .layers
        .iter()
        .enumerate()
        .filter(|(_, l)| l.role == LayerRole::Solid)
    {
        let reach = opening.reach(0, i);
        let span = (from + reach.start, to - reach.end);
        let top = opening.sill + opening.height - reach.top;
        let through_head = match &layer.cross_slope {
            RoofCut::Faces(faces) => faces.iter().any(|[u, t, c]| {
                (u * span.0).min(u * span.1) + (t * layer.thickness).min(0.) + c - wall.offsets(i).1
                    + EPS
                    < top
            }),
            RoofCut::Rise(_) => false,
        };
        if through_head
            || edge_of(wall, i, layer.top, along).is_none_or(|edge| edge.lowest(span) + EPS < top)
        {
            return Err(beyond);
        }
    }
    let top = edge.map_or(0.0, |edge| edge.lowest((from, to)));
    let ground = foot_of(wall, 0.0).highest((from, to));
    if from < -EPS
        || to > wall.length() + EPS
        || opening.sill < ground - EPS
        || opening.sill + opening.height > top + EPS
    {
        return Err(beyond);
    }
    Ok(())
}
