//! The room over a stair. After a command that changes a stair or a floor, [`remarks`] says how large the
//! opening in the floor has to be and where the headroom is too small; it knows floors only, by their
//! values. [`low_places`] compares the solids of everything that stands in the way, for `model.check`.
//! Specification: `docs/specs/stair.md`, section 9.

use std::collections::BTreeSet;
use std::sync::Arc;

use frato_command::{Language, Message, number};
use frato_floor::{Opening, OpeningKind};
use frato_geom::{Aabb, Cut, DVec2, DVec3, Frame, GeomError, Plane, Shape};
use frato_stair::{Ceiling, StairOutput, Stretch, headroom, is_in_the_way, needed_opening};
use frato_timber::{ElementId, JointId, Kind, ModelError, Part, PartCut, Section};
use serde_json::json;

use crate::checks::{Finding, Info, Severity, guarded};
use crate::floor_plan::FloorPlan;
use crate::floor_plan::Surface;
use crate::floors::floors_of;
use crate::geometry::Geometry;
use crate::onward::Line;
use crate::recipe::Plans;
use crate::specs::t;
use crate::stair_plan::StairPlan;
use crate::stairs::stairs_of;
use crate::stairwell::openings_stay;
use crate::wall_outline::inside;

/// Heights that differ by less than this are one, in mm. So little headroom less is none.
const LEVEL: f64 = 0.5;
/// A floor belongs to a stair that ends less than this over or under it.
const STEP: f64 = 500.0;
/// The foot of a stair that stands on a floor is no more than this under the top of it.
const FOOT: f64 = 50.0;
/// Behind the end of the stair somebody stands on the floor.
const BEYOND: f64 = 50.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum About {
    /// There is no floor yet, so the opening is told for later.
    Opening,
    /// The number of the floor that lies too low.
    Low(u32),
    /// The number of the floor whose opening is too small for the railing.
    Railing(u32),
    /// The number of the floor that lies higher or lower than the stair ends.
    End(u32),
}

/// What to say of stairs and floors after a change. What was there before and still is, is not said again.
pub(crate) fn remarks(before: &Plans, after: &Plans) -> Vec<Message> {
    let mut remarks = Vec::new();
    let left = left_behind(before, after);
    for stair in stairs_of(after) {
        let old = stairs_of(before).find(|old| old.number == stair.number);
        let known = old.map(|old| faults(before, old, &[])).unwrap_or_default();
        let is_same = old == Some(stair);
        let news = faults(after, stair, &left)
            .into_iter()
            .filter(|(about, text)| {
                if is_same {
                    *about != About::Opening && known.iter().all(|(known, _)| known != about)
                } else {
                    known.iter().all(|(_, known)| known != text)
                }
            });
        remarks.extend(news.map(|(_, text)| text));
    }
    // As long as a stair lacks room in a floor it may need the opening, only somewhere else.
    let faults = stairs_of(after).flat_map(|stair| faults(after, stair, &left));
    let lacking = faults.filter_map(|(about, _)| match about {
        About::Low(floor) | About::Railing(floor) => Some(floor),
        About::Opening | About::End(_) => None,
    });
    let lacking: BTreeSet<u32> = lacking.collect();
    let needless = left.iter().filter(|left| !lacking.contains(&left.floor));
    remarks.extend(needless.filter_map(|left| not_needed(before, left)));
    let told = left.iter().map(|left| (left.floor, left.opening)).collect();
    let stay = openings_stay(before, after, &told, &remarks);
    remarks.extend(stay);
    remarks
}

/// An opening that a stair needed where it was.
struct Left {
    stair: u32,
    floor: u32,
    opening: u32,
}

