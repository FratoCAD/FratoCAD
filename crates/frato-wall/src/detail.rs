//! Rules for single situations of a wall: its ends, corners, tees, openings and plates. A wall may have its
//! own for each; where it has none, [`FramingRules`] say what is done, as they always did.
//! Specification: `docs/specs/details.md`, section 2.

use std::collections::BTreeMap;

use serde::de::value::{Error, StrDeserializer};
use serde::de::{IgnoredAny, IntoDeserializer};
use serde::{Deserialize, Deserializer, Serialize};

use crate::drawn::Drawn;
use crate::model::{FramingRules, Opening, OpeningKind, Wall};

/// A place in a wall that has rules of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Situation {
    /// An end at which no other wall stands, or that stands against another wall.
    End,
    /// Two ends whose bodies lie away from each other, as in the corner of a room.
    Corner,
    /// Two ends whose bodies overlap, as where an L-shaped house turns back.
    InnerCorner,
    /// The end of a wall at the side of another.
    Tee,
    Window,
    Door,
    /// Where a wall is taken apart into elements.
    Joint,
    /// Where a roof is. It stands here because a group has one list of details for a whole house; walls have no
    /// use for it.
    RoofJoint,
    Foot,
    /// The foot of a wall that stands on another wall. There is nothing in it to frame, only to screw.
    OnWall,
    Head,
    /// The timber beside the bottom plate, screwed down to the floor. Its screws are values of [`FootBatten`], so
    /// neither this nor the next one has rules or details.
    BattenFloor,
    /// The same one, screwed level to the bottom plate.
    BattenPlate,
}

/// What the sheets are nailed to behind the end of another wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Backing {
    None,
    /// One stud like all others.
    Upright,
    /// One stud with its wide side along the wall, at the face where the other wall is.
    Flat,
    /// A stud at each edge of the framing of the other wall.
    Pair,
    /// Short timbers between the studs beside the place, at the face where the other wall is.
    Noggings,
}

/// Which wall runs through a corner if nobody says it of the two walls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Runs {
    /// The one that comes first in the list.
    #[default]
    First,
    Longer,
    Shorter,
}

/// So much of a stud lies behind the edge of a sheet at least, in millimetres.
pub const NAILING: f64 = 30.0;

/// The end of a wall.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EndRules {
    pub studs: u8,
    /// The clear distance between them.
    pub gap: f64,
}

impl Default for EndRules {
    fn default() -> Self {
        Self { studs: 1, gap: 0.0 }
    }
}

/// A corner, for the wall that runs through it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CornerRules {
    pub runs: Runs,
    /// The studs at its end, as in [`EndRules`].
    pub studs: u8,
    pub gap: f64,
    /// [`Backing::Upright`], [`Backing::Flat`] or [`Backing::None`].
    pub base: Backing,
    /// How far the nailing base reaches past the inner corner into the room.
    pub reach: f64,
}

impl Default for CornerRules {
    fn default() -> Self {
        Self {
            runs: Runs::First,
            studs: 1,
            gap: 0.0,
            base: Backing::Upright,
            reach: NAILING,
        }
    }
}

/// The place where another wall stands against the side of a wall.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TeeRules {
    /// All but [`Backing::Upright`].
    pub base: Backing,
    /// How far the studs of a pair stand out beside the framing of the other wall.
    pub reach: f64,
    /// Axis to axis of noggings.
    pub every: f64,
}

impl Default for TeeRules {
    fn default() -> Self {
        Self {
            base: Backing::Pair,
            reach: NAILING,
            every: 600.0,
        }
    }
}

/// The frame of a window or a door.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpeningRules {
    /// Full-height studs on each side.
    pub kings: u8,
    /// Studs under the lintel on each side.
    pub jacks: u8,
    pub lintel_on_edge: bool,
    /// The thin and the wide side of a lintel timber.
    pub lintel_small: f64,
    pub lintel_large: f64,
    pub lintel_pieces: u8,
    pub sill_thickness: f64,
    pub cripples: bool,
    /// The bottom plate runs on under a door and is sawn out when the wall stands.
    pub plate_through: bool,
}

