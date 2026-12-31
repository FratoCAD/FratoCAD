//! Timbers that came to a bolt, a peg or a screw after it was set, for `model.check`: it runs through them or stands in
//! them, and they have no hole for it. The steel is compared with the finished wood; which timbers have a hole
//! nobody asks, so one that somebody bored by hand is left in peace. The same for a steel plate and a timber that stands in it.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use frato_command::{Message, Text};
use frato_geom::{Aabb, DVec3, Frame};
use frato_timber::fastener::{FastenerKind, place_anew};
use frato_timber::{ElementId, Fastener, JointId, JointParams, Model};

use crate::checks::{Finding, Info, Severity, boxes_meet, candidate_pairs, guarded, parallel};
use crate::fasteners::{kind_key, kind_name, placement_now};
use crate::geometry::Geometry;
use crate::hangers::{BRACKET, HANGER};
use crate::hardware::{FastenerItem, Hardware};

/// Most pairs of a fastener and a timber near it that are looked at.
const MOST_PAIRS: usize = 100_000;
/// Two fasteners of a field whose axes are closer than this are the same one, in millimetres.
const SAME_AXIS: f64 = 0.1;

/// One finding for each timber that a joint runs its steel through without a hole or a slot. Sharing less than `limit`, in mm3, does
/// not count.
pub(crate) fn unbored(
    items: &[FastenerItem],
    infos: &[Info],
    in_scope: &[bool],
    model: &Model,
    geometry: &Arc<dyn Geometry>,
    limit: f64,
    stop: &AtomicBool,
) -> Vec<Finding> {
    let scope: HashMap<u64, bool> = infos
        .iter()
        .zip(in_scope)
        .map(|(info, yes)| (info.id.0, *yes))
        .collect();
    // Screws for boards go in without a hole and find their timbers again with every change of the roof or wall.
    let bored = items.iter().filter_map(|item| {
        let steel = around(item)?;
        let joint = model.joint(JointId(item.joint))?;
        let JointParams::Fastener(fastener) = &joint.params else {
            return is_sheet(item).then_some((item, None, steel));
        };
        let parts = &fastener.parts;
        let has_hole = parts.hole() > 0.0 || parts.thread_hole() > 0.0;
        (has_hole || is_sheet(item)).then_some((item, Some(fastener.as_ref()), steel))
    });
    let bored: Vec<(&FastenerItem, Option<&Fastener>, Aabb)> = bored.collect();
    // The timbers come first in the list of boxes, the fasteners behind them.
    let first = infos.len();
    let timbers = infos.iter().enumerate();
    let mut boxes: Vec<(usize, Aabb)> = timbers
        .filter_map(|(at, info)| Some((at, info.rough?)))
        .collect();
    let steel = bored.iter().enumerate();
    boxes.extend(steel.filter_map(|(at, (item, _, steel))| {
        let corners = [steel.min, steel.max];
        let corner = |n: usize| {
            let of = |bit: usize| corners.get((n >> bit) & 1).copied().unwrap_or(steel.min);
            DVec3::new(of(0).x, of(1).y, of(2).z)
        };
        let world = Aabb::around((0..8).map(|n| item.frame.point_to_world(corner(n))))?;
        Some((first + at, world))
    }));
    let is_new = |timber: usize, steel: usize| {
        let pair = infos.get(timber).zip(bored.get(steel.wrapping_sub(first)));
        pair.is_some_and(|(info, (item, fastener, _))| {
            let of_joint = fastener.filter(|_| is_sheet(item));
            let is_held = of_joint.is_some_and(|own| own.elements.contains(&info.id));
            !is_held && !item.elements.contains(&info.id.0)
        })
    };
    let (pairs, _) = candidate_pairs(&boxes, |a, b| is_new(a.min(b), a.max(b)), MOST_PAIRS);
    // By joint and timber: the first fastener of a row that says yes is enough.
    let mut near: BTreeMap<(u64, usize), Vec<usize>> = BTreeMap::new();
    for (timber, steel) in pairs {
        let at = steel.wrapping_sub(first);
        let Some((item, ..)) = bored.get(at) else {
            continue;
        };
        // What holds nothing that is built is not there either.
        let mut held = item.elements.iter().filter_map(|id| scope.get(id));
        let is_built = held.clone().next().is_some();
        if is_built && (in_scope.get(timber) == Some(&true) || held.any(|yes| *yes)) {
            near.entry((item.joint, timber)).or_default().push(at);
        }
    }
    let near: Vec<((u64, usize), Vec<usize>)> = near.into_iter().collect();
    let found = parallel(near.len(), |n| {
        let ((_, timber), steel) = near.get(n)?;
        let info = infos.get(*timber)?;
        let mut steel = steel.iter().filter_map(|at| bored.get(*at));
        steel.find_map(|(item, fastener, around)| {
            if stop.load(Ordering::Relaxed) {
                return None;
            }
            let place = met(item, around, info, geometry.as_ref(), limit)?;
            if !is_sheet(item)
                && fastener.is_some_and(|f| f.parts.kind == FastenerKind::Screw)
                && model
                    .fastener_group(JointId(item.joint))
                    .is_some_and(|group| {
                        group.shafts.iter().any(|shaft| {
                            let aside = item.frame.point_to_local(shaft.frame.origin());
                            aside.truncate().length() < SAME_AXIS && shaft.tip_in(model, info.id)
                        })
                    })
            {
                return None;
            }
            Some(finding(item, *fastener, info, place, model))
        })
    });
    found.into_iter().flatten().collect()
}

/// Whether it is made of sheet steel and has nothing to do with a hole.
fn is_sheet(item: &FastenerItem) -> bool {
    !matches!(item.hardware, Hardware::Fastener { .. })
}