/// The openings for stairs that a stair needed before and no stair needs now, although they are there still.
fn left_behind(before: &Plans, after: &Plans) -> Vec<Left> {
    let mut left = Vec::new();
    for stair in stairs_of(before) {
        let now = stairs_of(after).find(|now| now.number == stair.number);
        if now == Some(stair) {
            continue;
        }
        for floor in floors_of(before) {
            let after_all = floors_of(after).find(|now| now.number == floor.number);
            let Some(now) = after_all else {
                continue;
            };
            let there = floor.openings.iter().enumerate();
            for (at, opening) in there.filter(|(_, opening)| now.openings.contains(opening)) {
                let place = now.openings.iter().position(|now| now == opening);
                let is_needed = stairs_of(after)
                    .any(|stair| place.is_some_and(|place| serves(stair, now, place)));
                if serves(stair, floor, at) && !is_needed {
                    left.push(Left {
                        stair: stair.number,
                        floor: floor.number,
                        opening: opening.id,
                    });
                }
            }
        }
    }
    left
}

/// Whether the opening at this place in the list is for stairs and lies where the stair needs one.
fn serves(stair: &StairPlan, floor: &FloorPlan, at: usize) -> bool {
    let is_for_stairs = |opening: &Opening| opening.kind == OpeningKind::Stairs;
    let needed = stair
        .output()
        .ok()
        .and_then(|output| needed_in(stair, floor, &output));
    let ceiling = ceiling(floor);
    let ring = ceiling.openings.get(at).map(|corners| ring(corners, floor));
    floor.openings.get(at).is_some_and(is_for_stairs)
        && needed
            .zip(ring)
            .is_some_and(|(needed, ring)| needed.shares(&ring))
}

/// The line that closes an opening.
fn closing(left: &Left) -> Line {
    Line::new("floor.opening", t("Close the opening", "Öffnung schließen"))
        .with("floor", left.floor)
        .with("opening", left.opening)
        .with("remove", true)
}

fn not_needed(before: &Plans, left: &Left) -> Option<Message> {
    let floor = floors_of(before).find(|floor| floor.number == left.floor)?;
    let stair = stairs_of(before).find(|stair| stair.number == left.stair)?;
    let (opening, line) = (left.opening, closing(left));
    let closes = line.quoted();
    let titles = |language| (floor.title(language), stair.title(language));
    let (en, de) = (titles(Language::English), titles(Language::German));
    let text = Message::new(
        format!(
            "Opening {opening} in {} was for {}, which does not need it there any more. {} closes it.",
            en.0, en.1, closes.0
        ),
        format!(
            "Die Öffnung {opening} in {} war für {}, dort braucht sie keine mehr. {} schließt sie.",
            de.0, de.1, closes.1
        ),
    );
    Some(text.going_on(line))
}

/// `left` are the openings that may go along with their stair.
fn faults(plans: &Plans, stair: &StairPlan, left: &[Left]) -> Vec<(About, Message)> {
    // A stair that cannot be worked out says so itself.
    let Ok(output) = stair.output() else {
        return Vec::new();
    };
    let mut faults = Vec::new();
    let beyond = output.exit.point_to_world(DVec3::X * BEYOND).truncate();
    let mut own: Option<&FloorPlan> = None;
    for floor in floors_of(plans) {
        let mut ceiling = ceiling(floor);
        let room = headroom(&output.way, &ceiling);
        if let Some(room) = room.filter(|room| *room < stair.limits.least_headroom - LEVEL) {
            faults.push((
                About::Low(floor.number),
                too_low(stair, floor, (&output, left), room),
            ));
        } else if is_in_the_way(&output.railing, &ceiling) {
            let text = Message::new(
                format!(
                    "{} is in the way of the railing of {}.",
                    floor.title(Language::English),
                    stair.title(Language::English)
                ),
                format!(
                    "{} ist dem Geländer von {} im Weg.",
                    floor.title(Language::German),
                    stair.title(Language::German)
                ),
            );
            faults.push((
                About::Railing(floor.number),
                with_opening(text, stair, floor, (&output, left)),
            ));
        }
        ceiling.openings.clear();
        let is_there = inside(&floor.corners, beyond) || headroom(&output.way, &ceiling).is_some();
        let away = (floor.lowest(Surface::Top) - stair.top()).abs();
        let nearest = own.map_or(STEP, |own| (own.lowest(Surface::Top) - stair.top()).abs());
        if is_there && away < nearest {
            own = Some(floor);
        }
    }
    match own {
        Some(floor) if (floor.lowest(Surface::Top) - stair.top()).abs() > LEVEL => {
            faults.push((About::End(floor.number), ends_beside(stair, floor)));
        }
        Some(_) => {}
        None => faults.extend(opening_for_later(stair, &output)),
    }
    faults
}

