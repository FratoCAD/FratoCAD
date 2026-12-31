//! Which members touch, found from their exact boxes.

use frato_geom::DVec3;

use crate::output::{Connection, ConnectionKind, Member, MemberEnd};

/// How far apart two faces may be and still touch, in millimetres.
const TOUCH: f64 = 0.5;
/// How much two faces must overlap to count, in millimetres.
const OVERLAP: f64 = 0.5;

fn comp(v: DVec3, axis: usize) -> f64 {
    match axis {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

/// A sphere around a member, for a quick test.
fn sphere(member: &Member) -> (DVec3, f64) {
    let half = DVec3::new(member.length, member.section.width, member.section.height) / 2.0;
    (member.frame.point_to_world(half), half.length())
}

/// The end of `guest` that lies against, or reaches into, a face of `host`.
fn contact(guest: &Member, host: &Member) -> Option<(MemberEnd, ConnectionKind)> {
    let axes = [
        (0_usize, host.frame.x(), host.length),
        (1, host.frame.y(), host.section.width),
        (2, host.frame.z(), host.section.height),
    ];
    for (end, x, sign) in [
        (MemberEnd::Start, 0.0, -1.0),
        (MemberEnd::End, guest.length, 1.0),
    ] {
        // A cut end lies against what it was cut to.
        if guest.cuts.iter().any(|cut| cut.end == end) {
            if guest
                .cuts
                .iter()
                .any(|cut| cut.end == end && cut.plate.as_ref() == Some(&host.key))
            {
                return Some((end, ConnectionKind::Butt));
            }
            continue;
        }
        let outward = guest.frame.x() * sign;
        let (w, h) = (guest.section.width, guest.section.height);
        let corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(|(y, z)| {
            host.frame
                .point_to_local(guest.frame.point_to_world(DVec3::new(x, y, z)))
        });
        for &(k, axis, extent) in &axes {
            let parallel = axis.dot(outward);
            if k == 0 || parallel.abs() < 0.999 {
                continue;
            }
            let along = corners.iter().map(|&c| comp(c, k)).sum::<f64>() / 4.0;
            let on_low_face = along.abs() <= TOUCH && parallel > 0.0;
            let on_high_face = (along - extent).abs() <= TOUCH && parallel < 0.0;
            let inside = along > TOUCH && along < extent - TOUCH;
            if !(on_low_face || on_high_face || inside) {
                continue;
            }
            let overlaps = axes
                .iter()
                .filter(|(j, _, _)| *j != k)
                .all(|&(j, _, size)| {
                    let low = corners
                        .iter()
                        .map(|&c| comp(c, j))
                        .fold(f64::INFINITY, f64::min);
                    let high = corners
                        .iter()
                        .map(|&c| comp(c, j))
                        .fold(f64::NEG_INFINITY, f64::max);
                    high.min(size) - low.max(0.0) > OVERLAP
                });
            if overlaps {
                let kind = if inside {
                    ConnectionKind::Notch
                } else {
                    ConnectionKind::Butt
                };
                return Some((end, kind));
            }
        }
    }
    None
}

/// Connections where a member of `guests` meets a member of `hosts`. Both are indices into
/// `members`; a member is never connected to itself.
pub(crate) fn between(members: &[Member], guests: &[usize], hosts: &[usize]) -> Vec<Connection> {
    let near: Vec<(usize, DVec3, f64)> = hosts
        .iter()
        .filter_map(|&i| members.get(i).map(|m| (i, sphere(m))))
        .map(|(i, (centre, radius))| (i, centre, radius))
        .collect();
    let mut out = Vec::new();
    for &g in guests {
        let Some(guest) = members.get(g) else {
            continue;
        };
        let (centre, radius) = sphere(guest);
        for &(h, host_centre, host_radius) in &near {
            if h == g || centre.distance(host_centre) > radius + host_radius + 1.0 {
                continue;
            }
            let Some(host) = members.get(h) else {
                continue;
            };
            if let Some((guest_end, kind)) = contact(guest, host) {
                out.push(Connection {
                    host: h,
                    guest: g,
                    guest_end,
                    kind,
                });
            }
        }
    }
    out
}
