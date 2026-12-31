//! What two parts share lies in the box of either. So of a purlin with a hundred notches only the stretch counts that a
//! rafter reaches, and all rafters in equal notches have the same answer, wherever along the purlin they lie.

use frato_geom::{Aabb, Cut, DVec3, Frame, Shape};

use crate::checks::Info;
use crate::engine::Key;

/// So far, in mm, a stretch reaches past the neighbour: its ends touch nothing of it.
const PAST: f64 = 10.0;
/// A cut that stays so far away, in mm, takes nothing from a stretch.
const AWAY: f64 = 1.0;
/// Lengths are compared in steps of this, in mm. Far above what the last bits of a long drawing add.
const STEP: f64 = 1e-8;
/// The same for the numbers of a direction. The end of a timber of 10 m lies off by less than a [`STEP`].
const TURN: f64 = 1e-13;

/// A pair as its two parts see each other.
pub(crate) type View = (Stretch, Stretch, Vec<i64>);

/// A view, where in the first part it begins, and by how much, in mm3, the common volume of two pairs that have the
/// same view can differ at most.
///
/// The view is rounded, so its equality proves nothing by itself. Between two such pairs no point of a blank or a tool
/// moves further than `off`. While the shapes go from the one pair to the other, a face sweeps over no more than its
/// area times `off`, and the common body changes only where a face sweeps. It lies in the stretch, a box, and a plane cuts no
/// more out of a box than half of its surface; a round side, being convex, no more than all of it. So the volume differs by
/// at most the sum over all faces of half that surface, times `off`.
///
/// `off`: each number is wrong by one step at most between the two, so the origin of a frame moves by sqrt(3) steps, and
/// so do the sizes and the place of the second part. A frame whose two axes are off by sqrt(3) turns each, and the third by
/// twice that, moves a point at the distance r by sqrt(6) sqrt(3) r = 4.3 r turns, once for the tool and once for the place.
pub(crate) struct Seen {
    pub view: View,
    pub from: DVec3,
    pub margin: f64,
}

/// What of a part its neighbour can reach.
#[derive(PartialEq, Eq, Hash)]
pub(crate) enum Stretch {
    /// Blank and cuts as numbers, seen from the start of the stretch.
    Of(Vec<Vec<i64>>),
    Whole(Key),
}

/// A stretch with what [`Seen`] needs of it.
struct Reached {
    stretch: Stretch,
    from: DVec3,
    /// How many faces it can have, and half of the surface of its box in mm2. `None` for a whole part.
    faces: Option<(usize, f64)>,
    /// So far, in mm, a point of it lies from where it begins, and from the origin of a tool.
    far: f64,
    far_tool: f64,
}

/// How the parts see each other. `None` if none of them is a block. `window` is the box of a part in its frame,
/// `second_in_first` the frame of the second in that of the first.
pub(crate) fn view(
    first: (&Info, &Aabb),
    second: (&Info, &Aabb),
    second_in_first: &Frame,
) -> Option<Seen> {
    let first_in_second = second.0.frame.relative(&first.0.frame).ok()?;
    let one = stretch(first, second_in_first, second.1);
    let other = stretch(second, &first_in_second, first.1);
    // It is the same whether the second part is a little off its place or the first. And both have to lie in the smaller
    // of the two stretches with what they share.
    let (placing, half) = match (one.faces, other.faces) {
        (Some((a, one)), Some((b, other))) => (a.min(b), one.min(other)),
        (a, b) => a.or(b)?,
    };
    let count = |faces: Option<(usize, f64)>| faces.map_or(0, |(count, _)| count);
    let faces = (count(one.faces) + count(other.faces) + placing) as f64 * half;
    let far = one.far_tool.max(other.far_tool).max(other.far);
    let margin = faces * (6.0 * STEP + 10.0 * TURN * far);
    let place = Frame::new(
        second_in_first.point_to_world(other.from),
        second_in_first.x(),
        second_in_first.y(),
    )
    .ok()?;
    Some(Seen {
        view: (one.stretch, other.stretch, placed(&place, one.from)),
        from: one.from,
        margin,
    })
}

/// The stretch of a part that a box in the frame `place` meets, and where it begins.
fn stretch((info, own): (&Info, &Aabb), place: &Frame, window: &Aabb) -> Reached {
    let part = &info.part;
    let cuts = part.cuts.iter().map(|cut| &cut.cut);
    near(&part.blank, cuts, place, window).unwrap_or_else(|| Reached {
        stretch: Stretch::Whole(info.key.clone()),
        from: DVec3::ZERO,
        faces: None,
        far: own.min.abs().max(own.max.abs()).length(),
        far_tool: 0.0,
    })
}