pub(crate) fn ceiling(floor: &FloorPlan) -> Ceiling {
    let openings = floor.openings.iter().map(|opening| {
        let along = opening.along.normalize_or(DVec2::X);
        let (length, width) = (along * opening.length, along.perp() * opening.width);
        [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)]
            .map(|(x, y)| opening.middle + length * x + width * y)
            .to_vec()
    });
    Ceiling {
        underside: floor.lowest(Surface::Bottom),
        top: floor.lowest(Surface::Top),
        outline: floor.corners.clone(),
        openings: openings.collect(),
    }
}

/// A rectangle by its size and two corners as they are typed, in full millimetres and rather too large.
pub(crate) struct Rectangle {
    along: DVec2,
    low: DVec2,
    high: DVec2,
}

impl Rectangle {
    fn of(corners: [DVec2; 2], along: DVec2) -> Self {
        let along = along.normalize_or(DVec2::X);
        let seen = |corner: DVec2| DVec2::new(corner.dot(along), corner.dot(along.perp()));
        let [first, second] = corners.map(seen);
        // What is a hair more than a full millimetre is one.
        let hair = DVec2::splat(1e-6);
        Self {
            along,
            low: (first.min(second) + hair).floor(),
            high: (first.max(second) - hair).ceil(),
        }
    }

    /// The rectangle around both.
    fn with(self, corners: &[DVec2]) -> Self {
        corners.iter().fold(self, |all, corner| {
            let corner = DVec2::new(corner.dot(all.along), corner.dot(all.along.perp()));
            Self {
                low: all.low.min(corner),
                high: all.high.max(corner),
                ..all
            }
        })
    }

    /// Whether the two have a place in common; both lie along the same joists.
    fn shares(&self, other: &Self) -> bool {
        self.low.cmplt(other.high).all() && other.low.cmplt(self.high).all()
    }

    /// How much of the area both have, in mm².
    pub fn common(&self, other: &Self) -> f64 {
        let size = self.high.min(other.high) - self.low.max(other.low);
        size.max(DVec2::ZERO).element_product()
    }

    /// How far it reaches beyond the other one on each side.
    pub fn beyond(&self, other: &Self) -> [f64; 4] {
        let (low, high) = (other.low - self.low, self.high - other.high);
        [low.x, low.y, high.x, high.y].map(|by| by.max(0.0))
    }

    fn size(&self) -> String {
        let size = self.high - self.low;
        format!("{:.0} × {:.0} mm", size.max_element(), size.min_element())
    }

    /// Opposite ones, from the left to the right.
    fn corners(&self) -> [[f64; 2]; 2] {
        let (low, high) = (self.low, self.high);
        let place = |x: f64, y: f64| {
            let place = self.along * x + self.along.perp() * y;
            // Values that are the same to a person order the corners by the other one.
            place
                .to_array()
                .map(|value| (value * 10.0).round() / 10.0 + 0.0)
        };
        let ways = [
            [place(low.x, low.y), place(high.x, high.y)],
            [place(low.x, high.y), place(high.x, low.y)],
        ];
        let leftmost = ways.map(|[a, b]| if a <= b { [a, b] } else { [b, a] });
        match leftmost {
            [first, second] if first <= second => first,
            [_, second] => second,
        }
    }
}

/// With one decimal place, if there is something behind the point. Never `-0`.
fn short(value: f64, language: Language) -> String {
    let tenths = (value * 10.0).round() / 10.0 + 0.0;
    number(tenths, usize::from(tenths.fract() != 0.0), language)
}

