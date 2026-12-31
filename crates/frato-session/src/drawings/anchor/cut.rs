//! A corner of one cut. No distance or old point can take its place.

use frato_command::{Message, Text};
use frato_drawing::{CornerKey, Feature, MadeBy, PlanPart};
use frato_geom::{DVec3, Shape};
use frato_timber::{ElementId, Face, JointId, JointParams, Kind, Model, Section};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Away, Scene};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Cut {
    pub element: u64,
    pub joint: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partner: Option<u64>,
    pub role: u32,
    pub faces: Vec<String>,
    pub sides: Vec<String>,
}

impl Cut {
    pub(super) fn read(value: &Value) -> Option<Self> {
        if Self::damaged(value) {
            return None;
        }
        let cut = Self::deserialize(value).ok()?;
        // Never translate new vocabulary on a mirror or a change of axes.
        let side =
            |word: &str| matches!(word, "start" | "end" | "front" | "back" | "under" | "top");
        let known = |word: &str| {
            let word = word.strip_prefix("was-").unwrap_or(word);
            word == "plane"
                || word.strip_prefix("to-").is_some_and(|tail| {
                    tail.split('-')
                        .all(|piece| side(piece) || piece == "straight")
                })
        };
        (cut.faces.iter().all(|word| known(word)) && cut.sides.iter().all(|word| side(word)))
            .then_some(cut)
    }

    /// Missing entries and new words may be a newer form. As with side, keep
    /// these asleep, but never let damage fall through to a place beside them.
    pub(super) fn damaged(value: &Value) -> bool {
        let Some(map) = value.as_object() else {
            return true;
        };
        let wrong_id = |v: &Value| v.as_u64().is_none_or(|id| id == 0);
        if ["element", "joint", "partner"]
            .iter()
            .any(|key| map.get(*key).is_some_and(wrong_id))
            || map
                .get("role")
                .is_some_and(|v| v.as_u64().is_none_or(|n| u32::try_from(n).is_err()))
        {
            return true;
        }
        let mut count = 0;
        for key in ["faces", "sides"] {
            let Some(list) = map.get(key) else { continue };
            let Some(list) = list.as_array() else {
                return true;
            };
            if !(1..=2).contains(&list.len())
                || list.iter().any(|v| {
                    v.as_str()
                        .is_none_or(|word| word.is_empty() || word.len() > 128)
                })
            {
                return true;
            }
            count += list.len();
        }
        map.contains_key("faces") && map.contains_key("sides") && count != 3
    }

    pub(super) fn is_sound(&self) -> bool {
        self.faces.len() + self.sides.len() == 3 && !self.faces.is_empty() && !self.sides.is_empty()
    }

    pub fn key(&self) -> CornerKey {
        CornerKey {
            maker: self.maker(),
            faces: self.faces.clone(),
            sides: self.sides.clone(),
        }
    }

    pub fn turn(&mut self, next: Option<CornerKey>) {
        if let Some(key) = next {
            self.faces = key.faces;
            self.sides = key.sides;
        } else if let Some(word) = self.faces.first_mut()
            && !word.starts_with("was-")
            && word.len() <= 124
        {
            *word = format!("was-{word}");
        }
    }

    fn maker(&self) -> MadeBy {
        MadeBy {
            joint: self.joint,
            partner: self.partner,
            role: self.role,
        }
    }

    pub(super) fn now(&self, scene: Scene<'_>) -> Result<DVec3, Away> {
        let missing = Away::Cut {
            element: self.element,
            joint: self.joint,
        };
        let part = scene
            .plan
            .input()
            .parts
            .iter()
            .find(|p| p.id == self.element)
            .ok_or(missing)?;
        let point = self.position(scene.corners(part)).ok_or(missing)?;
        scene
            .plan
            .sees_corner(scene.view, self.element, point)
            .then_some(point)
            .ok_or(missing)
    }

    pub(super) fn said(&self, model: &Model) -> Message {
        let name = model
            .joint(JointId(self.joint))
            .map(|j| crate::joints::describe(model, &j.params).label)
            .unwrap_or(Text::new("Cut", "Bearbeitung"));
        let part = model.called(ElementId(self.element));
        let joint = self.joint;
        let mut en = format!("{} of joint #{joint} on {part}", name.en);
        let mut de = format!("{} der Verbindung #{joint} an {part}", name.de);
        for face in &self.faces {
            let Some(words) = face.strip_prefix("to-") else {
                continue;
            };
            let mut sides = Vec::new();
            for word in words.split('-') {
                sides.push(match word {
                    "start" => ("start", "zum Anfang"),
                    "end" => ("end", "zum Ende"),
                    "front" => ("front", "nach vorn"),
                    "back" => ("back", "nach hinten"),
                    "under" => ("underside", "nach unten"),
                    "top" => ("top", "nach oben"),
                    _ => continue,
                });
            }
            let (english, german): (Vec<_>, Vec<_>) = sides.into_iter().unzip();
            en.push_str(&format!(", face to the {}", english.join(" and ")));
            de.push_str(&format!(", Fläche {}", german.join(" und ")));
        }
        Message::new(en, de)
    }
}

fn timber(model: &Model, id: u64) -> bool {
    model.element(ElementId(id)).is_some_and(|e| {
        matches!(
            e.kind,
            Kind::Beam {
                section: Section::Rect { .. },
                ..
            }
        )
    })
}

