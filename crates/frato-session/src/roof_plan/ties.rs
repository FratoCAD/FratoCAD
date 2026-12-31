//! The joints owned by a tie row, and the posts outside the roof recipe.
use std::collections::{BTreeSet, HashMap};

use frato_command::{CommandError, Language, Message, Outcome, number};
use frato_geom::{Aabb, Areas, Convex, DVec2, DVec3, Frame, Plane};
use frato_roof::{
    Framing, Key, Member, RoofError, TieHeight, TieJoint, TieKind, TieLayout, TieSite, What,
};
use frato_timber::{
    Axes, Element, ElementId, Fastener, FastenerKind, FastenerParts, Finished, JointParams, Model,
    Shaft, Tenon, TenonDirection, TenonShape, ThreadSize,
};
use serde_json::{Map, Value, json};

use super::RoofPlan;
use crate::constructions::{Change, Construction, Constructions, rework};
use crate::doc::Doc;
use crate::gables;
use crate::lifting::TOUCH;
use crate::recipe::{Built, BuiltJoint, Plans, Recipe};
use crate::roofs::{change_roofs, roofs_of};
use crate::wall_plan::direction;

#[derive(Default)]
struct Counts {
    fitted: usize,
    loose: usize,
    omitted: usize,
    removed: usize,
}

impl Counts {
    fn entries(&self) -> impl Iterator<Item = (usize, &'static str, &'static str, &'static str)> {
        [
            (self.fitted, "fitted", "fitted", "belegt"),
            (self.loose, "not_held", "not held", "ohne Halt"),
            (self.omitted, "omitted", "omitted", "ausgelassen"),
            (
                self.removed,
                "removed_by_hand",
                "removed by hand",
                "von Hand entfernt",
            ),
        ]
        .into_iter()
        .filter(|(n, ..)| *n > 0)
    }

    fn message(&self) -> Message {
        let mut english = Vec::new();
        let mut german = Vec::new();
        for (n, _, en, de) in self.entries() {
            english.push(format!("{n} {en}"));
            german.push(format!("{n} {de}"));
        }
        if english.is_empty() {
            return Message::new("Tie stations: none.", "Kehlholzplätze: keine.");
        }
        Message::new(
            format!("Tie stations: {}.", english.join(", ")),
            format!("Kehlholzplätze: {}.", german.join(", ")),
        )
    }
}

// The roof supplies the keys, the final model the holes and the wood.
struct Rows<'a> {
    roof: &'a RoofPlan,
    own: &'a Construction,
    doc: &'a Doc,
    members: HashMap<Key, &'a Member>,
}

