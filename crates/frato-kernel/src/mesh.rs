use cad_values::Vec3;
use frato_geom::{DVec3, Mesh};
use solidcore_ops::Body;
use solidcore_tess::{MeshTolerance, plan};

use crate::error::failed;
use crate::shape::bounds;
use crate::{KernelError, Result};

/// How closely a mesh follows curved faces. Flat faces are always exact.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MeshQuality {
    /// For the screen: off by at most a thousandth of the solid's size.
    #[default]
    Display,
    /// For mesh files: off by at most a five-thousandth of the solid's size.
    Export,
}

pub(crate) fn of(body: &Body, quality: MeshQuality) -> Result<Mesh> {
    let size = bounds(body)?.size().length();
    let tolerance = match quality {
        MeshQuality::Display => MeshTolerance::display_of(size),
        MeshQuality::Export => MeshTolerance::export_of(size),
    };
    let (record, _) = body.to_record().map_err(failed("reading the solid"))?;
    let (plan, stats) =
        plan(&record, &tolerance, size).map_err(|error| KernelError::Mesh(error.to_string()))?;
    let (mesh, unevaluated) = plan.evaluate();
    if let Some(face) = stats.unmeshed.iter().chain(&unevaluated).next() {
        return Err(KernelError::Mesh(format!(
            "face {}: {}",
            face.face, face.reason
        )));
    }
    if let Some(edge) = stats.unsampled_edges.first() {
        return Err(KernelError::Mesh(format!("edge {} has no line", edge.edge)));
    }
    Ok(Mesh {
        positions: points(&mesh.positions),
        normals: points(&mesh.normals),
        triangles: mesh.triangles,
        triangle_faces: mesh.tri_face,
        edges: mesh
            .edges
            .iter()
            .zip(&mesh.edge_faces)
            // A seam joins a round face to itself; it is no edge of the part.
            .filter(|(_, faces)| faces.len() > 1)
            .map(|(line, _)| points(line))
            .collect(),
    })
}

fn points(points: &[Vec3]) -> Vec<DVec3> {
    points.iter().map(|p| DVec3::new(p.x, p.y, p.z)).collect()
}
