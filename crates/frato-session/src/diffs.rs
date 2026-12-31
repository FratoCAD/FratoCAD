//! Tells in a carpenter's words how a part differs from a reference part: "3 mm longer", "bore
//! missing", "notch 5 mm deeper", "mirrored".
//!
//! Whether two parts are the same workpiece is decided by `frato_lists::identical_groups`. This
//! module only explains a difference that decision found. It reads the blank and the cuts of the
//! two parts in the part's own frame, so a part that lies the other way round (turned by half a
//! turn about one of its axes) is compared turned. A part that fits the reference only when
//! mirrored is called mirrored.

use frato_command::Message;
use frato_geom::{Aabb, Cut, DVec3, Frame, Shape};
use frato_lists::{ANGLE_TOLERANCE_DEG, LENGTH_TOLERANCE, PartInput, Section};

/// Positions and sizes that differ by less than this are the same, in mm: what numbering takes for
/// the same is never told as a difference. Two sizes further apart also read differently with one
/// decimal.
const TOLERANCE: f64 = LENGTH_TOLERANCE;
/// Directions that differ by less than this are the same, in radians.
const ANGLE: f64 = ANGLE_TOLERANCE_DEG.to_radians();
/// Cuts beyond this number are not compared one by one.
const MOST_CUTS: usize = 400;

/// One difference, in words.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Item {
    pub kind: &'static str,
    pub text: Message,
}

/// How a part differs from its reference.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Described {
    /// The part is the reference part seen in a mirror.
    pub mirrored: bool,
    pub items: Vec<Item>,
}

/// A number with at most `decimals` places, without zeros at the end.
fn short(value: f64, decimals: usize, german: bool) -> String {
    let text = frato_command::number(value, decimals, frato_command::Language::English);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if german {
        text.replace('.', ",")
    } else {
        text.to_owned()
    }
}

/// Millimetres with at most one decimal.
pub(crate) fn mm(value: f64, german: bool) -> String {
    short(value, 1, german)
}

/// The same with a second decimal below a tenth, for places, of which a hundredth counts.
pub(crate) fn fine_mm(value: f64, german: bool) -> String {
    short(value, if value < 0.1 { 2 } else { 1 }, german)
}

/// Degrees with at most two decimals, so that the smallest turn that counts is not told as 0.
fn degrees(radians: f64, german: bool) -> String {
    short(radians.to_degrees(), 2, german)
}

fn say(kind: &'static str, en: String, de: String) -> Item {
    Item {
        kind,
        text: Message::new(en, de),
    }
}

/// The corner points of a shape, in the frame the shape is given in.
pub(crate) fn points_of(shape: &Shape) -> Vec<DVec3> {
    match shape {
        Shape::Block { frame, size } => (0..8u8)
            .map(|i| {
                let pick = |bit: u8, extent: f64| if i & bit == 0 { 0.0 } else { extent };
                frame.point_to_world(DVec3::new(
                    pick(1, size.x),
                    pick(2, size.y),
                    pick(4, size.z),
                ))
            })
            .collect(),
        Shape::Prism {
            frame,
            region,
            height,
        } => {
            let mut points = Vec::new();
            for z in [0.0, *height] {
                for corner in region.outer() {
                    points.push(frame.point_to_world(DVec3::new(corner.x, corner.y, z)));
                }
            }
            points
        }
        Shape::Cylinder {
            frame,
            radius,
            height,
        } => {
            let mut points = Vec::new();
            for z in [0.0, *height] {
                for (x, y) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                    points.push(frame.point_to_world(DVec3::new(x * radius, y * radius, z)));
                }
            }
            points
        }
        Shape::Body { frame, brep } => brep.bounds().map_or_else(Vec::new, |around| {
            Frame::WORLD.moved(around.min).map_or_else(
                |_| Vec::new(),
                |low| {
                    let size = around.size();
                    let corners = points_of(&Shape::Block { frame: low, size });
                    corners.iter().map(|p| frame.point_to_world(*p)).collect()
                },
            )
        }),
    }
}