impl Rows<'_> {
    fn part(&self, key: Key) -> Option<ElementId> {
        self.own.part(&self.roof.part_key(key))
    }

    fn count(&self, framing: &Framing) -> (Counts, Vec<Message>) {
        let omitted = framing
            .notes
            .iter()
            .filter(|n| matches!(n, frato_roof::Note::TieOmitted { .. }))
            .count();
        let mut counts = Counts {
            omitted,
            ..Counts::default()
        };
        let mut warnings = Vec::new();
        let blocked: BTreeSet<_> = self.roof.blocked_ties.iter().collect();
        for site in &framing.tie_sites {
            let keys = &site.boards;
            let ids: Vec<_> = keys.iter().filter_map(|&key| self.part(key)).collect();
            if blocked.contains(&self.roof.relative(site.key)) {
                counts.omitted += 1;
            } else if ids.len() == keys.len() {
                let before = warnings.len();
                if let [left, right] = ids.as_slice() {
                    self.check(site, [*left, *right], &mut warnings);
                }
                if warnings.len() > before {
                    counts.loose += 1;
                } else {
                    counts.fitted += 1;
                }
            } else if keys.iter().all(|&key| {
                self.part(key).is_some() || self.own.lacks_part(&self.roof.part_key(key))
            }) {
                counts.removed += 1;
            } else {
                counts.omitted += 1;
            }
        }
        (counts, warnings)
    }

    fn check(&self, site: &TieSite, boards: [ElementId; 2], warnings: &mut Vec<Message>) {
        let model = &self.doc.model;
        let mut used = Vec::new();
        let base = self.roof.part_key(site.key);
        let n = site.station;
        for ((&host, pins), at) in site.hosts.iter().zip(&site.axes).zip(["start", "end"]) {
            let side = self.roof.side_id(host.side.0);
            let warn = |en: &str, de: &str| {
                Message::new(
                    format!("Side {side}, station {n}: pair not held ({en})."),
                    format!("Seite {side}, Platz {n}: Zange ohne Halt ({de})."),
                )
                .warning()
            };
            if pins.is_empty() {
                let gaps = self
                    .part(host)
                    .and_then(|id| face_gaps(self.doc, boards, id, site.direction));
                let Some(gaps) = gaps else {
                    warnings.push(warn(
                        "rafter missing between the boards",
                        "Sparren fehlt zwischen den Zangen",
                    ));
                    continue;
                };
                if let Some(gap) = too_far(model, boards, gaps, false) {
                    warnings.push(warn(&gap.en, &gap.de));
                }
            }
            'pin: for i in 1..=pins.len() {
                let key = format!("{base}/bolt/{at}/{i}");
                let joint = self.own.joint(&key).and_then(|id| model.joint(id));
                let label = |word| joint.map_or(String::new(), |j| format!(", {word} #{}", j.id.0));
                let problem = |en: &str, de: &str| {
                    warn(
                        &format!("pin {i}{}: {en}", label("joint")),
                        &format!("Stift {i}{}: {de}", label("Verbindung")),
                    )
                };
                let group = joint.filter(|j| j.enabled && matches!(&j.params,
                    JointParams::Fastener(f) if matches!(f.parts.kind, FastenerKind::Bolt | FastenerKind::Rod | FastenerKind::Dowel)
                        && f.parts.hole() >= f.parts.diameter
                )).and_then(|j| model.fastener_group(j.id));
                let Some(group) = group else {
                    warnings.push(problem(
                        "fastener or hole missing",
                        "Verbinder oder Bohrung fehlt",
                    ));
                    continue;
                };
                let mut reason = Message::new(
                    "needs its own hole through both boards and the rafter",
                    "braucht eine eigene Bohrung durch beide Zangen und den Sparren",
                );
                for s in &group.shafts {
                    if used.iter().any(|other: &Frame| {
                        other.z().cross(s.frame.z()).length() < 1e-8
                            && other.point_to_local(s.frame.origin()).truncate().length() < 1e-5
                    }) {
                        continue;
                    }
                    match self.bolt(s, boards, host) {
                        Ok(()) => {
                            used.push(s.frame);
                            continue 'pin;
                        }
                        Err(Some(why)) => reason = why,
                        Err(None) => {}
                    }
                }
                warnings.push(problem(&reason.en, &reason.de));
            }
        }
    }

    fn bolt(
        &self,
        shaft: &Shaft,
        boards: [ElementId; 2],
        host: Key,
    ) -> Result<(), Option<Message>> {
        let model = &self.doc.model;
        let size = ThreadSize::of(shaft.diameter);
        let need = if shaft.kind == FastenerKind::Dowel {
            shaft.wood.iter().map(|p| p.2).fold(0., f64::max)
        } else {
            let nuts = if shaft.kind == FastenerKind::Rod {
                2.
            } else {
                1.
            };
            shaft.nut_seat.ok_or(None)? - shaft.head_seat
                + shaft.head_washer.map_or(0., |w| w.thickness)
                + shaft.nut_washer.map_or(0., |w| w.thickness)
                + nuts * (size.nut_height + size.pitch)
        };
        let length = shaft.length;
        if length + 1e-6 < need {
            return Err(Some(Message::new(
                format!("{length:.0} mm long, need {need:.2} mm"),
                format!(
                    "{length:.0} mm lang, nötig {} mm",
                    number(need, 2, Language::German)
                ),
            )));
        }
        let [left, right] = boards;
        let span = |id| shaft.wood.iter().find(|p| p.0 == id).copied().ok_or(None);
        let a = span(left)?;
        let b = span(right)?;
        let wanted = self.part(host);
        let rafter = self.members.get(&host).ok_or(None)?;
        let mut gap = None;
        for &(id, from, to) in &shaft.wood {
            if boards.contains(&id) {
                continue;
            }
            let gaps = [a, b].map(|(_, start, end)| (from - end).max(start - to));
            if let Some(why) = too_far(model, boards, gaps, true) {
                gap = Some(why);
                continue;
            }
            if a.2.max(b.2) <= from + 1e-6 || a.1.min(b.1) >= to - 1e-6 {
                gap = Some(Message::new(
                    "both boards on the same side",
                    "beide Zangen auf derselben Seite",
                ));
                continue;
            }
            // After a saw cut the bolt may be in the piece without the key.
            if Some(id) == wanted
                || model.element(id).is_some_and(|e| {
                    RoofPlan::continuations(&[e], rafter, None, rafter.length)
                        .next()
                        .is_some()
                })
            {
                return Ok(());
            }
        }
        Err(gap)
    }
}

// Look along the ridge so the same finished-face test as for a purlin
// sees the inner cheeks. Neither board is a possible support for its mate.
fn face_gaps(
    doc: &Doc,
    boards: [ElementId; 2],
    host: ElementId,
    direction: DVec3,
) -> Option<[f64; 2]> {
    if boards.contains(&host) {
        return None;
    }
    let view = Frame::new(DVec3::ZERO, DVec3::Z.cross(direction), DVec3::Z).ok()?;
    let wood = |id| {
        Finished::of(
            &doc.model.part(id).ok()?,
            &doc.model.element(id)?.frame,
            &view,
        )
    };
    // Each cheek has its own slope. Compare the planes at the corners of
    // their common footprint, not at the ends of the blanks.
    let axis = |id| {
        let y = view.vector_to_local(doc.model.element(id)?.frame.y());
        (y.z.abs() > 1e-8).then_some(y * y.z.signum())
    };
    let rafter = wood(host)?;
    let r = axis(host)?;
    let gap = |id, inner: f64| {
        let board = wood(id)?;
        let b = axis(id)?;
        let cheeks = level_faces(&board, b * inner);
        let faces = level_faces(&rafter, -r * inner);
        let past = board.reach(DVec3::Z * inner).0 - rafter.reach(DVec3::Z * inner).1;
        let slope = b.truncate() / b.z - r.truncate() / r.z;
        cheeks
            .iter()
            .flat_map(|c| {
                faces.iter().filter_map(move |f| {
                    c.area
                        .within(&f.area)
                        .rings()
                        .into_iter()
                        .flatten()
                        .map(|p| ((f.z - c.z + slope.dot(p)) * inner).max(past))
                        .max_by(f64::total_cmp)
                })
            })
            .min_by(f64::total_cmp)
            .filter(|&distance| past < -1e-6 || distance > TOUCH)
    };
    let [left, right] = boards;
    Some([gap(left, 1.)?, gap(right, -1.)?])
}

