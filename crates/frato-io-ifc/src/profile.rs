//! Profiles: the outlines that a file draws solids from.

use std::f64::consts::PI;
use std::sync::Arc;

use frato_geom::{DVec2, DVec3, Frame, Region};

use crate::curve::{Piece, circle_of, flattened, opened};
use crate::geometry::{Ctx, R, Skip, enum_is, items, num, positive};
use crate::p21::{Entity, Value};

/// So far (mm) a flat strip may lie off the round face that it stands for.
pub(crate) const DEVIATION: f64 = 0.05;
/// Lengths that differ by less than this (mm) are the same.
const ALIKE: f64 = 1e-3;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Profile {
    Rect {
        x: f64,
        y: f64,
        frame: Frame,
    },
    Circle {
        radius: f64,
        frame: Frame,
        /// Round holes, given in the coordinates of the profile.
        bores: Vec<(DVec2, f64)>,
    },
    Outline {
        region: Region,
        bores: Vec<(DVec2, f64)>,
        /// Outline and holes as the file has them, if the region has straight lines for arcs.
        round: Option<Arc<Vec<Vec<Piece>>>>,
    },
    /// Several side by side.
    Many(Vec<Profile>),
}

/// The lines of one area.
struct Drawn {
    outer: Vec<Piece>,
    holes: Vec<Vec<Piece>>,
}

/// The corners of an outline, each with the radius that it is rounded with.
type Corners = Vec<(DVec2, f64)>;

/// One flange of an I.
struct Flange {
    width: f64,
    thickness: f64,
    /// The radii at the web and at the end.
    fillet: f64,
    edge: f64,
    /// How much thicker it becomes towards the web, for each millimetre.
    slope: f64,
}

/// Where two lines meet, each given by a point and its direction.
fn meet(p: DVec2, along: DVec2, q: DVec2, across: DVec2) -> DVec2 {
    p + along * ((q - p).perp_dot(across) / along.perp_dot(across))
}

/// Straight lines from corner to corner with an arc at every corner that has a radius. `None` if there
/// is no room for one of them.
fn rounded(corners: &Corners) -> Option<Vec<Piece>> {
    let count = corners.len();
    let at = |place: usize| corners.get(place % count).copied();
    // How far from the corner its arc begins.
    let mut cut = Vec::with_capacity(count);
    let mut arcs = Vec::with_capacity(count);
    for place in 0..count {
        let ((before, _), (corner, radius), (after, _)) =
            (at(place + count - 1)?, at(place)?, at(place + 1)?);
        let (back, on) = ((before - corner).normalize(), (after - corner).normalize());
        let half = back.angle_to(on).abs() / 2.0;
        if radius <= 0.0 || half > PI / 2.0 - 1e-6 {
            cut.push(0.0);
            arcs.push(None);
            continue;
        }
        let reach = radius / half.tan();
        let centre = corner + (back + on).normalize() * (radius / half.sin());
        let from = corner + back * reach;
        let frame = Frame::new(
            centre.extend(0.0),
            (from - centre).extend(0.0),
            (corner - centre).extend(0.0),
        );
        cut.push(reach);
        arcs.push(Some(Piece::arc(frame.ok()?, radius, PI - 2.0 * half)));
    }
    let mut pieces = Vec::with_capacity(count);
    for (place, arc) in arcs.into_iter().enumerate() {
        let ((corner, _), (after, _)) = (at(place)?, at(place + 1)?);
        let taken = cut.get(place)? + cut.get((place + 1) % count)?;
        if !corner.is_finite() || taken > corner.distance(after) + ALIKE {
            return None;
        }
        pieces.push(arc.unwrap_or_else(|| Piece::Straight(vec![corner.extend(0.0)])));
    }
    Some(pieces)
}

fn rectangle(x: f64, y: f64, radius: f64) -> Corners {
    let corner = |a: f64, b: f64| (DVec2::new(x / 2.0 * a, y / 2.0 * b), radius);
    vec![
        corner(-1.0, -1.0),
        corner(1.0, -1.0),
        corner(1.0, 1.0),
        corner(-1.0, 1.0),
    ]
}

