//! Roofs and floors on a rectangle have a length and a width. Given anew, they are another outline: the start stays, as
//! with a timber, or the end, or the middle.

use std::collections::BTreeMap;

use frato_command::{Choice, CommandError, Language, Message, ParamSpec, Text};
use frato_geom::{DVec2, Frame};
use serde_json::{Value, json};

use crate::boards::short;
use crate::floors::floors_of;
use crate::lifting::{Unit, unit_name};
use crate::onward::Line;
use crate::params::{Args, bad};
use crate::recipe::Plans;
use crate::specs::{choice, t};
use crate::walls::{length, one_of, walls_of};

/// Opposite sides may differ by this much, in mm.
const EVEN: f64 = 0.01;
/// The cosine up to which two sides stand square to each other.
const SQUARE: f64 = 1e-4;
/// The same between a side and a wall that runs along it.
const PARALLEL: f64 = 1e-3;
/// A wall and the edge of a floor lie this near to the side of the roof over them, in mm.
const NEAR: f64 = 500.0;
/// The smallest length that does is looked for in steps of so many mm.
const STEP: f64 = 10.0;
/// A length below this that is too small was meant in metres.
const MOST_METRES: f64 = 100.0;
const FOLLOW: Text = t("Let it follow", "Nachziehen");

pub(crate) const ROOF_LENGTH: ParamSpec = length(
    "length",
    "Length (of a rectangular outline, along the ridge)",
    "Länge (eines rechteckigen Umrisses, in Richtung First)",
);
pub(crate) const ROOF_WIDTH: ParamSpec = length(
    "width",
    "Width (of a rectangular outline, across the ridge)",
    "Breite (eines rechteckigen Umrisses, quer zum First)",
);
pub(crate) const FLOOR_LENGTH: ParamSpec = length(
    "length",
    "Length (of a rectangular outline, across the joists)",
    "Länge (eines rechteckigen Umrisses, quer zu den Balken)",
);
pub(crate) const FLOOR_WIDTH: ParamSpec = length(
    "width",
    "Width (of a rectangular outline, along the joists)",
    "Breite (eines rechteckigen Umrisses, in Richtung der Balken)",
);
static ENDS: [Choice; 3] = [
    choice("end", "End", "Ende"),
    choice("start", "Start", "Anfang"),
    choice("both", "Both", "Beide"),
];
/// The start is the end with the smaller X, or on a side along Y the smaller Y.
pub(crate) const END: ParamSpec = one_of(
    "end",
    "End (that moves with a new length or width; the start is on the left and at the front)",
    "Ende (das bei neuer Länge oder Breite wandert; der Anfang ist links und vorn)",
    &ENDS,
);

/// The axes of a rectangle along its length and its width, each towards X or, square to that, towards Y.
#[derive(Clone, Copy)]
struct Axes {
    long: DVec2,
    short: DVec2,
    length: f64,
    width: f64,
}

/// The length runs along the side that runs more like `lengthways`, or along the first side. It never goes by which side is
/// longer: then the two would change places as soon as the width becomes the longer one.
fn axes(corners: &[DVec2], lengthways: Option<DVec2>) -> Option<Axes> {
    let &[a, b, c, d] = corners else {
        return None;
    };
    let (one, other) = (b - a, c - b);
    let is_closed = (one + (d - c)).length() <= EVEN && (other + (a - d)).length() <= EVEN;
    let (first, second) = (one.try_normalize()?, other.try_normalize()?);
    if !is_closed || first.dot(second).abs() > SQUARE {
        return None;
    }
    let ahead = |way: DVec2| {
        let is_across = way.x.abs() > way.y.abs();
        let along = if is_across { way.x } else { way.y };
        if along < 0.0 { -way } else { way }
    };
    let sides = [
        (ahead(first), one.length()),
        (ahead(second), other.length()),
    ];
    let [one, other] = sides;
    let is_first = lengthways.is_none_or(|way| first.dot(way).abs() >= second.dot(way).abs());
    let ((long, length), (short, width)) = if is_first { (one, other) } else { (other, one) };
    Some(Axes {
        long,
        short,
        length,
        width,
    })
}