fn too_far(model: &Model, boards: [ElementId; 2], gaps: [f64; 2], pinned: bool) -> Option<Message> {
    let mut en = Vec::new();
    let mut de = Vec::new();
    for (id, gap) in boards.into_iter().zip(gaps) {
        let limit = if pinned {
            model.element(id)?.section()?.width()
        } else {
            TOUCH
        };
        if gap > limit + 1e-6 {
            let name = model.called(id);
            en.push(format!("{name}: {gap:.0} mm gap"));
            de.push(format!("{name}: {gap:.0} mm Luft"));
        }
    }
    (!en.is_empty()).then(|| Message::new(en.join(", "), de.join(", ")))
}

/// Along a rafter from its foot: where its centre line meets the middle of a board.
fn meeting(rafter: &Member, board: &Member) -> f64 {
    let frame = rafter.frame;
    let foot = frame.origin() + frame.z() * (rafter.section.height / 2.0);
    let level = board.frame.origin().z + board.section.height / 2.0;
    (level - foot.z) / frame.x().z
}

fn construction(all: &Constructions, number: u32) -> Option<&Construction> {
    all.iter()
        .find(|c| matches!(&c.recipe, Recipe::Roof(plan) if plan.number == number))
}

// The edit fills in the requested totals in refresh, once the handwork is
// settled. The roofer's other quantities are added afterwards, outside the edit.
pub(crate) fn requested(roofs: &BTreeSet<u32>) -> Value {
    let stations: Map<_, _> = roofs.iter().map(|n| (n.to_string(), Value::Null)).collect();
    json!({"tie_stations": stations})
}

pub(crate) fn report(value: &mut Value, totals: &Value) {
    let replies = match value.get_mut("roofs").and_then(Value::as_array_mut) {
        Some(roofs) => roofs.as_mut_slice(),
        None => std::slice::from_mut(value),
    };
    for reply in replies {
        if let Some(fields) = reply.as_object_mut()
            && let Some(number) = fields.get("roof").and_then(Value::as_u64)
            && let Some(counts) = totals
                .get("tie_stations")
                .and_then(|all| all.get(number.to_string()))
            && counts.is_object()
        {
            fields.insert("tie_stations".into(), counts.clone());
        }
    }
}

pub(crate) fn end_grain() -> Message {
    Message::new(
        "These screws require approval for end grain.",
        "Schrauben ins Hirnholz brauchen eine Zulassung dafür.",
    )
}

fn fastener(
    key: String,
    carrier: &Member,
    elements: Vec<ElementId>,
    parts: FastenerParts,
    start: DVec3,
    direction: DVec3,
) -> BuiltJoint {
    let axes = Axes {
        start,
        direction,
        reach: None,
        step: DVec3::ZERO,
        count: 1,
        row_step: DVec3::ZERO,
        rows: 1,
        slot: None,
    };
    let least = if parts.kind == FastenerKind::Bolt {
        3
    } else {
        2
    };
    let row = Fastener {
        elements,
        axes: axes.to_local(&carrier.frame),
        parts,
        least,
        limited: true,
    };
    BuiltJoint {
        key,
        params: JointParams::Fastener(Box::new(row)),
    }
}

impl RoofPlan {
    fn has_tie_rows(&self) -> bool {
        self.timbers
            && self
                .rules
                .collar_ties
                .is_some_and(frato_roof::CollarTies::is_new)
    }

    fn part_key(&self, key: Key) -> String {
        format!("r{}/{}", self.number, self.relative(key))
    }

    fn omitted(&self, site: &TieSite, en: &str, de: &str) -> Message {
        let a = self.side_id(site.key.side.0);
        let b = self.side_id(site.key.other.unwrap_or(site.key.side).0);
        let n = site.station;
        Message::new(
            format!("Sides {a} and {b}, station {n}: no tie ({en})."),
            format!("Seiten {a} und {b}, Platz {n}: kein Kehlholz ({de})."),
        )
    }

    /// Whether another piece of a sawn rafter still carries this end of a pair, although the piece
    /// with the key was deleted: the one in which the bolts of the roof sit. A timber that somebody
    /// drew in the line of the rafter has none.
    fn is_carried(
        &self,
        (own, model): (&Construction, &Model),
        (site, end): (&TieSite, usize),
        [rafter, board]: [&Member; 2],
    ) -> bool {
        let (Some(pins), Some(at)) = (site.axes.get(end), ["start", "end"].get(end)) else {
            return false;
        };
        if pins.is_empty() {
            return false;
        }
        let frame = rafter.frame;
        let middle = meeting(rafter, board);
        let reaches = |id: &ElementId| {
            let Some(piece) = model.element(*id) else {
                return false;
            };
            Self::continuations(&[piece], rafter, None, rafter.length).any(|(from, piece)| {
                let pins = pins.iter().map(|pin| frame.point_to_local(*pin).x);
                let mut places = pins.chain([middle]);
                places.all(|x| x >= from.x && x <= from.x + piece.length)
            })
        };
        let row = self.relative(site.key);
        (1..=pins.len()).all(|n| {
            let key = format!("r{}/{row}/bolt/{at}/{n}", self.number);
            let bolt = own.joint(&key).and_then(|id| model.joint(id));
            bolt.is_some_and(|bolt| bolt.params.elements().iter().any(reaches))
        })
    }

