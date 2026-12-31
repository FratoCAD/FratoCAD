//! The geometry of `frato-kernel` behind the [`Geometry`] trait.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use frato_kernel::{KernelError, MOST_REPAIRED, MeshQuality, Solid as Exact, StepPart, mesh_brep};
use frato_timber::Part;

use frato_geom::{Aabb, Brep, Cut, DVec3, Frame, Mesh, Shape};

use crate::geometry::{
    Evaluated, Geometry, GeometryError, Piece, Shared, Solid, StepHead, StepItem, StepShape,
    StepShapes,
};

/// Builds exact solids with SolidCore. The kernel runs its calls on threads of its own, so the
/// session's workers only wait for it.
#[derive(Debug, Clone, Copy, Default)]
pub struct KernelGeometry;

fn fail(error: &KernelError) -> GeometryError {
    let found = GeometryError::new(error.to_string()).in_german(error.german());
    match error {
        KernelError::Cut { index, .. } => found.at_cut(*index),
        KernelError::NothingLeft { index } => found.at_cut(*index).of_nothing_left(),
        _ => found,
    }
}

fn exact(blank: &Shape, cuts: &[Cut]) -> Result<Evaluated, KernelError> {
    // One call for all cuts: separate cuts one after the other grow quadratically. The solid is
    // not checked here; `check` also fails for parts that only touch themselves.
    let exact = Exact::build(blank, cuts)?;
    let volume = exact.volume()?;
    let mesh = exact.mesh(MeshQuality::Display)?;
    Ok(Evaluated {
        solid: Solid::new(exact),
        volume,
        mesh: Arc::new(mesh),
    })
}

/// A body that is no solid, as far as it can be shown.
fn shown(brep: &Brep, frame: &Frame, flaw: Option<String>) -> Result<Evaluated, GeometryError> {
    let skin = mesh_brep(brep, MeshQuality::Display).map_err(|e| fail(&e))?;
    let (mut mesh, missing) = (skin.mesh, skin.missing.len());
    let lines = mesh.edges.iter_mut().flatten();
    for point in mesh.positions.iter_mut().chain(lines) {
        *point = frame.point_to_world(*point);
    }
    for normal in &mut mesh.normals {
        *normal = frame.vector_to_world(*normal);
    }
    let surface = Evaluated::surface(Arc::new(mesh), flaw);
    Ok(surface.without_faces(missing, brep.faces.len()))
}

impl Geometry for KernelGeometry {
    fn evaluate(&self, part: &Part) -> Result<Evaluated, GeometryError> {
        let cuts: Vec<_> = part.cuts.iter().map(|c| c.cut.clone()).collect();
        match &part.blank {
            Shape::Body { frame, brep } if !brep.is_closed() => shown(brep, frame, None),
            Shape::Body { frame, brep } => match exact(&part.blank, &cuts) {
                Ok(done) => Ok(done),
                Err(error @ (KernelError::Cut { .. } | KernelError::NothingLeft { .. })) => {
                    Err(fail(&error))
                }
                Err(error) => {
                    let done = shown(brep, frame, Some(error.to_string()))?;
                    // One too large to be repaired may be sound, a small one has a real flaw. Cuts are not taken from
                    // what is only shown, so it can only weigh less than this.
                    let found = brep.flat_solid();
                    let found = found.map(|(volume, at)| (volume, frame.point_to_world(at)));
                    Ok(done.enclosing(found, brep.faces.len() > MOST_REPAIRED))
                }
            },
            _ => exact(&part.blank, &cuts).map_err(|e| fail(&e)),
        }
    }

    fn flat_bores(
        &self,
        done: &Evaluated,
        bores: &[(Shape, usize)],
        whole: f64,
    ) -> Result<(Mesh, f64), GeometryError> {
        let flat = foreign(&done.solid)?.with_flat_bores(bores, done.volume, whole);
        flat.map_err(|e| fail(&e))
    }

    fn joined(&self, shapes: &[Shape], cuts: &[Cut]) -> Result<Solid, GeometryError> {
        let join = || {
            let [first, more @ ..] = shapes else {
                return Err(KernelError::Invalid("there is no shape".into()));
            };
            let mut all = Exact::from_shape(first)?;
            for shape in more {
                all = all.joined(&Exact::from_shape(shape)?)?;
            }
            all.cut(cuts)
        };
        join().map(Solid::new).map_err(|e| fail(&e))
    }

