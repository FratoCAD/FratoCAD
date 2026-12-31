//! Bodies drawn along a line: a section with straight and round stretches that keeps its shape over a length.

use std::f64::consts::{PI, TAU};

use glam::{DVec2, DVec3};

use crate::brep::{Curve, Edge, EdgeUse, Face, Loop, Piece, Surface};
use crate::{Brep, Frame, GeomError, POINT_TOLERANCE, Result, positive};

/// One stretch of a [`Ring`]; the next one begins where it ends.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stretch {
    from: DVec2,
    /// The centre of a round one, and by which angle it turns: against the clock above 0, up to half a turn.
    arc: Option<(DVec2, f64)>,
}

/// A closed line in the plane of a section, without a check whether it crosses itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Ring(Vec<Stretch>);

impl Ring {
    /// Straight from corner to corner, each rounded by its own radius; 0 leaves it sharp.
    pub fn rounded(corners: &[(DVec2, f64)]) -> Result<Self> {
        let count = corners.len();
        if count < 3 {
            return Err(GeomError::BadBody("a section needs three corners"));
        }
        let before = corners.iter().cycle().skip(count - 1);
        let after = corners.iter().cycle().skip(1);
        let mut ring = Vec::with_capacity(2 * count);
        // How much of the way to the next corner is left by both roundings.
        let mut taken = Vec::with_capacity(count);
        for (((corner, radius), (before, _)), (after, _)) in corners.iter().zip(before).zip(after) {
            let way = |to: &DVec2| (*to - *corner).try_normalize();
            let (Some(back), Some(on)) = (way(before), way(after)) else {
                return Err(GeomError::BadBody("two corners of a section are the same"));
            };
            if *radius <= 0.0 {
                let (from, arc) = (*corner, None);
                ring.push(Stretch { from, arc });
                taken.push((corner.distance(*after), 0.0));
                continue;
            }
            // Half the angle between the two sides.
            let half = back.angle_to(on).abs() / 2.0;
            let reach = radius / half.tan();
            let Some(middle) = (back + on).try_normalize().filter(|_| reach.is_finite()) else {
                return Err(GeomError::BadBody("a corner of a section is none"));
            };
            let turn = (PI - 2.0 * half) * if back.perp_dot(on) < 0.0 { 1.0 } else { -1.0 };
            ring.push(Stretch {
                from: *corner + back * reach,
                arc: Some((*corner + middle * (radius / half.sin()), turn)),
            });
            ring.push(Stretch {
                from: *corner + on * reach,
                arc: None,
            });
            taken.push((corner.distance(*after), reach));
        }
        let next = taken.iter().cycle().skip(1);
        let fits = taken.iter().zip(next).all(|((long, reach), (_, other))| {
            let left = long - reach - other;
            left > POINT_TOLERANCE
        });
        if fits {
            Ok(Self(ring))
        } else {
            Err(GeomError::BadBody(
                "a section is too narrow for its roundings",
            ))
        }
    }

    /// A circle, against the clock.
    pub fn circle(centre: DVec2, radius: f64) -> Result<Self> {
        let radius = positive(radius, "radius")?;
        // Two halves: a face needs an edge at each side.
        let half = |from: DVec2| Stretch {
            from: centre + from * radius,
            arc: Some((centre, PI)),
        };
        Ok(Self(vec![half(DVec2::X), half(DVec2::NEG_X)]))
    }

    /// The same line run through the other way.
    fn turned(&self) -> Self {
        let next = self.0.iter().cycle().skip(1);
        let turned = self.0.iter().zip(next).map(|(stretch, next)| Stretch {
            from: next.from,
            arc: stretch.arc.map(|(centre, turn)| (centre, -turn)),
        });
        let mut turned: Vec<Stretch> = turned.collect();
        turned.reverse();
        Self(turned)
    }

    /// The area it encloses: above 0 if it runs against the clock.
    pub fn area(&self) -> f64 {
        let next = self.0.iter().cycle().skip(1);
        let twice = self.0.iter().zip(next).map(|(stretch, next)| {
            // The slice of the disk between the arc and its chord.
            let slice = stretch.arc.map_or(0.0, |(centre, turn)| {
                centre.distance_squared(stretch.from) * (turn - turn.sin())
            });
            stretch.from.perp_dot(next.from) + slice
        });
        twice.sum::<f64>() / 2.0
    }
}

impl Brep {
    /// The body of a section over a length along X. The section lies in the plane of Y and Z: the outline first, then
    /// the hollows, which have to lie inside it.
    pub fn drawn(rings: &[Ring], length: f64) -> Result<Self> {
        let length = positive(length, "length")?;
        let mut maker = Maker::default();
        let mut ends = [Vec::new(), Vec::new()];
        for (place, ring) in rings.iter().enumerate() {
            // The material lies to the left of every line.
            let is_outline = place == 0;
            let turned = ((ring.area() > 0.0) != is_outline).then(|| ring.turned());
            let ring = turned.as_ref().unwrap_or(ring);
            let low = maker.ring(ring, 0.0)?;
            let high = maker.ring(ring, length)?;
            maker.walls(ring, (&low, &high))?;
            let [start, end] = &mut ends;
            let back = low.edges.iter().rev();
            start.push(
                back.map(|used| EdgeUse {
                    forward: !used.forward,
                    ..*used
                })
                .collect(),
            );
            end.push(high.edges);
        }
        let [start, end] = ends;
        let at_start = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::Y)?;
        maker.face(Surface::Plane(at_start), true, start);
        maker.face(Surface::Plane(plane(length)?), true, end);
        let faces = u32::try_from(maker.0.faces.len());
        let faces =
            faces.map_err(|_| GeomError::BadBody("it has too many faces, edges or points"))?;
        maker.0.pieces.push(Piece {
            shells: vec![(0..faces).collect()],
        });
        maker.0.tolerance = 1e-6;
        maker.0.check()?;
        Ok(maker.0)
    }
}