    /// Whether a rafter that is there was sawn off and does not get to the board, nor another piece in its line or in
    /// that of the roof, whatever became of its foot. One that was turned by hand is left to whoever did it.
    fn stops_short(host: &Element, model: &Model, [rafter, board]: [&Member; 2]) -> bool {
        let frame = rafter.frame;
        let place = |piece: &Element| {
            let along = piece.frame.x().distance(frame.x()) <= 1e-9;
            along.then(|| frame.point_to_local(piece.frame.origin()))
        };
        let Some(own) = place(host).filter(|_| host.section().is_some()) else {
            return false;
        };
        let middle = meeting(rafter, board);
        let reaches = |piece: &Element| {
            place(piece).is_some_and(|at| {
                let is_beside = (at.y - own.y).hypot(at.z - own.z) <= 0.001;
                let is_planned = at.y.abs() <= rafter.section.width / 2.0
                    && at.z.abs() <= rafter.section.height / 2.0;
                (is_beside || is_planned)
                    && piece.section().is_some()
                    && (at.x..=at.x + piece.length()).contains(&middle)
            })
        };
        !reaches(host) && !model.elements().any(|(_, piece)| reaches(piece))
    }

    pub(super) fn join_ties(&self, framing: &Framing, built: &mut Built) -> Result<(), Message> {
        let Some(ties) = self.rules.collar_ties else {
            return Ok(());
        };
        let TieLayout::New(kind) = ties.layout else {
            if framing
                .members
                .iter()
                .any(|m| matches!(m.key.what, frato_roof::What::CollarTie(_)))
            {
                built.notes.push(unfastened());
            }
            return Ok(());
        };
        let by_key: HashMap<_, _> = framing
            .members
            .iter()
            .enumerate()
            .map(|(i, m)| (m.key, (ElementId(i as u64), m)))
            .collect();
        let member = |key: &Key| {
            by_key
                .get(key)
                .copied()
                .ok_or_else(|| self.refusal(RoofError::Unsolved))
        };
        let blocked: BTreeSet<_> = self.blocked_ties.iter().collect();
        let mut removed = BTreeSet::new();
        let mut count = 0;
        'station: for site in &framing.tie_sites {
            let row = self.relative(site.key);
            let base = format!("r{}/{row}", self.number);
            let omit = |removed: &mut BTreeSet<String>| {
                for key in &site.boards {
                    removed.insert(self.part_key(*key));
                }
            };
            if blocked.contains(&row) {
                omit(&mut removed);
                continue;
            }
            let Some(first) = site.boards.first() else {
                return Err(self.refusal(RoofError::Unsolved));
            };
            let (guest, board) = member(first)?;
            let h = board.section.height;
            if let TieKind::Pair {
                diameter,
                setback,
                bolts,
                ..
            } = kind
                && bolts > 0
            {
                let actual = self.rules.rafter.height / 2.0 - setback;
                let needed = ThreadSize::of(diameter).washer.diameter / 2.0;
                if actual < needed {
                    omit(&mut removed);
                    built.notes.push(self.omitted(
                        site,
                        &format!("washer seat {actual:.2} mm, need {needed:.2} mm"),
                        &format!("Scheibenauflage {actual:.2} mm, nötig {needed:.2} mm"),
                    ));
                    continue;
                }
            }
            for ((host, pins), at) in site.hosts.iter().zip(&site.axes).zip(["start", "end"]) {
                let (id, rafter) = member(host)?;
                match kind {
                    TieKind::Pair { diameter, .. } => {
                        let Some(last) = site.boards.last() else {
                            return Err(self.refusal(RoofError::Unsolved));
                        };
                        let (right, _) = member(last)?;
                        let grip = board.section.width + rafter.section.width / 2.0;
                        for (i, axis) in pins.iter().enumerate() {
                            let parts = FastenerParts::new(FastenerKind::Bolt, diameter);
                            let key = format!("{base}/bolt/{at}/{}", i + 1);
                            built.joints.push(fastener(
                                key,
                                board,
                                vec![guest, id, right],
                                parts,
                                *axis - site.direction * grip,
                                site.direction,
                            ));
                        }
                    }
                    TieKind::Between {
                        joint: TieJoint::Tenon,
                        ..
                    } => {
                        let key = format!("{base}/trim/{at}");
                        let Some(entry) = built.joints.iter_mut().find(|j| j.key == key) else {
                            omit(&mut removed);
                            built.notes.push(self.omitted(
                                site,
                                "no shoulder for a tenon",
                                "kein Platz für eine Zapfenbrust",
                            ));
                            continue 'station;
                        };
                        let JointParams::Trim(trim) = &entry.params else {
                            return Err(self.refusal(RoofError::Unsolved));
                        };
                        let tenon = Tenon {
                            guest,
                            host: id,
                            host_face: trim.host_face,
                            guest_end: trim.guest_end,
                            thickness: board.section.width.min(rafter.section.width) / 3.0,
                            width: h / 2.0,
                            length: 40.0_f64.min(rafter.section.height * 0.4),
                            offset_y: 0.0,
                            offset_z: 0.0,
                            play: 0.0,
                            direction: TenonDirection::Axis,
                            shape: TenonShape::Square,
                        };
                        entry.key = format!("{base}/tenon/{at}");
                        entry.params = JointParams::Tenon(tenon);
                    }
                    TieKind::Between {
                        joint: TieJoint::Screws,
                        ..
                    } => {
                        // Drive square to the outer face, through the shoulder centre, leaving 8 mm beyond the tip.
                        let normal = rafter.frame.z();
                        let depth = rafter.section.height;
                        let mut parts = FastenerParts::new(FastenerKind::Screw, 8.0);
                        let length = ((depth + 48.0) / 20.0).ceil() * 20.0;
                        if (length - depth + 8.0) * normal.z > h / 2.0
                            || rafter.section.width < 32.0
                            || board.section.width < 32.0
                        {
                            omit(&mut removed);
                            built.notes.push(self.omitted(
                                site,
                                "not enough wood for screws",
                                "zu wenig Holz für Schrauben",
                            ));
                            continue 'station;
                        }
                        parts.length = Some(length);
                        let axis = board.frame.x();
                        let centre = board.frame.origin()
                            + board.frame.y() * (board.section.width / 2.0)
                            + DVec3::Z * (h / 2.0);
                        let along = normal.dot(rafter.frame.origin() - centre) / normal.dot(axis);
                        let start = centre + axis * along + normal * depth;
                        built.joints.push(fastener(
                            format!("{base}/screw/{at}"),
                            rafter,
                            vec![id, guest],
                            parts,
                            start,
                            -normal,
                        ));
                    }
                    TieKind::Between {
                        joint: TieJoint::None,
                        ..
                    } => {}
                }
            }
            count += 1;
        }
        if !removed.is_empty() {
            built.only(|key| !removed.contains(key), |_| true);
        }
        if count > 0 {
            match kind {
                TieKind::Between {
                    joint: TieJoint::None,
                    ..
                }
                | TieKind::Pair { bolts: 0, .. } => built.notes.push(unfastened()),
                TieKind::Between {
                    joint: TieJoint::Screws,
                    ..
                } if !built.notes.contains(&end_grain()) => built.notes.push(end_grain()),
                _ => {}
            }
        }
        Ok(())
    }
}