/// The line that makes an opening for stairs where one is needed.
fn new_opening(needed: &Rectangle) -> Line {
    let [from, to] = needed.corners();
    Line::new("floor.opening", t("Make the opening", "Öffnung machen"))
        .by_word(t("stairwell", "treppenloch"), "kind", "stairs")
        .bare("from", json!(from))
        .bare("to", json!(to))
}

fn opening_for_later(stair: &StairPlan, output: &StairOutput) -> Option<(About, Message)> {
    let limits = &stair.limits;
    let along = output.exit.x().truncate();
    let underside = stair.top() - limits.ceiling;
    let least = limits.least_headroom;
    let needed = needed_opening(&output.way, &output.railing, underside, least, along)?;
    let needed = Rectangle::of(needed, along);
    let size = needed.size();
    let [least, thick] = [limits.least_headroom, limits.ceiling].map(|v| format!("{v:.0}"));
    let [en, de] = [Language::English, Language::German].map(|language| stair.title(language));
    let line = new_opening(&needed);
    let (line_en, line_de) = line.quoted();
    let text = Message::new(
        format!(
            "The floor over {en} needs an opening of at least {size} to leave {least} mm of headroom: {line_en}. This counts on a floor {thick} mm thick."
        ),
        format!(
            "Die Decke über {de} braucht eine Öffnung von mindestens {size}, damit {least} mm Kopfhöhe bleiben: {line_de}. Gerechnet ist mit einer {thick} mm dicken Decke."
        ),
    );
    Some((About::Opening, text))
}

fn too_low(
    stair: &StairPlan,
    floor: &FloorPlan,
    output: (&StairOutput, &[Left]),
    room: f64,
) -> Message {
    let least = stair.limits.least_headroom;
    let titles = |language| (floor.title(language), stair.title(language));
    let (floor_en, stair_en) = titles(Language::English);
    let (floor_de, stair_de) = titles(Language::German);
    let text = if room > LEVEL {
        Message::new(
            format!(
                "{floor_en} leaves only {room:.0} mm of headroom over {stair_en}; it should be at least {least:.0} mm."
            ),
            format!(
                "Unter {floor_de} bleiben über {stair_de} nur {room:.0} mm Kopfhöhe, mindestens {least:.0} mm sollten es sein."
            ),
        )
    } else {
        Message::new(
            format!("{floor_en} is in the way of {stair_en}."),
            format!("{floor_de} ist {stair_de} im Weg."),
        )
    };
    with_opening(text, stair, floor, output)
}

/// Whether a stair ends on this floor, or near its height.
pub(crate) fn ends_at(stair: &StairPlan, floor: &FloorPlan) -> bool {
    (floor.lowest(Surface::Top) - stair.top()).abs() < STEP
}

/// What has to stay open in a floor for a stair; nothing if the stair begins on or above that.
pub(crate) fn needed_in(
    stair: &StairPlan,
    floor: &FloorPlan,
    output: &StairOutput,
) -> Option<Rectangle> {
    if floor.lowest(Surface::Top) <= stair.bottom + FOOT {
        return None;
    }
    let (way, railing) = (&output.way, &output.railing);
    let least = stair.limits.least_headroom;
    let needed = needed_opening(
        way,
        railing,
        floor.lowest(Surface::Bottom),
        least,
        floor.along,
    )?;
    Some(Rectangle::of(needed, floor.along))
}

/// The rectangle of an opening whose corners these are.
pub(crate) fn ring(corners: &[DVec2], floor: &FloorPlan) -> Rectangle {
    Rectangle::of([corner(corners, 0), corner(corners, 2)], floor.along)
}

/// The opening for a stair that is there where this much is needed.
fn known_opening<'a>(
    floor: &'a FloorPlan,
    all: &'a [Vec<DVec2>],
    needed: &Rectangle,
) -> Option<(&'a Opening, &'a Vec<DVec2>)> {
    let mut known = floor.openings.iter().zip(all);
    known.find(|(opening, corners)| {
        opening.kind == OpeningKind::Stairs && ring(corners, floor).shares(needed)
    })
}