/// `{"length": 10500, "width": 8000}`, or nothing if the outline is no rectangle.
pub(crate) fn sizes(corners: &[DVec2], lengthways: Option<DVec2>) -> Option<Value> {
    let own = axes(corners, lengthways)?;
    let even = |value: f64| (value * 1000.0).round() / 1000.0;
    Some(json!({"length": even(own.length), "width": even(own.width)}))
}

/// The corners with another length or width, each where it was in the order.
fn stretched(corners: &[DVec2], way: DVec2, value: f64, end: Option<&str>) -> Vec<DVec2> {
    let places = corners.iter().map(|corner| corner.dot(way));
    let (from, to) = places.fold((f64::MAX, f64::MIN), |(from, to), at| {
        (from.min(at), to.max(at))
    });
    let more = value - (to - from);
    let (before, after) = match end {
        Some("start") => (more, 0.0),
        Some("both") => (more / 2.0, more / 2.0),
        _ => (0.0, more),
    };
    let moved = corners.iter().map(|corner| {
        let is_after = corner.dot(way) > f64::midpoint(from, to);
        *corner + way * if is_after { after } else { -before }
    });
    moved.collect()
}

/// The corners of the outline with the length and the width of the line, each where it was in the order. Nothing if
/// the line names neither.
pub(crate) fn resized(
    args: &Args,
    corners: &[DVec2],
    lengthways: Option<DVec2>,
) -> Result<Option<Vec<DVec2>>, CommandError> {
    let (length, width) = (args.number("length"), args.number("width"));
    let end = args.choice("end");
    let Some(name) = length.map(|_| "length").or(width.map(|_| "width")) else {
        return match end {
            Some(_) => Err(bad(
                "end",
                "needs a length or a width that changes",
                "Dazu gehört eine neue Länge oder Breite",
            )),
            None => Ok(None),
        };
    };
    if args.given("outline") || args.flag("from_walls") == Some(true) {
        return Err(bad(
            name,
            "the outline is given already",
            "Der Umriss ist schon angegeben",
        ));
    }
    let Some(own) = axes(corners, lengthways) else {
        return Err(bad(
            name,
            "this outline is no rectangle; `outline` gives new corners",
            "Dieser Umriss ist kein Rechteck; „umriss“ nimmt neue Ecken",
        ));
    };
    let mut corners = corners.to_vec();
    for (name, way, value) in [("length", own.long, length), ("width", own.short, width)] {
        let Some(value) = value else { continue };
        if value <= 0.0 {
            return Err(bad(name, "must be more than 0", "Muss größer als 0 sein"));
        }
        corners = stretched(&corners, way, value, end);
    }
    Ok(Some(corners))
}

/// Whether two of these timbers run the same way side by side within the outline. What lies in an overhang does not count, for
/// there is always room for that. Each has its place, length, width and height; one that runs less far than it is high is
/// no timber.
pub(crate) fn are_side_by_side(
    corners: &[DVec2],
    timbers: impl Iterator<Item = (Frame, f64, f64, f64)>,
) -> bool {
    let extent = |way: DVec2| {
        let places = corners.iter().map(|corner| corner.dot(way));
        places.fold((f64::MAX, f64::MIN), |(low, high), at| {
            (low.min(at), high.max(at))
        })
    };
    let mut first: Vec<(DVec2, DVec2)> = Vec::new();
    for (frame, length, width, height) in timbers {
        let run = frame.x().truncate() * length;
        let Some(way) = run.try_normalize() else {
            continue;
        };
        let place = (frame.origin() + frame.y() * (width / 2.0)).truncate();
        let (from, to) = extent(way);
        let start = place.dot(way);
        let inside = to.min(start + run.length()) - from.max(start);
        let (left, right) = extent(way.perp());
        let across = place.dot(way.perp());
        if inside <= height || across < left || across > right {
            continue;
        }
        match first.iter().find(|own| own.1.dot(way) > 1.0 - EVEN) {
            Some((other, _)) if (place - *other).perp_dot(way).abs() >= width - EVEN => {
                return true;
            }
            Some(_) => {}
            None => first.push((place, way)),
        }
    }
    false
}

