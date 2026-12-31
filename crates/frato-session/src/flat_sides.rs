//! Round timbers and bores for files that hold flat faces only. The picture on the screen follows a round face with
//! thousands of small triangles. Here the round is a prism of many sides before anything is cut, so that every side stays
//! one flat face, however the part is cut. Its corners lie on the circle: a reader finds the exact diameter of a bore.
//! Only the seat of a round timber has its sides on the circle and its corners outside, or the timber would not fit in.

use std::borrow::Cow;
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

use frato_geom::{Cut, DVec2, Mesh, Region, Shape};
use frato_timber::{JointParams, Model, Part};

use crate::geometry::{Evaluated, Geometry};

/// So far, in mm, may a side lie inside the round face.
const MOST_OFF: f64 = 0.2;
/// By so much of itself may the volume differ.
const MOST_VOLUME: f64 = 0.001;
/// The least sides of a round timber: a circle of n corners lacks (2 pi / n)^2 / 6 of its area, with 84 of them 0.00093.
const TIMBER: usize = 84;
/// The least sides of a bore, which is a small share of its part.
const BORE: usize = 32;
/// More sides than this help nobody.
const MOST: usize = 336;

/// The sides of a circle, a multiple of four so that it keeps its width and its height.
fn sides(radius: f64, least: usize) -> usize {
    let half = (1.0 - MOST_OFF / radius).max(0.0).acos();
    let wanted = (PI / half).ceil().min(MOST as f64) as usize;
    wanted.max(least).min(MOST).next_multiple_of(4)
}

/// Which cuts of a part are seats for other timbers.
pub(crate) fn seats(model: &Model, part: &Part) -> Vec<bool> {
    let joints = part.cuts.iter().map(|cut| model.joint(cut.joint));
    let is_seat =
        joints.map(|joint| matches!(joint.map(|own| &own.params), Some(JointParams::Notch(_))));
    is_seat.collect()
}

/// The same shape with flat sides, if it is round. The sides of a seat touch the circle, also where it is widest and
/// highest.
fn flat(shape: &Shape, least: usize, is_seat: bool) -> Option<Shape> {
    let Shape::Cylinder {
        frame,
        radius,
        height,
    } = shape
    else {
        return None;
    };
    let sides = sides(*radius, least);
    let half = PI / sides as f64;
    let (turn, reach) = if is_seat {
        (half, radius / half.cos())
    } else {
        (0.0, *radius)
    };
    let corner = |k: usize| DVec2::from_angle(turn + TAU * k as f64 / sides as f64) * reach;
    let region = Region::new((0..sides).map(corner).collect(), Vec::new()).ok()?;
    Shape::prism(*frame, region, *height).ok()
}

/// The part with a prism for every cylinder; `None` if it has none. `more`: so many times the least sides.
fn flattened(part: &Part, seats: &[bool], more: usize) -> Option<Part> {
    let blank = flat(&part.blank, TIMBER * more, false);
    let mut is_round = blank.is_some();
    let mut part = Cow::Borrowed(part);
    if let Some(blank) = blank {
        part.to_mut().blank = blank;
    }
    for at in 0..part.cuts.len() {
        let bore = match part.cuts.get(at).map(|cut| &cut.cut) {
            Some(Cut::Remove(shape)) => flat(
                shape,
                BORE * more,
                seats.get(at).copied().unwrap_or_default(),
            ),
            _ => None,
        };
        let Some(bore) = bore else { continue };
        if let Some(cut) = part.to_mut().cuts.get_mut(at) {
            cut.cut = Cut::Remove(bore);
            is_round = true;
        }
    }
    is_round.then(|| part.into_owned())
}

/// The bores of a part and how many sides each gets, if nothing else of it is round.
fn bores(part: &Part, seats: &[bool], more: usize) -> Option<Vec<(Shape, usize)>> {
    if matches!(part.blank, Shape::Cylinder { .. }) {
        return None;
    }
    let mut bores = Vec::new();
    for (at, cut) in part.cuts.iter().enumerate() {
        if let Cut::Remove(shape @ Shape::Cylinder { radius, .. }) = &cut.cut {
            if seats.get(at).copied().unwrap_or_default() {
                return None;
            }
            bores.push((shape.clone(), sides(*radius, BORE * more)));
        }
    }
    (!bores.is_empty()).then_some(bores)
}

/// The part with flat sides, and its volume. A whole bore is a round face between two flat ones, and there the flat sides
/// only take its place, if `whole`, the volume without any bore, says that nothing is missing. What is cut into in any other way is built anew, which takes the kernel a hundred times longer.
fn flat_mesh(
    geometry: &dyn Geometry,
    part: &Part,
    seats: &[bool],
    done: &Evaluated,
    whole: Option<f64>,
    more: usize,
) -> Option<(Arc<Mesh>, f64)> {
    let quick = whole.zip(bores(part, seats, more));
    let quick = quick.map(|(whole, bores)| geometry.flat_bores(done, &bores, whole));
    if let Some(Ok((mesh, volume))) = quick {
        return Some((Arc::new(mesh), volume));
    }
    let flat = geometry.evaluate(&flattened(part, seats, more)?).ok()?;
    Some((flat.mesh, flat.volume))
}

/// The volume of a part without its bores, if it has some and nothing else of it is round.
fn without_bores(geometry: &dyn Geometry, part: &Part, seats: &[bool]) -> Option<f64> {
    bores(part, seats, 1)?;
    let mut part = part.clone();
    part.cuts
        .retain(|cut| !matches!(cut.cut, Cut::Remove(Shape::Cylinder { .. })));
    Some(geometry.evaluate(&part).ok()?.volume)
}

/// What a file with flat faces gets of a part: that of the screen, unless something of it is round. `seats` are those of
/// [`seats`].
pub(crate) fn mesh_of(
    geometry: &dyn Geometry,
    part: &Part,
    seats: &[bool],
    done: &Evaluated,
) -> Arc<Mesh> {
    let mut best = Arc::clone(&done.mesh);
    let whole = without_bores(geometry, part, seats);
    for more in [1, 2, 4] {
        // What cannot be built this way is written as it is seen.
        let Some((mesh, volume)) = flat_mesh(geometry, part, seats, done, whole, more) else {
            break;
        };
        best = mesh;
        if (volume - done.volume).abs() <= MOST_VOLUME * done.volume {
            break;
        }
    }
    best
}
