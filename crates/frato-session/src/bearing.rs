//! Plates of roofs under which nothing stands: the wall that is to carry one ends below it, whatever it is made of. The
//! solids are asked, as a file of an earlier version may have cut the wall, or somebody may have by hand. Where it is not
//! sure, nothing is said. For `model.check`. Specification: `docs/specs/roof.md`, section 5.

use std::collections::BTreeSet;

use frato_command::{Language, Message};
use frato_geom::{Aabb, DVec2, DVec3, Frame, Plane};
use frato_timber::ElementId;
use frato_wall::Wall;

use crate::aloft;
use crate::boards::short;
use crate::checks::{Finding, Info, Severity};
use crate::floor_walls::wall_top;
use crate::gables::{self, Ending, is_below, is_soft, keep_uppermost, link_of, listed, walls_at};
use crate::lifting::{TOUCH, overlap, raise, ring};
use crate::onward::Line;
use crate::recipe::{Plans, Recipe};
use crate::roof_plan::RoofPlan;
use crate::roofs::roofs_of;
use crate::specs::t;
use crate::stacking::{Foot, LEVEL, feet};
use crate::walls::walls_of;

/// What ends this close below a plate still carries it, in mm.
const NEAR: f64 = 3.0;
/// Where everything ends further below, there is room for a floor or a beam, and the roof was meant to stand so high.
const FAR: f64 = 350.0;
/// A plate may stand out this far over what is under its end.
const ENDS: f64 = 500.0;
/// Between two things that carry it a plate may be free for this long: longer than those of a usual section are.
const LONG: f64 = 5000.0;
/// Less than this of the width of a plate is no bearing.
const LEAST: f64 = 10.0;
/// Lengths that differ by no more are the same, however the house is turned.
const SAME: f64 = 0.01;

fn is_more(length: f64, limit: f64) -> bool {
    length > limit + SAME
}

/// The parts of a plate where they lie now, seen along the side of the roof: along it, into the house, up.
struct Plate {
    frame: Frame,
    /// Its pieces along the side, in their order.
    pieces: Vec<(f64, f64)>,
    /// From its outer to its inner edge.
    width: (f64, f64),
    bottom: f64,
}

impl Plate {
    /// None if somebody turned a piece or put the pieces out of line: who knows how they are held.
    fn of(foot: &Foot, parts: &[&Info]) -> Option<Self> {
        let [from, to, ..] = foot.ring();
        let along = (to - from).normalize_or_zero();
        let frame = Frame::new(
            from.extend(foot.base),
            along.extend(0.0),
            along.perp().extend(0.0),
        );
        let frame = frame.ok()?;
        let boxes = parts.iter().map(|part| {
            let is_along = part.frame.x().dot(along.extend(0.0)).abs() > 1.0 - 1e-6;
            let points = &part.done.as_ref()?.mesh.positions;
            let world = points.iter().map(|point| part.frame.point_to_world(*point));
            let seen = Aabb::around(world.map(|point| frame.point_to_local(point)))?;
            is_along.then_some(seen)
        });
        let boxes: Vec<Aabb> = boxes.collect::<Option<_>>()?;
        let first = boxes.first()?;
        let outer = boxes.iter().map(|own| own.min.y).fold(f64::MIN, f64::max);
        let inner = boxes.iter().map(|own| own.max.y).fold(f64::MAX, f64::min);
        let bottom = first.min.z;
        let is_level = boxes
            .iter()
            .all(|own| !is_more((own.min.z - bottom).abs(), NEAR));
        if !is_level || is_more(LEAST, inner - outer) {
            return None;
        }
        let mut pieces: Vec<(f64, f64)> = boxes.iter().map(|own| (own.min.x, own.max.x)).collect();
        pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
        Some(Self {
            frame,
            pieces,
            width: (outer, inner),
            bottom,
        })
    }

    /// What of a part is straight under or in the plate on a stretch of it, from a height on. None if that is too little to
    /// carry anything.
    fn seen(&self, info: &Info, stretch: (f64, f64), height: f64) -> Option<Aabb> {
        self.seen_behind(0.0, info, stretch, height)
    }