fn unfastened() -> Message {
    Message::new(
        "The tie ends are not fastened.",
        "Die Kehlholzenden sind nicht befestigt.",
    )
}

// Parallel patches projected to XY, with the plane's Z intercept. Faces between two
// cells are not exposed: subtract their opposite faces before testing contact.
struct Patch {
    z: f64,
    area: Areas,
}

fn level_faces(wood: &Finished, up: DVec3) -> Vec<Patch> {
    let mut faces = Vec::new();
    for (normal, ring) in wood.cells().flat_map(Convex::faces) {
        if normal.cross(up).length() > 1e-8 {
            continue;
        }
        if let Some(first) = ring.first() {
            let outline: Vec<_> = ring.iter().map(|p| p.truncate()).collect();
            faces.push((first.dot(up) / up.z, normal.dot(up) > 0., outline));
        }
    }
    faces.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut result = Vec::new();
    for group in faces.chunk_by(|a, b| (a.0 - b.0).abs() < 1e-7) {
        let Some((z, ..)) = group.first() else {
            continue;
        };
        let union = |out| {
            Areas::of(
                group
                    .iter()
                    .filter(|(_, side, _)| *side == out)
                    .map(|(_, _, ring)| ring.as_slice()),
            )
        };
        let area = union(true).without(&union(false));
        if !area.is_empty() {
            result.push(Patch { z: *z, area });
        }
    }
    result
}

fn footprint(member: &Member) -> Areas {
    let frame = member.frame;
    let a = frame.origin().truncate();
    let x = frame.x().truncate() * member.length;
    let y = frame.y().truncate() * member.section.width;
    Areas::of([[a, a + x, a + x + y, a + y].as_slice()])
}

fn finished(doc: &Doc, id: ElementId) -> Option<Finished> {
    let timber = doc.model.element(id)?;
    Finished::of(&doc.model.part(id).ok()?, &timber.frame, &Frame::WORLD)
}

struct Support {
    id: ElementId,
    bounds: Aabb,
    tops: std::cell::OnceCell<Vec<Patch>>,
}

struct Seats {
    // The recipe locates the two seat strips, not the height of contact.
    strips: Vec<(usize, Patch)>,
    supports: Vec<Support>,
}

impl Seats {
    fn new(
        framing: &Framing,
        part: impl Fn(Key) -> Option<ElementId>,
        timbers: &[(ElementId, &Element)],
    ) -> Self {
        use frato_roof::Role;
        let mut strips = Vec::new();
        let mut excluded = BTreeSet::new();
        for m in &framing.members {
            if matches!(m.key.what, What::MiddlePurlin(_)) {
                strips.push((
                    m.surface,
                    Patch {
                        z: m.frame.origin().z + m.section.height,
                        area: footprint(m),
                    },
                ));
            }
            if matches!(
                m.role,
                Role::Rafter
                    | Role::HipRafter
                    | Role::RidgeHipRafter
                    | Role::ValleyRafter
                    | Role::SideRafter
                    | Role::DormerRafter
                    | Role::HipJack
                    | Role::ValleyJack
                    | Role::CrippleJack
                    | Role::CollarTie
            ) {
                excluded.extend(part(m.key));
            }
        }
        let supports = timbers
            .iter()
            .filter_map(|&(id, timber)| {
                if excluded.contains(&id) {
                    return None;
                }
                Some(Support {
                    id,
                    bounds: timber.bounds()?,
                    tops: std::cell::OnceCell::new(),
                })
            })
            .collect();
        Self { strips, supports }
    }