#[derive(Debug, Clone, Copy)]
struct Bore {
    a: DVec3,
    b: DVec3,
    radius: f64,
}

#[derive(Debug, Clone, Copy)]
struct Pocket {
    low: DVec3,
    high: DVec3,
}

#[derive(Debug, Clone, Copy)]
struct End {
    origin: DVec3,
    normal: DVec3,
}

/// A part's blank size and its cuts, measured from the blank's lower corner.
#[derive(Debug, Clone, Default)]
struct Body {
    size: DVec3,
    bores: Vec<Bore>,
    pockets: Vec<Pocket>,
    ends: Vec<End>,
}

/// Which axes are turned round: the part seen from the other side.
type Flip = [bool; 3];

/// The four ways to lay a part down that are only a turn of half a turn about an axis.
const TURNS: [Flip; 4] = [
    [false, false, false],
    [false, true, true],
    [true, false, true],
    [true, true, false],
];
/// The four ways that are a mirror image.
const MIRRORS: [Flip; 4] = [
    [true, false, false],
    [false, true, false],
    [false, false, true],
    [true, true, true],
];

fn flip_point(p: DVec3, size: DVec3, flip: Flip) -> DVec3 {
    let [x, y, z] = flip;
    DVec3::new(
        if x { size.x - p.x } else { p.x },
        if y { size.y - p.y } else { p.y },
        if z { size.z - p.z } else { p.z },
    )
}

fn flip_vector(v: DVec3, flip: Flip) -> DVec3 {
    let [x, y, z] = flip;
    DVec3::new(
        if x { -v.x } else { v.x },
        if y { -v.y } else { v.y },
        if z { -v.z } else { v.z },
    )
}

impl Body {
    fn of(part: &PartInput) -> Option<Self> {
        let blank = Aabb::around(points_of(&part.blank))?;
        let low = blank.min;
        let mut body = Self {
            size: blank.size(),
            ..Self::default()
        };
        for cut in part.cuts.iter().take(MOST_CUTS) {
            match cut {
                Cut::Trim(plane) => body.ends.push(End {
                    origin: plane.origin() - low,
                    normal: plane.normal(),
                }),
                Cut::Remove(Shape::Cylinder {
                    frame,
                    radius,
                    height,
                }) => body.bores.push(Bore {
                    a: frame.point_to_world(DVec3::ZERO) - low,
                    b: frame.point_to_world(DVec3::new(0.0, 0.0, *height)) - low,
                    radius: *radius,
                }),
                Cut::Remove(shape) => {
                    let around = Aabb::around(points_of(shape))?;
                    body.pockets.push(Pocket {
                        low: around.min - low,
                        high: around.max - low,
                    });
                }
            }
        }
        Some(body)
    }

    fn flipped(&self, flip: Flip) -> Self {
        let size = self.size;
        Self {
            size,
            bores: self
                .bores
                .iter()
                .map(|b| Bore {
                    a: flip_point(b.a, size, flip),
                    b: flip_point(b.b, size, flip),
                    radius: b.radius,
                })
                .collect(),
            pockets: self
                .pockets
                .iter()
                .map(|p| {
                    let (u, v) = (
                        flip_point(p.low, size, flip),
                        flip_point(p.high, size, flip),
                    );
                    Pocket {
                        low: u.min(v),
                        high: u.max(v),
                    }
                })
                .collect(),
            ends: self
                .ends
                .iter()
                .map(|e| End {
                    origin: flip_point(e.origin, size, flip),
                    normal: flip_vector(e.normal, flip),
                })
                .collect(),
        }
    }
}

struct Matching {
    pairs: Vec<(usize, usize)>,
    only_reference: Vec<usize>,
    only_other: Vec<usize>,
}