/// The line that makes an opening, or another one of that with this number.
fn opening_command(floor: u32, opening: Option<u32>, needed: &Rectangle) -> Line {
    let Some(id) = opening else {
        return new_opening(needed).with("floor", floor);
    };
    let [from, to] = needed.corners();
    Line::new("floor.opening", t("Fit the opening", "Öffnung anpassen"))
        .with("floor", floor)
        .with("opening", id)
        .with("from", json!(from))
        .with("to", json!(to))
}

/// The line that makes the opening of a stair in the floor on which it ends as large as it has to be, and whether the floor has
/// room for that.
pub(crate) fn larger_opening(
    stair: &StairPlan,
    floor: &FloorPlan,
    output: &StairOutput,
) -> Option<(Line, bool)> {
    let needed = needed_in(stair, floor, output)?;
    let all = ceiling(floor).openings;
    let (opening, corners) = known_opening(floor, &all, &needed)?;
    let needed = needed.with(corners);
    let line = opening_command(floor.number, Some(opening.id), &needed);
    let has_room = with_this(floor, opening.id, &needed).worked_out().is_ok();
    Some((line, has_room))
}

/// A floor in which the opening with this number is such a rectangle.
fn with_this(floor: &FloorPlan, id: u32, needed: &Rectangle) -> FloorPlan {
    let mut floor = floor.clone();
    for own in &mut floor.openings {
        if own.id == id {
            let (middle, size) = ((needed.low + needed.high) / 2.0, needed.high - needed.low);
            own.middle = needed.along * middle.x + needed.along.perp() * middle.y;
            let runs_along = own.along.dot(needed.along).abs() > 0.5;
            (own.length, own.width) = if runs_along {
                (size.x, size.y)
            } else {
                (size.y, size.x)
            };
        }
    }
    floor
}

/// Adds how large the opening has to be, and the line that makes it so.
fn with_opening(
    mut text: Message,
    stair: &StairPlan,
    floor: &FloorPlan,
    (output, left): (&StairOutput, &[Left]),
) -> Message {
    let Some(needed) = needed_in(stair, floor, output) else {
        return text;
    };
    // An opening that is there gets larger; a second one beside it would have to keep away.
    let all = ceiling(floor).openings;
    let known = known_opening(floor, &all, &needed);
    // The one that the stair had where it was goes along.
    let own = left
        .iter()
        .find(|left| (left.stair, left.floor) == (stair.number, floor.number));
    let number = floor.number;
    let (needed, id) = match known {
        Some((opening, corners)) => (needed.with(corners), Some(opening.id)),
        None => (needed, own.map(|own| own.opening)),
    };
    let line = opening_command(number, id, &needed);
    let (en, de) = line.quoted();
    let size = needed.size();
    if let (None, Some(own)) = (known, own) {
        let opening = own.opening;
        if with_this(floor, opening, &needed).worked_out().is_err() {
            let titles = |language| floor.title(language);
            let (own, eigene) = (titles(Language::English), titles(Language::German));
            text.en += &format!(
                " The opening has to be {size}. Opening {opening} is where the stair was, and {own} has no room for one here."
            );
            text.de += &format!(
                " Die Öffnung muss {size} groß sein. Öffnung {opening} liegt, wo die Treppe war, und hier ist in {eigene} kein Platz für eine."
            );
            return text;
        }
        text.en += &format!(
            " The opening has to be {size}. Opening {opening} is where the stair was; {en} moves it here."
        );
        text.de += &format!(
            " Die Öffnung muss {size} groß sein. Öffnung {opening} liegt, wo die Treppe war; {de} verlegt sie hierher."
        );
        return text.going_on(line);
    }
    text.en += &format!(" The opening has to be {size}: {en}.");
    text.de += &format!(" Die Öffnung muss {size} groß sein: {de}.");
    text.going_on(line)
}

fn corner(corners: &[DVec2], index: usize) -> DVec2 {
    corners.get(index).copied().unwrap_or_default()
}