    // A packing piece, a lap and the two halves of a sawn purlin all
    // count. Only build the finished body once, and only near a seat.
    fn bearing(&self, doc: &Doc, seat: &Areas, z: f64) -> Areas {
        let Some((low, high)) = seat.bounds() else {
            return Areas::default();
        };
        let mut held = Areas::default();
        for support in &self.supports {
            let b = support.bounds;
            if b.min.z > z
                || b.max.z < z - LEVEL
                || b.min.truncate().cmpge(high).any()
                || b.max.truncate().cmple(low).any()
            {
                continue;
            }
            let tops = support.tops.get_or_init(|| {
                finished(doc, support.id)
                    .map(|wood| level_faces(&wood, DVec3::Z))
                    .unwrap_or_default()
            });
            for top in tops.iter().filter(|top| (top.z - z).abs() <= LEVEL) {
                held = held.with(&seat.within(&top.area));
            }
        }
        held
    }

    fn bears_on_both(&self, doc: &Doc, board: &Board<'_>) -> bool {
        let m = board.member;
        let Some(other) = m.other_surface else {
            return false;
        };
        let height = m.frame.origin().z;
        let feet = match (&board.wood, board.id) {
            (Some(wood), _) => level_faces(wood, -DVec3::Z),
            (None, None) => vec![Patch {
                z: height,
                area: footprint(m),
            }],
            _ => return false,
        };
        [m.surface, other].into_iter().all(|side| {
            let mut held = Areas::default();
            for (_, strip) in self
                .strips
                .iter()
                .filter(|(s, p)| *s == side && (p.z - height).abs() <= LEVEL)
            {
                for foot in &feet {
                    let seat = foot.area.within(&strip.area);
                    held = held.with(&self.bearing(doc, &seat, foot.z));
                    if held.area() > 1.0 {
                        return true;
                    }
                }
            }
            false
        })
    }
}

// As in the framing rule: purlin levels within a hundredth are common.
const LEVEL: f64 = 0.01 + 1e-8;

struct Board<'a> {
    member: &'a Member,
    id: Option<ElementId>,
    wood: Option<Finished>,
    changed: bool,
}

impl<'a> Board<'a> {
    fn new(doc: &Doc, member: &'a Member, id: Option<ElementId>) -> Self {
        let wood = id.and_then(|id| finished(doc, id));
        let changed = id.and_then(|id| doc.model.element(id)).is_some_and(|e| {
            let frame = member.frame;
            !e.frame.origin().abs_diff_eq(frame.origin(), 1e-5)
                || !e.frame.x().abs_diff_eq(frame.x(), 1e-8)
                || !e.frame.y().abs_diff_eq(frame.y(), 1e-8)
                || (e.length() - member.length).abs() > 1e-5
                || e.section().is_some_and(|s| {
                    (s.width() - member.section.width).abs() > 1e-5
                        || (s.height() - member.section.height).abs() > 1e-5
                })
                || wood.as_ref().is_some_and(|wood| {
                    let (lo, hi) = wood.reach(frame.x());
                    hi - lo < member.length - 1e-5
                })
        });
        Self {
            member,
            id,
            wood,
            changed,
        }
    }

    fn warning(
        &self,
        before: &Doc,
        doc: &Doc,
        site: &TieSite,
        other: Option<ElementId>,
        repeat: bool,
    ) -> Option<Message> {
        let id = self.id?;
        let changed = |id| {
            before.model.element(id) != doc.model.element(id)
                || before.model.part(id).ok() != doc.model.part(id).ok()
        };
        if !repeat && !changed(id) && !other.is_some_and(changed) {
            return None;
        }
        let name = doc.model.called(id);
        let n = site.station;
        Some(match other {
            Some(other) => {
                let obstacle = doc.model.called(other);
                Message::new(
                    format!("Station {n}: {name} was changed by hand and hits {obstacle}."),
                    format!("Platz {n}: {name} wurde von Hand geändert und stößt an {obstacle}."),
                )
            }
            None => Message::new(
                format!("Station {n}: {name} was changed by hand and lacks a bearing."),
                format!(
                    "Platz {n}: {name} wurde von Hand geändert und hat nicht an beiden Enden ein Auflager."
                ),
            ),
        })
    }
}

// The linked gable ends below a parallel tie. Even if it has grown up
// through an omitted station, it must let that station come back.
fn yielding_gables(plans: &Plans) -> HashMap<(u32, u32), DVec2> {
    let mut walls = HashMap::new();
    for roof in roofs_of(plans).filter(|r| r.has_tie_rows()) {
        for (index, side) in roof.sides.iter().enumerate() {
            if !side.gable {
                continue;
            }
            for beside in gables::walls_beside(roof, plans, index, 0.0) {
                let wall = beside.wall.id.0;
                if gables::link_of(plans, wall)
                    .is_some_and(|link| link.roof == roof.number && !link.level)
                {
                    walls.insert((roof.number, wall), direction(beside.wall));
                }
            }
        }
    }
    walls
}

struct Obstacle<'a> {
    id: ElementId,
    timber: &'a Element,
    bounds: Aabb,
    gable: Option<DVec2>,
}