/// Real tool sides only. The opposite faces used to close an open wedge at
/// infinity do not describe the purlin. A third working cheek makes a block.
fn directions(
    model: &Model,
    part: &PlanPart,
    feature: &Feature,
    maker: MadeBy,
) -> Option<Vec<DVec3>> {
    let joint = model.joint(JointId(maker.joint))?;
    match &joint.params {
        JointParams::Recess(own) => Some(
            own.sides
                .iter()
                .map(|s| s.away.normalize_or_zero())
                .collect(),
        ),
        JointParams::Birdsmouth(own) => {
            let beam = model.element(own.purlin)?;
            let into = |face| {
                let out = match face {
                    Face::XMin => DVec3::NEG_X,
                    Face::XMax => DVec3::X,
                    Face::YMin => DVec3::NEG_Y,
                    Face::YMax => DVec3::Y,
                    Face::ZMin => DVec3::NEG_Z,
                    Face::ZMax => DVec3::Z,
                };
                part.frame.vector_to_local(beam.frame.vector_to_world(-out))
            };
            let mut all = vec![into(own.heel), into(own.seat)];
            if matches!(feature, Feature::Removed(Shape::Block { .. })) {
                all.push(into(own.heel.opposite()));
            }
            Some(all)
        }
        JointParams::Notch(_) if timber(model, maker.partner?) => Some(Vec::new()),
        JointParams::EndCut(_)
        | JointParams::PlaneCut(_)
        | JointParams::RidgeCut(_)
        | JointParams::Trim(_) => Some(Vec::new()),
        _ => None,
    }
}

impl<'a> Scene<'a> {
    fn corners(self, part: &PlanPart) -> &'a [(Cut, DVec3)] {
        let Some(cell) = self.origins.corners.get(&part.id) else {
            return &[];
        };
        cell.found.get_or_init(|| {
            let makers = self.origins.makers.get(&part.id).into_iter().flatten();
            corners_on(self.model, part, cell.ends, makers)
        })
    }

    pub(in crate::drawings) fn cut_at(self, point: DVec3, toward: DVec3) -> Option<Cut> {
        let input = self.plan.input();
        if self.origins.walls.is_some() || (input.part.is_none() && toward.z.abs() > 1e-6) {
            return None;
        }
        let mut picks = Vec::new();
        for part in &input.parts {
            if !self.origins.corners.contains_key(&part.id) {
                continue;
            }
            let local = part.frame.point_to_local(point);
            let way = part.frame.vector_to_local(toward);
            let mut ends = part
                .mesh
                .edges
                .iter()
                .flat_map(|line| [line.first(), line.last()])
                .flatten();
            if !ends.any(|end| (*end - local).reject_from(way).length() <= 0.51) {
                continue;
            }
            for (cut, at) in self.corners(part) {
                let delta = *at - point;
                let off = delta.reject_from(toward).length();
                if off <= 0.5 && self.plan.sees_corner(self.view, part.id, *at) {
                    picks.push((off, delta.dot(toward), cut));
                }
            }
        }
        picks.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.total_cmp(&a.1)));
        let &(off, depth, cut) = picks.first()?;
        if picks
            .iter()
            .skip(1)
            .any(|(d, z, _)| (d - off).abs() < 0.01 && (z - depth).abs() < 0.01)
        {
            return None;
        }
        Some(cut.clone())
    }
}

fn corners_on<'a>(
    model: &Model,
    part: &PlanPart,
    ends: [f64; 2],
    makers: impl Iterator<Item = &'a MadeBy>,
) -> Vec<(Cut, DVec3)> {
    let mut result = Vec::new();
    if !timber(model, part.id) {
        return result;
    }
    let Some(element) = model.element(ElementId(part.id)) else {
        return result;
    };
    let [start, end] = ends;
    for (index, (feature, &maker)) in part.features.iter().zip(makers).enumerate() {
        let Some(all) = directions(model, part, feature, maker) else {
            continue;
        };
        for own in part.cut_corners(index, &all) {
            let x = element.frame.point_to_local(own.point).x;
            // A plane drawn on an untouched end has removed no wood.
            if let Feature::EndCut(plane) = feature
                && plane.normal().cross(DVec3::X).length() < 1e-9
                && ((start - x).abs() <= 0.01 || (end - x).abs() <= 0.01)
            {
                continue;
            }
            if own.sides.iter().any(|side| match side.as_str() {
                "start" => (start - x).abs() > 0.01,
                "end" => (end - x).abs() > 0.01,
                _ => false,
            }) {
                continue;
            }
            let cut = Cut {
                element: part.id,
                joint: maker.joint,
                partner: maker.partner,
                role: maker.role,
                faces: own.faces,
                sides: own.sides,
            };
            result.push((cut, own.point));
        }
    }
    result
}

impl Cut {
    pub(in crate::drawings) fn on_part(
        &self,
        model: &Model,
        part: &PlanPart,
        ends: [f64; 2],
    ) -> Option<DVec3> {
        let corners = corners_on(model, part, ends, part.made_by.iter().flatten());
        self.position(&corners)
    }

    fn position(&self, corners: &[(Cut, DVec3)]) -> Option<DVec3> {
        let mut found = corners.iter().filter(|(cut, _)| cut == self);
        let (_, point) = found.next()?;
        found.next().is_none().then_some(*point)
    }
}