impl OpeningRules {
    /// What the rules of the whole wall say.
    pub fn of(framing: &FramingRules) -> Self {
        Self {
            kings: u8::from(framing.king_studs),
            jacks: u8::from(framing.trimmer_studs),
            lintel_on_edge: framing.lintel_on_edge,
            lintel_small: framing.lintel_small,
            lintel_large: framing.lintel_large,
            lintel_pieces: framing.lintel_pieces,
            sill_thickness: framing.sill_thickness,
            cripples: framing.cripples,
            plate_through: false,
        }
    }
}

impl Default for OpeningRules {
    fn default() -> Self {
        Self::of(&FramingRules::default())
    }
}

/// The plates at the foot or the head of a wall.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlateRules {
    /// How many lie on each other.
    pub pieces: u8,
    pub thickness: f64,
    /// Empty for that of the studs.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub material: String,
}

impl Default for PlateRules {
    fn default() -> Self {
        Self {
            pieces: 1,
            thickness: 60.0,
            material: String::new(),
        }
    }
}

/// The joints between the elements that a wall is taken apart into.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct JointRules {
    /// No element is longer; zero for any length.
    pub longest: f64,
    /// No element is heavier, in kilograms; zero for any weight.
    pub heaviest: f64,
    /// The studs on each side of a joint, at least one, and the clear distance between them.
    pub studs: u8,
    pub gap: f64,
    /// So far the layers outside of the framing of one element reach over the joint, onto the stud of the
    /// next.
    pub sheet_lap: f64,
    /// The same for the layers inside of the framing.
    #[serde(skip_serializing_if = "is_nothing")]
    pub sheet_lap_inside: f64,
    /// So far the joints of the upper top plate lie beside those of the elements. It is no part of an
    /// element then, but put on when the wall stands. Zero if it ends with the element.
    pub plate_lap: f64,
    /// Windows and doors are put in when the wall stands. Without it an element is carried with its own, so
    /// they count in its weight.
    pub windows_later: bool,
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde hands it over so")]
fn is_nothing(length: &f64) -> bool {
    *length == 0.0
}

impl JointRules {
    /// How far the layers of one side of the framing reach over the joint.
    pub(crate) fn lap(&self, is_inside: bool) -> f64 {
        if is_inside {
            self.sheet_lap_inside
        } else {
            self.sheet_lap
        }
    }

    /// The larger one of both sides, as far as there are `layers` before the `framing`: so much longer an element is than
    /// its timbers.
    pub(crate) fn longest_lap(&self, framing: usize, layers: usize) -> f64 {
        if (1..layers).contains(&framing) {
            self.sheet_lap.max(self.sheet_lap_inside)
        } else {
            self.sheet_lap
        }
    }
}

impl Default for JointRules {
    fn default() -> Self {
        Self {
            longest: 12_000.0,
            heaviest: 2000.0,
            studs: 1,
            gap: 0.0,
            sheet_lap: 0.0,
            sheet_lap_inside: 0.0,
            plate_lap: 0.0,
            windows_later: false,
        }
    }
}

/// How large an element of a floor, or of a roof with its rafters, may be; zero for any size.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ElementLimits {
    /// Across the joists or rafters.
    pub widest: f64,
    /// Along them.
    pub longest: f64,
    /// In kilograms.
    pub heaviest: f64,
    /// As wide as they may be from the first edge on, and the last two share the rest. Otherwise all are as
    /// even as the timbers allow.
    pub is_full: bool,
}

impl Default for ElementLimits {
    fn default() -> Self {
        Self {
            widest: 2550.0,
            longest: 12_000.0,
            heaviest: 2000.0,
            is_full: false,
        }
    }
}

/// The rafters at a joint between two elements of a roof.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RaftersAtJoint {
    /// Each element has one, and the joint lies between them.
    #[default]
    Own,
    /// One in the middle of the joint, which belongs to the element before it.
    Shared,
    /// None: the joint lies in the middle between two rafters, which stay as they are.
    Between,
}

/// The joints between the elements that a roof is taken apart into.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RoofJointRules {
    pub limits: ElementLimits,
    pub rafters: RaftersAtJoint,
}

