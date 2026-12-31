//! Small pictures of construction details, drawn from walls that are really built with them: corners and
//! ends cut level and seen from above, openings from the side, foot and head cut across the wall.

use frato_command::{DetailPicture, Language, PictureShape};
use frato_geom::{Aabb, DVec2};
use frato_wall::{
    BuildUp, Chosen, Details, JointRules, LayerRole, Opening, OpeningId, OpeningKind, Side,
    Situation, Wall, WallId, WallJoint, WallSet,
};

use crate::detail_groups::{Group, shipped_by_id, situation};
use crate::elements::Densities;
use crate::wall_plan::WallPlan;

/// How far a picture reaches from the place it is about, in mm.
const REACH: f64 = 700.0;
/// Where a wall is cut level: above the middle, where noggings are seen from above.
const CUT: f64 = 1_300.0;
const HEIGHT: f64 = 2_500.0;
/// The length of the walls in the pictures. A stud of the grid stands at 1250.
const LENGTH: f64 = 2_500.0;

/// From where a detail is looked at.
#[derive(Clone, Copy, PartialEq)]
enum View {
    /// From above, cut level.
    Plan,
    /// From the room, only the framing.
    Front,
    /// Along the wall, cut across it at a stud.
    Across,
}

struct Sample {
    set: WallSet,
    view: View,
    /// The part that is shown, in the directions of the picture.
    low: DVec2,
    high: DVec2,
}

/// A wall of the sample with these ends. All stand with their body to the right.
fn wall(group: &Group, id: u32, [start, end]: [[f64; 2]; 2], which: BuildUp) -> Wall {
    let mut wall = Wall {
        id: WallId(id),
        start: start.into(),
        end: end.into(),
        height: HEIGHT,
        side: Side::Right,
        ..group.sample(which)
    };
    // The grid of the group could begin anywhere.
    wall.framing.start_edge = frato_wall::StartEdge::WallStart;
    wall
}

/// Walls that have such a place, all built with the detail.
fn sample(group: &Group, detail: &Chosen) -> Option<Sample> {
    let situation = situation(detail)?;
    let built = |id, line, which| {
        let mut wall = wall(group, id, line, which);
        wall.details.take(situation, &detail.details);
        // The walls are too short to be taken apart, and stand in one piece where it is not about the joint.
        if situation == Situation::Joint {
            wall.details.joint = detail.details.joint.map(|rules| JointRules {
                longest: 0.0,
                heaviest: 0.0,
                ..rules
            });
        } else {
            wall.details.take(Situation::Joint, &Details::default());
        }
        wall
    };
    let outer = |id, line| built(id, line, BuildUp::Outer);
    let mut first = outer(1, [[0.0, 0.0], [LENGTH, 0.0]]);
    if situation == Situation::Joint {
        first.joints = vec![WallJoint {
            id: 1,
            position: LENGTH / 2.0,
        }];
    }
    let depth = first.thickness();
    let around = |x: f64, y: f64| {
        let low = DVec2::new(x - REACH, y - REACH);
        (low, low + DVec2::splat(2.0 * REACH))
    };
    let opening = |kind, width, height, sill| Opening {
        id: OpeningId(1),
        wall: WallId(1),
        kind,
        position: (LENGTH - width) / 2.0,
        width,
        height,
        sill,
        reaches: Vec::new(),
        further: Vec::new(),
        filled: Vec::new(),
        detail: None,
        u_value: None,
    };
    let whole = (DVec2::ZERO, DVec2::new(LENGTH, HEIGHT));
    let band = |low: f64, high: f64| {
        let side = (REACH - depth) / 2.0;
        (DVec2::new(-depth - side, low), DVec2::new(side, high))
    };
    let (view, others, openings, (low, high)) = match situation {
        Situation::End => (
            View::Plan,
            None,
            None,
            around(LENGTH - 0.6 * REACH, -depth / 2.0),
        ),
        Situation::Corner => {
            let second = outer(2, [[LENGTH, 0.0], [LENGTH, LENGTH]]);
            let place = around(LENGTH - 0.4 * REACH, 0.4 * REACH);
            (View::Plan, Some(second), None, place)
        }
        Situation::InnerCorner => {
            let second = outer(2, [[LENGTH, 0.0], [LENGTH, -LENGTH]]);
            let place = around(LENGTH - 0.4 * REACH, -0.4 * REACH);
            (View::Plan, Some(second), None, place)
        }
        Situation::Tee => {
            let x = LENGTH / 2.0;
            let second = built(2, [[x, 0.0], [x, LENGTH]], BuildUp::Inner);
            let middle = x + second.thickness() / 2.0;
            (View::Plan, Some(second), None, around(middle, 0.3 * REACH))
        }
        Situation::Window => {
            let window = opening(OpeningKind::Window, 1_000.0, 1_000.0, 900.0);
            (View::Front, None, Some(window), whole)
        }
        Situation::Door => {
            let door = opening(OpeningKind::Door, 885.0, 2_005.0, 0.0);
            (View::Front, None, Some(door), whole)
        }
        Situation::Joint => (View::Plan, None, None, around(LENGTH / 2.0, -depth / 2.0)),
        // There is no wall that they could be shown at.
        Situation::RoofJoint
        | Situation::OnWall
        | Situation::BattenFloor
        | Situation::BattenPlate => return None,
        Situation::Foot => (View::Across, None, None, band(-60.0, REACH - 60.0)),
        Situation::Head => {
            let top = HEIGHT + 60.0;
            (View::Across, None, None, band(top - REACH, top))
        }
    };
    Some(Sample {
        set: WallSet {
            walls: std::iter::once(first).chain(others).collect(),
            openings: openings.into_iter().collect(),
            ..WallSet::default()
        },
        view,
        low,
        high,
    })
}

