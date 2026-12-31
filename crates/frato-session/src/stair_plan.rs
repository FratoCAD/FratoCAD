//! A timber stair as a construction: its place, height, steps and rules. What `frato-stair` works out
//! from them becomes elements and joints with the words a joiner uses. See `recipe.rs`.

use frato_command::{Language, Message, number};
use frato_geom::{DVec2, Region};
use frato_stair::{
    Body, Form, Goings, Limits, Note, Rises, Role, Rules, SeatKind, Side, Stair, StairError,
    StairOutput,
};
use frato_timber::{
    Birdsmouth, Element, ElementId, Face, JointParams, ModelError, Notch, PlaneCut, Recess,
    RecessSide, Section,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::former::beginning;
use crate::recipe::{Built, BuiltJoint, BuiltPart, Motion, Numbers};
use crate::roof_plan::{capital, is_word};
use crate::specs::t;

/// The values of one stair.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct StairPlan {
    pub number: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub storey: String,
    /// Of the names that parts get. They are data of the drawing, not of the window.
    #[serde(default)]
    pub language: Language,
    /// The front edge of the first step, on the line of the stair.
    pub start: DVec2,
    /// The way up.
    pub along: DVec2,
    /// Where the stair lies, seen along its line.
    #[serde(default)]
    pub side: Side,
    /// The height of the lower floor.
    pub bottom: f64,
    /// From floor to floor.
    pub height: f64,
    #[serde(default)]
    pub rises: Rises,
    #[serde(default)]
    pub goings: Goings,
    #[serde(default, skip_serializing_if = "is_straight")]
    pub form: Form,
    #[serde(default)]
    pub rules: Rules,
    #[serde(default)]
    pub limits: Limits,
    pub material: String,
}

fn is_straight(form: &Form) -> bool {
    *form == Form::Straight
}

fn refusal(error: &StairError) -> Message {
    Message::new(error.to_string(), error.german())
}

/// Whether a joint takes a loose wedge off a post or a string beside a riser. It names only that timber.
pub(crate) fn is_wedge(joint: &str) -> bool {
    joint.ends_with("/wedge") && beginning(joint, 2).contains("/riser")
}

/// The keys of the riser and of the treads below and above it, whose housings leave that wedge without hold, and of the
/// timber within the stair. Over the last riser there is the tread on the upper floor.
pub(crate) fn around_wedge(joint: &str) -> Option<([String; 4], &str)> {
    let (stair, rest) = joint.strip_suffix("/wedge")?.split_once("/riser")?;
    let (step, host) = rest.split_once('/')?;
    let step: u32 = step.parse().ok()?;
    let tread = |step: u32| format!("{stair}/tread{step}");
    let around = [
        format!("{stair}/riser{step}"),
        tread(step.saturating_sub(1)),
        tread(step),
        format!("{stair}/exit"),
    ];
    Some((around, host))
}

impl StairPlan {
    /// The name the user gave the stair, or its number.
    pub fn title(&self, language: Language) -> String {
        if self.name.is_empty() {
            format!("{} {}", t("Stair", "Treppe").get(language), self.number)
        } else {
            self.name.clone()
        }
    }

    /// The height of the upper floor.
    pub fn top(&self) -> f64 {
        self.bottom + self.height
    }

    /// Where the first flight ends in plan if it runs on to the top.
    pub fn end(&self) -> DVec2 {
        let run = frato_stair::measures(&self.stair()).map_or(0.0, |is| is.run);
        self.start + self.along.normalize_or_zero() * run
    }

    /// The number of rises and how high each is.
    pub fn steps(&self) -> Result<(u32, f64), Message> {
        let is = frato_stair::measures(&self.stair()).map_err(|error| refusal(&error))?;
        Ok((is.rises, is.rise))
    }

    /// The key of a part in the drawing, from that in `frato-stair`.
    pub fn key(&self, part: &str) -> String {
        format!("st{}/{part}", self.number)
    }

    /// The stair worked out.
    pub fn output(&self) -> Result<StairOutput, Message> {
        frato_stair::build(&self.stair()).map_err(|error| refusal(&error))
    }

    fn stair(&self) -> Stair {
        Stair {
            start: self.start,
            along: self.along,
            side: self.side,
            bottom: self.bottom,
            height: self.height,
            rises: self.rises,
            goings: self.goings,
            form: self.form,
            rules: self.rules,
            limits: self.limits,
        }
    }

