//! Fasteners and steel plates: one shape for equal ones, a place for each, and what they hold.

use std::collections::{BTreeMap, HashMap};
use std::io::Write;

use frato_geom::{DVec2, DVec3};

use crate::error::{IfcError, Result};
use crate::export::{Context, Out, Place, placement3d, point2, polyline2, refs};
use crate::model::{ExportHardware, Extrusion, HardwareKind, Outline};
use crate::text::{global_id, real, string, vec3};

pub(crate) fn check(hardware: &[ExportHardware]) -> Result<()> {
    let mut slots = std::collections::HashSet::new();
    for item in hardware {
        if !slots.insert((item.joint, item.slot)) {
            return Err(IfcError::BadHardware {
                joint: item.joint,
                what: "the place",
            });
        }
        check_item(item)?;
    }
    Ok(())
}

fn check_item(item: &ExportHardware) -> Result<()> {
    let bad = |what| {
        let joint = item.joint;
        Err(IfcError::BadHardware { joint, what })
    };
    let positive = |value: f64| value.is_finite() && value > 0.0;
    if let HardwareKind::Bolt { diameter, length }
    | HardwareKind::Screw { diameter, length }
    | HardwareKind::Dowel { diameter, length } = item.kind
        && !(positive(diameter) && positive(length))
    {
        return bad("the diameter or the length");
    }
    let is_sound = |body: &Extrusion| {
        let outline = match &body.outline {
            Outline::Round(diameter) => positive(*diameter),
            Outline::Corners(corners) => {
                corners.len() > 2 && corners.iter().all(|corner| corner.is_finite())
            }
        };
        let holes = match &body.outline {
            Outline::Round(outer) => match body.holes.as_slice() {
                [] => true,
                [(at, hole)] => *at == DVec2::ZERO && positive(*hole) && hole < outer,
                _ => false,
            },
            Outline::Corners(_) => {
                let mut holes = body.holes.iter();
                holes.all(|(at, hole)| at.is_finite() && positive(*hole))
            }
        };
        outline && holes && body.from.is_finite() && positive(body.to - body.from)
    };
    if item.bodies.is_empty() || !item.bodies.iter().all(is_sound) {
        return bad("a body");
    }
    Ok(())
}

fn profile<W: Write>(out: &mut Out<'_, W>, body: &Extrusion) -> Result<u64> {
    let place = |out: &mut Out<'_, W>, at| {
        let centre = point2(out, at)?;
        out.add(&format!("IFCAXIS2PLACEMENT2D(#{centre},$)"))
    };
    let corners = match &body.outline {
        Outline::Corners(corners) => corners,
        // Every program knows these two, not every one a circle as an outline.
        Outline::Round(diameter) => {
            let radius = diameter / 2.0;
            let centre = place(out, DVec2::ZERO)?;
            return out.add(&match body.holes.first() {
                None => format!("IFCCIRCLEPROFILEDEF(.AREA.,$,#{centre},{})", real(radius)),
                Some((_, hole)) => format!(
                    "IFCCIRCLEHOLLOWPROFILEDEF(.AREA.,$,#{centre},{},{})",
                    real(radius),
                    real(radius - hole / 2.0)
                ),
            });
        }
    };
    let outline = polyline2(out, corners)?;
    let mut holes = Vec::with_capacity(body.holes.len());
    for (at, diameter) in &body.holes {
        let centre = place(out, *at)?;
        holes.push(out.add(&format!("IFCCIRCLE(#{centre},{})", real(diameter / 2.0)))?);
    }
    out.add(&if holes.is_empty() {
        format!("IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#{outline})")
    } else {
        let holes = refs(&holes);
        format!("IFCARBITRARYPROFILEDEFWITHVOIDS(.AREA.,$,#{outline},{holes})")
    })
}

fn extrusion<W: Write>(out: &mut Out<'_, W>, body: &Extrusion) -> Result<u64> {
    let profile = profile(out, body)?;
    let start = vec3(0.0, 0.0, body.from);
    let start = out.add(&format!("IFCCARTESIANPOINT({start})"))?;
    let place = out.add(&format!("IFCAXIS2PLACEMENT3D(#{start},$,$)"))?;
    let up = out.add(&format!("IFCDIRECTION({})", vec3(0.0, 0.0, 1.0)))?;
    out.add(&format!(
        "IFCEXTRUDEDAREASOLID(#{profile},#{place},#{up},{})",
        real(body.to - body.from)
    ))
}

/// The entity and what comes after the tag: for a product, and for its type.
fn class(kind: HardwareKind) -> (&'static str, String, String) {
    let fastener = |name, diameter, length| {
        let sizes = format!("{},{}", real(diameter), real(length));
        let of_type = format!("$,.{name}.,{sizes}");
        (
            "IFCMECHANICALFASTENER",
            format!("{sizes},.{name}."),
            of_type,
        )
    };
    let accessory = |name| {
        let own = format!(".{name}.");
        ("IFCDISCRETEACCESSORY", own.clone(), format!("$,{own}"))
    };
    match kind {
        HardwareKind::Bolt { diameter, length } => fastener("BOLT", diameter, length),
        HardwareKind::Screw { diameter, length } => fastener("SCREW", diameter, length),
        HardwareKind::Dowel { diameter, length } => fastener("DOWEL", diameter, length),
        HardwareKind::Plate => accessory("NOTDEFINED"),
        HardwareKind::Hanger => accessory("SHOE"),
        HardwareKind::Bracket => accessory("BRACKET"),
    }
}

/// Equal hardware: its type with the shape that all of them use, as a mapped item.
struct Kind {
    step: u64,
    shape: u64,
    members: Vec<u64>,
}