/// Whether the joint, looked for anew as `joint.edit` does it, has this very fastener go through the timber. Another
/// one of the same field may do so where this one only stands in its edge.
fn goes_through_anew(
    item: &FastenerItem,
    fastener: &Fastener,
    id: ElementId,
    model: &Model,
) -> bool {
    let at = placement_now(model, fastener);
    let anew = place_anew(model, &fastener.parts, &at, None).ok();
    let group = anew.and_then(|anew| model.fasteners_as(JointId(item.joint), &anew));
    let shafts = group.into_iter().flat_map(|group| group.shafts);
    shafts
        .filter(|shaft| shaft.elements.contains(&id))
        .any(|shaft| {
            // The head may sit elsewhere on the same axis now.
            let aside = item.frame.point_to_local(shaft.frame.origin());
            aside.truncate().length() < SAME_AXIS
        })
}

/// The box around the steel in the frame of the item.
fn around(item: &FastenerItem) -> Option<Aabb> {
    let pieces = item.pieces.iter().map(|piece| piece.around());
    pieces.flatten().reduce(|a, b| a.union(&b))
}

/// Where the steel and the wood share more than `limit`, in the world. What the kernel cannot tell is no finding.
fn met(
    item: &FastenerItem,
    steel: &Aabb,
    info: &Info,
    geometry: &dyn Geometry,
    limit: f64,
) -> Option<DVec3> {
    let done = info.done.as_ref()?;
    let wood = Aabb::around(done.mesh.positions.iter().copied())?;
    // The mesh of a round timber lies a little inside its surface.
    let margin = DVec3::splat(0.05 + 0.005 * wood.size().min_element());
    let wood = Aabb {
        min: wood.min - margin,
        max: wood.max + margin,
    };
    if !boxes_meet((&item.frame, steel), (&info.frame, &wood)) {
        return None;
    }
    let wood_in_steel: Frame = item.frame.relative(&info.frame).ok()?;
    item.pieces.iter().find_map(|piece| {
        let shared = guarded(|| {
            let solid = piece.solid(geometry)?;
            geometry.common(&solid, &done.solid, &wood_in_steel)
        });
        let shared = shared.ok()?.filter(|shared| shared.volume > limit)?;
        Some(item.frame.point_to_world(shared.bounds.centre()))
    })
}

fn finding(
    item: &FastenerItem,
    fastener: Option<&Fastener>,
    info: &Info,
    place: DVec3,
    model: &Model,
) -> Finding {
    let joint = JointId(item.joint);
    let name = model.called(info.id);
    let steel = match item.hardware {
        Hardware::Hanger { .. } => Some(HANGER),
        Hardware::Bracket { .. } => Some(BRACKET),
        _ => None,
    };
    let message = if let Some(steel) = steel {
        Message::new(
            format!(
                "The {} of joint {joint} stands in {name}. Move one of the two, or change the sizes of the steel.",
                steel.en.to_lowercase()
            ),
            format!(
                "Der {} der Verbindung {joint} steckt in {name}. Eins von beiden versetzen oder die Maße des Blechs ändern.",
                steel.de
            ),
        )
    } else if let Some(fastener) = fastener.filter(|_| !is_sheet(item)) {
        let what = kind_name(fastener.parts.kind);
        through(item, fastener, info, model, &name, what)
    } else {
        Message::new(
            format!(
                "The steel plate of joint {joint} stands in {name}, which has no slot for it. Move one of the two."
            ),
            format!(
                "Das Stahlblech der Verbindung {joint} steckt in {name}, dort fehlt der Schlitz. Eins von beiden versetzen."
            ),
        )
    };
    let mut found = Finding::new("joint", Severity::Warning, message);
    found.elements = vec![info.id.0];
    found.elements.extend(&item.elements);
    found.joint = Some(joint.0);
    found.place = Some(place);
    found
}

/// What to say about a bolt, a peg or a screw in this timber.
fn through(
    item: &FastenerItem,
    fastener: &Fastener,
    info: &Info,
    model: &Model,
    name: &str,
    what: Text,
) -> Message {
    let joint = JointId(item.joint);
    if goes_through_anew(item, fastener, info.id, model) {
        if fastener.limited {
            return Message::new(
                format!(
                    "{} {joint} goes through {name}, which has no hole for it. In “Change joint”, set “Only through the selected timbers” to No to bore this timber too.",
                    what.en
                ),
                format!(
                    "{} {joint} geht durch {name}, dort fehlt das Loch. Setze in „Verbindung ändern“ „Nur durch die ausgewählten Hölzer“ auf Nein, um auch dieses Holz zu bohren.",
                    what.de
                ),
            );
        }
        let kind = kind_key(fastener.parts.kind);
        // What the choice in German begins with.
        let art = match fastener.parts.kind {
            FastenerKind::Bore => kind.to_owned(),
            other => kind_name(other).de.to_lowercase(),
        };
        let n = joint.0;
        Message::new(
            format!(
                "{} {joint} goes through {name}, which has no hole for it. “change {n} kind={kind}” bores this timber too.",
                what.en
            ),
            format!(
                "{} {joint} geht durch {name}, dort fehlt das Loch. Mit „ändern {n} art={art}“ wird auch dieses Holz gebohrt.",
                what.de
            ),
        )
    } else {
        Message::new(
            format!(
                "{} {joint} stands in {name}, which has no room for it. Move one of the two.",
                what.en
            ),
            format!(
                "{} {joint} steckt in {name}, dort ist kein Platz dafür. Eins von beiden versetzen.",
                what.de
            ),
        )
    }
}