fn ends_beside(stair: &StairPlan, floor: &FloorPlan) -> Message {
    let by = stair.top() - floor.lowest(Surface::Top);
    let number = stair.number;
    let height = ((stair.height - by) * 10.0).round() / 10.0 + 0.0;
    let line = Line::new("stair.edit", t("Fit the height", "Höhe angleichen"));
    let line = line.with("stair", number).with("height", height);
    let (line_en, line_de) = line.quoted();
    let [en, de] = [Language::English, Language::German].map(|language| {
        (
            stair.title(language),
            floor.title(language),
            short(by.abs(), language),
        )
    });
    let (above, over) = if by > 0.0 {
        ("above", "über")
    } else {
        ("below", "unter")
    };
    Message::new(
        format!(
            "{} ends {} mm {above} the top of {}. {line_en} brings it there.",
            en.0, en.2, en.1
        ),
        format!(
            "{} endet {} mm {over} der Oberkante von {}. {line_de} gleicht das aus.",
            de.0, de.2, de.1
        ),
    )
    .going_on(line)
}

/// The room that has to be free over a stretch of the way, as a solid that nobody draws.
struct Clear {
    /// X the way up along the pitch, Z square to it.
    frame: Frame,
    part: Part,
    /// How much of the plumb height the distance from the pitch is.
    share: f64,
    bounds: Aabb,
}

impl Clear {
    fn over(stretch: &Stretch, least: f64) -> Option<Result<Self, GeomError>> {
        let [first, second, .., last] = stretch.walk.as_slice() else {
            return None;
        };
        let normal = (*second - *first).cross(*last - *first).normalize_or_zero();
        let normal = if normal.z < 0.0 { -normal } else { normal };
        // Nobody walks on what is steeper.
        if normal.z < 0.1 || least <= 0.0 {
            return None;
        }
        Some(Self::with(stretch, least, *first, normal))
    }

    fn with(stretch: &Stretch, least: f64, at: DVec3, normal: DVec3) -> Result<Self, GeomError> {
        let level = DVec3::Z.cross(normal).normalize_or(DVec3::Y);
        let frame = Frame::new(at, level.cross(normal), level)?;
        let up = frame.vector_to_local(DVec3::Z * least);
        let corners = stretch.walk.iter();
        let corners: Vec<DVec3> = corners.map(|c| frame.point_to_local(*c)).collect();
        let raised = corners.iter().map(|corner| *corner + up);
        let around = Aabb::around(corners.iter().copied().chain(raised))
            .ok_or(GeomError::DegenerateProfile)?;
        let (origin, size) = (around.min, around.size());
        let blank = Shape::block(Frame::new(origin, DVec3::X, DVec3::Y)?, size)?;
        let block = [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::X + DVec3::Y];
        let block = block.map(|corner| origin + corner * size);
        let block = block.iter().flat_map(|c| [*c, *c + DVec3::Z * size.z]);
        let block: Vec<DVec3> = block.collect();
        let middle = corners.iter().sum::<DVec3>() / corners.len().max(1) as f64;
        let mut cuts = Vec::new();
        let nexts = corners.iter().cycle().skip(1);
        for (from, to) in corners.iter().zip(nexts) {
            let away = (*to - *from).cross(up).normalize_or_zero();
            let away = if away.dot(middle - *from) > 0.0 {
                -away
            } else {
                away
            };
            // The block ends at some of these planes anyway.
            if block.iter().any(|place| (*place - *from).dot(away) > 1e-6) {
                cuts.push(PartCut::new(
                    JointId(0),
                    Cut::Trim(Plane::new(*from, away)?),
                ));
            }
        }
        let walk = stretch.walk.iter();
        let world = walk.flat_map(|corner| [*corner, *corner + DVec3::Z * least]);
        Ok(Self {
            part: Part {
                element: ElementId(0),
                kind: Kind::Beam {
                    section: Section::Rect {
                        width: size.y,
                        height: size.z,
                    },
                    length: size.x,
                },
                blank,
                extension: (0.0, 0.0),
                cuts,
                issues: Vec::new(),
            },
            frame,
            share: normal.z,
            bounds: Aabb::around(world).ok_or(GeomError::DegenerateProfile)?,
        })
    }
}