/// Pairs the nearest cuts of one kind, nearest pair first.
fn match_up<T>(reference: &[T], other: &[T], cost: impl Fn(&T, &T) -> f64) -> Matching {
    let mut all: Vec<(f64, usize, usize)> = Vec::new();
    for (i, r) in reference.iter().enumerate() {
        for (j, o) in other.iter().enumerate() {
            all.push((cost(r, o), i, j));
        }
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut used_reference = vec![false; reference.len()];
    let mut used_other = vec![false; other.len()];
    let mut pairs = Vec::new();
    for (_, i, j) in all {
        let (Some(r), Some(o)) = (used_reference.get_mut(i), used_other.get_mut(j)) else {
            continue;
        };
        if *r || *o {
            continue;
        }
        *r = true;
        *o = true;
        pairs.push((i, j));
    }
    let left = |used: &[bool]| -> Vec<usize> {
        used.iter()
            .enumerate()
            .filter(|(_, taken)| !**taken)
            .map(|(i, _)| i)
            .collect()
    };
    Matching {
        pairs,
        only_reference: left(&used_reference),
        only_other: left(&used_other),
    }
}

fn middle(bore: &Bore) -> DVec3 {
    (bore.a + bore.b) * 0.5
}

fn axis_of(bore: &Bore) -> DVec3 {
    (bore.b - bore.a).normalize_or_zero()
}

fn centre(pocket: &Pocket) -> DVec3 {
    (pocket.low + pocket.high) * 0.5
}

/// The angle between two directions, 0 to pi.
fn angle_between(a: DVec3, b: DVec3) -> f64 {
    a.dot(b).clamp(-1.0, 1.0).acos()
}

fn at_start_or_end(x: f64, length: f64, german: bool) -> &'static str {
    match (x < length / 2.0, german) {
        (true, false) => "start",
        (false, false) => "end",
        (true, true) => "Anfang",
        (false, true) => "Ende",
    }
}