    /// The same without a strip as wide as `rim` along both edges of the plate, which counts as covered.
    fn seen_behind(
        &self,
        rim: f64,
        info: &Info,
        (from, to): (f64, f64),
        height: f64,
    ) -> Option<Aabb> {
        let borders = [
            (DVec3::X * from, -DVec3::X),
            (DVec3::X * to, DVec3::X),
            (DVec3::Y * (self.width.0 + rim), -DVec3::Y),
            (DVec3::Y * (self.width.1 - rim), DVec3::Y),
            (DVec3::Z * height, -DVec3::Z),
        ];
        let borders = borders.map(|(point, out)| Plane::new(point, out).ok());
        let borders: Vec<Plane> = borders.into_iter().flatten().collect();
        let placed = |point: DVec3| self.frame.point_to_local(info.frame.point_to_world(point));
        let mesh = &info.done.as_ref()?.mesh;
        let seen = mesh.box_behind(placed, &borders)?;
        let size = seen.size();
        (!is_more(LEAST, size.x) && !is_more(LEAST - rim, size.y)).then_some(seen)
    }

    /// From where to where a part carries it.
    fn held_by(&self, info: &Info, stretch: (f64, f64)) -> Option<(f64, f64)> {
        let own = self.seen(info, stretch, f64::MIN / 2.0)?;
        let top = self.bottom - NEAR - SAME;
        self.seen(info, stretch, top)?;
        // A wall out of line leaves the plate slowly: it carries up to where less than `LEAST` of the width is on it.
        let is_wide = is_more(self.width.1 - self.width.0, 3.0 * LEAST);
        let rim = if is_wide { LEAST - SAME } else { 0.0 };
        let touching = self.seen_behind(rim, info, stretch, top)?;
        is_more(self.bottom - own.min.z, NEAR).then_some((touching.min.x, touching.max.x))
    }

    /// From where to where its pieces reach.
    fn whole(&self) -> (f64, f64) {
        let start = self.pieces.first().map_or(0.0, |piece| piece.0);
        let ends = self.pieces.iter().map(|piece| piece.1);
        (start, ends.fold(start, f64::max))
    }

    /// Its place in plan, wider by so much on both sides.
    fn ring(&self, wider: f64) -> [DVec2; 4] {
        let ((from, to), (outer, inner)) = (self.whole(), self.width);
        let (outer, inner) = (outer - wider, inner + wider);
        let corners = [(from, outer), (to, outer), (to, inner), (from, inner)];
        corners.map(|(x, y)| self.frame.point_to_world(DVec3::new(x, y, 0.0)).truncate())
    }

    /// The longest stretch on which it lies free although it should not: at an end, or for long between two bearings.
    fn free(&self, carriers: &[&Info], length: f64) -> Option<(f64, f64)> {
        let whole = self.whole();
        let (start, end) = whole;
        let held = carriers.iter().filter_map(|info| self.held_by(info, whole));
        let mut held: Vec<(f64, f64)> = held.collect();
        if held.is_empty() {
            return Some(whole);
        }
        // Where there is no plate, none has to be held.
        let nexts = self.pieces.iter().skip(1);
        held.extend(self.pieces.iter().zip(nexts).map(|(a, b)| (a.1, b.0)));
        held.sort_by(|a, b| a.0.total_cmp(&b.0));
        let usual = ENDS.min((end - start) / 4.0);
        let mut free: Vec<(f64, f64)> = Vec::new();
        let mut at = start;
        // The plate runs out over the walls across for the overhang.
        let mut allowed = usual + (-start).max(0.0);
        for (from, to) in held {
            if is_more(from - at, allowed) {
                free.push((at, from));
            }
            at = at.max(to);
            allowed = LONG;
        }
        if is_more(end - at, usual + (end - length).max(0.0)) {
            free.push((at, end));
        }
        free.into_iter()
            .max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
    }
}

