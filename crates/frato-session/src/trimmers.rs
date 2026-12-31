//! A guest ends at a side face. All layout is in that face, even when the guest leans.
use std::collections::{BTreeMap, BTreeSet};

use frato_command::Message;
use frato_geom::{DVec3, Frame};
use frato_timber::{
    Axes, ElementId, End, Face, Fastener, FastenerKind, FastenerParts, Hanger, JointParams, Model,
    Sink, Tenon, TenonDirection, TenonShape, Washers, usual_at_least, wood,
};

const EPS: f64 = 1e-5;
const MARGIN: f64 = 24.0;

#[derive(Clone, Copy)]
pub(crate) struct Wood {
    pub id: ElementId,
    pub frame: Frame,
    pub width: f64,
    pub height: f64,
    pub length: f64,
}

impl Wood {
    fn centre(self, end: End) -> DVec3 {
        let x = if end == End::Start { 0.0 } else { self.length };
        self.frame
            .point_to_world(DVec3::new(x, self.width / 2.0, self.height / 2.0))
    }

    fn outward(self, end: End) -> DVec3 {
        if end == End::Start {
            -self.frame.x()
        } else {
            self.frame.x()
        }
    }

    fn side(self, towards: DVec3) -> (Face, DVec3, DVec3) {
        let y = self.frame.y();
        if y.dot(towards) > 0.0 {
            (Face::YMin, self.frame.origin(), y)
        } else {
            (Face::YMax, self.frame.origin() + y * self.width, -y)
        }
    }