    fn step(&self, head: &StepHead<'_>, items: &[StepItem<'_>]) -> Result<String, GeometryError> {
        let mut parts = Vec::with_capacity(items.len());
        for item in items {
            parts.push(StepPart {
                name: item.name,
                number: item.number,
                solid: foreign(item.solid)?,
                frame: item.frame,
                like: item.like,
            });
        }
        let head = frato_kernel::StepHead {
            assembly: head.assembly,
            file_name: head.file_name,
            time: head.time,
            program: concat!("FratoCAD ", env!("CARGO_PKG_VERSION")),
        };
        frato_kernel::to_step(&head, &parts).map_err(|e| fail(&e))
    }

    fn read_step(&self, text: &str) -> Result<StepShapes, GeometryError> {
        let read = frato_kernel::step_shapes(text).map_err(|e| fail(&e))?;
        let shapes = read.shapes.into_iter().map(|shape| StepShape {
            name: shape.name,
            brep: shape.brep,
            places: shape.places,
        });
        Ok(StepShapes {
            shapes: shapes.collect(),
            missing: read.missing,
        })
    }

    fn bounds(&self, solid: &Solid, frame: &Frame) -> Result<Aabb, GeometryError> {
        if *frame == Frame::WORLD {
            return foreign(solid)?.bounds().map_err(|e| fail(&e));
        }
        let placed = foreign(solid)?.placed(frame).map_err(|e| fail(&e))?;
        placed.bounds().map_err(|e| fail(&e))
    }

    fn centroid(&self, solid: &Solid) -> Result<DVec3, GeometryError> {
        foreign(solid)?.centroid().map_err(|e| fail(&e))
    }

    fn corners(&self, solid: &Solid) -> Result<Vec<DVec3>, GeometryError> {
        foreign(solid)?.corners().map_err(|e| fail(&e))
    }

    fn boundary(&self, solid: &Solid) -> Result<Brep, GeometryError> {
        foreign(solid)?.boundary().map_err(|e| fail(&e))
    }

    fn area(&self, solid: &Solid) -> Result<f64, GeometryError> {
        foreign(solid)?.area().map_err(|e| fail(&e))
    }

    fn pieces(&self, solid: &Solid) -> Result<Vec<Piece>, GeometryError> {
        measure_pieces(solid, false)
    }

    fn pieces_if_split(&self, solid: &Solid) -> Result<Vec<Piece>, GeometryError> {
        measure_pieces(solid, true)
    }

    fn common(
        &self,
        first: &Solid,
        second: &Solid,
        second_in_first: &Frame,
    ) -> Result<Option<Shared>, GeometryError> {
        self.common_until(first, second, second_in_first, &AtomicBool::new(false))
    }

    fn common_until(
        &self,
        first: &Solid,
        second: &Solid,
        second_in_first: &Frame,
        stop: &AtomicBool,
    ) -> Result<Option<Shared>, GeometryError> {
        let (first, second) = (foreign(first)?, foreign(second)?);
        let shared = first
            .common_until(second, second_in_first, stop)
            .map_err(|e| fail(&e))?;
        Ok(shared.map(|c| Shared {
            volume: c.volume,
            depth: c.depth,
            bounds: c.bounds,
        }))
    }
}

fn measure_pieces(solid: &Solid, only_split: bool) -> Result<Vec<Piece>, GeometryError> {
    let pieces = foreign(solid)?.pieces().map_err(|e| fail(&e))?;
    // The volume integral over the curved faces of a drilled timber is expensive. The check
    // needs chip sizes and extents only when there are at least two pieces to tell apart.
    if only_split && pieces.len() < 2 {
        return Ok(Vec::new());
    }
    let measured = pieces.iter().map(|piece| {
        Ok(Piece {
            volume: piece.volume()?,
            bounds: piece.bounds()?,
        })
    });
    let measured: Result<_, KernelError> = measured.collect();
    measured.map_err(|e| fail(&e))
}