/// The head of a screw as it is bought.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScrewHead {
    #[default]
    Countersunk,
    /// A wide flange that lies on the wood.
    Flange,
}

/// Which timbers are bored for the screws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScrewBore {
    None,
    /// Only the one below the head, as wide as the screw.
    First,
    /// The other one for the thread as well.
    Both,
}

/// How two elements are screwed to each other. These are presets and prove nothing.
/// Specification: `docs/specs/element-screws.md`, section 2.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScrewRule {
    pub diameter: f64,
    /// Without one it follows from the timbers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    pub head: ScrewHead,
    /// The largest distance from one to the next.
    pub spacing: f64,
    /// From the ends of the stretch that the timbers have in common.
    pub ends: f64,
    pub rows: u8,
    /// The places of a second row lie between those of the first.
    pub is_staggered: bool,
    /// The head sits on the other side than usual.
    pub is_from_other: bool,
    /// Without one the first timber is bored above 6 mm.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bore: Option<ScrewBore>,
    pub is_in_workshop: bool,
}

impl Default for ScrewRule {
    fn default() -> Self {
        Self {
            diameter: 8.0,
            length: None,
            head: ScrewHead::Countersunk,
            spacing: 500.0,
            ends: 150.0,
            rows: 1,
            is_staggered: true,
            is_from_other: false,
            bore: None,
            is_in_workshop: false,
        }
    }
}

/// What a situation gets if nobody gives values.
struct Preset {
    situation: Situation,
    diameter: f64,
    length: Option<f64>,
    head: ScrewHead,
    spacing: f64,
    /// It gets screws if a rule is made without naming a situation.
    is_usual: bool,
}

const fn preset(situation: Situation, diameter: f64, spacing: f64, is_usual: bool) -> Preset {
    Preset {
        situation,
        diameter,
        length: None,
        head: ScrewHead::Countersunk,
        spacing,
        is_usual,
    }
}

/// All presets. Corners, foot, and that joints, walls on floors and walls on walls get screws only if they are named: a
/// carpenter's answer, December 2026. The rest is our own choice.
const PRESETS: [Preset; 7] = [
    preset(Situation::Joint, 8.0, 500.0, false),
    Preset {
        head: ScrewHead::Flange,
        ..preset(Situation::Corner, 10.0, 450.0, true)
    },
    Preset {
        head: ScrewHead::Flange,
        ..preset(Situation::InnerCorner, 10.0, 450.0, true)
    },
    preset(Situation::Tee, 8.0, 500.0, true),
    Preset {
        length: Some(120.0),
        head: ScrewHead::Flange,
        ..preset(Situation::Foot, 8.0, 350.0, false)
    },
    preset(Situation::OnWall, 8.0, 500.0, false),
    preset(Situation::Head, 8.0, 500.0, true),
];

impl ScrewRule {
    /// The least and the largest value of each.
    pub const DIAMETERS: (f64, f64) = (4.0, 12.0);
    pub const LENGTHS: (f64, f64) = (40.0, 600.0);
    pub const SPACINGS: (f64, f64) = (50.0, 2000.0);
    pub const ENDS: (f64, f64) = (30.0, 1000.0);

    /// The situations that can have one, in the order in which they are named.
    pub fn situations() -> impl Iterator<Item = Situation> {
        PRESETS.iter().map(|preset| preset.situation)
    }

    pub fn preset(situation: Situation) -> Option<Self> {
        let own = PRESETS.iter().find(|own| own.situation == situation)?;
        Some(Self {
            diameter: own.diameter,
            length: own.length,
            head: own.head,
            spacing: own.spacing,
            ..Self::default()
        })
    }

    /// Whether the situation gets screws if none is named.
    pub fn is_usual(situation: Situation) -> bool {
        let mut own = PRESETS.iter();
        own.any(|own| own.situation == situation && own.is_usual)
    }

    /// Whether every value is within its limits. A file may hold anything.
    pub fn is_sound(&self) -> bool {
        let within = |value: f64, (low, high): (f64, f64)| (low..=high).contains(&value);
        within(self.diameter, Self::DIAMETERS)
            && self
                .length
                .is_none_or(|length| within(length, Self::LENGTHS))
            && within(self.spacing, Self::SPACINGS)
            && within(self.ends, Self::ENDS)
            && (1..=2).contains(&self.rows)
    }