/// The walls that are to carry the plate at a side: of those that run along it more than across, the uppermost below it. A
/// wall that is a little out of line is one like any other. Where the plate lies counts, not where the rule has it. Nobody
/// knows on what it once lay: if no wall is under it, one is meant that stands beside it no further away than it is thick,
/// ends no higher and has no storey above.
fn walls_meant<'a>(
    roof: &RoofPlan,
    plans: &'a Plans,
    side: usize,
    foot: &Foot,
    plate: &Plate,
) -> Vec<&'a Wall> {
    let base = foot.base + plate.bottom;
    let at = walls_at(roof, plans, side);
    let is_under = |wall: &Wall| at.contains(&wall.id.0) || overlap(&ring(wall), &plate.ring(0.0));
    let along = walls_of(plans).filter(|wall| foot.met_by(wall).is_none());
    let along: Vec<&Wall> = along.collect();
    let reach = |wall: &Wall| wall.thickness() + TOUCH + SAME;
    let is_beside = |wall: &&Wall| overlap(&ring(wall), &plate.ring(reach(wall)));
    let mut meant: Vec<&Wall> = along.iter().copied().filter(is_beside).collect();
    keep_uppermost(&mut meant, |wall| wall, plans, base);
    meant.retain(|wall| !is_more(wall_top(wall) - base, NEAR));
    meant.extend(along.into_iter().filter(|wall| is_under(wall)));
    meant.retain(|wall| is_below(plans, wall, base));
    keep_uppermost(&mut meant, |wall| wall, plans, base);
    if meant.iter().any(|wall| is_under(wall)) {
        meant.retain(|wall| is_under(wall));
    }
    meant.sort_by_key(|wall| wall.id.0);
    meant.dedup_by_key(|wall| wall.id.0);
    meant
}

/// What ends nearest below a plate.
enum Below<'a> {
    /// A part of the walls along it.
    Wall(f64),
    Other(f64, &'a Info),
    Nothing,
}

/// What is below the free stretch of a plate. None if it was meant to stand there.
fn below<'a>(
    plate: &Plate,
    stretch: (f64, f64),
    carriers: &[&'a Info],
    own: &BTreeSet<ElementId>,
    is_at_top: bool,
) -> Option<Below<'a>> {
    let seen = carriers.iter().filter_map(|info| {
        let seen = plate.seen(info, stretch, f64::MIN / 2.0)?;
        let gap = plate.bottom - seen.max.z;
        is_more(gap, NEAR).then_some((gap, *info))
    });
    let (walls, others): (Vec<_>, Vec<_>) = seen.partition(|(_, info)| own.contains(&info.id));
    let nearest = |of: &[(f64, &'a Info)]| {
        let of = of.iter().filter(|(gap, _)| !is_more(*gap, FAR));
        of.min_by(|a, b| a.0.total_cmp(&b.0)).copied()
    };
    // What carries the plate somewhere else and slopes away from it is not what is missing here.
    let whole = (f64::MIN / 2.0, f64::MAX / 2.0);
    let others: Vec<(f64, &Info)> = others
        .into_iter()
        .filter(|(_, info)| plate.held_by(info, whole).is_none())
        .collect();
    match (nearest(&walls), nearest(&others)) {
        (Some((gap, _)), other) if other.is_none_or(|(other, _)| !is_more(gap - other, NEAR)) => {
            Some(Below::Wall(gap))
        }
        (_, Some((gap, info))) => Some(Below::Other(gap, info)),
        _ => (is_at_top && walls.is_empty()).then_some(Below::Nothing),
    }
}

/// The line that brings a wall up to a plate that hangs `gap` above it, if it does just that and moves nothing else.
fn mending(plans: &Plans, roof: u32, wall: &Wall, base: f64, gap: f64) -> Option<Line> {
    let number = wall.id.0;
    let line = Line::new(
        "wall.edit",
        t("Up to the plate again", "Wieder bis unter die Pfette"),
    );
    let line = line.with("wall", number);
    let top = wall_top(wall);
    let mut after = plans.clone();
    if (top - base).abs() <= LEVEL {
        // Parts that were changed by hand stay as they are, so the rule has to be what is out of date.
        link_of(plans, number)?;
        let one = [(number, Ending::Level)].into_iter().collect();
        gables::attach(&mut after, roof, &one).ok()?;
        return (after != *plans).then(|| line.with("top", "level"));
    }
    if !wall.line.is_empty() || (base - top - gap).abs() > LEVEL {
        return None;
    }
    let height = ((wall.height + gap) * 10.0).round() / 10.0;
    set_height(&mut after, number, height);
    raise(plans, &mut after);
    set_height(&mut after, number, wall.height);
    (after == *plans).then(|| line.with("height", height))
}