fn foreign(solid: &Solid) -> Result<&Exact, GeometryError> {
    solid
        .get::<Exact>()
        .ok_or_else(|| GeometryError::new("a surface encloses nothing"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use frato_geom::SharedBrep;
    use frato_geom::brep::{Curve, Edge, EdgeUse, Face, Loop, Piece, Surface};
    use frato_timber::{ElementId, Kind, Section};

    /// So many cubes of 100 in a row, 100 apart.
    fn cubes(count: u32) -> Brep {
        // The corners of the six faces, seen from outside against the clock; bit 0 is X, 1 is Y, 2 is Z.
        const SIDES: [[u32; 4]; 6] = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let mut brep = Brep {
            tolerance: 1e-3,
            ..Brep::default()
        };
        for cube in 0..count {
            let (first, faces) = (8 * cube, 6 * cube);
            let mut known: Vec<[u32; 2]> = Vec::new();
            let edges = brep.edges.len() as u32;
            for corner in 0..8_u32 {
                let bit = |bit: u32| f64::from((corner >> bit) & 1) * 100.0;
                let at = DVec3::new(f64::from(cube) * 200.0 + bit(0), bit(1), bit(2));
                brep.vertices.push(at);
            }
            for side in SIDES {
                let corner = |k: usize| brep.vertices[(first + side[k]) as usize];
                let (x, y) = (corner(1) - corner(0), corner(2) - corner(1));
                let plane = Frame::new(corner(0), x, y).unwrap();
                let mut ring = Vec::new();
                for k in 0..4 {
                    let ends = [side[k], side[(k + 1) % 4]];
                    let there = known.iter().position(|own| *own == [ends[1], ends[0]]);
                    let place = there.unwrap_or(known.len());
                    if there.is_none() {
                        known.push(ends);
                    }
                    ring.push(EdgeUse {
                        edge: edges + place as u32,
                        forward: there.is_none(),
                    });
                }
                brep.faces.push(Face {
                    surface: Surface::Plane(plane),
                    forward: true,
                    loops: vec![Loop::Edges(ring)],
                });
            }
            for [a, b] in known {
                let vertices = [first + a, first + b];
                let [origin, end] = vertices.map(|vertex| brep.vertices[vertex as usize]);
                brep.edges.push(Edge {
                    curve: Curve::Line {
                        origin,
                        direction: end - origin,
                    },
                    range: [0.0, 1.0],
                    vertices,
                });
            }
            brep.pieces.push(Piece {
                shells: vec![(faces..faces + 6).collect()],
            });
        }
        brep
    }

    /// A corner 0.004 off its faces has to be repaired, which 2100 faces are too many for. That corner takes less than
    /// 0.004 times a side of the cube with it, 40 mm3.
    ///
    /// It is the same body inside out. With a single face the wrong way round nobody knows what is inside.
    #[test]
    fn a_body_too_large_for_a_repair_has_the_volume_of_its_boundary() {
        let mut brep = cubes(350);
        brep.vertices[7].x += 0.004;
        let turn = |face: &mut Face| {
            face.forward = false;
            for ring in &mut face.loops {
                let Loop::Edges(ring) = ring else { continue };
                ring.reverse();
                ring.iter_mut().for_each(|used| used.forward ^= true);
            }
        };
        let mut one = brep.clone();
        turn(&mut one.faces[0]);
        assert_eq!(one.flat_solid(), None);
        let mut turned = brep.clone();
        turned.faces.iter_mut().for_each(turn);
        let middle = brep.bounds().map(|around| (around.min + around.max) / 2.0);
        for brep in [&brep, &turned] {
            let (volume, at) = brep.flat_solid().unwrap();
            assert!((volume - 350e6).abs() < 40.0, "{volume}");
            assert!(at.distance(middle.unwrap()) < 0.01, "{at}");
        }
        let part = Part {
            element: ElementId(1),
            // Only the blank counts.
            kind: Kind::Beam {
                section: Section::Round { diameter: 1.0 },
                length: 1.0,
            },
            blank: Shape::Body {
                frame: Frame::WORLD,
                brep: SharedBrep::new(brep).unwrap(),
            },
            extension: (0.0, 0.0),
            cuts: Vec::new(),
            issues: Vec::new(),
        };
        let done = KernelGeometry.evaluate(&part).unwrap();
        assert!(!done.is_solid() && done.is_too_large());
        let volume = done.known_volume().unwrap();
        assert!((volume - 350e6).abs() < 40.0, "{volume}");
    }
}