    pub fn bore(&self) -> ScrewBore {
        self.bore.unwrap_or(if self.diameter > 6.0 {
            ScrewBore::First
        } else {
            ScrewBore::None
        })
    }
}

/// Reads the rules for screws. What nobody can use is left out, and the wall stays readable.
fn sound_screws<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<BTreeMap<Situation, ScrewRule>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Rule(ScrewRule),
        Other(IgnoredAny),
    }
    let all = BTreeMap::<String, Stored>::deserialize(deserializer)?;
    let sound = all.into_iter().filter_map(|(key, rule)| {
        let key: StrDeserializer<'_, Error> = key.as_str().into_deserializer();
        let situation = Situation::deserialize(key).ok()?;
        match rule {
            Stored::Rule(rule) if rule.is_sound() => {
                ScrewRule::preset(situation).map(|_| (situation, rule))
            }
            _ => None,
        }
    });
    Ok(sound.collect())
}

/// The timber that lies on the raw floor beside the bottom plate and is screwed to both. These are presets and prove
/// nothing. Specification: `docs/specs/element-screws.md`, section 11.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FootBatten {
    /// Away from the wall.
    pub width: f64,
    pub height: f64,
    /// Longer ones are divided.
    pub longest: f64,
    /// Only where a floor of timber is below.
    pub only_on_floor: bool,
    /// Down into the floor and level into the plate.
    pub screw: ScrewRule,
}

impl Default for FootBatten {
    fn default() -> Self {
        Self {
            width: 60.0,
            height: 60.0,
            longest: 13_000.0,
            only_on_floor: false,
            screw: ScrewRule {
                length: Some(120.0),
                head: ScrewHead::Flange,
                spacing: 350.0,
                ..ScrewRule::default()
            },
        }
    }
}

impl FootBatten {
    /// The least and the largest value of each.
    pub const SECTIONS: (f64, f64) = (40.0, 200.0);
    pub const LONGEST: (f64, f64) = (1000.0, 20_000.0);

    /// Whether every value is within its limits. A file may hold anything.
    pub fn is_sound(&self) -> bool {
        let within = |value: f64, (low, high): (f64, f64)| (low..=high).contains(&value);
        within(self.width, Self::SECTIONS)
            && within(self.height, Self::SECTIONS)
            && within(self.longest, Self::LONGEST)
            && self.screw.is_sound()
    }

    /// Room for two screws: both keep their distance from the ends, and 12 d from each other.
    pub fn shortest(&self) -> f64 {
        2.0 * self.screw.ends + 12.0 * self.screw.diameter
    }
}

/// Reads the timber beside the plate. One that nobody can use is left out, and the wall stays readable.
fn sound_batten<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<FootBatten>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Rule(FootBatten),
        Other(IgnoredAny),
    }
    Ok(match Stored::deserialize(deserializer)? {
        Stored::Rule(rule) if rule.is_sound() => Some(rule),
        _ => None,
    })
}

/// The rules by situation. What is missing is done as [`FramingRules`] say.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Details {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<EndRules>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corner: Option<CornerRules>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inner_corner: Option<TeeRules>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tee: Option<TeeRules>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<OpeningRules>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub door: Option<OpeningRules>,
    /// Without them a wall is taken apart only where somebody says so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub joint: Option<JointRules>,
    /// Only a detail of a group has it, never a wall.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roof_joint: Option<RoofJointRules>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub foot: Option<PlateRules>,
    /// It goes with `foot`. Without it there is none.
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "sound_batten"
    )]
    pub foot_batten: Option<FootBatten>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<PlateRules>,
    /// What somebody drew for a situation that has rules above. It takes the place of the timbers that the
    /// rules would put there.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub drawn: BTreeMap<Situation, Drawn>,
    /// How elements are screwed to each other there. Without an entry they are not.
    #[serde(
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "sound_screws"
    )]
    pub screws: BTreeMap<Situation, ScrewRule>,
}

impl Situation {
    /// The rows of the timber beside the bottom plate.
    pub const BATTENS: [Self; 2] = [Self::BattenFloor, Self::BattenPlate];