// Check retained boards where they ended up, with all their hand cuts.
// Only an absent board (e.g. a previously blocked station) needs the recipe.
fn hits(doc: &Doc, roof: &frato_roof::Roof, seat: &Board<'_>, obstacle: &Obstacle<'_>) -> bool {
    let board = seat.member;
    if obstacle
        .gable
        .is_some_and(|along| along.perp_dot(board.frame.x().truncate()).abs() < 1e-3)
    {
        return false;
    }
    let (id, timber, bounds) = (obstacle.id, obstacle.timber, obstacle.bounds);
    if let Some(kept) = seat.id
        && let Some(element) = doc.model.element(kept)
    {
        if element.bounds().is_some_and(|b| !b.overlaps(&bounds)) {
            return false;
        }
        let Some(wood) = &seat.wood else {
            return true;
        };
        return finished(doc, id).is_none_or(|post| wood.cells().any(|cell| post.overlaps(cell)));
    }
    let frame = board.frame;
    let size = DVec3::new(board.length, board.section.width, board.section.height);
    if frame.origin().z.max(bounds.min.z) + 0.01 >= bounds.max.z.min(frame.origin().z + size.z) {
        return false;
    }
    // A leaning post or beam may reach the board away from either
    // end. Project its whole box before clipping the finished timber.
    let middle = frame.point_to_local(bounds.centre());
    let reach = |axis: DVec3| (bounds.size() * 0.5).dot(axis.abs());
    if middle.x + reach(frame.x()) <= 0.0
        || middle.x - reach(frame.x()) >= size.x
        || middle.y + reach(frame.y()) <= 0.0
        || middle.y - reach(frame.y()) >= size.y
    {
        return false;
    }
    let Some(second) = board.other_surface else {
        return false;
    };
    let Some(mut wood) = Convex::block(DVec3::ZERO, size) else {
        return false;
    };
    for (surface, x) in [(board.surface, 0.0), (second, board.length)] {
        let Some(slope) = roof.surfaces.get(surface) else {
            return false;
        };
        let Ok(plane) = Plane::new(DVec3::X * x, frame.vector_to_local(slope.normal())) else {
            return false;
        };
        let Some(rest) = wood.behind(&plane) else {
            return false;
        };
        wood = rest;
    }
    // Unknown solids are not a safe place to put a tie.
    doc.model
        .part(id)
        .ok()
        .and_then(|part| Finished::of(&part, &timber.frame, &frame))
        .is_none_or(|timber| timber.overlaps(&wood))
}