    /// Excess beyond the perimeter of the host face, positive outside.
    fn excess(self, point: DVec3) -> f64 {
        let p = self.frame.point_to_local(point);
        (-p.x)
            .max(p.x - self.length)
            .max(-p.z)
            .max(p.z - self.height)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Meeting {
    guest: Wood,
    end: End,
    host: Wood,
    face: Face,
    n: DVec3,
    c: f64,
    hit: DVec3,
    up: DVec3,
}

fn short(en: &str, de: &str, by: f64) -> Message {
    Message::new(
        format!("{en}: short by {by:.2} mm"),
        format!("{de}: Es fehlen {by:.2} mm"),
    )
}

impl Meeting {
    /// At a slant, the furthest edge of the square blank touches the plane
    /// on the waste side. Its centre alone is not the end of the rafter.
    pub fn at(guest: Wood, end: End, host: Wood) -> Option<Self> {
        let g = guest.outward(end);
        let (face, origin, n) = host.side(g);
        let c = g.dot(n).min(1.0);
        if c < EPS || n.dot(guest.frame.y()).abs() > EPS {
            return None;
        }
        let centre = guest.centre(end);
        let waste = n.dot(centre - origin);
        if (waste - n.dot(guest.frame.z()).abs() * guest.height / 2.0).abs() > EPS {
            return None;
        }
        let hit = centre - g * (waste / c);
        let up = guest
            .frame
            .z()
            .reject_from_normalized(n)
            .normalize_or_zero();
        Some(Self {
            guest,
            end,
            host,
            face,
            n,
            c,
            hit,
            up,
        })
    }

    pub fn on(self, face: Face) -> bool {
        self.face == face
    }

    pub fn tenon(self) -> Result<JointParams, Message> {
        let Self {
            guest,
            host,
            end,
            face,
            n,
            c,
            hit,
            up,
        } = self;
        let length = 40.0_f64.min((host.width * 0.45).floor());
        let h = guest.height;
        let width = if h < 30.0 {
            h / 3.0
        } else {
            (h / 30.0).floor() * 10.0
        };
        let drift = (guest.outward(end) / c - n) * length;
        let room = h / c - drift.length();
        if length < 1.0 || room + EPS < width {
            return Err(short("Tenon", "Zapfen", (width - room).max(1.0 - length)));
        }
        let middle = hit + drift / 2.0;
        let mut outside = 0.0_f64;
        for side in [-0.5, 0.5] {
            for edge in [-0.5, 0.5] {
                let corner = middle + guest.frame.y() * (side * guest.width) + up * (edge * width);
                outside = outside.max(host.excess(corner));
            }
        }
        if outside > EPS {
            return Err(short(
                "Mortise breaks out",
                "Zapfenloch bricht aus",
                outside,
            ));
        }
        let miss = host.excess(hit);
        if miss > EPS {
            return Err(short(
                "Axis misses the host",
                "Achse verfehlt das Tragholz",
                miss,
            ));
        }
        Ok(JointParams::Tenon(Tenon {
            guest: guest.id,
            guest_end: end,
            host: host.id,
            host_face: face,
            thickness: guest.width,
            width,
            length,
            offset_y: 0.0,
            offset_z: 0.0,
            play: 0.0,
            direction: TenonDirection::Square,
            shape: TenonShape::Square,
        }))
    }

    pub fn shoe(
        self,
        mut neighbours: impl Iterator<Item = Wood>,
        boards: &[Wood],
        sides: &[Wood],
    ) -> Result<JointParams, Message> {
        if 1.0 - self.c > 1e-9 {
            return Err(Message::new(
                "A hanger needs a square end.",
                "Ein Balkenschuh braucht ein rechtwinkliges Ende.",
            ));
        }
        let g = self.guest;
        // Roll about the timber axis, not the pitch of the timber itself.
        if g.frame.z().z + EPS < std::f64::consts::FRAC_1_SQRT_2 * g.frame.x().truncate().length() {
            return Err(Message::new(
                "The hanger bottom turns more than 45° away from down and cannot carry the beam.",
                "Der Boden des Balkenschuhs ist um mehr als 45° gedreht und trägt den Balken nicht.",
            ));
        }
        let x = self.host.frame.point_to_local(self.hit).x;
        let clearance = x.min(self.host.length - x) - g.width / 2.0;
        // A flange needs 42 mm and the shoe of the header itself reaches
        // another 80 into this strip. Fold inwards when they would meet.
        let inside = clearance < 122.0
            || neighbours.any(|other| {
                let there = self.host.frame.point_to_local(other.centre(End::Start)).x;
                (x - there).abs() < 84.0 + (g.width + other.width) / 2.0
            });
        // Compare only the seat, in both timbers' own axes. The bounding
        // box of the far slope in the guest frame alone can span the ridge.
        let (low, high) = if self.end == End::Start {
            (0., 80.)
        } else {
            (g.length - 80., g.length)
        };
        let seat = frato_geom::Aabb {
            min: DVec3::new(low, -2., -2.),
            max: DVec3::new(high, g.width + 2., g.height),
        };
        let meets = |other: &Wood| {
            let timber = frato_geom::Aabb {
                min: DVec3::ZERO,
                max: DVec3::new(other.length, other.width, other.height),
            };
            crate::checks::boxes_meet((&g.frame, &seat), (&other.frame, &timber))
        };
        if sides
            .iter()
            .any(|other| other.id != g.id && other.id != self.host.id && meets(other))
        {
            return Err(Message::new(
                "The hanger would enter a side rafter.",
                "Der Balkenschuh würde im Hilfssparren stehen.",
            ));
        }
        let mut depth = 80.0_f64;
        for other in boards
            .iter()
            .filter(|p| p.id != g.id && p.id != self.host.id && meets(p))
        {
            let local = |v| g.frame.vector_to_local(v).abs();
            let half = (local(other.frame.x()) * other.length
                + local(other.frame.y()) * other.width
                + local(other.frame.z()) * other.height)
                / 2.0;
            let mid = g
                .frame
                .point_to_local((other.centre(End::Start) + other.centre(End::End)) / 2.0);
            let (lo, hi) = (mid - half, mid + half);
            if lo.y < g.width + 1.5
                && hi.y > -1.5
                && lo.x < g.length - 0.5
                && hi.x > 0.5
                && lo.z < g.height - 0.5
                && hi.z > 0.5
            {
                let from = if self.end == End::Start {
                    lo.x
                } else {
                    g.length - hi.x
                };
                depth = depth.min((from + 0.01).floor() - 2.0);
            }
        }
        if depth < 38.0 {
            return Err(short(
                "Hanger seat",
                "Auflage für den Balkenschuh",
                38.0 - depth,
            ));
        }
        let depth = (depth < 80.0).then_some(depth);
        Ok(JointParams::Hanger(Hanger {
            guest: self.guest.id,
            guest_end: self.end,
            host: self.host.id,
            host_face: self.face,
            seat: Face::ZMin,
            is_inside: inside,
            let_in: false,
            width: None,
            height: None,
            depth,
            flange: None,
            sheet: None,
            nails_host: None,
            nails_guest: None,
        }))
    }

    /// Only parallel plies touching the back of the preceding one, at this very end.
    fn plies(self, boards: &[Wood]) -> Vec<Wood> {
        let mut layers = vec![self.host];
        let mut back = self.hit + self.n * self.host.width;
        loop {
            let next = boards.iter().find(|board| {
                if board.id == self.guest.id
                    || board.frame.x().dot(self.host.frame.x()).abs() < 1.0 - EPS
                {
                    return false;
                }
                let (_, origin, n) = board.side(self.n);
                n.dot(self.n) > 1.0 - EPS
                    && (origin - back).dot(n).abs() < EPS
                    && board.excess(back) <= EPS
                    && !layers.iter().any(|layer| layer.id == board.id)
            });
            let Some(board) = next else { break };
            layers.push(*board);
            back += self.n * board.width;
        }
        layers
    }

    pub fn screws(
        self,
        boards: &[Wood],
        placed: &mut Vec<(Wood, Axes, f64)>,
        opposite: &[Wood],
    ) -> Result<JointParams, Message> {
        let Self {
            guest,
            hit,
            up,
            n,
            end,
            ..
        } = self;
        let layers = self.plies(boards);
        let thickness: f64 = layers.iter().map(|p| p.width).sum();
        let length = usual_at_least(thickness - 6.0 + 48.0);
        let grip = length + 6.0 - thickness;
        // Intersect all allowed centre intervals. The distance to every edge
        // is affine along a screw, so its two ends suffice.
        let mut span = Span {
            low: -f64::INFINITY,
            high: f64::INFINITY,
        };
        for layer in &layers {
            let p = layer.frame.point_to_local(hit);
            let d = layer.frame.vector_to_local(up);
            span.clip(p.x, d.x, MARGIN, layer.length - MARGIN)?;
            span.clip(p.z, d.z, MARGIN, layer.height - MARGIN)?;
        }
        let d = guest.frame.vector_to_local(up);
        for depth in [0.0, grip] {
            let p = guest.frame.point_to_local(hit - n * depth);
            span.clip(p.y, d.y, MARGIN, guest.width - MARGIN)?;
            span.clip(p.z, d.z, MARGIN, guest.height - MARGIN)?;
        }
        let beyond = guest.frame.point_to_local(hit - n * (grip + 8.0));
        if end == End::Start {
            span.clip(beyond.x, d.x, f64::NEG_INFINITY, guest.length)?;
        } else {
            span.clip(beyond.x, d.x, 0.0, f64::INFINITY)?;
        }
        span.clip(beyond.z, d.z, 0.0, guest.height)?;
        let count = (guest.height / 100.0).ceil() as u32;
        let gaps = f64::from(count.saturating_sub(1));
        let room = span.high - span.low;
        if room + EPS < 40.0 * gaps {
            return Err(short(
                "Screw spacing",
                "Schraubenabstand",
                40.0 * gaps - room,
            ));
        }
        let (start, step) = if count > 1 {
            (span.low, room / gaps)
        } else {
            ((span.low + span.high) / 2.0, 0.0)
        };
        let mut axes = Axes {
            start: hit + n * thickness + up * start,
            direction: -n,
            reach: None,
            count,
            step: up * step,
            row_step: DVec3::ZERO,
            rows: 1,
            slot: None,
        };
        // The driver must reach the second head after the first guest is
        // in place. Compare finite screw axes, including the 6 mm recess.
        let reach = length + 6.;
        let axis = |a: &Axes, i: u32, length: f64| {
            let p = a.start + a.step * f64::from(i);
            (p, p + a.direction * length)
        };
        // As in screw_rows::blocked: two radii plus one diameter.
        let clear = 16.;
        let mut covered = false;
        let mut fits = |candidate: &Axes, before_assembly: bool| {
            (0..count).all(|i| {
                let line = axis(candidate, i, reach);
                if layers
                    .iter()
                    .any(|board| board.excess(line.0) > -MARGIN + EPS)
                {
                    return false;
                }
                let blocks = |other: &Wood| {
                    let p = other.frame.point_to_local(line.0 + n);
                    p.x > 0.
                        && p.x < other.length
                        && p.y > -10.
                        && p.y < other.width + 10.
                        && p.z > -10.
                        && p.z < other.height + 10.
                };
                if !before_assembly && opposite.iter().any(blocks) {
                    return false;
                }
                placed.iter().all(|(other, earlier, len)| {
                    if n.dot(earlier.direction) > 1. - EPS && blocks(other) {
                        covered = true;
                        return false;
                    }
                    (0..earlier.count).all(|j| {
                        frato_timber::screw_rows::distance(line, axis(earlier, j, *len)) + EPS
                            >= clear
                    })
                })
            })
        };
        if !fits(&axes, false) {
            let side = (guest.width / 2. - MARGIN).max(0.);
            let space = ((room - 40. * gaps) / 2.).max(0.);
            let shifts = [0., clear.min(side), -clear.min(side), side, -side];
            let offsets = [0., clear.min(space), space];
            let candidates = offsets.into_iter().flat_map(|inset| {
                shifts.map(|by| Axes {
                    start: axes.start + guest.frame.y() * by + up * inset,
                    step: if gaps > 0. {
                        up * ((room - 2. * inset) / gaps)
                    } else {
                        DVec3::ZERO
                    },
                    ..axes
                })
            });
            // Prefer a head reachable even after both pieces are in place.
            // Otherwise the first row goes in before fitting the other guest.
            let found = [false, true]
                .into_iter()
                .find_map(|before| candidates.clone().find(|a| fits(a, before)));
            let Some(found) = found else {
                return Err(if covered {
                    Message::new(
                        "The other timber covers the screw heads. Fit the first row before this timber; use a tenon here.",
                        "Das andere Holz verdeckt die Schraubenköpfe. Erste Reihe vor diesem Holz setzen, hier einen Zapfen verwenden.",
                    )
                } else {
                    Message::new(
                        "The screw axes cannot stay 16 mm apart.",
                        "Die Schraubenachsen erreichen 16 mm Abstand nicht.",
                    )
                });
            };
            axes = found;
        }
        placed.push((guest, axes, reach));
        let mut parts = FastenerParts::new(FastenerKind::Screw, 8.0);
        parts.length = Some(length);
        parts.hole = Some(8.0);
        parts.thread_hole = Some(5.5);
        parts.washers = Some(Washers::None);
        parts.head = Sink {
            diameter: Some(20.0),
            depth: 6.0,
        };
        let carrier = layers.last().copied().unwrap_or(self.host);
        let mut elements: Vec<_> = layers.iter().rev().map(|p| p.id).collect();
        elements.push(guest.id);
        Ok(JointParams::Fastener(Box::new(Fastener {
            least: elements.len() as u32,
            elements,
            axes: axes.to_local(&carrier.frame),
            parts,
            limited: true,
        })))
    }
}

struct Span {
    low: f64,
    high: f64,
}
impl Span {
    fn clip(&mut self, pos: f64, slope: f64, low: f64, high: f64) -> Result<(), Message> {
        if slope.abs() < EPS {
            let missing = (low - pos).max(pos - high);
            if missing > EPS {
                return Err(short("Wood for screws", "Holz für Schrauben", missing));
            }
        } else {
            let (a, b) = if slope > 0.0 {
                (low, high)
            } else {
                (high, low)
            };
            self.low = self.low.max((a - pos) / slope);
            self.high = self.high.min((b - pos) / slope);
        }
        Ok(())
    }
}

/// Check the actual cuts in the framing, before a recipe owns the joint.
/// Restrict the trial to the ends in question and the joints cutting those
/// timbers (e.g. a notch over a purlin). Never fit a shorter or partial row.
pub(crate) fn check_ends(
    built: &mut crate::recipe::Built,
    ends: BTreeMap<String, Message>,
) -> Result<(), Message> {
    if ends.is_empty() {
        return Ok(());
    }
    let affected: BTreeSet<_> = built
        .joints
        .iter()
        .filter(|j| ends.contains_key(&j.key))
        .flat_map(|j| j.params.elements())
        .collect();
    let mut model = Model::new();
    let mut ids = BTreeMap::new();
    let mut wanted = BTreeMap::new();
    for joint in &built.joints {
        let elements = joint.params.elements();
        if !elements.iter().any(|id| affected.contains(id)) {
            continue;
        }
        for id in elements {
            if let std::collections::btree_map::Entry::Vacant(slot) = ids.entry(id) {
                let Some(part) = built.parts.get(id.0 as usize) else {
                    return Err(Message::new(
                        "Missing opening timber.",
                        "Holz an der Öffnung fehlt.",
                    ));
                };
                slot.insert(
                    model
                        .add_element(part.element.clone())
                        .map_err(|e| Message::from(&e))?,
                );
            }
        }
        let params = joint
            .params
            .remapped(&|id| ids.get(&id).copied().unwrap_or(ElementId(0)));
        let id = model.add_joint(params).map_err(|e| Message::from(&e))?;
        if ends.contains_key(&joint.key) {
            wanted.insert(id, joint.key.clone());
        }
    }
    let (parts, groups) = model.parts_and_fasteners();
    let groups: BTreeMap<_, _> = groups.into_iter().map(|g| (g.joint, g)).collect();
    let mut failed = BTreeSet::new();
    // A row must not bore an unselected timber (e.g. the purlin under a notch).
    let rows: Vec<_> = wanted
        .keys()
        .copied()
        .filter(|&id| {
            model
                .joint(id)
                .is_some_and(|j| matches!(j.params, JointParams::Fastener(_)))
        })
        .collect();
    // Bound the number of neighbour lists kept at once on a roof with many openings.
    for batch in rows.chunks(32) {
        let rows: Vec<_> = batch
            .iter()
            .map(|&id| (id, ids.values().copied().collect()))
            .collect();
        failed.extend(model.passed_by(&rows).into_iter().map(|(id, _)| id));
    }
    for (id, part) in parts {
        let part = part.map_err(|e| Message::from(&e))?;
        for issue in &part.issues {
            if wanted.contains_key(&issue.joint)
                && (!issue.kind.is_advice()
                    || model
                        .joint(issue.joint)
                        .is_some_and(|j| matches!(j.params, JointParams::Hanger(_))))
            {
                failed.insert(issue.joint);
            }
        }
        // Only the mortise, not what the shoulder cuts off the guest.
        for cut in &part.cuts {
            if wanted.contains_key(&cut.joint)
                && let Some(joint) = model.joint(cut.joint)
                && let JointParams::Tenon(t) = &joint.params
                && t.host == id
                && let Some(blank) = model.element(id).and_then(wood::wood)
                && let Some(hole) = wood::taken(&cut.cut, &blank)
                && part.cuts.iter().any(|other| {
                    other.joint != cut.joint && wood::taken(&other.cut, &hole).is_some()
                })
            {
                failed.insert(cut.joint);
            }
        }
    }
    for (id, key) in wanted {
        let group = groups.get(&id);
        let fits = match model.joint(id).map(|j| &j.params) {
            Some(JointParams::Fastener(row)) => group.is_some_and(|group| {
                group.shafts.len() == row.axes.count as usize
                    && group.shafts.iter().all(|shaft| {
                        shaft.air < EPS
                            && shaft.elements == row.elements
                            && shaft.wood.last().is_some_and(|(_, from, to)| {
                                shaft.length - from + EPS >= 48. && *to + EPS >= shaft.length + 8.
                            })
                    })
            }),
            Some(JointParams::Hanger(_)) => group.is_some_and(|g| !g.steel.is_empty()),
            Some(JointParams::Tenon(t)) => model.built_tenon(t).width + EPS >= t.width,
            _ => false,
        };
        if !fits || failed.contains(&id) {
            built.joints.retain(|j| j.key != key);
            if let Some(cut) = built.shoulders.remove(&key) {
                built.joints.push(cut);
            }
            if let Some(note) = ends.get(&key) {
                if let Some((_, reason)) = built.trimmer_ends.get_mut(&key) {
                    *reason = Some(note.clone());
                }
                built.notes.push(note.clone());
            }
        }
    }
    Ok(())
}

pub(crate) fn no_room() -> Message {
    Message::new(
        "The finished timber cannot take the whole joint.",
        "Am bearbeiteten Holz passt die Verbindung nicht vollständig.",
    )
}

pub(crate) fn bare(count: usize, roof: bool) -> Message {
    let (en, de) = if roof {
        ("rafters trimmer_joint", "sparren wechselverbindung")
    } else {
        ("joists trimmer_joint", "balkenlage wechselanschluss")
    };
    Message::new(
        format!("Trimmers without joints: {count}. {en}=… sets them."),
        format!("Wechsel ohne Verbindung: {count}. {de}=… setzt die Verbindungen."),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_in_one_mortise_leaves_the_other_end_fastened() {
        use crate::recipe::{Built, BuiltJoint, BuiltPart};
        use frato_geom::DVec2;
        use frato_timber::{Element, PlaneCut, Section};
        let mut built = Built::default();
        let host = Wood {
            id: ElementId(0),
            frame: Frame::WORLD,
            width: 80.,
            height: 200.,
            length: 1000.,
        };
        let guest = |id, x| Wood {
            id: ElementId(id),
            frame: Frame::new(DVec3::new(x, -1000., 0.), DVec3::Y, -DVec3::X).unwrap(),
            ..host
        };
        let ends = [guest(1, 200.), guest(2, 800.)];
        for p in std::iter::once(host).chain(ends) {
            let section = Section::Rect {
                width: p.width,
                height: p.height,
            };
            built.parts.push(BuiltPart {
                key: p.id.0.to_string(),
                element: Element::beam(p.frame, section, p.length).unwrap(),
                anchor: Frame::WORLD,
                hold: DVec2::ZERO,
                run: None,
            });
        }
        // Keep x >= 130. The first mortise spans 120..200, the other 720..800.
        built.joints.push(BuiltJoint {
            key: "cut".into(),
            params: JointParams::PlaneCut(PlaneCut {
                element: host.id,
                point: DVec3::X * 130.,
                normal: -DVec3::X,
                keep: DVec3::X * 500.,
            }),
        });
        let mut wanted = BTreeMap::new();
        for p in ends {
            let key = p.id.0.to_string();
            wanted.insert(key.clone(), no_room());
            let params = Meeting::at(p, End::End, host).unwrap().tenon().unwrap();
            built.joints.push(BuiltJoint { key, params });
        }
        check_ends(&mut built, wanted).unwrap();
        let kept: Vec<_> = built.joints.iter().map(|j| j.key.as_str()).collect();
        assert_eq!(kept, ["cut", "2"]);
        assert_eq!(built.notes.len(), 1);
    }

    #[test]
    fn plumb_mortise_checks_the_bottom_edge_even_when_the_axis_misses() {
        let (sin, cos) = 50_f64.to_radians().sin_cos();
        let along = DVec3::new(0., cos, sin);
        let up = DVec3::new(0., -sin, cos);
        let guest = Wood {
            id: ElementId(1),
            frame: Frame::new(DVec3::X * 40. - along * 1000. - up * 140., along, -DVec3::X)
                .unwrap(),
            width: 80.,
            height: 140.,
            length: 1000.,
        };
        let fit = |height: f64| {
            let host = Wood {
                id: ElementId(2),
                frame: Frame::new(DVec3::new(-500., 0., -height), DVec3::X, DVec3::Y).unwrap(),
                width: 100.,
                height,
                length: 1000.,
            };
            Meeting::at(guest, End::End, host).unwrap().tenon()
        };
        // (70 - 20 sin50) / cos50 + 20 = 105.066 below the top.
        // Dormers keep 140 rather than rounding down to 90.
        assert!(fit(140.).is_ok());
        let why = fit(90.).unwrap_err();
        assert!(why.en.contains("Mortise") && why.en.contains("15.07"));
    }
}