/// How `other` differs from `reference`, both as they lie.
fn compare_bodies(reference: &Body, other: &Body) -> Vec<Item> {
    let mut items = Vec::new();

    let bores = match_up(&reference.bores, &other.bores, |r, o| {
        (middle(r) - middle(o)).length()
    });
    for &(i, j) in &bores.pairs {
        let (Some(r), Some(o)) = (reference.bores.get(i), other.bores.get(j)) else {
            continue;
        };
        let wider = (o.radius - r.radius) * 2.0;
        if wider.abs() > TOLERANCE {
            let (en, de) = if wider > 0.0 {
                ("wider", "weiter")
            } else {
                ("narrower", "enger")
            };
            items.push(say(
                "bore_size",
                format!("bore {} mm {en}", mm(wider.abs(), false)),
                format!("Bohrung {} mm {de}", mm(wider.abs(), true)),
            ));
        }
        let moved = middle(o) - middle(r);
        if moved.x.abs() > TOLERANCE {
            items.push(say(
                "bore_place",
                format!("bore moved {} mm along the beam", mm(moved.x.abs(), false)),
                format!(
                    "Bohrung {} mm in Längsrichtung verschoben",
                    mm(moved.x.abs(), true)
                ),
            ));
        }
        let across = moved.y.hypot(moved.z);
        if across > TOLERANCE {
            items.push(say(
                "bore_place",
                format!("bore moved {} mm across the beam", mm(across, false)),
                format!("Bohrung {} mm quer verschoben", mm(across, true)),
            ));
        }
        let turned = angle_between(axis_of(r), axis_of(o));
        let turned = turned.min(std::f64::consts::PI - turned);
        if turned > ANGLE {
            items.push(say(
                "bore_direction",
                format!("bore turned by {} degrees", degrees(turned, false)),
                format!("Bohrung um {} Grad gedreht", degrees(turned, true)),
            ));
        }
    }
    let bore_words = |side: &Body, index: usize, missing: bool| {
        let bore = side.bores.get(index)?;
        let from = middle(bore).x;
        let size = bore.radius * 2.0;
        let en = format!(
            "{} (diameter {} mm, {} mm from the start)",
            if missing {
                "bore missing"
            } else {
                "extra bore"
            },
            mm(size, false),
            mm(from, false)
        );
        let de = format!(
            "{} (Ø {} mm, {} mm vom Anfang)",
            if missing {
                "Bohrung fehlt"
            } else {
                "Bohrung zu viel"
            },
            mm(size, true),
            mm(from, true)
        );
        Some(say(
            if missing {
                "bore_missing"
            } else {
                "bore_extra"
            },
            en,
            de,
        ))
    };
    items.extend(
        bores
            .only_reference
            .iter()
            .filter_map(|&i| bore_words(reference, i, true)),
    );
    items.extend(
        bores
            .only_other
            .iter()
            .filter_map(|&j| bore_words(other, j, false)),
    );

    let pockets = match_up(&reference.pockets, &other.pockets, |r, o| {
        (centre(r) - centre(o)).length()
    });
    for &(i, j) in &pockets.pairs {
        let (Some(r), Some(o)) = (reference.pockets.get(i), other.pockets.get(j)) else {
            continue;
        };
        let (er, eo) = (r.high - r.low, o.high - o.low);
        // The cut reaches the surface of the blank, or goes beyond it.
        let flush = |low: f64, high: f64, size: f64| low <= TOLERANCE || high >= size - TOLERANCE;
        let grown = eo - er;
        let along = |en: &str, de: &str, kind: &'static str, by: f64| {
            say(
                kind,
                format!("notch {} mm {en}", mm(by.abs(), false)),
                format!("Ausklinkung {} mm {de}", mm(by.abs(), true)),
            )
        };
        if grown.x.abs() > TOLERANCE {
            items.push(if grown.x > 0.0 {
                along("longer", "länger", "notch_size", grown.x)
            } else {
                along("shorter", "kürzer", "notch_size", grown.x)
            });
        }
        for (change, low, high, size) in [
            (grown.y, r.low.y, r.high.y, reference.size.y),
            (grown.z, r.low.z, r.high.z, reference.size.z),
        ] {
            if change.abs() <= TOLERANCE {
                continue;
            }
            let deep = flush(low, high, size);
            items.push(match (change > 0.0, deep) {
                (true, true) => along("deeper", "tiefer", "notch_size", change),
                (false, true) => along("less deep", "weniger tief", "notch_size", change),
                (true, false) => along("wider", "breiter", "notch_size", change),
                (false, false) => along("narrower", "schmaler", "notch_size", change),
            });
        }
        let shift = o.low - r.low;
        if grown.x.abs() <= TOLERANCE && shift.x.abs() > TOLERANCE {
            items.push(say(
                "notch_place",
                format!("notch moved {} mm along the beam", mm(shift.x.abs(), false)),
                format!(
                    "Ausklinkung {} mm in Längsrichtung verschoben",
                    mm(shift.x.abs(), true)
                ),
            ));
        }
        let across = (if grown.y.abs() <= TOLERANCE {
            shift.y
        } else {
            0.0
        })
        .hypot(if grown.z.abs() <= TOLERANCE {
            shift.z
        } else {
            0.0
        });
        if across > TOLERANCE {
            items.push(say(
                "notch_place",
                format!("notch moved {} mm across the beam", mm(across, false)),
                format!("Ausklinkung {} mm quer verschoben", mm(across, true)),
            ));
        }
    }
    let pocket_words = |side: &Body, index: usize, missing: bool| {
        let pocket = side.pockets.get(index)?;
        let from = pocket.low.x;
        Some(say(
            if missing {
                "notch_missing"
            } else {
                "notch_extra"
            },
            format!(
                "{} ({} mm from the start)",
                if missing {
                    "notch missing"
                } else {
                    "extra notch"
                },
                mm(from, false)
            ),
            format!(
                "{} ({} mm vom Anfang)",
                if missing {
                    "Ausklinkung fehlt"
                } else {
                    "Ausklinkung zu viel"
                },
                mm(from, true)
            ),
        ))
    };
    items.extend(
        pockets
            .only_reference
            .iter()
            .filter_map(|&i| pocket_words(reference, i, true)),
    );
    items.extend(
        pockets
            .only_other
            .iter()
            .filter_map(|&j| pocket_words(other, j, false)),
    );

    let ends = match_up(&reference.ends, &other.ends, |r, o| {
        angle_between(r.normal, o.normal) * 1_000.0 + (o.origin - r.origin).dot(r.normal).abs()
    });
    for &(i, j) in &ends.pairs {
        let (Some(r), Some(o)) = (reference.ends.get(i), other.ends.get(j)) else {
            continue;
        };
        let turned = angle_between(r.normal, o.normal);
        if turned > ANGLE {
            items.push(say(
                "end_angle",
                format!("end cut turned by {} degrees", degrees(turned, false)),
                format!("Stirnschnitt um {} Grad gedreht", degrees(turned, true)),
            ));
            continue;
        }
        let out = (o.origin - r.origin).dot(r.normal);
        if out.abs() > TOLERANCE {
            let (en, de) = if out > 0.0 {
                ("further out", "weiter außen")
            } else {
                ("further in", "weiter innen")
            };
            items.push(say(
                "end_place",
                format!("end cut {} mm {en}", mm(out.abs(), false)),
                format!("Stirnschnitt {} mm {de}", mm(out.abs(), true)),
            ));
        }
    }
    let end_words = |side: &Body, index: usize, missing: bool| {
        let end = side.ends.get(index)?;
        let (at_en, at_de) = (
            at_start_or_end(end.origin.x, side.size.x, false),
            at_start_or_end(end.origin.x, side.size.x, true),
        );
        Some(say(
            if missing { "end_missing" } else { "end_extra" },
            format!(
                "{} at the {at_en}",
                if missing {
                    "end cut missing"
                } else {
                    "extra end cut"
                }
            ),
            format!(
                "{} am {at_de}",
                if missing {
                    "Stirnschnitt fehlt"
                } else {
                    "Stirnschnitt zu viel"
                }
            ),
        ))
    };
    items.extend(
        ends.only_reference
            .iter()
            .filter_map(|&i| end_words(reference, i, true)),
    );
    items.extend(
        ends.only_other
            .iter()
            .filter_map(|&j| end_words(other, j, false)),
    );
    items
}