impl Flange {
    /// The inside of the flange from its end to the web on the right of it, as distances from the
    /// outer face: the thickness that the file gives is that in the middle.
    fn inside(&self, web: f64) -> [Corner; 2] {
        let free = (self.width - web) / 2.0;
        let more = self.slope * free / 2.0;
        [
            (
                DVec2::new(self.width / 2.0, self.thickness - more),
                self.edge,
            ),
            (DVec2::new(web / 2.0, self.thickness + more), self.fillet),
        ]
    }
}

type Corner = (DVec2, f64);

/// An I with its web along Y, in the middle of its box.
fn i_shape(depth: f64, web: f64, bottom: &Flange, top: &Flange) -> Corners {
    let half = depth / 2.0;
    let low = |(p, r): Corner| (DVec2::new(p.x, p.y - half), r);
    let high = |(p, r): Corner| (DVec2::new(p.x, half - p.y), r);
    let [low_end, low_web] = bottom.inside(web).map(low);
    let [high_end, high_web] = top.inside(web).map(high);
    let right = [
        (DVec2::new(bottom.width / 2.0, -half), 0.0),
        low_end,
        low_web,
        high_web,
        high_end,
        (DVec2::new(top.width / 2.0, half), 0.0),
    ];
    let left = right.iter().rev();
    let left = left.map(|(p, r)| (DVec2::new(-p.x, p.y), *r));
    right.iter().copied().chain(left).collect()
}