/// What the timbers of an outline are called where there is no room for them.
pub(crate) const RAFTERS: Text = t("rafters", "Sparren");
pub(crate) const JOISTS: Text = t("joists", "Balken");

/// Refuses a length or a width that leaves no room for the timbers. `holds` says whether they fit in such an outline,
/// or nothing if that cannot be told: then the command itself says why.
pub(crate) fn check_room(
    args: &Args,
    corners: &[DVec2],
    lengthways: Option<DVec2>,
    timbers: Text,
    holds: impl Fn(Vec<DVec2>) -> Option<bool>,
) -> Result<(), CommandError> {
    let (Some(own), Some(wanted)) = (
        axes(corners, lengthways),
        resized(args, corners, lengthways)?,
    ) else {
        return Ok(());
    };
    if holds(wanted.clone()) != Some(false) || holds(corners.to_vec()) != Some(true) {
        return Ok(());
    }
    let given = [
        ("length", own.long, own.length),
        ("width", own.short, own.width),
    ];
    let given = given
        .into_iter()
        .filter_map(|(name, way, now)| Some((name, way, args.number(name)?, now)));
    let given: Vec<_> = given.collect();
    let alone = |(_, way, value, _): &(&str, DVec2, f64, f64)| {
        holds(stretched(corners, *way, *value, None)) == Some(false)
    };
    let Some(&(name, way, value, now)) = given.iter().find(|own| alone(own)).or(given.first())
    else {
        return Ok(());
    };
    // The smallest one that does, to 10 mm: between the one of the line and the present one.
    let (mut low, mut high) = ((value / STEP).floor(), (now / STEP).ceil());
    while high - low > 1.0 {
        let middle = f64::midpoint(low, high).floor();
        match holds(stretched(corners, way, middle * STEP, None)) {
            Some(true) => high = middle,
            _ => low = middle,
        }
    }
    let least = high * STEP;
    let metres = value * 1000.0;
    let is_metres = value < MOST_METRES && metres >= least;
    let said = |language| {
        (
            short(value, language),
            short(least, language),
            short(metres, language),
        )
    };
    let ((own, limit, meant), (eigen, grenze, gemeint)) =
        (said(Language::English), said(Language::German));
    let (mean, meinst) = match is_metres {
        true => (
            format!(" Did you mean {meant}?"),
            format!(" Meinst du {gemeint}?"),
        ),
        false => Default::default(),
    };
    Err(bad(
        name,
        format!(
            "{own} mm leaves no room for {}; at least {limit}.{mean}",
            timbers.en
        ),
        format!(
            "{eigen} mm lässt keinen Platz für {}; mindestens {grenze}.{meinst}",
            timbers.de
        ),
    ))
}

/// A side of an outline that goes aside: from where to where it ran, outwards, and how far.
struct Moved {
    from: DVec2,
    to: DVec2,
    out: DVec2,
    by: f64,
}

impl Moved {
    /// How far outside of the side as it was.
    fn beyond(&self, point: DVec2) -> f64 {
        (point - self.from).dot(self.out)
    }

    /// Whether the point lies by the side, and not already where the side is now.
    fn has(&self, point: DVec2) -> bool {
        let far = self.beyond(point);
        far.abs() <= NEAR && far.abs() < (far - self.by).abs()
    }

    /// Whether a line runs along it.
    fn has_line(&self, from: DVec2, to: DVec2) -> bool {
        let way = (self.to - self.from).normalize_or_zero();
        let ends = |a: DVec2, b: DVec2| {
            let (a, b) = ((a - self.from).dot(way), (b - self.from).dot(way));
            (a.min(b), a.max(b))
        };
        let (own, line) = (ends(self.from, self.to), ends(from, to));
        let is_beside = own.1.min(line.1) - own.0.max(line.0) > NEAR / 2.0;
        let is_along = (to - from).normalize_or_zero().dot(self.out).abs() < PARALLEL;
        is_beside && is_along && self.has(from) && self.has(to)
    }
}