/// What reaches into the room that a stair needs, one finding for each stair. `stairs` are the stairs
/// with their own parts, which do not count; `is_meant` says which parts the user asked about.
pub(crate) fn low_places(
    stairs: &[(&StairPlan, BTreeSet<ElementId>)],
    infos: &[Info],
    is_meant: impl Fn(ElementId) -> bool,
    geometry: &Arc<dyn Geometry>,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (stair, own) in stairs {
        let least = stair.limits.least_headroom;
        let way = stair.output().map(|output| output.way).unwrap_or_default();
        let mut hits: Vec<(f64, ElementId, DVec3)> = Vec::new();
        for clear in way.iter().filter_map(|stretch| Clear::over(stretch, least)) {
            let clear = match clear {
                Ok(clear) => clear,
                Err(error) => {
                    findings.push(not_looked_at(stair, &words(error)));
                    continue;
                }
            };
            let others = infos.iter().filter(|info| {
                let shared = info
                    .rough
                    .map(|rough| rough.max.min(clear.bounds.max) - rough.min.max(clear.bounds.min));
                !own.contains(&info.id) && shared.is_some_and(|s| s.min_element() > 0.0)
            });
            let others: Vec<&Info> = others.collect();
            // Most of the way is free without a look at the solids.
            if others.is_empty() {
                continue;
            }
            let solid = match guarded(|| geometry.evaluate(&clear.part)) {
                Ok(solid) => solid,
                Err(reason) => {
                    findings.push(not_looked_at(stair, &reason));
                    continue;
                }
            };
            for info in others {
                let Some(done) = &info.done else { continue };
                let shared = clear
                    .frame
                    .relative(&info.frame)
                    .map_err(words)
                    .and_then(|at| guarded(|| geometry.common(&solid.solid, &done.solid, &at)));
                match shared {
                    Ok(Some(shared)) if shared.bounds.size().min_element() > LEVEL => {
                        let room = shared.bounds.min.z / clear.share;
                        let place = clear.frame.point_to_world(shared.bounds.centre());
                        hits.push((room.max(0.0), info.id, place));
                    }
                    Ok(_) => {}
                    Err(reason) => findings.push(not_looked_at(stair, &reason)),
                }
            }
        }
        hits.retain(|(room, ..)| *room < least - LEVEL);
        hits.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let elements: BTreeSet<ElementId> = hits.iter().map(|(_, id, _)| *id).collect();
        let is_asked = own.iter().chain(&elements).any(|id| is_meant(*id));
        let Some((room, lowest, place)) = hits.first().filter(|_| is_asked) else {
            continue;
        };
        let lowest = infos.iter().find(|info| info.id == *lowest);
        let (en, de) = lowest.map(Info::label).unwrap_or_default();
        let (count, room) = (elements.len(), format!("{room:.0}"));
        let [title_en, title_de] = [Language::English, Language::German].map(|l| stair.title(l));
        let message = Message::new(
            format!(
                "{title_en}: only {room} mm of headroom under {en}; it should be at least {least:.0} mm. Parts in the way: {count}."
            ),
            format!(
                "{title_de}: nur {room} mm Kopfhöhe unter {de}, mindestens {least:.0} mm sollten es sein. Hölzer im Weg: {count}."
            ),
        );
        let mut finding = Finding::new("headroom", Severity::Warning, message);
        finding.elements = elements.iter().map(|id| id.0).collect();
        finding.place = Some(*place);
        findings.push(finding);
    }
    findings
}

fn words(error: GeomError) -> Message {
    Message::from(&ModelError::from(error))
}

fn not_looked_at(stair: &StairPlan, reason: &Message) -> Finding {
    let [en, de] = [Language::English, Language::German].map(|language| stair.title(language));
    Finding::new(
        "unchecked",
        Severity::Hint,
        Message::new(
            format!("The headroom over {en} was not checked: {}", reason.en),
            format!("Die Kopfhöhe über {de} ist nicht geprüft: {}", reason.de),
        ),
    )
}
