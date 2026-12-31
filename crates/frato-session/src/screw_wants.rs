//! Which timbers of the walls of one plan are to be screwed to others by a rule. Where they really are, and what lies
//! above and below, is seen in the drawing: see `element_screws.rs`. Specification: `docs/specs/element-screws.md`,
//! section 3.

use std::collections::BTreeMap;

use frato_geom::{DVec2, DVec3};
use frato_wall::{
    Chosen, Junction, JunctionKind, LayerRole, Member, MemberRole, ScrewRule, Situation, Wall,
    WallId, WallOutput, WallSegment,
};

use crate::wall_plan::{WallPlan, direction, inward};

/// Timbers this near to the place where elements meet can belong to a row.
const NEAR: f64 = 600.0;
/// Timbers whose edges are no further apart than this stand at the same place.
const SAME: f64 = 1.0;

/// A row that a rule asks for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Want {
    /// What it is: see section 5 of the specification.
    pub key: String,
    pub situation: Situation,
    pub rule: ScrewRule,
    /// The wall whose rule it is.
    pub by: u32,
    /// The wall of the first timber, and the other one if there is one.
    pub walls: (u32, Option<u32>),
    /// The keys of the timbers. What nobody knows without the rest of the drawing is empty: the timbers of a floor, or
    /// the plates of the wall below.
    pub first: Vec<String>,
    pub second: Vec<String>,
    pub through: Vec<String>,
    /// From the first timber to the second.
    pub direction: DVec3,
    /// Along the row.
    pub along: DVec3,
    /// How thick what lies between them is.
    pub between: f64,
    /// Where there is no wall, as places on `along` in the world.
    pub without: Vec<(f64, f64)>,
    /// Of a joint: how far from the start of the wall.
    pub place: Option<f64>,
    /// Of a piece of a plate: from where to where on the wall it lies.
    pub span: Option<(f64, f64)>,
}

/// The framing of one wall.
struct Framed<'a> {
    wall: &'a Wall,
    along: DVec3,
    members: Vec<&'a Member>,
}

impl Framed<'_> {
    /// The upright timbers of the wall or of its gable, but for what only fills a slanting tip.
    fn uprights(&self, in_gable: bool) -> impl Iterator<Item = &Member> {
        let all = self.members.iter().copied();
        all.filter(move |own| own.role.is_vertical() && own.in_gable == in_gable && !is_tip(own))
    }

    /// The upright timbers at one end that lie furthest out.
    fn last(&self, at_start: bool) -> Vec<String> {
        outermost(self.uprights(false), at_start)
    }

    /// The upright timbers near a place, those in the tips as well if they are wanted.
    fn near(&self, place: f64, reach: f64) -> impl Iterator<Item = &Member> {
        let is_near =
            move |own: &&Member| own.wall_max.x >= place - reach && own.wall_min.x <= place + reach;
        self.uprights(false).filter(is_near)
    }

    /// The place of the end of its framing.
    fn end(&self, at_start: bool) -> f64 {
        let ends = self.uprights(false).map(|own| match at_start {
            true => own.wall_min.x,
            false => own.wall_max.x,
        });
        match at_start {
            true => ends.fold(f64::MAX, f64::min),
            false => ends.fold(f64::MIN, f64::max),
        }
    }

    /// The timbers that fill the tips of a framing that ends at an angle.
    fn tips(&self) -> impl Iterator<Item = &Member> {
        self.members.iter().copied().filter(|own| is_tip(own))
    }

    /// The way out of the wall at one of its ends.
    fn out(&self, at_start: bool) -> DVec3 {
        if at_start { -self.along } else { self.along }
    }
}

fn is_tip(member: &Member) -> bool {
    let name = member.key.rsplit('/').next();
    name.is_some_and(|name| name.starts_with("tip-"))
}

/// Those that begin first, or those that end last.
fn outermost<'a>(all: impl Iterator<Item = &'a Member>, at_start: bool) -> Vec<String> {
    let place = |own: &Member| {
        if at_start {
            -own.wall_min.x
        } else {
            own.wall_max.x
        }
    };
    let all: Vec<&Member> = all.collect();
    let far = all.iter().map(|own| place(own)).fold(f64::MIN, f64::max);
    let own = all.into_iter().filter(|own| place(own) >= far - SAME);
    own.map(|own| own.key.clone()).collect()
}