/// What stays under a roof that got another length or width: the walls along the sides that went aside and the floors that
/// end there, with the lines that let them follow. The roof is there already, so the walls go without it.
pub(crate) fn left_below(plans: &Plans, old: &[DVec2], new: &[DVec2]) -> Option<Message> {
    let nexts = old.iter().cycle().skip(1);
    let moved = old
        .iter()
        .zip(nexts)
        .zip(new)
        .filter_map(|((from, to), now)| {
            // An outline runs anticlockwise.
            let out = -(*to - *from).try_normalize()?.perp();
            let by = (*now - *from).dot(out);
            let (from, to) = (*from, *to);
            (by.abs() > EVEN).then_some(Moved { from, to, out, by })
        });
    let moved: Vec<Moved> = moved.collect();
    let even = |value: f64| (value * 100.0).round() / 100.0;
    let (mut names, mut lines) = (Vec::new(), Vec::new());
    let walls = walls_of(plans).map(|wall| (wall.id.0, [wall.start, wall.end]));
    let mut walls: BTreeMap<u32, [DVec2; 2]> = walls.collect();
    for side in &moved {
        for (id, ends) in &mut walls {
            let is_along = side.has_line(ends[0], ends[1]);
            // The ends of its neighbours go along with a wall.
            for end in ends.iter_mut().filter(|end| side.has(**end)) {
                *end += side.out * side.by;
            }
            if is_along {
                let [start, end] = ends.map(|end| json!([even(end.x), even(end.y), 0]));
                names.push(Unit::Wall(*id));
                lines.push(
                    Line::new("wall.edit", FOLLOW)
                        .with("wall", *id)
                        .with("start", start)
                        .with("end", end)
                        .with("take_along", false),
                );
            }
        }
    }
    for floor in floors_of(plans) {
        let nexts = floor.corners.iter().cycle().skip(1);
        let sides: Vec<(DVec2, DVec2)> =
            floor.corners.iter().copied().zip(nexts.copied()).collect();
        let ends = |side: &&Moved| sides.iter().any(|(from, to)| side.has_line(*from, *to));
        let sides: Vec<&Moved> = moved.iter().filter(ends).collect();
        if sides.is_empty() {
            continue;
        }
        names.push(Unit::Floor(floor.number));
        let Some(own) = axes(&floor.corners, floor.lengthways()) else {
            continue;
        };
        for (name, way, now) in [
            ("length", own.long, own.length),
            ("width", own.short, own.width),
        ] {
            let along = sides.iter().filter(|side| side.out.dot(way).abs() > 0.5);
            let along: Vec<&&Moved> = along.collect();
            let more: f64 = along.iter().map(|side| side.by).sum();
            let end = match along[..] {
                [] => continue,
                [one] if one.out.dot(way) < 0.0 => Some("start"),
                [_] => None,
                _ => Some("both"),
            };
            let line = Line::new("floor.edit", FOLLOW)
                .with("floor", floor.number)
                .with(name, even(now + more));
            lines.push(match end {
                Some(end) => line.with("end", end),
                None => line,
            });
        }
    }
    if names.is_empty() {
        return None;
    }
    let all = |language| {
        let names = names.iter().map(|unit| unit_name(plans, *unit, language));
        names.collect::<Vec<_>>().join(", ")
    };
    let (en, de): (Vec<_>, Vec<_>) = lines.iter().map(Line::quoted).unzip();
    let (en, de) = (en.join(", "), de.join(", "));
    let said = Message::new(
        format!(
            "Only the roof changed. This stays where it is: {}. To let it follow: {en}",
            all(Language::English)
        ),
        format!(
            "Nur das Dach ist anders. Das bleibt, wo es ist: {}. So kommt es nach: {de}",
            all(Language::German)
        ),
    );
    let mut lines = lines.into_iter();
    match (lines.next(), lines.next()) {
        (None, _) => Some(Message::new(
            format!(
                "Only the roof changed. This stays where it is: {}",
                all(Language::English)
            ),
            format!(
                "Nur das Dach ist anders. Das bleibt, wo es ist: {}",
                all(Language::German)
            ),
        )),
        (Some(only), None) => Some(said.going_on(only)),
        _ => Some(said),
    }
}
