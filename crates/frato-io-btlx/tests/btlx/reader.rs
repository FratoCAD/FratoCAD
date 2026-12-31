//! A reader of our own for the file we write: it turns every processing back into cutting shapes
//! from the meaning that `docs/specs/btlx.md` gives it, and builds the solid. It shares no code
//! with the writer; the coordinate tables of the six sides are written out again here.

use std::collections::BTreeMap;
use std::f64::consts::FRAC_PI_2;

use frato_geom::{Convex, Cut, DVec2, DVec3, Frame, Plane, Region, Shape, SharedBrep};
use frato_kernel::Solid;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

#[derive(Debug, Default, Clone)]
pub struct El {
    pub name: String,
    pub attrs: BTreeMap<String, String>,
    pub text: String,
    pub kids: Vec<El>,
}

fn element(e: &BytesStart) -> El {
    let qname = e.name();
    let name = std::str::from_utf8(qname.as_ref()).expect("UTF-8");
    let mut el = El {
        name: name.to_owned(),
        ..El::default()
    };
    for a in e.attributes() {
        let a = a.unwrap();
        let key = std::str::from_utf8(a.key.as_ref()).expect("UTF-8");
        el.attrs.insert(
            key.to_owned(),
            a.normalized_value(XmlVersion::Explicit1_0)
                .unwrap()
                .into_owned(),
        );
    }
    el
}