fn keys<'a>(all: impl Iterator<Item = &'a Member>) -> Vec<String> {
    all.map(|own| own.key.clone()).collect()
}

fn end_word(at_start: bool) -> &'static str {
    if at_start { "start" } else { "end" }
}

/// Whether any situation of the wall has a rule.
fn has_rules(wall: &Wall) -> bool {
    let chosen = [&wall.start_detail, &wall.end_detail, &wall.joint_detail];
    let mut chosen = chosen.into_iter().flatten();
    !wall.details.screws.is_empty() || chosen.any(|own| !own.details.screws.is_empty())
}

/// What the rules of these walls ask for, in no order.
pub(crate) fn wants(plan: &WallPlan, output: &WallOutput) -> Vec<Want> {
    if !plan.set.walls.iter().any(has_rules) {
        return Vec::new();
    }
    let framed = plan.set.walls.iter().filter_map(|wall| {
        let mut layers = wall.layers.iter();
        let framing = layers.position(|layer| layer.role == LayerRole::Framing)?;
        let own = Framed {
            wall,
            along: direction(wall).extend(0.0),
            members: Vec::new(),
        };
        Some((wall.id, (framing, own)))
    });
    let mut framed: BTreeMap<WallId, (usize, Framed<'_>)> = framed.collect();
    for member in &output.members {
        if let Some((framing, own)) = framed.get_mut(&member.wall)
            && *framing == member.layer
        {
            own.members.push(member);
        }
    }
    let framed: BTreeMap<WallId, Framed<'_>> =
        framed.into_iter().map(|(id, (_, own))| (id, own)).collect();
    let mut out = Vec::new();
    let segments: BTreeMap<(WallId, bool, usize), &WallSegment> = output
        .segments
        .iter()
        .map(|own| ((own.wall, own.in_gable, own.index), own))
        .collect();
    for segment in segments.values().filter(|own| own.index > 0) {
        out.extend(
            framed
                .get(&segment.wall)
                .and_then(|own| joint(own, segment)),
        );
    }
    for junction in &output.junctions {
        let (Some(runs), Some(butts)) = (
            framed.get(&junction.runs_through),
            framed.get(&junction.butts),
        ) else {
            continue;
        };
        out.extend(match junction.kind {
            JunctionKind::Corner => corner(junction, runs, butts),
            JunctionKind::Tee => tee(junction, butts, runs),
        });
    }
    for own in framed.values() {
        plates(plan, own, &mut out);
    }
    out
}

/// The joint at the start of an element.
fn joint(own: &Framed<'_>, segment: &WallSegment) -> Option<Want> {
    let rule = *own.wall.screw_rule(Situation::Joint, None)?;
    let (at, id) = (segment.from, own.wall.id.0);
    let near = || {
        let all = own.uprights(segment.in_gable);
        all.filter(move |own| own.wall_max.x >= at - NEAR && own.wall_min.x <= at + NEAR)
    };
    let of = |index: Option<usize>| near().filter(move |own| own.segment == index);
    let before = segment.index.checked_sub(1);
    let gable = if segment.in_gable { "g/" } else { "" };
    Some(Want {
        key: format!("joint/w{id}/{gable}{}", segment.joint),
        situation: Situation::Joint,
        rule,
        by: id,
        walls: (id, None),
        first: outermost(of(before), false),
        second: outermost(of(Some(segment.index)), true),
        through: keys(of(before).chain(of(None))),
        direction: own.along,
        along: DVec3::Z,
        between: 0.0,
        without: Vec::new(),
        place: Some(at),
        span: None,
    })
}

/// The rule that was chosen for one of these ends of walls, or else that of a wall.
fn chosen_rule(
    situation: Situation,
    ends: &[(&Framed<'_>, bool)],
    usual: &Framed<'_>,
) -> Option<(ScrewRule, u32)> {
    let own = ends.iter().find_map(|(own, at_start)| {
        let details = own
            .wall
            .chosen(*at_start)
            .map(|own: &Chosen| &own.details)?;
        Some((*details.screws.get(&situation)?, own.wall.id.0))
    });
    own.or_else(|| {
        let rule = usual.wall.details.screws.get(&situation)?;
        Some((*rule, usual.wall.id.0))
    })
}

fn corner(junction: &Junction, runs: &Framed<'_>, butts: &Framed<'_>) -> Option<Want> {
    let (runs_at, butts_at) = (junction.runs_at_start?, junction.butts_at_start);
    let (situation, rule) = if junction.room_corner {
        let ends = [(runs, runs_at), (butts, butts_at)];
        let situation = Situation::Corner;
        (situation, chosen_rule(situation, &ends, runs))
    } else {
        let situation = Situation::InnerCorner;
        (
            situation,
            chosen_rule(situation, &[(butts, butts_at)], runs),
        )
    };
    let (rule, by) = rule?;
    let mut ends = [(butts, butts_at), (runs, runs_at)];
    if junction.is_halved {
        ends.sort_by_key(|(own, _)| own.wall.id);
    }
    let [(first, first_at), (second, second_at)] = ends;
    let mut names = ends.map(|(own, at_start)| (own.wall.id.0, end_word(at_start)));
    names.sort_unstable();
    let [(low, low_end), (high, high_end)] = names;
    let own = first.near(first.end(first_at), NEAR);
    Some(Want {
        key: format!("corner/w{low}-{low_end}/w{high}-{high_end}"),
        situation,
        rule,
        by,
        walls: (first.wall.id.0, Some(second.wall.id.0)),
        first: first.last(first_at),
        second: keys(second.near(second.end(second_at), NEAR)),
        through: keys(own.chain(first.tips()).chain(second.tips())),
        direction: first.out(first_at),
        along: DVec3::Z,
        between: 0.0,
        without: Vec::new(),
        place: None,
        span: None,
    })
}

fn tee(junction: &Junction, guest: &Framed<'_>, host: &Framed<'_>) -> Option<Want> {
    let at_start = junction.butts_at_start;
    let situation = Situation::Tee;
    let (rule, by) = chosen_rule(situation, &[(guest, at_start)], host)?;
    let (own, other) = (guest.wall.id.0, host.wall.id.0);
    let place = (junction.at - host.wall.start).dot(direction(host.wall));
    let noggings = format!("junction-nogging{own}-");
    let noggings = host.members.iter().copied().filter(|member| {
        let name = member.key.rsplit('/').next();
        name.is_some_and(|name| name.starts_with(&noggings))
    });
    let away = guest.out(at_start);
    let (between, share) = lining(host.wall, away.truncate());
    Some(Want {
        key: format!("tee/w{own}-{}/w{other}", end_word(at_start)),
        situation,
        rule,
        by,
        walls: (own, Some(other)),
        first: guest.last(at_start),
        second: keys(
            host.near(place, NEAR + guest.wall.thickness())
                .chain(noggings),
        ),
        through: keys(guest.near(guest.end(at_start), NEAR).chain(guest.tips())),
        direction: away,
        along: DVec3::Z,
        between: between / share.max(0.1),
        without: Vec::new(),
        place: None,
        span: None,
    })
}

/// How thick what lies on the framing of a wall is where something arrives in this direction, and how much of that
/// direction is square to the wall.
fn lining(wall: &Wall, arrives: DVec2) -> (f64, f64) {
    let share = arrives.dot(inward(wall));
    let mut layers = wall.layers.iter();
    let inner: f64 = layers
        .by_ref()
        .take_while(|layer| layer.role != LayerRole::Framing)
        .map(|layer| layer.thickness)
        .sum();
    let outer: f64 = layers.map(|layer| layer.thickness).sum();
    if share > 0.0 {
        return (inner, share);
    }
    // Studs that are less deep than their layer lie at its inner side.
    let mut layers = wall.layers.iter();
    let framing = layers.find(|layer| layer.role == LayerRole::Framing);
    let framing = framing.map_or(0.0, |layer| layer.thickness);
    let depth = wall.framing.stud_depth.unwrap_or(framing);
    (outer + (framing - depth).max(0.0), -share)
}

/// Level plates with nothing of the same wall below them, or above them, from the start of the wall on.
fn outer_plates<'a>(all: &[&'a Member], is_lowest: bool) -> Vec<&'a Member> {
    let is_beyond = |other: &Member, own: &Member| {
        let further = if is_lowest {
            other.wall_min.z < own.wall_min.z - SAME
        } else {
            other.wall_max.z > own.wall_max.z + SAME
        };
        further
            && other.wall_max.x > own.wall_min.x + SAME
            && other.wall_min.x < own.wall_max.x - SAME
    };
    let outer = all
        .iter()
        .filter(|own| !all.iter().any(|other| is_beyond(other, own)));
    let mut outer: Vec<&Member> = outer.copied().collect();
    outer.sort_by(|a, b| {
        let place = |own: &Member| (own.wall_min.x, own.wall_min.y);
        let (a, b) = (place(a), place(b));
        a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
    });
    outer
}