fn set_height(plans: &mut Plans, number: u32, height: f64) {
    for plan in plans.values_mut() {
        if let Recipe::Walls(plan) = &mut plan.recipe {
            let mut walls = plan.set.walls.iter_mut();
            if let Some(wall) = walls.find(|wall| wall.id.0 == number) {
                wall.height = height;
            }
        }
    }
}

/// `part` is the length of the free stretch if there is nothing below it and something carries the rest of the plate.
fn say(roof: &RoofPlan, side: usize, walls: &[&Wall], below: &Below, part: Option<f64>) -> Message {
    let [title, titel] = [Language::English, Language::German].map(|l| roof.title(l));
    let numbers: Vec<u32> = walls.iter().map(|wall| wall.id.0).collect();
    let (en, de) = listed(&numbers);
    let side = roof.side_id(side);
    let words =
        |gap: f64| [Language::English, Language::German].map(|language| short(gap, language));
    let (en, de) = match below {
        Below::Nothing => (
            format!("nothing of {en} that carries stands under it."),
            format!("Von {de} steht nichts Tragendes darunter."),
        ),
        Below::Wall(gap) => {
            let [by, um] = words(*gap);
            (
                format!("what stands under it of {en} ends {by} lower."),
                format!("Was von {de} darunter steht, endet {um} tiefer."),
            )
        }
        Below::Other(gap, info) => {
            let ([by, um], (part, holz)) = (words(*gap), info.label());
            (
                format!("the nearest thing below, {part}, ends {by} lower."),
                format!("Das Nächste darunter, {holz}, endet {um} tiefer."),
            )
        }
    };
    let [over, auf] = part.map_or_else(Default::default, |long| {
        let [by, um] = words(long.round());
        [format!(" over {by} mm"), format!(" auf {um} mm")]
    });
    Message::new(
        format!("The wall plate of {title} has no bearing at side {side}{over}: {en}"),
        format!("Die Fußpfette von {titel} hat an Seite {side}{auf} kein Auflager: {de}"),
    )
}

/// The plates at the eaves with nothing under them, although a wall that does not run up to their roof runs along there.
/// `roofs` are the parts of roofs with their keys, `walls` those of walls with the number of their wall; `is_meant` says
/// which parts the user asked about.
pub(crate) fn findings(
    plans: &Plans,
    roofs: &[(&str, ElementId)],
    walls: &[(u32, ElementId)],
    infos: &[Info],
    is_meant: impl Fn(ElementId) -> bool,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    let of_roofs: BTreeSet<ElementId> = roofs.iter().map(|(_, part)| *part).collect();
    for roof in roofs_of(plans) {
        let told = aloft::told_sides(plans, roof);
        let begin = format!("r{}/", roof.number);
        let idle = roofs
            .iter()
            .filter(|(key, _)| key.starts_with(&begin) || !is_purlin(key));
        let idle: BTreeSet<ElementId> = idle.map(|(_, part)| *part).collect();
        for (side, foot) in feet(roof).enumerate() {
            if roof.sides.get(side).is_none_or(|side| side.gable) || told.contains(&side) {
                continue;
            }
            let begin = format!("r{}/s{}/plate", roof.number, roof.side_id(side));
            let plates = roofs.iter().filter(|(key, _)| {
                let rest = key.strip_prefix(&begin);
                rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(['+', '/']))
            });
            let plates: BTreeSet<ElementId> = plates.map(|(_, part)| *part).collect();
            if !plates.iter().any(|plate| is_meant(*plate)) {
                continue;
            }
            let parts: Vec<&Info> = infos.iter().filter(|i| plates.contains(&i.id)).collect();
            let Some(plate) = Plate::of(&foot, &parts) else {
                continue;
            };
            let mut under = walls_meant(roof, plans, side, &foot, &plate);
            // One that never got a link, as it is out of line or came after the roof, ends level as well.
            under.retain(|wall| {
                link_of(plans, wall.id.0).is_none_or(|link| link.roof == roof.number && link.level)
            });
            if under.is_empty() {
                continue;
            }
            let found = bare(
                &foot,
                (&plate, &parts),
                &under,
                (&of_roofs, &idle),
                walls,
                infos,
            );
            let Some((stretch, below)) = found else {
                continue;
            };
            let (long, whole) = (stretch.1 - stretch.0, plate.whole());
            let is_part = matches!(below, Below::Nothing) && is_more(whole.1 - whole.0, long);
            let part = is_part.then_some(long);
            let mut text = say(roof, side, &under, &below, part);
            // Only a plate that lies where the rule has it is reached by a height of the wall. Of several walls nobody
            // knows which is meant.
            let is_moved = plate.bottom.abs() > LEVEL || plate.width.0.abs() > LEVEL;
            if let (Below::Wall(gap), [wall], false) = (&below, under.as_slice(), is_moved)
                && let Some(line) = mending(plans, roof.number, wall, foot.base, *gap)
            {
                let number = wall.id.0;
                let (en, de) = line.quoted();
                text.en += &format!(" {en} brings wall {number} up to it.");
                text.de += &format!(" {de} bringt Wand {number} wieder darunter.");
                text = text.going_on(line);
            }
            let mut finding = Finding::new("above", Severity::Warning, text);
            finding.elements = plates.iter().map(|plate| plate.0).collect();
            let middle = DVec2::new(
                stretch.0.midpoint(stretch.1),
                plate.width.0.midpoint(plate.width.1),
            );
            finding.place = Some(plate.frame.point_to_world(middle.extend(plate.bottom)));
            findings.push(finding);
        }
    }
    findings
}

