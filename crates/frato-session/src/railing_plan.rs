//! A railing along an edge as a construction: its line, height and rules. What `frato-stair` works out from them becomes
//! elements and joints with the words of a carpenter. See `recipe.rs` and `docs/specs/railing.md`.

use frato_command::{Language, Message, number};
use frato_geom::{DVec2, DVec3};
use frato_stair::{
    Body, Guard, GuardError, GuardNote, GuardOutput, GuardRole, GuardRules, Hand, LineEnd,
};
use frato_timber::{Element, ElementId, JointParams, PlaneCut, Section};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::recipe::{Built, BuiltJoint, BuiltPart, Motion, Numbers};
use crate::roof_plan::{capital, is_word};
use crate::specs::t;

/// Two places closer than this are one, in mm.
const SAME: f64 = 0.5;

/// Where a railing stands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Edge {
    pub line: Vec<DVec2>,
    #[serde(default)]
    pub closed: bool,
    /// The height of the floor.
    pub bottom: f64,
    pub side: Hand,
    #[serde(default)]
    pub ends: [LineEnd; 2],
}

/// The values of one railing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct RailingPlan {
    pub number: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub storey: String,
    /// Of the names that parts get.
    #[serde(default)]
    pub language: Language,
    pub edge: Edge,
    /// The stair around whose opening it stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stair: Option<u32>,
    /// Where there is none, by two distances along the line.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gaps: Vec<[f64; 2]>,
    #[serde(default)]
    pub rules: GuardRules,
    pub material: String,
}

fn refusal(error: &GuardError) -> Message {
    let mut text = Message::new(error.to_string(), error.german());
    if !text.en.ends_with('.') {
        text.en.push('.');
    }
    text.en = capital(&text.en);
    text
}

impl Edge {
    /// How long each straight piece is.
    pub fn lengths(&self) -> Vec<f64> {
        let nexts = self.line.iter().skip(1);
        let nexts = nexts.chain(self.line.first().filter(|_| self.closed));
        let pieces = self.line.iter().zip(nexts);
        pieces.map(|(from, to)| from.distance(*to)).collect()
    }

    /// The way of its longest side, and the way from the railing over the edge.
    pub fn longest_side(&self) -> Option<(DVec3, DVec3)> {
        let nexts = self.line.iter().skip(1);
        let nexts = nexts.chain(self.line.first().filter(|_| self.closed));
        let sides = self.line.iter().zip(nexts).map(|(from, to)| *to - *from);
        let longest = sides.max_by(|a, b| a.length().total_cmp(&b.length()))?;
        let along = longest.normalize_or_zero();
        let away = match self.side {
            Hand::Left => -along.perp(),
            Hand::Right => along.perp(),
        };
        Some((along.extend(0.0), away.extend(0.0)))
    }

    /// Whether both are in the same place, but for less than anybody measures.
    pub fn is_like(&self, other: &Self) -> bool {
        let mut points = self.line.iter().zip(&other.line);
        let by = |end: LineEnd| match end {
            LineEnd::Post => None,
            LineEnd::Held { by } => Some(by),
        };
        let mut ends = self.ends.iter().zip(&other.ends);
        self.line.len() == other.line.len()
            && points.all(|(a, b)| a.distance(*b) < SAME)
            && ends.all(|(a, b)| match (by(*a), by(*b)) {
                (Some(a), Some(b)) => (a - b).abs() < SAME,
                (a, b) => a == b,
            })
            && (self.closed, self.side) == (other.closed, other.side)
            && (self.bottom - other.bottom).abs() < SAME
    }

    /// Whether its pieces are as long as those of the other one, so that distances along it mean the same.
    pub fn runs_like(&self, other: &Self) -> bool {
        let (own, others) = (self.lengths(), other.lengths());
        let mut pieces = own.iter().zip(&others);
        own.len() == others.len() && pieces.all(|(a, b)| (a - b).abs() < SAME)
    }
}

impl RailingPlan {
    /// The name the user gave the railing, or its number.
    pub fn title(&self, language: Language) -> String {
        if self.name.is_empty() {
            let word = t("Guardrail", "Umwehrung").get(language);
            format!("{word} {}", self.number)
        } else {
            self.name.clone()
        }
    }

    /// The key of a part in the drawing, from that in `frato-stair`.
    pub fn key(&self, part: &str) -> String {
        format!("rl{}/{part}", self.number)
    }

    fn guard(&self) -> Guard {
        Guard {
            line: self.edge.line.clone(),
            closed: self.edge.closed,
            bottom: self.edge.bottom,
            side: self.edge.side,
            gates: self.gaps.clone(),
            ends: self.edge.ends,
            rules: self.rules,
        }
    }

    /// The railing worked out.
    pub fn output(&self) -> Result<GuardOutput, Message> {
        self.guard().build().map_err(|error| refusal(&error))
    }

    /// Whether a gap cannot be where it is told to.
    pub fn is_gap_misplaced(&self) -> bool {
        matches!(
            self.guard().build(),
            Err(GuardError::Gate { .. }
                | GuardError::GateAtCorner { .. }
                | GuardError::GateNearPost { .. })
        )
    }

