//! What stands on what. A roof from walls stands on a floor that lies on them, a wall ends under a floor
//! that lies on it, and a command after which a roof and a floor run into each other, or a roof has lost
//! its floor, says so. Nothing of this is kept in the drawing: it follows from where things lie.
//! Specification: `docs/specs/floor.md`, section 6.

use std::collections::BTreeSet;

use frato_command::{Language, Message};
use frato_geom::DVec2;
use frato_roof::Section;
use frato_wall::Wall;

use crate::aloft;
use crate::floor_edge;
use crate::floor_plan::{FloorPlan, Surface};
use crate::floors::floors_of;
use crate::gables::studs;
use crate::onward::Line;
use crate::recipe::Plans;
use crate::resting;
use crate::roof_plan::{Level, RoofPlan};
use crate::roofs::{house, roofs_of};
use crate::specs::t;
use crate::wall_outline::{HouseSide, around, inside};
use crate::wall_plan::{direction, inward};
use crate::walls::plans_of;

/// Heights that differ by less than this are one, in mm.
pub(crate) const LEVEL: f64 = 0.5;
/// Outlines that are nowhere further apart than this are of one house, in mm: a storey may jut out.
const JUTS_OUT: f64 = 500.0;
/// What rafters without a plate need under them.
const BARE: Section = Section {
    width: 100.0,
    height: 10.0,
};

/// The place that the plate along one side of a house takes. The house lies on the left of the line.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Foot {
    from: DVec2,
    to: DVec2,
    plate: Section,
    /// The underside of the plate.
    pub base: f64,
}

impl Foot {
    /// The place of the plate in plan.
    pub fn ring(&self) -> [DVec2; 4] {
        let inward = (self.to - self.from).perp().normalize_or_zero() * self.plate.width;
        [self.from, self.to, self.to + inward, self.from + inward]
    }

    /// Where a wall that runs across the plate meets its outer edge, along the wall from its start.
    pub fn met_by(&self, wall: &Wall) -> Option<f64> {
        let (along, side) = (direction(wall), (self.to - self.from).normalize_or_zero());
        let turn = along.perp_dot(side);
        let is_across = turn.abs() > std::f64::consts::FRAC_1_SQRT_2;
        let at = (self.from - wall.start).perp_dot(side) / turn;
        is_across.then(|| at.clamp(0.0, wall.length()))
    }

    pub fn higher(mut self, by: f64) -> Self {
        self.base += by;
        self
    }

    fn is_over(&self, floor: &FloorPlan) -> bool {
        // Its inner edge: a floor between the walls ends before that.
        let inward = (self.to - self.from).perp().normalize_or_zero() * (self.plate.width - 1.0);
        passes(&floor.corners, self.from + inward, self.to + inward)
    }

    pub fn runs_into(&self, floor: &FloorPlan) -> bool {
        self.base < floor.height_at(Surface::Top, self.from) - LEVEL
            && self.base + self.plate.height > floor.height_at(Surface::Bottom, self.from) + LEVEL
            && self.is_over(floor)
    }

    pub fn rests_on(&self, floor: &FloorPlan) -> bool {
        (self.base - floor.height_at(Surface::Top, self.from)).abs() <= LEVEL && self.is_over(floor)
    }

    /// The height at which it stands on the floors that are in its way.
    pub fn raised(mut self, floors: &[&FloorPlan]) -> f64 {
        // Each step leaves a floor below.
        for _ in floors {
            let hit = floors.iter().filter(|floor| self.runs_into(floor));
            match hit
                .map(|floor| floor.height_at(Surface::Top, self.from))
                .reduce(f64::max)
            {
                Some(top) => self.base = top,
                None => break,
            }
        }
        self.base
    }
}

/// Where a line crosses the lines of the sides of a ring, as shares of its length.
pub(crate) fn crossings(ring: &[DVec2], from: DVec2, to: DVec2) -> Vec<f64> {
    let way = to - from;
    let nexts = ring.iter().cycle().skip(1);
    let places = ring.iter().zip(nexts).filter_map(|(a, b)| {
        let side = *b - *a;
        let at = (*a - from).perp_dot(side) / way.perp_dot(side);
        (0.0..=1.0).contains(&at).then_some(at)
    });
    places.collect()
}

/// Whether a part of the line that is worth a word lies in the ring.
pub(crate) fn passes(ring: &[DVec2], from: DVec2, to: DVec2) -> bool {
    let way = to - from;
    let mut places = crossings(ring, from, to);
    places.extend([0.0, 1.0]);
    places.sort_by(f64::total_cmp);
    let mut stretches = places.iter().zip(places.iter().skip(1));
    stretches
        .any(|(a, b)| (b - a) * way.length() > 1.0 && inside(ring, from + way * ((a + b) / 2.0)))
}