/// The plane of the section at a place along the length: its own X is Y, its own Y is Z.
fn plane(along: f64) -> Result<Frame> {
    Frame::new(DVec3::X * along, DVec3::Y, DVec3::Z)
}

fn in_room(along: f64, at: DVec2) -> DVec3 {
    DVec3::new(along, at.x, at.y)
}

/// A ring at one end of the body.
struct Drawn {
    edges: Vec<EdgeUse>,
    corners: Vec<u32>,
}

/// Puts the body together.
#[derive(Default)]
struct Maker(Brep);

impl Maker {
    fn vertex(&mut self, at: DVec3) -> u32 {
        self.0.vertices.push(at);
        self.0.vertices.len() as u32 - 1
    }

    fn edge(&mut self, curve: Curve, range: [f64; 2], vertices: [u32; 2]) -> u32 {
        self.0.edges.push(Edge {
            curve,
            range,
            vertices,
        });
        self.0.edges.len() as u32 - 1
    }

    fn line(&mut self, (a, from): (u32, DVec3), (b, to): (u32, DVec3)) -> Result<u32> {
        let direction = (to - from).try_normalize();
        let direction = direction.ok_or(GeomError::BadBody("two of its points are the same"))?;
        let origin = from;
        let line = Curve::Line { origin, direction };
        Ok(self.edge(line, [0.0, from.distance(to)], [a, b]))
    }

    fn face(&mut self, surface: Surface, forward: bool, loops: Vec<Vec<EdgeUse>>) {
        self.0.faces.push(Face {
            surface,
            forward,
            loops: loops.into_iter().map(Loop::Edges).collect(),
        });
    }

    fn ring(&mut self, ring: &Ring, along: f64) -> Result<Drawn> {
        let points = ring.0.iter().map(|stretch| in_room(along, stretch.from));
        let corners: Vec<(u32, DVec3)> = points.map(|at| (self.vertex(at), at)).collect();
        let next = corners.iter().cycle().skip(1);
        let mut edges = Vec::with_capacity(corners.len());
        for ((stretch, from), to) in ring.0.iter().zip(&corners).zip(next) {
            edges.push(match stretch.arc {
                None => EdgeUse {
                    edge: self.line(*from, *to)?,
                    forward: true,
                },
                Some((centre, turn)) => {
                    let out = stretch.from - centre;
                    let first = out.to_angle();
                    let forward = turn > 0.0;
                    let first = if forward { first } else { first + turn };
                    let low = first.rem_euclid(TAU);
                    let circle = Curve::Circle {
                        frame: Frame::new(in_room(along, centre), DVec3::Y, DVec3::Z)?,
                        radius: out.length(),
                    };
                    let (from, to) = (from.0, to.0);
                    let ends = if forward { [from, to] } else { [to, from] };
                    EdgeUse {
                        edge: self.edge(circle, [low, low + turn.abs()], ends),
                        forward,
                    }
                }
            });
        }
        Ok(Drawn {
            edges,
            corners: corners.into_iter().map(|(vertex, _)| vertex).collect(),
        })
    }

    /// The faces that a ring leaves behind on its way from one end to the other.
    fn walls(&mut self, ring: &Ring, (low, high): (&Drawn, &Drawn)) -> Result<()> {
        let mut sides = Vec::with_capacity(low.corners.len());
        for (a, b) in low.corners.iter().zip(&high.corners) {
            let at = |vertex: &u32| {
                let place = usize::try_from(*vertex).ok();
                let at = place.and_then(|place| self.0.vertices.get(place));
                at.copied().unwrap_or_default()
            };
            let (from, to) = ((*a, at(a)), (*b, at(b)));
            sides.push(self.line(from, to)?);
        }
        let following = sides.iter().cycle().skip(1);
        let edges = low.edges.iter().zip(&high.edges);
        let edges = edges.zip(sides.iter().zip(following));
        let next = ring.0.iter().cycle().skip(1);
        for ((stretch, next), ((below, above), (side, following))) in
            ring.0.iter().zip(next).zip(edges)
        {
            let (surface, forward) = match stretch.arc {
                None => {
                    let from = in_room(0.0, stretch.from);
                    let way = in_room(0.0, next.from) - from;
                    (Surface::Plane(Frame::new(from, way, DVec3::X)?), true)
                }
                Some((centre, turn)) => {
                    let frame = Frame::new(in_room(0.0, centre), DVec3::Y, DVec3::Z)?;
                    let radius = centre.distance(stretch.from);
                    (Surface::Cylinder { frame, radius }, turn > 0.0)
                }
            };
            let used = |edge: u32, forward: bool| EdgeUse { edge, forward };
            let outline = vec![
                *below,
                used(*following, true),
                used(above.edge, !above.forward),
                used(*side, false),
            ];
            self.face(surface, forward, vec![outline]);
        }
        Ok(())
    }
}