fn write_kind<W: Write>(
    out: &mut Out<'_, W>,
    ctx: &Context<'_>,
    item: &ExportHardware,
    key: &str,
) -> Result<Kind> {
    let mut solids = Vec::with_capacity(item.bodies.len());
    for body in &item.bodies {
        solids.push(extrusion(out, body)?);
    }
    let shape = out.add(&format!(
        "IFCSHAPEREPRESENTATION(#{},'Body','SweptSolid',{})",
        ctx.body_context,
        refs(&solids)
    ))?;
    let origin = out.add(&format!("IFCCARTESIANPOINT({})", vec3(0.0, 0.0, 0.0)))?;
    let origin = out.add(&format!("IFCAXIS2PLACEMENT3D(#{origin},$,$)"))?;
    let map = out.add(&format!("IFCREPRESENTATIONMAP(#{origin},#{shape})"))?;
    let origin = out.add(&format!("IFCCARTESIANPOINT({})", vec3(0.0, 0.0, 0.0)))?;
    let unmoved = out.add(&format!(
        "IFCCARTESIANTRANSFORMATIONOPERATOR3D($,$,#{origin},$,$)"
    ))?;
    let shape = out.add(&format!("IFCMAPPEDITEM(#{map},#{unmoved})"))?;
    let (entity, _, sizes) = class(item.kind);
    let step = out.add(&format!(
        "{entity}TYPE('{}',$,{},$,$,$,(#{map}),$,{sizes})",
        global_id(ctx.doc, &format!("hardware-type:{key}"), 0),
        string(&item.name),
    ))?;
    Ok(Kind {
        step,
        shape,
        members: Vec::new(),
    })
}

/// Writes all hardware and gives the entities in the same order. `elements` has the entity of every timber by
/// its id, `place` says in which storey something stands.
pub(crate) fn write<'a, W: Write>(
    out: &mut Out<'_, W>,
    ctx: &Context<'_>,
    hardware: &[ExportHardware],
    elements: &HashMap<u64, u64>,
    place: &dyn Fn(&ExportHardware) -> &'a Place,
) -> Result<Vec<u64>> {
    let mut kinds: BTreeMap<String, Kind> = BTreeMap::new();
    let mut joints: BTreeMap<u64, Vec<(u64, &ExportHardware)>> = BTreeMap::new();
    let mut steps = Vec::with_capacity(hardware.len());
    for item in hardware {
        let key = format!("{:?}", (&item.name, item.kind, &item.bodies));
        let kind = match kinds.entry(key) {
            std::collections::btree_map::Entry::Occupied(known) => known.into_mut(),
            std::collections::btree_map::Entry::Vacant(new) => {
                let kind = write_kind(out, ctx, item, new.key())?;
                new.insert(kind)
            }
        };
        let body = out.add(&format!(
            "IFCSHAPEREPRESENTATION(#{},'Body','MappedRepresentation',(#{}))",
            ctx.body_context, kind.shape
        ))?;
        let shape = out.add(&format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{body}))"))?;
        let around = place(item);
        let frame = item.frame.moved(DVec3::Z * -around.elevation);
        let frame = frame.map_err(|_| IfcError::BadHardware {
            joint: item.joint,
            what: "the place",
        })?;
        let place = placement3d(out, &frame)?;
        let place = out.add(&format!(
            "IFCLOCALPLACEMENT(#{},#{place})",
            around.placement
        ))?;
        let of_joint = joints.entry(item.joint).or_default();
        let (entity, sizes, _) = class(item.kind);
        let step = out.add(&format!(
            "{entity}('{}',$,{},$,$,#{place},#{shape},$,{sizes})",
            global_id(ctx.doc, &format!("hardware:{}", item.joint), item.slot),
            string(&item.name),
        ))?;
        kind.members.push(step);
        of_joint.push((step, item));
        steps.push(step);
    }
    for (key, kind) in &kinds {
        out.add(&format!(
            "IFCRELDEFINESBYTYPE('{}',$,$,$,{},#{})",
            global_id(ctx.doc, &format!("hardware-of:{key}"), 0),
            refs(&kind.members),
            kind.step
        ))?;
    }
    for (joint, items) in &joints {
        for (index, ((first, second), by)) in (0..).zip(&ties(items, elements)) {
            out.add(&format!(
                "IFCRELCONNECTSWITHREALIZINGELEMENTS('{}',$,$,$,$,#{first},#{second},{},$)",
                global_id(ctx.doc, &format!("tie:{joint}"), index),
                refs(by)
            ))?;
        }
    }
    Ok(steps)
}

/// Which two parts of a joint are held together, and by what: timbers that follow one another along
/// a fastener, or, if there is only one, the timber and the plate in it.
fn ties(
    items: &[(u64, &ExportHardware)],
    elements: &HashMap<u64, u64>,
) -> BTreeMap<(u64, u64), Vec<u64>> {
    let timbers = |item: &ExportHardware| -> Vec<u64> {
        let known = item.elements.iter().filter_map(|id| elements.get(id));
        known.copied().collect()
    };
    let mut ties: BTreeMap<(u64, u64), Vec<u64>> = BTreeMap::new();
    for (step, item) in items {
        for pair in timbers(item).windows(2) {
            if let [first, second] = pair
                && first != second
            {
                ties.entry((*first, *second)).or_default().push(*step);
            }
        }
    }
    let plate = items.iter().find(|(_, i)| i.kind == HardwareKind::Plate);
    if let Some((plate, item)) = plate
        && let [timber] = timbers(item).as_slice()
    {
        let others = items.iter().map(|(step, _)| *step);
        let others: Vec<u64> = others.filter(|step| step != plate).collect();
        if !others.is_empty() {
            ties.insert((*timber, *plate), others);
        }
    }
    ties
}