/// Whether the floor lies over or under the studs of the wall.
pub(crate) fn meets(floor: &FloorPlan, wall: &Wall) -> bool {
    let (near, far) = studs(wall);
    // Beside each face: a floor may end on the studs.
    let mut depths = [near + 1.0, far - 1.0].into_iter();
    depths.any(|depth| {
        let into = inward(wall) * depth;
        passes(&floor.corners, wall.start + into, wall.end + into)
    })
}

/// The lowest floor that a wall would run into on its way up to the height `top`.
pub(crate) fn floor_above<'a>(
    floors: impl IntoIterator<Item = &'a FloorPlan>,
    wall: &Wall,
    top: f64,
) -> Option<&'a FloorPlan> {
    let between = |z: f64| wall.base + LEVEL < z && z < top - LEVEL;
    let at = wall.start.midpoint(wall.end);
    let height = |floor: &FloorPlan| floor.height_at(Surface::Bottom, at);
    let floors = floors.into_iter().filter(|floor| between(height(floor)));
    let in_the_way = floors.filter(|floor| meets(floor, wall));
    in_the_way.min_by(|a, b| height(a).total_cmp(&height(b)))
}

/// Whether the wall stands on a floor.
pub(crate) fn is_on_floor(plans: &Plans, wall: &Wall) -> bool {
    floors_of(plans).any(|floor| {
        (floor.height_at(Surface::Top, wall.start) - wall.base).abs() <= LEVEL && meets(floor, wall)
    })
}

/// Of each side of a roof, gables too: one may become eaves.
pub(crate) fn feet(roof: &RoofPlan) -> impl Iterator<Item = Foot> {
    let plate = roof.rules.plate;
    let nexts = roof.corners.iter().cycle().skip(1);
    let lines = roof.corners.iter().zip(nexts);
    lines.zip(&roof.sides).map(move |((from, to), side)| Foot {
        from: *from,
        to: *to,
        plate: plate.unwrap_or(BARE),
        base: roof.plate_top(side) - plate.map_or(0.0, |plate| plate.height),
    })
}

/// Those that have a plate.
pub(crate) fn eaves(roof: &RoofPlan) -> impl Iterator<Item = Foot> {
    let feet = feet(roof).zip(&roof.sides);
    feet.filter(|(_, side)| !side.gable).map(|(foot, _)| foot)
}

/// Raises the sides of a house on which a roof is to stand to the top of the floors that lie on them.
pub(crate) fn on_floors(
    plans: &Plans,
    plate: Option<Section>,
    mut house: Vec<HouseSide>,
) -> Vec<HouseSide> {
    let floors: Vec<&FloorPlan> = floors_of(plans).collect();
    let corners: Vec<DVec2> = house.iter().map(|side| side.corner).collect();
    let nexts = corners.iter().cycle().skip(1);
    for ((side, from), to) in house.iter_mut().zip(&corners).zip(nexts) {
        let foot = Foot {
            from: *from,
            to: *to,
            plate: plate.unwrap_or(BARE),
            base: side.top,
        };
        side.top = foot.raised(&floors);
    }
    house
}

/// What stands on the walls of a storey.
pub(crate) enum Upper {
    /// The top storey of the same house.
    Same(Vec<HouseSide>),
    /// Walls over a part of it only.
    Part,
}

/// The storey that stands on the walls of a house, if its walls close a ring. Gables that stand there by
/// themselves are none.
pub(crate) fn upper_storey(plans: &Plans, house: &[HouseSide]) -> Option<Upper> {
    let top = |house: &[HouseSide]| house.iter().fold(f64::MIN, |top, side| top.max(side.top));
    let ring =
        |house: &[HouseSide]| -> Vec<DVec2> { house.iter().map(|side| side.corner).collect() };
    let (own, height) = (ring(house), top(house));
    let sets = plans_of(plans).map(|(_, plan)| &plan.set);
    let houses = sets.filter_map(|set| {
        around(
            &set.walls.iter().collect::<Vec<_>>(),
            set.junction_tolerance,
        )
        .ok()
    });
    let mut is_over = false;
    let mut highest: Option<Vec<HouseSide>> = None;
    for upper in houses.filter(|upper| top(upper) > height + LEVEL) {
        let over = ring(&upper);
        let lies_in = |corners: &[DVec2], ring: &[DVec2]| {
            let mut corners = corners.iter();
            corners.all(|corner| inside(ring, *corner) || away(ring, *corner) <= JUTS_OUT)
        };
        if lies_in(&own, &over) && lies_in(&over, &own) {
            if highest
                .as_deref()
                .is_none_or(|known| top(known) < top(&upper))
            {
                highest = Some(upper);
            }
        } else {
            let shares =
                |corners: &[DVec2], ring: &[DVec2]| corners.iter().any(|c| inside(ring, *c));
            is_over |= shares(&own, &over) || shares(&over, &own);
        }
    }
    highest.map(Upper::Same).or(is_over.then_some(Upper::Part))
}