fn section_words(part: &PartInput, german: bool) -> String {
    if !part.profile.is_empty() {
        return part.profile.clone();
    }
    match part.section {
        Section::Rect { width, height } => {
            format!("{} x {}", mm(width, german), mm(height, german))
        }
        Section::Round { diameter } => format!("Ø {}", mm(diameter, german)),
        Section::Panel { thickness, width } => {
            format!("{} x {}", mm(thickness, german), mm(width, german))
        }
    }
}

/// Whether numbering takes the two for the same section.
fn same_section(a: &Section, b: &Section) -> bool {
    let sides = match (*a, *b) {
        (
            Section::Rect { width, height },
            Section::Rect {
                width: w,
                height: h,
            },
        ) => [width - w, height - h],
        (Section::Round { diameter }, Section::Round { diameter: d }) => [diameter - d, 0.0],
        (
            Section::Panel { thickness, width },
            Section::Panel {
                thickness: t,
                width: w,
            },
        ) => [thickness - t, width - w],
        _ => return false,
    };
    sides.iter().all(|by| by.abs() <= TOLERANCE)
}

/// Everything that does not depend on how the part lies: material, name, section and length.
fn basics(reference: &PartInput, other: &PartInput) -> Vec<Item> {
    let mut items = Vec::new();
    let longer = other.length - reference.length;
    if longer.abs() > TOLERANCE {
        let (en, de) = if longer > 0.0 {
            ("longer", "länger")
        } else {
            ("shorter", "kürzer")
        };
        items.push(say(
            "length",
            format!("length: {} mm {en}", mm(longer.abs(), false)),
            format!("Länge: {} mm {de}", mm(longer.abs(), true)),
        ));
    }
    if reference.profile != other.profile || !same_section(&reference.section, &other.section) {
        items.push(say(
            "section",
            format!(
                "section {} instead of {}",
                section_words(other, false),
                section_words(reference, false)
            ),
            format!(
                "Querschnitt {} statt {}",
                section_words(other, true),
                section_words(reference, true)
            ),
        ));
    }
    let made_elsewhere = |part: &PartInput| match &part.blank {
        Shape::Body { brep, .. } => Some(brep.clone()),
        _ => None,
    };
    // Of steel the profile and the length say it already.
    let is_steel = !reference.profile.is_empty() && !other.profile.is_empty();
    if !is_steel && made_elsewhere(reference) != made_elsewhere(other) {
        items.push(say(
            "shape",
            "the shape differs".to_owned(),
            "Form weicht ab".to_owned(),
        ));
    }
    if reference.material != other.material {
        items.push(say(
            "material",
            format!(
                "material \"{}\" instead of \"{}\"",
                other.material, reference.material
            ),
            format!(
                "Material „{}“ statt „{}“",
                other.material, reference.material
            ),
        ));
    }
    if reference.name != other.name {
        items.push(say(
            "name",
            format!("name \"{}\" instead of \"{}\"", other.name, reference.name),
            format!("Name „{}“ statt „{}“", other.name, reference.name),
        ));
    }
    items
}