/// The rows of a wall on what is below it, and of a floor on the wall.
fn plates(plan: &WallPlan, own: &Framed<'_>, out: &mut Vec<Want>) {
    let (wall, id) = (own.wall, own.wall.id.0);
    let of = |role: MemberRole, in_gable: bool| -> Vec<&Member> {
        let is_level = |member: &&Member| member.frame.x().z.abs() < 1e-6;
        let all = own.members.iter().copied();
        all.filter(|member| member.role == role && member.in_gable == in_gable)
            .filter(is_level)
            .collect()
    };
    let start = own.along.truncate().dot(wall.start);
    let openings = plan.set.openings.iter();
    let doors = openings.filter(|own| own.wall == wall.id && own.sill <= SAME);
    let doors = doors.map(|own| (start + own.position, start + own.position + own.width));
    let doors: Vec<(f64, f64)> = doors.collect();
    let want = |situation: Situation, key: String, down: DVec3| {
        let rule = *wall.screw_rule(situation, None)?;
        Some(Want {
            key,
            situation,
            rule,
            by: id,
            walls: (id, None),
            first: Vec::new(),
            second: Vec::new(),
            through: Vec::new(),
            direction: down,
            along: own.along,
            between: 0.0,
            without: Vec::new(),
            place: None,
            span: None,
        })
    };
    let span = |plate: &Member| Some((plate.wall_min.x, plate.wall_max.x));
    let bottom = of(MemberRole::BottomPlate, false);
    let lowest = outer_plates(&bottom, true);
    // On a slope nothing is screwed straight down.
    let pieces = lowest.iter().filter(|_| wall.foot.is_none());
    for (number, plate) in (1..).zip(pieces) {
        for (situation, word) in [(Situation::Foot, "foot"), (Situation::OnWall, "on_wall")] {
            let key = format!("{word}/w{id}/{number}");
            out.extend(want(situation, key, DVec3::NEG_Z).map(|want| {
                Want {
                    first: vec![plate.key.clone()],
                    through: keys(
                        bottom
                            .iter()
                            .copied()
                            .filter(|other| other.key != plate.key),
                    ),
                    without: doors.clone(),
                    span: span(plate),
                    ..want
                }
            }));
        }
    }
    let top = of(MemberRole::TopPlate, false);
    let highest = outer_plates(&top, false);
    // A gable that is a part of its own stands on the plates of its wall.
    let gable = of(MemberRole::BottomPlate, true);
    for (number, plate) in (1..).zip(outer_plates(&gable, true)) {
        let key = format!("foot/w{id}/g/{number}");
        out.extend(want(Situation::Foot, key, DVec3::NEG_Z).map(|want| Want {
            first: vec![plate.key.clone()],
            second: keys(highest.iter().copied()),
            span: span(plate),
            ..want
        }));
    }
    for (number, plate) in (1..).zip(&highest) {
        let key = format!("head/w{id}/{number}");
        out.extend(want(Situation::Head, key, DVec3::NEG_Z).map(|want| Want {
            second: vec![plate.key.clone()],
            span: span(plate),
            through: keys(top.iter().copied().filter(|other| other.key != plate.key)),
            ..want
        }));
    }
}
