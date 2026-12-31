//! Whether bolts and steel reach beyond the timber. The state of a plan says so, because plans once had their sizes with
//! them. It must be the same without the meshes, so all comes from the blanks here.

use frato_geom::{DVec2, DVec3, Plane};

use super::input::{Dimensions, PlanInput, PlanPart, PlanView};
use super::picture::range;
use crate::row::{Blank, Feature};
use crate::sheet::Language;
use crate::view::ONE_VALUE;
use crate::words::number;

/// The faces of a part in the world, each with its corners in their order.
type Faces = Vec<Vec<DVec3>>;

/// Whether a size of the plan would be another one if bolts and steel counted. Alone they are measured themselves.
pub(super) fn stands_out(input: &PlanInput) -> bool {
    let has = |is_hardware| {
        let mut parts = input.parts.iter();
        parts.any(|part| part.is_hardware() == is_hardware)
    };
    if !(has(true) && has(false)) {
        return false;
    }
    let parts = input.parts.iter().map(|part| (part, faces(part)));
    let parts: Vec<(&PlanPart, Faces)> = parts.collect();
    // The sizes in the title block, and then those of the views.
    let own = parts.iter().filter(|(part, _)| !part.around);
    let own = own.map(|(part, faces)| (part.is_hardware(), faces));
    let axes = input.axes.unwrap_or(DVec3::AXES);
    if !input.without_list && is_wider(own, &axes) {
        return true;
    }
    let measured = input.views.iter();
    let mut measured = measured.filter(|view| view.dimensions != Dimensions::None);
    measured.any(|view| {
        let Some(viewer) = view.direction.viewer() else {
            return false;
        };
        let left = parts.iter().filter_map(|(part, faces)| {
            let is_shown = !view.without.contains(&part.id);
            Some((
                part.is_hardware(),
                left_of(faces, view).filter(|_| is_shown)?,
            ))
        });
        let left: Vec<(bool, Faces)> = left.collect();
        let left = left
            .iter()
            .map(|(is_hardware, faces)| (*is_hardware, faces));
        is_wider(left, &[viewer.right, viewer.up])
    })
}

/// Whether the title block prints another size than along the axes of the world, where older versions measured it.
pub(super) fn size_is_new(input: &PlanInput) -> bool {
    let is_new = input.measured_anew && !input.without_list;
    let Some(axes) = input.axes.filter(|_| is_new) else {
        return false;
    };
    let own = || input.parts.iter().filter(|part| !part.around);
    let has_timber = own().any(|part| !part.is_hardware());
    let own = own().filter(|part| !has_timber || !part.is_hardware());
    let corners: Vec<DVec3> = own.flat_map(faces).flatten().collect();
    let printed = |axes: [DVec3; 3]| {
        axes.map(|way| {
            let (low, high) = range(corners.iter().map(|corner| corner.dot(way)));
            number(high - low, 1, Language::English)
        })
    };
    printed(axes) != printed(DVec3::AXES)
}

/// Whether the hardware, which is marked with true, goes beyond all else in one of these directions.
fn is_wider<'a>(parts: impl Iterator<Item = (bool, &'a Faces)>, ways: &[DVec3]) -> bool {
    const NOTHING: (f64, f64) = (f64::MAX, f64::MIN);
    let mut spans = vec![[NOTHING; 2]; ways.len()];
    for (is_hardware, faces) in parts {
        for (way, [timber, hardware]) in ways.iter().zip(&mut spans) {
            let span = if is_hardware { hardware } else { timber };
            for at in faces.iter().flatten().map(|corner| corner.dot(*way)) {
                *span = (span.0.min(at), span.1.max(at));
            }
        }
    }
    spans.into_iter().any(|[timber, hardware]| {
        let is_there = timber.0 <= timber.1 && hardware.0 <= hardware.1;
        is_there && (timber.0 - hardware.0).max(hardware.1 - timber.1) > ONE_VALUE
    })
}

/// The faces of the blank without what planes cut off it.
fn faces(part: &PlanPart) -> Faces {
    let (outline, low, high) = match &part.blank {
        Blank::Panel { outline, thickness } => (outline.outer().to_vec(), 0.0, *thickness),
        blank => {
            let (min, max) = (blank.bounds().min, blank.bounds().max);
            let outline = [
                DVec2::new(min.x, min.y),
                DVec2::new(max.x, min.y),
                DVec2::new(max.x, max.y),
                DVec2::new(min.x, max.y),
            ];
            (outline.to_vec(), min.z, max.z)
        }
    };
    let level = |at: f64| {
        outline
            .iter()
            .map(move |corner| corner.extend(at))
            .collect()
    };
    let mut faces: Faces = vec![level(low), level(high)];
    let next = outline.iter().cycle().skip(1);
    faces.extend(
        outline
            .iter()
            .zip(next)
            .map(|(a, b)| vec![a.extend(low), b.extend(low), b.extend(high), a.extend(high)]),
    );
    for feature in &part.features {
        if let Feature::EndCut(plane) | Feature::Trim(plane) = feature {
            faces = behind(&faces, plane);
        }
    }
    for corner in faces.iter_mut().flatten() {
        *corner = part.frame.point_to_world(*corner);
    }
    faces
}

/// What of a part a view shows, if anything.
fn left_of(faces: &Faces, view: &PlanView) -> Option<Faces> {
    let mut left = faces.clone();
    if let Some(cut) = &view.cut {
        let behind = left
            .iter()
            .flatten()
            .map(|corner| -height(&cut.plane, *corner));
        let start = behind.fold(f64::MAX, f64::min);
        if cut.depth.is_some_and(|depth| start > depth) {
            return None;
        }
    }
    let planes = view.cut.iter().map(|cut| &cut.plane).chain(&view.bounds);
    for plane in planes {
        left = behind(&left, plane);
    }
    (!left.is_empty()).then_some(left)
}

/// How far a place lies before a plane.
fn height(plane: &Plane, at: DVec3) -> f64 {
    (at - plane.origin()).dot(plane.normal())
}

/// What of these faces lies behind a plane.
fn behind(faces: &Faces, plane: &Plane) -> Faces {
    let left = faces.iter().map(|face| {
        let next = face.iter().cycle().skip(1);
        let mut left = Vec::with_capacity(face.len() + 1);
        for (from, to) in face.iter().zip(next) {
            let [a, b] = [from, to].map(|at| height(plane, *at));
            if a <= 0.0 {
                left.push(*from);
            }
            if (a < 0.0 && b > 0.0) || (a > 0.0 && b < 0.0) {
                left.push(from.lerp(*to, a / (a - b)));
            }
        }
        left
    });
    left.filter(|face| !face.is_empty()).collect()
}