    pub fn build(&self) -> Result<Built, Message> {
        // A file may hold anything.
        if !is_word(&self.name) || !is_word(&self.material) {
            return Err(Message::new(
                "The values of the railing do not fit together.",
                "Die Werte der Umwehrung passen nicht zusammen.",
            ));
        }
        let output = self.output()?;
        let group = self.title(self.language);
        let mut built = Built::default();
        for (index, part) in output.parts.iter().enumerate() {
            let Body::Timber {
                length,
                width,
                height,
                cuts,
            } = &part.body
            else {
                continue;
            };
            let section = Section::Rect {
                width: *width,
                height: *height,
            };
            let made = Element::beam(part.frame, section, *length);
            let mut element = made.map_err(|error| Message::from(&error))?;
            let attributes = &mut element.attributes;
            attributes.name = match self.language {
                Language::English => capital(part.role.name()),
                Language::German => part.role.german().to_owned(),
            };
            attributes.group.clone_from(&group);
            attributes.subgroup = match part.role {
                GuardRole::Post => t("Posts", "Pfosten"),
                _ => t("Railing", "Geländer"),
            }
            .get(self.language)
            .to_owned();
            attributes.material.clone_from(&self.material);
            built.parts.push(BuiltPart {
                key: self.key(&part.key),
                element,
                anchor: part.anchor,
                hold: DVec2::splat(0.5),
                run: None,
            });
            built.joints.extend(cuts.iter().map(|cut| BuiltJoint {
                key: self.key(&format!("{}/cut/{}", part.key, cut.key)),
                params: JointParams::PlaneCut(PlaneCut {
                    element: ElementId(index as u64),
                    point: cut.point,
                    normal: cut.normal,
                    keep: cut.point - cut.normal * 100.0,
                }),
            }));
        }
        built.notes = output.notes.iter().map(remark).collect();
        Ok(built)
    }

    /// True if a key such as `rl1/corner2/post` or `rl1/leg1/rail1` is one of this railing.
    pub fn owns(&self, key: &str) -> bool {
        let railing = key.split_once('/').and_then(|(railing, _)| {
            let number = railing.strip_prefix("rl")?;
            number.parse::<u32>().ok()
        });
        railing == Some(self.number)
    }

    /// A copy belongs to the copy of the stair, and without one to none.
    pub fn renumbered(&self, numbers: &Numbers) -> Self {
        let number = numbers.get(&("railing", self.number)).copied();
        let stair = |stair| numbers.get(&("stair", stair)).copied();
        Self {
            number: number.unwrap_or(self.number),
            stair: self.stair.and_then(stair),
            ..self.clone()
        }
    }

    pub fn moved(&self, motion: &Motion) -> Option<Self> {
        let line = self.edge.line.iter().map(|point| motion.in_plan(*point));
        Some(Self {
            edge: Edge {
                line: line.collect::<Option<_>>()?,
                bottom: self.edge.bottom + motion.up(),
                ..self.edge.clone()
            },
            ..self.clone()
        })
    }

    /// What a carpenter wants to know first.
    pub fn measures(&self) -> Result<Map<String, Value>, Message> {
        let is = self.output()?.measures;
        let mut out = Map::new();
        out.insert("length".into(), json!(is.length));
        out.insert("posts_in_all".into(), json!(is.posts));
        out.insert("infill_parts".into(), json!(is.infill));
        out.insert("widest_gap".into(), json!(is.gap));
        out.insert("widest_spacing".into(), json!(is.spacing));
        Ok(out)
    }

    /// The values as they are stored, with the measures.
    pub fn view(&self) -> Value {
        let mut view = json!(self);
        let Some(object) = view.as_object_mut() else {
            return view;
        };
        object.insert("name".into(), json!(self.title(self.language)));
        let language = t("en", "de").get(self.language);
        object.insert("language".into(), json!(language));
        // As the commands call and take them.
        object.insert("rail_height".into(), json!(self.rules.height));
        object.insert("level".into(), json!(self.edge.bottom));
        let gaps = self.gaps.iter().map(|[from, to]| format!("{from};{to}"));
        object.insert("gaps".into(), json!(gaps.collect::<Vec<_>>().join(" ")));
        // It was worked out before.
        object.extend(self.measures().unwrap_or_default());
        view
    }
}

/// Says what is not as the rules ask. The railing is built all the same.
fn remark(note: &GuardNote) -> Message {
    let both = |value: f64| [Language::English, Language::German].map(|l| number(value, 0, l));
    match *note {
        GuardNote::LongRail { length, longest } => {
            let ([en, de], [most, meist]) = (both(length), both(longest));
            Message::new(
                format!(
                    "A handrail is {en} mm long and the longest piece {most} mm: there is no post nearer over which it could be joined."
                ),
                format!(
                    "Ein Handlauf ist {de} mm lang, das längste Stück aber {meist} mm: Näher steht kein Pfosten, über dem er gestoßen werden könnte."
                ),
            )
        }
        GuardNote::WideGap { gap, widest } => {
            let ([en, de], [most, meist]) = (both(gap), both(widest));
            Message::new(
                format!(
                    "An opening of {en} mm stays beside the post at a sharp corner, {most} mm are allowed: the infill is too thick to stand nearer to it."
                ),
                format!(
                    "Neben dem Pfosten an einer spitzen Ecke bleibt eine Öffnung von {de} mm, erlaubt sind {meist} mm: Die Füllung ist zu dick, um näher an ihm zu stehen."
                ),
            )
        }
    }
}
