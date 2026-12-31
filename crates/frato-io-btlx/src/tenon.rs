//! A tenon on the end of a beam: `Tenon`.
//!
//! The processing trims the part at the shoulder plane through `(StartX, StartY, StartDepth)` of
//! its reference side (the same plane as `JackRafterCut` with the same `Angle` and `Inclination`)
//! and leaves a box standing square on that plane. The point is the middle of the box's top edge,
//! the edge nearest to the reference side; `Length` runs from there down into the depth, `Width`
//! is centred across it, `Height` is how far the box stands off the shoulder. `Rotation` turns
//! the box about the shoulder's normal; 90 degrees is no turn.
//!
//! A tenon of ours that is square to its host is just that, on an oblique shoulder too. One that runs
//! along its beam is a `Tenon` only where the shoulder is square to the beam: then `Angle`, `Inclination`
//! and `Rotation` are all 90 degrees. On an oblique shoulder, as a brace has it, a BTLx tenon would stick out in another
//! direction; there the wood beside the tenon is written, one `Lap` for each side of it, all
//! starting at the shoulder. So it is for one with a level end, whose heel leans.

use frato_geom::DVec3;
use frato_timber::{Body, Element, Face, Kind, Model, Section, Tenon};

use crate::bounds::SAME;
use crate::jack::Slant;
use crate::processing::Processing;
use crate::side::Dims;

/// `dims` belong to the guest, the beam that carries the tenon. `None` if the tenon does not stand
/// square on its shoulder or is larger than BTLx allows. `Length` runs down the shoulder, away from the
/// side it is written on, so it is `Rotation` 90 also where the shoulder leans.
pub(crate) fn tenon(model: &Model, p: &Tenon, dims: &Dims) -> Option<Processing> {
    let Kind::Beam {
        section: Section::Rect { .. },
        ..
    } = &model.element(p.guest)?.kind
    else {
        return None;
    };
    let place = model.tenon_place(p)?;
    let p = &model.built_tenon(p);
    // A box is square to its shoulder and equally large everywhere.
    if place.way.dot(place.shoulder) < SAME || place.heel != DVec3::ZERO {
        return None;
    }
    let (way, foot) = (dims.way_in_part(place.way), dims.to_part(place.foot));

    // The side whose depth direction holds the larger side of the tenon, so that `Length` is the
    // long one.
    let mut chosen = None;
    for id in 1..=4u8 {
        let side = dims.side(id)?;
        let seen = |way: DVec3| side.vector(dims.way_in_part(way));
        let (across, along) = (seen(place.across), seen(place.along));
        let (down, depth_extent, across_extent) = if across.z.abs() > along.z.abs() {
            (across, p.thickness, p.width)
        } else {
            (along, p.width, p.thickness)
        };
        let down = if down.z > 0.0 { -down } else { down };
        let Some(slant) = Slant::of(side.vector(way)) else {
            continue;
        };
        let top = side.coords(foot) + -down * (depth_extent / 2.0);
        let candidate = (id, top, slant, depth_extent, across_extent);
        if chosen.is_none() {
            chosen = Some(candidate);
        }
        if depth_extent >= across_extent - 1e-9 {
            chosen = Some(candidate);
            break;
        }
    }
    let (id, top, slant, depth_extent, across_extent) = chosen?;
    if p.length > 1000.0 || across_extent > 1000.0 || depth_extent > 50_000.0 {
        return None;
    }
    // On a square shoulder the sawn blank can end before the nominal tip.
    let height = if way.x.abs() >= 1.0 - 1e-9 {
        let room = if way.x > 0.0 {
            dims.length - foot.x
        } else {
            foot.x
        };
        p.length.min(room)
    } else {
        p.length
    };
    Some(
        Processing::new("Tenon", id)
            .word("Orientation", if slant.end { "end" } else { "start" })
            .number("StartX", top.x)
            .number("StartY", top.y)
            .number("StartDepth", (-top.z).max(0.0))
            .number("Angle", slant.angle)
            .number("Inclination", slant.inclination)
            .number("Rotation", 90.0)
            .flag("LengthLimitedTop", true)
            .flag("LengthLimitedBottom", true)
            .number("Length", depth_extent)
            .number("Width", across_extent)
            .number("Height", height)
            .edges(p.radius())
            .flag("Chamfer", false),
    )
}

/// A point on the host's face and the face's normal pointing into the host, both in the guest's
/// local frame.
pub(crate) fn into_face(guest: &Element, host: &Element, face: Face) -> Option<(DVec3, DVec3)> {
    let (Kind::Beam { section, length }
    | Kind::Body(Body {
        section, length, ..
    })) = &host.kind
    else {
        return None;
    };
    let (w, h, x) = (section.width(), section.height(), length / 2.0);
    let (point, outward) = match face {
        Face::XMin => (DVec3::new(0.0, w / 2.0, h / 2.0), DVec3::NEG_X),
        Face::XMax => (DVec3::new(*length, w / 2.0, h / 2.0), DVec3::X),
        Face::YMin => (DVec3::new(x, 0.0, h / 2.0), DVec3::NEG_Y),
        Face::YMax => (DVec3::new(x, w, h / 2.0), DVec3::Y),
        Face::ZMin => (DVec3::new(x, w / 2.0, 0.0), DVec3::NEG_Z),
        Face::ZMax => (DVec3::new(x, w / 2.0, h), DVec3::Z),
    };
    let point = guest.frame.point_to_local(host.frame.point_to_world(point));
    let normal = guest
        .frame
        .vector_to_local(-host.frame.vector_to_world(outward))
        .normalize_or_zero();
    (normal != DVec3::ZERO).then_some((point, normal))
}