pub fn parse(xml: &str) -> El {
    let mut reader = Reader::from_str(xml);
    let mut stack = vec![El::default()];
    loop {
        match reader.read_event().unwrap() {
            Event::Start(e) => stack.push(element(&e)),
            Event::Empty(e) => {
                let el = element(&e);
                stack.last_mut().unwrap().kids.push(el);
            }
            Event::End(_) => {
                let el = stack.pop().unwrap();
                stack.last_mut().unwrap().kids.push(el);
            }
            Event::Text(t) => {
                let text = std::str::from_utf8(t.as_ref()).expect("UTF-8");
                stack.last_mut().unwrap().text.push_str(text);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    assert_eq!(stack.len(), 1, "unbalanced tags");
    stack.pop().unwrap().kids.pop().unwrap()
}

impl El {
    pub fn kid(&self, name: &str) -> &El {
        self.opt(name)
            .unwrap_or_else(|| panic!("{} has no {name}", self.name))
    }

    pub fn opt(&self, name: &str) -> Option<&El> {
        self.kids.iter().find(|k| k.name == name)
    }

    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a El> {
        self.kids.iter().filter(move |k| k.name == name)
    }

    pub fn a(&self, key: &str) -> &str {
        self.attrs
            .get(key)
            .unwrap_or_else(|| panic!("{} has no attribute {key}", self.name))
    }

    pub fn af(&self, key: &str) -> f64 {
        self.a(key).parse().unwrap()
    }

    pub fn t(&self, name: &str) -> &str {
        self.kid(name).text.trim()
    }

    pub fn f(&self, name: &str) -> f64 {
        self.t(name).parse().unwrap()
    }

    pub fn yes(&self, name: &str) -> bool {
        match self.t(name) {
            "yes" => true,
            "no" => false,
            other => panic!("{name} is {other}"),
        }
    }
}

/// A reference side: origin, X, Y and the normal out of the material, in part coordinates.
pub struct Side {
    o: DVec3,
    x: DVec3,
    y: DVec3,
    z: DVec3,
}

impl Side {
    pub fn new(id: u32, l: f64, h: f64, w: f64) -> Self {
        let (o, x, y) = match id {
            1 => ([0.0, 0.0, 0.0], DVec3::X, DVec3::Z),
            2 => ([0.0, h, 0.0], DVec3::X, DVec3::NEG_Y),
            3 => ([0.0, h, w], DVec3::X, DVec3::NEG_Z),
            4 => ([0.0, 0.0, w], DVec3::X, DVec3::Y),
            5 => ([0.0, 0.0, 0.0], DVec3::Z, DVec3::Y),
            6 => ([l, h, 0.0], DVec3::Z, DVec3::NEG_Y),
            _ => panic!("side {id}"),
        };
        Self {
            o: DVec3::from(o),
            x,
            y,
            z: x.cross(y),
        }
    }

    fn point(&self, p: DVec3) -> DVec3 {
        self.o + self.dir(p)
    }

    fn dir(&self, v: DVec3) -> DVec3 {
        self.x * v.x + self.y * v.y + self.z * v.z
    }

    /// A frame given by its origin and two axes in the coordinates of the side.
    fn frame(&self, origin: DVec3, x: DVec3, y: DVec3) -> Frame {
        Frame::new(self.point(origin), self.dir(x), self.dir(y)).unwrap()
    }

    /// A box with sides along the given axes (in side coordinates), `z` being their cross product.
    fn block(&self, origin: DVec3, x: DVec3, y: DVec3, size: DVec3) -> Cut {
        Cut::Remove(Shape::block(self.frame(origin, x, y), size).unwrap())
    }
}

const BIG: f64 = 1.0e4;
/// How far a tool sticks out of the wood where the cut is open.
const OUT: f64 = 20.0;

/// The normal of what a `JackRafterCut` takes away, in the coordinates of its side.
fn side_dir(angle: f64, inclination: f64, end: bool) -> DVec3 {
    let (h, v) = if end {
        (FRAC_PI_2 - angle, FRAC_PI_2 - inclination)
    } else {
        (angle - FRAC_PI_2, inclination - FRAC_PI_2)
    };
    let n = DVec3::new(h.cos() * v.cos(), h.sin() * v.cos(), -v.sin());
    if end { n } else { -n }
}

/// Turned about a unit axis, counter-clockwise seen against it.
fn turned(v: DVec3, axis: DVec3, angle: f64) -> DVec3 {
    let (s, c) = angle.sin_cos();
    v * c + axis.cross(v) * s + axis * axis.dot(v) * (1.0 - c)
}

impl Side {
    /// An outline in the plane of `x` and `y`, drawn out along `x` cross `y`.
    fn drawn(&self, origin: DVec3, x: DVec3, y: DVec3, outline: &[(f64, f64)], by: f64) -> Cut {
        let outline = outline.iter().map(|c| DVec2::new(c.0, c.1)).collect();
        let region = Region::new(outline, Vec::new()).unwrap();
        Cut::Remove(Shape::prism(self.frame(origin, x, y), region, by).unwrap())
    }

    /// Everything on the sides of both planes that their normals point to. The planes go through
    /// `at`. If a `width` is given, it ends that far along the first plane.
    fn between(&self, n1: DVec3, n2: DVec3, at: DVec3, width: Option<f64>) -> Cut {
        let line = n1.cross(n2).normalize();
        let along_1 = (n2 - n1 * n1.dot(n2)).normalize();
        let along_2 = (n1 - n2 * n1.dot(n2)).normalize();
        let line = if along_1.cross(along_2).dot(line) < 0.0 {
            -line
        } else {
            line
        };
        let y = line.cross(along_1);
        let far = (along_2.dot(along_1) * BIG, along_2.dot(y) * BIG);
        let run = width.unwrap_or(BIG);
        let outline = [(0.0, 0.0), (run, 0.0), (run + far.0, far.1), far];
        self.drawn(at - line * BIG, along_1, y, &outline, 2.0 * BIG)
    }
}

/// The outline of a tenon or a mortise from a corner on, its edges round in the eight strokes that a radius of 10 has.
fn rounded((length, width): (f64, f64), radius: f64) -> Vec<(f64, f64)> {
    let centres = [
        (length - radius, width - radius),
        (radius, width - radius),
        (radius, radius),
        (length - radius, radius),
    ];
    let strokes = (0..4).flat_map(|quarter| (0..=8).map(move |at| (quarter, at)));
    strokes
        .map(|(quarter, at)| {
            let angle = FRAC_PI_2 * (quarter as f64 + f64::from(at) / 8.0);
            let (x, y): (f64, f64) = centres[quarter];
            (x + radius * angle.cos(), y + radius * angle.sin())
        })
        .collect()
}

/// The radius of the edges of a tenon or a mortise, if they are round.
fn radius_of(p: &El) -> Option<f64> {
    match p.t("Shape") {
        "square" => None,
        "radius" => Some(p.f("ShapeRadius")),
        other => panic!("Shape {other}"),
    }
}

/// The cuts one processing stands for, in part coordinates.
pub fn cuts_of(p: &El, l: f64, h: f64, w: f64) -> Vec<Cut> {
    let id: u32 = p.a("ReferencePlaneID").parse().unwrap();
    let s = Side::new(id, l, h, w);
    // The size of the part square to the side and across it.
    let (thick, wide) = match id {
        1 | 3 => (h, w),
        2 | 4 => (w, h),
        _ => (l, h),
    };
    let rad = |name: &str| p.f(name).to_radians();
    let end = || match p.t("Orientation") {
        "end" => true,
        "start" => false,
        other => panic!("Orientation {other}"),
    };
    match p.name.as_str() {
        "JackRafterCut" => {
            let n = side_dir(rad("Angle"), rad("Inclination"), end());
            let point = DVec3::new(p.f("StartX"), p.f("StartY"), -p.f("StartDepth"));
            vec![Cut::Trim(Plane::new(s.point(point), s.dir(n)).unwrap())]
        }
        "LongitudinalCut" => {
            assert!(["StartLimited", "EndLimited", "DepthLimited"].map(|n| p.yes(n)) == [false; 3]);
            let (sin, cos) = rad("Inclination").sin_cos();
            // The saw is not to touch what stays.
            let saw = if sin > 0.0 { "right" } else { "left" };
            assert_eq!(p.a("ToolPosition"), saw);
            let point = DVec3::new(p.f("StartX"), p.f("StartY"), 0.0);
            let normal = s.dir(DVec3::new(0.0, -sin, cos));
            vec![Cut::Trim(Plane::new(s.point(point), normal).unwrap())]
        }
        "DoubleCut" => {
            assert!(p.f("Angle1") < p.f("Angle2"), "a notch and not a point");
            let n1 = side_dir(rad("Angle1"), rad("Inclination1"), end());
            let n2 = side_dir(rad("Angle2"), rad("Inclination2"), end());
            let point = DVec3::new(p.f("StartX"), p.f("StartY"), 0.0);
            vec![s.between(n1, n2, point, None)]
        }
        "Drilling" => {
            let (a, i) = (rad("Angle"), rad("Inclination"));
            let u = DVec3::new(-a.cos() * i.cos(), a.sin() * i.cos(), -i.sin());
            let entry = DVec3::new(p.f("StartX"), p.f("StartY"), 0.0);
            // It comes from outside and goes out again, a slanting one with its whole round. No longer than it must be: long
            // tools cost the kernel accuracy, and of two that cross it may take away the wood where they meet twice.
            let back = 10.0 + p.f("Diameter") / 2.0 * (i.cos() / i.sin()).abs();
            let deep = if p.yes("DepthLimited") {
                p.f("Depth") / i.sin()
            } else {
                DVec3::new(l, h, w).length() + back
            };
            let axis = s.dir(u);
            let across = if axis.x.abs() < 0.9 {
                DVec3::X
            } else {
                DVec3::Y
            };
            let x = axis.cross(across).normalize();
            let y = axis.cross(x);
            let frame = Frame::new(s.point(entry - u * back), x, y).unwrap();
            vec![Cut::Remove(
                Shape::cylinder(frame, p.f("Diameter") / 2.0, back + deep).unwrap(),
            )]
        }
        "Lap" => {
            assert_eq!(p.f("Slope"), 0.0);
            assert!(p.yes("LeadAngleParallel") && p.yes("LeadInclinationParallel"));
            let limits = p.kid("MachiningLimits");
            assert_eq!(limits.a("FaceLimitedTop"), "no");
            // Where front and back are open, it runs out of the wood there.
            let is_wall = |name: &str| limits.a(name) == "yes";
            let walls = ["FaceLimitedFront", "FaceLimitedBack"].map(is_wall);
            let ((sin_a, cos_a), (sin_i, cos_i)) =
                (rad("Angle").sin_cos(), rad("Inclination").sin_cos());
            assert!(walls == [false; 2] || cos_a.abs() < 1e-9, "oblique walls");
            // By the sketches on p. 31 and 32: the line of the start face on the side is `Angle` away from the edge where it
            // runs along the wood that stays, and `Inclination` is the angle between that wood's side and the face.
            let wood = if end() { DVec3::X } else { DVec3::NEG_X };
            let line = wood * cos_a + DVec3::Y * sin_a;
            let away = DVec3::Y * cos_a - wood * sin_a;
            let down = -away * cos_i - DVec3::Z * sin_i;
            // The floor has a right angle with the start face at one end of `Length` and with the second one at the other.
            // `Depth` is drawn square to the side.
            let floor = away * sin_i - DVec3::Z * cos_i;
            let on_side = DVec3::new(p.f("StartX"), p.f("StartY"), 0.0);
            let corner = on_side + down * (p.f("Depth") / sin_i);
            let length = p.f("Length");
            let outline = [(0.0, 0.0), (length, 0.0), (length, BIG), (0.0, BIG)];
            let [from, to] = [0.0, p.f("Width")].map(|y| y / sin_a);
            let (from, to) = (
                if walls[0] { from } else { from - BIG },
                if walls[1] { to } else { to + BIG },
            );
            let start = if floor.cross(-down).dot(line) > 0.0 {
                from
            } else {
                to
            };
            vec![s.drawn(corner + line * start, floor, -down, &outline, to - from)]
        }
        "Mortise" => {
            assert_eq!((p.f("Inclination"), p.f("StartDepth")), (90.0, 0.0));
            assert!(p.f("Slope") >= 90.0, "wood above the mouth");
            let a = rad("Angle");
            let (e_l, e_w) = (
                DVec3::new(a.cos(), a.sin(), 0.0),
                DVec3::new(-a.sin(), a.cos(), 0.0),
            );
            let turn = FRAC_PI_2 - rad("Slope");
            let (e_l, up) = (turned(e_l, e_w, turn), turned(DVec3::Z, e_w, turn));
            let (length, width, depth) = (p.f("Length"), p.f("Width"), p.f("Depth"));
            let start = DVec3::new(p.f("StartX"), p.f("StartY"), 0.0);
            if let Some(radius) = radius_of(p) {
                let ground = start - e_w * (width / 2.0) - up * depth;
                let mut outline = rounded((length, width), radius);
                // Where the ends are half round, two edges meet in one point.
                let mut before = outline[outline.len() - 1];
                outline.retain(|at| {
                    let last = std::mem::replace(&mut before, *at);
                    (at.0 - last.0).hypot(at.1 - last.1) > 1e-6
                });
                return vec![s.drawn(ground, e_l, e_w, &outline, depth + OUT)];
            }
            vec![s.block(
                start - e_w * (width / 2.0) - up * depth,
                e_l,
                e_w,
                DVec3::new(length, width, depth + OUT),
            )]
        }
        "Tenon" => {
            assert_eq!(p.f("Rotation"), 90.0);
            let (length, width, height) = (p.f("Length"), p.f("Width"), p.f("Height"));
            let top = DVec3::new(p.f("StartX"), p.f("StartY"), -p.f("StartDepth"));
            // Straight down the shoulder.
            let normal = side_dir(rad("Angle"), rad("Inclination"), end());
            let down = (DVec3::NEG_Z + normal * normal.z).normalize();
            let across = normal.cross(down);
            // Everything behind the shoulder that is not inside the tenon's box. The axes of the
            // box are (down, across, normal), a right-handed set.
            let slab = |d: (f64, f64), a: (f64, f64), n: (f64, f64)| {
                s.block(
                    top + down * d.0 + across * a.0 + normal * n.0,
                    down,
                    across,
                    DVec3::new(d.1 - d.0, a.1 - a.0, n.1 - n.0),
                )
            };
            let half = width / 2.0;
            let edges = radius_of(p).into_iter().flat_map(|radius| {
                let outline = rounded((length, width), radius);
                let corners = [(length, width), (0.0, width), (0.0, 0.0), (length, 0.0)];
                let origin = top - across * half;
                let edges = outline.chunks(9).zip(corners).map(|(strokes, corner)| {
                    let outline = [strokes, &[corner]].concat();
                    s.drawn(origin, down, across, &outline, BIG)
                });
                edges.collect::<Vec<_>>()
            });
            let mut cuts: Vec<Cut> = edges.collect();
            cuts.extend([
                slab((-BIG, BIG), (-BIG, BIG), (height, BIG)),
                slab((-BIG, BIG), (-BIG, -half), (0.0, BIG)),
                slab((-BIG, BIG), (half, BIG), (0.0, BIG)),
                slab((-BIG, 0.0), (-BIG, BIG), (0.0, BIG)),
                slab((length, BIG), (-BIG, BIG), (0.0, BIG)),
            ]);
            cuts
        }
        "BirdsMouth" => {
            let limited = [
                "HeightCounterPartLimited",
                "FaceLimitedFront",
                "FaceLimitedBack",
            ];
            assert!(!limited.into_iter().any(|name| p.yes(name)));
            assert!(p.yes("LeadAngleParallel") && p.yes("LeadInclinationParallel"));
            let a = rad("Angle");
            let (from, width) = (p.f("StartY"), p.f("Width"));
            let cos = if end() { a.cos() } else { -a.cos() };
            let run = cos / a.sin();
            let valley = DVec3::new(run * width, width, p.f("StartDepth") - p.f("Depth"));
            // From here both inclinations count: level, square to the valley.
            let zero = DVec3::new(1.0, -run, 0.0).normalize() * if end() { -1.0 } else { 1.0 };
            let up = zero.cross(valley).normalize();
            let up = if up.z < 0.0 { -up } else { up };
            let (i1, i2) = (rad("Inclination1"), rad("Inclination2"));
            assert!(i1 < i2);
            let n1 = up * i1.cos() - zero * i1.sin();
            let n2 = zero * i2.sin() - up * i2.cos();
            let start = DVec3::new(p.f("StartX"), from, -p.f("StartDepth"));
            let limited = p.yes("WidthCounterPartLimited");
            let width = limited.then(|| p.f("WidthCounterPart"));
            vec![s.between(n1, n2, start, width)]
        }
        "Pocket" => {
            assert_eq!(p.f("InternalAngle"), 90.0);
            assert_eq!(p.kid("MachiningLimits").a("FaceLimitedTop"), "no");
            let z = DVec3::Z;
            let (x1, y1) = (
                turned(DVec3::X, z, rad("Angle")),
                turned(DVec3::Y, z, rad("Angle")),
            );
            let (x, z2) = (
                turned(x1, y1, rad("Inclination")),
                turned(z, y1, rad("Inclination")),
            );
            let (y, z) = (turned(y1, x, rad("Slope")), turned(z2, x, rad("Slope")));
            let corner = DVec3::new(p.f("StartX"), p.f("StartY"), -p.f("StartDepth"));
            let (length, width) = (p.f("Length"), p.f("Width"));
            let far = corner + x * length + y * width;
            // The floor and the walls, each with the way into the pocket.
            let mut faces = vec![(corner, z)];
            for (at, inward, tilt) in [
                (corner, x, "TiltStartSide"),
                (far, -x, "TiltEndSide"),
                (corner, y, "TiltRefSide"),
                (far, -y, "TiltOppSide"),
            ] {
                let (sin, cos) = rad(tilt).sin_cos();
                faces.push((at, inward * sin - z * cos));
            }
            let size = DVec3::new(l, h, w);
            let around = Convex::block(DVec3::splat(-OUT), size + DVec3::splat(OUT)).unwrap();
            let gone = faces.into_iter().fold(around, |left, (at, inward)| {
                let face = Plane::new(s.point(at), s.dir(inward)).unwrap();
                left.in_front(&face).unwrap()
            });
            vec![Cut::Remove(Shape::Body {
                frame: Frame::WORLD,
                brep: SharedBrep::new(gone.brep().unwrap()).unwrap(),
            })]
        }
        "SimpleScarf" => {
            let out = if end() { DVec3::X } else { DVec3::NEG_X };
            let (length, near, far) = (p.f("Length"), p.f("DepthRefSide"), p.f("DepthOppSide"));
            let outline = [
                (0.0, OUT),
                (0.0, -near),
                (-length, far - thick),
                (-length, -thick - OUT),
                (BIG, -thick - OUT),
                (BIG, OUT),
            ];
            let across = out.cross(DVec3::Z);
            let tip = DVec3::new(p.f("StartX"), 0.0, 0.0);
            vec![s.drawn(tip - across * BIG, out, DVec3::Z, &outline, 2.0 * BIG)]
        }
        "StepJointNotch" => {
            assert!(!p.yes("Mortise"));
            // The strut leans back over the start of the notch.
            let lean = std::f64::consts::PI - rad("StrutInclination");
            assert!(lean < FRAC_PI_2);
            let along = if end() { DVec3::NEG_X } else { DVec3::X };
            let (heel, step) = (p.f("HeelDepth"), p.f("StepDepth"));
            let front = p.f("StrutHeight") / lean.sin();
            let heel_end = heel / lean.tan() + heel * lean.tan();
            let heel_tooth = [0.0, heel / lean.tan(), heel_end];
            let step_tooth = |back: f64| [back, front - step * (lean / 2.0).tan(), front];
            let teeth = match p.t("StepShape") {
                "step" => vec![(step_tooth(0.0), step)],
                "heel" => vec![(heel_tooth, heel)],
                "double" => vec![(heel_tooth, heel), (step_tooth(heel_end), step)],
                other => panic!("StepShape {other}"),
            };
            let (from, to) = if p.yes("NotchLimited") {
                (p.f("StartY"), p.f("StartY") + p.f("NotchWidth"))
            } else {
                (-OUT, wide + OUT)
            };
            let across = along.cross(DVec3::Z);
            let start = if across.y > 0.0 { from } else { to };
            teeth
                .into_iter()
                .map(|([back, bottom, front], depth)| {
                    // Both faces run on out of the wood.
                    let past = |x: f64| (bottom + (x - bottom) * (1.0 + OUT / depth), OUT);
                    let outline = [(bottom, -depth), past(front), past(back)];
                    let origin = DVec3::new(p.f("StartX"), start, 0.0);
                    s.drawn(origin, along, DVec3::Z, &outline, to - from)
                })
                .collect()
        }
        other => panic!("the reader does not know {other}"),
    }
}

fn contour(el: &El) -> Vec<DVec2> {
    let point = |e: &El| DVec2::new(e.af("X"), e.af("Y"));
    let mut points = vec![point(el.kid("StartPoint"))];
    points.extend(el.all("Line").map(|l| point(l.kid("EndPoint"))));
    if points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    points
}

/// Every solid the part stands for, one for each transformation, placed in the world, with the
/// element ids from the user attribute.
pub fn solids(part: &El) -> Vec<(String, Solid)> {
    let (l, w, h) = (part.af("Length"), part.af("Width"), part.af("Height"));
    let blank = match part.opt("Outlines") {
        Some(outlines) => {
            let outline = outlines.kid("Outline");
            assert_eq!(outline.a("ReferencePlaneID"), "3");
            let holes: Vec<Vec<DVec2>> = outline
                .opt("Apertures")
                .map(|a| {
                    a.all("Aperture")
                        .map(|e| contour(e.kid("Contour")))
                        .collect()
                })
                .unwrap_or_default();
            let region = Region::new(contour(outline.kid("Contour")), holes).unwrap();
            // From side 1 up to side 3, on which it is drawn.
            let below = Frame::new(DVec3::Z * w, DVec3::X, DVec3::NEG_Z).unwrap();
            Shape::prism(below, region, h).unwrap()
        }
        None => Shape::block(Frame::WORLD, DVec3::new(l, h, w)).unwrap(),
    };
    let mut cuts = Vec::new();
    if let Some(processings) = part.opt("Processings") {
        for p in &processings.kids {
            cuts.extend(cuts_of(p, l, h, w));
        }
    }
    let local = Solid::build(&blank, &cuts).unwrap();
    let ids: Vec<String> = part
        .kid("UserAttributes")
        .all("UserAttribute")
        .find(|u| u.a("Name") == "FratoCAD.Elements")
        .unwrap()
        .a("Value")
        .split(',')
        .map(str::to_owned)
        .collect();
    let transformations: Vec<&El> = part.kid("Transformations").all("Transformation").collect();
    assert_eq!(transformations.len(), ids.len());
    assert_eq!(part.a("Count").parse::<usize>().unwrap(), ids.len());
    let vector = |e: &El| DVec3::new(e.af("X"), e.af("Y"), e.af("Z"));
    ids.into_iter()
        .zip(transformations)
        .map(|(id, t)| {
            let position = t.kid("Position");
            let frame = Frame::new(
                vector(position.kid("ReferencePoint")),
                vector(position.kid("XVector")),
                vector(position.kid("YVector")),
            )
            .unwrap();
            (id, local.placed(&frame).unwrap())
        })
        .collect()
}