/// How far a point is from the line of a ring.
fn away(ring: &[DVec2], point: DVec2) -> f64 {
    let nexts = ring.iter().cycle().skip(1);
    let sides = ring.iter().zip(nexts).map(|(from, to)| {
        let (way, out) = (*to - *from, point - *from);
        let at = (out.dot(way) / way.length_squared().max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
        out.distance(way * at)
    });
    sides.fold(f64::MAX, f64::min)
}

/// What to say of roofs and floors that fitted together before a change and do not any more, and of floors whose edge
/// the walls on them leave open.
pub(crate) fn remarks(before: &Plans, after: &Plans) -> Vec<Message> {
    let hit = |plans: &Plans, roof: &RoofPlan| -> Option<Message> {
        let mut floors = floors_of(plans);
        let floor = floors.find(|floor| eaves(roof).any(|foot| foot.runs_into(floor)))?;
        Some(stands_in(plans, roof, floor))
    };
    let mut remarks = Vec::new();
    for roof in roofs_of(after) {
        let old = roofs_of(before).find(|old| old.number == roof.number);
        if let Some(remark) = hit(after, roof) {
            if old.and_then(|old| hit(before, old)).is_none() {
                remarks.push(remark);
            }
        } else if old == Some(roof) {
            let rests = |plans: &Plans, foot: &Foot| floors_of(plans).any(|f| foot.rests_on(f));
            if eaves(roof).any(|foot| rests(before, &foot) && !rests(after, &foot)) {
                remarks.push(hangs(after, roof));
            }
        }
    }
    remarks.extend(aloft::remarks(before, after));
    remarks.extend(resting::remarks(before, after));
    remarks.extend(floor_edge::remarks(before, after));
    remarks
}

/// Whether the roof has its heights from walls, and walls are there to give them again.
fn is_from_walls(plans: &Plans, roof: &RoofPlan) -> bool {
    let mut sides = roof.sides.iter();
    sides.all(|side| matches!(side.level, Level::Wall(_)))
        && house(plans, &BTreeSet::new(), Some(&roof.corners), None).is_ok()
}

fn stands_in(plans: &Plans, roof: &RoofPlan, floor: &FloorPlan) -> Message {
    let number = roof.number;
    let line = Line::new("roof.edit", t("Put on the floor", "Auf die Decke stellen"));
    let line = line.with("roof", number);
    let line = if is_from_walls(plans, roof) {
        line.with("from_walls", true)
    } else {
        let height =
            floor.lowest(Surface::Top) + roof.rules.plate.map_or(0.0, |plate| plate.height);
        let height = (height * 10.0).round() / 10.0;
        line.with("measure", "plate").with("height", height)
    };
    let (en, de) = line.quoted();
    Message::new(
        format!(
            "{} stands in {}. {en} puts it on top of the floor.",
            roof.title(Language::English),
            floor.title(Language::English)
        ),
        format!(
            "{} steht in {}. {de} stellt es oben auf die Decke.",
            roof.title(Language::German),
            floor.title(Language::German)
        ),
    )
    .going_on(line)
}

fn hangs(plans: &Plans, roof: &RoofPlan) -> Message {
    let [en, de] = [Language::English, Language::German].map(|language| roof.title(language));
    let mut remark = Message::new(
        format!("{en} does not lie on the floor any more."),
        format!("{de} liegt nicht mehr auf der Decke auf."),
    );
    if is_from_walls(plans, roof) {
        let number = roof.number;
        let line = Line::new("roof.edit", t("Put on again", "Wieder aufsetzen"));
        let line = line.with("roof", number).with("from_walls", true);
        let (en, de) = line.quoted();
        remark.en += &format!(" {en} puts it on what is there.");
        remark.de += &format!(" {de} setzt es wieder auf.");
        return remark.going_on(line);
    }
    remark
}