    pub fn build(&self) -> Result<Built, Message> {
        // A file may hold anything.
        if !is_word(&self.name) || !is_word(&self.material) {
            return Err(Message::new(
                "The values of the stair do not fit together.",
                "Die Werte der Treppe passen nicht zusammen.",
            ));
        }
        let output = self.output()?;
        let key = |rest: &str| self.key(rest);
        let group = self.title(self.language);
        let mut built = Built::default();
        for (index, member) in output.members.iter().enumerate() {
            let (made, cuts) = match &member.body {
                Body::Timber {
                    length,
                    width,
                    height,
                    cuts,
                } => {
                    let (width, height) = (*width, *height);
                    let section = Section::Rect { width, height };
                    let beam = Element::beam(member.frame, section, *length);
                    (beam, cuts.as_slice())
                }
                Body::Board { outline, thickness } => {
                    let outline = Region::new(outline.clone(), Vec::new());
                    let panel = outline
                        .map_err(ModelError::from)
                        .and_then(|outline| Element::panel(member.frame, outline, *thickness));
                    (panel, [].as_slice())
                }
            };
            let mut element = made.map_err(|error| Message::from(&error))?;
            let attributes = &mut element.attributes;
            attributes.name = match self.language {
                Language::English => capital(member.role.name()),
                Language::German => member.role.german().to_owned(),
            };
            attributes.group.clone_from(&group);
            attributes.subgroup = self.subgroup(member.role).to_owned();
            attributes.material.clone_from(&self.material);
            built.parts.push(BuiltPart {
                key: key(&member.key),
                element,
                anchor: output.frame,
                hold: DVec2::ZERO,
                run: None,
            });
            built.joints.extend(cuts.iter().map(|cut| BuiltJoint {
                key: key(&format!("{}/cut/{}", member.key, cut.key)),
                params: JointParams::PlaneCut(PlaneCut {
                    element: ElementId(index as u64),
                    point: cut.point,
                    normal: cut.normal,
                    keep: cut.point - cut.normal * 100.0,
                }),
            }));
        }
        built
            .joints
            .extend(output.seats.iter().map(|seat| BuiltJoint {
                key: key(&seat.key),
                params: match seat.kind {
                    SeatKind::Housed => JointParams::Notch(Notch {
                        hosts: vec![ElementId(seat.host as u64)],
                        guests: vec![ElementId(seat.guest as u64)],
                        clearance: 0.0,
                    }),
                    SeatKind::Lying => JointParams::Birdsmouth(Birdsmouth {
                        rafter: ElementId(seat.host as u64),
                        purlin: ElementId(seat.guest as u64),
                        seat: Face::ZMin,
                        heel: Face::YMax,
                        max_depth: None,
                    }),
                },
            }));
        built.joints.extend(output.loose.iter().map(|wedge| {
            BuiltJoint {
                key: key(&wedge.key),
                params: JointParams::Recess(Recess {
                    element: ElementId(wedge.host as u64),
                    sides: wedge
                        .sides
                        .map(|(point, away)| RecessSide { point, away })
                        .to_vec(),
                    counted: None,
                }),
            }
        }));
        built.notes = output.notes.iter().map(remark).collect();
        Ok(built)
    }

    fn subgroup(&self, role: Role) -> &'static str {
        let words = match role {
            Role::LeftString | Role::RightString => t("Strings", "Wangen"),
            Role::Tread | Role::Riser | Role::Exit => t("Steps", "Stufen"),
            // In a corner of winding steps a post stands without a landing.
            Role::Post if !matches!(self.form, Form::Landing(_)) => t("Posts", "Pfosten"),
            Role::FootPost | Role::HeadPost => t("Posts", "Pfosten"),
            Role::Post | Role::LandingBeam | Role::Landing => t("Landing", "Podest"),
            Role::Handrail | Role::Baluster => t("Railing", "Geländer"),
        };
        words.get(self.language)
    }

    /// True if a key such as `st1/tread4` or `st1/flight1/left` is one of this stair.
    pub fn owns(&self, key: &str) -> bool {
        let stair = key.split_once('/').and_then(|(stair, _)| {
            let number = stair.strip_prefix("st")?;
            number.parse::<u32>().ok()
        });
        stair == Some(self.number)
    }

    pub fn renumbered(&self, numbers: &Numbers) -> Self {
        let number = numbers.get(&("stair", self.number)).copied();
        Self {
            number: number.unwrap_or(self.number),
            ..self.clone()
        }
    }

    pub fn moved(&self, motion: &Motion) -> Option<Self> {
        let origin = motion.in_plan(DVec2::ZERO)?;
        let up = motion.up();
        Some(Self {
            start: motion.in_plan(self.start)?,
            along: motion.in_plan(self.along)? - origin,
            bottom: self.bottom + up,
            ..self.clone()
        })
    }

    /// What a joiner wants to know first: the steps, and how much room the stair takes.
    pub fn measures(&self) -> Result<Map<String, Value>, Message> {
        let is = frato_stair::measures(&self.stair()).map_err(|error| refusal(&error))?;
        let mut out = Map::new();
        out.insert("steps".into(), json!(is.rises));
        let form = match self.form {
            Form::Straight => "straight",
            Form::Landing(turn) if turn.half => "half_landing",
            Form::Landing(_) => "quarter_landing",
            Form::Winding(winders) if winders.half => "half_winding",
            Form::Winding(_) => "quarter_winding",
        };
        out.insert("form".into(), json!(form));
        if let (Form::Winding(winders), Some(inner)) = (self.form, is.inner) {
            out.insert("turn".into(), json!(winders.hand));
            out.insert("inner_going".into(), json!(inner));
            if let Some(clear) = is.clear {
                out.insert("post_going".into(), json!(clear));
            }
        }
        if let (Form::Landing(turn), Some(first)) = (self.form, is.first) {
            out.insert("turn".into(), json!(turn.hand));
            out.insert("first".into(), json!(first));
            let level = self.bottom + f64::from(first) * is.rise;
            out.insert("landing".into(), json!(level));
        }
        for (name, value) in [
            ("rise", is.rise),
            ("going", is.going),
            ("run", is.run),
            ("stride", is.stride),
            ("pitch", is.pitch),
            ("string_width", is.string_width),
            ("outer_width", is.outer_width),
            ("length", is.length),
            ("breadth", is.breadth),
            ("top", self.top()),
        ] {
            out.insert(name.into(), json!(value));
        }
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
        // A stair of the drawing was worked out before.
        object.extend(self.measures().unwrap_or_default());
        view
    }
}