impl Ctx<'_> {
    pub fn profile(&self, v: &Value) -> R<Profile> {
        let Value::Ref(id) = v else {
            return Err(Skip::BadValue);
        };
        let key = (*id, self.scale.get().to_bits());
        if let Some(known) = self.profiles.borrow().get(&key) {
            return known.clone();
        }
        let profile = self.new_profile(self.ent(v)?);
        self.profiles.borrow_mut().insert(key, profile.clone());
        profile
    }

    fn new_profile(&self, e: &Entity) -> R<Profile> {
        if !enum_is(e.arg(0), "AREA") {
            return Err(Skip::Profile);
        }
        if e.name == "IFCRECTANGLEPROFILEDEF" {
            return Ok(Profile::Rect {
                x: positive(self.len(e.arg(3))?)?,
                y: positive(self.len(e.arg(4))?)?,
                frame: self.position(e)?,
            });
        }
        let mut left = self.limits.max_points;
        let mut all = Vec::new();
        self.drawn(e, &mut left, 0, &mut all)?;
        let areas = all.into_iter().map(|drawn| self.area(drawn));
        let mut areas = areas.collect::<R<Vec<_>>>()?;
        Ok(match areas.len() {
            0 => return Err(Skip::BadValue),
            1 => match areas.remove(0) {
                // Its axes say which way a round timber lies.
                Profile::Circle { radius, bores, .. } if e.name.starts_with("IFCCIRCLE") => {
                    let frame = self.position(e)?;
                    Profile::Circle {
                        radius,
                        frame,
                        bores,
                    }
                }
                one => one,
            },
            _ => Profile::Many(areas),
        })
    }

    /// Where the middle of a profile lies that is given by its measures.
    fn position(&self, e: &Entity) -> R<Frame> {
        match e.arg(2) {
            Value::Null => Ok(Frame::WORLD),
            place => self.axis(place),
        }
    }

    /// The area between closed lines.
    fn area(&self, drawn: Drawn) -> R<Profile> {
        let (mut bores, mut others) = (Vec::new(), Vec::new());
        for hole in drawn.holes {
            match circle_of(&hole) {
                Some((centre, radius)) => bores.push((centre.truncate(), radius)),
                None => others.push(hole),
            }
        }
        if let Some((centre, radius)) = circle_of(&drawn.outer)
            && others.is_empty()
        {
            let frame = Frame::WORLD.moved(centre.with_z(0.0));
            return Ok(Profile::Circle {
                radius,
                bores,
                frame: frame.map_err(|_| Skip::BadValue)?,
            });
        }
        let (region, is_round) = self.flat_region(&drawn.outer, &others)?;
        let rings = || std::iter::once(drawn.outer).chain(others).collect();
        Ok(Profile::Outline {
            region,
            bores,
            round: is_round.then(|| Arc::new(rings())),
        })
    }

    /// An outline with its holes as polygons, and whether something of it was round. Checking one
    /// compares each of its points with all others, and a small file can name the same outline again
    /// and again.
    fn flat_region(&self, outer: &[Piece], holes: &[Vec<Piece>]) -> R<(Region, bool)> {
        let mut left = self.limits.max_points;
        let mut is_round = false;
        let mut ring = |pieces: &[Piece]| {
            let (mut points, round) = flattened(pieces, DEVIATION, left)?;
            opened(&mut points, round);
            is_round |= round;
            // A hole without points is one of too many as well.
            left = left.saturating_sub(points.len().max(1));
            Ok(points.iter().map(|p| p.truncate()).collect::<Vec<_>>())
        };
        let outer = ring(outer)?;
        let holes = holes.iter().map(|hole| ring(hole));
        let holes = holes.collect::<R<Vec<_>>>()?;
        let count = self.limits.max_points - left;
        self.count_pairs(count, count)?;
        let region = Region::new(outer, holes).map_err(|_| Skip::BadValue)?;
        Ok((region, is_round))
    }

    /// The outline of a bounded half space.
    pub fn region(&self, outline: &Value) -> R<Region> {
        let mut left = self.limits.max_points;
        let outline = self.curve(outline, &mut left, 0)?;
        self.flat_region(&outline, &[]).map(|(region, _)| region)
    }

    /// The outline of a profile and its holes, the round ones too, as lines and arcs.
    pub fn rings(&self, profile: &Profile) -> Option<Vec<Vec<Piece>>> {
        let circle = |(centre, radius): &(DVec2, f64)| {
            let frame = Frame::WORLD.moved(centre.extend(0.0)).ok()?;
            Some(vec![Piece::circle(frame, *radius)])
        };
        let straight = |ring: &[DVec2]| {
            let around = ring.iter().chain(ring.first());
            vec![Piece::Straight(around.map(|p| p.extend(0.0)).collect())]
        };
        let (mut rings, bores) = match profile {
            Profile::Rect { x, y, frame } => {
                let corner = |a: f64, b: f64| frame.point_to_world(DVec3::new(x * a, y * b, 0.0));
                let corners = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)];
                let corners = corners.map(|(a, b)| corner(a, b).truncate());
                (vec![straight(&corners)], &[][..])
            }
            Profile::Circle {
                radius,
                frame,
                bores,
            } => {
                let centre = frame.origin().truncate();
                (vec![circle(&(centre, *radius))?], bores.as_slice())
            }
            Profile::Outline {
                region,
                bores,
                round,
            } => {
                let rings = match round {
                    Some(rings) => rings.as_ref().clone(),
                    None => {
                        let holes = region.holes().iter().map(|hole| straight(hole));
                        std::iter::once(straight(region.outer()))
                            .chain(holes)
                            .collect()
                    }
                };
                (rings, bores.as_slice())
            }
            Profile::Many(_) => return None,
        };
        for bore in bores {
            rings.push(circle(bore)?);
        }
        Some(rings)
    }

    /// A profile with its round holes as polygons, for what only knows straight lines. It lies in the
    /// frame that comes with it.
    pub fn as_region(&self, profile: &Profile) -> R<(Frame, Region)> {
        let circle = |(centre, radius): &(DVec2, f64)| {
            let frame = Frame::WORLD.moved(centre.extend(0.0));
            Ok(vec![Piece::circle(
                frame.map_err(|_| Skip::BadValue)?,
                *radius,
            )])
        };
        let straight = |ring: &[DVec2]| {
            let points = ring.iter().map(|p| p.extend(0.0));
            vec![Piece::Straight(points.collect())]
        };
        let (outer, mut holes, bores) = match profile {
            Profile::Rect { x, y, frame } => {
                let corner = frame.moved((frame.x() * x + frame.y() * y) / -2.0);
                let region = Region::rectangle(*x, *y).map_err(|_| Skip::BadValue)?;
                return Ok((corner.map_err(|_| Skip::BadValue)?, region));
            }
            Profile::Circle {
                radius,
                frame,
                bores,
            } => {
                let centre = frame.origin().truncate();
                (circle(&(centre, *radius))?, Vec::new(), bores)
            }
            Profile::Outline { region, bores, .. } => {
                let holes = region.holes().iter().map(|hole| straight(hole));
                (straight(region.outer()), holes.collect::<Vec<_>>(), bores)
            }
            Profile::Many(_) => return Err(Skip::Profile),
        };
        for bore in bores {
            holes.push(circle(bore)?);
        }
        let (region, _) = self.flat_region(&outer, &holes)?;
        Ok((Frame::WORLD, region))
    }

    /// Adds the areas of a profile, which may be made of others.
    fn drawn(&self, e: &Entity, left: &mut usize, depth: usize, all: &mut Vec<Drawn>) -> R<()> {
        if depth > self.limits.max_nesting {
            return Err(Skip::TooDeep);
        }
        *left = left.checked_sub(1).ok_or(Skip::TooMuch)?;
        match e.name.as_str() {
            "IFCARBITRARYCLOSEDPROFILEDEF" | "IFCARBITRARYPROFILEDEFWITHVOIDS" => {
                let outer = self.curve(e.arg(2), left, 0)?;
                let holes = items(e.arg(3)).iter().map(|hole| self.curve(hole, left, 0));
                let holes = holes.collect::<R<_>>()?;
                all.push(Drawn { outer, holes });
            }
            "IFCCOMPOSITEPROFILEDEF" => {
                for part in items(e.arg(2)) {
                    self.drawn(self.ent(part)?, left, depth + 1, all)?;
                }
            }
            "IFCDERIVEDPROFILEDEF" | "IFCMIRROREDPROFILEDEF" => {
                let first = all.len();
                self.drawn(self.ent(e.arg(2))?, left, depth + 1, all)?;
                let (x, y, to) = if e.name == "IFCMIRROREDPROFILEDEF" {
                    (DVec3::NEG_X, DVec3::Y, DVec3::ZERO)
                } else {
                    self.operator2(e.arg(3))?
                };
                let see = |pieces: Vec<Piece>| {
                    let seen = pieces.into_iter().map(|piece| piece.seen_through(x, y, to));
                    seen.collect::<R<Vec<_>>>()
                };
                for drawn in all.split_off(first) {
                    let holes = drawn.holes.into_iter().map(see);
                    let holes = holes.collect::<R<_>>()?;
                    let outer = see(drawn.outer)?;
                    all.push(Drawn { outer, holes });
                }
            }
            _ => {
                let frame = self.position(e)?;
                let place = |pieces: Vec<Piece>| {
                    let seen = pieces.into_iter().map(|piece| {
                        piece.seen_through(frame.x(), frame.y(), frame.origin().with_z(0.0))
                    });
                    seen.collect::<R<Vec<_>>>()
                };
                let mut rings = self.measured(e)?.into_iter().map(place);
                let outer = rings.next().ok_or(Skip::Profile)??;
                let holes = rings.collect::<R<_>>()?;
                all.push(Drawn { outer, holes });
            }
        }
        Ok(())
    }

    /// Where X and Y go and the origin.
    fn operator2(&self, v: &Value) -> R<(DVec3, DVec3, DVec3)> {
        let e = self.ent_named(v, "IFCCARTESIANTRANSFORMATIONOPERATOR2D")?;
        let scale = match e.arg(3) {
            Value::Null => 1.0,
            scale => positive(num(scale)?)?,
        };
        let (x, y) = (self.direction(e.arg(0))?, self.direction(e.arg(1))?);
        let square = |v: DVec3| DVec3::new(-v.y, v.x, 0.0);
        let (x, y) = match (x.map(|x| x.with_z(0.0)), y.map(|y| y.with_z(0.0))) {
            (Some(x), Some(y)) if square(x).dot(y) < 0.0 => (x, -square(x)),
            (Some(x), _) => (x, square(x)),
            (None, Some(y)) => (-square(y), y),
            (None, None) => (DVec3::X, DVec3::Y),
        };
        let unit = |v: DVec3| v.try_normalize().ok_or(Skip::BadValue);
        Ok((
            unit(x)? * scale,
            unit(y)? * scale,
            self.point(e.arg(2))?.with_z(0.0),
        ))
    }

    /// The outline and the holes of a profile that is given by its measures. Its box has its middle at
    /// the origin.
    fn measured(&self, e: &Entity) -> R<Vec<Vec<Piece>>> {
        let long = |at: usize| positive(self.len(e.arg(at))?);
        // A radius that is not given is none.
        let radius = |at: usize| match e.arg(at) {
            Value::Null => Ok(0.0),
            radius => self.len(radius).map(|radius| radius.max(0.0)),
        };
        let slope = |at: usize| match e.arg(at) {
            Value::Null => Ok(0.0),
            angle => {
                let slope = (num(angle)? * self.angle).tan();
                if (0.0..1.0).contains(&slope) {
                    Ok(slope)
                } else {
                    Err(Skip::BadValue)
                }
            }
        };
        let point = DVec2::new;
        let sharp = |x: f64, y: f64| (point(x, y), 0.0);
        let round = |radius: f64| vec![Piece::circle(Frame::WORLD, radius)];
        let rings: Vec<Corners> = match e.name.as_str() {
            "IFCRECTANGLEPROFILEDEF" => vec![rectangle(long(3)?, long(4)?, 0.0)],
            "IFCROUNDEDRECTANGLEPROFILEDEF" => {
                vec![rectangle(long(3)?, long(4)?, radius(5)?)]
            }
            "IFCRECTANGLEHOLLOWPROFILEDEF" => {
                let (x, y, wall) = (long(3)?, long(4)?, long(5)?);
                let (inner_x, inner_y) = (positive(x - 2.0 * wall)?, positive(y - 2.0 * wall)?);
                vec![
                    rectangle(x, y, radius(7)?),
                    rectangle(inner_x, inner_y, radius(6)?),
                ]
            }
            "IFCCIRCLEPROFILEDEF" => return Ok(vec![round(long(3)?)]),
            "IFCCIRCLEHOLLOWPROFILEDEF" => {
                let (radius, wall) = (long(3)?, long(4)?);
                return Ok(vec![round(radius), round(positive(radius - wall)?)]);
            }
            "IFCELLIPSEPROFILEDEF" => {
                return Ok(vec![vec![Piece::ellipse([long(3)?, long(4)?])]]);
            }
            "IFCTRAPEZIUMPROFILEDEF" => {
                let (bottom, top, y) = (long(3)?, long(4)?, long(5)? / 2.0);
                // The top begins this far to the right of where the bottom begins.
                let start = self.len(e.arg(6))? - bottom / 2.0;
                vec![vec![
                    sharp(-bottom / 2.0, -y),
                    sharp(bottom / 2.0, -y),
                    sharp(start + top, y),
                    sharp(start, y),
                ]]
            }
            "IFCISHAPEPROFILEDEF" => {
                let flange = Flange {
                    width: long(3)?,
                    thickness: long(6)?,
                    fillet: radius(7)?,
                    edge: radius(8)?,
                    slope: slope(9)?,
                };
                vec![i_shape(long(4)?, long(5)?, &flange, &flange)]
            }
            "IFCASYMMETRICISHAPEPROFILEDEF" => {
                // The first edition ends with the centre of gravity where the later one goes on.
                let is_long = e.args.len() > 12;
                let more = |at: usize| if is_long { radius(at) } else { Ok(0.0) };
                let steep = |at: usize| if is_long { slope(at) } else { Ok(0.0) };
                let bottom = Flange {
                    width: long(3)?,
                    thickness: long(6)?,
                    fillet: radius(7)?,
                    edge: more(11)?,
                    slope: steep(12)?,
                };
                let top = Flange {
                    width: long(8)?,
                    thickness: match e.arg(9) {
                        Value::Null => bottom.thickness,
                        _ => long(9)?,
                    },
                    fillet: radius(10)?,
                    edge: more(13)?,
                    slope: steep(14)?,
                };
                vec![i_shape(long(4)?, long(5)?, &bottom, &top)]
            }
            "IFCUSHAPEPROFILEDEF" => {
                let (y, x) = (long(3)? / 2.0, long(4)? / 2.0);
                let (web, flange) = (long(5)?, long(6)?);
                let (fillet, edge) = (radius(7)?, radius(8)?);
                let more = slope(9)? * (2.0 * x - web) / 2.0;
                vec![vec![
                    sharp(-x, -y),
                    sharp(x, -y),
                    (point(x, flange - more - y), edge),
                    (point(web - x, flange + more - y), fillet),
                    (point(web - x, y - flange - more), fillet),
                    (point(x, y - flange + more), edge),
                    sharp(x, y),
                    sharp(-x, y),
                ]]
            }
            "IFCLSHAPEPROFILEDEF" => {
                let depth = long(3)?;
                let width = match e.arg(4) {
                    Value::Null => depth,
                    _ => long(4)?,
                };
                let (x, y, wall) = (width / 2.0, depth / 2.0, long(5)?);
                let (fillet, edge, slope) = (radius(6)?, radius(7)?, slope(8)?);
                // The inner faces, each through its middle.
                let (flat, flat_way) = (point(wall / 2.0, wall - y), point(-1.0, slope));
                let (steep, steep_way) = (point(wall - x, wall / 2.0), point(slope, -1.0));
                let on = |at: f64| meet(flat, flat_way, point(at, 0.0), DVec2::Y);
                let up = |at: f64| meet(steep, steep_way, point(0.0, at), DVec2::X);
                vec![vec![
                    sharp(-x, -y),
                    sharp(x, -y),
                    (on(x), edge),
                    (meet(flat, flat_way, steep, steep_way), fillet),
                    (up(y), edge),
                    sharp(-x, y),
                ]]
            }
            "IFCTSHAPEPROFILEDEF" => {
                let (y, x) = (long(3)? / 2.0, long(4)? / 2.0);
                let (web, flange) = (long(5)? / 2.0, long(6)?);
                let (fillet, flange_edge, web_edge) = (radius(7)?, radius(8)?, radius(9)?);
                // The right side of the web and the underside of the flange, each through its middle.
                let (side, side_way) = (point(web, -flange / 2.0), point(slope(10)?, 1.0));
                let (under, under_way) =
                    (point((x + web) / 2.0, y - flange), point(1.0, slope(11)?));
                let right = [
                    (meet(side, side_way, point(0.0, -y), DVec2::X), web_edge),
                    (meet(side, side_way, under, under_way), fillet),
                    (meet(under, under_way, point(x, 0.0), DVec2::Y), flange_edge),
                    sharp(x, y),
                ];
                let left = right.iter().rev().map(|(p, r)| (point(-p.x, p.y), *r));
                vec![right.iter().copied().chain(left).collect()]
            }
            "IFCZSHAPEPROFILEDEF" => {
                let (y, width) = (long(3)? / 2.0, long(4)?);
                let (web, flange) = (long(5)? / 2.0, long(6)?);
                let (fillet, edge) = (radius(7)?, radius(8)?);
                // The lower flange runs to the right and the upper one to the left.
                let half = [
                    sharp(-web, -y),
                    sharp(width - web, -y),
                    (point(width - web, flange - y), edge),
                    (point(web, flange - y), fillet),
                ];
                let other = half.map(|(p, r)| (-p, r));
                vec![half.into_iter().chain(other).collect()]
            }
            "IFCCSHAPEPROFILEDEF" => {
                let (y, x) = (long(3)? / 2.0, long(4)? / 2.0);
                let (wall, girth, inner) = (long(5)?, long(6)?, radius(7)?);
                let outer = if inner > 0.0 { inner + wall } else { 0.0 };
                let low = [
                    (point(-x, -y), outer),
                    (point(x, -y), outer),
                    sharp(x, girth - y),
                    sharp(x - wall, girth - y),
                    (point(x - wall, wall - y), inner),
                    (point(wall - x, wall - y), inner),
                ];
                let high = low.iter().rev().map(|(p, r)| (point(p.x, -p.y), *r));
                vec![low.iter().copied().chain(high).collect()]
            }
            _ => return Err(Skip::Profile),
        };
        let pieces = rings.iter().map(|ring| rounded(ring).ok_or(Skip::BadValue));
        pieces.collect()
    }
}