/// Whether a part of a roof with this key lies level and carries: a wall plate or a purlin, no rafter and no layer.
fn is_purlin(key: &str) -> bool {
    let mut words = key.split(['/', '+']);
    words.any(|word| matches!(word, "plate" | "purlin" | "break" | "ridge"))
}

/// The stretch on which the plate at a foot lies free, and what is below that; none if it is held or if that is not known.
/// `of_roofs` are all parts of roofs, `idle` those that do not carry this plate.
fn bare<'a>(
    foot: &Foot,
    (plate, parts): (&Plate, &[&Info]),
    under: &[&Wall],
    (of_roofs, idle): (&BTreeSet<ElementId>, &BTreeSet<ElementId>),
    walls: &[(u32, ElementId)],
    infos: &'a [Info],
) -> Option<((f64, f64), Below<'a>)> {
    let around = parts.iter().filter_map(|part| part.rough);
    let around = around.reduce(|all, own| all.union(&own))?;
    let own = walls
        .iter()
        .filter(|(wall, _)| under.iter().any(|own| own.id.0 == *wall));
    let own: BTreeSet<ElementId> = own.map(|(_, part)| *part).collect();
    // What the roof itself is made of carries nothing here, though a purlin of another one may, and no plate lies on
    // insulation.
    let near = infos.iter().filter(|info| {
        !idle.contains(&info.id)
            && info.rough.is_none_or(|rough| {
                rough.min.truncate().cmplt(around.max.truncate()).all()
                    && rough.max.truncate().cmpgt(around.min.truncate()).all()
                    && rough.min.z < around.max.z
            })
    });
    let near: Vec<&Info> = near.collect();
    // Nobody knows where such a part ends; the check says that for itself.
    if near
        .iter()
        .any(|info| info.done.is_none() && own.contains(&info.id))
    {
        return None;
    }
    let carriers = near.into_iter().filter(|info| {
        let material = info.material.trim();
        !is_soft(if material.is_empty() {
            &info.name
        } else {
            material
        })
    });
    let mut carriers: Vec<&Info> = carriers.collect();
    let [from, to, ..] = foot.ring();
    let stretch = plate.free(&carriers, from.distance(to))?;
    let base = foot.base + plate.bottom;
    let is_at_top = under
        .iter()
        .any(|wall| !is_more(base - wall_top(wall), FAR));
    // What of another roof ends below the plate was never meant for it.
    carriers.retain(|info| !of_roofs.contains(&info.id));
    let below = below(plate, stretch, &carriers, &own, is_at_top)?;
    Some((stretch, below))
}