/// Says which limit the steps miss. The stair is built all the same.
fn remark(note: &Note) -> Message {
    let both = |value: f64| {
        let digits = usize::from((value - value.round()).abs() >= 0.05);
        [Language::English, Language::German].map(|language| number(value, digits, language))
    };
    let range = |least: f64, most: f64| {
        let ([low, tief], [high, hoch]) = (both(least), both(most));
        (format!("{low} to {high}"), format!("{tief} bis {hoch}"))
    };
    match *note {
        Note::Rise { rise, least, most } => {
            let ([en, de], (range, bereich)) = (both(rise), range(least, most));
            Message::new(
                format!("The rise is {en} mm; the limits are {range} mm."),
                format!("Die Steigung beträgt {de} mm, die Grenzwerte sind {bereich} mm."),
            )
        }
        Note::Going { going, least } => {
            let ([en, de], [low, tief]) = (both(going), both(least));
            Message::new(
                format!("The going is {en} mm; it should be at least {low} mm."),
                format!("Der Auftritt beträgt {de} mm, mindestens {tief} mm sollten es sein."),
            )
        }
        Note::Stride {
            stride,
            least,
            most,
        } => {
            let ([en, de], (range, bereich)) = (both(stride), range(least, most));
            Message::new(
                format!("Two rises and a going make {en} mm; comfortable are {range} mm."),
                format!(
                    "Das Schrittmaß aus zwei Steigungen und einem Auftritt beträgt {de} mm, bequem sind {bereich} mm."
                ),
            )
        }
        Note::Width { width, least } => {
            let ([en, de], [low, tief]) = (both(width), both(least));
            Message::new(
                format!("The stair is {en} mm wide; it should be at least {low} mm."),
                format!("Die Laufbreite beträgt {de} mm, mindestens {tief} mm sollten es sein."),
            )
        }
        Note::Inner {
            going,
            clear,
            least,
        } => {
            let ([en, de], [low, tief]) = (both(going), both(least));
            let Some([post, pfosten]) = clear.map(both) else {
                return Message::new(
                    format!(
                        "The narrowest step is {en} mm deep at the inner strings; it should be at least {low} mm."
                    ),
                    format!(
                        "Die schmalste Stufe hat an der Innenwange {de} mm Auftritt, mindestens {tief} mm sollten es sein."
                    ),
                );
            };
            Message::new(
                format!(
                    "The narrowest step is {en} mm deep at the inner strings and {post} mm beside the post; at the strings it should be at least {low} mm."
                ),
                format!(
                    "Die schmalste Stufe hat an der Innenwange {de} mm Auftritt, neben dem Pfosten {pfosten} mm. An der Innenwange sollten es mindestens {tief} mm sein."
                ),
            )
        }
        Note::Blunt { ref risers, lower } => {
            let numbers = |and: &str| {
                let all: Vec<String> = risers.iter().map(u32::to_string).collect();
                match all.split_last() {
                    Some((last, first)) if !first.is_empty() => {
                        format!("{} {and} {last}", first.join(", "))
                    }
                    _ => all.concat(),
                }
            };
            let ([low, tief], en, de) = (both(lower), numbers("and"), numbers("und"));
            if risers.len() == 1 {
                return Message::new(
                    format!(
                        "Riser {en} is {low} mm lower than usual over its whole length, and the tread above it gets no groove: in the corner the next riser begins there already."
                    ),
                    format!(
                        "Setzstufe {de} ist auf ganzer Länge {tief} mm niedriger als sonst, und die Trittstufe darüber bekommt keine Nut: In der Ecke beginnt dort schon die nächste Setzstufe."
                    ),
                );
            }
            Message::new(
                format!(
                    "Risers {en} are {low} mm lower than usual over their whole length, and the treads above them get no groove: in the corners the next risers begin there already."
                ),
                format!(
                    "Die Setzstufen {de} sind auf ganzer Länge {tief} mm niedriger als sonst, und die Trittstufen darüber bekommen keine Nut: In den Ecken beginnt dort schon jeweils die nächste Setzstufe."
                ),
            )
        }
        Note::Flight { rises, most } => Message::new(
            format!("A flight has {rises} rises; after {most} there should be a landing."),
            format!("Ein Lauf hat {rises} Steigungen, nach {most} sollte ein Podest kommen."),
        ),
    }
}