    /// Those that rules and details can be made for.
    pub const ALL: [Self; 11] = [
        Self::End,
        Self::Corner,
        Self::InnerCorner,
        Self::Tee,
        Self::Window,
        Self::Door,
        Self::Joint,
        Self::RoofJoint,
        Self::Foot,
        Self::OnWall,
        Self::Head,
    ];
}

impl Details {
    /// The rules of all situations, also where the wall leaves them to [`FramingRules`].
    pub fn all_of(wall: &Wall) -> Self {
        let own = &wall.details;
        let frame = OpeningRules::of(&wall.framing);
        Self {
            end: Some(own.end.unwrap_or(EndRules {
                studs: u8::from(wall.framing.end_studs),
                gap: 0.0,
            })),
            corner: Some(wall.corner_rules()),
            inner_corner: Some(wall.inner_corner_rules()),
            tee: Some(wall.tee_rules()),
            window: Some(own.window.unwrap_or(frame)),
            door: Some(own.door.unwrap_or(frame)),
            joint: own.joint,
            roof_joint: None,
            foot: Some(wall.foot_rules()),
            foot_batten: own.foot_batten,
            head: Some(wall.head_rules()),
            drawn: own.drawn.clone(),
            screws: own.screws.clone(),
        }
    }

    /// What of these rules is about one situation.
    pub fn only(&self, situation: Situation) -> Self {
        let mut out = Self::default();
        out.take(situation, self);
        out
    }

    /// Replaces the rules of one situation by those of another set.
    pub fn take(&mut self, situation: Situation, from: &Self) {
        match situation {
            Situation::End => self.end = from.end,
            Situation::Corner => self.corner = from.corner,
            Situation::InnerCorner => self.inner_corner = from.inner_corner,
            Situation::Tee => self.tee = from.tee,
            Situation::Window => self.window = from.window,
            Situation::Door => self.door = from.door,
            Situation::Joint => self.joint = from.joint,
            Situation::RoofJoint => self.roof_joint = from.roof_joint,
            Situation::Foot => {
                self.foot.clone_from(&from.foot);
                self.foot_batten = from.foot_batten;
            }
            Situation::OnWall | Situation::BattenFloor | Situation::BattenPlate => {}
            Situation::Head => self.head.clone_from(&from.head),
        }
        match from.drawn.get(&situation) {
            Some(drawn) => self.drawn.insert(situation, drawn.clone()),
            None => self.drawn.remove(&situation),
        };
        match from.screws.get(&situation) {
            Some(rule) => self.screws.insert(situation, *rule),
            None => self.screws.remove(&situation),
        };
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The situations that have rules here.
    pub fn situations(&self) -> impl Iterator<Item = Situation> {
        [
            (Situation::End, self.end.is_some()),
            (Situation::Corner, self.corner.is_some()),
            (Situation::InnerCorner, self.inner_corner.is_some()),
            (Situation::Tee, self.tee.is_some()),
            (Situation::Window, self.window.is_some()),
            (Situation::Door, self.door.is_some()),
            (Situation::Joint, self.joint.is_some()),
            (Situation::RoofJoint, self.roof_joint.is_some()),
            (
                Situation::Foot,
                self.foot.is_some() || self.foot_batten.is_some(),
            ),
            (Situation::OnWall, false),
            (Situation::Head, self.head.is_some()),
        ]
        .into_iter()
        .filter(|(situation, is_there)| *is_there || self.screws.contains_key(situation))
        .map(|(situation, _)| situation)
    }
}

/// Rules for one place that differ from those of the wall.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Chosen {
    /// The name of the detail in its group.
    pub name: String,
    pub details: Details,
}

/// Which of the two build-ups of a group a wall has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildUp {
    Outer,
    Inner,
}

/// The group of details that a wall was built with. It is kept for the caller; the walls are worked out
/// from their own rules.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupMark {
    /// Made once for every group and kept when it gets another name.
    pub id: String,
    pub name: String,
    /// One more with every change of the group.
    pub state: u32,
    /// The rules of the wall that were changed after it got the group, by the names the caller has for them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<String>,
    /// The layers of the wall are those of the group; none if it has layers of its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub build_up: Option<BuildUp>,
}