fn near<'a>(
    blank: &Shape,
    cuts: impl Iterator<Item = &'a Cut>,
    place: &Frame,
    window: &Aabb,
) -> Option<Reached> {
    let Shape::Block { frame, size } = blank else {
        return None;
    };
    let seen = Aabb::around(
        corners(window).map(|corner| frame.point_to_local(place.point_to_world(corner))),
    )?;
    let along = [DVec3::X, DVec3::Y, DVec3::Z]
        .into_iter()
        .max_by(|a, b| size.dot(*a).total_cmp(&size.dot(*b)))?;
    let from = (seen.min.dot(along) - PAST).max(0.0);
    let to = (seen.max.dot(along) + PAST).min(size.dot(along));
    if from >= to {
        return None;
    }
    let own = Aabb {
        min: along * from,
        max: *size + along * (to - size.dot(along)),
    };
    let from = frame.vector_to_world(own.min);
    let size = own.size();
    let far = frame.origin().length() + size.length();
    let mut far_tool = far + (frame.origin() - from).length();
    let mut numbers = Vec::new();
    // The six of the blank, then those of the tools, a round side for two.
    let mut faces = 6;
    for cut in cuts.filter(|cut| reaches(cut, frame, &own)) {
        numbers.push(cut_numbers(cut, from)?);
        faces += match cut {
            Cut::Trim(_) => 1,
            Cut::Remove(Shape::Block { .. }) => 6,
            Cut::Remove(Shape::Cylinder { .. }) => 4,
            Cut::Remove(Shape::Prism { region, .. }) => {
                let holes = region.holes().iter().map(Vec::len).sum::<usize>();
                region.outer().len() + holes + 2
            }
            Cut::Remove(Shape::Body { .. }) => return None,
        };
        if let Cut::Remove(shape) = cut {
            far_tool = far_tool.max(far + (shape.frame().origin() - from).length());
        }
    }
    // What the cuts leave does not depend on their order.
    numbers.sort_unstable();
    let mut whole = placed(frame, DVec3::ZERO);
    whole.extend(lengths(size));
    numbers.push(whole);
    let half = size.x * size.y + size.y * size.z + size.z * size.x;
    Some(Reached {
        stretch: Stretch::Of(numbers),
        from,
        faces: Some((faces, half)),
        far,
        far_tool,
    })
}

/// Whether a cut may take something from the box `own`, which is given in `frame`. In doubt it does.
fn reaches(cut: &Cut, frame: &Frame, own: &Aabb) -> bool {
    let shape = match cut {
        Cut::Remove(shape) => shape,
        Cut::Trim(plane) => {
            return corners(own)
                .any(|corner| plane.signed_distance(frame.point_to_world(corner)) > -AWAY);
        }
    };
    let around = match shape {
        Shape::Block { size, .. } => Some(Aabb {
            min: DVec3::ZERO,
            max: *size,
        }),
        Shape::Prism { region, height, .. } => {
            let outline = region.outer().iter();
            Aabb::around(outline.flat_map(|c| [c.extend(0.0), c.extend(*height)]))
        }
        Shape::Cylinder { radius, height, .. } => Some(Aabb {
            min: DVec3::new(-radius, -radius, 0.0),
            max: DVec3::new(*radius, *radius, *height),
        }),
        Shape::Body { .. } => None,
    };
    let Some(around) = around else { return true };
    let seen =
        corners(&around).map(|corner| frame.point_to_local(shape.frame().point_to_world(corner)));
    Aabb::around(seen).is_none_or(|seen| {
        let shared = own.max.min(seen.max) - own.min.max(seen.min);
        shared.min_element() > -AWAY
    })
}

/// A cut in numbers, seen from the point `from`. `None` for the bodies of other programs.
fn cut_numbers(cut: &Cut, from: DVec3) -> Option<Vec<i64>> {
    let shape = match cut {
        Cut::Remove(shape) => shape,
        Cut::Trim(plane) => {
            // The point of the plane that is nearest: any other gives the same plane.
            let normal = plane.normal();
            let mut numbers = vec![0, length(-plane.signed_distance(from))];
            numbers.extend(directions(normal));
            return Some(numbers);
        }
    };
    let (kind, sizes) = match shape {
        Shape::Block { size, .. } => (1, lengths(*size).to_vec()),
        Shape::Cylinder { radius, height, .. } => (2, vec![length(*radius), length(*height)]),
        Shape::Prism { region, height, .. } => {
            let mut sizes = vec![length(*height)];
            for ring in
                std::iter::once(region.outer()).chain(region.holes().iter().map(Vec::as_slice))
            {
                sizes.push(i64::try_from(ring.len()).ok()?);
                sizes.extend(ring.iter().flat_map(|c| [length(c.x), length(c.y)]));
            }
            (3, sizes)
        }
        Shape::Body { .. } => return None,
    };
    let mut numbers = vec![kind];
    numbers.extend(placed(shape.frame(), from));
    numbers.extend(sizes);
    Some(numbers)
}

/// A frame seen from the point `from`.
fn placed(frame: &Frame, from: DVec3) -> Vec<i64> {
    let mut numbers = lengths(frame.origin() - from).to_vec();
    numbers.extend(directions(frame.x()));
    numbers.extend(directions(frame.y()));
    numbers
}

fn length(value: f64) -> i64 {
    (value / STEP).round() as i64
}

fn lengths(value: DVec3) -> [i64; 3] {
    value.to_array().map(length)
}

fn directions(value: DVec3) -> [i64; 3] {
    value.to_array().map(|v| (v / TURN).round() as i64)
}

fn corners(around: &Aabb) -> impl Iterator<Item = DVec3> {
    let Aabb { min, max } = *around;
    [min.x, max.x].into_iter().flat_map(move |x| {
        let across = [min.y, max.y].into_iter();
        across.flat_map(move |y| [min.z, max.z].map(|z| DVec3::new(x, y, z)))
    })
}