/// After posts have followed the purlins, still within the edit. Never infer exclusions on load.
pub(crate) fn refresh(
    before: &Doc,
    doc: &mut Doc,
    outcome: &mut Outcome,
) -> Result<(), CommandError> {
    let notes = &mut outcome.notes;
    let mut totals = outcome
        .value
        .get_mut("tie_stations")
        .and_then(Value::as_object_mut);
    let rows = doc.constructions.iter().filter_map(|c| match &c.recipe {
        Recipe::Roof(roof) => Some(roof.has_tie_rows()),
        _ => None,
    });
    let Some(ties) = rows.reduce(|a, b| a || b) else {
        return Ok(());
    };
    // Prune before rebuilding, or the recipe would put deleted parts back.
    // Walls and lining also depend on roofs without ties.
    doc.constructions.prune(&mut doc.model);
    let deleted = doc.constructions.deleted();
    // Removing the last loose piece does not change the set of keys.
    let is_fewer = doc.model.elements().size_hint().0 < before.model.elements().size_hint().0;
    let check_deletions =
        deleted != before.constructions.deleted() || (!deleted.is_empty() && is_fewer);
    if !ties && !check_deletions {
        return Ok(());
    }
    let owned = doc.constructions.units();
    // A panel (including masonry at a gable) is not a timber.
    let timbers: Vec<_> = doc
        .model
        .elements()
        .filter(|(_, e)| e.section().is_some())
        .collect();
    let mut plans = doc.constructions.plans();
    let gables = yielding_gables(&plans);
    let mut changed = false;
    let mut tell = Vec::new();
    change_roofs(&mut plans, |roof| {
        if check_deletions
            && let Some(own) = construction(&doc.constructions, roof.number)
            && roof.remember_deletions(
                deleted.iter().copied(),
                &doc.model,
                own.part_keys().map(|(_, id)| id),
            )
        {
            changed = true;
        }
        if !roof.has_tie_rows() {
            return Ok(());
        }
        let previous = construction(&before.constructions, roof.number);
        let asked = totals
            .as_ref()
            .is_some_and(|map| map.contains_key(&roof.number.to_string()));
        let edited = !matches!(previous.map(|c| &c.recipe), Some(Recipe::Roof(plan)) if plan.as_ref() == roof);
        let pair = roof
            .rules
            .collar_ties
            .filter(|t| matches!(t.layout, TieLayout::New(TieKind::Pair { .. })));
        let on_purlins = pair.is_some_and(|ties| ties.height == TieHeight::Purlin);
        let obstacles: Vec<_> = timbers
            .iter()
            .filter_map(|&(id, timber)| {
                let gable = match owned.get(&id).copied() {
                    Some(("roof", n)) if n == roof.number => return None,
                    Some(("wall", n)) => gables.get(&(roof.number, n)).copied(),
                    _ => None,
                };
                Some(Obstacle {
                    id,
                    timber,
                    bounds: timber.bounds()?,
                    gable,
                })
            })
            .collect();
        let report_only = !asked
            && !edited
            && !on_purlins
            && obstacles.is_empty()
            && roof.blocked_ties.is_empty()
            && deleted.is_empty()
            && !is_fewer;
        if report_only && pair.is_none() {
            return Ok(());
        }
        let whole = roof.whole().map_err(CommandError::Refused)?;
        let framing = roof.output(&whole).map_err(CommandError::Refused)?.framing;
        // Check the bolts at fixed height without starting a rebuild for them.
        if report_only {
            tell.push((roof.number, framing, false));
            return Ok(());
        }
        let by_key: HashMap<_, _> = framing.members.iter().map(|m| (m.key, m)).collect();
        let own = construction(&doc.constructions, roof.number);
        let part = |key| own?.part(&roof.part_key(key));
        let seats = on_purlins.then(|| Seats::new(&framing, part, &timbers));
        let mut blocked = Vec::new();
        let mut reasons = Vec::new();
        for site in &framing.tie_sites {
            let boards = site
                .boards
                .iter()
                .filter(|key| !deleted.contains(roof.part_key(**key).as_str()))
                .filter_map(|key| by_key.get(key))
                .map(|member| Board::new(doc, member, part(member.key)));
            let missing = (0..).zip(&site.hosts).any(|(end, key)| {
                let board = site.boards.first().and_then(|key| by_key.get(key));
                let members = by_key.get(key).zip(board);
                let is_carried = || {
                    own.zip(members).is_some_and(|(own, (rafter, board))| {
                        roof.is_carried((own, &doc.model), (site, end), [rafter, board])
                    })
                };
                deleted.contains(roof.part_key(*key).as_str()) && !is_carried()
            });
            let mut reason = missing
                .then(|| roof.omitted(site, "rafter deleted by hand", "Sparren von Hand gelöscht"));
            let is_short = |key: &Key| {
                let board = site.boards.first().and_then(|key| by_key.get(key));
                let members = by_key.get(key).zip(board);
                let host = part(*key).and_then(|id| doc.model.element(id));
                host.zip(members).is_some_and(|(host, (rafter, board))| {
                    RoofPlan::stops_short(host, &doc.model, [rafter, board])
                })
            };
            if reason.is_none() && site.hosts.iter().any(is_short) {
                reason = Some(roof.omitted(
                    site,
                    "the rafter does not reach it",
                    "der Sparren reicht nicht bis dorthin",
                ));
            }
            let mut warnings = Vec::new();
            for board in boards {
                if reason.is_some() {
                    break;
                }
                let warn = |other| board.warning(before, doc, site, other, asked || edited);
                if seats
                    .as_ref()
                    .is_some_and(|s| !s.bears_on_both(doc, &board))
                {
                    if !board.changed {
                        reason = Some(roof.omitted(
                            site,
                            "no bearing on a middle purlin",
                            "Auflager auf einer Mittelpfette fehlt",
                        ));
                        break;
                    }
                    // Leave room for the next operation, e.g. lowering a
                    // board into a purlin before cutting its notch.
                    warnings.extend(warn(None));
                }
                for other in obstacles
                    .iter()
                    .filter(|other| hits(doc, &whole, &board, other))
                {
                    if board.changed {
                        warnings.extend(warn(Some(other.id)));
                    } else {
                        let name = doc.model.called(other.id);
                        reason = Some(roof.omitted(site, &name, &name));
                        break;
                    }
                }
            }
            if let Some(reason) = reason {
                reasons.push(reason);
                blocked.push(roof.relative(site.key));
            } else {
                notes.extend(warnings);
            }
        }
        let rebuild = roof.blocked_ties != blocked;
        let report = asked
            || edited
            || rebuild
            || framing
                .tie_sites
                .iter()
                .flat_map(|site| &site.boards)
                .any(|&key| previous.and_then(|c| c.part(&roof.part_key(key))) != part(key));
        if rebuild {
            changed = true;
            roof.blocked_ties = blocked;
        }
        if report {
            for note in &framing.notes {
                if matches!(note, frato_roof::Note::TieOmitted { .. }) {
                    reasons.push(roof.remark(note.clone()));
                }
            }
            for reason in reasons {
                if !notes.contains(&reason) {
                    notes.push(reason);
                }
            }
        }
        tell.push((roof.number, framing, report));
        Ok(())
    })?;
    if changed {
        // The second pass repeats the original roof warnings, including
        // every omitted station. Keep the final totals and each warning once.
        let mut final_notes = Vec::new();
        rework(doc, Change::to(plans), &mut final_notes)?;
        let previous: BTreeSet<_> = notes.iter().map(|note| note.en.as_str()).collect();
        final_notes.retain(|note| !previous.contains(note.en.as_str()));
        notes.extend(final_notes);
    }
    for (number, framing, report) in tell {
        if let Some(own) = construction(&doc.constructions, number)
            && let Recipe::Roof(roof) = &own.recipe
        {
            let count = |doc, own| {
                Rows {
                    roof,
                    own,
                    doc,
                    members: framing.members.iter().map(|m| (m.key, m)).collect(),
                }
                .count(&framing)
            };
            let (counts, warnings) = count(doc, own);
            if !report
                && (warnings.is_empty()
                    || construction(&before.constructions, number)
                        .is_some_and(|previous| count(before, previous).1 == warnings))
            {
                continue;
            }
            notes.extend(warnings);
            notes.push(counts.message());
            if let Some(slot) = totals
                .as_deref_mut()
                .and_then(|map| map.get_mut(&number.to_string()))
            {
                let entries = counts
                    .entries()
                    .map(|(n, key, ..)| (key.to_owned(), n.into()))
                    .collect();
                *slot = Value::Object(entries);
            }
        }
    }
    Ok(())
}