/// Said of parts that differ, when nothing that this can put in words does.
pub(crate) fn hard_to_say() -> Item {
    say(
        "cuts",
        "the cuts differ in a way that is hard to put in words".to_owned(),
        "die Bearbeitung weicht ab, lässt sich aber schwer in Worte fassen".to_owned(),
    )
}

/// How `other` differs from `reference`, as a carpenter would say it. Empty if nothing that this
/// can put in words differs.
pub(crate) fn describe(reference: &PartInput, other: &PartInput) -> Described {
    let mut described = Described {
        mirrored: false,
        items: basics(reference, other),
    };
    let (Some(r), Some(o)) = (Body::of(reference), Body::of(other)) else {
        return described;
    };
    let best = |flips: &[Flip]| -> Vec<Item> {
        flips
            .iter()
            .map(|&flip| compare_bodies(&r, &o.flipped(flip)))
            .min_by_key(Vec::len)
            .unwrap_or_default()
    };
    let turned = best(&TURNS);
    if turned.is_empty() {
        return described;
    }
    // Only the part's size is allowed to differ for the mirror image to count.
    let mirrored = best(&MIRRORS);
    if mirrored.is_empty() {
        described.mirrored = true;
        described.items.push(say(
            "mirrored",
            "mirrored (left and right hand are swapped)".to_owned(),
            "gespiegelt (links und rechts vertauscht)".to_owned(),
        ));
    } else {
        described.items.extend(turned);
    }
    described
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use frato_geom::{Frame, Plane};

    fn beam(length: f64, cuts: Vec<Cut>) -> PartInput {
        PartInput {
            id: 1,
            name: "Stud".into(),
            group: String::new(),
            subgroup: String::new(),
            material: "C24".into(),
            comment: String::new(),
            profile: String::new(),
            section: Section::Rect {
                width: 100.0,
                height: 200.0,
            },
            length,
            blank: Shape::block(Frame::WORLD, DVec3::new(length, 100.0, 200.0)).unwrap(),
            cuts,
            net_volume: None,
            part_number: None,
        }
    }

    /// A block taken from the top face from `x` to `x + 100`, `depth` deep, across the width.
    fn notch(x: f64, depth: f64) -> Cut {
        let frame = Frame::new(DVec3::new(x, 0.0, 200.0 - depth), DVec3::X, DVec3::Y).unwrap();
        Cut::Remove(Shape::block(frame, DVec3::new(100.0, 100.0, depth + 10.0)).unwrap())
    }

    /// Through the width, along Y, at half the height.
    fn bore(x: f64, diameter: f64) -> Cut {
        let frame = Frame::new(DVec3::new(x, -10.0, 100.0), DVec3::X, -DVec3::Z).unwrap();
        Cut::Remove(Shape::cylinder(frame, diameter / 2.0, 120.0).unwrap())
    }

    fn words(described: &Described) -> Vec<String> {
        described.items.iter().map(|i| i.text.en.clone()).collect()
    }

    #[test]
    fn differences_are_put_in_words() {
        let reference = beam(2000.0, vec![notch(500.0, 40.0), bore(1000.0, 20.0)]);
        // Each case changes one thing: 3 mm of length; a notch of 45 mm against 40 mm, reaching the
        // top face, so 5 mm deeper; a bore of 24 mm against 20 mm, so 4 mm wider; the bore left
        // out; a second bore; the notch 12 mm further along.
        let cases: Vec<(PartInput, Vec<&str>)> = vec![
            (
                beam(2003.0, vec![notch(500.0, 40.0), bore(1000.0, 20.0)]),
                vec!["length: 3 mm longer"],
            ),
            (
                beam(2000.0, vec![notch(500.0, 45.0), bore(1000.0, 20.0)]),
                vec!["notch 5 mm deeper"],
            ),
            (
                beam(2000.0, vec![notch(500.0, 40.0), bore(1000.0, 24.0)]),
                vec!["bore 4 mm wider"],
            ),
            (
                beam(2000.0, vec![notch(500.0, 40.0)]),
                vec!["bore missing (diameter 20 mm, 1000 mm from the start)"],
            ),
            (
                beam(
                    2000.0,
                    vec![notch(500.0, 40.0), bore(1000.0, 20.0), bore(1500.0, 16.0)],
                ),
                vec!["extra bore (diameter 16 mm, 1500 mm from the start)"],
            ),
            (
                beam(2000.0, vec![notch(512.0, 40.0), bore(1000.0, 20.0)]),
                vec!["notch moved 12 mm along the beam"],
            ),
        ];
        for (other, want) in cases {
            let described = describe(&reference, &other);
            assert!(!described.mirrored);
            assert_eq!(words(&described), want);
        }
        // The German text has a decimal comma.
        let moved = describe(
            &reference,
            &beam(2000.0, vec![notch(500.0, 40.0), bore(1002.5, 20.0)]),
        );
        assert_eq!(
            moved.items.first().map(|i| i.text.de.as_str()),
            Some("Bohrung 2,5 mm in Längsrichtung verschoben")
        );
        // A width that numbering takes for the same (0.04 mm off, less than 0.1 mm) is no difference.
        let mut wider = beam(2003.0, vec![notch(500.0, 40.0), bore(1000.0, 20.0)]);
        wider.section = Section::Rect {
            width: 100.04,
            height: 200.0,
        };
        assert_eq!(
            words(&describe(&reference, &wider)),
            ["length: 3 mm longer"]
        );
        // The same part says nothing.
        assert!(describe(&reference, &reference.clone()).items.is_empty());
    }

    #[test]
    fn a_part_that_fits_only_in_a_mirror_is_called_mirrored() {
        // An end cut with the unit normal (-0.6, +-0.64, 0.48): 0.36 + 0.4096 + 0.2304 = 1. Turning
        // the beam over turns (x, y, z) into (x, -y, -z), which gives (-0.6, 0.64, -0.48): not the
        // other part. Only flipping Y alone, a mirror, maps one onto the other.
        let slanted = |sign: f64| {
            let normal = DVec3::new(-0.6, sign * 0.64, 0.48);
            Cut::Trim(Plane::new(DVec3::new(0.0, 50.0, 100.0), normal).unwrap())
        };
        let left = beam(2000.0, vec![slanted(1.0)]);
        let right = beam(2000.0, vec![slanted(-1.0)]);
        let described = describe(&left, &right);
        assert!(described.mirrored, "{:?}", words(&described));
        assert_eq!(
            described.items.iter().map(|i| i.kind).collect::<Vec<_>>(),
            ["mirrored"]
        );
    }
}