impl Wall {
    /// What was chosen for the start or the end of the wall alone.
    pub fn chosen(&self, at_start: bool) -> Option<&Chosen> {
        if at_start {
            self.start_detail.as_ref()
        } else {
            self.end_detail.as_ref()
        }
    }

    /// The rules for an end that is no corner this wall runs through.
    pub(crate) fn end_rules(&self, at_start: bool) -> EndRules {
        let own = self.chosen(at_start).and_then(|own| own.details.end);
        own.or(self.details.end).unwrap_or(EndRules {
            studs: u8::from(self.framing.end_studs),
            gap: 0.0,
        })
    }

    pub(crate) fn corner_rules(&self) -> CornerRules {
        let framing = &self.framing;
        self.details.corner.unwrap_or(CornerRules {
            studs: u8::from(framing.end_studs),
            base: if framing.corner_nailing {
                Backing::Upright
            } else {
                Backing::None
            },
            ..CornerRules::default()
        })
    }

    pub(crate) fn inner_corner_rules(&self) -> TeeRules {
        self.details.inner_corner.unwrap_or(TeeRules {
            base: if self.framing.corner_nailing {
                Backing::Pair
            } else {
                Backing::None
            },
            ..TeeRules::default()
        })
    }

    pub fn tee_rules(&self) -> TeeRules {
        self.details.tee.unwrap_or_default()
    }

    /// The rules for an opening of this wall.
    pub fn opening_rules(&self, opening: &Opening) -> OpeningRules {
        let of = |details: &Details| match opening.kind {
            OpeningKind::Window => details.window,
            OpeningKind::Door => details.door,
        };
        let own = opening.detail.as_ref().and_then(|own| of(&own.details));
        own.or(of(&self.details))
            .unwrap_or_else(|| OpeningRules::of(&self.framing))
    }

    /// The parts that somebody drew for an opening of this wall, if they make its frame.
    pub fn drawn_for<'a>(&'a self, opening: &'a Opening) -> Option<&'a Drawn> {
        let situation = match opening.kind {
            OpeningKind::Window => Situation::Window,
            OpeningKind::Door => Situation::Door,
        };
        let own = opening.detail.as_ref().map(|own| &own.details);
        let own = own.filter(|own| own.situations().any(|one| one == situation));
        let details = own.unwrap_or(&self.details);
        details
            .drawn
            .get(&situation)
            .filter(|own| !own.parts.is_empty())
    }

    /// The parts that somebody drew for the joints between its elements.
    pub fn drawn_joint(&self) -> Option<&Drawn> {
        let own = self.joint_detail.as_ref().map(|own| &own.details);
        let own = own.filter(|own| own.joint.is_some());
        let drawn = own.unwrap_or(&self.details).drawn.get(&Situation::Joint);
        drawn.filter(|own| !own.parts.is_empty())
    }

    /// How this wall is screwed to others there: as was chosen for one end or for the joints, or else as everywhere.
    pub fn screw_rule(&self, situation: Situation, at_start: Option<bool>) -> Option<&ScrewRule> {
        let chosen = match situation {
            Situation::Joint => self.joint_detail.as_ref(),
            _ => at_start.and_then(|at_start| self.chosen(at_start)),
        };
        let own = chosen.and_then(|own| own.details.screws.get(&situation));
        own.or(self.details.screws.get(&situation))
    }

    /// The rules for the joints between its elements, if it has any.
    pub fn joint_rules(&self) -> Option<JointRules> {
        let own = self.joint_detail.as_ref().and_then(|own| own.details.joint);
        own.or(self.details.joint)
    }

    pub fn foot_rules(&self) -> PlateRules {
        self.details.foot.clone().unwrap_or(PlateRules {
            pieces: u8::from(self.framing.bottom_plate),
            thickness: self.framing.plate_height,
            material: String::new(),
        })
    }

    pub fn head_rules(&self) -> PlateRules {
        self.details.head.clone().unwrap_or(PlateRules {
            pieces: self.framing.top_plates,
            thickness: self.framing.plate_height,
            material: String::new(),
        })
    }
}