/// The picture of one detail; empty if the walls of the picture cannot be built with it.
fn picture(group: &Group, detail: &Chosen) -> DetailPicture {
    let Some(sample) = sample(group, detail) else {
        return DetailPicture::default();
    };
    let view = sample.view;
    let plan = WallPlan {
        lifts: Vec::new(),
        densities: Densities::default(),
        language: Language::default(),
        set: sample.set,
        under: Vec::new(),
        under_floor: Vec::new(),
    };
    let built = plan.build().unwrap_or_default();
    // In every sample the parts lie along the axes, so the box around a part is the part.
    let flat = |around: &Aabb| {
        let (low, high) = (around.min, around.max);
        match view {
            View::Plan => (low.truncate(), high.truncate()),
            View::Front => (DVec2::new(low.x, low.z), DVec2::new(high.x, high.z)),
            View::Across => (DVec2::new(low.y, low.z), DVec2::new(high.y, high.z)),
        }
    };
    let mut parts = Vec::with_capacity(built.parts.len());
    for part in &built.parts {
        let role = plan.layer_of(&part.key);
        let role = role.and_then(|(wall, layer)| Some(wall.layers.get(layer)?.role));
        let is_framing = role == Some(LayerRole::Framing);
        let Some(around) = part.element.bounds() else {
            continue;
        };
        let middle = LENGTH / 2.0;
        let is_cut = match view {
            View::Plan => around.min.z < CUT && around.max.z > CUT,
            View::Front => false,
            View::Across => around.min.x < middle && around.max.x > middle,
        };
        let is_seen = match view {
            View::Plan => is_cut || is_framing && around.max.z <= CUT,
            View::Front => is_framing,
            View::Across => is_cut,
        };
        let (low, high) = flat(&around);
        let (low, high) = (low.max(sample.low), high.min(sample.high));
        if is_seen && low.x < high.x && low.y < high.y {
            let shape = PictureShape {
                outline: vec![
                    [low.x, low.y],
                    [high.x, low.y],
                    [high.x, high.y],
                    [low.x, high.y],
                ],
                is_cut,
                is_timber: role != Some(LayerRole::Panel),
            };
            parts.push((is_cut, around.max.z, shape));
        }
    }
    // What is cut lies over what is seen below it, and that by its height.
    parts.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    DetailPicture {
        low: sample.low.to_array(),
        high: sample.high.to_array(),
        shapes: parts.into_iter().map(|(_, _, shape)| shape).collect(),
    }
}

/// The pictures of all details of a group, in the order in which the views have them.
pub(crate) fn pictures(group: &Group) -> Vec<DetailPicture> {
    let ours = shipped_by_id(&group.id, Language::German).filter(|_| group.state == 0);
    let group = ours.unwrap_or(group);
    let details = Situation::ALL.into_iter().flat_map(|one| group.of(one));
    details.map(|detail| picture(group, detail)).collect()
}
